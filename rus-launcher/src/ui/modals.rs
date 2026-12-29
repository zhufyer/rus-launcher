//! Modal windows: New instance, Import, Edit, Delete, Dependencies, Mod
//! details, Launcher update, Java missing, Horizon sign-in, crash report,
//! quit while running. A scrim blurs the page; the window scales in.

use egui::{Color32, Context, Id, Order, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};
use rus_core::accounts::{Account, AccountKind};
use rus_core::content::Kind;
use rus_core::instance::{Cover, Loader};

use crate::app::{App, Join, Page};
use crate::icons::{self, Icon};
use crate::services::{self, Plan};
use crate::theme::*;
use crate::widgets::{self, Button, Field, Kind as BKind, Size, Tone};

#[derive(Clone, PartialEq, Eq)]
pub enum NewTab {
    New,
    Import,
}

#[derive(Clone)]
pub struct NewState {
    pub tab: NewTab,
    pub name: String,
    pub name_touched: bool,
    pub loader: Loader,
    pub family: Option<String>,
    pub version: Option<String>,
    pub import_path: String,
}

#[derive(Clone)]
pub struct EditState {
    pub id: u64,
    pub name: String,
    pub cover: Cover,
    pub custom: String,
    pub memory_override: bool,
    pub memory_gb: f32,
    pub java_path: String,
    pub jvm_args: String,
    pub loader_version: String,
    pub confirm_delete: bool,
}

/// The Add account window. Also used to sign in again.
#[derive(Clone)]
pub struct AddAccountState {
    pub kind: AccountKind,
    /// Offline or TLauncher name.
    pub name: String,
    pub login: String,
    pub password: String,
    pub totp: String,
    /// Ely.by asked for the two-factor code.
    pub need_totp: bool,
    pub error: Option<String>,
    pub password_error: bool,
    /// Signing in again to this account.
    pub again: Option<String>,
}

impl AddAccountState {
    pub fn new(kind: AccountKind) -> Self {
        Self {
            kind,
            name: String::new(),
            login: String::new(),
            password: String::new(),
            totp: String::new(),
            need_totp: false,
            error: None,
            password_error: false,
            again: None,
        }
    }

    /// Shows a sign-in error: Ely.by's two-factor prompt opens the code
    /// field, a wrong password or code marks the password.
    pub fn apply_error(&mut self, error: &rus_core::yggdrasil::AuthError) {
        use rus_core::yggdrasil::AuthError;
        if *error == AuthError::TwoFactorRequired {
            self.need_totp = true;
        }
        self.password_error = matches!(error, AuthError::WrongTwoFactor | AuthError::WrongCredentials);
        self.error = Some(error.to_string());
    }

    pub fn again(account: &Account) -> Self {
        let kind = if account.kind == AccountKind::Microsoft { AccountKind::Microsoft } else { AccountKind::ElyBy };
        let mut state = Self::new(kind);
        state.login = if account.login.is_empty() { account.name.clone() } else { account.login.clone() };
        state.again = Some(account.name.clone());
        state
    }
}

#[derive(Clone)]
pub enum Modal {
    AddAccount(AddAccountState),
    NewInstance(NewState),
    Edit(EditState),
    Dependencies { plan: Plan, ticks: Vec<bool> },
    ModDetails { project: String, kind: Kind, tab: usize, target: Option<u64> },
    Update,
    JavaMissing { instance: u64, major: u32 },
    HorizonSignIn { instance: Option<u64> },
    Crash { instance: u64, code: Option<i32>, tail: Vec<String> },
    QuitWhileRunning,
}

impl Modal {
    pub fn new_instance(app: &App) -> Modal {
        let latest =
            app.services.manifest.as_ref().map(|m| m.latest.release.clone()).unwrap_or_else(|| "26.4.1".into());
        Modal::NewInstance(NewState {
            tab: NewTab::New,
            name: String::new(),
            name_touched: false,
            loader: Loader::Vanilla,
            family: Some(rus_core::versions::family_of(&latest)),
            version: Some(latest),
            import_path: String::new(),
        })
    }

    pub fn new_horizon(app: &App) -> Modal {
        let mut modal = Self::new_instance(app);
        if let Modal::NewInstance(s) = &mut modal {
            s.loader = Loader::Horizon;
            s.family = Some(rus_core::versions::family_of(rus_core::horizon::GAME_VERSION));
            s.version = Some(rus_core::horizon::GAME_VERSION.into());
        }
        modal
    }

    pub fn import(app: &App) -> Modal {
        let mut modal = Self::new_instance(app);
        if let Modal::NewInstance(s) = &mut modal {
            s.tab = NewTab::Import;
        }
        modal
    }

    pub fn edit(app: &App, id: u64) -> Modal {
        let instance = app.state.instance(id).cloned();
        let Some(i) = instance else { return Modal::QuitWhileRunning };
        Modal::Edit(EditState {
            id,
            name: i.name.clone(),
            custom: match &i.cover {
                Cover::Custom(c) => c.clone(),
                _ => String::new(),
            },
            cover: i.cover.clone(),
            memory_override: i.memory_mb.is_some(),
            memory_gb: i.memory_mb.unwrap_or(app.state.settings.memory_mb) as f32 / 1024.0,
            java_path: i.java_path.clone().unwrap_or_default(),
            jvm_args: i.jvm_args.clone(),
            loader_version: i.loader_version.clone().unwrap_or_default(),
            confirm_delete: false,
        })
    }
}

/// Where a modal's footer button was pressed.
enum Act {
    None,
    Close,
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut modal) = app.modal.clone() else { return };
    let screen = ctx.screen_rect();
    let t = ease_out((((ctx.input(|i| i.time) - app.modal_since) as f32) / D_SLOW).min(1.0));
    if t < 1.0 {
        ctx.request_repaint();
    }
    // scrim
    let scrim = egui::Area::new(Id::new("modal-scrim")).order(Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(rect, 0.0, alpha(SCRIM, t));
        response
    });
    let (width, title): (f32, &str) = match &modal {
        Modal::NewInstance(_) => (1080.0, "New instance"),
        Modal::AddAccount(s) if s.again.is_some() && s.kind == AccountKind::Microsoft => {
            (600.0, "Sign in to Microsoft again")
        }
        Modal::AddAccount(s) if s.again.is_some() => (600.0, "Sign in to Ely.by again"),
        Modal::AddAccount(_) => (600.0, "Add account"),
        Modal::Edit(_) => (760.0, "Edit instance"),
        Modal::Dependencies { .. } => (560.0, "Also install"),
        Modal::ModDetails { .. } => (860.0, ""),
        Modal::Update => (560.0, "Update Rus Launcher"),
        Modal::JavaMissing { .. } => (520.0, "Java is missing"),
        Modal::HorizonSignIn { .. } => (560.0, "Sign in for Horizon"),
        Modal::Crash { .. } => (720.0, "The game stopped"),
        Modal::QuitWhileRunning => (480.0, "Quit while playing?"),
    };
    // never wider or taller than the window allows (1024x640 included)
    let width = width.min(screen.width() - 48.0);
    let max_h = screen.height() - 48.0;
    let mut act = Act::None;
    let window = egui::Area::new(Id::new("modal-window"))
        .order(Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(screen.center() + Vec2::new(0.0, 12.0 * (1.0 - t)))
        .show(ctx, |ui| {
            ui.set_opacity(t);
            egui::Frame::NONE
                .fill(BG_2)
                .stroke(line(LINE_2))
                .corner_radius(radius(R_XL))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 30],
                    blur: 80,
                    spread: 0,
                    color: Color32::from_black_alpha(200),
                })
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.set_max_height(max_h);
                    if !title.is_empty() {
                        header(ui, title, &mut act);
                    }
                    match &mut modal {
                        Modal::NewInstance(s) => new_instance(app, ui, s, &mut act),
                        Modal::AddAccount(s) => add_account(app, ui, s, &mut act),
                        Modal::Edit(s) => edit(app, ui, s, &mut act),
                        Modal::Dependencies { plan, ticks } => dependencies(app, ui, plan, ticks, &mut act),
                        Modal::ModDetails { project, kind, tab, target } => {
                            details(app, ui, project, *kind, tab, *target, &mut act)
                        }
                        Modal::Update => update(app, ui, &mut act),
                        Modal::JavaMissing { instance, major } => java_missing(app, ui, *instance, *major, &mut act),
                        Modal::HorizonSignIn { instance } => horizon_sign_in(app, ui, *instance, &mut act),
                        Modal::Crash { instance, code, tail } => crash(app, ui, *instance, *code, tail, &mut act),
                        Modal::QuitWhileRunning => quit(app, ui, &mut act),
                    }
                });
        });
    let clicked_scrim = scrim.inner.clicked()
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !window.response.rect.contains(p));
    match act {
        Act::Close => app.modal = None,
        Act::None => {
            if clicked_scrim {
                app.modal = None;
            } else if app.modal.is_some() && same_kind(app.modal.as_ref(), &modal) {
                app.modal = Some(modal);
            }
        }
    }
}

fn same_kind(current: Option<&Modal>, edited: &Modal) -> bool {
    matches!(
        (current, edited),
        (Some(Modal::NewInstance(_)), Modal::NewInstance(_))
            | (Some(Modal::AddAccount(_)), Modal::AddAccount(_))
            | (Some(Modal::Edit(_)), Modal::Edit(_))
            | (Some(Modal::Dependencies { .. }), Modal::Dependencies { .. })
            | (Some(Modal::ModDetails { .. }), Modal::ModDetails { .. })
            | (Some(Modal::Update), Modal::Update)
            | (Some(Modal::JavaMissing { .. }), Modal::JavaMissing { .. })
            | (Some(Modal::HorizonSignIn { .. }), Modal::HorizonSignIn { .. })
            | (Some(Modal::Crash { .. }), Modal::Crash { .. })
            | (Some(Modal::QuitWhileRunning), Modal::QuitWhileRunning)
    )
}

fn header(ui: &mut Ui, title: &str, act: &mut Act) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
    let g = widgets::galley(ui, title, h3(), TEXT_1, f32::INFINITY);
    ui.painter().galley(Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, TEXT_1);
    let close = Rect::from_center_size(Pos2::new(rect.right() - 32.0, rect.center().y), Vec2::splat(34.0));
    let r = ui.interact(close, Id::new("modal-close"), Sense::click());
    if widgets::icon_button_at(ui, close, r, Icon::Close, "Close (Esc)", false).clicked() {
        *act = Act::Close;
    }
    ui.painter()
        .line_segment([Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())], line(LINE_1));
}

fn modal_body(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical()
        .id_salt("modal-body")
        .max_height(ui.available_height() - 76.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(28, 20)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
        });
}

/// Footer with buttons laid out from the right. Returns the index clicked.
fn footer(ui: &mut Ui, left: Option<&str>, buttons: &[Button<'_>]) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 72.0), Sense::hover());
    ui.painter().line_segment([rect.left_top(), rect.right_top()], line(LINE_1));
    if let Some(text) = left {
        let g = widgets::galley(ui, text, small(), TEXT_3, rect.width() * 0.55);
        ui.painter().galley(Pos2::new(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, TEXT_3);
    }
    let mut x = rect.right() - 28.0;
    let mut clicked = None;
    for (i, b) in buttons.iter().enumerate().rev() {
        let size = b.measure(ui);
        let r = Rect::from_min_size(Pos2::new(x - size.x, rect.center().y - size.y / 2.0), size);
        let button = Button {
            label: b.label,
            kind: b.kind,
            size: b.size,
            icon: b.icon,
            enabled: b.enabled,
            busy: b.busy,
            width: b.width,
        };
        if button.show_at(ui, r, Id::new(("modal-footer", i))).clicked() {
            clicked = Some(i);
        }
        x = r.left() - 10.0;
    }
    clicked
}

/* ---------------------------------------------------------- add account */

/// The five kinds side by side, each with its service icon.
fn kind_tiles(app: &mut App, ui: &mut Ui, s: &mut AddAccountState, busy: bool) {
    let ms_ready = crate::accounts::ms_client_id(app).is_some();
    let gap = 8.0;
    let n = AccountKind::ALL.len() as f32;
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 88.0), Sense::hover());
    let w = (row.width() - gap * (n - 1.0)) / n;
    for (i, kind) in AccountKind::ALL.into_iter().enumerate() {
        let rect =
            Rect::from_min_size(Pos2::new(row.left() + i as f32 * (w + gap), row.top()), Vec2::new(w, row.height()));
        let response = ui.interact(rect, Id::new(("account-kind", i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() && !busy, D_FAST);
        let on = s.kind == kind;
        let dim = kind == AccountKind::Microsoft && !ms_ready;
        ui.painter().rect_filled(rect, radius(R_MD), if on { ACCENT_TINT } else { mix(BG_3, BG_4, hover) });
        ui.painter().rect_stroke(
            rect,
            radius(R_MD),
            if on { egui::Stroke::new(1.5_f32, alpha(ACCENT, 0.8)) } else { line(LINE_2) },
            StrokeKind::Inside,
        );
        let icon = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 26.0), Vec2::splat(28.0));
        crate::ui::paint_kind_icon(app, ui, icon, kind, dim);
        let color = if dim { TEXT_3 } else { TEXT_1 };
        let g = widgets::galley_line(ui, kind.label(), semibold(13.5), color, w - 8.0);
        ui.painter().galley(Pos2::new(rect.center().x - g.size().x / 2.0, rect.top() + 48.0), g, color);
        let tag = if dim { "Coming soon" } else { kind.tagline() };
        let g = widgets::galley_line(ui, tag, caption(), if dim { TEXT_4 } else { TEXT_3 }, w - 8.0);
        ui.painter().galley(Pos2::new(rect.center().x - g.size().x / 2.0, rect.top() + 66.0), g, TEXT_3);
        let tip = if dim { rus_core::microsoft::UNAVAILABLE } else { kind.about() };
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() && !busy {
            s.kind = kind;
            s.error = None;
            s.password_error = false;
        }
    }
}

fn add_account(app: &mut App, ui: &mut Ui, s: &mut AddAccountState, act: &mut Act) {
    let busy = app.services.accounts.sign_in.busy();
    let ms_client = crate::accounts::ms_client_id(app);
    let horizon_here = rus_core::horizon::available_here();
    let horizon_installed = app.services.horizon.installed.is_some();
    let mut submit = false;
    modal_body(ui, |ui| {
        if s.again.is_none() {
            kind_tiles(app, ui, s, busy);
            ui.add_space(14.0);
        }
        widgets::para(ui, s.kind.about(), small(), TEXT_2);
        ui.add_space(16.0);
        let width = ui.available_width();
        match s.kind {
            AccountKind::Offline | AccountKind::TLauncher => {
                let label = if s.kind == AccountKind::TLauncher { "TLauncher nickname" } else { "Name in game" };
                widgets::overline_label(ui, label);
                let before = s.name.clone();
                let r = Field::new(&mut s.name, Id::new("account-name"))
                    .hint("3 to 16 letters, digits or _")
                    .icon(Icon::User)
                    .width(width)
                    .height(44.0)
                    .error(s.error.is_some())
                    .show(ui);
                if s.name != before {
                    s.error = None;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                if let Some(error) = &s.error {
                    ui.add_space(6.0);
                    widgets::para(ui, error, caption(), DANGER);
                }
                ui.add_space(14.0);
                if s.kind == AccountKind::TLauncher {
                    widgets::notice(
                        ui,
                        Tone::Info,
                        "Nickname only, offline servers.",
                        "TLauncher has no sign-in that other launchers may use, so Rus Launcher never asks for your TLauncher password. You play offline as this nickname, wearing the skin uploaded to TLauncher for it and the cape you pick under Settings > Skin. Offline-mode servers let you in; servers that check TLauncher or Microsoft logins do not.",
                        None,
                    );
                } else {
                    widgets::para(
                        ui,
                        "Offline accounts wear the skin and cape picked under Settings > Skin.",
                        caption(),
                        TEXT_3,
                    );
                }
            }
            AccountKind::Microsoft => microsoft_body(app, ui, s, ms_client.is_some(), busy),
            AccountKind::Horizon => {
                if !horizon_here {
                    widgets::notice(
                        ui,
                        Tone::Warning,
                        "Horizon publishes no launcher for this computer.",
                        "Windows (x64, ARM64), macOS and Linux x86-64 are supported.",
                        None,
                    );
                } else {
                    let accounts = app.services.horizon.accounts.clone().unwrap_or_default();
                    let (title, text) = match (horizon_installed, accounts.is_empty()) {
                        (true, false) => (
                            "Horizon's launcher is signed in.".to_string(),
                            format!(
                                "{}. Horizon instances play with this Microsoft account. Sign in again to add another.",
                                accounts.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
                            ),
                        ),
                        (true, true) => (
                            "Horizon's launcher signs you in.".to_string(),
                            "It shows a Microsoft code to enter at microsoft.com/link. Rus Launcher never sees your password or token; the account stays in Horizon's launcher and plays Horizon instances only.".to_string(),
                        ),
                        (false, _) => (
                            "Horizon's launcher is not installed yet.".to_string(),
                            "Install it under Settings > Horizon (from Horizon's GitHub releases, signature checked). Its own Microsoft sign-in then plays your Horizon instances.".to_string(),
                        ),
                    };
                    widgets::notice(ui, Tone::Info, &title, &text, None);
                }
                ui.add_space(10.0);
                if Button::ghost("playhorizon.dev").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
                    let _ = rus_core::paths::open(rus_core::horizon::WEBSITE);
                }
            }
            AccountKind::ElyBy => {
                if let Some(name) = &s.again {
                    widgets::notice(
                        ui,
                        Tone::Warning,
                        &format!("The sign-in for {name} has expired."),
                        "Enter your password once more to keep playing online.",
                        None,
                    );
                    ui.add_space(14.0);
                }
                widgets::overline_label(ui, "E-mail or nickname");
                let before = s.login.clone();
                Field::new(&mut s.login, Id::new("ely-login"))
                    .hint("you@example.com")
                    .icon(Icon::User)
                    .width(width)
                    .height(44.0)
                    .show(ui);
                if s.login != before {
                    // another account: its two-factor state is its own
                    s.need_totp = false;
                    s.totp.clear();
                    s.error = None;
                }
                ui.add_space(12.0);
                widgets::overline_label(ui, "Password");
                let before = s.password.clone();
                let r = Field::new(&mut s.password, Id::new("ely-password"))
                    .hint("Your Ely.by password")
                    .icon(Icon::Key)
                    .password(true)
                    .width(width)
                    .height(44.0)
                    .error(s.password_error)
                    .show(ui);
                if s.password != before {
                    s.password_error = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !s.need_totp {
                    submit = true;
                }
                if s.need_totp {
                    ui.add_space(12.0);
                    widgets::overline_label(ui, "Two-factor code");
                    let r = Field::new(&mut s.totp, Id::new("ely-totp"))
                        .hint("6 digits from your authenticator app")
                        .icon(Icon::Shield)
                        .width(width)
                        .height(44.0)
                        .show(ui);
                    s.totp.retain(|c| c.is_ascii_digit());
                    s.totp.truncate(8);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                }
                ui.add_space(14.0);
                if busy {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        widgets::spinner(ui.painter(), r, ACCENT, ui.input(|i| i.time));
                        widgets::para(ui, "Signing in to Ely.by…", small(), TEXT_2);
                    });
                    ui.ctx().request_repaint();
                    ui.add_space(10.0);
                }
                if let Some(error) = s.error.clone().filter(|_| !busy) {
                    let (tone, title) = error_look(s);
                    widgets::notice(ui, tone, title, &error, None);
                    ui.add_space(10.0);
                }
                widgets::para(
                    ui,
                    &format!(
                        "Your password goes only to authserver.ely.by and is never saved. The sign-in token is kept: {}",
                        app.services.accounts.tokens.describe()
                    ),
                    caption(),
                    TEXT_3,
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if Button::ghost("Create an Ely.by account").icon(Icon::External).size(Size::Sm).show(ui).clicked()
                    {
                        let _ = rus_core::paths::open("https://account.ely.by/register");
                    }
                    if Button::ghost("Forgot password").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
                        let _ = rus_core::paths::open("https://account.ely.by/forgot-password");
                    }
                });
            }
        }
    });
    let ready = match s.kind {
        AccountKind::ElyBy => {
            !s.login.trim().is_empty() && !s.password.is_empty() && (!s.need_totp || !s.totp.is_empty())
        }
        AccountKind::Microsoft => ms_client.is_some(),
        AccountKind::Horizon => horizon_here,
        AccountKind::Offline | AccountKind::TLauncher => !s.name.trim().is_empty(),
    };
    let main = match s.kind {
        AccountKind::ElyBy => "Sign in",
        AccountKind::Microsoft if busy => "Waiting for Microsoft",
        AccountKind::Microsoft => "Sign in with Microsoft",
        AccountKind::Horizon if horizon_installed => "Sign in with Horizon",
        AccountKind::Horizon => "Open Settings > Horizon",
        AccountKind::Offline | AccountKind::TLauncher => "Add account",
    };
    let left = match s.kind {
        AccountKind::ElyBy => "Ely.by is a free skin system with its own accounts.",
        AccountKind::TLauncher => "Nickname only, offline servers.",
        AccountKind::Offline => "No sign-in needed.",
        AccountKind::Microsoft if ms_client.is_none() => rus_core::microsoft::UNAVAILABLE,
        AccountKind::Microsoft => "You sign in at microsoft.com; no password here.",
        AccountKind::Horizon => "Horizon is made by the Horizon Team (LGPL-3.0).",
    };
    let clicked = footer(ui, Some(left), &[Button::new("Cancel"), Button::primary(main).enabled(ready).busy(busy)]);
    if clicked == Some(0) {
        crate::accounts::cancel_sign_in(app);
        *act = Act::Close;
        return;
    }
    if (clicked == Some(1) || submit) && ready && !busy {
        match s.kind {
            AccountKind::ElyBy => {
                s.error = None;
                s.password_error = false;
                let totp = s.need_totp.then(|| s.totp.clone());
                crate::accounts::start_sign_in(app, s.login.trim().to_string(), s.password.clone(), totp);
            }
            AccountKind::Microsoft => {
                s.error = None;
                crate::accounts::start_ms_sign_in(app);
            }
            AccountKind::Horizon => {
                if horizon_installed {
                    app.open_modal(Modal::HorizonSignIn { instance: None });
                    services::horizon_sign_in(app);
                } else {
                    *act = Act::Close;
                    app.go(Page::Settings(crate::app::SettingsSection::Horizon));
                }
            }
            kind => match crate::accounts::add_local(app, kind, &s.name) {
                Ok(()) => *act = Act::Close,
                Err(error) => s.error = Some(error),
            },
        }
    }
}

/// The tone and title of an Ely.by sign-in error.
fn error_look(s: &AddAccountState) -> (Tone, &'static str) {
    if s.need_totp && s.totp.is_empty() {
        (Tone::Warning, "Two-factor code needed.")
    } else {
        (Tone::Danger, "Could not sign in.")
    }
}

fn microsoft_body(app: &mut App, ui: &mut Ui, s: &mut AddAccountState, available: bool, busy: bool) {
    if !available {
        widgets::notice(
            ui,
            Tone::Info,
            rus_core::microsoft::UNAVAILABLE,
            "Microsoft sign-in needs an Azure app that Mojang has approved for Minecraft. Rus Launcher has applied for its own and will never borrow another launcher's. Until then, play with Ely.by, TLauncher or an offline account; Horizon instances sign in with Microsoft through Horizon's own launcher.",
            None,
        );
        return;
    }
    if let Some(name) = &s.again {
        widgets::notice(
            ui,
            Tone::Warning,
            &format!("The sign-in for {name} has expired."),
            "Sign in with Microsoft once more to keep playing online.",
            None,
        );
        ui.add_space(14.0);
    }
    match app.services.accounts.device_code().filter(|_| busy) {
        Some(code) => {
            widgets::overline_label(ui, "Your code");
            let g = widgets::galley_spaced(ui, &code.user_code, semibold(30.0), TEXT_1, f32::INFINITY, 4.0);
            let (r, _) = ui.allocate_exact_size(g.size() + Vec2::new(0.0, 8.0), Sense::hover());
            ui.painter().galley(r.min, g, TEXT_1);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if Button::primary("Open microsoft.com/link").icon(Icon::External).show(ui).clicked() {
                    let _ = rus_core::paths::open(&code.verification_uri);
                }
                if Button::new("Copy code").icon(Icon::Copy).show(ui).clicked() {
                    ui.ctx().copy_text(code.user_code.clone());
                    app.toast("Code copied", &code.user_code);
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                widgets::spinner(ui.painter(), r, ACCENT, ui.input(|i| i.time));
                widgets::para(
                    ui,
                    "Enter the code at microsoft.com/link. This window finishes by itself.",
                    small(),
                    TEXT_2,
                );
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        None if busy => {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                widgets::spinner(ui.painter(), r, ACCENT, ui.input(|i| i.time));
                let stage = app.services.accounts.sign_in.progress().map(|p| p.stage()).unwrap_or_default();
                let text =
                    if stage.is_empty() { "Asking Microsoft for a code…".to_string() } else { format!("{stage}…") };
                widgets::para(ui, &text, small(), TEXT_2);
            });
            ui.ctx().request_repaint();
        }
        None => {
            widgets::para(
                ui,
                "Rus Launcher asks Microsoft for a short code. You enter it at microsoft.com/link and sign in there; your password never reaches the launcher. Then Xbox Live and Minecraft confirm that the account owns Java Edition.",
                small(),
                TEXT_3,
            );
            if let Some(error) = s.error.clone() {
                ui.add_space(12.0);
                widgets::notice(ui, Tone::Danger, "Could not sign in.", &error, None);
            }
        }
    }
    ui.add_space(12.0);
    widgets::para(
        ui,
        &format!("The sign-in token is kept: {}", app.services.accounts.tokens.describe()),
        caption(),
        TEXT_3,
    );
}

/* --------------------------------------------------------- new instance */

fn loader_tile(
    app: &mut App,
    ui: &mut Ui,
    rect: Rect,
    loader: Loader,
    selected: bool,
    enabled: bool,
    note: &str,
) -> bool {
    let response = ui.interact(
        rect,
        Id::new(("loader-tile", loader.label())),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() && enabled, D_FAST);
    ui.painter().rect_filled(rect, radius(R_MD), if selected { ACCENT_TINT } else { mix(BG_2, BG_3, hover) });
    let tint = if enabled { Color32::WHITE } else { alpha(Color32::WHITE, 0.3) };
    let art = match loader {
        Loader::Vanilla => Some("tabs/vanilla.png"),
        Loader::Fabric => Some("tabs/fabric.png"),
        Loader::Quilt => Some("tabs/quilt.png"),
        Loader::Forge => Some("tabs/forge.png"),
        Loader::NeoForge => Some("tabs/neoforge.png"),
        Loader::Horizon => None,
    };
    let art_rect = Rect::from_min_size(rect.min, Vec2::new(92.0, rect.height()));
    let art_radius = egui::CornerRadius { nw: R_MD, sw: R_MD, ne: 0, se: 0 };
    match art.and_then(|a| app.textures.bundled(a)) {
        Some(texture) => crate::ui::paint_cover(ui, art_rect, &texture, art_radius, 1.0 + 0.05 * hover, tint),
        None => crate::ui::paint_horizon_art(ui, art_rect, art_radius),
    }
    let painter = ui.painter();
    let title = if enabled { TEXT_1 } else { TEXT_3 };
    let g = widgets::galley(ui, loader.label(), semibold(15.0), title, f32::INFINITY);
    painter.galley(Pos2::new(art_rect.right() + 12.0, rect.top() + 9.0), g, title);
    let g =
        widgets::galley_line(ui, note, caption(), if enabled { TEXT_3 } else { TEXT_4 }, rect.width() - 92.0 - 50.0);
    painter.galley(Pos2::new(art_rect.right() + 12.0, rect.top() + 31.0), g, TEXT_3);
    // radio
    let c = Pos2::new(rect.right() - 22.0, rect.center().y);
    painter.circle_stroke(c, 8.0, line(if selected { ACCENT } else { LINE_3 }));
    if selected {
        painter.circle_filled(c, 4.5, ACCENT);
    }
    painter.rect_stroke(
        rect,
        radius(R_MD),
        line(if selected { alpha(ACCENT, 0.8) } else { mix(LINE_1, LINE_3, hover) }),
        StrokeKind::Inside,
    );
    response.clicked() && enabled
}

fn new_instance(app: &mut App, ui: &mut Ui, s: &mut NewState, act: &mut Act) {
    let releases: Vec<String> = app
        .services
        .manifest
        .as_ref()
        .map(|m| m.releases().map(|v| v.id.clone()).collect())
        .unwrap_or_else(|| rus_core::versions::ART.iter().map(|a| a.version.to_string()).collect());
    modal_body(ui, |ui| {
        if s.tab == NewTab::Import {
            new_tabs(ui, s);
            ui.add_space(18.0);
            import_body(app, ui, s);
            return;
        }
        let total = ui.available_width();
        let left_w = 268.0;
        let gap = 28.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                new_tabs(ui, s);
                ui.add_space(18.0);
                widgets::overline_label(ui, "Name");
                let placeholder = default_name(s);
                let before = s.name.clone();
                Field::new(&mut s.name, Id::new("new-name"))
                    .hint(&placeholder)
                    .icon(Icon::Pencil)
                    .width(left_w)
                    .show(ui);
                if s.name != before {
                    s.name_touched = true;
                }
                ui.add_space(18.0);
                widgets::overline_label(ui, "Loader");
                let version = s.version.clone().unwrap_or_default();
                for loader in Loader::ALL {
                    let supported = rus_core::loaders::supports(loader, &version) || loader == Loader::Horizon;
                    let available = loader != Loader::Horizon || rus_core::horizon::available_here();
                    let note = match loader {
                        Loader::Vanilla => "As Mojang ships it".to_string(),
                        Loader::Fabric => "Light, fast, most mods".to_string(),
                        Loader::Quilt => "Runs Fabric mods too".to_string(),
                        Loader::Forge => "Classic big modpacks".to_string(),
                        Loader::NeoForge => "Modern Forge fork".to_string(),
                        Loader::Horizon if !available => "Not for this computer".to_string(),
                        Loader::Horizon => "Rust rewrite · 26.4.1".to_string(),
                    };
                    let note = if supported || loader == Loader::Vanilla {
                        note
                    } else {
                        format!("No {} for {version}", loader.label())
                    };
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(left_w, 56.0), Sense::hover());
                    if loader_tile(app, ui, rect, loader, s.loader == loader, supported && available, &note) {
                        s.loader = loader;
                        if loader == Loader::Horizon {
                            s.version = Some(rus_core::horizon::GAME_VERSION.into());
                            s.family = Some(rus_core::versions::family_of(rus_core::horizon::GAME_VERSION));
                        }
                    }
                    ui.add_space(8.0);
                }
            });
            ui.add_space(gap);
            // divider
            let (div, _) = ui.allocate_exact_size(Vec2::new(1.0, 470.0), Sense::hover());
            ui.painter().line_segment([div.center_top(), div.center_bottom()], line(LINE_1));
            ui.add_space(gap - 1.0);
            ui.vertical(|ui| {
                ui.set_width(total - left_w - gap * 2.0);
                if s.loader == Loader::Horizon {
                    horizon_pick(ui);
                    return;
                }
                version_pick(app, ui, s, &releases);
            });
        });
    });
    let summary = match (&s.tab, &s.version) {
        (NewTab::Import, _) => "Copies the folder into a new instance; nothing is moved.".to_string(),
        (_, Some(v)) if s.loader == Loader::Horizon => {
            format!("Horizon on Minecraft {v}. First play installs and prepares it.")
        }
        (_, Some(v)) => format!("{} on Minecraft {v}. Files download on first play.", s.loader.label()),
        _ => "Pick a version.".into(),
    };
    let can = match s.tab {
        NewTab::New => s.version.as_deref().is_some_and(|v| rus_core::loaders::supports(s.loader, v)),
        NewTab::Import => !s.import_path.trim().is_empty(),
    };
    let label = if s.tab == NewTab::Import { "Import" } else { "Create" };
    match footer(ui, Some(&summary), &[Button::new("Cancel"), Button::primary(label).enabled(can).icon(Icon::Plus)]) {
        Some(0) => *act = Act::Close,
        Some(1) => {
            if s.tab == NewTab::Import {
                import(app, s);
            } else if let Some(version) = s.version.clone() {
                let name = if s.name.trim().is_empty() { default_name(s) } else { s.name.trim().to_string() };
                let root = app.root.clone();
                match app.state.create(&root, &name, &version, s.loader) {
                    Ok(id) => {
                        app.select(id);
                        app.save_soon();
                        app.toast(&format!("{name} created"), "Press Play to download and start it.");
                        app.go(Page::Instance(id));
                        *act = Act::Close;
                    }
                    Err(error) => app.toast_error("Could not create the instance", &error.to_string()),
                }
            }
        }
        _ => {}
    }
}

fn new_tabs(ui: &mut Ui, s: &mut NewState) {
    let tab = widgets::segmented(ui, Id::new("new-tab"), &["New", "Import"], if s.tab == NewTab::New { 0 } else { 1 });
    if let Some(t) = tab {
        s.tab = if t == 0 { NewTab::New } else { NewTab::Import };
    }
}

fn horizon_pick(ui: &mut Ui) {
    widgets::overline_label(ui, "Horizon");
    let w = ui.available_width();
    let (art, _) = ui.allocate_exact_size(Vec2::new(w, 150.0), Sense::hover());
    crate::ui::paint_horizon_art(ui, art, radius(R_LG));
    let g = widgets::galley(ui, "Horizon", semibold(28.0), TEXT_1, f32::INFINITY);
    ui.painter().galley(Pos2::new(art.left() + 20.0, art.bottom() - 58.0), g, TEXT_1);
    let g = widgets::galley(ui, "Minecraft: Java Edition 26.4.1, rewritten in Rust", small(), TEXT_2, f32::INFINITY);
    ui.painter().galley(Pos2::new(art.left() + 20.0, art.bottom() - 24.0), g, TEXT_2);
    ui.add_space(16.0);
    widgets::notice(
        ui,
        Tone::Info,
        "Needs your own copy of Java Edition.",
        "Horizon builds its resources from the vanilla 26.4.1 files and plays with a Microsoft account that owns the game. Rus Launcher installs Horizon's own signed launcher from Horizon's GitHub releases (checked with SHA-256 and Horizon's signing keys) and the 26.4.1 files it builds from.",
        None,
    );
    ui.add_space(12.0);
    widgets::para(ui, rus_core::horizon::NOTICE, caption(), TEXT_3);
    ui.add_space(12.0);
    if Button::ghost("About Horizon").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
        let _ = rus_core::paths::open(rus_core::horizon::WEBSITE);
    }
}

fn version_pick(app: &mut App, ui: &mut Ui, s: &mut NewState, releases: &[String]) {
    let mut families: Vec<String> = Vec::new();
    for v in releases {
        let f = rus_core::versions::family_of(v);
        if !families.contains(&f) {
            families.push(f);
        }
    }
    families.retain(|f| rus_core::versions::GameVersion::parse(f) >= rus_core::versions::GameVersion::parse("1.7"));
    ui.horizontal(|ui| {
        widgets::overline_label(ui, "Version");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new("Green dot: already in your library").font(caption()).color(TEXT_3));
        });
    });
    let cols = if ui.available_width() < 600.0 { 4 } else { 5 };
    let gap = 10.0;
    let cw = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    let ch = 72.0;
    let shown = families.len().min(cols * 4);
    let rows = shown.div_ceil(cols);
    let (grid, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * (ch + gap)), Sense::hover());
    let installed_versions: Vec<String> = app.state.instances.iter().map(|i| i.game_version.clone()).collect();
    for (i, family) in families.iter().take(shown).enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(grid.left() + (i % cols) as f32 * (cw + gap), grid.top() + (i / cols) as f32 * (ch + gap)),
            Vec2::new(cw, ch),
        );
        let newest = releases.iter().find(|v| rus_core::versions::family_of(v) == *family).cloned().unwrap_or_default();
        let supported = rus_core::loaders::supports(s.loader, &newest);
        let response = ui.interact(rect, Id::new(("family", family.as_str())), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        let selected = s.family.as_deref() == Some(family.as_str());
        let tint = if supported { Color32::WHITE } else { Color32::from_gray(90) };
        if let Some(texture) = crate::ui::version_poster(app, &newest) {
            crate::ui::paint_cover(ui, rect, &texture, radius(R_MD), 1.0 + 0.04 * hover, tint);
        } else {
            widgets::skeleton(ui.painter(), rect, R_MD, app.now());
        }
        widgets::vertical_fade(
            ui.painter(),
            Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 8.0), rect.max),
            alpha(BG_0, 0.0),
            alpha(BG_0, 0.85),
        );
        let label = rus_core::versions::family_label(family);
        let text = if supported { TEXT_1 } else { TEXT_3 };
        let g = widgets::galley(ui, &label, semibold(15.0), text, f32::INFINITY);
        ui.painter().galley(Pos2::new(rect.left() + 12.0, rect.bottom() - 40.0), g, text);
        let sub = if supported {
            rus_core::versions::art_for(&newest).name.to_string()
        } else {
            format!("No {}", s.loader.label())
        };
        let g = widgets::galley_line(ui, &sub, caption(), TEXT_2, cw - 20.0);
        ui.painter().galley(Pos2::new(rect.left() + 12.0, rect.bottom() - 20.0), g, TEXT_2);
        if installed_versions.iter().any(|v| rus_core::versions::family_of(v) == *family) {
            ui.painter().circle_filled(rect.right_top() + Vec2::new(-12.0, 12.0), 4.0, SUCCESS);
        }
        ui.painter().rect_stroke(
            rect,
            radius(R_MD),
            if selected { egui::Stroke::new(2.0_f32, ACCENT) } else { line(LINE_2) },
            StrokeKind::Inside,
        );
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            s.family = Some(family.clone());
            s.version = Some(newest);
        }
    }
    ui.add_space(10.0);
    let Some(family) = s.family.clone() else { return };
    let list: Vec<&String> = releases.iter().filter(|v| rus_core::versions::family_of(v) == family).collect();
    ui.horizontal(|ui| {
        widgets::overline_label(ui, &format!("{} releases", rus_core::versions::family_label(&family)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let n = list.len();
            ui.label(
                egui::RichText::new(format!("{n} release{}", if n == 1 { "" } else { "s" }))
                    .font(caption())
                    .color(TEXT_3),
            );
        });
    });
    let w = ui.available_width();
    for v in list.iter().take(12) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
        let response = ui.interact(rect, Id::new(("release", v.as_str())), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        let on = s.version.as_deref() == Some(v.as_str());
        let painter = ui.painter();
        painter.rect_filled(rect, radius(R_MD), if on { ACCENT_TINT } else { mix(BG_2, BG_3, hover) });
        painter.rect_stroke(rect, radius(R_MD), line(if on { alpha(ACCENT, 0.8) } else { LINE_1 }), StrokeKind::Inside);
        icons::paint(
            painter,
            Rect::from_center_size(Pos2::new(rect.left() + 24.0, rect.center().y), Vec2::splat(16.0)),
            Icon::Cube,
            TEXT_3,
        );
        let g = widgets::galley(ui, v, semibold(15.0), TEXT_1, f32::INFINITY);
        let vw = g.size().x;
        painter.galley(Pos2::new(rect.left() + 46.0, rect.center().y - g.size().y / 2.0), g, TEXT_1);
        let art = rus_core::versions::art_for(v);
        let g = widgets::galley(ui, art.name, body(), TEXT_3, f32::INFINITY);
        painter.galley(Pos2::new(rect.left() + 56.0 + vw, rect.center().y - g.size().y / 2.0), g, TEXT_3);
        let have = installed_versions.iter().any(|x| x == *v);
        let label = if have { "In your library" } else { "Downloads on first play" };
        let size = widgets::chip_size(ui, label, have);
        let chip = Rect::from_min_size(Pos2::new(rect.right() - 12.0 - size.x, rect.center().y - size.y / 2.0), size);
        widgets::chip_at(ui, chip, label, have.then_some(SUCCESS), BG_3, LINE_2, TEXT_2);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            s.version = Some((*v).clone());
        }
        ui.add_space(6.0);
    }
    if let Some(v) = &s.version {
        if !rus_core::loaders::supports(s.loader, v) {
            ui.add_space(6.0);
            widgets::notice(
                ui,
                Tone::Warning,
                &format!("{} does not run Minecraft {v}.", s.loader.label()),
                "Pick another version or loader.",
                None,
            );
        }
    }
}

fn default_name(s: &NewState) -> String {
    match (&s.version, s.loader) {
        (_, Loader::Horizon) => "Horizon".to_string(),
        (Some(v), Loader::Vanilla) => format!("Minecraft {v}"),
        (Some(v), l) => format!("{} {v}", l.label()),
        _ => "New instance".to_string(),
    }
}

fn import_body(app: &mut App, ui: &mut Ui, s: &mut NewState) {
    widgets::para(ui, "Bring in a game folder from another launcher (the folder that holds mods/, saves/, options.txt) or a Modrinth modpack (.mrpack).", body(), TEXT_2);
    ui.add_space(14.0);
    widgets::overline_label(ui, "Folder or .mrpack file");
    Field::new(&mut s.import_path, Id::new("import-path"))
        .hint("C:\\Users\\you\\AppData\\Roaming\\.minecraft  or  ~/Downloads/pack.mrpack")
        .icon(Icon::Folder)
        .width(ui.available_width())
        .show(ui);
    ui.add_space(14.0);
    let path = rus_core::paths::expand(&s.import_path);
    if s.import_path.trim().is_empty() {
        return;
    }
    if path.extension().is_some_and(|e| e == "mrpack") {
        match rus_core::modrinth::read_pack(&path) {
            Ok(info) => {
                widgets::notice(
                    ui,
                    Tone::Success,
                    &format!("{} {}", info.name, info.version),
                    &format!("Minecraft {} · {}", info.game_version, info.loader.label()),
                    None,
                );
            }
            Err(error) => {
                widgets::notice(ui, Tone::Danger, "Not a modpack we can read.", &error.to_string(), None);
            }
        }
    } else if path.is_dir() {
        let detected = detect(&path);
        widgets::notice(
            ui,
            Tone::Success,
            "Found a game folder.",
            &format!("Minecraft {} · {} — change it after import if this is wrong.", detected.1, detected.0.label()),
            None,
        );
        let _ = app;
    } else {
        widgets::notice(
            ui,
            Tone::Warning,
            "Nothing there.",
            "Type the full path of a folder or an .mrpack file.",
            None,
        );
    }
}

/// Guesses version and loader from a game folder.
fn detect(path: &std::path::Path) -> (Loader, String) {
    let mut version = "1.21.4".to_string();
    let mut loader = Loader::Vanilla;
    if let Ok(text) = std::fs::read_to_string(path.join("instance.cfg")) {
        // MultiMC/Prism keep it in mmc-pack.json; instance.cfg is enough for a name hint
        let _ = text;
    }
    if let Ok(text) = std::fs::read_to_string(path.join("../mmc-pack.json"))
        .or_else(|_| std::fs::read_to_string(path.join("mmc-pack.json")))
    {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
            for c in json["components"].as_array().cloned().unwrap_or_default() {
                match c["uid"].as_str() {
                    Some("net.minecraft") => version = c["version"].as_str().unwrap_or(&version).to_string(),
                    Some("net.fabricmc.fabric-loader") => loader = Loader::Fabric,
                    Some("org.quiltmc.quilt-loader") => loader = Loader::Quilt,
                    Some("net.minecraftforge") => loader = Loader::Forge,
                    Some("net.neoforged") => loader = Loader::NeoForge,
                    _ => {}
                }
            }
        }
    } else if let Ok(entries) = std::fs::read_dir(path.join("versions")) {
        let mut ids: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        rus_core::versions::sort_newest_first(&mut ids);
        if let Some(first) = ids.iter().find(|i| !i.contains('-')) {
            version = first.clone();
        }
    }
    (loader, version)
}

fn import(app: &mut App, s: &NewState) {
    let path = rus_core::paths::expand(&s.import_path);
    if path.extension().is_some_and(|e| e == "mrpack") {
        let Ok(info) = rus_core::modrinth::read_pack(&path) else {
            app.toast_error("Not a modpack", "The file could not be read.");
            return;
        };
        let root = app.root.clone();
        match app.state.create(&root, &info.name, &info.game_version, info.loader) {
            Ok(id) => {
                if let Some(inst) = app.state.instance_mut(id) {
                    inst.loader_version = info.loader_version.clone();
                    inst.origin = rus_core::instance::Origin::Modpack {
                        project: info.name.clone(),
                        version: info.version.clone(),
                    };
                }
                let dir = app.state.instance(id).map(|i| i.path(&app.root)).unwrap_or_default();
                let threads = app.state.settings.threads();
                let job =
                    rus_core::task::Job::spawn(rus_core::task::Progress::with_waker(Some(app.waker())), move |p| {
                        rus_core::modrinth::install_pack(&path, &dir, threads, p).map(|(_, m)| m)
                    });
                app.services.pack_install = Some((id, job));
                app.save_soon();
                app.go(Page::Instance(id));
                app.modal = None;
            }
            Err(error) => app.toast_error("Import failed", &error.to_string()),
        }
        return;
    }
    if !path.is_dir() {
        app.toast_error("Import failed", "That folder does not exist.");
        return;
    }
    let (loader, version) = detect(&path);
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Imported".into());
    let name = if name.starts_with('.') { "Imported".to_string() } else { name };
    let root = app.root.clone();
    match app.state.create(&root, &name, &version, loader) {
        Ok(id) => {
            let dest = app.state.instance(id).map(|i| i.path(&app.root)).unwrap_or_default();
            for sub in ["mods", "resourcepacks", "shaderpacks", "saves", "config", "screenshots"] {
                let from = path.join(sub);
                if from.is_dir() {
                    if let Err(error) = rus_core::state::copy_dir(&from, &dest.join(sub)) {
                        app.toast_error("Some files were not copied", &error.to_string());
                    }
                }
            }
            for file in ["options.txt", "servers.dat"] {
                let _ = std::fs::copy(path.join(file), dest.join(file));
            }
            let servers = rus_core::servers::read_servers_dat(&dest);
            if let Some(inst) = app.state.instance_mut(id) {
                inst.origin = rus_core::instance::Origin::Imported { from: path.to_string_lossy().to_string() };
                inst.servers = servers;
            }
            app.save_soon();
            app.toast(&format!("{name} imported"), "Check its version and loader under Edit.");
            app.go(Page::Instance(id));
            app.modal = None;
        }
        Err(error) => app.toast_error("Import failed", &error.to_string()),
    }
}

/* ----------------------------------------------------------------- edit */

fn edit(app: &mut App, ui: &mut Ui, s: &mut EditState, act: &mut Act) {
    let Some(instance) = app.state.instance(s.id).cloned() else {
        *act = Act::Close;
        return;
    };
    modal_body(ui, |ui| {
        widgets::overline_label(ui, "Name");
        Field::new(&mut s.name, Id::new("edit-name")).width(ui.available_width()).show(ui);
        ui.add_space(18.0);
        widgets::overline_label(ui, "Cover");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            let size = Vec2::new(96.0, 56.0);
            // version art first
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let mut probe = instance.clone();
            probe.cover = Cover::Version;
            crate::ui::paint_instance_art(app, ui, rect, &probe, radius(R_SM), 1.0);
            let g = widgets::galley(ui, "Version", caption(), TEXT_1, f32::INFINITY);
            ui.painter().rect_filled(
                Rect::from_min_size(rect.left_bottom() - Vec2::new(0.0, 18.0), Vec2::new(rect.width(), 18.0)),
                radius(R_SM),
                alpha(BG_0, 0.7),
            );
            ui.painter().galley(Pos2::new(rect.left() + 6.0, rect.bottom() - 16.0), g, TEXT_1);
            if s.cover == Cover::Version {
                ui.painter().rect_stroke(rect, radius(R_SM), egui::Stroke::new(2.0_f32, ACCENT), StrokeKind::Outside);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                s.cover = Cover::Version;
            }
            for art in rus_core::versions::ART {
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                match app.textures.bundled(&format!("posters/{}.jpg", art.file)) {
                    Some(t) => crate::ui::paint_cover(ui, rect, &t, radius(R_SM), 1.0, Color32::WHITE),
                    None => widgets::skeleton(ui.painter(), rect, R_SM, app.now()),
                }
                if s.cover == Cover::Poster(art.file.to_string()) {
                    ui.painter().rect_stroke(
                        rect,
                        radius(R_SM),
                        egui::Stroke::new(2.0_f32, ACCENT),
                        StrokeKind::Outside,
                    );
                }
                if response.on_hover_text(format!("{} · {}", art.version, art.name)).clicked() {
                    s.cover = Cover::Poster(art.file.to_string());
                }
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            Field::new(&mut s.custom, Id::new("edit-custom"))
                .hint("Custom picture: a PNG/JPEG path or https:// address")
                .icon(Icon::Image)
                .width(ui.available_width() - 110.0)
                .show(ui);
            if Button::new("Use").enabled(!s.custom.trim().is_empty()).show(ui).clicked() {
                s.cover = Cover::Custom(s.custom.trim().to_string());
            }
        });
        ui.add_space(18.0);
        widgets::overline_label(ui, "Memory");
        ui.horizontal(|ui| {
            widgets::switch(ui, &mut s.memory_override, Id::new("edit-mem"));
            widgets::para(
                ui,
                if s.memory_override {
                    "Own memory for this instance"
                } else {
                    "Uses the memory from Settings → Game"
                },
                body(),
                TEXT_2,
            );
        });
        if s.memory_override {
            ui.add(egui::Slider::new(&mut s.memory_gb, 1.0..=16.0).step_by(0.5).suffix(" GB"));
        }
        ui.add_space(18.0);
        if instance.loader != Loader::Horizon {
            widgets::overline_label(ui, "Java and arguments");
            Field::new(&mut s.java_path, Id::new("edit-java"))
                .hint("Java path (empty: pick automatically)")
                .icon(Icon::Cup)
                .width(ui.available_width())
                .show(ui);
            ui.add_space(8.0);
            Field::new(&mut s.jvm_args, Id::new("edit-jvm"))
                .hint("Extra JVM arguments, e.g. -XX:+UseZGC")
                .width(ui.available_width())
                .show(ui);
            if instance.loader != Loader::Vanilla {
                ui.add_space(8.0);
                Field::new(&mut s.loader_version, Id::new("edit-loader-version"))
                    .hint(&format!("{} version (empty: newest stable)", instance.loader.label()))
                    .width(ui.available_width())
                    .show(ui);
            }
            ui.add_space(18.0);
        }
        widgets::overline_label(ui, "More");
        ui.horizontal_wrapped(|ui| {
            if Button::new("Duplicate").icon(Icon::Copy).size(Size::Sm).show(ui).clicked() {
                let root = app.root.clone();
                match app.state.duplicate(&root, s.id) {
                    Ok(new_id) => {
                        app.save_soon();
                        app.toast("Duplicated", "The copy is in your Library.");
                        app.go(Page::Instance(new_id));
                        *act = Act::Close;
                    }
                    Err(error) => app.toast_error("Could not duplicate", &error.to_string()),
                }
            }
            let pinned = app.state.is_pinned(s.id);
            if Button::new(if pinned { "Unpin" } else { "Pin to dock" })
                .icon(Icon::Pin)
                .size(Size::Sm)
                .show(ui)
                .clicked()
            {
                if app.state.toggle_pin(s.id) {
                    app.save_soon();
                } else {
                    app.toast_info("The dock is full", "Unpin another instance first (5 at most).");
                }
            }
            if Button::new("Open folder").icon(Icon::Folder).size(Size::Sm).show(ui).clicked() {
                let p = instance.path(&app.root);
                let _ = std::fs::create_dir_all(&p);
                let _ = rus_core::paths::open(&p.to_string_lossy());
            }
        });
        ui.add_space(22.0);
        // danger zone
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment([rect.left_center(), rect.right_center()], line(alpha(DANGER, 0.25)));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 200.0);
                widgets::para(ui, "Delete instance", title(), DANGER);
                widgets::para(
                    ui,
                    "Removes the instance and its folder: worlds, mods and settings. This cannot be undone.",
                    small(),
                    TEXT_3,
                );
            });
            if s.confirm_delete {
                if Button::new("Delete for good").kind(BKind::DangerSolid).show(ui).clicked() {
                    let root = app.root.clone();
                    if app.services.sessions.contains_key(&s.id) {
                        app.toast_info("It is running", "Stop the game first.");
                    } else {
                        match app.state.delete(&root, s.id) {
                            Ok(removed) => {
                                app.save_soon();
                                app.toast(&format!("{} deleted", removed.name), "");
                                app.go(Page::Library);
                                *act = Act::Close;
                            }
                            Err(error) => app.toast_error("Could not delete", &error.to_string()),
                        }
                    }
                }
            } else if Button::danger("Delete…").icon(Icon::Trash).show(ui).clicked() {
                s.confirm_delete = true;
            }
        });
    });
    match footer(ui, None, &[Button::new("Cancel"), Button::primary("Save")]) {
        Some(0) => *act = Act::Close,
        Some(1) => {
            if s.name.trim() != instance.name && !app.state.rename(s.id, &s.name) {
                app.toast_info("Name taken", "Another instance already has that name.");
                return;
            }
            let memory = s.memory_override.then_some((s.memory_gb * 1024.0) as u32);
            if let Some(i) = app.state.instance_mut(s.id) {
                i.cover = s.cover.clone();
                i.memory_mb = memory;
                i.java_path = Some(s.java_path.trim().to_string()).filter(|p| !p.is_empty());
                i.jvm_args = s.jvm_args.trim().to_string();
                let lv = Some(s.loader_version.trim().to_string()).filter(|v| !v.is_empty());
                if lv != i.loader_version {
                    i.loader_version = lv;
                    i.installed_profile = None;
                }
            }
            app.save_soon();
            app.toast("Saved", "");
            *act = Act::Close;
        }
        _ => {}
    }
}

/* --------------------------------------------------------- dependencies */

fn dependencies(app: &mut App, ui: &mut Ui, plan: &Plan, ticks: &mut [bool], act: &mut Act) {
    modal_body(ui, |ui| {
        widgets::para(ui, &format!("{} works with these. Required ones install with it.", plan.title), body(), TEXT_2);
        ui.add_space(12.0);
        for (planned, title) in &plan.required {
            dep_row(app, ui, title, &planned.version.version_number, None, true, &mut true.clone());
        }
        for (i, (_, title, icon)) in plan.optional.iter().enumerate() {
            if let Some(tick) = ticks.get_mut(i) {
                dep_row(app, ui, title, "Optional", icon.as_deref(), false, tick);
            }
        }
    });
    let count = 1 + plan.required.len() + ticks.iter().filter(|t| **t).count();
    let label = format!("Install {count}");
    match footer(ui, None, &[Button::new("Cancel"), Button::primary(&label).icon(Icon::Download)]) {
        Some(0) => *act = Act::Close,
        Some(1) => {
            let optional: Vec<String> =
                plan.optional.iter().zip(ticks.iter()).filter(|(_, t)| **t).map(|((id, _, _), _)| id.clone()).collect();
            services::install_plan(app, plan.clone(), optional);
            *act = Act::Close;
        }
        _ => {}
    }
}

fn dep_row(app: &mut App, ui: &mut Ui, title: &str, sub: &str, icon: Option<&str>, required: bool, on: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
    widgets::card(ui.painter(), rect, 0.0);
    let ir = Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::splat(36.0));
    crate::ui::paint_project_icon(app, ui, ir, icon, title);
    let g = widgets::galley(ui, title, semibold(14.0), TEXT_1, f32::INFINITY);
    ui.painter().galley(Pos2::new(ir.right() + 12.0, rect.top() + 10.0), g, TEXT_1);
    let g = widgets::galley(
        ui,
        if required { "Required" } else { sub },
        caption(),
        if required { ACCENT_HI } else { TEXT_3 },
        f32::INFINITY,
    );
    ui.painter().galley(Pos2::new(ir.right() + 12.0, rect.top() + 30.0), g, TEXT_3);
    let sw = Rect::from_min_size(Pos2::new(rect.right() - 54.0, rect.center().y - 11.0), Vec2::new(40.0, 22.0));
    let id = Id::new(("dep", title));
    if required {
        widgets::paint_switch(ui, sw, true, id);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(sw.left_center() - Vec2::new(14.0, 0.0), Vec2::splat(13.0)),
            Icon::Key,
            TEXT_4,
        );
    } else {
        let r = ui.interact(sw, id, Sense::click());
        if r.clicked() {
            *on = !*on;
        }
        widgets::paint_switch(ui, sw, *on, id);
    }
    ui.add_space(6.0);
}

/* ------------------------------------------------------------ mod pages */

fn details(app: &mut App, ui: &mut Ui, project: &str, kind: Kind, tab: &mut usize, target: Option<u64>, act: &mut Act) {
    let loaded =
        app.services.details.as_ref().filter(|d| d.project.id == project || d.project.slug == project).cloned();
    let Some(d) = loaded else {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 420.0), Sense::hover());
        widgets::skeleton(ui.painter(), Rect::from_min_size(rect.min, Vec2::new(rect.width(), 180.0)), R_XL, app.now());
        widgets::skeleton(
            ui.painter(),
            Rect::from_min_size(rect.min + Vec2::new(28.0, 210.0), Vec2::new(300.0, 24.0)),
            R_SM,
            app.now(),
        );
        widgets::skeleton(
            ui.painter(),
            Rect::from_min_size(rect.min + Vec2::new(28.0, 250.0), Vec2::new(rect.width() - 56.0, 80.0)),
            R_SM,
            app.now(),
        );
        if !app.services.details_job.busy() {
            *act = Act::Close;
        }
        return;
    };
    // banner
    let (banner, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 170.0), Sense::hover());
    let r = egui::CornerRadius { nw: R_XL, ne: R_XL, sw: 0, se: 0 };
    let shot = d.project.gallery.iter().find(|g| g.featured).or(d.project.gallery.first()).map(|g| g.url.clone());
    match shot.and_then(|u| app.textures.remote(&u, 960)) {
        Some(t) => crate::ui::paint_cover(ui, banner, &t, r, 1.0, Color32::WHITE),
        None => {
            ui.painter().rect_filled(banner, r, BG_3);
            widgets::horizontal_fade(ui.painter(), banner, alpha(MODRINTH, 0.12), alpha(ACCENT, 0.08));
        }
    }
    widgets::vertical_fade(ui.painter(), banner, alpha(BG_2, 0.0), BG_2);
    let close = Rect::from_center_size(Pos2::new(banner.right() - 30.0, banner.top() + 30.0), Vec2::splat(34.0));
    let resp = ui.interact(close, Id::new("details-close"), Sense::click());
    ui.painter().circle_filled(close.center(), 17.0, GLASS_STRONG);
    if widgets::icon_button_at(ui, close, resp, Icon::Close, "Close", false).clicked() {
        *act = Act::Close;
    }
    let icon = Rect::from_min_size(Pos2::new(banner.left() + 28.0, banner.bottom() - 54.0), Vec2::splat(76.0));
    ui.painter().rect_filled(icon.expand(3.0), radius(R_LG), BG_2);
    crate::ui::paint_project_icon(app, ui, icon, d.project.icon_url.as_deref(), &d.project.title);
    let g = widgets::galley(ui, &d.project.title, h2(), TEXT_1, f32::INFINITY);
    ui.painter().galley(Pos2::new(icon.right() + 18.0, banner.bottom() - 40.0), g, TEXT_1);
    let stats = format!(
        "{} downloads  ·  {} followers  ·  {}",
        rus_core::modrinth::short_count(d.project.downloads),
        rus_core::modrinth::short_count(d.project.followers),
        d.project.license.as_ref().map(|l| l.id.clone()).unwrap_or_else(|| "license unknown".into())
    );
    let g = widgets::galley(ui, &stats, small(), TEXT_3, f32::INFINITY);
    ui.painter().galley(Pos2::new(icon.right() + 18.0, banner.bottom() - 8.0), g, TEXT_3);
    ui.add_space(34.0);
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(28, 0)).show(ui, |ui| {
        let tabs =
            [("Overview", None), ("Versions", Some(d.versions.len())), ("Gallery", Some(d.project.gallery.len()))];
        if let Some(t) = widgets::tabs(ui, Id::new("details-tabs"), &tabs, *tab) {
            *tab = t;
        }
    });
    let target_instance = target.and_then(|id| app.state.instance(id).cloned());
    egui::ScrollArea::vertical()
        .id_salt("details-body")
        .max_height(ui.available_height() - 80.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(28, 16)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                match *tab {
                    0 => {
                        widgets::para(ui, &d.project.description, body_m(), TEXT_1);
                        ui.add_space(10.0);
                        let text = markdown_to_text(&d.project.body);
                        widgets::para(ui, &text, body(), TEXT_2);
                    }
                    1 => {
                        for v in d.versions.iter().take(40) {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
                            ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], line(LINE_1));
                            let g = widgets::galley(ui, &v.version_number, semibold(13.5), TEXT_1, 220.0);
                            ui.painter().galley(Pos2::new(rect.left(), rect.top() + 6.0), g, TEXT_1);
                            let line_text = format!(
                                "{} · {}",
                                v.loaders.join(", "),
                                v.game_versions.iter().rev().take(4).cloned().collect::<Vec<_>>().join(", ")
                            );
                            let g = widgets::galley_line(ui, &line_text, caption(), TEXT_3, rect.width() - 260.0);
                            ui.painter().galley(Pos2::new(rect.left(), rect.top() + 26.0), g, TEXT_3);
                            let badge = match v.version_type.as_str() {
                                "release" => ("Release", SUCCESS),
                                "beta" => ("Beta", WARNING),
                                _ => ("Alpha", DANGER),
                            };
                            let bw = widgets::status_pill_width(ui, badge.0, false);
                            widgets::status_pill(
                                ui,
                                Rect::from_min_size(
                                    Pos2::new(rect.right() - 120.0 - bw, rect.center().y - 11.0),
                                    Vec2::new(bw, 22.0),
                                ),
                                badge.0,
                                badge.1,
                                None,
                            );
                            if let Some(inst) = &target_instance {
                                let fits = v.game_versions.contains(&inst.game_version)
                                    && (kind != Kind::Mods
                                        || inst.loader.modrinth().is_none_or(|l| v.loaders.iter().any(|x| x == l)));
                                let b = Rect::from_min_size(
                                    Pos2::new(rect.right() - 100.0, rect.center().y - 15.0),
                                    Vec2::new(100.0, 30.0),
                                );
                                if Button::new("Install")
                                    .size(Size::Sm)
                                    .enabled(fits)
                                    .show_at(ui, b, Id::new(("install-v", v.id.as_str())))
                                    .clicked()
                                {
                                    services::plan_install(
                                        app,
                                        inst.id,
                                        kind,
                                        d.project.id.clone(),
                                        Some(v.id.clone()),
                                    );
                                    *act = Act::Close;
                                }
                            }
                        }
                    }
                    _ => {
                        ui.horizontal_wrapped(|ui| {
                            for g in &d.project.gallery {
                                let (rect, response) = ui.allocate_exact_size(Vec2::new(250.0, 140.0), Sense::click());
                                match app.textures.remote(&g.url, 960) {
                                    Some(t) => crate::ui::paint_cover(ui, rect, &t, radius(R_MD), 1.0, Color32::WHITE),
                                    None => widgets::skeleton(ui.painter(), rect, R_MD, app.now()),
                                }
                                if response.on_hover_text(g.title.clone().unwrap_or_default()).clicked() {
                                    let _ = rus_core::paths::open(&g.url);
                                }
                            }
                        });
                    }
                }
            });
        });
    let add_label = target_instance.as_ref().map(|i| format!("Add to {}", i.name)).unwrap_or_else(|| "Add".into());
    let installed = target_instance.as_ref().is_some_and(|i| i.content.values().any(|m| m.project_id == d.project.id));
    let buttons = [
        Button::new("Modrinth page").icon(Icon::External),
        Button::primary(if installed { "Installed" } else { &add_label })
            .icon(if installed { Icon::Check } else { Icon::Plus })
            .enabled(!installed && target_instance.is_some()),
    ];
    match footer(ui, None, &buttons) {
        Some(0) => {
            let _ =
                rus_core::paths::open(&format!("https://modrinth.com/{}/{}", d.project.project_type, d.project.slug));
        }
        Some(1) => {
            if let Some(inst) = target_instance {
                services::plan_install(app, inst.id, kind, d.project.id.clone(), None);
                *act = Act::Close;
            }
        }
        _ => {}
    }
}

/// Turns a project description in Markdown into readable plain text.
pub fn markdown_to_text(md: &str) -> String {
    let mut out = String::new();
    for raw in md.lines() {
        let line = raw.trim();
        if line.starts_with("<") || line.starts_with("![") || line.starts_with("[![") {
            continue;
        }
        let line = line.trim_start_matches('#').trim();
        let line = line.replace("**", "").replace("__", "").replace('`', "");
        // [text](url) -> text
        let mut cleaned = String::new();
        let mut rest = line.as_str();
        while let Some(start) = rest.find('[') {
            cleaned.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match (after.find("]("), after.find(')')) {
                (Some(mid), Some(end)) if mid < end => {
                    cleaned.push_str(&after[..mid]);
                    rest = &after[end + 1..];
                }
                _ => {
                    cleaned.push('[');
                    rest = after;
                }
            }
        }
        cleaned.push_str(rest);
        let cleaned = cleaned.trim_start_matches("- ").trim_start_matches("* ");
        if cleaned.is_empty() {
            if !out.is_empty() && !out.ends_with("\n\n") {
                // one blank line between paragraphs
                out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
            }
        } else {
            if raw.trim_start().starts_with("- ") || raw.trim_start().starts_with("* ") {
                out.push_str("• ");
            }
            out.push_str(cleaned);
            out.push('\n');
        }
        if out.len() > 6000 {
            out.push('…');
            break;
        }
    }
    out.trim().to_string()
}

/* --------------------------------------------------------------- update */

fn update(app: &mut App, ui: &mut Ui, act: &mut Act) {
    let Some(release) = app.services.release.clone() else {
        *act = Act::Close;
        return;
    };
    let label = rus_core::updater::version_label(&release.tag);
    modal_body(ui, |ui| {
        widgets::para(ui, &format!("Rus Launcher {label} is ready. You have {}.", rus_core::VERSION), body_m(), TEXT_1);
        ui.add_space(10.0);
        if !release.notes.is_empty() {
            widgets::para(ui, &release.notes.replace("### ", "").replace("- ", "• "), body(), TEXT_2);
        }
        if let Some(p) = app.services.release_download.progress() {
            ui.add_space(14.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            widgets::progress(ui.painter(), rect, p.fraction(), ACCENT, ui.input(|i| i.time));
            ui.add_space(6.0);
            widgets::para(
                ui,
                &format!("{} of {}", widgets::bytes_label(p.done()), widgets::bytes_label(p.total())),
                caption(),
                TEXT_3,
            );
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    });
    let ready = app.services.release_ready.clone();
    let downloading = app.services.release_download.busy();
    let buttons = if ready.is_some() {
        vec![Button::new("Later"), Button::primary("Restart now").icon(Icon::Refresh)]
    } else if downloading {
        vec![Button::new("Hide"), Button::primary("Downloading").busy(true)]
    } else {
        vec![Button::new("Later"), Button::primary("Update").icon(Icon::Download)]
    };
    match footer(ui, None, &buttons) {
        Some(0) => {
            if !downloading && ready.is_none() {
                app.state.settings.skip_version = release.tag.clone();
                app.save_soon();
            }
            *act = Act::Close;
        }
        Some(1) => {
            if let Some(path) = ready {
                app.save_now();
                match rus_core::updater::replace_and_relaunch(&path) {
                    Ok(()) => std::process::exit(0),
                    Err(error) => app.toast_error("The update could not be installed", &error.to_string()),
                }
            } else if !downloading {
                let dir = app.data_dir.join("updates");
                app.services
                    .release_download
                    .start(Some(app.waker()), move |p| rus_core::updater::download(&release, &dir, p));
            }
        }
        _ => {}
    }
}

/* ----------------------------------------------------------------- java */

fn java_missing(app: &mut App, ui: &mut Ui, instance: u64, major: u32, act: &mut Act) {
    modal_body(ui, |ui| {
        widgets::para(ui, &format!("This version needs Java {major}, and none is installed. Rus Launcher can download Mojang's own Java {major} (the one the official launcher uses) and start the game."), body(), TEXT_2);
        if let Some(p) = app.services.java_job.progress() {
            ui.add_space(14.0);
            widgets::para(ui, &p.stage(), caption(), TEXT_3);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            widgets::progress(ui.painter(), rect, p.fraction(), ACCENT, ui.input(|i| i.time));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    });
    let busy = app.services.java_job.busy();
    match footer(
        ui,
        None,
        &[Button::new("Not now"), Button::primary("Download & play").busy(busy).icon(Icon::Download)],
    ) {
        Some(0) => *act = Act::Close,
        Some(1) if !busy => {
            app.services.sessions.remove(&instance);
            app.state.settings.java_auto = true;
            app.save_soon();
            services::play(app, instance, Join::None);
            *act = Act::Close;
        }
        _ => {}
    }
}

/* -------------------------------------------------------------- horizon */

fn horizon_sign_in(app: &mut App, ui: &mut Ui, instance: Option<u64>, act: &mut Act) {
    let installed = app.services.horizon.installed.is_some();
    modal_body(ui, |ui| {
        widgets::para(ui, "Horizon plays only with a Microsoft account that owns Minecraft: Java Edition. Sign-in runs in Horizon's own launcher with Microsoft's device code: Rus Launcher never sees your password.", body(), TEXT_2);
        ui.add_space(14.0);
        if let Some(sign) = app.services.horizon.sign_in.as_ref() {
            match (&sign.link, &sign.code) {
                (Some(link), Some(code)) => {
                    widgets::overline_label(ui, "Your code");
                    let g = widgets::galley_spaced(ui, code, semibold(30.0), TEXT_1, f32::INFINITY, 4.0);
                    let (r, _) = ui.allocate_exact_size(g.size() + Vec2::new(0.0, 8.0), Sense::hover());
                    ui.painter().galley(r.min, g, TEXT_1);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if Button::primary("Open Microsoft sign-in").icon(Icon::External).show(ui).clicked() {
                            let _ = rus_core::paths::open(link);
                        }
                        if Button::new("Copy code").icon(Icon::Copy).show(ui).clicked() {
                            ui.ctx().copy_text(code.clone());
                        }
                    });
                    ui.add_space(8.0);
                    widgets::para(
                        ui,
                        &format!("Open {link} and enter the code. This window closes by itself when you are done."),
                        caption(),
                        TEXT_3,
                    );
                }
                _ => {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::hover());
                    widgets::spinner(ui.painter(), r, ACCENT, ui.input(|i| i.time));
                    ui.ctx().request_repaint();
                    widgets::para(ui, "Asking Microsoft for a code…", body(), TEXT_2);
                }
            }
        } else if !installed {
            widgets::notice(
                ui,
                Tone::Info,
                "Horizon's launcher is not installed yet.",
                "It comes from Horizon's GitHub releases and its signature is checked first.",
                None,
            );
        }
    });
    let busy = app.services.horizon.sign_in.is_some() || app.services.horizon_job.busy();
    let main = if installed { "Sign in with Microsoft" } else { "Install Horizon" };
    match footer(
        ui,
        Some("Horizon is made by the Horizon Team (LGPL-3.0)."),
        &[Button::new("Close"), Button::primary(main).busy(busy)],
    ) {
        Some(0) => {
            if let Some(mut sign) = app.services.horizon.sign_in.take() {
                let _ = sign.child.kill();
            }
            *act = Act::Close;
        }
        Some(1) if !busy => {
            if installed {
                services::horizon_sign_in(app);
            } else {
                services::horizon_install(app);
            }
            let _ = instance;
        }
        _ => {}
    }
}

/* ---------------------------------------------------------------- crash */

fn crash(app: &mut App, ui: &mut Ui, instance: u64, code: Option<i32>, tail: &[String], act: &mut Act) {
    modal_body(ui, |ui| {
        let name = app.state.instance(instance).map(|i| i.name.clone()).unwrap_or_default();
        widgets::para(
            ui,
            &format!(
                "{name} exited with code {}. The last lines it printed:",
                code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())
            ),
            body(),
            TEXT_2,
        );
        ui.add_space(10.0);
        egui::Frame::NONE.fill(BG_0).corner_radius(radius(R_MD)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for l in tail.iter().rev().take(18).rev() {
                widgets::para(ui, l, regular(12.0), TEXT_2);
            }
        });
    });
    match footer(
        ui,
        None,
        &[
            Button::new("Open logs").icon(Icon::Folder),
            Button::new("Close"),
            Button::primary("Play again").icon(Icon::Play),
        ],
    ) {
        Some(0) => {
            if let Some(i) = app.state.instance(instance) {
                let _ = rus_core::paths::open(&i.path(&app.root).join("logs").to_string_lossy());
            }
        }
        Some(1) => *act = Act::Close,
        Some(2) => {
            services::play(app, instance, Join::None);
            *act = Act::Close;
        }
        _ => {}
    }
}

fn quit(app: &mut App, ui: &mut Ui, act: &mut Act) {
    modal_body(ui, |ui| {
        widgets::para(ui, "A game is running. If the launcher closes, your skin service stops and play time is not counted. The game itself keeps running.", body(), TEXT_2);
    });
    match footer(ui, None, &[Button::new("Keep open"), Button::new("Minimize"), Button::danger("Quit anyway")]) {
        Some(0) => *act = Act::Close,
        Some(1) => {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            *act = Act::Close;
        }
        Some(2) => {
            app.save_now();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        _ => {}
    }
}

/// Opens a project's page in the details sheet.
pub fn open_details(app: &mut App, project: &str, kind: Kind, target: Option<u64>) {
    let client = app.modrinth.clone();
    let id = project.to_string();
    let target_inst = target.and_then(|t| app.state.instance(t).cloned());
    app.services.details = None;
    app.services.details_job.start(Some(app.waker()), move |_| {
        let project = client.project(&id)?;
        let (loaders, versions): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
        let mut list = client.versions(&project.id, &loaders, &versions)?;
        if let Some(inst) = target_inst {
            // newest first, compatible ones on top
            list.sort_by_key(|v| !v.game_versions.contains(&inst.game_version));
        }
        Ok(crate::services::Details { project, versions: list })
    });
    app.open_modal(Modal::ModDetails { project: project.to_string(), kind, tab: 0, target });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_flattens() {
        let text =
            markdown_to_text("# Title\n\n**Bold** and a [link](https://x).\n\n- one\n- two\n<img src=x>\n![pic](x)");
        assert_eq!(text, "Title\n\nBold and a link.\n\n• one\n• two");
    }

    #[test]
    fn sign_in_errors_reach_the_form() {
        use rus_core::yggdrasil::AuthError;
        let mut form = AddAccountState::new(AccountKind::ElyBy);
        form.apply_error(&AuthError::WrongCredentials);
        assert!(form.password_error && !form.need_totp);
        assert_eq!(error_look(&form).1, "Could not sign in.");
        assert_eq!(form.error.as_deref(), Some("Wrong login or password."));
        // the 2FA prompt opens the code field and is a warning, not a failure
        form.apply_error(&AuthError::TwoFactorRequired);
        assert!(form.need_totp && !form.password_error);
        assert_eq!(error_look(&form), (Tone::Warning, "Two-factor code needed."));
        form.totp = "000000".into();
        form.apply_error(&AuthError::WrongTwoFactor);
        assert!(form.need_totp && form.password_error);
        assert_eq!(error_look(&form).1, "Could not sign in.");
        // no network: the form stays as typed, the password is not blamed
        form.apply_error(&AuthError::Network("timed out".into()));
        assert!(!form.password_error && form.need_totp);
        assert!(form.error.as_deref().unwrap().contains("Could not reach"));
    }

    #[test]
    fn signing_in_again_keeps_the_kind() {
        let mut account = Account::offline("Notch");
        account.kind = AccountKind::Microsoft;
        assert_eq!(AddAccountState::again(&account).kind, AccountKind::Microsoft);
        account.kind = AccountKind::ElyBy;
        account.login = "me@ely.by".into();
        let form = AddAccountState::again(&account);
        assert_eq!(form.kind, AccountKind::ElyBy);
        assert_eq!(form.login, "me@ely.by");
    }
}
