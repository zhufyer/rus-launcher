//! The launch pipeline: from "Play" on an instance to a running game.
//!
//! 1. version list (cached) and the vanilla version JSON, checked by SHA-1
//! 2. Java: the instance's own, a matching one on the machine, or Mojang's
//!    runtime downloaded on the spot
//! 3. the loader profile (Fabric/Quilt meta, Forge/NeoForge installer)
//! 4. client jar, libraries, natives, assets, log config, all verified
//! 5. arguments, and the process itself with its log captured
//!
//! Every step is idempotent: a second Play finds everything in place and
//! only hashes what it has to.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::cache::Cache;
use crate::error::{Error, IoContext, Result};
use crate::http::Download;
use crate::instance::{Instance, Loader};
use crate::java;
use crate::mojang::assets::AssetIndex;
use crate::mojang::{Features, Manifest, Os, VersionJson};
use crate::paths::GameRoot;
use crate::task::Progress;

/// Who plays. Offline accounts get Mojang's offline UUID; with the skin
/// service running, its token and profile stand in for a Mojang login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
}

impl Account {
    pub fn offline(name: &str) -> Self {
        let name = if name.trim().is_empty() { "Player" } else { name.trim() };
        Self {
            name: name.to_string(),
            uuid: crate::skin::offline_uuid(name).replace('-', ""),
            access_token: "0".to_string(),
            user_type: "legacy".to_string(),
        }
    }
}

/// Where the game should go once it is open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum QuickPlay {
    #[default]
    None,
    /// A folder under `saves/`.
    World(String),
    /// `host[:port]`.
    Server(String),
}

#[derive(Debug, Clone)]
pub struct Options {
    pub root: GameRoot,
    pub instance: Instance,
    pub account: Account,
    pub memory_mb: u32,
    /// Extra JVM arguments: global settings, then the instance's own.
    pub jvm_args: Vec<String>,
    /// Arguments that must come before the main class (authlib-injector).
    pub agent_args: Vec<String>,
    /// Rus Cosmetics: the launcher's data dir (where the agent jar goes) and
    /// the player's pick, and the own-look switches (share.rs). Its
    /// `-javaagent` comes after `agent_args`.
    pub cosmetics: Option<(PathBuf, crate::cosmetics::Choice, crate::share::Switches)>,
    pub java_override: Option<PathBuf>,
    pub java_auto: bool,
    pub threads: usize,
    pub quick_play: QuickPlay,
    pub cache: Cache,
}

/// Everything needed to start the game, worked out and on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub java: PathBuf,
    pub java_major: u32,
    pub args: Vec<String>,
    pub game_dir: PathBuf,
    pub profile_id: String,
}

/// The vanilla version JSON, from disk when it matches the manifest.
pub fn ensure_vanilla(root: &GameRoot, version: &str, cache: &Cache) -> Result<VersionJson> {
    let path = root.version_json(version);
    let manifest = Manifest::fetch(cache);
    match manifest {
        Ok(manifest) => {
            let entry = manifest.entry(version)?;
            let item = Download::new(&entry.url, &path).sha1(entry.sha1.as_deref());
            if !item.satisfied() {
                crate::http::download(&item, None)?;
            }
        }
        // offline: a JSON we already have is good enough
        Err(error) if !path.is_file() => return Err(error),
        Err(_) => {}
    }
    VersionJson::read(&path)
}

/// Reads a profile and everything it inherits from, merged. Returns the
/// merged profile and the id whose jar runs.
pub fn resolve_profile(root: &GameRoot, id: &str) -> Result<(VersionJson, String)> {
    let mut chain = vec![VersionJson::read(&root.version_json(id))?];
    let mut guard = 0;
    while let Some(parent) = chain.last().and_then(|v| v.inherits_from.clone()) {
        guard += 1;
        if guard > 8 {
            return Err(Error::Parse(format!("{id} inherits from itself.")));
        }
        chain.push(VersionJson::read(&root.version_json(&parent))?);
    }
    let base_id = chain.last().map(|v| v.id.clone()).unwrap_or_else(|| id.to_string());
    let jar_override = chain.iter().find_map(|v| v.jar.clone());
    let mut merged = chain.pop().ok_or_else(|| Error::Other("Empty profile.".into()))?;
    while let Some(child) = chain.pop() {
        merged = child.merged_over(merged);
    }
    merged.id = id.to_string();
    Ok((merged, jar_override.unwrap_or(base_id)))
}

fn pick_java(options: &Options, major: u32, component: Option<String>, progress: &Progress) -> Result<java::Runtime> {
    if let Some(path) = &options.java_override {
        if let Some(runtime) = java::inspect(path, false) {
            return Ok(runtime);
        }
        return Err(Error::Other(format!("The Java set for this instance ({}) does not start.", path.display())));
    }
    let runtimes_dir = options.root.runtimes();
    let found = java::discover(&runtimes_dir);
    if let Some(runtime) = java::pick(&found, major) {
        return Ok(runtime.clone());
    }
    if !options.java_auto {
        return Err(Error::JavaMissing { major });
    }
    let component = component.unwrap_or_else(|| java::component_for(major).to_string());
    java::install(&runtimes_dir, &component, &options.cache, progress)
}

/// Unpacks old-style natives jars into `natives/<id>`.
fn extract_natives(natives: &[(PathBuf, Vec<String>)], target: &Path) -> Result<()> {
    std::fs::create_dir_all(target).at(target)?;
    for (jar, exclude) in natives {
        let file = std::fs::File::open(jar).at(jar)?;
        let mut zip = zip::ZipArchive::new(file)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().to_string();
            if entry.is_dir() || name.starts_with("META-INF") || exclude.iter().any(|e| name.starts_with(e)) {
                continue;
            }
            let Some(safe) = entry.enclosed_name() else { continue };
            let dest = target.join(safe);
            if dest.is_file() {
                continue;
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).at(parent)?;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).at(jar)?;
            std::fs::write(&dest, bytes).at(&dest)?;
        }
    }
    Ok(())
}

/// Splits "host:port" (port 25565 when missing).
pub fn split_address(address: &str) -> (String, u16) {
    let address = address.trim();
    if let Some(rest) = address.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail.trim_start_matches(':').parse().unwrap_or(25565);
            return (host.to_string(), port);
        }
    }
    match address.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => (host.to_string(), port.parse().unwrap_or(25565)),
        _ => (address.to_string(), 25565),
    }
}

/// Installs a vanilla version's files (JSON, client jar, libraries, assets)
/// without Java or a launch. Horizon prepares its resources from these.
pub fn install_files(root: &GameRoot, version: &str, cache: &Cache, threads: usize, progress: &Progress) -> Result<()> {
    progress.set_stage(format!("Checking Minecraft {version}"), 0);
    let vanilla = ensure_vanilla(root, version, cache)?;
    if let Some(client) = vanilla.downloads.as_ref().and_then(|d| d.get("client")) {
        let item = Download::new(client.url.clone().unwrap_or_default(), root.version_jar(version))
            .sha1(client.sha1.as_deref())
            .size(client.size);
        if !item.satisfied() {
            progress.set_stage(format!("Downloading Minecraft {version}"), client.size.unwrap_or(0));
            crate::http::download(&item, Some(progress))?;
        }
    }
    progress.check()?;
    progress.set_stage("Downloading libraries", 0);
    let libs: Vec<Download> = vanilla
        .resolve_libraries(&root.libraries(), &Os::current(), &Features::default())
        .into_iter()
        .filter_map(|l| l.download)
        .collect();
    crate::http::download_all(&libs, threads, progress)?;
    if let Some(index_ref) = &vanilla.asset_index {
        progress.set_stage("Checking assets", 0);
        let index = AssetIndex::ensure(&root.assets(), index_ref)?;
        progress.set_stage("Downloading assets", 0);
        crate::http::download_all(&index.downloads(&root.assets()), threads, progress)?;
    }
    crate::loaders::ensure_launcher_profiles(&root.root)?;
    Ok(())
}

/// Runs every step and returns the command line, without starting the game.
pub fn prepare(options: &Options, progress: &Progress) -> Result<Prepared> {
    let root = &options.root;
    let instance = &options.instance;
    if instance.loader == Loader::Horizon {
        return Err(Error::Other("Horizon instances start through Horizon's own launcher.".into()));
    }
    let game_dir = instance.path(root);
    std::fs::create_dir_all(&game_dir).at(&game_dir)?;

    progress.set_stage("Checking Minecraft", 0);
    let vanilla = ensure_vanilla(root, &instance.game_version, &options.cache)?;
    progress.check()?;

    progress.set_stage("Checking Java", 0);
    let runtime = pick_java(options, vanilla.java_major(), vanilla.java_component(), progress)?;
    progress.check()?;

    // the vanilla jar first: Forge's installer reads it
    if let Some(client) = vanilla.downloads.as_ref().and_then(|d| d.get("client")) {
        let jar = root.version_jar(&instance.game_version);
        let item =
            Download::new(client.url.clone().unwrap_or_default(), &jar).sha1(client.sha1.as_deref()).size(client.size);
        if !item.satisfied() {
            progress.set_stage(format!("Downloading Minecraft {}", instance.game_version), client.size.unwrap_or(0));
            crate::http::download(&item, Some(progress))?;
        }
    }
    progress.check()?;

    let profile_id = if instance.loader == Loader::Vanilla {
        instance.game_version.clone()
    } else {
        progress.set_stage(format!("Loading {}", instance.loader.label()), 0);
        let loader_version = crate::loaders::pick(
            instance.loader,
            &instance.game_version,
            instance.loader_version.as_deref(),
            &options.cache,
        )?;
        // the vanilla libraries must be in place before Forge's installer runs
        if matches!(instance.loader, Loader::Forge | Loader::NeoForge) {
            let os = Os::current();
            let libs: Vec<Download> = vanilla
                .resolve_libraries(&root.libraries(), &os, &Features::default())
                .into_iter()
                .filter_map(|l| l.download)
                .collect();
            progress.set_stage("Downloading libraries", 0);
            crate::http::download_all(&libs, options.threads, progress)?;
        }
        crate::loaders::install(
            root,
            instance.loader,
            &instance.game_version,
            &loader_version,
            &runtime.path,
            progress,
        )?
    };
    progress.check()?;

    let (profile, jar_id) = resolve_profile(root, &profile_id)?;
    let java_major = profile.java_major().max(vanilla.java_major());
    let os = Os::current();
    let features = Features {
        quick_play_singleplayer: matches!(options.quick_play, QuickPlay::World(_)),
        quick_play_multiplayer: matches!(options.quick_play, QuickPlay::Server(_)),
        ..Features::default()
    };

    // libraries
    progress.set_stage("Downloading libraries", 0);
    let libraries = profile.resolve_libraries(&root.libraries(), &os, &features);
    let downloads: Vec<Download> = libraries.iter().filter_map(|l| l.download.clone()).collect();
    crate::http::download_all(&downloads, options.threads, progress)?;
    let missing: Vec<String> = libraries
        .iter()
        .filter(|l| l.download.is_none() && !l.path.is_file())
        .map(|l| l.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
        .collect();
    if !missing.is_empty() {
        return Err(Error::Other(format!(
            "{} is missing files its installer should have written ({}). Use Repair.",
            instance.loader.label(),
            missing.join(", ")
        )));
    }
    progress.check()?;

    // the jar to run, when the profile points at another version's jar
    let client_jar = root.version_jar(&jar_id);
    if !client_jar.is_file() {
        let base = VersionJson::read(&root.version_json(&jar_id))?;
        let client = base
            .downloads
            .as_ref()
            .and_then(|d| d.get("client"))
            .ok_or_else(|| Error::Other(format!("Minecraft {jar_id} has no client download.")))?;
        crate::http::download(
            &Download::new(client.url.clone().unwrap_or_default(), &client_jar)
                .sha1(client.sha1.as_deref())
                .size(client.size),
            Some(progress),
        )?;
    }

    // natives
    let natives_dir = root.natives(&profile_id);
    let natives: Vec<(PathBuf, Vec<String>)> =
        libraries.iter().filter(|l| l.native).map(|l| (l.path.clone(), l.exclude.clone())).collect();
    if !natives.is_empty() {
        progress.set_stage("Unpacking natives", natives.len() as u64);
        extract_natives(&natives, &natives_dir)?;
    } else {
        std::fs::create_dir_all(&natives_dir).at(&natives_dir)?;
    }

    // assets
    let assets_dir = root.assets();
    let index_ref = profile.asset_index.clone().ok_or_else(|| Error::Other("This version names no assets.".into()))?;
    progress.set_stage("Checking assets", 0);
    let index = AssetIndex::ensure(&assets_dir, &index_ref)?;
    progress.set_stage("Downloading assets", 0);
    crate::http::download_all(&index.downloads(&assets_dir), options.threads, progress)?;
    let game_assets = index.materialize(&assets_dir, &index_ref.id, &game_dir)?;
    progress.check()?;

    // log config
    let mut logging_arg = None;
    if let Some(client) = profile.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let path = assets_dir.join("log_configs").join(&client.file.id);
        let item = Download::new(&client.file.url, &path).sha1(client.file.sha1.as_deref()).size(client.file.size);
        if !item.satisfied() {
            // a missing log config is not worth refusing to play over
            let _ = crate::http::download(&item, None);
        }
        if path.is_file() {
            logging_arg = Some(client.argument.replace("${path}", &path.to_string_lossy()));
        }
    }

    progress.set_stage("Starting", 0);
    let separator = os.classpath_separator();
    let mut classpath: Vec<String> =
        libraries.iter().filter(|l| !l.native).map(|l| l.path.to_string_lossy().to_string()).collect();
    classpath.push(client_jar.to_string_lossy().to_string());

    let account = &options.account;
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", account.name.clone());
    vars.insert("version_name", profile_id.clone());
    vars.insert("game_directory", game_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_dir.to_string_lossy().to_string());
    vars.insert("game_assets", game_assets.to_string_lossy().to_string());
    vars.insert("assets_index_name", index_ref.id.clone());
    vars.insert("auth_uuid", account.uuid.clone());
    vars.insert("auth_access_token", account.access_token.clone());
    vars.insert("auth_session", account.access_token.clone());
    vars.insert("auth_xuid", "0".to_string());
    vars.insert("clientid", "0".to_string());
    vars.insert("user_type", account.user_type.clone());
    vars.insert("user_properties", "{}".to_string());
    vars.insert("version_type", "Rus Launcher".to_string());
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("launcher_name", "rus-launcher".to_string());
    vars.insert("launcher_version", crate::VERSION.to_string());
    vars.insert("classpath", classpath.join(separator));
    vars.insert("classpath_separator", separator.to_string());
    vars.insert("library_directory", root.libraries().to_string_lossy().to_string());
    vars.insert("primary_jar", client_jar.to_string_lossy().to_string());
    match &options.quick_play {
        QuickPlay::World(world) => {
            vars.insert("quickPlaySingleplayer", world.clone());
        }
        QuickPlay::Server(address) => {
            vars.insert("quickPlayMultiplayer", address.clone());
        }
        QuickPlay::None => {}
    }

    let memory = options.memory_mb.clamp(512, 65536);
    let mut args = vec![format!("-Xmx{memory}M"), format!("-Xms{}M", (memory / 4).max(256))];
    args.extend(options.agent_args.iter().cloned());
    if let Some((data_dir, choice, switches)) = &options.cosmetics {
        progress.set_stage("Adding Rus Cosmetics", 0);
        let arg = crate::cosmetics::prepare(
            data_dir,
            &game_dir,
            &client_jar,
            &instance.game_version,
            instance.loader.into(),
            *choice,
        )
        .at(&game_dir)?;
        // the player's own look: put in the cache for them, its share id for the agent (no network here)
        args.extend(arg.map(|arg| arg + &crate::share::agent_args(data_dir, *switches)));
    }
    args.extend(profile.jvm_arguments(&os, &features, &vars));
    if let Some(arg) = logging_arg {
        args.push(arg);
    }
    args.extend(options.jvm_args.iter().filter(|a| !a.is_empty()).cloned());
    args.push(profile.main_class.clone());
    let game_args = profile.game_arguments(&os, &features, &vars);
    let quick_handled = game_args.iter().any(|a| a.starts_with("--quickPlay"));
    args.extend(game_args);
    if !quick_handled {
        if let QuickPlay::Server(address) = &options.quick_play {
            let (host, port) = split_address(address);
            args.extend(["--server".to_string(), host, "--port".to_string(), port.to_string()]);
        }
    }

    if !instance.servers.is_empty() {
        let _ = crate::servers::sync_servers_dat(&game_dir, &instance.servers);
    }

    Ok(Prepared { java: runtime.path, java_major: java_major.max(runtime.major), args, game_dir, profile_id })
}

/// What the running game left behind when it stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
    pub seconds: u64,
    /// The last lines of output, when the game crashed.
    pub tail: Vec<String>,
}

impl Exit {
    pub fn crashed(&self) -> bool {
        // killed by Stop has no code on Unix; a clean quit is 0
        matches!(self.code, Some(code) if code != 0)
    }
}

/// A started game: its process, its captured output and how long it has run.
pub struct GameProcess {
    child: Arc<Mutex<Child>>,
    pub started: Instant,
    log: Arc<Mutex<VecDeque<String>>>,
    exit: Option<Exit>,
}

const LOG_LINES: usize = 400;

impl GameProcess {
    pub fn spawn(prepared: &Prepared) -> Result<GameProcess> {
        let mut command = Command::new(&prepared.java);
        command.args(&prepared.args).current_dir(&prepared.game_dir);
        Self::spawn_command(command, &prepared.game_dir)
    }

    /// Starts any game command (Java, or Horizon's launcher) with its output
    /// captured into `<log_dir>/logs/rus-launcher.log` and the tail buffer.
    pub fn spawn_command(mut command: Command, log_dir: &Path) -> Result<GameProcess> {
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().map_err(|e| Error::Other(format!("The game would not start ({e}).")))?;
        let log = Arc::new(Mutex::new(VecDeque::with_capacity(LOG_LINES)));
        let log_file = log_dir.join("logs").join("rus-launcher.log");
        let _ = std::fs::create_dir_all(log_dir.join("logs"));
        let file = Arc::new(Mutex::new(std::fs::File::create(&log_file).ok()));
        if let Some(out) = child.stdout.take() {
            pump(out, log.clone(), file.clone());
        }
        if let Some(err) = child.stderr.take() {
            pump(err, log.clone(), file);
        }
        Ok(GameProcess { child: Arc::new(Mutex::new(child)), started: Instant::now(), log, exit: None })
    }

    /// `Some` once the game has stopped.
    pub fn poll(&mut self) -> Option<&Exit> {
        if self.exit.is_none() {
            let status = self.child.lock().ok().and_then(|mut c| c.try_wait().ok().flatten());
            if let Some(status) = status {
                let code = status.code();
                let tail = if matches!(code, Some(c) if c != 0) { self.tail(30) } else { Vec::new() };
                self.exit = Some(Exit { code, seconds: self.started.elapsed().as_secs(), tail });
            }
        }
        self.exit.as_ref()
    }

    pub fn running(&mut self) -> bool {
        self.poll().is_none()
    }

    pub fn stop(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.lock().ok().map(|c| c.id())
    }

    pub fn tail(&self, lines: usize) -> Vec<String> {
        self.log.lock().map(|log| log.iter().rev().take(lines).rev().cloned().collect()).unwrap_or_default()
    }
}

fn pump<R: Read + Send + 'static>(
    stream: R,
    log: Arc<Mutex<VecDeque<String>>>,
    file: Arc<Mutex<Option<std::fs::File>>>,
) {
    let _ = std::thread::Builder::new().name("rus-game-log".into()).spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.split(b'\n').map_while(|l| l.ok()) {
            let text = String::from_utf8_lossy(&line).trim_end().to_string();
            if let Ok(mut f) = file.lock() {
                if let Some(f) = f.as_mut() {
                    use std::io::Write;
                    let _ = writeln!(f, "{text}");
                }
            }
            if let Ok(mut log) = log.lock() {
                if log.len() >= LOG_LINES {
                    log.pop_front();
                }
                log.push_back(text);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(split_address("mc.hypixel.net"), ("mc.hypixel.net".into(), 25565));
        assert_eq!(split_address("play.x.net:25570"), ("play.x.net".into(), 25570));
        assert_eq!(split_address("[::1]:25566"), ("::1".into(), 25566));
        assert_eq!(split_address("::1"), ("::1".into(), 25565));
    }

    #[test]
    fn offline_account() {
        let a = Account::offline("Notch");
        assert_eq!(a.uuid.len(), 32);
        assert_eq!(Account::offline("  ").name, "Player");
    }

    #[test]
    fn profile_chain_merges() {
        let dir = std::env::temp_dir().join(format!("rus-launch-{}", std::process::id()));
        let root = GameRoot::new(&dir);
        let base = VersionJson {
            id: "1.20.1".into(),
            main_class: "net.minecraft.client.main.Main".into(),
            ..Default::default()
        };
        base.write(&root.version_json("1.20.1")).unwrap();
        let forge = VersionJson {
            id: "1.20.1-forge-47".into(),
            inherits_from: Some("1.20.1".into()),
            main_class: "cpw.mods.bootstraplauncher.BootstrapLauncher".into(),
            ..Default::default()
        };
        forge.write(&root.version_json("1.20.1-forge-47")).unwrap();
        let (merged, jar) = resolve_profile(&root, "1.20.1-forge-47").unwrap();
        assert_eq!(merged.main_class, "cpw.mods.bootstraplauncher.BootstrapLauncher");
        assert_eq!(merged.id, "1.20.1-forge-47");
        assert_eq!(jar, "1.20.1");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn natives_extract_skips_meta_inf() {
        let dir = std::env::temp_dir().join(format!("rus-natives-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let jar = dir.join("n.jar");
        {
            let file = std::fs::File::create(&jar).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("liblwjgl.so", opts).unwrap();
            std::io::Write::write_all(&mut zip, b"so").unwrap();
            zip.start_file("META-INF/MANIFEST.MF", opts).unwrap();
            std::io::Write::write_all(&mut zip, b"m").unwrap();
            zip.finish().unwrap();
        }
        let out = dir.join("out");
        extract_natives(&[(jar, vec![])], &out).unwrap();
        assert!(out.join("liblwjgl.so").is_file());
        assert!(!out.join("META-INF").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
