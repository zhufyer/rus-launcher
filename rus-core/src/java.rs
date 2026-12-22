//! Java: which runtimes are on this machine, which one a version needs, and
//! Mojang's own runtimes downloaded on demand (the same builds the official
//! launcher uses, checked file by file against their SHA-1).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::cache::Cache;
use crate::error::{Error, IoContext, Result};
use crate::http::Download;
use crate::task::Progress;

pub const RUNTIMES_URL: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// A Java found on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Runtime {
    /// The `java` (or `javaw.exe`) to run.
    pub path: PathBuf,
    pub major: u32,
    pub version: String,
    /// Downloaded by Rus Launcher (Mojang's build) rather than found.
    pub managed: bool,
}

/// Mojang's name for this machine in the runtime list.
pub fn platform_key() -> Option<&'static str> {
    if cfg!(windows) {
        if cfg!(target_arch = "aarch64") {
            Some("windows-arm64")
        } else if cfg!(target_arch = "x86") {
            Some("windows-x86")
        } else {
            Some("windows-x64")
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            Some("mac-os-arm64")
        } else {
            Some("mac-os")
        }
    } else if cfg!(target_arch = "x86_64") {
        Some("linux")
    } else if cfg!(target_arch = "x86") {
        Some("linux-i386")
    } else {
        None
    }
}

/// The runtime component a Java major maps to when a version does not name one.
pub fn component_for(major: u32) -> &'static str {
    match major {
        0..=8 => "jre-legacy",
        9..=16 => "java-runtime-alpha",
        17..=20 => "java-runtime-gamma",
        21..=24 => "java-runtime-delta",
        _ => "java-runtime-epsilon",
    }
}

/// "1.8.0_402" -> 8, "21.0.2" -> 21, "25" -> 25.
pub fn parse_major(version: &str) -> Option<u32> {
    let version = version.trim().trim_matches('"');
    let mut parts = version.split(|c: char| c == '.' || c == '_' || c == '-' || c == '+');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

fn java_name() -> &'static str {
    if cfg!(windows) {
        "javaw.exe"
    } else {
        "java"
    }
}

/// The binary inside a Java home (`bin/java`, or the macOS bundle layout).
pub fn binary_in(home: &Path) -> Option<PathBuf> {
    let candidates = [
        home.join("bin").join(java_name()),
        home.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" }),
        home.join("jre.bundle/Contents/Home/bin/java"),
        home.join("Contents/Home/bin/java"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Reads `release` next to `bin/` for the version, without starting a JVM.
fn release_version(binary: &Path) -> Option<String> {
    let home = binary.parent()?.parent()?;
    let text = std::fs::read_to_string(home.join("release")).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("JAVA_VERSION="))
        .map(|v| v.trim().trim_matches('"').to_string())
}

/// Runs `java -version` as the last resort.
fn probe_version(binary: &Path) -> Option<String> {
    let java = if cfg!(windows) {
        binary.with_file_name("java.exe")
    } else {
        binary.to_path_buf()
    };
    let mut command = std::process::Command::new(if java.is_file() { &java } else { binary });
    command.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stderr).to_string() + &String::from_utf8_lossy(&output.stdout);
    let start = text.find('"')?;
    let rest = &text[start + 1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Describes one Java binary, or `None` when it is not a Java at all.
pub fn inspect(binary: &Path, managed: bool) -> Option<Runtime> {
    if !binary.is_file() {
        return None;
    }
    let version = release_version(binary).or_else(|| probe_version(binary))?;
    let major = parse_major(&version)?;
    Some(Runtime {
        path: binary.to_path_buf(),
        major,
        version,
        managed,
    })
}

/// Every Java Rus Launcher knows of: its own downloads first, then the system's.
pub fn discover(runtimes_dir: &Path) -> Vec<Runtime> {
    let mut found: Vec<Runtime> = Vec::new();
    let mut push = |runtime: Option<Runtime>| {
        if let Some(runtime) = runtime {
            if !found.iter().any(|r| r.path == runtime.path) {
                found.push(runtime);
            }
        }
    };
    if let Ok(entries) = std::fs::read_dir(runtimes_dir) {
        for entry in entries.flatten() {
            if let Some(binary) = binary_in(&entry.path()) {
                push(inspect(&binary, true));
            }
        }
    }
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        if let Some(binary) = binary_in(Path::new(&home)) {
            push(inspect(&binary, false));
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                for vendor in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft", "Amazon Corretto", "Programs\\Eclipse Adoptium"] {
                    roots.push(base.join(vendor));
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        roots.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
    } else {
        roots.push(PathBuf::from("/usr/lib/jvm"));
        roots.push(PathBuf::from("/usr/lib64/jvm"));
        roots.push(PathBuf::from("/opt/java"));
        if let Some(home) = crate::paths::home_dir() {
            roots.push(home.join(".sdkman/candidates/java"));
            roots.push(home.join(".jdks"));
        }
    }
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for entry in entries.flatten() {
            if let Some(binary) = binary_in(&entry.path()) {
                push(inspect(&binary, false));
            }
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(java_name());
            if candidate.is_file() {
                let real = std::fs::canonicalize(&candidate).unwrap_or(candidate);
                push(inspect(&real, false));
            }
        }
    }
    found
}

/// The best runtime for a major: an exact match, Rus's own first.
pub fn pick(runtimes: &[Runtime], major: u32) -> Option<&Runtime> {
    runtimes
        .iter()
        .filter(|r| r.major == major)
        .max_by_key(|r| (r.managed, r.version.clone()))
}

#[derive(Debug, Clone, Deserialize)]
struct ListedRuntime {
    manifest: Artifact,
    version: ListedVersion,
}

#[derive(Debug, Clone, Deserialize)]
struct ListedVersion {
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Artifact {
    url: String,
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct RuntimeManifest {
    files: BTreeMap<String, RuntimeFile>,
}

#[derive(Debug, Clone, Deserialize)]
struct RuntimeFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    executable: bool,
    #[serde(default)]
    downloads: Option<RuntimeDownloads>,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RuntimeDownloads {
    raw: Artifact,
}

/// Downloads Mojang's runtime `component` into `runtimes/<component>` and
/// returns it. Files already present and matching are kept.
pub fn install(runtimes_dir: &Path, component: &str, cache: &Cache, progress: &Progress) -> Result<Runtime> {
    let platform = platform_key()
        .ok_or_else(|| Error::Other("Mojang publishes no Java for this kind of computer. Install Java yourself and pick it in Settings.".into()))?;
    progress.set_stage(format!("Finding Java ({component})"), 0);
    let all: BTreeMap<String, BTreeMap<String, Vec<ListedRuntime>>> =
        cache.json("java", RUNTIMES_URL, Duration::from_secs(6 * 3600))?;
    let listed = all
        .get(platform)
        .and_then(|components| components.get(component))
        .and_then(|list| list.first())
        .ok_or_else(|| Error::Other(format!("Mojang has no {component} for this system.")))?;
    let manifest_bytes = crate::http::get_bytes(&listed.manifest.url)?;
    if let Some(sha1) = &listed.manifest.sha1 {
        crate::hash::check("Java manifest", sha1, &crate::hash::sha1_bytes(&manifest_bytes))?;
    }
    let manifest: RuntimeManifest = serde_json::from_slice(&manifest_bytes)?;
    let home = runtimes_dir.join(component);
    let mut downloads = Vec::new();
    let mut executables = Vec::new();
    let mut links = Vec::new();
    for (name, file) in &manifest.files {
        if name.contains("..") {
            continue;
        }
        let path = home.join(name);
        match file.kind.as_str() {
            "directory" => {
                std::fs::create_dir_all(&path).at(&path)?;
            }
            "file" => {
                if let Some(d) = &file.downloads {
                    downloads.push(
                        Download::new(&d.raw.url, &path)
                            .sha1(d.raw.sha1.as_deref())
                            .size(d.raw.size),
                    );
                    if file.executable {
                        executables.push(path);
                    }
                }
            }
            "link" => {
                if let Some(target) = &file.target {
                    links.push((path, target.clone()));
                }
            }
            _ => {}
        }
    }
    progress.set_stage(format!("Downloading Java {}", listed.version.name), 0);
    crate::http::download_all(&downloads, 8, progress)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in &executables {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
        }
        for (path, target) in &links {
            if !path.exists() {
                let _ = std::os::unix::fs::symlink(target, path);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (&executables, &links);
    }
    let binary = binary_in(&home)
        .ok_or_else(|| Error::Other(format!("The Java download for {component} has no java binary.")))?;
    let _ = std::fs::write(home.join(".rus-version"), &listed.version.name);
    let major = parse_major(&listed.version.name).unwrap_or(0);
    Ok(Runtime {
        path: binary,
        major,
        version: listed.version.name.clone(),
        managed: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn majors() {
        assert_eq!(parse_major("1.8.0_402"), Some(8));
        assert_eq!(parse_major("21.0.2"), Some(21));
        assert_eq!(parse_major("\"17.0.9\""), Some(17));
        assert_eq!(parse_major("25"), Some(25));
        assert_eq!(parse_major("25-ea+3"), Some(25));
        assert_eq!(parse_major("x"), None);
    }

    #[test]
    fn components() {
        assert_eq!(component_for(8), "jre-legacy");
        assert_eq!(component_for(16), "java-runtime-alpha");
        assert_eq!(component_for(17), "java-runtime-gamma");
        assert_eq!(component_for(21), "java-runtime-delta");
        assert_eq!(component_for(25), "java-runtime-epsilon");
    }

    #[test]
    fn reads_release_file() {
        let dir = std::env::temp_dir().join(format!("rus-java-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let java = bin.join(java_name());
        std::fs::write(&java, b"").unwrap();
        std::fs::write(dir.join("release"), "JAVA_VERSION=\"21.0.5\"\n").unwrap();
        let runtime = inspect(&java, true).unwrap();
        assert_eq!(runtime.major, 21);
        assert_eq!(binary_in(&dir), Some(java.clone()));
        let list = vec![
            runtime.clone(),
            Runtime { path: "/x".into(), major: 17, version: "17".into(), managed: false },
        ];
        assert_eq!(pick(&list, 21).map(|r| r.major), Some(21));
        assert!(pick(&list, 8).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
