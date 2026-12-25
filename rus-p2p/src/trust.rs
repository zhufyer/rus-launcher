//! Who is who: trust on first use.
//!
//! Offline-mode play has no authority that says which key speaks for which
//! UUID, and anyone can type any name. So the first key seen signing for a
//! UUID is remembered (`p2p-trust.json` in the data dir) and from then on
//! only that key is believed for it. A second key for the same UUID is
//! refused and counted, which is what the card screen shows as "someone
//! else is using this name". This makes impersonation of a player you have
//! already met fail; it does not stop someone from claiming a name before
//! its usual owner is ever seen. docs/P2P.md spells this out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use rus_core::error::{IoContext, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub key: String,
    pub first_seen: i64,
    /// How many records signed by another key were refused.
    #[serde(default)]
    pub conflicts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The key we already knew.
    Known,
    /// First time: the key is now bound to the UUID.
    New,
    /// Another key holds this UUID.
    Conflict,
}

#[derive(Debug, Default)]
pub struct TrustStore {
    path: PathBuf,
    map: BTreeMap<String, Binding>,
}

impl TrustStore {
    pub fn open(dir: &Path) -> TrustStore {
        let path = dir.join("p2p-trust.json");
        let map = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        TrustStore { path, map }
    }

    /// Decides about `key` for `uuid`, binding it on first use.
    pub fn check(&mut self, uuid: &str, key: &str) -> Verdict {
        match self.map.get_mut(uuid) {
            Some(binding) if binding.key == key => Verdict::Known,
            Some(binding) => {
                binding.conflicts = binding.conflicts.saturating_add(1);
                let _ = self.save();
                Verdict::Conflict
            }
            None => {
                self.map.insert(
                    uuid.to_string(),
                    Binding { key: key.to_string(), first_seen: rus_core::now(), conflicts: 0 },
                );
                let _ = self.save();
                Verdict::New
            }
        }
    }

    pub fn binding(&self, uuid: &str) -> Option<&Binding> {
        self.map.get(uuid)
    }

    /// Forgets a binding: the player says the new key is really theirs
    /// (a reinstall). Only ever from the UI.
    pub fn forget(&mut self, uuid: &str) -> Result<()> {
        self.map.remove(uuid);
        self.save()
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let text = serde_json::to_vec_pretty(&self.map)?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).at(&tmp)?;
        std::fs::rename(&tmp, &self.path).at(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_key_wins_and_is_remembered() {
        let dir = std::env::temp_dir().join(format!("rus-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = TrustStore::open(&dir);
        assert_eq!(t.check("u", "a"), Verdict::New);
        assert_eq!(t.check("u", "a"), Verdict::Known);
        assert_eq!(t.check("u", "b"), Verdict::Conflict);
        let mut t = TrustStore::open(&dir);
        assert_eq!(t.check("u", "b"), Verdict::Conflict);
        assert_eq!(t.binding("u").unwrap().conflicts, 2);
        t.forget("u").unwrap();
        assert_eq!(t.check("u", "b"), Verdict::New);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
