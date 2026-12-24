//! Where things live on disk.
//!
//! * the **data dir** holds the launcher's own files: `state.json`, caches,
//!   the skin key, authlib-injector. It moved nowhere since 0.4, so old saves
//!   are found again.
//! * the **game root** holds the shared Minecraft files (`versions/`,
//!   `libraries/`, `assets/`, `runtimes/`) and `instances/`. It defaults to the
//!   data dir and can be moved in Settings.
//!
//! `RUS_LAUNCHER_DATA` overrides the data dir (tests, screenshots, portable use).

use std::path::{Path, PathBuf};

/// The launcher's own folder.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("RUS_LAUNCHER_DATA") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    platform_data_dir()
}

#[cfg(windows)]
fn platform_data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(base.join("RusLauncher"))
}

#[cfg(target_os = "macos")]
fn platform_data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(home.join("Library/Application Support/Rus Launcher"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn platform_data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("rus-launcher"))
}

/// The user's home, for `~` in paths typed into Settings.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

/// Expands a leading `~` and trims quotes a pasted path often carries.
pub fn expand(path: &str) -> PathBuf {
    let trimmed = path.trim().trim_matches('"');
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    if trimmed == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    }
    PathBuf::from(trimmed)
}

/// The shared Minecraft tree. Every instance points its libraries, assets and
/// versions here, so two instances of 1.21.4 share one copy.
#[derive(Debug, Clone)]
pub struct GameRoot {
    pub root: PathBuf,
}

impl GameRoot {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }
    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }
    pub fn version_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }
    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }
    pub fn natives(&self, version: &str) -> PathBuf {
        self.root.join("natives").join(version)
    }
    pub fn horizon(&self) -> PathBuf {
        self.root.join("horizon")
    }
    pub fn tmp(&self) -> PathBuf {
        self.root.join(".tmp")
    }
}

/// A folder name that is safe on every file system, derived from a display name.
pub fn safe_dir_name(name: &str) -> String {
    let mut out: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "LPT1", "LPT2", "LPT3"];
    if out.is_empty() || reserved.contains(&out.to_ascii_uppercase().as_str()) {
        out = format!("instance-{}", out.len());
    }
    out.chars().take(64).collect()
}

/// A path inside `dir` that does not exist yet: `name`, `name (2)`, ...
pub fn unique_child(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    for n in 2.. {
        let next = dir.join(format!("{name} ({n})"));
        if !next.exists() {
            return next;
        }
    }
    first
}

/// Writes a file through a temporary sibling and a rename, so a crash never
/// leaves half a file behind (state.json, version JSONs).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("part")));
    std::fs::write(&tmp, bytes)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Windows refuses to rename over a file another process holds open.
            std::fs::copy(&tmp, path)?;
            let _ = std::fs::remove_file(&tmp);
            Ok(())
        }
    }
}

/// Total size of a folder, following no links. Used for "On disk".
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total += meta.len();
            }
        }
    }
    total
}

/// Opens a folder or a web address with whatever the system uses for it.
pub fn open(target: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").arg(target).creation_flags(0x0800_0000).spawn().map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(target).spawn().map(|_| ())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The studio was renamed (Obsifox Studio -> Zhufyer Play, 0.5.2). The data
    /// folder never carried the studio's name; it must stay where 0.4-0.5.1 put
    /// it so instances, worlds, settings and accounts are found after updating.
    #[test]
    fn data_dir_name_is_stable_across_the_studio_rename() {
        let dir = platform_data_dir().expect("a home folder in tests");
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        #[cfg(windows)]
        assert_eq!(name, "RusLauncher");
        #[cfg(target_os = "macos")]
        assert_eq!(name, "Rus Launcher");
        #[cfg(not(any(windows, target_os = "macos")))]
        assert_eq!(name, "rus-launcher");
        let lower = name.to_lowercase();
        assert!(!lower.contains("zhufyer") && !lower.contains("obsifox"), "{lower}");
    }

    #[test]
    fn dir_names_are_safe() {
        assert_eq!(safe_dir_name("My: World?"), "My- World-");
        assert_eq!(safe_dir_name("  CON "), "instance-3");
        assert_eq!(safe_dir_name("dots..."), "dots");
        assert_eq!(safe_dir_name(""), "instance-0");
    }

    #[test]
    fn game_root_layout() {
        let root = GameRoot::new("/g");
        assert_eq!(root.version_json("1.21"), PathBuf::from("/g/versions/1.21/1.21.json"));
        assert_eq!(root.version_jar("1.21"), PathBuf::from("/g/versions/1.21/1.21.jar"));
    }

    #[test]
    fn atomic_write_replaces() {
        let dir = std::env::temp_dir().join(format!("rus-paths-{}", std::process::id()));
        let file = dir.join("a/state.json");
        write_atomic(&file, b"one").unwrap();
        write_atomic(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(dir_size(&dir), 3);
        let unique = unique_child(&dir, "a");
        assert_eq!(unique, dir.join("a (2)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
