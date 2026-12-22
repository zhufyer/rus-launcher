//! Worlds: the folders under `saves/`, what their `level.dat` says, and
//! zip backups next to them.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{IoContext, Result};
use crate::nbt::{self, Tag};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    /// Folder name under `saves/` (what Quick Play takes).
    pub folder: String,
    pub name: String,
    /// Milliseconds since the epoch, from level.dat or the folder's time.
    pub last_played: i64,
    /// "Survival", "Creative", "Adventure", "Spectator".
    pub mode: String,
    pub hardcore: bool,
    pub icon: Option<PathBuf>,
    pub size: u64,
}

fn mode_name(id: i64) -> &'static str {
    match id {
        1 => "Creative",
        2 => "Adventure",
        3 => "Spectator",
        _ => "Survival",
    }
}

/// Every world in an instance, last played first.
pub fn list(game_dir: &Path) -> Vec<World> {
    let saves = game_dir.join("saves");
    let Ok(entries) = std::fs::read_dir(&saves) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let level = path.join("level.dat");
        if !level.is_file() {
            continue;
        }
        let folder = entry.file_name().to_string_lossy().to_string();
        let modified = std::fs::metadata(&level)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        let data = std::fs::read(&level)
            .ok()
            .and_then(|b| nbt::read_any(&b).ok())
            .and_then(|root| root.get("Data").cloned());
        let get = |key: &str| data.as_ref().and_then(|d| d.get(key));
        let icon = path.join("icon.png");
        out.push(World {
            name: get("LevelName").and_then(Tag::as_str).unwrap_or(&folder).to_string(),
            last_played: get("LastPlayed").and_then(Tag::as_i64).unwrap_or(modified),
            mode: mode_name(get("GameType").and_then(Tag::as_i64).unwrap_or(0)).to_string(),
            hardcore: get("hardcore").and_then(Tag::as_i64).unwrap_or(0) != 0,
            icon: icon.is_file().then_some(icon),
            size: crate::paths::dir_size(&path),
            folder,
        });
    }
    out.sort_by(|a, b| b.last_played.cmp(&a.last_played));
    out
}

/// Zips a world into `backups/<folder>-<timestamp>.zip` in the game dir.
pub fn backup(game_dir: &Path, folder: &str) -> Result<PathBuf> {
    let source = game_dir.join("saves").join(folder);
    let backups = game_dir.join("backups");
    std::fs::create_dir_all(&backups).at(&backups)?;
    let target = crate::paths::unique_child(&backups, &format!("{}-{}.zip", crate::paths::safe_dir_name(folder), crate::now()));
    let file = std::fs::File::create(&target).at(&target)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let mut stack = vec![source.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(&source)
                .map(|p| format!("{folder}/{}", p.to_string_lossy().replace('\\', "/")))
                .unwrap_or_default();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n != "session.lock") {
                zip.start_file(rel, options)?;
                let bytes = std::fs::read(&path).at(&path)?;
                zip.write_all(&bytes).at(&target)?;
            }
        }
    }
    zip.finish()?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_backs_up() {
        let dir = std::env::temp_dir().join(format!("rus-worlds-{}", std::process::id()));
        let world = dir.join("saves/My World");
        std::fs::create_dir_all(world.join("region")).unwrap();
        let level = Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![
                ("LevelName".into(), Tag::String("Home Base".into())),
                ("LastPlayed".into(), Tag::Long(1_700_000_000_000)),
                ("GameType".into(), Tag::Int(1)),
            ]),
        )]);
        std::fs::write(world.join("level.dat"), nbt::write(&level)).unwrap();
        std::fs::write(world.join("region/r.0.0.mca"), b"chunks").unwrap();
        std::fs::create_dir_all(dir.join("saves/not a world")).unwrap();
        let worlds = list(&dir);
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].name, "Home Base");
        assert_eq!(worlds[0].mode, "Creative");
        assert_eq!(worlds[0].folder, "My World");
        let zip = backup(&dir, "My World").unwrap();
        let archive = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        assert_eq!(archive.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
