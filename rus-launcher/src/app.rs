//! The application: state, routing and the frame loop.
//!
//! The UI thread never waits on disk or network: every slow thing is a
//! [`rus_core::task::Job`] whose waker asks egui for a repaint. With nothing
//! running and no animation, egui sleeps until the next input event, so the
//! idle launcher uses no CPU.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Context, Id};
use rus_core::cache::Cache;
use rus_core::content::Kind;
use rus_core::instance::Loader;
use rus_core::modrinth::Modrinth;
use rus_core::paths::GameRoot;
use rus_core::state::State;
use rus_core::task::Waker;

use crate::services::{Services, Session};
use crate::textures::Textures;
use crate::ui::toasts::Toasts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Accounts,
    Skin,
    Cosmetics,
    Game,
    Java,
    Launcher,
    Horizon,
    About,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 8] = [
        SettingsSection::Accounts,
        SettingsSection::Skin,
        SettingsSection::Cosmetics,
        SettingsSection::Game,
        SettingsSection::Java,
        SettingsSection::Launcher,
        SettingsSection::Horizon,
        SettingsSection::About,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Accounts => "Accounts",
            SettingsSection::Skin => "Skin",
            SettingsSection::Cosmetics => "Cosmetics",
            SettingsSection::Game => "Game",
            SettingsSection::Java => "Java",
            SettingsSection::Launcher => "Launcher",
            SettingsSection::Horizon => "Horizon",
            SettingsSection::About => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceTab {
    Overview,
    Content(Kind),
    Servers,
    Worlds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Library,
    Browse,
    Instance(u64),
    Settings(SettingsSection),
}

impl Page {
    pub fn key(self) -> String {
        match self {
            Page::Home => "home".into(),
            Page::Library => "library".into(),
            Page::Browse => "browse".into(),
            Page::Instance(id) => format!("instance-{id}"),
            Page::Settings(s) => format!("settings-{s:?}"),
        }
    }
}

/// What the player wants the launch to do once the game is up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Join {
    #[default]
    None,
    Server(String),
    World(String),
}

/// One notification in the bell's list.
#[derive(Debug, Clone)]
pub struct Notification {
    pub title: String,
    pub text: String,
    pub at: i64,
    pub tone: crate::widgets::Tone,
}

/// Everything the Library page remembers between frames.
#[derive(Default)]
pub struct LibraryUi {
    pub filter: usize,
    pub query: String,
    pub focus: Option<usize>,
    pub menu: Option<(u64, egui::Pos2)>,
}

#[derive(Default)]
pub struct InstanceUi {
    pub tab: Option<InstanceTab>,
    pub filter: String,
    pub add_name: String,
    pub server_name: String,
    pub server_address: String,
    /// Content scans by (instance, kind); refreshed after any change.
    pub scans: HashMap<(u64, Kind), Vec<rus_core::content::Item>>,
    pub worlds: HashMap<u64, Vec<rus_core::worlds::World>>,
}

pub struct BrowseUi {
    pub query: String,
    pub last_query: Option<rus_core::modrinth::Query>,
    pub kind: usize,
    pub loader: Option<Loader>,
    pub version_filter: Option<String>,
    pub categories: HashSet<String>,
    pub sort: rus_core::modrinth::Sort,
    pub target: Option<u64>,
    pub hits: Vec<rus_core::modrinth::Hit>,
    pub total: usize,
    pub error: Option<String>,
    pub searched: bool,
    pub horizon_source: rus_core::horizon::ModSource,
    pub horizon_hits: Vec<rus_core::horizon::HorizonMod>,
    pub follow_instance: bool,
    pub typed_at: f64,
}

impl Default for BrowseUi {
    fn default() -> Self {
        Self {
            query: String::new(),
            last_query: None,
            kind: 0,
            loader: None,
            version_filter: None,
            categories: HashSet::new(),
            sort: rus_core::modrinth::Sort::Relevance,
            target: None,
            hits: Vec::new(),
            total: 0,
            error: None,
            searched: false,
            horizon_source: rus_core::horizon::ModSource::Horizon,
            horizon_hits: Vec::new(),
            follow_instance: true,
            typed_at: 0.0,
        }
    }
}

pub const BROWSE_TYPES: [(&str, &str); 4] =
    [("mod", "Mods"), ("resourcepack", "Resource packs"), ("shader", "Shaders"), ("modpack", "Modpacks")];

#[derive(Default)]
pub struct SettingsUi {
    pub nickname: String,
    pub local_path: String,
    /// The cape PNG path typed under Settings > Skin.
    pub cape_path: String,
    pub back: bool,
    /// The Cosmetics preview is turned around.
    pub cosmetics_back: bool,
    pub game_root: String,
    pub jvm_args: String,
    pub java_list: Option<Vec<rus_core::java::Runtime>>,
    /// Settings > Cosmetics > My own: the typed path, the slot it goes to
    /// (0 skin, 1 cape, 2 card), the last message, the look as saved on disk
    /// (read once, then after each change) and a counter for preview textures.
    pub own_path: String,
    pub own_slot: usize,
    pub own_status: Option<(String, crate::widgets::Tone)>,
    pub own_look: Option<rus_core::share::Look>,
    pub own_rev: u32,
    /// Screenshot mode: keep "My own" in view.
    pub own_scroll: bool,
}

pub struct App {
    pub ctx: Context,
    pub data_dir: PathBuf,
    pub state: State,
    pub root: GameRoot,
    pub cache: Cache,
    pub modrinth: Modrinth,
    pub textures: Textures,
    pub services: Services,
    pub page: Page,
    pub page_since: f64,
    pub history: Vec<Page>,
    pub modal: Option<crate::ui::modals::Modal>,
    pub modal_since: f64,
    pub palette: Option<crate::ui::palette::Palette>,
    pub toasts: Toasts,
    pub notifications: Vec<Notification>,
    pub unread: bool,
    pub popover: Option<crate::ui::shell::Popover>,
    pub popover_anchor: egui::Rect,
    pub library: LibraryUi,
    pub instance_ui: InstanceUi,
    pub browse: BrowseUi,
    pub settings_ui: SettingsUi,
    pub home_slide: usize,
    pub home_slide_since: f64,
    pub dirty: bool,
    pub saved_at: Instant,
    pub started: Instant,
    /// The startup window (update gate), while it is up.
    pub boot: Option<crate::boot::Boot>,
    pub screenshot: Option<crate::shots::ShotPlan>,
    pub frame: u64,
    pub window: crate::window::Window,
    /// Own skin/cape/card sharing (rus-core share.rs): reads one local file every
    /// 2 s; the DHT runs only while a game reports another Rus player on its server.
    pub share: rus_core::share::Service,
}

impl App {
    /// `gate`: open with the startup window (see `crate::boot`).
    pub fn new(cc: &eframe::CreationContext<'_>, gate: bool) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let data_dir = rus_core::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("rus-launcher"));
        let _ = std::fs::create_dir_all(&data_dir);
        let state = State::load(&data_dir);
        let root = state.game_root(&data_dir);
        let cache = Cache::new(data_dir.join("cache"));
        // stale cache entries go in the background; startup never waits on it
        {
            let cache = cache.clone();
            let _ = std::thread::Builder::new().name("rus-prune".into()).spawn(move || {
                cache.prune(Duration::from_secs(30 * 86_400));
            });
        }
        let ctx = cc.egui_ctx.clone();
        let waker_ctx = ctx.clone();
        let waker: Waker = std::sync::Arc::new(move || waker_ctx.request_repaint());
        let screenshot = crate::shots::ShotPlan::from_env();
        let held = screenshot.as_ref().is_some_and(|plan| plan.page == "splash");
        let boot = gate.then(|| crate::boot::Boot::new(&cc.egui_ctx, held));
        let window = crate::window::Window::new(&data_dir, screenshot.is_some() && !gate, gate);
        let share = rus_core::share::Service::start(data_dir.clone());
        let mut app = Self {
            textures: Textures::new(cache.clone()),
            modrinth: Modrinth::new(cache.clone()),
            services: Services::new(waker, rus_core::accounts::store_for(&data_dir)),
            ctx,
            data_dir,
            state,
            root,
            cache,
            page: Page::Home,
            page_since: 0.0,
            history: Vec::new(),
            modal: None,
            modal_since: 0.0,
            palette: None,
            toasts: Toasts::default(),
            notifications: Vec::new(),
            unread: false,
            popover: None,
            popover_anchor: egui::Rect::NOTHING,
            library: LibraryUi::default(),
            instance_ui: InstanceUi::default(),
            browse: BrowseUi::default(),
            settings_ui: SettingsUi::default(),
            home_slide: 0,
            home_slide_since: 0.0,
            dirty: false,
            saved_at: Instant::now(),
            started: Instant::now(),
            boot,
            screenshot,
            frame: 0,
            window,
            share,
        };
        app.settings_ui.nickname = app.state.settings.skin.nickname.clone();
        app.settings_ui.local_path = app.state.settings.skin.local_path.clone();
        app.settings_ui.cape_path = app.state.settings.skin.cape_path.clone();
        app.settings_ui.game_root = app.state.settings.game_root.clone();
        app.settings_ui.jvm_args = app.state.settings.jvm_args.clone();
        if app.state.migrated_from.is_some() {
            app.notify(
                "Welcome to Rus Launcher 0.5",
                "Your instances, servers and settings came over. Mods the old version only listed are waiting under each instance's Mods tab.",
                crate::widgets::Tone::Info,
            );
            app.state.migrated_from = None;
            app.dirty = true;
        }
        app.services.boot(&app.state, &app.root, &app.cache, &app.data_dir, gate);
        crate::accounts::apply(&mut app);
        if let Some(plan) = app.screenshot.clone() {
            plan.apply(&mut app);
        }
        app
    }

    pub fn now(&self) -> f64 {
        self.ctx.input(|i| i.time)
    }

    pub fn waker(&self) -> Waker {
        self.services.waker.clone()
    }

    pub fn save_soon(&mut self) {
        self.dirty = true;
    }

    pub fn save_now(&mut self) {
        match self.state.save(&self.data_dir) {
            Ok(()) => {
                self.dirty = false;
                self.saved_at = Instant::now();
            }
            Err(error) => self.toast_error("Settings could not be saved", &error.to_string()),
        }
    }

    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.history.push(self.page);
            if self.history.len() > 30 {
                self.history.remove(0);
            }
            self.page = page;
            self.page_since = self.now();
            self.popover = None;
            if let Page::Instance(id) = page {
                self.instance_ui.tab = Some(InstanceTab::Overview);
                self.refresh_instance(id);
            }
        }
    }

    pub fn back(&mut self) {
        if let Some(page) = self.history.pop() {
            self.page = page;
            self.page_since = self.now();
        }
    }

    /// Re-reads an instance's folders (content, worlds, size) in the background.
    pub fn refresh_instance(&mut self, id: u64) {
        let Some(instance) = self.state.instance(id).cloned() else { return };
        let dir = instance.path(&self.root);
        for kind in Kind::ALL {
            let items = rus_core::content::scan(&dir, kind, &instance.content);
            self.instance_ui.scans.insert((id, kind), items);
        }
        self.instance_ui.worlds.insert(id, rus_core::worlds::list(&dir));
        self.services.measure_disk(id, dir);
        rus_core::content::sweep_trash(&instance.path(&self.root));
    }

    pub fn select(&mut self, id: u64) {
        if self.state.selected != Some(id) {
            self.state.selected = Some(id);
            self.save_soon();
        }
    }

    pub fn notify(&mut self, title: &str, text: &str, tone: crate::widgets::Tone) {
        self.notifications
            .insert(0, Notification { title: title.to_string(), text: text.to_string(), at: rus_core::now(), tone });
        self.notifications.truncate(40);
        self.unread = true;
    }

    pub fn toast(&mut self, title: &str, text: &str) {
        let now = self.now();
        self.toasts.push(now, crate::widgets::Tone::Success, title, text, None);
    }

    pub fn toast_info(&mut self, title: &str, text: &str) {
        let now = self.now();
        self.toasts.push(now, crate::widgets::Tone::Info, title, text, None);
    }

    pub fn toast_error(&mut self, title: &str, text: &str) {
        let now = self.now();
        self.toasts.push(now, crate::widgets::Tone::Danger, title, text, None);
        self.notify(title, text, crate::widgets::Tone::Danger);
    }

    pub fn toast_undo(&mut self, title: &str, text: &str, undo: crate::ui::toasts::Undo) {
        let now = self.now();
        self.toasts.push(now, crate::widgets::Tone::Info, title, text, Some(undo));
    }

    pub fn open_modal(&mut self, modal: crate::ui::modals::Modal) {
        self.modal = Some(modal);
        self.modal_since = self.now();
        self.popover = None;
        self.palette = None;
    }

    pub fn session(&self, id: u64) -> Option<&Session> {
        self.services.sessions.get(&id)
    }

    pub fn running_any(&self) -> bool {
        self.services.sessions.values().any(|s| matches!(s, Session::Running { .. }))
    }

    /// The instance the play bar and Browse act on.
    pub fn selected_id(&self) -> Option<u64> {
        self.state.selected.filter(|id| self.state.instance(*id).is_some())
    }

    fn keyboard(&mut self, ctx: &Context) {
        let (palette, escape, slash, back) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::K),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Slash),
                (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
                    || i.pointer.button_pressed(egui::PointerButton::Extra1),
            )
        });
        if back && self.modal.is_none() && self.palette.is_none() && !ctx.wants_keyboard_input() {
            self.back();
        }
        if palette {
            if self.palette.is_some() {
                self.palette = None;
            } else {
                self.palette = Some(crate::ui::palette::Palette::new(self.now()));
                self.popover = None;
            }
        }
        if escape {
            if self.palette.is_some() {
                self.palette = None;
            } else if self.popover.is_some() {
                self.popover = None;
            } else if self.modal.is_some() {
                self.modal = None;
            } else if self.library.menu.is_some() {
                self.library.menu = None;
            }
        }
        if slash && self.page == Page::Browse && !ctx.wants_keyboard_input() {
            ctx.memory_mut(|m| m.request_focus(Id::new("browse-search")));
        }
    }

    fn autosave(&mut self) {
        if self.dirty && self.saved_at.elapsed() > Duration::from_millis(600) {
            self.save_now();
        } else if self.dirty {
            self.ctx.request_repaint_after(Duration::from_millis(700));
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // the darkest surface, so nothing around the startup window or a
        // resize flashes another shade
        egui::Rgba::from(crate::theme::BG_0).to_array()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.window.flush();
        self.save_now();
    }

    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.frame += 1;
        self.window.update(ctx, frame);
        self.textures.pump(ctx);
        crate::services::poll(self);
        // the startup window: the update gate, then it grows into the launcher
        if self.boot.is_some() && crate::boot::show(self, ctx) {
            self.autosave();
            crate::shots::after_frame(self, ctx);
            return;
        }
        self.keyboard(ctx);
        crate::ui::shell::frame(self, ctx);
        crate::ui::modals::show(self, ctx);
        crate::ui::palette::show(self, ctx);
        crate::ui::toasts::show(self, ctx);
        crate::window::resize_edges(ctx);
        self.autosave();
        if self.textures.loading() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if self.running_any() {
            // the session clock on the play bar ticks once a second
            ctx.request_repaint_after(Duration::from_millis(1000));
        }
        crate::shots::after_frame(self, ctx);
    }
}
