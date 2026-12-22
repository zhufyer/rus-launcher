//! Assets: the index of sounds, languages and textures, stored by hash under
//! `assets/objects`. Very old versions read them by name instead, from
//! `assets/virtual/legacy` or from `resources/` in the game folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::version::AssetIndexRef;
use crate::error::{Error, IoContext, Result};
use crate::hash::Algo;
use crate::http::Download;

pub const RESOURCES_URL: &str = "https://resources.download.minecraft.net/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct AssetIndex {
    #[serde(default)]
    pub objects: BTreeMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    pub is_virtual: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}

impl AssetObject {
    pub fn relative(&self) -> String {
        let prefix = self.hash.get(0..2).unwrap_or("00");
        format!("{prefix}/{}", self.hash)
    }
}

impl AssetIndex {
    /// The index for a version: from disk when it matches, else downloaded.
    pub fn ensure(assets_dir: &Path, index: &AssetIndexRef) -> Result<Self> {
        let path = assets_dir.join("indexes").join(format!("{}.json", index.id));
        let item = Download::new(&index.url, &path)
            .sha1(index.sha1.as_deref())
            .size(index.size);
        if !item.satisfied() {
            crate::http::download(&item, None)?;
        }
        let bytes = std::fs::read(&path).at(&path)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| Error::Parse(format!("The asset index {} could not be read ({e}).", index.id)))
    }

    /// Every object as a download into `assets/objects`.
    pub fn downloads(&self, assets_dir: &Path) -> Vec<Download> {
        let objects = assets_dir.join("objects");
        let mut seen = std::collections::HashSet::new();
        self.objects
            .values()
            .filter(|o| seen.insert(o.hash.clone()))
            .map(|o| {
                Download::new(format!("{RESOURCES_URL}{}", o.relative()), objects.join(o.relative()))
                    .hashed(Algo::Sha1, &o.hash)
                    .size(Some(o.size))
            })
            .collect()
    }

    /// For virtual and resource-mapped indexes, copies the objects to the
    /// names the game reads. Returns the folder to pass as `game_assets`.
    pub fn materialize(&self, assets_dir: &Path, index_id: &str, game_dir: &Path) -> Result<PathBuf> {
        if !self.is_virtual && !self.map_to_resources {
            return Ok(assets_dir.to_path_buf());
        }
        let target = if self.map_to_resources {
            game_dir.join("resources")
        } else {
            assets_dir.join("virtual").join(index_id)
        };
        let objects = assets_dir.join("objects");
        for (name, object) in &self.objects {
            if name.contains("..") {
                continue;
            }
            let dest = target.join(name);
            if dest.is_file() {
                continue;
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).at(parent)?;
            }
            let source = objects.join(object.relative());
            std::fs::copy(&source, &dest).at(&source)?;
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_index_and_builds_downloads() {
        let index: AssetIndex = serde_json::from_str(
            r#"{"objects": {
                "minecraft/sounds/a.ogg": {"hash": "ab12cd", "size": 3},
                "minecraft/sounds/b.ogg": {"hash": "ab12cd", "size": 3},
                "icons/icon.png": {"hash": "ff00aa", "size": 5}}}"#,
        )
        .unwrap();
        let downloads = index.downloads(Path::new("/a"));
        assert_eq!(downloads.len(), 2, "same hash downloads once");
        let first = downloads.iter().find(|d| d.url.ends_with("ab12cd")).unwrap();
        assert_eq!(first.url, "https://resources.download.minecraft.net/ab/ab12cd");
        assert_eq!(first.path, PathBuf::from("/a/objects/ab/ab12cd"));
        assert!(!index.is_virtual);
    }

    #[test]
    fn materializes_virtual() {
        let dir = std::env::temp_dir().join(format!("rus-assets-{}", std::process::id()));
        let assets = dir.join("assets");
        std::fs::create_dir_all(assets.join("objects/aa")).unwrap();
        std::fs::write(assets.join("objects/aa/aabb"), b"x").unwrap();
        let index: AssetIndex = serde_json::from_str(
            r#"{"virtual": true, "objects": {"sound/x.ogg": {"hash": "aabb", "size": 1}}}"#,
        )
        .unwrap();
        let out = index.materialize(&assets, "legacy", &dir.join("game")).unwrap();
        assert_eq!(out, assets.join("virtual/legacy"));
        assert_eq!(std::fs::read(out.join("sound/x.ogg")).unwrap(), b"x");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
