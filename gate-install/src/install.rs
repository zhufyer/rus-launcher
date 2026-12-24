//! What Rus Launcher Setup does on disk. No drawing in here.
//!
//! Everything is per user and needs no administrator rights:
//!
//! * Windows: `%LOCALAPPDATA%\Programs\Rus Launcher`, shortcuts on the desktop
//!   and in the Start menu, and an entry in Apps & features under
//!   `HKCU\...\Uninstall\RusLauncher`.
//! * Linux: `~/.local/lib/rus-launcher`, an application entry in
//!   `~/.local/share/applications` and, when asked, one on the desktop.
//!
//! Every file and shortcut Setup writes is listed in `install.json` beside the
//! launcher, so the uninstaller removes exactly those and nothing else. Game
//! data (instances, worlds, Horizon) lives in Rus Launcher's data folder and is
//! only removed when the player ticks that box.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

#[cfg_attr(not(windows), allow(dead_code))]
pub const PRODUCT: &str = "Rus Launcher";
#[cfg_attr(not(windows), allow(dead_code))]
pub const PUBLISHER: &str = rus_core::STUDIO;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(windows)]
pub const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RusLauncher";
#[cfg(windows)]
const OLD_UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\GateInstall";

#[cfg(windows)]
pub const LAUNCHER_EXE: &str = "rus-launcher.exe";
#[cfg(not(windows))]
pub const LAUNCHER_EXE: &str = "rus-launcher";
#[cfg(windows)]
pub const UNINSTALLER_EXE: &str = "uninstall.exe";
#[cfg(not(windows))]
pub const UNINSTALLER_EXE: &str = "uninstall";
pub const MANIFEST: &str = "install.json";

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
#[cfg_attr(not(windows), allow(dead_code))]
const ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");

/// The launcher this Setup carries, deflated at build time (see build.rs).
const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.deflate"));

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// True when this build carries a launcher. A development build made without
/// `RUS_SETUP_PAYLOAD` does not, and says so instead of installing nothing.
pub fn has_payload() -> bool {
    !PAYLOAD.is_empty()
}

/// What the player chose on the Options page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub dir: PathBuf,
    pub desktop: bool,
    pub start_menu: bool,
    pub horizon: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { dir: default_dir(), desktop: true, start_menu: true, horizon: false }
    }
}

/// What was written, for the uninstaller.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub dir: PathBuf,
    #[serde(default)]
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub shortcuts: Vec<PathBuf>,
    #[serde(default)]
    pub horizon: bool,
}

/// Progress shared with the window: a stage line, a fraction and a log.
#[derive(Debug, Default)]
pub struct Report {
    pub stage: String,
    pub fraction: f32,
    pub log: Vec<String>,
    pub warnings: Vec<String>,
}

pub type Shared = Arc<Mutex<Report>>;

fn set(shared: &Shared, stage: &str, fraction: f32) {
    if let Ok(mut r) = shared.lock() {
        r.stage = stage.to_string();
        r.fraction = fraction;
        r.log.push(stage.to_string());
    }
}

fn warn(shared: &Shared, text: String) {
    if let Ok(mut r) = shared.lock() {
        r.warnings.push(text);
    }
}

/// Where Setup suggests installing.
pub fn default_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("Programs").join(PRODUCT)
    }
    #[cfg(not(windows))]
    {
        home().join(".local/lib/rus-launcher")
    }
}

#[cfg(not(windows))]
fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Refuses folders that would make the uninstaller dangerous: a drive root,
/// the home folder itself, or a system folder.
pub fn check_dir(dir: &Path) -> Result<(), String> {
    if dir.as_os_str().is_empty() {
        return Err("Pick a folder to install into.".into());
    }
    if !dir.is_absolute() {
        return Err("Use a full path, such as the suggested one.".into());
    }
    if dir.parent().is_none() || dir.components().count() < 3 {
        return Err("That folder is too close to the root of the drive. Pick a folder of its own.".into());
    }
    let lower = dir.to_string_lossy().to_lowercase().replace('\\', "/");
    for bad in ["/windows", "/program files", "/usr", "/bin", "/etc", "/system32"] {
        if lower.ends_with(bad) || lower.contains(&format!("{bad}/")) && !lower.contains("/.local/") {
            return Err("That is a system folder. Setup installs for you alone, in a folder you own.".into());
        }
    }
    if dir.is_dir() {
        let foreign = fs::read_dir(dir)
            .map(|entries| {
                entries.flatten().any(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    ![LAUNCHER_EXE, UNINSTALLER_EXE, MANIFEST, "icon.png", "icon.ico"].contains(&name.as_str())
                        && !name.ends_with(".old")
                })
            })
            .unwrap_or(false);
        if foreign {
            return Err("That folder already holds other files. Pick an empty folder or a new one.".into());
        }
    }
    Ok(())
}

/// Inflates the carried launcher.
pub fn payload_bytes() -> Result<Vec<u8>, String> {
    if PAYLOAD.is_empty() {
        return Err("This Setup was built without the launcher inside.".into());
    }
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(PAYLOAD)
        .read_to_end(&mut out)
        .map_err(|e| format!("The package is damaged: {e}"))?;
    Ok(out)
}

/// Writes `bytes` to `path` through a temporary file, so a half-written
/// launcher never sits where the shortcut points. A running launcher on
/// Windows cannot be replaced; that comes back as a clear error.
fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("new");
    fs::write(&tmp, bytes).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    if path.exists() {
        let old = path.with_extension("old");
        let _ = fs::remove_file(&old);
        if fs::rename(path, &old).is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(format!("{} is in use. Close Rus Launcher and try again.", path.display()));
        }
        let _ = fs::remove_file(&old);
    }
    fs::rename(&tmp, path).map_err(|e| format!("Could not place {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// The whole install. Runs on a worker thread.
pub fn install(options: &Options, shared: &Shared) -> Result<Manifest, String> {
    let dir = options.dir.clone();
    check_dir(&dir)?;
    set(shared, "Preparing the folder", 0.04);
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let mut manifest = Manifest { version: VERSION.into(), dir: dir.clone(), ..Default::default() };

    set(shared, "Unpacking Rus Launcher", 0.12);
    let launcher = dir.join(LAUNCHER_EXE);
    let bytes = payload_bytes()?;
    set(shared, "Installing Rus Launcher", 0.35);
    write_replacing(&launcher, &bytes)?;
    manifest.files.push(launcher.clone());

    set(shared, "Adding the uninstaller", 0.5);
    let uninstaller = dir.join(UNINSTALLER_EXE);
    match std::env::current_exe().and_then(fs::read) {
        Ok(me) => {
            if let Err(e) = write_replacing(&uninstaller, &me) {
                warn(shared, e);
            } else {
                manifest.files.push(uninstaller.clone());
            }
        }
        Err(e) => warn(shared, format!("Could not copy the uninstaller: {e}")),
    }
    for (name, bytes) in [("icon.png", ICON_PNG), ("icon.ico", ICON_ICO)] {
        let p = dir.join(name);
        if fs::write(&p, bytes).is_ok() {
            manifest.files.push(p);
        }
    }

    set(shared, "Creating shortcuts", 0.6);
    manifest.shortcuts = shortcuts(&dir, &launcher, &uninstaller, options);
    set(shared, "Registering with the system", 0.68);
    register(&dir, &uninstaller);
    write_manifest(&manifest)?;

    if options.horizon {
        set(shared, "Installing Horizon (from Horizon's GitHub releases)", 0.72);
        match install_horizon(shared) {
            Ok(tag) => {
                manifest.horizon = true;
                if let Ok(mut r) = shared.lock() {
                    r.log.push(format!("Horizon's launcher {tag} installed and verified"));
                }
            }
            Err(e) => warn(
                shared,
                format!("Horizon was not installed: {e} Rus Launcher installs it on the first Horizon play."),
            ),
        }
        write_manifest(&manifest)?;
    }
    set(shared, "Done", 1.0);
    Ok(manifest)
}

fn write_manifest(m: &Manifest) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?;
    fs::write(m.dir.join(MANIFEST), bytes).map_err(|e| format!("Could not write the install record: {e}"))
}

pub fn read_manifest(dir: &Path) -> Option<Manifest> {
    let bytes = fs::read(dir.join(MANIFEST)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Horizon's own launcher, from Horizon's GitHub releases only, verified with
/// Horizon's signing keys and SHA-256 (see `rus_core::horizon`), into the
/// same place Rus Launcher looks for it.
fn install_horizon(shared: &Shared) -> Result<String, String> {
    use rus_core::horizon;
    if !horizon::available_here() {
        return Err("Horizon publishes no launcher for this computer.".into());
    }
    let data = rus_core::paths::data_dir().ok_or("There is no home folder.")?;
    let state = rus_core::state::State::load(&data);
    let root = state.game_root(&data);
    let release = horizon::latest_launcher().map_err(|e| e.to_string())?;
    let progress = rus_core::task::Progress::default();
    let watch = progress.clone();
    let shared2 = shared.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop2 = stop.clone();
    let ticker = std::thread::spawn(move || {
        while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
            let f = watch.fraction().unwrap_or(0.0);
            if let Ok(mut r) = shared2.lock() {
                r.fraction = 0.72 + 0.26 * f;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    let result = horizon::install_launcher(&root.horizon(), &release, &progress);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = ticker.join();
    result.map(|i| i.tag).map_err(|e| e.to_string())
}

/* ------------------------------------------------------------ shortcuts */

#[cfg(windows)]
fn quiet(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(windows)]
fn ps_quote(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

#[cfg(windows)]
fn special_folder(name: &str) -> Option<PathBuf> {
    let out = quiet(Command::new("powershell").args([
        "-NoProfile",
        "-Command",
        &format!("[Environment]::GetFolderPath('{name}')"),
    ]))
    .output()
    .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!text.is_empty()).then(|| PathBuf::from(text))
}

#[cfg(windows)]
fn shortcuts(dir: &Path, launcher: &Path, _uninstaller: &Path, o: &Options) -> Vec<PathBuf> {
    let mut made = Vec::new();
    let mut links = Vec::new();
    if o.desktop {
        if let Some(desk) = special_folder("Desktop") {
            links.push(desk.join("Rus Launcher.lnk"));
        }
    }
    if o.start_menu {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            links.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Rus Launcher.lnk"));
        }
    }
    // shortcuts the old Gate Install left
    let mut old = Vec::new();
    if let Some(desk) = special_folder("Desktop") {
        old.push(desk.join("Gate Install.lnk"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        old.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Gate Install.lnk"));
    }
    for p in old {
        let _ = fs::remove_file(p);
    }
    let mut script = String::from("$ws = New-Object -ComObject WScript.Shell\n");
    for link in &links {
        script.push_str(&format!(
            "$s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.IconLocation = '{},0'; $s.Description = 'Rus Launcher'; $s.Save()\n",
            ps_quote(link),
            ps_quote(launcher),
            ps_quote(dir),
            ps_quote(&dir.join("icon.ico"))
        ));
    }
    if links.is_empty() {
        return made;
    }
    let file = dir.join("setup-shortcuts.ps1");
    if fs::write(&file, script).is_ok() {
        let _ = quiet(Command::new("powershell").args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &file.to_string_lossy(),
        ]))
        .output();
        let _ = fs::remove_file(&file);
    }
    for link in links {
        if link.exists() {
            made.push(link);
        }
    }
    made
}

#[cfg(not(windows))]
fn desktop_entry(dir: &Path, launcher: &Path, uninstaller: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Rus Launcher\nGenericName=Minecraft launcher\nComment=Minecraft launcher by Zhufyer Play\nExec=\"{exe}\"\nPath={dir}\nIcon={icon}\nTerminal=false\nCategories=Game;\nStartupWMClass=rus-launcher\nActions=uninstall;\n\n[Desktop Action uninstall]\nName=Uninstall Rus Launcher\nExec=\"{un}\" --uninstall\n",
        exe = launcher.display(),
        dir = dir.display(),
        icon = dir.join("icon.png").display(),
        un = uninstaller.display()
    )
}

#[cfg(not(windows))]
fn shortcuts(dir: &Path, launcher: &Path, uninstaller: &Path, o: &Options) -> Vec<PathBuf> {
    let mut made = Vec::new();
    let body = desktop_entry(dir, launcher, uninstaller);
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"));
    let icons = data.join("icons/hicolor/512x512/apps");
    if fs::create_dir_all(&icons).is_ok() && fs::write(icons.join("rus-launcher.png"), ICON_PNG).is_ok() {
        made.push(icons.join("rus-launcher.png"));
    }
    // the entry the old Gate Install left
    let _ = fs::remove_file(data.join("applications/gate-install.desktop"));
    if o.start_menu {
        let apps = data.join("applications");
        let file = apps.join("rus-launcher.desktop");
        if fs::create_dir_all(&apps).is_ok() && fs::write(&file, &body).is_ok() {
            made.push(file);
        }
    }
    if o.desktop {
        let desk = xdg_desktop();
        if desk.is_dir() {
            let file = desk.join("rus-launcher.desktop");
            if fs::write(&file, &body).is_ok() {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&file, fs::Permissions::from_mode(0o755));
                made.push(file);
            }
        }
    }
    made
}

#[cfg(not(windows))]
fn xdg_desktop() -> PathBuf {
    let home = home();
    let dirs = home.join(".config/user-dirs.dirs");
    if let Ok(text) = fs::read_to_string(dirs) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("XDG_DESKTOP_DIR=") {
                let v = v.trim_matches('"').replace("$HOME", &home.to_string_lossy());
                return PathBuf::from(v);
            }
        }
    }
    home.join("Desktop")
}

/* ------------------------------------------------------------- registry */

#[cfg(windows)]
fn register(dir: &Path, uninstaller: &Path) {
    let _ = quiet(Command::new("reg").args(["delete", OLD_UNINSTALL_KEY, "/f"])).output();
    let size_kb = fs::read_dir(dir)
        .map(|e| e.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>() / 1024)
        .unwrap_or(0)
        .to_string();
    let icon = dir.join("icon.ico").to_string_lossy().to_string();
    let location = dir.to_string_lossy().to_string();
    let uninstall = format!("\"{}\" --uninstall", uninstaller.display());
    let values: [(&str, &str, &str); 9] = [
        ("DisplayName", "REG_SZ", PRODUCT),
        ("Publisher", "REG_SZ", PUBLISHER),
        ("DisplayVersion", "REG_SZ", VERSION),
        ("InstallLocation", "REG_SZ", &location),
        ("DisplayIcon", "REG_SZ", &icon),
        ("UninstallString", "REG_SZ", &uninstall),
        ("URLInfoAbout", "REG_SZ", "https://github.com/zhufyer/rus-launcher"),
        ("NoModify", "REG_DWORD", "1"),
        ("EstimatedSize", "REG_DWORD", &size_kb),
    ];
    for (name, kind, value) in values {
        let _ =
            quiet(Command::new("reg").args(["add", UNINSTALL_KEY, "/v", name, "/t", kind, "/d", value, "/f"])).output();
    }
    let _ =
        quiet(Command::new("reg").args(["add", UNINSTALL_KEY, "/v", "NoRepair", "/t", "REG_DWORD", "/d", "1", "/f"]))
            .output();
}

#[cfg(not(windows))]
fn register(_dir: &Path, _uninstaller: &Path) {}

/* ------------------------------------------------------------ uninstall */

/// Where the installed copy lives, when this program is that copy's uninstaller.
pub fn installed_dir() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let dir = me.parent()?.to_path_buf();
    read_manifest(&dir).map(|_| dir)
}

/// Removes what `install` wrote. `game_data` also removes Rus Launcher's data
/// folder (instances, worlds, Horizon).
pub fn uninstall(dir: &Path, game_data: bool, shared: &Shared) -> Result<(), String> {
    let manifest = read_manifest(dir).ok_or("This folder has no Rus Launcher install record.")?;
    set(shared, "Removing shortcuts", 0.15);
    for s in &manifest.shortcuts {
        let _ = fs::remove_file(s);
    }
    #[cfg(windows)]
    {
        set(shared, "Removing the Apps & features entry", 0.3);
        let _ = quiet(Command::new("reg").args(["delete", UNINSTALL_KEY, "/f"])).output();
    }
    set(shared, "Removing Rus Launcher", 0.5);
    let me = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    for f in &manifest.files {
        let same = me.as_ref().is_some_and(|m| f.canonicalize().ok().as_ref() == Some(m));
        if same && cfg!(windows) {
            continue; // removed after this program exits
        }
        if let Err(e) = fs::remove_file(f) {
            if f.exists() {
                return Err(format!("Could not remove {}: {e}. Close Rus Launcher and try again.", f.display()));
            }
        }
    }
    let _ = fs::remove_file(dir.join(MANIFEST));
    if game_data {
        set(shared, "Removing game data", 0.75);
        if let Some(data) = rus_core::paths::data_dir() {
            if data.is_dir() && data.components().count() >= 3 {
                fs::remove_dir_all(&data).map_err(|e| format!("Could not remove {}: {e}", data.display()))?;
            }
        }
    }
    let _ = fs::remove_dir(dir);
    set(shared, "Done", 1.0);
    Ok(())
}

/// On Windows a running program cannot delete itself; a hidden shell waits a
/// moment, then removes the uninstaller and the folder.
pub fn finish_uninstall(dir: &Path) {
    #[cfg(windows)]
    {
        let exe = dir.join(UNINSTALLER_EXE);
        let cmd = format!("ping 127.0.0.1 -n 3 > nul & del /f /q \"{}\" & rmdir \"{}\"", exe.display(), dir.display());
        let _ = quiet(Command::new("cmd").args(["/c", &cmd])).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = fs::remove_dir(dir);
    }
}

/// Starts the installed launcher, detached.
pub fn launch(dir: &Path) -> bool {
    let exe = dir.join(LAUNCHER_EXE);
    let mut cmd = Command::new(&exe);
    cmd.current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008); // DETACHED_PROCESS
    }
    cmd.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rus-setup-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// Upgrades over 0.5.0/0.5.1 must land in the same folder and the same
    /// uninstall entry, whatever the studio is called; only Publisher changes.
    #[test]
    fn install_identifiers_survive_the_studio_rename() {
        assert_eq!(PUBLISHER, "Zhufyer Play");
        assert_eq!(PRODUCT, "Rus Launcher");
        let dir = default_dir().to_string_lossy().to_lowercase();
        let name = default_dir().file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(!name.contains("zhufyer") && !name.contains("obsifox"), "{name}");
        #[cfg(windows)]
        {
            assert!(dir.ends_with(r"programs\rus launcher"), "{dir}");
            assert!(UNINSTALL_KEY.ends_with(r"\Uninstall\RusLauncher"));
            assert_eq!(LAUNCHER_EXE, "rus-launcher.exe");
        }
        #[cfg(not(windows))]
        assert!(dir.ends_with(".local/lib/rus-launcher"), "{dir}");
    }

    #[test]
    fn refuses_dangerous_folders() {
        assert!(check_dir(Path::new("")).is_err());
        assert!(check_dir(Path::new("relative/dir")).is_err());
        #[cfg(not(windows))]
        {
            assert!(check_dir(Path::new("/")).is_err());
            assert!(check_dir(Path::new("/home")).is_err());
            assert!(check_dir(Path::new("/usr/local/bin")).is_err());
            assert!(check_dir(Path::new("/home/me/.local/lib/rus-launcher")).is_ok());
        }
    }

    #[test]
    fn refuses_a_folder_with_other_files() {
        let d = tmp("foreign");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("photo.jpg"), b"x").unwrap();
        assert!(check_dir(&d).is_err());
        fs::remove_file(d.join("photo.jpg")).unwrap();
        fs::write(d.join(LAUNCHER_EXE), b"x").unwrap();
        assert!(check_dir(&d).is_ok(), "an older install is fine to update");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn replaces_files_through_a_temporary() {
        let d = tmp("replace");
        fs::create_dir_all(&d).unwrap();
        let p = d.join("a.bin");
        write_replacing(&p, b"one").unwrap();
        write_replacing(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert!(!p.with_extension("new").exists());
        assert!(!p.with_extension("old").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn manifest_round_trip_and_uninstall_removes_only_listed_files() {
        let d = tmp("manifest");
        fs::create_dir_all(&d).unwrap();
        let a = d.join(LAUNCHER_EXE);
        fs::write(&a, b"launcher").unwrap();
        let keep = tmp("keep");
        fs::create_dir_all(&keep).unwrap();
        fs::write(keep.join("world.dat"), b"save").unwrap();
        let m = Manifest { version: "0.5.0".into(), dir: d.clone(), files: vec![a.clone()], ..Default::default() };
        write_manifest(&m).unwrap();
        assert_eq!(read_manifest(&d), Some(m));
        let shared: Shared = Default::default();
        uninstall(&d, false, &shared).unwrap();
        assert!(!a.exists());
        assert!(!d.exists());
        assert!(keep.join("world.dat").exists());
        let _ = fs::remove_dir_all(&keep);
    }

    #[cfg(not(windows))]
    #[test]
    fn desktop_entry_has_exec_and_uninstall_action() {
        let e = desktop_entry(Path::new("/x"), Path::new("/x/rus-launcher"), Path::new("/x/uninstall"));
        assert!(e.contains("Exec=\"/x/rus-launcher\""));
        assert!(e.contains("[Desktop Action uninstall]"));
        assert!(e.contains("Icon=/x/icon.png"));
    }
}
