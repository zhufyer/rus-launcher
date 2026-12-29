//! Background work for the UI: launching, Modrinth, Horizon, skins, updates,
//! Java, server pings. Each kind of work is a [`Slot`] or a list of jobs;
//! [`poll`] runs once a frame and folds finished work into the app.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use rus_core::accounts::AccountKind;
use rus_core::cache::Cache;
use rus_core::content::Kind;
use rus_core::error::{Error, Result};
use rus_core::horizon;
use rus_core::instance::{ContentMeta, ContentSource, Instance, Loader};
use rus_core::launch::{self, Account, GameProcess, QuickPlay};
use rus_core::modrinth::{self, Modrinth, Planned};
use rus_core::mojang::Manifest;
use rus_core::paths::GameRoot;
use rus_core::state::State;
use rus_core::task::{Job, Progress, Slot, Waker};
use rus_core::yggdrasil::Client;

use crate::app::{App, Join, Page};
use crate::ui::modals::Modal;
use crate::widgets::Tone;

/// What a play button is doing for an instance.
pub enum Session {
    Preparing { job: Job<Launchable> },
    Running { game: GameProcess, started: i64 },
    Failed { message: String, java_major: Option<u32> },
}

/// What preparation produced: a command line to start.
pub enum Launchable {
    Java(launch::Prepared),
    Horizon { command: std::process::Command, log_dir: PathBuf, version: Option<String> },
}

/// Something installed into an instance by a finished job.
pub struct Installed {
    pub instance: u64,
    pub metas: Vec<(String, ContentMeta)>,
    pub replaced: Vec<String>,
    pub title: String,
}

pub struct InstallJob {
    pub instance: u64,
    pub project: String,
    pub title: String,
    pub job: Job<Installed>,
}

/// What Add found out before installing: the version and its dependencies.
#[derive(Clone)]
pub struct Plan {
    pub instance: u64,
    pub kind: Kind,
    pub version: modrinth::Version,
    pub title: String,
    pub icon: Option<String>,
    pub description: String,
    pub slug: String,
    pub required: Vec<(Planned, String)>,
    pub optional: Vec<(String, String, Option<String>)>,
}

/// A mod page: project and its versions.
#[derive(Clone)]
pub struct Details {
    pub project: modrinth::Project,
    pub versions: Vec<modrinth::Version>,
}

/// A newer version for an installed file.
#[derive(Clone)]
pub struct UpdateFound {
    pub version: modrinth::Version,
}

#[derive(Default)]
pub struct HorizonState {
    pub installed: Option<horizon::Installed>,
    pub accounts: Option<Vec<horizon::Account>>,
    pub versions: Option<Vec<horizon::GameVersion>>,
    pub mods: HashMap<u64, Vec<horizon::HorizonMod>>,
    pub busy_label: String,
    pub sign_in: Option<SignIn>,
}

pub struct SignIn {
    pub child: std::process::Child,
    pub link: Option<String>,
    pub code: Option<String>,
    pub rx: std::sync::mpsc::Receiver<String>,
    pub done: Option<std::result::Result<String, String>>,
}

#[derive(Clone)]
pub enum PingState {
    Pending,
    Online(rus_core::servers::Status),
    Offline,
}

pub enum HorizonOutcome {
    Installed(horizon::Installed),
    Accounts(Vec<horizon::Account>, Vec<horizon::GameVersion>),
    Mods(u64, Vec<horizon::HorizonMod>),
}

pub struct Services {
    pub waker: Waker,
    pub sessions: HashMap<u64, Session>,
    pub manifest: Option<Manifest>,
    manifest_job: Slot<Manifest>,
    pub search: Slot<(modrinth::SearchPage, bool)>,
    pub horizon_search: Slot<Vec<horizon::HorizonMod>>,
    pub categories: Option<Vec<modrinth::Category>>,
    categories_job: Slot<Vec<modrinth::Category>>,
    pub trending: Option<(u64, Vec<modrinth::Hit>)>,
    trending_job: Slot<(u64, Vec<modrinth::Hit>)>,
    pub details: Option<Details>,
    pub details_job: Slot<Details>,
    pub plan_job: Slot<Plan>,
    pub planning: Option<String>,
    pub installs: Vec<InstallJob>,
    pub modpack_job: Slot<(PathBuf, modrinth::PackInfo, String, Option<String>)>,
    pub pack_install: Option<(u64, Job<BTreeMap<String, ContentMeta>>)>,
    pub updates: HashMap<(u64, String), UpdateFound>,
    pub update_job: Slot<(u64, BTreeMap<String, UpdateFound>, BTreeMap<String, ContentMeta>)>,
    pub skin_job: Slot<rus_core::skins::FoundSkin>,
    /// The saved cape of a nickname lookup, fetched again on start.
    cape_job: Slot<Vec<u8>>,
    pub skin: Option<rus_core::skins::FoundSkin>,
    pub skin_status: (String, Tone),
    pub skin_server: Option<rus_core::skin::Server>,
    /// The cape the active offline or TLauncher account wears (a checked
    /// PNG), served next to the skin.
    pub cape: Option<Vec<u8>>,
    pub cape_status: (String, Tone),
    /// The worn skin goes through the local skin service (offline and
    /// TLauncher), not the account's own server (Ely.by, Microsoft).
    serve_skin: bool,
    /// Name and dashed UUID of the active account: who the skin service says
    /// the player is.
    pub player: (String, String),
    pub accounts: crate::accounts::AccountServices,
    pub injector: Option<PathBuf>,
    injector_job: Slot<PathBuf>,
    pub release: Option<rus_core::updater::Release>,
    pub release_job: Slot<Option<rus_core::updater::Release>>,
    pub release_download: Slot<PathBuf>,
    pub release_ready: Option<PathBuf>,
    pub release_checked: bool,
    pub java_job: Slot<rus_core::java::Runtime>,
    pub java_scan: Slot<Vec<rus_core::java::Runtime>>,
    pub horizon: HorizonState,
    pub horizon_job: Slot<HorizonOutcome>,
    pub pings: HashMap<String, (PingState, f64)>,
    ping_jobs: Vec<(String, Job<rus_core::servers::Status>)>,
    disk_jobs: Vec<(u64, Job<u64>)>,
    pub disk: HashMap<u64, u64>,
}

impl Services {
    pub fn new(waker: Waker, tokens: std::sync::Arc<dyn rus_core::accounts::TokenStore>) -> Self {
        Self {
            waker,
            sessions: HashMap::new(),
            manifest: None,
            manifest_job: Slot::default(),
            search: Slot::default(),
            horizon_search: Slot::default(),
            categories: None,
            categories_job: Slot::default(),
            trending: None,
            trending_job: Slot::default(),
            details: None,
            details_job: Slot::default(),
            plan_job: Slot::default(),
            planning: None,
            installs: Vec::new(),
            modpack_job: Slot::default(),
            pack_install: None,
            updates: HashMap::new(),
            update_job: Slot::default(),
            skin_job: Slot::default(),
            cape_job: Slot::default(),
            skin: None,
            skin_status: (String::new(), Tone::Info),
            skin_server: None,
            cape: None,
            cape_status: (String::new(), Tone::Info),
            serve_skin: false,
            player: ("Player".into(), rus_core::skin::offline_uuid("Player")),
            accounts: crate::accounts::AccountServices::new(tokens),
            injector: None,
            injector_job: Slot::default(),
            release: None,
            release_job: Slot::default(),
            release_download: Slot::default(),
            release_ready: None,
            release_checked: false,
            java_job: Slot::default(),
            java_scan: Slot::default(),
            horizon: HorizonState::default(),
            horizon_job: Slot::default(),
            pings: HashMap::new(),
            ping_jobs: Vec::new(),
            disk_jobs: Vec::new(),
            disk: HashMap::new(),
        }
    }

    fn w(&self) -> Option<Waker> {
        Some(self.waker.clone())
    }

    /// Work that starts with the window: the version list, the skin, the
    /// launcher update check, categories. All of it in the background.
    pub fn boot(&mut self, state: &State, root: &GameRoot, cache: &Cache, data_dir: &Path, gate: bool) {
        let c = cache.clone();
        self.manifest_job.start(self.w(), move |_| Manifest::fetch(&c));
        let c = cache.clone();
        self.categories_job.start(self.w(), move |_| Modrinth::new(c).categories());
        // with the startup window up, it does this check itself before the launcher opens
        if !gate && state.settings.check_updates && std::env::var_os("RUS_NO_UPDATE_CHECK").is_none() {
            self.release_job.start(self.w(), |_| rus_core::updater::latest());
        }
        self.horizon.installed = horizon::installed(&root.horizon());
        // the active account's skin comes with crate::accounts::apply
        let _ = (state, data_dir);
    }

    /// The skin an offline account wears: the one picked under Settings > Skin.
    pub fn restore_skin(&mut self, state: &State, data_dir: &Path) {
        let skin = &state.settings.skin;
        if skin.source == rus_core::settings::SkinSource::Local {
            if !skin.local_path.is_empty() {
                match rus_core::skins::from_file(
                    &rus_core::paths::expand(&skin.local_path),
                    skin.account.as_deref().unwrap_or("Player"),
                ) {
                    Ok(found) => self.wear(found, data_dir),
                    Err(error) => self.skin_status = (error.to_string(), Tone::Warning),
                }
            }
            return;
        }
        if skin.url.is_empty() {
            return;
        }
        let (url, model) = (skin.url.clone(), skin.model.clone());
        let name = skin.account.clone().unwrap_or_else(|| skin.nickname.clone());
        let uuid = if skin.uuid.is_empty() { rus_core::skin::offline_uuid(&name) } else { skin.uuid.clone() };
        self.skin_status = ("Fetching your saved skin…".into(), Tone::Info);
        self.skin_job.start(self.w(), move |_| {
            rus_core::skins::fetch_picture(&url, &model, &name, &uuid)?
                .ok_or_else(|| Error::Other("The saved skin is gone.".into()))
        });
    }

    /// The cape an offline or TLauncher account wears: the PNG picked under
    /// Settings > Skin, else (offline only, `saved_lookup`) the cape the last
    /// nickname lookup found. A TLauncher account's own cape arrives with its
    /// skin lookup.
    pub fn restore_cape(&mut self, state: &State, data_dir: &Path, saved_lookup: bool) {
        let skin = &state.settings.skin;
        if !skin.cape_path.is_empty() {
            match rus_core::skins::cape_from_file(&rus_core::paths::expand(&skin.cape_path)) {
                Ok(cape) => {
                    self.cape_status = ("Wearing your own cape.".into(), Tone::Success);
                    self.set_cape(Some(cape), data_dir);
                }
                Err(error) => self.cape_status = (error.to_string(), Tone::Warning),
            }
            return;
        }
        if saved_lookup && skin.source != rus_core::settings::SkinSource::Local && !skin.cape_url.is_empty() {
            let url = skin.cape_url.clone();
            self.cape_job.start(self.w(), move |_| {
                rus_core::skins::fetch_cape(&url).ok_or_else(|| Error::Other("The saved cape is gone.".into()))
            });
        }
    }

    /// Puts a cape on the active account (or takes it off), through the
    /// local skin service.
    pub fn set_cape(&mut self, cape: Option<Vec<u8>>, data_dir: &Path) {
        self.cape = cape;
        self.sync_server(data_dir);
    }

    /// Hands a skin to the local Yggdrasil service, starting it the first time.
    pub fn wear(&mut self, skin: rus_core::skins::FoundSkin, data_dir: &Path) {
        self.wear_as(skin, data_dir, true);
    }

    /// Shows a skin as the active account's; with `serve`, the local skin
    /// service hands it to the game under the active account's name.
    pub fn wear_as(&mut self, skin: rus_core::skins::FoundSkin, data_dir: &Path, serve: bool) {
        self.serve_skin = serve;
        self.skin = Some(skin);
        self.sync_server(data_dir);
        self.ensure_injector(data_dir);
    }

    /// Makes the local skin service serve what the active account wears: the
    /// skin when it is served locally, and the cape. Starts it the first time
    /// there is something to serve.
    fn sync_server(&mut self, data_dir: &Path) {
        let (name, uuid) = self.player.clone();
        let worn = self.skin.as_ref().filter(|_| self.serve_skin).map(|skin| rus_core::skin::Skin {
            bytes: skin.bytes.clone(),
            model: if skin.model == "slim" { "slim".into() } else { "default".into() },
        });
        let cape = self.cape.clone();
        match self.skin_server.as_ref() {
            Some(server) => {
                server.set_profile(&name, &uuid);
                server.set_skin(worn);
                server.set_cape(cape);
            }
            None if worn.is_some() || cape.is_some() => {
                self.skin_server =
                    rus_core::skin::Server::start(data_dir, rus_core::skin::Profile { name, uuid, skin: worn, cape });
                self.ensure_injector(data_dir);
            }
            None => {}
        }
    }

    pub fn ensure_injector(&mut self, data_dir: &Path) {
        if self.injector.is_some() || self.injector_job.busy() {
            return;
        }
        let path = data_dir.join("authlib-injector.jar");
        if path.is_file() {
            self.injector = Some(path);
            return;
        }
        let dir = data_dir.to_path_buf();
        self.injector_job.start(self.w(), move |p| rus_core::skin::ensure_injector(&dir, Some(p)));
    }

    pub fn measure_disk(&mut self, id: u64, dir: PathBuf) {
        if self.disk_jobs.iter().any(|(i, _)| *i == id) {
            return;
        }
        let job = Job::spawn(Progress::with_waker(self.w()), move |_| Ok(rus_core::paths::dir_size(&dir)));
        self.disk_jobs.push((id, job));
    }

    pub fn ping(&mut self, address: &str, now: f64) {
        if let Some((_, at)) = self.pings.get(address) {
            if now - at < 60.0 {
                return;
            }
        }
        self.pings.insert(address.to_string(), (PingState::Pending, now));
        let a = address.to_string();
        let job = Job::spawn(Progress::with_waker(self.w()), move |_| rus_core::servers::ping(&a));
        self.ping_jobs.push((address.to_string(), job));
    }

    pub fn install_busy(&self, instance: u64, project: &str) -> bool {
        self.installs.iter().any(|j| j.instance == instance && j.project == project)
    }

    pub fn load_trending(&mut self, modrinth: &Modrinth, instance: &Instance) {
        if self.trending_job.busy() || self.trending.as_ref().is_some_and(|(id, _)| *id == instance.id) {
            return;
        }
        let client = modrinth.clone();
        let (id, loader, version) = (instance.id, instance.loader, instance.game_version.clone());
        self.trending_job.start(self.w(), move |_| {
            let query = modrinth::Query {
                project_type: "mod".into(),
                loader: loader.modrinth().map(str::to_string),
                game_version: Some(version),
                sort: modrinth::Sort::Follows,
                limit: 8,
                ..Default::default()
            };
            Ok((id, client.search(&query)?.hits))
        });
    }
}

/* ------------------------------------------------------------- actions */

/// The account the game is told about, for Offline and TLauncher accounts:
/// the skin service's token and profile when it serves a skin or a cape (so
/// everyone sees them), else a plain offline account. Ely.by and Microsoft
/// are handled in [`play`].
fn account(app: &App) -> (Account, Vec<String>) {
    let s = &app.services;
    let active = crate::accounts::active(app);
    if let Some(server) = s.skin_server.as_ref().filter(|server| server.has_textures()) {
        if let Some(jar) = s.injector.as_ref() {
            server.set_profile(&active.name, &active.uuid);
            let args = server.jvm_args(jar);
            let game = server.game_args();
            let token = game
                .iter()
                .position(|a| a == "--accessToken")
                .and_then(|i| game.get(i + 1).cloned())
                .unwrap_or_else(|| "0".into());
            let account = Account {
                name: active.name.clone(),
                uuid: active.uuid_plain(),
                access_token: token,
                user_type: "mojang".into(),
            };
            return (account, args);
        }
    }
    (Account::offline(&active.name), Vec::new())
}

/// Play: prepare in the background, then start.
pub fn play(app: &mut App, id: u64, join: Join) {
    if matches!(app.services.sessions.get(&id), Some(Session::Preparing { .. } | Session::Running { .. })) {
        return;
    }
    let Some(instance) = app.state.instance(id).cloned() else { return };
    app.select(id);
    let root = app.root.clone();
    let cache = app.cache.clone();
    let threads = app.state.settings.threads();
    let waker = app.waker();
    let job = if instance.loader == Loader::Horizon {
        let link = instance.horizon.clone().unwrap_or_default();
        let name = if link.instance.is_empty() { instance.name.clone() } else { link.instance };
        let dir = instance.path(&root);
        let join_c = join.clone();
        Job::spawn(Progress::with_waker(Some(waker)), move |p| {
            prepare_horizon(&root, &cache, threads, &name, &dir, &join_c, p)
        })
    } else {
        let active = crate::accounts::active(app);
        let (account, agent_args) =
            if active.kind.signs_in() { (Account::offline(&active.name), Vec::new()) } else { account(app) };
        let mut jvm_args = rus_core::settings::split_args(&app.state.settings.jvm_args);
        jvm_args.extend(rus_core::settings::split_args(&instance.jvm_args));
        let options = launch::Options {
            root,
            memory_mb: instance.memory_mb.unwrap_or(app.state.settings.memory_mb),
            java_override: instance.java_path.as_deref().filter(|p| !p.is_empty()).map(rus_core::paths::expand),
            java_auto: app.state.settings.java_auto,
            threads,
            quick_play: match &join {
                Join::None => QuickPlay::None,
                Join::Server(a) => QuickPlay::Server(a.clone()),
                Join::World(w) => QuickPlay::World(w.clone()),
            },
            instance,
            account,
            jvm_args,
            agent_args,
            cosmetics: Some((app.data_dir.clone(), app.state.settings.cosmetics, app.state.settings.share)),
            cache,
        };
        if active.kind == AccountKind::Microsoft {
            let tokens = app.services.accounts.tokens.clone();
            let client_id = crate::accounts::ms_client_id(app);
            Job::spawn(Progress::with_waker(Some(waker)), move |p| {
                let mut options = options;
                p.set_stage("Checking your Microsoft sign-in", 0);
                let ms = client_id.map(|id| rus_core::microsoft::Microsoft::new(&id, rus_core::yggdrasil::Http));
                let checked = rus_core::accounts::ms_check(ms.as_ref(), tokens.as_ref(), &active, rus_core::now())?;
                let mut player = active.clone();
                if let Some((name, uuid)) = checked.profile.clone() {
                    player.name = name;
                    player.uuid = uuid;
                }
                p.check()?;
                // the real token, `msa`, and no authlib-injector: the game
                // talks to Mojang itself
                options.account = rus_core::accounts::launch_account(&player, &checked.secret);
                options.agent_args = Vec::new();
                launch::prepare(&options, p).map(Launchable::Java)
            })
        } else if active.kind == AccountKind::ElyBy {
            let tokens = app.services.accounts.tokens.clone();
            let data_dir = app.data_dir.clone();
            Job::spawn(Progress::with_waker(Some(waker)), move |p| {
                let mut options = options;
                p.set_stage("Checking your Ely.by sign-in", 0);
                let checked = rus_core::accounts::check(&Client::ely(), tokens.as_ref(), &active)?;
                let mut player = active.clone();
                if let Some((name, uuid)) = checked.profile.clone() {
                    player.name = name;
                    player.uuid = uuid;
                }
                p.check()?;
                p.set_stage("Getting authlib-injector", 0);
                let jar = rus_core::skin::ensure_injector(&data_dir, None)?;
                let metadata = rus_core::accounts::ely_metadata();
                options.account = rus_core::accounts::launch_account(&player, &checked.secret);
                options.agent_args = rus_core::accounts::ely_jvm_args(&jar, metadata.as_deref());
                launch::prepare(&options, p).map(Launchable::Java)
            })
        } else {
            Job::spawn(Progress::with_waker(Some(waker)), move |p| launch::prepare(&options, p).map(Launchable::Java))
        }
    };
    app.services.sessions.insert(id, Session::Preparing { job });
}

fn prepare_horizon(
    root: &GameRoot,
    cache: &Cache,
    threads: usize,
    name: &str,
    dir: &Path,
    join: &Join,
    p: &Progress,
) -> Result<Launchable> {
    let home = root.horizon();
    let installed = match horizon::installed(&home) {
        Some(found) => found,
        None => {
            p.set_stage("Finding Horizon's launcher", 0);
            let release = horizon::latest_launcher()?;
            horizon::install_launcher(&home, &release, p)?
        }
    };
    p.check()?;
    // the player's own vanilla files, which Horizon builds its resources from
    launch::install_files(root, horizon::GAME_VERSION, cache, threads, p)?;
    p.check()?;
    let cli = horizon::Cli::new(&installed.exe);
    p.set_stage("Checking Horizon", 0);
    let mut versions = cli.installed_versions()?;
    if versions.is_empty() {
        p.set_stage("Installing Horizon (signed release)", 0);
        cli.install("latest", p)?;
        versions = cli.installed_versions()?;
    }
    p.check()?;
    let ready = versions.iter().any(|v| v.prepared && (v.selected || versions.len() == 1));
    if !ready {
        p.set_stage("Preparing Horizon from your Minecraft files", 0);
        p.set_detail("Horizon builds its resources from Minecraft 26.4.1. This runs once per Horizon version.");
        cli.prepare(&root.root, p)?;
    }
    p.check()?;
    let accounts = cli.accounts()?;
    if accounts.is_empty() {
        return Err(Error::Other(HORIZON_SIGN_IN.into()));
    }
    cli.ensure_instance(name)?;
    p.set_stage("Starting Horizon", 0);
    let (server, world) = match join {
        Join::Server(a) => (Some(a.as_str()), None),
        Join::World(w) => (None, Some(w.as_str())),
        Join::None => (None, None),
    };
    let command = cli.play_command(name, server, world);
    let version = versions.iter().find(|v| v.selected).or(versions.first()).map(|v| v.tag.clone());
    Ok(Launchable::Horizon { command, log_dir: dir.to_path_buf(), version })
}

pub const HORIZON_SIGN_IN: &str = "Horizon needs a Microsoft account that owns Minecraft: Java Edition.";

pub fn stop(app: &mut App, id: u64) {
    match app.services.sessions.get(&id) {
        Some(Session::Running { game, .. }) => game.stop(),
        Some(Session::Preparing { job, .. }) => job.progress.cancel(),
        _ => {}
    }
}

/// Add from Browse: work out the version and dependencies first.
pub fn plan_install(app: &mut App, instance: u64, kind: Kind, project_id: String, version_id: Option<String>) {
    let Some(inst) = app.state.instance(instance).cloned() else { return };
    let client = app.modrinth.clone();
    app.services.planning = Some(project_id.clone());
    app.services.plan_job.start(app.services.w(), move |_| make_plan(&client, &inst, kind, &project_id, version_id));
}

/// Add by name: find the project on Modrinth first, off the UI thread.
pub fn plan_by_name(app: &mut App, instance: u64, kind: Kind, name: String) {
    let Some(inst) = app.state.instance(instance).cloned() else { return };
    let client = app.modrinth.clone();
    app.services.planning = Some(name.clone());
    app.services.plan_job.start(app.services.w(), move |_| {
        let query = modrinth::Query {
            text: name.clone(),
            project_type: kind.project_type().into(),
            loader: if kind == Kind::Mods { inst.loader.modrinth().map(str::to_string) } else { None },
            game_version: Some(inst.game_version.clone()),
            limit: 5,
            ..Default::default()
        };
        let page = client.search(&query)?;
        let hit = page
            .hits
            .iter()
            .find(|h| h.title.eq_ignore_ascii_case(&name) || h.slug.eq_ignore_ascii_case(&name))
            .or(page.hits.first())
            .ok_or_else(|| {
                Error::Other(format!(
                    "Nothing called “{name}” on Modrinth for {} {}.",
                    inst.loader.label(),
                    inst.game_version
                ))
            })?;
        make_plan(&client, &inst, kind, &hit.project_id, None)
    });
}

fn make_plan(
    client: &Modrinth,
    inst: &Instance,
    kind: Kind,
    project_id: &str,
    version_id: Option<String>,
) -> Result<Plan> {
    let installed: HashSet<String> =
        inst.content.values().map(|m| m.project_id.clone()).filter(|p| !p.is_empty()).collect();
    let project = client.project(project_id)?;
    let version = match version_id {
        Some(v) => client.version(&v)?,
        None => {
            let loaders = modrinth::loader_filter(kind, inst.loader);
            let list = client.versions(project_id, &loaders, &[inst.game_version.as_str()])?;
            modrinth::best_version(&list).cloned().ok_or_else(|| {
                Error::Other(format!(
                    "{} has no version for {} {}.",
                    project.title,
                    inst.loader.label(),
                    inst.game_version
                ))
            })?
        }
    };
    let required =
        modrinth::required_dependencies(client, &version, kind, inst.loader, &inst.game_version, &installed)?;
    let ids: Vec<String> = required.iter().map(|p| p.version.project_id.clone()).collect();
    let titles: HashMap<String, String> = client.projects(&ids)?.into_iter().map(|p| (p.id, p.title)).collect();
    let required = required
        .into_iter()
        .map(|p| {
            let title = titles.get(&p.version.project_id).cloned().unwrap_or_else(|| p.version.name.clone());
            (p, title)
        })
        .collect();
    let optional_ids: Vec<String> =
        modrinth::optional_dependencies(&version).into_iter().filter(|id| !installed.contains(id)).collect();
    let optional =
        client.projects(&optional_ids).unwrap_or_default().into_iter().map(|p| (p.id, p.title, p.icon_url)).collect();
    Ok(Plan {
        instance: inst.id,
        kind,
        title: project.title.clone(),
        icon: project.icon_url.clone(),
        description: project.description.clone(),
        slug: project.slug.clone(),
        version,
        required,
        optional,
    })
}

/// Installs a plan (plus the optional projects the player ticked).
pub fn install_plan(app: &mut App, plan: Plan, optional: Vec<String>) {
    let Some(inst) = app.state.instance(plan.instance).cloned() else { return };
    let dir = inst.path(&app.root);
    let client = app.modrinth.clone();
    let title = plan.title.clone();
    let project = plan.version.project_id.clone();
    let job = Job::spawn(Progress::with_waker(app.services.w()), move |p| {
        let mut metas = Vec::new();
        let mut replaced = Vec::new();
        let main_meta = ContentMeta {
            project_id: plan.version.project_id.clone(),
            slug: plan.slug.clone(),
            version_id: plan.version.id.clone(),
            version_number: plan.version.version_number.clone(),
            title: plan.title.clone(),
            description: plan.description.clone(),
            icon_url: plan.icon.clone(),
            source: ContentSource::Modrinth,
            sha1: plan.version.primary_file().map(|f| f.hashes.sha1.clone()).unwrap_or_default(),
        };
        p.set_stage(format!("Downloading {}", plan.title), 0);
        let rel = modrinth::download_version(&dir, plan.kind, &plan.version, Some(p))?;
        // an older file of the same project goes
        for (key, meta) in &inst.content {
            if meta.project_id == main_meta.project_id && *key != rel {
                for candidate in [key.clone(), format!("{key}.disabled")] {
                    if dir.join(&candidate).exists() {
                        let _ = std::fs::remove_file(dir.join(&candidate));
                        replaced.push(key.clone());
                    }
                }
            }
        }
        metas.push((rel, main_meta));
        let mut deps: Vec<Planned> = plan.required.iter().map(|(p, _)| p.clone()).collect();
        for id in optional {
            let loaders = modrinth::loader_filter(plan.kind, inst.loader);
            let list = client.versions(&id, &loaders, &[inst.game_version.as_str()])?;
            if let Some(v) = modrinth::best_version(&list) {
                deps.push(Planned { version: v.clone(), source: ContentSource::Modrinth });
            }
        }
        let ids: Vec<String> = deps.iter().map(|d| d.version.project_id.clone()).collect();
        let projects: HashMap<String, modrinth::Project> =
            client.projects(&ids).unwrap_or_default().into_iter().map(|p| (p.id.clone(), p)).collect();
        for dep in deps {
            p.check()?;
            let rel = modrinth::download_version(&dir, plan.kind, &dep.version, Some(p))?;
            metas
                .push((rel, modrinth::meta_for(&dep.version, projects.get(&dep.version.project_id), None, dep.source)));
        }
        Ok(Installed { instance: plan.instance, metas, replaced, title: plan.title })
    });
    app.services.installs.push(InstallJob { instance: inst.id, project, title, job });
}

/// Checks every installed file of an instance against Modrinth: names the
/// files it knows and finds newer versions.
pub fn check_updates(app: &mut App, id: u64) {
    let Some(inst) = app.state.instance(id).cloned() else { return };
    if inst.loader == Loader::Horizon {
        return;
    }
    let dir = inst.path(&app.root);
    let client = app.modrinth.clone();
    app.services.update_job.start(app.services.w(), move |p| {
        p.set_stage("Checking for updates", 0);
        let mut by_hash: BTreeMap<String, (String, Kind)> = BTreeMap::new();
        for kind in Kind::ALL {
            for item in rus_core::content::scan(&dir, kind, &inst.content) {
                let path = dir.join(&item.rel);
                if path.is_dir() {
                    continue;
                }
                let sha = match item.meta.as_ref().map(|m| m.sha1.clone()).filter(|s| !s.is_empty()) {
                    Some(sha) => sha,
                    None => rus_core::hash::file(rus_core::hash::Algo::Sha1, &path)?,
                };
                by_hash.insert(sha, (item.key.clone(), kind));
            }
        }
        let hashes: Vec<String> = by_hash.keys().cloned().collect();
        // files we have no record of: ask Modrinth what they are
        let mut learned = BTreeMap::new();
        let unknown: Vec<String> = by_hash
            .iter()
            .filter(|(_, (key, _))| inst.content.get(key).is_none_or(|m| m.project_id.is_empty()))
            .map(|(h, _)| h.clone())
            .collect();
        if !unknown.is_empty() {
            let found = client.identify(&unknown).unwrap_or_default();
            let ids: Vec<String> = found.values().map(|v| v.project_id.clone()).collect();
            let projects: HashMap<String, modrinth::Project> =
                client.projects(&ids).unwrap_or_default().into_iter().map(|p| (p.id.clone(), p)).collect();
            for (hash, version) in found {
                if let Some((key, _)) = by_hash.get(&hash) {
                    let mut meta =
                        modrinth::meta_for(&version, projects.get(&version.project_id), None, ContentSource::Local);
                    meta.sha1 = hash.clone();
                    learned.insert(key.clone(), meta);
                }
            }
        }
        let mut updates = BTreeMap::new();
        let mods: Vec<String> = by_hash.iter().filter(|(_, (_, k))| *k == Kind::Mods).map(|(h, _)| h.clone()).collect();
        let packs: Vec<String> =
            by_hash.iter().filter(|(_, (_, k))| *k != Kind::Mods).map(|(h, _)| h.clone()).collect();
        let loaders: Vec<&str> = inst.loader.modrinth().into_iter().collect();
        let gv = [inst.game_version.as_str()];
        let mut found = client.updates(&mods, &loaders, &gv).unwrap_or_default();
        found.extend(client.updates(&packs, &[], &gv).unwrap_or_default());
        for (hash, version) in found {
            let Some((key, _)) = by_hash.get(&hash) else { continue };
            let current = learned
                .get(key)
                .map(|m: &ContentMeta| m.version_id.clone())
                .or_else(|| inst.content.get(key).map(|m| m.version_id.clone()))
                .unwrap_or_default();
            let same_file = version.files.iter().any(|f| f.hashes.sha1 == hash);
            if !same_file && version.id != current {
                updates.insert(key.clone(), UpdateFound { version });
            }
        }
        drop(hashes);
        Ok((id, updates, learned))
    });
}

/// Creates an instance from a Modrinth modpack.
pub fn install_modpack(app: &mut App, project_id: String, title: String, icon: Option<String>) {
    let client = app.modrinth.clone();
    let tmp = app.root.tmp();
    app.services.modpack_job.start(app.services.w(), move |p| {
        p.set_stage(format!("Getting {title}"), 0);
        let list = client.versions(&project_id, &[], &[])?;
        let version = modrinth::best_version(&list).ok_or_else(|| Error::Other(format!("{title} has no version.")))?;
        let file = version.primary_file().ok_or_else(|| Error::Other(format!("{title} has no file.")))?;
        let path = tmp.join(format!("{}.mrpack", version.id));
        let item = rus_core::http::Download::new(&file.url, &path)
            .hashed(rus_core::hash::Algo::Sha512, &file.hashes.sha512)
            .size(Some(file.size));
        rus_core::http::download(&item, Some(p))?;
        let info = modrinth::read_pack(&path)?;
        Ok((path, info, title, icon))
    });
}

/* ---------------------------------------------------------------- poll */

pub fn poll(app: &mut App) {
    let now = app.now();
    poll_sessions(app);
    crate::accounts::poll(app);

    if let Some(result) = app.services.manifest_job.poll() {
        match result {
            Ok(m) => app.services.manifest = Some(m),
            Err(error) => app.notify(
                "Offline",
                &format!("The Minecraft version list could not be loaded. {error}"),
                Tone::Warning,
            ),
        }
    }
    if let Some(Ok(c)) = app.services.categories_job.poll() {
        app.services.categories = Some(c);
    }
    if let Some(Ok(t)) = app.services.trending_job.poll() {
        app.services.trending = Some(t);
    }
    if let Some(result) = app.services.search.poll() {
        match result {
            Ok((page, append)) => {
                app.browse.error = None;
                app.browse.total = page.total_hits;
                if append {
                    app.browse.hits.extend(page.hits);
                } else {
                    app.browse.hits = page.hits;
                }
            }
            Err(error) => app.browse.error = Some(error.to_string()),
        }
        app.browse.searched = true;
    }
    if let Some(result) = app.services.horizon_search.poll() {
        match result {
            Ok(list) => {
                app.browse.error = None;
                app.browse.horizon_hits = list;
            }
            Err(error) => app.browse.error = Some(error.to_string()),
        }
        app.browse.searched = true;
    }
    if let Some(result) = app.services.details_job.poll() {
        match result {
            Ok(d) => app.services.details = Some(d),
            Err(error) => app.toast_error("Could not open the project", &error.to_string()),
        }
    }
    if let Some(result) = app.services.plan_job.poll() {
        app.services.planning = None;
        match result {
            Ok(plan) => {
                if plan.required.is_empty() && plan.optional.is_empty() {
                    install_plan(app, plan, Vec::new());
                } else {
                    let ticks = vec![false; plan.optional.len()];
                    app.open_modal(Modal::Dependencies { plan, ticks });
                }
            }
            Err(error) => app.toast_error("Could not add it", &error.to_string()),
        }
    }
    poll_installs(app);
    poll_modpacks(app);
    if let Some(result) = app.services.update_job.poll() {
        match result {
            Ok((id, found, learned)) => {
                let count = found.len();
                app.services.updates.retain(|(i, _), _| *i != id);
                for (key, update) in found {
                    app.services.updates.insert((id, key), update);
                }
                if let Some(inst) = app.state.instance_mut(id) {
                    for (key, meta) in learned {
                        inst.content.insert(key, meta);
                    }
                }
                app.save_soon();
                app.refresh_instance(id);
                if count == 0 {
                    app.toast("Everything is up to date", "No newer versions for this game version.");
                } else {
                    app.toast_info(
                        "Updates available",
                        &format!("{count} item{} can be updated.", if count == 1 { "" } else { "s" }),
                    );
                }
            }
            Err(error) => app.toast_error("Update check failed", &error.to_string()),
        }
    }
    poll_skin(app);
    poll_cape(app);
    poll_release(app);
    if let Some(result) = app.services.java_job.poll() {
        match result {
            Ok(runtime) => {
                app.toast("Java ready", &format!("Java {} is installed.", runtime.version));
                app.settings_ui.java_list = None;
            }
            Err(error) => app.toast_error("Java could not be installed", &error.to_string()),
        }
    }
    if let Some(Ok(list)) = app.services.java_scan.poll() {
        app.settings_ui.java_list = Some(list);
    }
    poll_horizon(app);
    // pings and disk sizes
    let mut i = 0;
    while i < app.services.ping_jobs.len() {
        if let Some(result) = app.services.ping_jobs[i].1.poll() {
            let (address, _) = app.services.ping_jobs.remove(i);
            let state = match result {
                Ok(status) => PingState::Online(status),
                Err(_) => PingState::Offline,
            };
            app.services.pings.insert(address, (state, now));
        } else {
            i += 1;
        }
    }
    let mut i = 0;
    while i < app.services.disk_jobs.len() {
        if let Some(result) = app.services.disk_jobs[i].1.poll() {
            let (id, _) = app.services.disk_jobs.remove(i);
            if let Ok(size) = result {
                app.services.disk.insert(id, size);
            }
        } else {
            i += 1;
        }
    }
}

fn poll_sessions(app: &mut App) {
    let ids: Vec<u64> = app.services.sessions.keys().copied().collect();
    for id in ids {
        let mut next: Option<Session> = None;
        let mut remove = false;
        let mut needs_sign_in = false;
        match app.services.sessions.get_mut(&id) {
            Some(Session::Preparing { job, .. }) => {
                if let Some(result) = job.poll() {
                    match result {
                        Ok(Launchable::Java(prepared)) => match GameProcess::spawn(&prepared) {
                            Ok(game) => {
                                next = Some(Session::Running { game, started: rus_core::now() });
                                if let Some(inst) = app.state.instance_mut(id) {
                                    inst.installed_profile = Some(prepared.profile_id.clone());
                                    inst.last_played = Some(rus_core::now());
                                }
                            }
                            Err(error) => next = Some(Session::Failed { message: error.to_string(), java_major: None }),
                        },
                        Ok(Launchable::Horizon { command, log_dir, version }) => {
                            match GameProcess::spawn_command(command, &log_dir) {
                                Ok(game) => {
                                    next = Some(Session::Running { game, started: rus_core::now() });
                                    if let Some(inst) = app.state.instance_mut(id) {
                                        inst.installed_profile = version.clone().or(Some("horizon".into()));
                                        inst.last_played = Some(rus_core::now());
                                        if let Some(link) = inst.horizon.as_mut() {
                                            link.version = version;
                                        }
                                    }
                                }
                                Err(error) => {
                                    next = Some(Session::Failed { message: error.to_string(), java_major: None })
                                }
                            }
                        }
                        Err(Error::Cancelled) => remove = true,
                        Err(Error::Auth(message)) => {
                            next = Some(Session::Failed { message, java_major: None });
                            needs_sign_in = true;
                        }
                        Err(Error::JavaMissing { major }) => {
                            next = Some(Session::Failed {
                                message: format!("Java {major} is missing."),
                                java_major: Some(major),
                            });
                        }
                        Err(error) => next = Some(Session::Failed { message: error.to_string(), java_major: None }),
                    }
                }
            }
            Some(Session::Running { game, started }) => {
                if let Some(exit) = game.poll().cloned() {
                    let started = *started;
                    remove = true;
                    let crashed = exit.crashed();
                    if let Some(inst) = app.state.instance_mut(id) {
                        inst.play_secs += (rus_core::now() - started).max(0) as u64;
                        inst.last_played = Some(rus_core::now());
                    }
                    app.save_soon();
                    app.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    let name = app.state.instance(id).map(|i| i.name.clone()).unwrap_or_default();
                    if crashed {
                        app.notify(
                            &format!("{name} stopped unexpectedly"),
                            &exit.tail.last().cloned().unwrap_or_default(),
                            Tone::Danger,
                        );
                        app.open_modal(Modal::Crash { instance: id, code: exit.code, tail: exit.tail.clone() });
                    } else {
                        app.toast(
                            &format!("{name} closed"),
                            &format!("Played for {}.", crate::widgets::played(exit.seconds)),
                        );
                    }
                }
            }
            _ => {}
        }
        if remove {
            app.services.sessions.remove(&id);
            app.refresh_instance(id);
        } else if let Some(session) = next {
            let started_game = matches!(session, Session::Running { .. });
            if let Session::Failed { message, java_major } = &session {
                let name = app.state.instance(id).map(|i| i.name.clone()).unwrap_or_default();
                if needs_sign_in {
                    crate::accounts::launch_needs_sign_in(app);
                } else if message == HORIZON_SIGN_IN {
                    app.open_modal(Modal::HorizonSignIn { instance: Some(id) });
                } else if let Some(major) = java_major {
                    app.open_modal(Modal::JavaMissing { instance: id, major: *major });
                } else {
                    app.notify(&format!("{name} could not start"), message, Tone::Danger);
                }
            }
            app.services.sessions.insert(id, session);
            if started_game {
                app.save_soon();
                if app.state.settings.close_on_play {
                    app.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
        }
    }
}

fn poll_installs(app: &mut App) {
    let mut i = 0;
    while i < app.services.installs.len() {
        let Some(result) = app.services.installs[i].job.poll() else {
            i += 1;
            continue;
        };
        let job = app.services.installs.remove(i);
        match result {
            Ok(done) => {
                if let Some(inst) = app.state.instance_mut(done.instance) {
                    for key in &done.replaced {
                        inst.content.remove(key);
                    }
                    for (rel, meta) in &done.metas {
                        let key = rus_core::content::meta_key(rel);
                        inst.content.insert(key, meta.clone());
                    }
                    let slugs: Vec<String> = done.metas.iter().map(|(_, m)| m.slug.clone()).collect();
                    inst.pending.retain(|p| p.slug.as_ref().is_none_or(|s| !slugs.contains(s)));
                }
                for (rel, _) in &done.metas {
                    app.services.updates.remove(&(done.instance, rus_core::content::meta_key(rel)));
                }
                app.save_soon();
                app.refresh_instance(done.instance);
                let extra = done.metas.len().saturating_sub(1);
                let text = if extra > 0 {
                    format!("with {extra} dependenc{}", if extra == 1 { "y" } else { "ies" })
                } else {
                    "Ready next time you play.".to_string()
                };
                app.toast(&format!("{} installed", done.title), &text);
            }
            Err(error) => app.toast_error(&format!("{} was not installed", job.title), &error.to_string()),
        }
    }
}

fn poll_modpacks(app: &mut App) {
    if let Some(result) = app.services.modpack_job.poll() {
        match result {
            Ok((path, info, title, icon)) => {
                let name = if info.name.is_empty() { title.clone() } else { info.name.clone() };
                match app.state.create(&app.root.clone(), &name, &info.game_version, info.loader) {
                    Ok(id) => {
                        if let Some(inst) = app.state.instance_mut(id) {
                            inst.loader_version = info.loader_version.clone();
                            inst.origin = rus_core::instance::Origin::Modpack {
                                project: title.clone(),
                                version: info.version.clone(),
                            };
                            if let Some(icon) = icon {
                                inst.cover = rus_core::instance::Cover::Custom(icon);
                            }
                        }
                        let dir = app.state.instance(id).map(|i| i.path(&app.root)).unwrap_or_default();
                        let threads = app.state.settings.threads();
                        let job = Job::spawn(Progress::with_waker(app.services.w()), move |p| {
                            let (_, metas) = modrinth::install_pack(&path, &dir, threads, p)?;
                            let _ = std::fs::remove_file(&path);
                            Ok(metas)
                        });
                        app.services.pack_install = Some((id, job));
                        app.save_soon();
                        app.select(id);
                        app.go(Page::Instance(id));
                    }
                    Err(error) => app.toast_error("Could not create the instance", &error.to_string()),
                }
            }
            Err(error) => app.toast_error("Modpack failed", &error.to_string()),
        }
    }
    let finished = match app.services.pack_install.as_mut() {
        Some((id, job)) => job.poll().map(|r| (*id, r)),
        None => None,
    };
    if let Some((id, result)) = finished {
        app.services.pack_install = None;
        match result {
            Ok(metas) => {
                if let Some(inst) = app.state.instance_mut(id) {
                    for (key, meta) in metas {
                        inst.content.insert(key, meta);
                    }
                }
                app.save_soon();
                app.refresh_instance(id);
                app.toast("Modpack installed", "Press Play when you are ready.");
            }
            Err(error) => app.toast_error("Modpack failed", &error.to_string()),
        }
    }
}

fn poll_skin(app: &mut App) {
    if let Some(result) = app.services.injector_job.poll() {
        match result {
            Ok(path) => app.services.injector = Some(path),
            Err(error) => app.notify(
                "Skins stay in the launcher",
                &format!("authlib-injector could not be downloaded. {error}"),
                Tone::Warning,
            ),
        }
    }
    if let Some(result) = app.services.skin_job.poll() {
        match result {
            Ok(found) => {
                let s = &mut app.state.settings.skin;
                if s.source != rus_core::settings::SkinSource::Local {
                    s.url = found.url.clone();
                }
                s.model = found.model.clone();
                s.uuid = found.uuid.clone();
                s.account = Some(found.name.clone());
                let source = s.source.label();
                // a nickname lookup brings that nickname's cape along (Ely.by,
                // TLauncher, Mojang); it is worn unless the player picked one
                let looked_up = s.source != rus_core::settings::SkinSource::Local;
                if looked_up {
                    s.cape_url = found.cape_url.clone();
                }
                let own_cape = !s.cape_path.is_empty();
                app.services.skin_status =
                    (format!("{} wears a {} skin from {source}.", found.name, found.model), Tone::Success);
                app.save_soon();
                // Settings > Skin is the offline accounts' skin
                if crate::accounts::active(app).kind == AccountKind::Offline {
                    for key in ["skin:face", "skin:front", "skin:back"] {
                        app.textures.forget(key);
                    }
                    let data_dir = app.data_dir.clone();
                    let cape = found.cape.clone();
                    app.services.wear(found, &data_dir);
                    if looked_up && !own_cape {
                        app.services.cape_status = match &cape {
                            Some(_) => ("Wearing the cape that came with this skin.".into(), Tone::Success),
                            None => (String::new(), Tone::Info),
                        };
                        app.services.set_cape(cape, &data_dir);
                    }
                }
            }
            Err(error) => {
                app.services.skin_status = (error.to_string(), Tone::Danger);
            }
        }
    }
}

fn poll_cape(app: &mut App) {
    if let Some(result) = app.services.cape_job.poll() {
        let active = crate::accounts::active(app);
        match result {
            Ok(cape) if active.kind == AccountKind::Offline && app.state.settings.skin.cape_path.is_empty() => {
                app.services.cape_status = ("Wearing the cape that came with your skin.".into(), Tone::Success);
                let data_dir = app.data_dir.clone();
                app.services.set_cape(Some(cape), &data_dir);
            }
            Ok(_) => {}
            Err(error) => app.services.cape_status = (error.to_string(), Tone::Warning),
        }
    }
}

fn poll_release(app: &mut App) {
    if let Some(result) = app.services.release_job.poll() {
        app.services.release_checked = true;
        if let Ok(Some(release)) = result {
            let newer = rus_core::updater::newer(&release.tag, rus_core::VERSION);
            let skipped = app.state.settings.skip_version == release.tag;
            if newer && release.asset.is_some() {
                app.notify(
                    &format!("Rus Launcher {} is out", rus_core::updater::version_label(&release.tag)),
                    "Open Settings → Launcher to update.",
                    Tone::Info,
                );
                if !skipped && app.screenshot.is_none() {
                    app.open_modal(Modal::Update);
                }
                app.services.release = Some(release);
            }
        }
    }
    if let Some(result) = app.services.release_download.poll() {
        match result {
            Ok(path) => app.services.release_ready = Some(path),
            Err(error) => app.toast_error("The update did not finish", &error.to_string()),
        }
    }
}

pub fn start_horizon(
    app: &mut App,
    label: &str,
    work: impl FnOnce(&Progress) -> Result<HorizonOutcome> + Send + 'static,
) {
    app.services.horizon.busy_label = label.to_string();
    let w = app.services.w();
    app.services.horizon_job.start(w, work);
}

/// Installs or updates Horizon's launcher.
pub fn horizon_install(app: &mut App) {
    let home = app.root.horizon();
    start_horizon(app, "Installing Horizon's launcher", move |p| {
        let release = horizon::latest_launcher()?;
        Ok(HorizonOutcome::Installed(horizon::install_launcher(&home, &release, p)?))
    });
}

pub fn horizon_refresh(app: &mut App) {
    let Some(installed) = app.services.horizon.installed.clone() else { return };
    start_horizon(app, "Asking Horizon", move |_| {
        let cli = horizon::Cli::new(&installed.exe);
        let accounts = cli.accounts()?;
        let versions = cli.installed_versions().unwrap_or_default();
        Ok(HorizonOutcome::Accounts(accounts, versions))
    });
}

pub fn horizon_sign_in(app: &mut App) {
    let Some(installed) = app.services.horizon.installed.clone() else {
        horizon_install(app);
        return;
    };
    let cli = horizon::Cli::new(&installed.exe);
    match cli.start_sign_in() {
        Ok(mut child) => {
            let (tx, rx) = std::sync::mpsc::channel();
            for stream in [
                child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
                child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            ]
            .into_iter()
            .flatten()
            {
                let tx = tx.clone();
                let waker = app.services.waker.clone();
                let _ = std::thread::Builder::new().name("rus-horizon-signin".into()).spawn(move || {
                    use std::io::BufRead;
                    for line in std::io::BufReader::new(stream).lines().map_while(|l| l.ok()) {
                        let _ = tx.send(line);
                        waker();
                    }
                });
            }
            app.services.horizon.sign_in = Some(SignIn { child, link: None, code: None, rx, done: None });
        }
        Err(error) => app.toast_error("Horizon sign-in did not start", &error.to_string()),
    }
}

fn poll_horizon(app: &mut App) {
    if let Some(result) = app.services.horizon_job.poll() {
        app.services.horizon.busy_label.clear();
        match result {
            Ok(HorizonOutcome::Installed(found)) => {
                app.toast(
                    "Horizon's launcher is ready",
                    &format!("Version {} from Horizon's GitHub releases, signature checked.", found.version),
                );
                app.services.horizon.installed = Some(found);
                horizon_refresh(app);
            }
            Ok(HorizonOutcome::Accounts(accounts, versions)) => {
                app.services.horizon.accounts = Some(accounts);
                app.services.horizon.versions = Some(versions);
            }
            Ok(HorizonOutcome::Mods(id, list)) => {
                app.services.horizon.mods.insert(id, list);
            }
            Err(error) => app.toast_error("Horizon", &error.to_string()),
        }
    }
    let mut finished = None;
    if let Some(sign_in) = app.services.horizon.sign_in.as_mut() {
        while let Ok(line) = sign_in.rx.try_recv() {
            if let Some((link, code)) = horizon::parse_device_code(&line) {
                sign_in.link = Some(link);
                sign_in.code = Some(code);
            } else if line.starts_with("Signed in as") {
                sign_in.done = Some(Ok(line.clone()));
            } else if line.to_lowercase().contains("error") {
                sign_in.done = Some(Err(line.clone()));
            }
        }
        if let Ok(Some(status)) = sign_in.child.try_wait() {
            finished = Some(if status.success() {
                sign_in.done.clone().unwrap_or(Ok("Signed in.".into()))
            } else {
                sign_in.done.clone().unwrap_or(Err("Sign-in did not finish.".into()))
            });
        }
    }
    if let Some(result) = finished {
        app.services.horizon.sign_in = None;
        match result {
            Ok(text) => {
                app.toast("Microsoft account ready", &text);
                horizon_refresh(app);
                if let Some(Modal::HorizonSignIn { .. }) = app.modal {
                    app.modal = None;
                }
            }
            Err(text) => app.toast_error("Sign-in failed", &text),
        }
    }
}
