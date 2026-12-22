//! Horizon support.
//!
//! [Horizon](https://github.com/horizon-rust/horizon) is Minecraft: Java
//! Edition rewritten in Rust by the Horizon Team (LGPL-3.0-or-later). It ships
//! no Minecraft files: it builds its resources from the player's own copy of
//! the matching vanilla version, and it only plays with a Microsoft account
//! that owns Java Edition.
//!
//! Horizon's documentation says players get the game through Horizon's own
//! launcher, which installs signed game releases, prepares resources, signs
//! in and starts the game, and exposes all of it as a command line
//! (`horizon-launcher --json ...`, docs/launcher-commands.md). So Rus Launcher
//! integrates the supported way:
//!
//! 1. it downloads Horizon's launcher **only from Horizon's GitHub releases**
//!    (`launcher@x.y.z`), checks `SHA256SUMS.sig` (Ed25519 over
//!    `horizon release <tag>\n` + `SHA256SUMS`, the scheme of
//!    crates/horizon-release-sign) against Horizon's published public keys,
//!    then the archive's SHA-256 against the signed list;
//! 2. it installs vanilla 26.4.1 through its own pipeline, so the player's
//!    game files are present for Horizon's preparation;
//! 3. it drives Horizon's launcher CLI: `install latest`, `prepare
//!    --minecraft <game root>`, `account sign-in` (Microsoft device code),
//!    `instance create`, `play --instance`, and `mods ...` for Horizon mods.
//!
//! Rus Launcher does not rebrand, modify or redistribute Horizon. Game
//! releases are downloaded and verified by Horizon's own launcher.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::error::{Error, IoContext, Result};
use crate::hash::Algo;
use crate::http::Download;
use crate::task::Progress;

pub const REPOSITORY: &str = "horizon-rust/horizon";
pub const WEBSITE: &str = "https://playhorizon.dev";
pub const MODS_PAGE: &str = "https://playhorizon.dev/mods";
pub const LICENSE: &str = "LGPL-3.0-or-later";

/// The Minecraft versions Horizon plays. Horizon targets one vanilla version
/// at a time; this is the one its README names.
pub const GAME_VERSIONS: &[&str] = &["26.4.1"];
pub const GAME_VERSION: &str = "26.4.1";

/// Horizon's public signing keys, copied from
/// crates/horizon-release-sign/release-keys.txt and roles-1.json ("launcher").
/// Base64 Ed25519, 32 bytes each.
pub const TRUSTED_KEYS: &[&str] = &[
    "MU4oiIQcCxkZvbwSjjXs7SySCuM6ywRQ3nGaJYZG0gw=",
    "m++JJAsVOqwwVfOArWR4yvwctB7mxJbeapvFs2ZcUfw=",
    "c8R3Lgnm6KWN7OOYhVljnO4OPzEPIk8UpoRjc5QuPwI=",
];

/// Horizon's attribution, shown in About and on Horizon instances.
pub const NOTICE: &str = "Horizon is made by the Horizon Team and its contributors and released under the GNU LGPL, version 3 or later. Rus Launcher installs Horizon's own launcher from Horizon's official GitHub releases and does not modify it. NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.";

/// The launcher archive Horizon publishes for this machine.
pub fn platform_asset() -> Option<&'static str> {
    if cfg!(windows) {
        if cfg!(target_arch = "aarch64") {
            Some("horizon-launcher-windows-arm64.zip")
        } else {
            Some("horizon-launcher-windows-x64.zip")
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            Some("horizon-launcher-macos-arm64.zip")
        } else {
            Some("horizon-launcher-macos-x64.zip")
        }
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("horizon-launcher-linux-x86_64.tar.gz")
    } else {
        None
    }
}

/// Whether Horizon publishes a launcher for this machine at all.
pub fn available_here() -> bool {
    platform_asset().is_some()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherRelease {
    pub tag: String,
    pub version: String,
    pub published: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sums_url: String,
    pub sig_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// The newest `launcher@x.y.z` release that has a build for `asset`.
fn pick_release(releases: Vec<GhRelease>, asset: &str) -> Option<LauncherRelease> {
    releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = r.tag_name.strip_prefix("launcher@")?.to_string();
            let file = r.assets.iter().find(|a| a.name == asset)?;
            let sums = r.assets.iter().find(|a| a.name == "SHA256SUMS")?;
            let sig = r.assets.iter().find(|a| a.name == "SHA256SUMS.sig")?;
            // only github.com download addresses of Horizon's own repository
            let official = format!("https://github.com/{REPOSITORY}/releases/download/");
            if ![&file.browser_download_url, &sums.browser_download_url, &sig.browser_download_url]
                .iter()
                .all(|u| u.starts_with(&official))
            {
                return None;
            }
            Some(LauncherRelease {
                tag: r.tag_name.clone(),
                version,
                published: r.published_at.clone().unwrap_or_default(),
                asset_name: file.name.clone(),
                asset_url: file.browser_download_url.clone(),
                asset_size: file.size,
                sums_url: sums.browser_download_url.clone(),
                sig_url: sig.browser_download_url.clone(),
            })
        })
        .max_by(|a, b| {
            crate::versions::GameVersion::parse(&a.version).cmp(&crate::versions::GameVersion::parse(&b.version))
        })
}

/// Asks GitHub for Horizon's newest launcher release for this machine.
pub fn latest_launcher() -> Result<LauncherRelease> {
    let asset = platform_asset().ok_or_else(|| Error::Other("Horizon publishes no launcher for this kind of computer.".into()))?;
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=40");
    let releases: Vec<GhRelease> = crate::http::get_json_with(&url, &[("Accept", "application/vnd.github+json")])?;
    pick_release(releases, asset).ok_or_else(|| Error::Other("Horizon has no launcher release for this computer right now.".into()))
}

fn keys() -> Vec<ed25519_dalek::VerifyingKey> {
    TRUSTED_KEYS
        .iter()
        .filter_map(|k| base64::engine::general_purpose::STANDARD.decode(k).ok())
        .filter_map(|bytes| <[u8; 32]>::try_from(bytes.as_slice()).ok())
        .filter_map(|bytes| ed25519_dalek::VerifyingKey::from_bytes(&bytes).ok())
        .collect()
}

/// `horizon release <tag>\n` followed by the checksum list: what the signature covers.
pub fn signed_message(tag: &str, sums: &[u8]) -> Vec<u8> {
    let mut message = format!("horizon release {tag}\n").into_bytes();
    message.extend_from_slice(sums);
    message
}

/// Checks that one of Horizon's keys signed `sums` for `tag` and returns the
/// `(file, sha256)` pairs.
pub fn verify_sums(tag: &str, sums: &[u8], signatures: &str) -> Result<Vec<(String, String)>> {
    verify_sums_with(tag, sums, signatures, &keys())
}

pub fn verify_sums_with(
    tag: &str,
    sums: &[u8],
    signatures: &str,
    keys: &[ed25519_dalek::VerifyingKey],
) -> Result<Vec<(String, String)>> {
    let message = signed_message(tag, sums);
    let signed = signatures
        .lines()
        .filter_map(|line| base64::engine::general_purpose::STANDARD.decode(line.trim()).ok())
        .filter_map(|bytes| ed25519_dalek::Signature::from_slice(&bytes).ok())
        .any(|signature| keys.iter().any(|key| key.verify_strict(&message, &signature).is_ok()));
    if !signed {
        return Err(Error::Signature(format!(
            "Horizon's {tag} is not signed with Horizon's release key, so it was not installed."
        )));
    }
    let text = std::str::from_utf8(sums).map_err(|_| Error::Parse("SHA256SUMS is not text.".into()))?;
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let (hex, name) = line
                .split_once(' ')
                .ok_or_else(|| Error::Parse(format!("SHA256SUMS line {line:?} is broken.")))?;
            let name = name.trim_start_matches([' ', '*']);
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) || name.is_empty() {
                return Err(Error::Parse(format!("SHA256SUMS line {line:?} is broken.")));
            }
            Ok((name.to_string(), hex.to_ascii_lowercase()))
        })
        .collect()
}

/// A Horizon launcher on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    pub tag: String,
    pub exe: PathBuf,
    pub sha256: String,
}

fn current_file(dir: &Path) -> PathBuf {
    dir.join("launcher").join("current.json")
}

/// The launcher Rus installed earlier, if it is still there.
pub fn installed(dir: &Path) -> Option<Installed> {
    let text = std::fs::read_to_string(current_file(dir)).ok()?;
    let found: Installed = serde_json::from_str(&text).ok()?;
    found.exe.is_file().then_some(found)
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "horizon-launcher.exe"
    } else {
        "horizon-launcher"
    }
}

fn find_exe(dir: &Path) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case(exe_name())) {
                return Some(path);
            }
        }
    }
    None
}

fn extract(archive: &Path, name: &str, target: &Path) -> Result<()> {
    std::fs::create_dir_all(target).at(target)?;
    if name.ends_with(".zip") {
        let file = std::fs::File::open(archive).at(archive)?;
        let mut zip = zip::ZipArchive::new(file)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let Some(rel) = entry.enclosed_name() else { continue };
            let dest = target.join(rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&dest).at(&dest)?;
                continue;
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).at(parent)?;
            }
            let mut out = std::fs::File::create(&dest).at(&dest)?;
            std::io::copy(&mut entry, &mut out).at(&dest)?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(mode));
            }
        }
        Ok(())
    } else {
        let file = std::fs::File::open(archive).at(archive)?;
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
        for entry in tar.entries().at(archive)? {
            let mut entry = entry.at(archive)?;
            // unpack_in refuses paths that leave the target
            entry.unpack_in(target).at(target)?;
        }
        Ok(())
    }
}

/// Downloads, verifies and unpacks Horizon's launcher into `dir/launcher/<version>`.
pub fn install_launcher(dir: &Path, release: &LauncherRelease, progress: &Progress) -> Result<Installed> {
    if let Some(found) = installed(dir) {
        if found.tag == release.tag {
            return Ok(found);
        }
    }
    progress.set_stage("Checking Horizon's signature", 0);
    let sums = crate::http::get_bytes_limited(&release.sums_url, 1 << 20)?;
    let sig = crate::http::get_text(&release.sig_url)?;
    let list = verify_sums(&release.tag, &sums, &sig)?;
    let expected = list
        .iter()
        .find(|(name, _)| *name == release.asset_name)
        .map(|(_, hex)| hex.clone())
        .ok_or_else(|| Error::Signature(format!("{} is not in Horizon's signed list.", release.asset_name)))?;
    let downloads = dir.join("downloads");
    let archive = downloads.join(&release.asset_name);
    progress.set_stage(format!("Downloading Horizon launcher {}", release.version), release.asset_size);
    crate::http::download(
        &Download::new(&release.asset_url, &archive)
            .hashed(Algo::Sha256, &expected)
            .size(Some(release.asset_size)),
        Some(progress),
    )?;
    progress.set_stage("Unpacking Horizon launcher", 0);
    let target = dir.join("launcher").join(&release.version);
    if target.exists() {
        let _ = std::fs::remove_dir_all(&target);
    }
    extract(&archive, &release.asset_name, &target)?;
    let exe = find_exe(&target).ok_or_else(|| Error::Other("Horizon's launcher archive has no launcher in it.".into()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
    }
    let found = Installed {
        version: release.version.clone(),
        tag: release.tag.clone(),
        exe,
        sha256: expected,
    };
    let bytes = serde_json::to_vec_pretty(&found)?;
    crate::paths::write_atomic(&current_file(dir), &bytes).at(dir)?;
    let _ = std::fs::remove_file(&archive);
    Ok(found)
}

/* --------------------------------------------------------------- the CLI */

/// Horizon's launcher, driven through its documented command line.
#[derive(Debug, Clone)]
pub struct Cli {
    pub exe: PathBuf,
}

/// An account signed in to Horizon's launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    pub selected: bool,
}

/// A Horizon game version installed by Horizon's launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameVersion {
    pub tag: String,
    pub prepared: bool,
    pub selected: bool,
}

/// A mod in Horizon's catalogue or installed in an instance.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HorizonMod {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub author: String,
    pub downloads: u64,
    pub page: String,
    pub version: String,
    pub support: String,
}

impl HorizonMod {
    fn from_json(v: &serde_json::Value) -> Self {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        HorizonMod {
            id: s("id"),
            slug: {
                let slug = s("slug");
                if slug.is_empty() {
                    s("id")
                } else {
                    slug
                }
            },
            title: s("title"),
            summary: {
                let summary = s("summary");
                if summary.is_empty() {
                    s("description")
                } else {
                    summary
                }
            },
            author: s("author"),
            downloads: v.get("downloads").and_then(|x| x.as_u64()).unwrap_or(0),
            page: s("page"),
            version: {
                let n = s("number");
                if n.is_empty() {
                    s("version")
                } else {
                    n
                }
            },
            support: s("support"),
        }
    }
}

/// Which catalogue to search for Horizon content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModSource {
    /// Horizon's own reviewed registry (.hmod).
    Horizon,
    /// Java mods on Modrinth, ported by Horizon's launcher when possible.
    Modrinth,
}

impl ModSource {
    fn arg(self) -> &'static str {
        match self {
            ModSource::Horizon => "horizon",
            ModSource::Modrinth => "modrinth",
        }
    }
}

/// "To sign in, open https://microsoft.com/link in a browser and enter the code ABCD1234"
pub fn parse_device_code(line: &str) -> Option<(String, String)> {
    let start = line.find("open ")? + 5;
    let rest = &line[start..];
    let (link, tail) = rest.split_once(" in a browser")?;
    let code = tail.rsplit(' ').next()?.trim().trim_end_matches('.');
    if link.starts_with("http") && !code.is_empty() {
        Some((link.trim().to_string(), code.to_string()))
    } else {
        None
    }
}

/// `versions --installed` text: "* v2026.12.20  prepared" / "  tag  not prepared".
pub fn parse_installed(text: &str) -> Vec<GameVersion> {
    text.lines()
        .filter_map(|line| {
            if line.trim().is_empty() || line.starts_with("No version") {
                return None;
            }
            let selected = line.starts_with('*');
            let rest = line.get(2..)?.trim();
            let (tag, state) = rest.split_once("  ").unwrap_or((rest, ""));
            let state = state.trim();
            Some(GameVersion {
                tag: tag.trim().to_string(),
                prepared: state.starts_with("prepared"),
                selected,
            })
        })
        .collect()
}

impl Cli {
    pub fn new(exe: impl Into<PathBuf>) -> Self {
        Self { exe: exe.into() }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.exe);
        command.stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        command
    }

    /// Runs a command to the end, streaming its stderr into `progress` as detail.
    fn run(&self, args: &[&str], progress: Option<&Progress>) -> Result<String> {
        let mut child = self
            .command()
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Other(format!("Horizon's launcher would not start ({e}).")))?;
        let stderr = child.stderr.take();
        let progress_owned = progress.cloned();
        let reader = std::thread::spawn(move || {
            let mut last = Vec::new();
            if let Some(stderr) = stderr {
                for line in BufReader::new(stderr).lines().map_while(|l| l.ok()) {
                    let line = line.trim().to_string();
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(p) = &progress_owned {
                        p.set_detail(line.clone());
                    }
                    last.push(line);
                    if last.len() > 20 {
                        last.remove(0);
                    }
                }
            }
            last
        });
        let mut out = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = stdout.read_to_string(&mut out);
        }
        let status = child.wait().at(&self.exe)?;
        let tail = reader.join().unwrap_or_default();
        if !status.success() {
            let why = tail.last().cloned().unwrap_or_else(|| format!("exit {status}"));
            return Err(Error::Other(format!("Horizon: {why}")));
        }
        Ok(out)
    }

    fn run_json(&self, args: &[&str], progress: Option<&Progress>) -> Result<serde_json::Value> {
        let mut full = vec!["--json"];
        full.extend_from_slice(args);
        let out = self.run(&full, progress)?;
        serde_json::from_str(out.trim()).map_err(|e| Error::Parse(format!("Horizon's launcher answered something unexpected ({e}).")))
    }

    pub fn installed_versions(&self) -> Result<Vec<GameVersion>> {
        Ok(parse_installed(&self.run(&["versions", "--installed"], None)?))
    }

    /// Installs a Horizon game release ("latest" or a tag). Horizon's launcher
    /// verifies the release's signature itself.
    pub fn install(&self, tag: &str, progress: &Progress) -> Result<String> {
        let value = self.run_json(&["install", tag], Some(progress))?;
        Ok(value.get("installed").and_then(|v| v.as_str()).unwrap_or(tag).to_string())
    }

    /// Prepares the game's resources from the vanilla files in `minecraft_dir`.
    pub fn prepare(&self, minecraft_dir: &Path, progress: &Progress) -> Result<()> {
        let dir = minecraft_dir.to_string_lossy().to_string();
        self.run(&["prepare", "--minecraft", &dir], Some(progress)).map(|_| ())
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let value = self.run_json(&["account", "list"], None)?;
        Ok(value
            .get("accounts")
            .and_then(|a| a.as_array())
            .map(|list| {
                list.iter()
                    .map(|a| Account {
                        name: a["name"].as_str().unwrap_or("").to_string(),
                        uuid: a["uuid"].as_str().unwrap_or("").to_string(),
                        selected: a["selected"].as_bool().unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Starts the Microsoft device-code sign-in. The returned child prints
    /// the link and code on stderr ([`parse_device_code`]) and exits once
    /// the player approved it in the browser.
    pub fn start_sign_in(&self) -> Result<std::process::Child> {
        self.command()
            .args(["account", "sign-in"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Other(format!("Horizon's launcher would not start ({e}).")))
    }

    /// Instance names in Horizon's launcher.
    pub fn instances(&self) -> Result<Vec<String>> {
        let value = self.run_json(&["instance", "list"], None)?;
        Ok(value
            .as_array()
            .map(|list| list.iter().filter_map(|i| i["name"].as_str().map(str::to_string)).collect())
            .unwrap_or_default())
    }

    pub fn ensure_instance(&self, name: &str) -> Result<()> {
        if self.instances()?.iter().any(|n| n == name) {
            return Ok(());
        }
        self.run_json(&["instance", "create", name], None).map(|_| ())
    }

    /// The command that plays an instance; the process stays attached while the game runs.
    pub fn play_command(&self, instance: &str, server: Option<&str>, world: Option<&str>) -> Command {
        let mut command = self.command();
        command.args(["play", "--instance", instance]);
        if let Some(server) = server {
            command.args(["--server", server]);
        }
        if let Some(world) = world {
            command.args(["--world", world]);
        }
        command
    }

    pub fn search_mods(&self, text: &str, source: ModSource, instance: Option<&str>) -> Result<Vec<HorizonMod>> {
        let mut args = vec!["mods", "search", "--kind", "mod", "--source", source.arg()];
        if let Some(i) = instance {
            args.extend(["--instance", i]);
        }
        if !text.trim().is_empty() {
            args.push(text.trim());
        }
        let value = self.run_json(&args, None)?;
        Ok(value.as_array().map(|l| l.iter().map(HorizonMod::from_json).collect()).unwrap_or_default())
    }

    pub fn installed_mods(&self, instance: &str) -> Result<Vec<HorizonMod>> {
        let value = self.run_json(&["mods", "list", "--instance", instance], None)?;
        Ok(value.as_array().map(|l| l.iter().map(HorizonMod::from_json).collect()).unwrap_or_default())
    }

    pub fn install_mod(&self, slug: &str, source: ModSource, instance: &str, progress: &Progress) -> Result<()> {
        self.run_json(&["mods", "install", slug, "--source", source.arg(), "--instance", instance], Some(progress))
            .map(|_| ())
    }

    pub fn remove_mod(&self, slug: &str, instance: &str) -> Result<()> {
        self.run(&["mods", "remove", slug, "--instance", instance], None).map(|_| ())
    }

    /// Asks Horizon's launcher to update the game and itself.
    pub fn update(&self, progress: &Progress) -> Result<()> {
        self.run(&["update"], Some(progress)).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn trusted_keys_parse() {
        assert_eq!(keys().len(), TRUSTED_KEYS.len());
    }

    #[test]
    fn real_launcher_release_signature_verifies() {
        // launcher@0.2.112's published SHA256SUMS and SHA256SUMS.sig, verbatim
        let sums = "f97099e7dede97d73c6275f6eca240f4840342352c66baa54c598914408c0ae3  horizon-launcher-linux-x86_64.AppImage\n\
9867dd519aaf4060c93443b2db400c4eee371712726fc1f0f9fba5492749b521  horizon-launcher-linux-x86_64.tar.gz\n\
335c275a57ac4a2cc31af33fa3e96f42ca6f7503c11a0a93a8665fdff584df83  horizon-launcher-macos-arm64.dmg\n\
ef86d9de07010d7565ba6adc5c46f04f4f73060a93fb15808a3b8e235c36a2ed  horizon-launcher-macos-arm64.zip\n\
4d97677dec4e77bd88c3845a2d777db8ab3836cd9b38582c27543f3885f71911  horizon-launcher-macos-x64.dmg\n\
0367233a699baec8c513eda4fa32b203eeeaf1e43ff55b26b8197ddcdd18a628  horizon-launcher-macos-x64.zip\n\
4f7a5335d8151b0b63e489cc63f94a6c007242eb85f21985e40183c5ce006389  horizon-launcher-setup-arm64.exe\n\
a9c884f6238b3423cf183cf503eb624e0880a121764c8126664c2791241b58ed  horizon-launcher-setup.exe\n\
52351b0ef6b73c4027affa92a4be67e8868f6307fed50b64039d2c30d1df5014  horizon-launcher-windows-arm64.zip\n\
dab8f819956ae0d1e556fb494ede733ff5adb984dfb21d168be7eda4d88605c8  horizon-launcher-windows-x64.zip\n";
        let sig = "NIRxf6+vilF7ZHLBUpbO212Iv434rAUmesHVdjS9LOxJGsly8yplqTL8/9dCdYp3ins/hluoaBpJBG5ZZOpaAQ==\n";
        let list = verify_sums("launcher@0.2.112", sums.as_bytes(), sig).unwrap();
        assert_eq!(list.len(), 10);
        assert!(list.contains(&(
            "horizon-launcher-windows-x64.zip".to_string(),
            "dab8f819956ae0d1e556fb494ede733ff5adb984dfb21d168be7eda4d88605c8".to_string()
        )));
        // signed for another tag: refused
        assert!(matches!(verify_sums("launcher@0.2.111", sums.as_bytes(), sig), Err(Error::Signature(_))));
        // one byte changed: refused
        let tampered = sums.replacen("dab8", "dab9", 1);
        assert!(verify_sums("launcher@0.2.112", tampered.as_bytes(), sig).is_err());
    }

    #[test]
    fn own_key_round_trip() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let sums = b"0000000000000000000000000000000000000000000000000000000000000000  a.zip\n";
        let signature = key.sign(&signed_message("launcher@1.0.0", sums));
        let line = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());
        let list = verify_sums_with("launcher@1.0.0", sums, &format!("garbage\n{line}\n"), &[key.verifying_key()]).unwrap();
        assert_eq!(list[0].0, "a.zip");
        assert!(verify_sums("launcher@1.0.0", sums, &line).is_err(), "not Horizon's key");
    }

    fn gh(tag: &str, names: &[&str]) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            draft: false,
            published_at: None,
            assets: names
                .iter()
                .map(|n| GhAsset {
                    name: n.to_string(),
                    browser_download_url: format!(
                        "https://github.com/horizon-rust/horizon/releases/download/{}/{n}",
                        tag.replace('@', "%40")
                    ),
                    size: 5,
                })
                .collect(),
        }
    }

    #[test]
    fn picks_newest_launcher_release() {
        let asset = "horizon-launcher-windows-x64.zip";
        let full = [asset, "SHA256SUMS", "SHA256SUMS.sig"];
        let releases = vec![
            gh("nightly", &["horizon-windows-x64.zip", "SHA256SUMS", "SHA256SUMS.sig"]),
            gh("launcher@0.2.9", &full),
            gh("launcher@0.2.112", &full),
            gh("launcher@0.2.113", &[asset, "SHA256SUMS"]),
            gh("sdk-abc", &full),
        ];
        let picked = pick_release(releases, asset).unwrap();
        assert_eq!(picked.tag, "launcher@0.2.112");
        assert_eq!(picked.version, "0.2.112");
        // a download address outside Horizon's repository is never used
        let mut evil = gh("launcher@0.3.0", &full);
        evil.assets[0].browser_download_url = "https://horizonlauncher.net/x.zip".into();
        assert!(pick_release(vec![evil], asset).is_none());
    }

    #[test]
    fn cli_output_parsing() {
        assert_eq!(
            parse_device_code("To sign in, open https://www.microsoft.com/link in a browser and enter the code ABCD-1234"),
            Some(("https://www.microsoft.com/link".into(), "ABCD-1234".into()))
        );
        assert_eq!(parse_device_code("Signed in as Steve."), None);
        let versions = parse_installed("* v2026.12.20  prepared\n  v2026.12.13  not prepared\n  v2026.12.01  prepared, no sounds (prepare again)\n");
        assert_eq!(versions.len(), 3);
        assert!(versions[0].selected && versions[0].prepared);
        assert!(!versions[1].prepared);
        assert!(versions[2].prepared);
        assert!(parse_installed("No version is installed.").is_empty());
        let m = HorizonMod::from_json(&serde_json::json!({"id": "zoom", "title": "Zoom", "summary": "z", "downloads": 3, "number": "1.2"}));
        assert_eq!(m.slug, "zoom");
        assert_eq!(m.version, "1.2");
    }

    #[test]
    fn extracts_tar_gz_and_finds_exe() {
        let dir = std::env::temp_dir().join(format!("rus-hz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.tar.gz");
        {
            let file = std::fs::File::create(&archive).unwrap();
            let gz = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
            let mut builder = tar::Builder::new(gz);
            let data = b"#!/bin/sh\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, exe_name(), &data[..]).unwrap();
            builder.into_inner().unwrap().finish().unwrap();
        }
        let out = dir.join("out");
        extract(&archive, "x.tar.gz", &out).unwrap();
        assert_eq!(find_exe(&out), Some(out.join(exe_name())));
        assert!(installed(&dir).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
