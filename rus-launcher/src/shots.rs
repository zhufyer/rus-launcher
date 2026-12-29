//! Screenshot mode, for the docs and for visual checks in CI or a headless
//! session (Xvfb). Nothing here runs unless `RUS_SHOT` is set:
//!
//! * `RUS_SHOT=/path/out.png` – where to write the picture, then exit
//! * `RUS_SHOT_PAGE=home | splash | library | library-list | browse | cosmetics | cosmetics-own | settings-<section> | instance-<n>-<tab>`
//! * `RUS_SHOT_MODAL=new | new-horizon | edit | horizon-sign-in | palette | profile |
//!   add-account | add-account-2fa | add-account-wrong | add-account-network | add-account-tlauncher |
//!   add-account-offline | add-account-microsoft | add-account-microsoft-code | add-account-horizon`
//! * `RUS_SHOT_WAIT=seconds` – how long to let pictures and searches settle (default 6)

use std::sync::Arc;

use egui::Context;

use crate::app::{App, InstanceTab, Page, SettingsSection};
use crate::ui::modals::{AddAccountState, Modal};
use rus_core::accounts::AccountKind;

#[derive(Clone, Debug)]
pub struct ShotPlan {
    pub path: String,
    pub page: String,
    pub modal: String,
    pub wait: f64,
    pub requested: bool,
}

impl ShotPlan {
    pub fn from_env() -> Option<Self> {
        let path = std::env::var("RUS_SHOT").ok().filter(|p| !p.is_empty())?;
        Some(Self {
            path,
            page: std::env::var("RUS_SHOT_PAGE").unwrap_or_else(|_| "home".into()),
            modal: std::env::var("RUS_SHOT_MODAL").unwrap_or_default(),
            wait: std::env::var("RUS_SHOT_WAIT").ok().and_then(|w| w.parse().ok()).unwrap_or(6.0),
            requested: false,
        })
    }

    pub fn apply(&self, app: &mut App) {
        let page = self.page.as_str();
        let first = app.state.instances.first().map(|i| i.id);
        match page {
            "library" => app.page = Page::Library,
            "library-list" => {
                app.page = Page::Library;
                app.state.settings.library_view = rus_core::settings::LibraryView::List;
            }
            "browse" => app.page = Page::Browse,
            // Settings > Cosmetics with something picked; cosmetics-own scrolls to "My own"
            // with a sample own look (shown from memory, nothing is written to disk)
            "cosmetics" | "cosmetics-own" => {
                app.page = Page::Settings(SettingsSection::Cosmetics);
                let catalog = rus_core::cosmetics::catalog();
                let first = |items: &[rus_core::cosmetics::Item]| items.first().map_or(0, |i| i.id);
                app.state.settings.cosmetics = rus_core::cosmetics::Choice {
                    skin: first(&catalog.skins),
                    cape: first(&catalog.capes),
                    card: catalog.cards.get(2).map_or(0, |i| i.id),
                    color: 3,
                    enabled: true,
                };
                app.settings_ui.cosmetics_back = true;
                if page == "cosmetics-own" {
                    let png = |items: &[rus_core::cosmetics::Item], i: usize| items.get(i).map(|item| item.png.clone());
                    app.settings_ui.own_look = Some(rus_core::share::Look {
                        skin: png(&catalog.skins, 1),
                        slim: false,
                        cape: png(&catalog.capes, 2),
                        card: png(&catalog.cards, 1).and_then(|p| rus_core::share::prepare_card(&p).ok()),
                    });
                    app.settings_ui.own_status = Some((
                        "Card ready. It is used from the next game you start.".into(),
                        crate::widgets::Tone::Success,
                    ));
                    app.settings_ui.own_scroll = true;
                }
            }
            p if p.starts_with("settings-") => {
                let section = match &p[9..] {
                    "game" => SettingsSection::Game,
                    "java" => SettingsSection::Java,
                    "launcher" => SettingsSection::Launcher,
                    "horizon" => SettingsSection::Horizon,
                    "about" => SettingsSection::About,
                    "skin" => SettingsSection::Skin,
                    "cosmetics" => SettingsSection::Cosmetics,
                    _ => SettingsSection::Accounts,
                };
                app.page = Page::Settings(section);
            }
            p if p.starts_with("instance") => {
                let mut parts = p.split('-').skip(1);
                let n: usize = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let id = app.state.instances.get(n).map(|i| i.id).or(first);
                if let Some(id) = id {
                    app.page = Page::Instance(id);
                    app.refresh_instance(id);
                    app.instance_ui.tab = Some(match parts.next().unwrap_or("overview") {
                        "mods" => InstanceTab::Content(rus_core::content::Kind::Mods),
                        "resourcepacks" => InstanceTab::Content(rus_core::content::Kind::ResourcePacks),
                        "shaderpacks" => InstanceTab::Content(rus_core::content::Kind::ShaderPacks),
                        "servers" => InstanceTab::Servers,
                        "worlds" => InstanceTab::Worlds,
                        _ => InstanceTab::Overview,
                    });
                }
            }
            _ => app.page = Page::Home,
        }
        for inst in app.state.instances.clone() {
            app.refresh_instance(inst.id);
        }
        match self.modal.as_str() {
            "new" => app.modal = Some(Modal::new_instance(app)),
            "new-horizon" => app.modal = Some(Modal::new_horizon(app)),
            "import" => app.modal = Some(Modal::import(app)),
            "edit" => {
                if let Some(id) = first {
                    app.modal = Some(Modal::edit(app, id));
                }
            }
            "horizon-sign-in" => app.modal = Some(Modal::HorizonSignIn { instance: None }),
            "add-account" | "add-account-elyby" => {
                app.modal = Some(Modal::AddAccount(AddAccountState::new(AccountKind::ElyBy)))
            }
            "add-account-2fa" => {
                let mut form = AddAccountState::new(AccountKind::ElyBy);
                form.login = "steve@example.com".into();
                form.password = "password".into();
                form.need_totp = true;
                form.error = Some(rus_core::yggdrasil::AuthError::TwoFactorRequired.to_string());
                app.modal = Some(Modal::AddAccount(form));
            }
            "add-account-wrong" => {
                let mut form = AddAccountState::new(AccountKind::ElyBy);
                form.login = "steve@example.com".into();
                form.password = "password".into();
                form.password_error = true;
                form.error = Some(rus_core::yggdrasil::AuthError::WrongCredentials.to_string());
                app.modal = Some(Modal::AddAccount(form));
            }
            "add-account-tlauncher" => {
                let mut form = AddAccountState::new(AccountKind::TLauncher);
                form.name = "Notch".into();
                app.modal = Some(Modal::AddAccount(form));
            }
            "add-account-offline" => app.modal = Some(Modal::AddAccount(AddAccountState::new(AccountKind::Offline))),
            "add-account-network" => {
                let mut form = AddAccountState::new(AccountKind::ElyBy);
                form.login = "steve@example.com".into();
                form.password = "password".into();
                form.apply_error(&rus_core::yggdrasil::AuthError::Network("timed out".into()));
                app.modal = Some(Modal::AddAccount(form));
            }
            "add-account-microsoft" => {
                app.modal = Some(Modal::AddAccount(AddAccountState::new(AccountKind::Microsoft)))
            }
            "add-account-microsoft-code" => {
                // what the window shows while Microsoft waits for the code;
                // nothing is sent anywhere
                app.state.settings.ms_client_id = "screenshot-preview".into();
                if let Ok(mut code) = app.services.accounts.ms_code.lock() {
                    *code = Some(rus_core::microsoft::DeviceCode {
                        device_code: String::new(),
                        user_code: "RUS4-2DQX".into(),
                        verification_uri: rus_core::microsoft::LINK_URL.into(),
                        expires_in: 900,
                        interval: 5,
                        message: String::new(),
                    });
                }
                app.services.accounts.sign_in.start(None, |p| loop {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    p.check()?;
                });
                app.modal = Some(Modal::AddAccount(AddAccountState::new(AccountKind::Microsoft)));
            }
            "add-account-horizon" => app.modal = Some(Modal::AddAccount(AddAccountState::new(AccountKind::Horizon))),
            "profile" => app.popover = Some(crate::ui::shell::Popover::Profile),
            "palette" => app.palette = Some(crate::ui::palette::Palette::new(0.0)),
            _ => {}
        }
    }
}

pub fn after_frame(app: &mut App, ctx: &Context) {
    let Some(plan) = app.screenshot.as_mut() else { return };
    let elapsed = app.started.elapsed().as_secs_f64();
    // keep frames coming while we wait
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
    let images: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
        i.raw
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
            .collect()
    });
    if let Some(image) = images.first() {
        let [w, h] = image.size;
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in &image.pixels {
            rgba.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
        }
        if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
            let _ = buffer.save(&plan.path);
        }
        std::process::exit(0);
    }
    if !plan.requested && elapsed > plan.wait {
        plan.requested = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
    }
    if elapsed > plan.wait + 20.0 {
        std::process::exit(2);
    }
}
