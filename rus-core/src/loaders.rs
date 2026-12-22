//! Mod loaders: which versions exist, and turning "Fabric on 1.21.4" into a
//! version profile the launch pipeline can run.
//!
//! * Fabric and Quilt publish ready-made profiles on their meta servers.
//! * Forge and NeoForge ship installers that patch the game; we run the
//!   official installer headless against our game root (`--installClient` /
//!   `--install-client`), the same way Prism and the Modrinth App do, and read
//!   the profile it writes. Forge before 1.12.2's new installer is unpacked by
//!   hand from its `install_profile.json`.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::cache::Cache;
use crate::error::{Error, IoContext, Result};
use crate::http::Download;
use crate::instance::Loader;
use crate::mojang::version::{maven_path, VersionJson};
use crate::paths::GameRoot;
use crate::task::Progress;
use crate::versions::GameVersion;

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
pub const FORGE_PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
pub const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";
pub const NEOFORGE_VERSIONS: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

/// Whether a loader can run a game version at all. Used to grey out loader
/// tiles in the New instance window before any network call.
pub fn supports(loader: Loader, game_version: &str) -> bool {
    let v = GameVersion::parse(game_version);
    match loader {
        Loader::Vanilla => true,
        Loader::Fabric | Loader::Quilt => v >= GameVersion::parse("1.14"),
        Loader::Forge => v >= GameVersion::parse("1.7.10"),
        Loader::NeoForge => v >= GameVersion::parse("1.20.2"),
        Loader::Horizon => crate::horizon::GAME_VERSIONS.contains(&game_version),
    }
}

/// The NeoForge version prefix for a game version: 1.21.1 -> "21.1.", 26.4 -> "26.4.0.".
pub fn neoforge_prefix(game_version: &str) -> Option<String> {
    let parts: Vec<&str> = game_version.split('.').collect();
    if parts.first() == Some(&"1") {
        let minor = parts.get(1)?;
        let patch = parts.get(2).copied().unwrap_or("0");
        Some(format!("{minor}.{patch}."))
    } else {
        let major = parts.first()?;
        let minor = parts.get(1).copied().unwrap_or("0");
        let patch = parts.get(2).copied().unwrap_or("0");
        Some(format!("{major}.{minor}.{patch}."))
    }
}

#[derive(Deserialize)]
struct FabricLoaderEntry {
    loader: FabricLoader,
}

#[derive(Deserialize)]
struct FabricLoader {
    version: String,
    #[serde(default)]
    stable: Option<bool>,
}

#[derive(Deserialize)]
struct NeoVersions {
    versions: Vec<String>,
}

#[derive(Deserialize)]
struct ForgePromos {
    promos: std::collections::BTreeMap<String, String>,
}

/// The loader versions published for a game version, newest first.
pub fn versions(loader: Loader, game_version: &str, cache: &Cache) -> Result<Vec<LoaderVersion>> {
    let ttl = Duration::from_secs(1800);
    match loader {
        Loader::Vanilla | Loader::Horizon => Ok(Vec::new()),
        Loader::Fabric | Loader::Quilt => {
            let base = if loader == Loader::Fabric { FABRIC_META } else { QUILT_META };
            let url = format!("{base}/versions/loader/{}", crate::http::encode(game_version));
            let list: Vec<FabricLoaderEntry> = cache.json("loaders", &url, ttl)?;
            Ok(list
                .into_iter()
                .map(|e| {
                    let stable = e
                        .loader
                        .stable
                        .unwrap_or_else(|| !e.loader.version.contains("beta") && !e.loader.version.contains("pre"));
                    LoaderVersion {
                        version: e.loader.version,
                        stable,
                    }
                })
                .collect())
        }
        Loader::NeoForge => {
            let prefix = neoforge_prefix(game_version)
                .ok_or_else(|| Error::Other(format!("NeoForge does not run {game_version}.")))?;
            let list: NeoVersions = cache.json("loaders", NEOFORGE_VERSIONS, ttl)?;
            let mut out: Vec<LoaderVersion> = list
                .versions
                .into_iter()
                .filter(|v| v.starts_with(&prefix))
                .map(|v| LoaderVersion {
                    stable: !v.contains("beta") && !v.contains("alpha"),
                    version: v,
                })
                .collect();
            out.reverse();
            Ok(out)
        }
        Loader::Forge => {
            let promos: ForgePromos = cache.json("loaders", FORGE_PROMOS, ttl)?;
            let mut out = Vec::new();
            for key in ["recommended", "latest"] {
                if let Some(v) = promos.promos.get(&format!("{game_version}-{key}")) {
                    if !out.iter().any(|o: &LoaderVersion| &o.version == v) {
                        out.push(LoaderVersion {
                            version: v.clone(),
                            stable: key == "recommended",
                        });
                    }
                }
            }
            Ok(out)
        }
    }
}

/// The loader version to install: the pinned one, else the newest stable,
/// else the newest at all.
pub fn pick(loader: Loader, game_version: &str, pinned: Option<&str>, cache: &Cache) -> Result<String> {
    if let Some(v) = pinned.filter(|v| !v.is_empty()) {
        return Ok(v.to_string());
    }
    let list = versions(loader, game_version, cache)?;
    list.iter()
        .find(|v| v.stable)
        .or_else(|| list.first())
        .map(|v| v.version.clone())
        .ok_or_else(|| Error::Other(format!("{} has no build for Minecraft {game_version} yet.", loader.label())))
}

/// The profile id a loader install will produce, when it is predictable.
pub fn profile_id(loader: Loader, game_version: &str, loader_version: &str) -> String {
    match loader {
        Loader::Vanilla | Loader::Horizon => game_version.to_string(),
        Loader::Fabric => format!("fabric-loader-{loader_version}-{game_version}"),
        Loader::Quilt => format!("quilt-loader-{loader_version}-{game_version}"),
        Loader::Forge => format!("{game_version}-forge-{loader_version}"),
        Loader::NeoForge => format!("neoforge-{loader_version}"),
    }
}

/// Makes sure the loader profile exists in `versions/`, installing it when
/// needed. Returns the profile id to launch. The vanilla version must
/// already be installed (Forge's installer reads it).
pub fn install(
    root: &GameRoot,
    loader: Loader,
    game_version: &str,
    loader_version: &str,
    java: &Path,
    progress: &Progress,
) -> Result<String> {
    match loader {
        Loader::Vanilla | Loader::Horizon => Ok(game_version.to_string()),
        Loader::Fabric | Loader::Quilt => {
            let id = profile_id(loader, game_version, loader_version);
            let path = root.version_json(&id);
            if path.is_file() && VersionJson::read(&path).is_ok() {
                return Ok(id);
            }
            progress.set_stage(format!("Installing {} {loader_version}", loader.label()), 0);
            let base = if loader == Loader::Fabric { FABRIC_META } else { QUILT_META };
            let url = format!(
                "{base}/versions/loader/{}/{}/profile/json",
                crate::http::encode(game_version),
                crate::http::encode(loader_version)
            );
            let mut profile: VersionJson = crate::http::get_json(&url)?;
            // keep the id we predicted, whatever the meta server calls it
            profile.id = id.clone();
            profile.write(&path)?;
            Ok(id)
        }
        Loader::Forge | Loader::NeoForge => install_forge_like(root, loader, game_version, loader_version, java, progress),
    }
}

fn installer_url(loader: Loader, game_version: &str, loader_version: &str) -> String {
    match loader {
        Loader::NeoForge => format!(
            "{NEOFORGE_MAVEN}/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"
        ),
        _ => {
            let full = format!("{game_version}-{loader_version}");
            // 1.7.10 builds carry the game version twice
            let full = if game_version == "1.7.10" { format!("{full}-1.7.10") } else { full };
            format!("{FORGE_MAVEN}/net/minecraftforge/forge/{full}/forge-{full}-installer.jar")
        }
    }
}

fn read_zip_entry(archive: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let file = std::fs::File::open(archive).at(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let result = match zip.by_name(name) {
        Ok(mut entry) => {
            let mut out = Vec::new();
            entry.read_to_end(&mut out).at(archive)?;
            Some(out)
        }
        Err(_) => None,
    };
    Ok(result)
}

fn install_forge_like(
    root: &GameRoot,
    loader: Loader,
    game_version: &str,
    loader_version: &str,
    java: &Path,
    progress: &Progress,
) -> Result<String> {
    let label = loader.label();
    progress.set_stage(format!("Downloading the {label} installer"), 0);
    let url = installer_url(loader, game_version, loader_version);
    let installer = root.tmp().join(format!("{}-{loader_version}-installer.jar", label.to_ascii_lowercase()));
    if !installer.is_file() {
        crate::http::download(&Download::new(&url, &installer), Some(progress))?;
    }

    // what profile will it write?
    if let Some(bytes) = read_zip_entry(&installer, "version.json")? {
        let profile: VersionJson = serde_json::from_slice(&bytes)?;
        let id = profile.id.clone();
        if root.version_json(&id).is_file() && forge_libraries_present(root, &id) {
            return Ok(id);
        }
        progress.set_stage(format!("Running the {label} installer"), 0);
        progress.set_detail("This takes a minute the first time.");
        ensure_launcher_profiles(&root.root)?;
        run_installer(java, &installer, &root.root, loader)?;
        if !root.version_json(&id).is_file() {
            return Err(Error::Other(format!("The {label} installer finished without writing {id}.")));
        }
        return Ok(id);
    }

    // Forge before the 1.12.2 installer: everything is in install_profile.json
    let bytes = read_zip_entry(&installer, "install_profile.json")?
        .ok_or_else(|| Error::Other(format!("The {label} installer is not one we understand.")))?;
    let doc: serde_json::Value = serde_json::from_slice(&bytes)?;
    let install = doc.get("install").cloned().unwrap_or_default();
    let mut info: VersionJson = serde_json::from_value(doc.get("versionInfo").cloned().unwrap_or_default())?;
    let id = install
        .get("target")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| info.id.clone());
    info.id = id.clone();
    if info.inherits_from.is_none() {
        info.inherits_from = Some(game_version.to_string());
    }
    if info.jar.is_none() {
        info.jar = Some(game_version.to_string());
    }
    for lib in &mut info.libraries {
        if let Some(url) = &lib.url {
            if url.contains("files.minecraftforge.net") {
                lib.url = Some(format!("{FORGE_MAVEN}/"));
            }
        }
    }
    if let (Some(path), Some(file)) = (
        install.get("path").and_then(|v| v.as_str()),
        install.get("filePath").and_then(|v| v.as_str()),
    ) {
        if let Some(rel) = maven_path(path) {
            let dest = root.libraries().join(rel);
            if !dest.is_file() {
                let jar = read_zip_entry(&installer, file)?
                    .ok_or_else(|| Error::Other(format!("{file} is missing from the {label} installer.")))?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).at(parent)?;
                }
                std::fs::write(&dest, jar).at(&dest)?;
            }
            // that library has no download address of its own
            for lib in &mut info.libraries {
                if lib.name == path {
                    lib.url = None;
                    lib.downloads = Some(crate::mojang::version::LibraryDownloads {
                        artifact: Some(crate::mojang::version::Artifact {
                            path: maven_path(path),
                            sha1: None,
                            size: None,
                            url: Some(String::new()),
                        }),
                        classifiers: None,
                    });
                }
            }
        }
    }
    info.write(&root.version_json(&id))?;
    Ok(id)
}

/// Every library the Forge profile names, present on disk (the installer
/// writes the patched ones itself, so their presence means it ran).
fn forge_libraries_present(root: &GameRoot, id: &str) -> bool {
    let Ok(profile) = VersionJson::read(&root.version_json(id)) else {
        return false;
    };
    let os = crate::mojang::Os::current();
    profile
        .resolve_libraries(&root.libraries(), &os, &crate::mojang::Features::default())
        .iter()
        .all(|lib| lib.path.is_file())
}

/// Forge's installer refuses a folder without the official launcher's file.
pub fn ensure_launcher_profiles(dir: &Path) -> Result<()> {
    let path = dir.join("launcher_profiles.json");
    if !path.is_file() {
        std::fs::create_dir_all(dir).at(dir)?;
        std::fs::write(&path, br#"{"profiles":{},"selectedProfile":"","clientToken":"","authenticationDatabase":{},"launcherVersion":{"name":"rus-launcher","format":21}}"#)
            .at(&path)?;
    }
    Ok(())
}

fn run_installer(java: &Path, installer: &Path, dir: &Path, loader: Loader) -> Result<()> {
    let flags: &[&str] = if loader == Loader::NeoForge {
        &["--install-client", "--installClient"]
    } else {
        &["--installClient", "--install-client"]
    };
    let mut last = String::new();
    for flag in flags {
        let mut command = std::process::Command::new(java);
        command
            .arg("-Djava.awt.headless=true")
            .arg("-jar")
            .arg(installer)
            .arg(flag)
            .arg(dir)
            .current_dir(dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let output = command.output().map_err(|e| Error::Other(format!("Could not start Java for the installer ({e}).")))?;
        if output.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr);
        last = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_string();
    }
    Err(Error::Other(format!("The {} installer failed: {last}", loader.label())))
}

/// The installer download for a loader, exposed for tests and the UI.
pub fn installer_address(loader: Loader, game_version: &str, loader_version: &str) -> Option<String> {
    match loader {
        Loader::Forge | Loader::NeoForge => Some(installer_url(loader, game_version, loader_version)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_matrix() {
        assert!(supports(Loader::Fabric, "1.21.4"));
        assert!(supports(Loader::Fabric, "26.4.1"));
        assert!(!supports(Loader::Fabric, "1.12.2"));
        assert!(supports(Loader::Forge, "1.12.2"));
        assert!(!supports(Loader::Forge, "1.6.4"));
        assert!(supports(Loader::NeoForge, "1.21.1"));
        assert!(!supports(Loader::NeoForge, "1.16.5"));
        assert!(!supports(Loader::NeoForge, "1.20.1"));
        assert!(supports(Loader::Horizon, "26.4.1"));
        assert!(!supports(Loader::Horizon, "1.21.4"));
    }

    #[test]
    fn neoforge_prefixes() {
        assert_eq!(neoforge_prefix("1.21.1").unwrap(), "21.1.");
        assert_eq!(neoforge_prefix("1.21").unwrap(), "21.0.");
        assert_eq!(neoforge_prefix("1.20.4").unwrap(), "20.4.");
        assert_eq!(neoforge_prefix("26.4.1").unwrap(), "26.4.1.");
        assert_eq!(neoforge_prefix("26.4").unwrap(), "26.4.0.");
    }

    #[test]
    fn profile_ids_and_installers() {
        assert_eq!(profile_id(Loader::Fabric, "1.21.4", "0.16.9"), "fabric-loader-0.16.9-1.21.4");
        assert_eq!(profile_id(Loader::Quilt, "1.21.4", "0.27.1"), "quilt-loader-0.27.1-1.21.4");
        assert_eq!(profile_id(Loader::Vanilla, "1.21.4", ""), "1.21.4");
        assert_eq!(
            installer_address(Loader::Forge, "1.20.1", "47.3.0").unwrap(),
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.3.0/forge-1.20.1-47.3.0-installer.jar"
        );
        assert_eq!(
            installer_address(Loader::Forge, "1.7.10", "10.13.4.1614").unwrap(),
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.7.10-10.13.4.1614-1.7.10/forge-1.7.10-10.13.4.1614-1.7.10-installer.jar"
        );
        assert_eq!(
            installer_address(Loader::NeoForge, "1.21.1", "21.1.77").unwrap(),
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.77/neoforge-21.1.77-installer.jar"
        );
        assert!(installer_address(Loader::Fabric, "1.21", "x").is_none());
    }

    #[test]
    fn pinned_version_wins() {
        let cache = Cache::new(std::env::temp_dir().join("rus-loader-cache-unused"));
        assert_eq!(pick(Loader::Fabric, "1.21.4", Some("0.15.0"), &cache).unwrap(), "0.15.0");
    }

    #[test]
    fn launcher_profiles_written_once() {
        let dir = std::env::temp_dir().join(format!("rus-lp-{}", std::process::id()));
        ensure_launcher_profiles(&dir).unwrap();
        let first = std::fs::read(dir.join("launcher_profiles.json")).unwrap();
        assert!(serde_json::from_slice::<serde_json::Value>(&first).is_ok());
        ensure_launcher_profiles(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
