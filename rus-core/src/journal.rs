//! The local badge journal: what the launcher saw, in the order it saw it.
//!
//! Badges are earned in single-player survival worlds, and the only witness
//! is the launcher reading those worlds' files after each session. The
//! journal is how that witness remembers: every scan of a world (which
//! advancements were done, when, and the SHA-256 and mtime of the files they
//! came from), every world found unfair, and every badge awarded. Each line
//! is chained to the previous one by hash and signed with the player's key
//! ([`crate::identity`]), so a line edited, dropped or reordered afterwards
//! breaks the chain and the journal stops vouching for anything.
//!
//! What this buys, honestly: a player cannot quietly edit an advancement file
//! after the launcher has seen it, and cannot backdate an earn into a world
//! the launcher already scanned later than that. What it cannot stop: someone
//! who edits both their world and their own journal with their own key, or
//! who patches the launcher. A client-side P2P system can be hardened, not
//! made cheat-proof; docs/P2P.md says so to players too.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::advancements::Earn;
use crate::error::{IoContext, Result};
use crate::identity::{self, Identity};

const FILE: &str = "badge-journal.jsonl";
/// The chain's first `prev`.
const GENESIS: &str = "rus-badge-journal-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// A world as it was read after a session.
    Scan {
        world: String,
        version: String,
        sha256: String,
        mtime: i64,
        earned: Vec<Earn>,
        play_ticks: u64,
        hardcore: bool,
    },
    /// A world that will never count again, and why.
    Taint { world: String, reason: String },
    /// Earns of a scan that were not accepted, and why.
    Reject { world: String, ids: Vec<String>, reason: String },
    /// A badge, awarded once.
    Badge { id: String, world: String, version: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub seq: u64,
    /// Unix milliseconds when it was written.
    pub at: i64,
    pub event: Event,
    pub prev: String,
    pub sig: String,
}

impl Line {
    fn signed_bytes(seq: u64, at: i64, event: &Event, prev: &str) -> Vec<u8> {
        let event = serde_json::to_string(event).unwrap_or_default();
        format!("{GENESIS}\n{seq}\n{at}\n{prev}\n{event}").into_bytes()
    }
}

/// The journal, loaded and checked.
pub struct Journal {
    path: PathBuf,
    identity: Identity,
    lines: Vec<Line>,
    /// Set when the file did not verify. A broken journal is kept for a
    /// look but vouches for nothing: no badge from it counts.
    pub broken: Option<String>,
}

impl Journal {
    pub fn open(dir: &Path, identity: Identity) -> Result<Journal> {
        let path = dir.join(FILE);
        let mut journal = Journal { path: path.clone(), identity, lines: Vec::new(), broken: None };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(journal);
        };
        let mut prev = GENESIS.to_string();
        for (n, raw) in text.lines().enumerate() {
            if raw.trim().is_empty() {
                continue;
            }
            let line: Line = match serde_json::from_str(raw) {
                Ok(line) => line,
                Err(_) => {
                    journal.broken = Some(format!("line {} cannot be read", n + 1));
                    break;
                }
            };
            let ok = line.seq == journal.lines.len() as u64
                && line.prev == prev
                && identity::verify(
                    &journal.identity.public_hex(),
                    &Line::signed_bytes(line.seq, line.at, &line.event, &line.prev),
                    &line.sig,
                );
            if !ok {
                journal.broken = Some(format!("line {} was changed or does not belong", n + 1));
                break;
            }
            prev = crate::texture_check::sha256_hex(raw.as_bytes());
            journal.lines.push(line);
        }
        Ok(journal)
    }

    pub fn lines(&self) -> &[Line] {
        if self.broken.is_some() {
            &[]
        } else {
            &self.lines
        }
    }

    /// Appends one signed line.
    pub fn append(&mut self, event: Event) -> Result<()> {
        if self.broken.is_some() {
            return Ok(());
        }
        let seq = self.lines.len() as u64;
        let at = crate::now() * 1000;
        let prev = match std::fs::read_to_string(&self.path) {
            Ok(text) => {
                text.lines().rfind(|l| !l.trim().is_empty()).map(|l| crate::texture_check::sha256_hex(l.as_bytes()))
            }
            Err(_) => None,
        }
        .unwrap_or_else(|| GENESIS.to_string());
        let sig = identity::hex(&self.identity.sign(&Line::signed_bytes(seq, at, &event, &prev)));
        let line = Line { seq, at, event, prev, sig };
        let text = serde_json::to_string(&line)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).at(&self.path)?;
        writeln!(file, "{text}").at(&self.path)?;
        self.lines.push(line);
        Ok(())
    }

    /// The last scan of `world`, if any.
    pub fn last_scan(&self, world: &str) -> Option<&Event> {
        self.lines().iter().rev().map(|l| &l.event).find(|e| matches!(e, Event::Scan { world: w, .. } if w == world))
    }

    pub fn tainted(&self, world: &str) -> Option<&str> {
        self.lines().iter().find_map(|l| match &l.event {
            Event::Taint { world: w, reason } if w == world => Some(reason.as_str()),
            _ => None,
        })
    }

    /// Ids rejected in `world` at any time: they never count there.
    pub fn rejected(&self, world: &str) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        for line in self.lines() {
            if let Event::Reject { world: w, ids, .. } = &line.event {
                if w == world {
                    out.extend(ids.iter().cloned());
                }
            }
        }
        out
    }

    /// Badges in the order they were awarded.
    pub fn badges(&self) -> Vec<String> {
        self.lines()
            .iter()
            .filter_map(|l| match &l.event {
                Event::Badge { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    /// Every world's most recent scan.
    pub fn latest_scans(&self) -> Vec<&Event> {
        let mut seen = std::collections::BTreeMap::new();
        for line in self.lines() {
            if let Event::Scan { world, .. } = &line.event {
                seen.insert(world.clone(), &line.event);
            }
        }
        seen.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rus-journal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn chain_survives_reopen_and_catches_edits() {
        let dir = temp("chain");
        let key = Identity::from_seed([7; 32]);
        let mut j = Journal::open(&dir, key.clone()).unwrap();
        j.append(Event::Taint { world: "w".into(), reason: "cheats".into() }).unwrap();
        j.append(Event::Badge { id: "overworld.stone".into(), world: "x".into(), version: "1.8.9".into() }).unwrap();
        let j = Journal::open(&dir, key.clone()).unwrap();
        assert!(j.broken.is_none());
        assert_eq!(j.badges(), ["overworld.stone"]);
        assert_eq!(j.tainted("w"), Some("cheats"));

        // someone deletes the taint line
        let path = dir.join(FILE);
        let text = std::fs::read_to_string(&path).unwrap();
        let kept: Vec<&str> = text.lines().skip(1).collect();
        std::fs::write(&path, kept.join("\n")).unwrap();
        let j = Journal::open(&dir, key.clone()).unwrap();
        assert!(j.broken.is_some());
        assert!(j.badges().is_empty());

        // a journal signed by another key does not belong to this player
        std::fs::write(&path, text.replace("overworld.stone", "end.dragon")).unwrap();
        assert!(Journal::open(&dir, key).unwrap().broken.is_some());
        let other = Journal::open(&dir, Identity::from_seed([8; 32])).unwrap();
        assert!(other.broken.is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
