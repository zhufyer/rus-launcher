//! Updating Rus Launcher itself from its GitHub releases.
//!
//! On Linux and macOS a running file can be replaced: the new build takes the
//! old name, the old inode lives until the process exits, and the new build
//! starts. Windows locks a running .exe, so a tiny script waits for us to
//! exit, moves the file and starts it again.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, IoContext, Result};
use crate::hash::Algo;
use crate::http::Download;
use crate::task::Progress;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub published: String,
    pub asset: Option<Asset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// GitHub's own SHA-256 of the file, when it publishes one.
    pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// The file name CI publishes for this machine.
pub fn asset_name() -> &'static str {
    if cfg!(windows) {
        "rus-launcher-windows-x86_64.exe"
    } else if cfg!(target_os = "macos") {
        "rus-launcher-macos-aarch64.dmg"
    } else {
        "rus-launcher-linux-x86_64"
    }
}

/// "v0.4.3" against "0.5.0": numbers compared part by part.
pub fn newer(tag: &str, current: &str) -> bool {
    let numbers = |value: &str| -> Vec<u32> {
        value
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .split(['.', '-'])
            .map(|p| p.trim().parse().unwrap_or(0))
            .collect()
    };
    numbers(tag) > numbers(current)
}

pub fn version_label(tag: &str) -> String {
    tag.trim_start_matches(['v', 'V']).to_string()
}

fn parse_release(release: GhRelease) -> Option<Release> {
    if release.draft || release.prerelease {
        return None;
    }
    let want = asset_name();
    let asset = release.assets.iter().find(|a| a.name == want).map(|a| Asset {
        name: a.name.clone(),
        url: a.browser_download_url.clone(),
        size: a.size,
        sha256: a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(str::to_string),
    });
    let notes = release
        .body
        .unwrap_or_default()
        .lines()
        .filter(|line| {
            let t = line.trim_start();
            t.starts_with("- ") || t.starts_with("* ") || t.starts_with("### ")
        })
        .take(8)
        .collect::<Vec<_>>()
        .join("\n");
    Some(Release {
        name: release.name.unwrap_or_else(|| release.tag_name.clone()),
        tag: release.tag_name,
        notes,
        published: release.published_at.unwrap_or_default(),
        asset,
    })
}

/// The newest published release, if any.
pub fn latest() -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", crate::REPOSITORY);
    match crate::http::get_json_with::<GhRelease>(&url, &[("Accept", "application/vnd.github+json")]) {
        Ok(release) => Ok(parse_release(release)),
        Err(Error::Http { status: 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Downloads a release's build for this machine into `dir`.
pub fn download(release: &Release, dir: &Path, progress: &Progress) -> Result<PathBuf> {
    let asset = release
        .asset
        .as_ref()
        .ok_or_else(|| Error::Other(format!("{} has no build for this machine.", release.tag)))?;
    let path = dir.join(&asset.name);
    let mut item = Download::new(&asset.url, &path).size(Some(asset.size));
    if let Some(sha) = &asset.sha256 {
        item = item.hashed(Algo::Sha256, sha);
    }
    progress.set_stage(format!("Downloading Rus Launcher {}", version_label(&release.tag)), asset.size);
    let _ = std::fs::remove_file(&path);
    crate::http::download(&item, Some(progress))?;
    Ok(path)
}

/// Where the running launcher lives. An AppImage reports itself in $APPIMAGE.
pub fn current() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("APPIMAGE") {
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    std::env::current_exe().ok()
}

/// Puts the download where this copy runs from and starts it. On success
/// the caller should save and exit.
pub fn replace_and_relaunch(downloaded: &Path) -> Result<()> {
    let target = current().ok_or_else(|| Error::Other("Cannot tell where this copy of the launcher lives.".into()))?;
    let target = std::fs::canonicalize(&target).unwrap_or(target);
    let staged = target.with_file_name(format!(
        "{}.new",
        target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "rus-launcher".into())
    ));
    if std::fs::rename(downloaded, &staged).is_err() {
        std::fs::copy(downloaded, &staged).at(&staged)?;
        let _ = std::fs::remove_file(downloaded);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
    }
    swap_and_start(&staged, &target)
}

#[cfg(unix)]
fn swap_and_start(staged: &Path, target: &Path) -> Result<()> {
    std::fs::rename(staged, target).at(target)?;
    let mut command = std::process::Command::new(target);
    command.args(std::env::args_os().skip(1));
    // the new build opens straight into the launcher (no startup logo twice)
    command.env(crate::startup::RESTARTED_ENV, "1");
    command.spawn().map(|_| ()).map_err(|e| Error::Other(format!("The new build did not start ({e}).")))
}

#[cfg(windows)]
fn swap_and_start(staged: &Path, target: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let script = std::env::temp_dir().join("rus-launcher-update.cmd");
    let body = format!(
        "@echo off\r\nping -n 3 127.0.0.1 >nul\r\nmove /Y \"{new}\" \"{old}\"\r\nstart \"\" \"{old}\"\r\ndel \"%~f0\"\r\n",
        new = staged.display(),
        old = target.display()
    );
    std::fs::write(&script, body).at(&script)?;
    // `start` hands cmd's environment to the new build: it opens without the startup logo
    std::process::Command::new("cmd")
        .args(["/C", &script.to_string_lossy()])
        .env(crate::startup::RESTARTED_ENV, "1")
        .creation_flags(0x0800_0000)
        .spawn()
        .map(|_| ())
        .map_err(|e| Error::Other(format!("The update could not start ({e}).")))
}

#[cfg(not(any(unix, windows)))]
fn swap_and_start(_staged: &Path, _target: &Path) -> Result<()> {
    Err(Error::Other("Updating is not available on this system.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(newer("v0.5.1", "0.5.0"));
        assert!(newer("v0.10.0", "0.9.9"));
        assert!(!newer("v0.5.0", "0.5.0"));
        assert!(!newer("v0.4.4", "0.5.0"));
        assert_eq!(version_label("v0.5.0"), "0.5.0");
    }

    #[test]
    fn release_parsing() {
        let gh: GhRelease = serde_json::from_str(&format!(
            r#"{{"tag_name":"v0.5.0","name":"Rus Launcher 0.5.0","body":"intro\n- New library\n- Horizon\n","published_at":"2026-12-30T00:00:00Z",
               "assets":[{{"name":"{}","browser_download_url":"https://x/a","size":10,"digest":"sha256:abcd"}},
                         {{"name":"other","browser_download_url":"https://x/b","size":1}}]}}"#,
            asset_name()
        ))
        .unwrap();
        let release = parse_release(gh).unwrap();
        assert_eq!(release.notes, "- New library\n- Horizon");
        let asset = release.asset.unwrap();
        assert_eq!(asset.sha256.as_deref(), Some("abcd"));
        assert_eq!(asset.size, 10);
        let draft: GhRelease = serde_json::from_str(r#"{"tag_name":"v9","draft":true}"#).unwrap();
        assert!(parse_release(draft).is_none());
    }
}
