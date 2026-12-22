//! The version manifest: every Minecraft version Mojang publishes.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::cache::Cache;
use crate::error::{Error, Result};

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(rename = "releaseTime", default)]
    pub release_time: String,
}

impl ManifestEntry {
    pub fn is_release(&self) -> bool {
        self.kind == "release"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub latest: Latest,
    pub versions: Vec<ManifestEntry>,
}

impl Manifest {
    /// The manifest through the cache: an hour fresh, stale when offline.
    pub fn fetch(cache: &Cache) -> Result<Self> {
        cache.json("mojang", MANIFEST_URL, Duration::from_secs(3600))
    }

    pub fn find(&self, id: &str) -> Option<&ManifestEntry> {
        self.versions.iter().find(|v| v.id == id)
    }

    pub fn entry(&self, id: &str) -> Result<&ManifestEntry> {
        self.find(id)
            .ok_or_else(|| Error::Other(format!("Minecraft {id} is not in Mojang's version list.")))
    }

    /// Releases only, newest first (the manifest's own order).
    pub fn releases(&self) -> impl Iterator<Item = &ManifestEntry> {
        self.versions.iter().filter(|v| v.is_release())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "latest": {"release": "26.4.1", "snapshot": "26.5-snapshot-1"},
      "versions": [
        {"id": "26.5-snapshot-1", "type": "snapshot", "url": "https://x/s.json", "sha1": "aa", "releaseTime": "2026-12-01T00:00:00+00:00"},
        {"id": "26.4.1", "type": "release", "url": "https://x/a.json", "sha1": "bb", "releaseTime": "2026-11-20T00:00:00+00:00"},
        {"id": "1.21.11", "type": "release", "url": "https://x/b.json", "releaseTime": "2025-12-01T00:00:00+00:00"},
        {"id": "b1.7.3", "type": "old_beta", "url": "https://x/c.json"}
      ]
    }"#;

    #[test]
    fn parses_and_filters() {
        let m: Manifest = serde_json::from_str(SAMPLE).unwrap();
        assert_eq!(m.latest.release, "26.4.1");
        let ids: Vec<&str> = m.releases().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, vec!["26.4.1", "1.21.11"]);
        assert!(m.entry("1.21.11").is_ok());
        assert!(m.entry("9.9").is_err());
        assert_eq!(m.find("b1.7.3").map(|v| v.kind.as_str()), Some("old_beta"));
    }
}
