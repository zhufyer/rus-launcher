//! Signed records: what one player publishes about themselves.
//!
//! Two kinds, both keyed by the player's undashed UUID:
//!
//! * `card/<uuid>`: name, skin and cape (by SHA-256), a short bio, a title,
//!   the badge shown on the name tag, up to three showcased goals, earned
//!   Rus badges, playtime and best hardcore days.
//! * `adv/<uuid>`: the raw vanilla progress behind it, per release family:
//!   which advancements or achievements, and when.
//!
//! A record travels as an [`Envelope`]: the body is a JSON string carried
//! verbatim (so nobody has to agree on how to re-serialise it), signed
//! together with its kind, UUID and sequence number by the player's ed25519
//! key. The highest `seq` wins everywhere; `seq` is the publish time in
//! milliseconds, so a newer card replaces an older one without coordination.
//!
//! Everything here is self-reported. A signature proves who published a
//! record, not that its badges were earned; see docs/P2P.md.

use serde::{Deserialize, Serialize};

use rus_core::error::{Error, Result};
use rus_core::identity::{self, Identity};

pub const VERSION: u32 = 1;
/// Largest envelope accepted, per kind.
pub const MAX_CARD: usize = 16 * 1024;
pub const MAX_ADV: usize = 96 * 1024;
pub const MAX_BIO: usize = 160;
pub const MAX_TITLE: usize = 32;
pub const MAX_SHOWCASE: usize = 3;
pub const MAX_EARNS: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Card,
    Adv,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Card => "card",
            Kind::Adv => "adv",
        }
    }

    /// The DHT key: `rus/1/card/<uuid>`.
    pub fn key(self, uuid: &str) -> String {
        format!("rus/{VERSION}/{}/{uuid}", self.id())
    }

    fn max(self) -> usize {
        match self {
            Kind::Card => MAX_CARD,
            Kind::Adv => MAX_ADV,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u32,
    pub kind: Kind,
    pub uuid: String,
    pub seq: u64,
    /// The signer's ed25519 public key, hex.
    pub key: String,
    /// The record itself, JSON text.
    pub body: String,
    pub sig: String,
}

fn signed_bytes(kind: Kind, uuid: &str, seq: u64, body: &str) -> Vec<u8> {
    let digest = rus_core::texture_check::sha256_hex(body.as_bytes());
    format!("rus-p2p/{VERSION}\n{}\n{uuid}\n{seq}\n{digest}", kind.id()).into_bytes()
}

impl Envelope {
    pub fn seal(identity: &Identity, kind: Kind, uuid: &str, seq: u64, body: String) -> Envelope {
        let sig = identity::hex(&identity.sign(&signed_bytes(kind, uuid, seq, &body)));
        Envelope { v: VERSION, kind, uuid: uuid.to_string(), seq, key: identity.public_hex(), body, sig }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Parses and checks size, form and signature. It does not check who
    /// the key belongs to: that is [`crate::trust`]'s job.
    pub fn open(bytes: &[u8]) -> Result<Envelope> {
        if bytes.len() > MAX_ADV + 1024 {
            return Err(Error::Parse("The record is too large.".into()));
        }
        let envelope: Envelope = serde_json::from_slice(bytes)?;
        envelope.check()?;
        Ok(envelope)
    }

    pub fn check(&self) -> Result<()> {
        if self.v != VERSION {
            return Err(Error::Parse(format!("Record version {} is not supported.", self.v)));
        }
        if self.body.len() > self.kind.max() {
            return Err(Error::Parse("The record is too large.".into()));
        }
        if rus_core::skin::plain_uuid(&self.uuid).as_deref() != Some(self.uuid.as_str()) {
            return Err(Error::Parse("The record's UUID is malformed.".into()));
        }
        // a record from far in the future would win every comparison forever
        let horizon = (rus_core::now().max(0) as u64 + 86_400) * 1000;
        if self.seq > horizon {
            return Err(Error::Parse("The record is dated in the future.".into()));
        }
        if !identity::verify(&self.key, &signed_bytes(self.kind, &self.uuid, self.seq, &self.body), &self.sig) {
            return Err(Error::Signature("The record's signature does not verify.".into()));
        }
        match self.kind {
            Kind::Card => {
                let card: Card = serde_json::from_str(&self.body)?;
                card.check(&self.uuid)
            }
            Kind::Adv => {
                let adv: Adv = serde_json::from_str(&self.body)?;
                adv.check()
            }
        }
    }

    pub fn card(&self) -> Option<Card> {
        (self.kind == Kind::Card).then(|| serde_json::from_str(&self.body).ok()).flatten()
    }

    pub fn adv(&self) -> Option<Adv> {
        (self.kind == Kind::Adv).then(|| serde_json::from_str(&self.body).ok()).flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SkinRef {
    pub sha256: String,
    /// "slim" or "default".
    pub model: String,
}

/// The profile card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Card {
    pub name: String,
    #[serde(default)]
    pub skin: Option<SkinRef>,
    #[serde(default)]
    pub cape: Option<String>,
    #[serde(default)]
    pub bio: String,
    #[serde(default)]
    pub title: String,
    /// The badge on the name tag and in the TAB list.
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub showcase: Vec<String>,
    /// Earned Rus badges, in the order they came.
    #[serde(default)]
    pub badges: Vec<String>,
    /// The card is active: the required topics are complete.
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub playtime_hours: u64,
    #[serde(default)]
    pub hardcore_days: u64,
}

fn clean_text(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(|c| c.is_control() && c != ' ')
}

fn id_like(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._:/-".contains(&b) || b.is_ascii_uppercase())
}

impl Card {
    pub fn check(&self, uuid: &str) -> Result<()> {
        let name_ok =
            (1..=16).contains(&self.name.len()) && self.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !name_ok {
            return Err(Error::Parse("The card's name is not a Minecraft name.".into()));
        }
        // offline-mode identity: the UUID is the name's offline UUID, so a
        // card cannot claim somebody else's name
        let expected = rus_core::skin::plain_uuid(&rus_core::skin::offline_uuid(&self.name));
        if expected.as_deref() != Some(uuid) {
            return Err(Error::Parse("The card's UUID is not its name's offline UUID.".into()));
        }
        if !clean_text(&self.bio, MAX_BIO) || !clean_text(&self.title, MAX_TITLE) {
            return Err(Error::Parse("The card's bio or title is too long.".into()));
        }
        if self.showcase.len() > MAX_SHOWCASE || self.badges.len() > 256 {
            return Err(Error::Parse("The card lists too much.".into()));
        }
        let ids = self.showcase.iter().chain(self.badges.iter()).chain(self.badge.iter());
        if !ids.into_iter().all(|id| id_like(id)) {
            return Err(Error::Parse("The card has an id we cannot read.".into()));
        }
        let hashes = self.skin.iter().map(|s| &s.sha256).chain(self.cape.iter());
        if !hashes.into_iter().all(|h| rus_core::texture_check::is_sha256(h)) {
            return Err(Error::Parse("The card's texture hash is malformed.".into()));
        }
        if let Some(skin) = &self.skin {
            if skin.model != "slim" && skin.model != "default" {
                return Err(Error::Parse("The card's skin model is unknown.".into()));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvEarn {
    pub id: String,
    #[serde(default)]
    pub at: Option<i64>,
}

/// Raw vanilla progress, one set per system (never merged).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Adv {
    /// "advancement" or "achievement".
    pub system: String,
    /// The release the set was read from.
    pub version: String,
    pub earned: Vec<AdvEarn>,
}

impl Adv {
    pub fn check(&self) -> Result<()> {
        if self.system != "advancement" && self.system != "achievement" {
            return Err(Error::Parse("Unknown progress system.".into()));
        }
        if self.version.len() > 32 || self.earned.len() > MAX_EARNS || !self.earned.iter().all(|e| id_like(&e.id)) {
            return Err(Error::Parse("The progress record is malformed.".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn card(name: &str) -> Card {
        Card { name: name.into(), bio: "سلام".into(), badges: vec!["overworld.stone".into()], ..Card::default() }
    }

    fn uuid(name: &str) -> String {
        rus_core::skin::plain_uuid(&rus_core::skin::offline_uuid(name)).unwrap()
    }

    #[test]
    fn seal_open_and_tamper() {
        let me = Identity::from_seed([1; 32]);
        let body = serde_json::to_string(&card("Zhufyer")).unwrap();
        let env = Envelope::seal(&me, Kind::Card, &uuid("Zhufyer"), 5, body);
        let back = Envelope::open(&env.to_bytes()).unwrap();
        assert_eq!(back.card().unwrap().bio, "سلام");

        let mut bad = env.clone();
        bad.seq = 6;
        assert!(Envelope::open(&bad.to_bytes()).is_err());
        let mut bad = env.clone();
        bad.body = bad.body.replace("سلام", "hi");
        assert!(Envelope::open(&bad.to_bytes()).is_err());
    }

    #[test]
    fn cards_cannot_claim_other_names() {
        let me = Identity::from_seed([1; 32]);
        let body = serde_json::to_string(&card("Notch")).unwrap();
        let env = Envelope::seal(&me, Kind::Card, &uuid("Zhufyer"), 5, body);
        assert!(Envelope::open(&env.to_bytes()).is_err());
        let mut long = card("Zhufyer");
        long.bio = "x".repeat(MAX_BIO + 1);
        assert!(long.check(&uuid("Zhufyer")).is_err());
        let mut hash = card("Zhufyer");
        hash.cape = Some("../x".into());
        assert!(hash.check(&uuid("Zhufyer")).is_err());
    }

    #[test]
    fn future_records_are_refused() {
        let me = Identity::from_seed([1; 32]);
        let body = serde_json::to_string(&card("Zhufyer")).unwrap();
        let env = Envelope::seal(&me, Kind::Card, &uuid("Zhufyer"), u64::MAX, body);
        assert!(Envelope::open(&env.to_bytes()).is_err());
    }
}
