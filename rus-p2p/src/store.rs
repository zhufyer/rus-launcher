//! The local cache: records by UUID, PNGs by hash, and the blocklist.
//!
//! Everything the network hands over lands here first and only here: a
//! record is opened, its signature and form checked ([`crate::record`]), its
//! key held against the trust store ([`crate::trust`]) and its `seq` against
//! what is already kept; a PNG is checked and cleaned
//! ([`rus_core::texture_check`]) and stored under the hash of the clean
//! bytes. The game reads through the same store (it is the skin service's
//! [`Directory`]), so nothing reaches the game that did not pass here.
//!
//! On disk, in `<data dir>/p2p/`:
//! `records/<uuid>.card.json`, `records/<uuid>.adv.json`,
//! `blobs/<sha256>.png` and `blocklist.json` (`{"hashes": [], "uuids": []}`,
//! edited by the player from the card screen or by hand).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use rus_core::error::{Error, IoContext, Result};
use rus_core::skin::{Directory, Peer, Seen};
use rus_core::texture_check::{self, Kind as TextureKind};

use crate::record::{Envelope, Kind};
use crate::trust::{TrustStore, Verdict};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocklist {
    #[serde(default)]
    pub hashes: BTreeSet<String>,
    #[serde(default)]
    pub uuids: BTreeSet<String>,
}

/// What happened to a record handed to [`Store::put`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    Stored,
    /// We already have this or a newer one.
    Older,
    Blocked,
    /// Signed by a key other than the one this UUID is bound to.
    Conflict,
}

/// How the agent decorates name tags and the TAB list (Settings > Card).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfig {
    pub badges: bool,
    pub nametag: bool,
    pub tab: bool,
    pub persian: bool,
}

impl Default for AgentConfig {
    fn default() -> Self {
        AgentConfig { badges: true, nametag: true, tab: true, persian: false }
    }
}

/// A sighting the agent reported: who, on which server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sighting {
    pub server: String,
    pub players: Vec<Seen>,
}

struct Inner {
    records: HashMap<(String, Kind), Envelope>,
    trust: TrustStore,
    blocklist: Blocklist,
    agent: AgentConfig,
    sightings: Option<Sender<Sighting>>,
    /// The last server the agent reported, with who was there.
    last_seen: Option<Sighting>,
}

pub struct Store {
    dir: PathBuf,
    inner: Mutex<Inner>,
}

impl Store {
    /// Opens `<data_dir>/p2p` and loads what is cached there.
    pub fn open(data_dir: &Path) -> Result<Store> {
        let dir = data_dir.join("p2p");
        for sub in ["records", "blobs"] {
            let path = dir.join(sub);
            std::fs::create_dir_all(&path).at(&path)?;
        }
        let blocklist: Blocklist = std::fs::read(dir.join("blocklist.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut records = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(dir.join("records")) {
            for entry in entries.flatten() {
                let Ok(bytes) = std::fs::read(entry.path()) else { continue };
                // what was checked once is checked again: the file may have
                // been touched since
                if let Ok(envelope) = Envelope::open(&bytes) {
                    records.insert((envelope.uuid.clone(), envelope.kind), envelope);
                }
            }
        }
        let inner = Inner {
            records,
            trust: TrustStore::open(data_dir),
            blocklist,
            agent: AgentConfig::default(),
            sightings: None,
            last_seen: None,
        };
        Ok(Store { dir, inner: Mutex::new(inner) })
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Inner>> {
        self.inner.lock().map_err(|_| Error::Other("The P2P cache is unavailable.".into()))
    }

    /// Keeps a record if it is valid, trusted, not blocked and newer.
    pub fn put(&self, envelope: Envelope) -> Result<Put> {
        envelope.check()?;
        let mut inner = self.lock()?;
        if inner.blocklist.uuids.contains(&envelope.uuid) {
            return Ok(Put::Blocked);
        }
        if let Some(old) = inner.records.get(&(envelope.uuid.clone(), envelope.kind)) {
            if old.seq >= envelope.seq {
                return Ok(Put::Older);
            }
        }
        if inner.trust.check(&envelope.uuid, &envelope.key) == Verdict::Conflict {
            return Ok(Put::Conflict);
        }
        let path = self.dir.join("records").join(format!("{}.{}.json", envelope.uuid, envelope.kind.id()));
        std::fs::write(&path, envelope.to_bytes()).at(&path)?;
        inner.records.insert((envelope.uuid.clone(), envelope.kind), envelope);
        Ok(Put::Stored)
    }

    pub fn get(&self, uuid: &str, kind: Kind) -> Option<Envelope> {
        self.lock().ok()?.records.get(&(uuid.to_string(), kind)).cloned()
    }

    /// All cards, for the peers screen.
    pub fn cards(&self) -> Vec<Envelope> {
        let Ok(inner) = self.lock() else { return Vec::new() };
        let mut out: Vec<Envelope> = inner.records.values().filter(|e| e.kind == Kind::Card).cloned().collect();
        out.sort_by_key(|e| std::cmp::Reverse(e.seq));
        out
    }

    /// Checks, cleans and keeps a PNG. Returns its hash.
    pub fn put_blob(&self, bytes: &[u8], kind: TextureKind) -> Result<String> {
        let clean = texture_check::check(bytes, kind)?;
        if self.lock()?.blocklist.hashes.contains(&clean.sha256) {
            return Err(Error::Other("That picture is on your blocklist.".into()));
        }
        let path = self.blob_path(&clean.sha256);
        if !path.is_file() {
            std::fs::write(&path, &clean.png).at(&path)?;
        }
        Ok(clean.sha256)
    }

    /// A PNG by its hash, if kept, unblocked and still what its name says.
    pub fn blob(&self, sha256: &str) -> Option<Vec<u8>> {
        if !texture_check::is_sha256(sha256) || self.lock().ok()?.blocklist.hashes.contains(sha256) {
            return None;
        }
        let bytes = std::fs::read(self.blob_path(sha256)).ok()?;
        (texture_check::sha256_hex(&bytes) == sha256).then_some(bytes)
    }

    pub fn has_blob(&self, sha256: &str) -> bool {
        texture_check::is_sha256(sha256) && self.blob_path(sha256).is_file()
    }

    fn blob_path(&self, sha256: &str) -> PathBuf {
        self.dir.join("blobs").join(format!("{sha256}.png"))
    }

    pub fn blocklist(&self) -> Blocklist {
        self.lock().map(|i| i.blocklist.clone()).unwrap_or_default()
    }

    /// Blocks a player or a picture and drops what we kept of it.
    pub fn block(&self, uuid: Option<&str>, hash: Option<&str>) -> Result<()> {
        let mut inner = self.lock()?;
        if let Some(uuid) = uuid {
            inner.blocklist.uuids.insert(uuid.to_string());
            inner.records.retain(|(u, _), _| u != uuid);
            for kind in [Kind::Card, Kind::Adv] {
                let _ = std::fs::remove_file(self.dir.join("records").join(format!("{uuid}.{}.json", kind.id())));
            }
        }
        if let Some(hash) = hash.filter(|h| texture_check::is_sha256(h)) {
            inner.blocklist.hashes.insert(hash.to_string());
            let _ = std::fs::remove_file(self.blob_path(hash));
        }
        let path = self.dir.join("blocklist.json");
        std::fs::write(&path, serde_json::to_vec_pretty(&inner.blocklist)?).at(&path)
    }

    pub fn trust_conflicts(&self, uuid: &str) -> u32 {
        self.lock().ok().and_then(|i| i.trust.binding(uuid).map(|b| b.conflicts)).unwrap_or(0)
    }

    pub fn set_agent_config(&self, config: AgentConfig) {
        if let Ok(mut inner) = self.lock() {
            inner.agent = config;
        }
    }

    /// Where the agent's sightings go (the network node).
    pub fn set_sightings(&self, sender: Option<Sender<Sighting>>) {
        if let Ok(mut inner) = self.lock() {
            inner.sightings = sender;
        }
    }

    pub fn last_seen(&self) -> Option<Sighting> {
        self.lock().ok()?.last_seen.clone()
    }
}

impl Directory for Store {
    fn peer(&self, uuid: &str) -> Option<Peer> {
        let card = self.get(uuid, Kind::Card)?.card()?;
        let skin = card.skin.filter(|s| self.has_blob(&s.sha256)).map(|s| (s.sha256, s.model));
        let cape = card.cape.filter(|c| self.has_blob(c));
        Some(Peer { name: card.name, skin, cape })
    }

    fn texture(&self, sha256: &str) -> Option<Vec<u8>> {
        self.blob(sha256)
    }

    fn card(&self, uuid: &str) -> Option<String> {
        let persian = self.lock().ok()?.agent.persian;
        let card = self.get(uuid, Kind::Card)?.card()?;
        Some(agent_card(&card, persian).to_string())
    }

    fn seen(&self, server: &str, players: Vec<Seen>) {
        let Ok(mut inner) = self.lock() else { return };
        let sighting = Sighting { server: server.to_string(), players };
        if let Some(sender) = inner.sightings.as_ref() {
            let _ = sender.send(sighting.clone());
        }
        inner.last_seen = Some(sighting);
    }

    fn agent_config(&self) -> String {
        let config = self.lock().map(|i| i.agent).unwrap_or_default();
        serde_json::to_string(&config).unwrap_or_else(|_| "{}".into())
    }
}

/// What the agent draws for a player: only what the name tag and the TAB
/// row need, already in the reader's language. An inactive card shows
/// nothing in the game, so the vanilla look is kept until it is earned.
pub fn agent_card(card: &crate::record::Card, persian: bool) -> serde_json::Value {
    use rus_core::badges;
    let shown = card
        .badge
        .clone()
        .filter(|b| card.badges.contains(b))
        .or_else(|| card.badges.iter().rev().find(|b| b.starts_with("topic.")).cloned());
    let badge = shown.and_then(|id| {
        let topic = badges::topic_of(&id)?;
        Some(serde_json::json!({
            "id": id,
            "title": badges::title_of(&id, persian).unwrap_or_default(),
            "topic": topic.id(),
            "color": topic.color(),
            "glyph": topic.glyph(),
        }))
    });
    let topics: Vec<&str> =
        badges::Topic::ALL.iter().filter(|t| card.badges.contains(&t.badge_id())).map(|t| t.id()).collect();
    serde_json::json!({
        "name": card.name,
        "active": card.active,
        "title": card.title,
        "badge": badge,
        "badges": card.badges.len(),
        "topics": topics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Card, SkinRef};
    use rus_core::identity::Identity;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::new(w, h).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    fn uuid(name: &str) -> String {
        rus_core::skin::plain_uuid(&rus_core::skin::offline_uuid(name)).unwrap()
    }

    fn sealed(key: &Identity, name: &str, seq: u64, skin: Option<String>) -> Envelope {
        let card = Card {
            name: name.into(),
            skin: skin.map(|sha256| SkinRef { sha256, model: "slim".into() }),
            badges: vec!["nether.portal".into(), "topic.nether".into()],
            active: true,
            ..Card::default()
        };
        Envelope::seal(key, Kind::Card, &uuid(name), seq, serde_json::to_string(&card).unwrap())
    }

    #[test]
    fn newest_trusted_record_wins_and_feeds_the_game() {
        let dir = std::env::temp_dir().join(format!("rus-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        let alice = Identity::from_seed([1; 32]);
        let mallory = Identity::from_seed([2; 32]);
        let hash = store.put_blob(&png(64, 64), TextureKind::Skin).unwrap();

        assert_eq!(store.put(sealed(&alice, "Alice", 10, Some(hash.clone()))).unwrap(), Put::Stored);
        assert_eq!(store.put(sealed(&alice, "Alice", 9, None)).unwrap(), Put::Older);
        assert_eq!(store.put(sealed(&mallory, "Alice", 11, None)).unwrap(), Put::Conflict);
        assert_eq!(store.trust_conflicts(&uuid("Alice")), 1);

        let peer = store.peer(&uuid("Alice")).unwrap();
        assert_eq!(peer.skin, Some((hash.clone(), "slim".into())));
        assert!(store.texture(&hash).is_some());
        let card: serde_json::Value = serde_json::from_str(&store.card(&uuid("Alice")).unwrap()).unwrap();
        assert_eq!(card["badge"]["topic"], "nether");
        assert_eq!(card["topics"][0], "nether");

        // survives a restart
        drop(store);
        let store = Store::open(&dir).unwrap();
        assert!(store.get(&uuid("Alice"), Kind::Card).is_some());

        // blocking drops it and keeps it out
        store.block(Some(&uuid("Alice")), Some(&hash)).unwrap();
        assert!(store.peer(&uuid("Alice")).is_none());
        assert!(store.texture(&hash).is_none());
        assert_eq!(store.put(sealed(&alice, "Alice", 20, None)).unwrap(), Put::Blocked);
        assert!(store.put_blob(&png(64, 64), TextureKind::Skin).is_err());
        assert!(store.put_blob(&png(128, 128), TextureKind::Skin).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sightings_reach_the_node() {
        let dir = std::env::temp_dir().join(format!("rus-store-seen-{}", std::process::id()));
        let store = Store::open(&dir).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        store.set_sightings(Some(tx));
        store.seen("a:25565", vec![Seen { uuid: uuid("Bob"), name: "Bob".into() }]);
        assert_eq!(rx.recv().unwrap().server, "a:25565");
        assert_eq!(store.last_seen().unwrap().players.len(), 1);
        let config: AgentConfig = serde_json::from_str(&store.agent_config()).unwrap();
        assert!(config.nametag);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
