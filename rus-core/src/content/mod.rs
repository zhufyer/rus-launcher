//! What is installed in an instance: the files in `mods/`, `resourcepacks/`
//! and `shaderpacks/`, joined with what we know about them from Modrinth.
//!
//! The folder is the truth: a jar dropped in by hand shows up, a file deleted
//! outside the launcher disappears. Switching a mod off renames it to
//! `.disabled`, the convention every launcher and loader understands.
//! Removing moves the file to `.rus-trash/` so the toast can undo it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};
use crate::instance::ContentMeta;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Mods,
    ResourcePacks,
    ShaderPacks,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Mods, Kind::ResourcePacks, Kind::ShaderPacks];

    pub fn folder(self) -> &'static str {
        match self {
            Kind::Mods => "mods",
            Kind::ResourcePacks => "resourcepacks",
            Kind::ShaderPacks => "shaderpacks",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Mods => "Mods",
            Kind::ResourcePacks => "Resource packs",
            Kind::ShaderPacks => "Shader packs",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            Kind::Mods => "mod",
            Kind::ResourcePacks => "resource pack",
            Kind::ShaderPacks => "shader pack",
        }
    }

    /// Modrinth's project type.
    pub fn project_type(self) -> &'static str {
        match self {
            Kind::Mods => "mod",
            Kind::ResourcePacks => "resourcepack",
            Kind::ShaderPacks => "shader",
        }
    }

    pub fn from_project_type(kind: &str) -> Option<Kind> {
        match kind {
            "mod" => Some(Kind::Mods),
            "resourcepack" => Some(Kind::ResourcePacks),
            "shader" => Some(Kind::ShaderPacks),
            _ => None,
        }
    }

    fn accepts(self, name: &str, is_dir: bool) -> bool {
        let lower = name.to_ascii_lowercase();
        let base = lower.strip_suffix(".disabled").unwrap_or(&lower);
        match self {
            Kind::Mods => !is_dir && (base.ends_with(".jar") || base.ends_with(".litemod")),
            Kind::ResourcePacks | Kind::ShaderPacks => is_dir || base.ends_with(".zip"),
        }
    }
}

/// One installed file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Path relative to the game dir, as it is on disk ("mods/x.jar.disabled").
    pub rel: String,
    /// The key metadata is stored under: `rel` without `.disabled`.
    pub key: String,
    pub file_name: String,
    pub enabled: bool,
    pub size: u64,
    pub meta: Option<ContentMeta>,
}

impl Item {
    /// The name to show: Modrinth's title, else the file name tidied up.
    pub fn title(&self) -> String {
        if let Some(meta) = &self.meta {
            if !meta.title.is_empty() {
                return meta.title.clone();
            }
        }
        pretty_name(&self.file_name)
    }
}

/// "sodium-fabric-0.6.13+mc1.21.jar.disabled" -> "sodium-fabric-0.6.13+mc1.21"
pub fn pretty_name(file: &str) -> String {
    let name = file.strip_suffix(".disabled").unwrap_or(file);
    for ext in [".jar", ".zip", ".litemod"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    name.to_string()
}

pub fn meta_key(rel: &str) -> String {
    rel.strip_suffix(".disabled").unwrap_or(rel).to_string()
}

/// Lists one kind of content, sorted by title.
pub fn scan(game_dir: &Path, kind: Kind, metas: &BTreeMap<String, ContentMeta>) -> Vec<Item> {
    let dir = game_dir.join(kind.folder());
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items: Vec<Item> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !kind.accepts(&name, meta.is_dir()) {
                return None;
            }
            let rel = format!("{}/{name}", kind.folder());
            let key = meta_key(&rel);
            Some(Item {
                enabled: !name.ends_with(".disabled"),
                size: if meta.is_dir() { 0 } else { meta.len() },
                meta: metas.get(&key).cloned(),
                file_name: name,
                rel,
                key,
            })
        })
        .collect();
    items.sort_by_key(|i| i.title().to_lowercase());
    items
}

fn safe_join(game_dir: &Path, rel: &str) -> Result<PathBuf> {
    if rel.contains("..") || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return Err(Error::Other(format!("{rel} is not inside the instance.")));
    }
    Ok(game_dir.join(rel))
}

/// Switches an item on or off. Returns its new `rel`.
pub fn set_enabled(game_dir: &Path, rel: &str, enabled: bool) -> Result<String> {
    let currently = !rel.ends_with(".disabled");
    if currently == enabled {
        return Ok(rel.to_string());
    }
    let next = if enabled {
        meta_key(rel)
    } else {
        format!("{rel}.disabled")
    };
    let from = safe_join(game_dir, rel)?;
    let to = safe_join(game_dir, &next)?;
    std::fs::rename(&from, &to).at(&from)?;
    Ok(next)
}

/// Moves an item to the instance's trash. Returns where it went, for Undo.
pub fn remove(game_dir: &Path, rel: &str) -> Result<PathBuf> {
    let from = safe_join(game_dir, rel)?;
    let trash = game_dir.join(".rus-trash");
    std::fs::create_dir_all(&trash).at(&trash)?;
    let name = from
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "item".into());
    let to = crate::paths::unique_child(&trash, &format!("{}-{name}", crate::now()));
    std::fs::rename(&from, &to).at(&from)?;
    Ok(to)
}

/// Puts a removed item back where it was.
pub fn restore(game_dir: &Path, trashed: &Path, rel: &str) -> Result<()> {
    let to = safe_join(game_dir, rel)?;
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).at(parent)?;
    }
    std::fs::rename(trashed, &to).at(trashed)
}

/// Empties trash older than a day.
pub fn sweep_trash(game_dir: &Path) {
    let trash = game_dir.join(".rus-trash");
    let Ok(entries) = std::fs::read_dir(&trash) else { return };
    let cutoff = crate::now() - 86_400;
    for entry in entries.flatten() {
        let stamp: i64 = entry
            .file_name()
            .to_string_lossy()
            .split('-')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if stamp < cutoff {
            let path = entry.path();
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Copies a file from anywhere on disk into the right folder.
pub fn add_file(game_dir: &Path, kind: Kind, source: &Path) -> Result<String> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| Error::Other("That is not a file.".into()))?;
    if !kind.accepts(&name, source.is_dir()) {
        return Err(Error::Other(format!("{name} is not a {}.", kind.singular())));
    }
    let dir = game_dir.join(kind.folder());
    std::fs::create_dir_all(&dir).at(&dir)?;
    let dest = dir.join(&name);
    if source.is_dir() {
        crate::state::copy_dir(source, &dest)?;
    } else {
        std::fs::copy(source, &dest).at(source)?;
    }
    Ok(format!("{}/{name}", kind.folder()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_toggle_remove_restore() {
        let dir = std::env::temp_dir().join(format!("rus-content-{}", std::process::id()));
        let mods = dir.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium-0.6.jar"), b"jar").unwrap();
        std::fs::write(mods.join("jei.jar.disabled"), b"jar").unwrap();
        std::fs::write(mods.join("notes.txt"), b"x").unwrap();
        let mut metas = BTreeMap::new();
        metas.insert(
            "mods/sodium-0.6.jar".to_string(),
            ContentMeta { title: "Sodium".into(), ..Default::default() },
        );
        let items = scan(&dir, Kind::Mods, &metas);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title(), "jei");
        assert!(!items[0].enabled);
        assert_eq!(items[1].title(), "Sodium");

        let off = set_enabled(&dir, "mods/sodium-0.6.jar", false).unwrap();
        assert_eq!(off, "mods/sodium-0.6.jar.disabled");
        let items = scan(&dir, Kind::Mods, &metas);
        assert_eq!(items[1].title(), "Sodium", "metadata survives a toggle");
        let on = set_enabled(&dir, &off, true).unwrap();
        assert_eq!(on, "mods/sodium-0.6.jar");

        let trashed = remove(&dir, "mods/jei.jar.disabled").unwrap();
        assert_eq!(scan(&dir, Kind::Mods, &metas).len(), 1);
        restore(&dir, &trashed, "mods/jei.jar.disabled").unwrap();
        assert_eq!(scan(&dir, Kind::Mods, &metas).len(), 2);

        assert!(set_enabled(&dir, "../outside.jar", false).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn packs_accept_folders_and_zips() {
        assert!(Kind::ResourcePacks.accepts("Faithful.zip", false));
        assert!(Kind::ResourcePacks.accepts("Folder Pack", true));
        assert!(!Kind::Mods.accepts("Folder", true));
        assert!(Kind::Mods.accepts("a.jar.disabled", false));
        assert_eq!(pretty_name("x-1.0.jar.disabled"), "x-1.0");
        assert_eq!(Kind::from_project_type("shader"), Some(Kind::ShaderPacks));
    }

    #[test]
    fn add_file_checks_kind() {
        let dir = std::env::temp_dir().join(format!("rus-add-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("pack.zip");
        std::fs::write(&source, b"zip").unwrap();
        assert_eq!(add_file(&dir, Kind::ResourcePacks, &source).unwrap(), "resourcepacks/pack.zip");
        assert!(add_file(&dir, Kind::Mods, &source).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
