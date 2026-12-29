//! Settings: Accounts, Skin, Cosmetics, Game, Java, Launcher, Horizon, About.

use egui::{Color32, Id, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};
use rus_core::settings::SkinSource;

use crate::app::{App, Page, SettingsSection};
use crate::icons::{self, Icon};
use crate::services;
use crate::theme::*;
use crate::widgets::{self, Button, Field, Size, Tone};

pub fn show(app: &mut App, ui: &mut Ui, section: SettingsSection) {
    let rect = ui.max_rect();
    let nav = Rect::from_min_max(
        rect.min + Vec2::new(PAGE_PAD, 0.0),
        Pos2::new(rect.left() + PAGE_PAD + 236.0, rect.bottom()),
    );
    let body = Rect::from_min_max(
        Pos2::new(nav.right() + 40.0, rect.top()),
        Pos2::new((rect.right() - PAGE_PAD).min(nav.right() + 40.0 + 880.0), rect.bottom()),
    );
    let mut nav_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(nav).layout(egui::Layout::top_down(egui::Align::Min)));
    nav_ui.add_space(34.0);
    let g = widgets::galley(&nav_ui, "SETTINGS", h1(), TEXT_1, f32::INFINITY);
    let (r, _) = nav_ui.allocate_exact_size(g.size() + Vec2::new(0.0, 22.0), Sense::hover());
    nav_ui.painter().galley(r.min, g, TEXT_1);
    for s in SettingsSection::ALL {
        let icon = match s {
            SettingsSection::Accounts => Icon::User,
            SettingsSection::Skin => Icon::Image,
            SettingsSection::Cosmetics => Icon::Sparkle,
            SettingsSection::Game => Icon::Cube,
            SettingsSection::Java => Icon::Cup,
            SettingsSection::Launcher => Icon::Sliders,
            SettingsSection::Horizon => Icon::Sun,
            SettingsSection::About => Icon::Info,
        };
        let dot = match s {
            SettingsSection::Launcher => app.services.release.is_some().then_some(ACCENT),
            SettingsSection::Accounts => app.state.accounts.list.iter().any(|a| a.needs_sign_in).then_some(WARNING),
            _ => None,
        };
        let (row, response) = nav_ui.allocate_exact_size(Vec2::new(nav.width(), 42.0), Sense::click());
        let active = s == section;
        let hover = nav_ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        if active {
            nav_ui.painter().rect_filled(row, radius(R_MD), BG_3);
            nav_ui.painter().rect_stroke(row, radius(R_MD), line(LINE_2), StrokeKind::Inside);
            nav_ui.painter().rect_filled(
                Rect::from_min_size(row.min + Vec2::new(0.0, 10.0), Vec2::new(3.0, 22.0)),
                radius(2),
                ACCENT,
            );
        } else {
            nav_ui.painter().rect_filled(row, radius(R_MD), alpha(BG_3, hover));
        }
        let color = if active { TEXT_1 } else { mix(TEXT_3, TEXT_2, hover) };
        icons::paint(
            nav_ui.painter(),
            Rect::from_center_size(Pos2::new(row.left() + 24.0, row.center().y), Vec2::splat(16.0)),
            icon,
            color,
        );
        let g = widgets::galley(&nav_ui, s.label(), body_m(), color, f32::INFINITY);
        nav_ui.painter().galley(Pos2::new(row.left() + 46.0, row.center().y - g.size().y / 2.0), g, color);
        if let Some(dot) = dot {
            nav_ui.painter().circle_filled(Pos2::new(row.right() - 18.0, row.center().y), 3.5, dot);
        }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.go(Page::Settings(s));
        }
        nav_ui.add_space(4.0);
    }
    // the scroll area reaches 14 px past the content so its bar sits in the gutter
    let scroll = Rect::from_min_max(body.min, body.max + Vec2::new(14.0, 0.0));
    let mut body_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(scroll).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt(("settings", section.label())).auto_shrink([false, false]).show(
        &mut body_ui,
        |ui| {
            ui.set_width(body.width());
            ui.add_space(38.0);
            match section {
                SettingsSection::Accounts => accounts(app, ui),
                SettingsSection::Skin => account(app, ui),
                SettingsSection::Cosmetics => crate::ui::cosmetics::show(app, ui),
                SettingsSection::Game => game(app, ui),
                SettingsSection::Java => java(app, ui),
                SettingsSection::Launcher => launcher(app, ui),
                SettingsSection::Horizon => horizon(app, ui),
                SettingsSection::About => about(app, ui),
            }
            ui.add_space(40.0);
        },
    );
}

fn heading(ui: &mut Ui, title: &str, text: &str) {
    widgets::para(ui, title, h2(), TEXT_1);
    ui.add_space(4.0);
    widgets::para(ui, text, body(), TEXT_2);
    ui.add_space(20.0);
}

fn group(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(BG_2)
        .stroke(line(LINE_1))
        .corner_radius(radius(R_LG))
        .inner_margin(egui::Margin::symmetric(24, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(16.0);
}

/// A settings row: label + hint on the left, control on the right.
fn row(ui: &mut Ui, label: &str, hint: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() * 0.55);
            widgets::para(ui, label, semibold(14.5), TEXT_1);
            if !hint.is_empty() {
                widgets::para(ui, hint, small(), TEXT_3);
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    ui.add_space(12.0);
}

/* -------------------------------------------------------------- account */

fn accounts(app: &mut App, ui: &mut Ui) {
    use rus_core::accounts::AccountKind;
    heading(
        ui,
        "Accounts",
        "Who you play as. Switch with one click; the game starts with the active account. Passwords are never stored.",
    );
    let active = app.state.accounts.active.clone();
    let list = app.state.accounts.list.clone();
    let mut action: Option<(&str, String)> = None;
    for account in &list {
        let on = active.as_deref() == Some(account.id.as_str());
        egui::Frame::NONE
            .fill(if on { BG_3 } else { BG_2 })
            .stroke(if on { egui::Stroke::new(1.0_f32, alpha(ACCENT, 0.55)) } else { line(LINE_1) })
            .corner_radius(radius(R_LG))
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (face, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                    crate::ui::paint_avatar(app, ui, face, account);
                    // the service icon on the corner of the face
                    let corner = Rect::from_min_size(face.right_bottom() - Vec2::splat(16.0), Vec2::splat(18.0));
                    ui.painter().rect_filled(corner.expand(2.0), radius(R_SM), if on { BG_3 } else { BG_2 });
                    crate::ui::paint_kind_icon(app, ui, corner, account.kind, false);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() * 0.5);
                        ui.horizontal(|ui| {
                            widgets::para(ui, &account.name, semibold(16.0), TEXT_1);
                            let (r, _) = ui.allocate_exact_size(Vec2::new(110.0, 20.0), Sense::hover());
                            crate::ui::shell::kind_badge(
                                app,
                                ui,
                                Pos2::new(r.left() + 4.0, r.top() + 1.0),
                                account.kind,
                            );
                        });
                        let state = match account.kind {
                            AccountKind::ElyBy if account.needs_sign_in => {
                                "The saved sign-in expired. Sign in again to play online.".to_string()
                            }
                            AccountKind::ElyBy => format!(
                                "Signed in{}.",
                                if account.login.is_empty() { String::new() } else { format!(" as {}", account.login) }
                            ),
                            AccountKind::Microsoft if account.needs_sign_in => {
                                "The saved sign-in expired. Sign in with Microsoft again to play online.".to_string()
                            }
                            AccountKind::Microsoft => "Signed in with Microsoft. Skin and cape from Mojang.".into(),
                            AccountKind::TLauncher => {
                                "Nickname only, offline servers. TLauncher skin, cape from Settings > Skin.".into()
                            }
                            AccountKind::Offline | AccountKind::Horizon => {
                                "Offline name. Skin and cape from Settings > Skin.".into()
                            }
                        };
                        let color = if account.needs_sign_in { WARNING } else { TEXT_3 };
                        widgets::para(ui, &state, small(), color);
                        widgets::para(ui, &format!("UUID {}", account.uuid), caption(), TEXT_4);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let remove = if account.kind.signs_in() { "Sign out" } else { "Remove" };
                        if Button::ghost(remove).size(Size::Sm).show(ui).clicked() {
                            action = Some(("remove", account.id.clone()));
                        }
                        if account.needs_sign_in {
                            if Button::primary("Sign in again").size(Size::Sm).show(ui).clicked() {
                                action = Some(("again", account.id.clone()));
                            }
                        } else if on {
                            widgets::chip(ui, "Active", Some(SUCCESS));
                        } else if Button::new("Use").size(Size::Sm).show(ui).clicked() {
                            action = Some(("use", account.id.clone()));
                        }
                    });
                });
            });
        ui.add_space(10.0);
    }
    match action {
        Some(("remove", id)) => crate::accounts::remove(app, &id),
        Some(("use", id)) => crate::accounts::switch(app, &id),
        Some((_, id)) => {
            if let Some(account) = app.state.accounts.get(&id).cloned() {
                app.open_modal(crate::ui::modals::Modal::AddAccount(crate::ui::modals::AddAccountState::again(
                    &account,
                )));
            }
        }
        None => {}
    }
    // Horizon's accounts live in Horizon's launcher; they are shown, not kept
    if rus_core::horizon::available_here()
        && app.services.horizon.accounts.is_none()
        && app.services.horizon.installed.is_some()
        && !app.services.horizon_job.busy()
    {
        services::horizon_refresh(app);
    }
    for horizon in app.services.horizon.accounts.clone().unwrap_or_default() {
        egui::Frame::NONE
            .fill(BG_2)
            .stroke(line(LINE_1))
            .corner_radius(radius(R_LG))
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (face, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                    crate::ui::paint_kind_icon(app, ui, face, AccountKind::Horizon, false);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() * 0.5);
                        ui.horizontal(|ui| {
                            widgets::para(ui, &horizon.name, semibold(16.0), TEXT_1);
                            let (r, _) = ui.allocate_exact_size(Vec2::new(110.0, 20.0), Sense::hover());
                            crate::ui::shell::kind_badge(
                                app,
                                ui,
                                Pos2::new(r.left() + 4.0, r.top() + 1.0),
                                AccountKind::Horizon,
                            );
                        });
                        widgets::para(
                            ui,
                            "Microsoft account in Horizon's launcher. Plays Horizon instances.",
                            small(),
                            TEXT_3,
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if Button::ghost("Manage").size(Size::Sm).show(ui).clicked() {
                            app.go(Page::Settings(SettingsSection::Horizon));
                        }
                        if horizon.selected {
                            widgets::chip(ui, "Plays Horizon", Some(HORIZON));
                        }
                    });
                });
            });
        ui.add_space(10.0);
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if Button::primary("Add account").icon(Icon::Plus).show(ui).clicked() {
            app.open_modal(crate::ui::modals::Modal::AddAccount(crate::ui::modals::AddAccountState::new(
                AccountKind::ElyBy,
            )));
        }
        ui.add_space(6.0);
        widgets::para(ui, "Offline, Microsoft, Ely.by, TLauncher or Horizon.", small(), TEXT_3);
    });
    ui.add_space(22.0);
    let microsoft = if crate::accounts::ms_client_id(app).is_some() {
        "The real Minecraft sign-in: a code you enter at microsoft.com/link, then Xbox Live and Minecraft. The game starts with your Minecraft token (msa), no injector; skins, capes and every online-mode server work. The refresh token is kept, so the next launch needs no code."
    } else {
        "Needs a Microsoft app approved by Mojang. Coming soon. Rus Launcher will not borrow another launcher's app. Horizon instances already sign in with Microsoft through Horizon's own launcher."
    };
    group(ui, |ui| {
        widgets::para(ui, "How each account works", title(), TEXT_1);
        ui.add_space(8.0);
        for (kind, text) in [
            (AccountKind::Offline, "Local. Any name, the skin and cape you pick under Settings > Skin. Single player and offline-mode servers."),
            (AccountKind::Microsoft, microsoft),
            (AccountKind::ElyBy, "Signs in with your Ely.by e-mail or nickname and password (and your two-factor code if you use one) at authserver.ely.by. The game starts with authlib-injector pointed at Ely.by, so your Ely.by skin and cape show and online-mode servers that use Ely.by let you in. Before each launch the token is checked and refreshed."),
            (AccountKind::TLauncher, "Nickname only, offline servers. TLauncher offers no sign-in that other launchers may use, so Rus Launcher does not ask for your TLauncher password. It plays offline under your TLauncher nickname and serves the skin uploaded to TLauncher, and the cape you pick, through the local skin service."),
            (AccountKind::Horizon, "Horizon instances play through Horizon's own launcher, which signs in with Microsoft by itself. Its accounts are listed here; Rus Launcher never sees their password or token."),
        ] {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                crate::ui::paint_kind_icon(app, ui, r, kind, false);
                ui.add_space(4.0);
                widgets::para(ui, kind.label(), semibold(13.0), TEXT_1);
            });
            widgets::para(ui, text, small(), TEXT_3);
            ui.add_space(8.0);
        }
        widgets::para(ui, &format!("Sign-in tokens: {}", app.services.accounts.tokens.describe()), caption(), TEXT_3);
    });
}

fn account(app: &mut App, ui: &mut Ui) {
    heading(
        ui,
        "Skin",
        "The skin and cape offline accounts wear, and how they reach the game. Ely.by, Microsoft and TLauncher accounts bring their own skin.",
    );
    let player = crate::accounts::active(app);
    if !matches!(player.kind, rus_core::accounts::AccountKind::Offline | rus_core::accounts::AccountKind::Horizon) {
        let text = match player.kind {
            rus_core::accounts::AccountKind::TLauncher => format!(
                "{} is a TLauncher account, so it wears the skin uploaded to TLauncher. Change it there; it shows here the next time you switch to it. The skin picker below is for offline accounts; the cape below works for TLauncher too.",
                player.name
            ),
            kind => format!(
                "{} is a {} account, so it wears the skin and cape of that account. Change them there; they show here the next time you switch to it. The picker below is for offline accounts.",
                player.name,
                kind.label()
            ),
        };
        if widgets::notice(ui, Tone::Info, "This account brings its own skin.", &text, Some("Accounts")) {
            app.go(Page::Settings(SettingsSection::Accounts));
        }
        ui.add_space(16.0);
    }
    let width = ui.available_width();
    let (card, _) = ui.allocate_exact_size(Vec2::new(width, 410.0), Sense::hover());
    ui.painter().rect_filled(card, radius(R_LG), BG_2);
    ui.painter().rect_stroke(card, radius(R_LG), line(LINE_1), StrokeKind::Inside);
    // viewer
    let viewer = Rect::from_min_size(card.min, Vec2::new(300.0, card.height()));
    widgets::vertical_fade(ui.painter(), viewer.shrink(1.0), alpha(BG_3, 0.6), alpha(BG_1, 0.6));
    ui.painter().line_segment([viewer.right_top(), viewer.right_bottom()], line(LINE_1));
    let key = if app.settings_ui.back { "skin:back" } else { "skin:front" };
    let body_rect = Rect::from_center_size(viewer.center() - Vec2::new(0.0, 16.0), Vec2::new(136.0, 272.0));
    match crate::ui::skin_texture(app, key) {
        Some(t) => {
            ui.painter().add(
                egui::epaint::Shadow { offset: [0, 18], blur: 40, spread: 0, color: Color32::from_black_alpha(120) }
                    .as_shape(body_rect.shrink2(Vec2::new(30.0, 60.0)), radius(R_XL)),
            );
            egui::Image::new((t.id(), body_rect.size())).paint_at(ui, body_rect);
        }
        None => {
            widgets::para_at(ui, body_rect, "No skin yet", TEXT_3);
        }
    }
    // the cape: hanging on the back when turned around, a flat card otherwise
    if let Some(cape) = crate::ui::cape_texture(app) {
        let unit = body_rect.width() / 16.0;
        if app.settings_ui.back {
            let on_back = Rect::from_min_size(
                body_rect.min + Vec2::new(3.0 * unit, 8.0 * unit),
                Vec2::new(10.0 * unit, 16.0 * unit),
            );
            ui.painter().add(
                egui::epaint::Shadow { offset: [0, 6], blur: 14, spread: 0, color: Color32::from_black_alpha(110) }
                    .as_shape(on_back, radius(2)),
            );
            egui::Image::new((cape.id(), on_back.size())).paint_at(ui, on_back);
        } else {
            let card = Rect::from_min_size(viewer.min + Vec2::new(16.0, 16.0), Vec2::new(40.0, 64.0));
            ui.painter().rect_filled(card.expand(4.0), radius(R_SM), alpha(BG_1, 0.8));
            ui.painter().rect_stroke(card.expand(4.0), radius(R_SM), line(LINE_2), StrokeKind::Inside);
            egui::Image::new((cape.id(), card.size())).paint_at(ui, card);
            let g = widgets::galley(ui, "Cape", caption(), TEXT_3, f32::INFINITY);
            ui.painter().galley(Pos2::new(card.center().x - g.size().x / 2.0, card.bottom() + 6.0), g, TEXT_3);
        }
    }
    let turn = Rect::from_center_size(Pos2::new(viewer.right() - 30.0, viewer.top() + 30.0), Vec2::splat(34.0));
    let r = ui.interact(turn, Id::new("skin-turn"), Sense::click());
    ui.painter().rect_stroke(turn, radius(R_SM + 2), line(LINE_2), StrokeKind::Inside);
    if widgets::icon_button_at(ui, turn, r, Icon::Refresh, "Turn around", false).clicked() {
        app.settings_ui.back = !app.settings_ui.back;
    }
    let mut seg_ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        Pos2::new(viewer.center().x - 68.0, viewer.bottom() - 54.0),
        Vec2::new(140.0, 40.0),
    )));
    let slim = app.state.settings.skin.model == "slim";
    if let Some(i) =
        widgets::segmented(&mut seg_ui, Id::new("skin-model"), &["Classic", "Slim"], if slim { 1 } else { 0 })
    {
        let model = if i == 1 { "slim" } else { "classic" };
        app.state.settings.skin.model = model.into();
        if let Some(mut skin) = app.services.skin.clone() {
            skin.model = model.into();
            for k in ["skin:face", "skin:front", "skin:back"] {
                app.textures.forget(k);
            }
            let data_dir = app.data_dir.clone();
            app.services.wear(skin, &data_dir);
        }
        app.save_soon();
    }
    // right side
    let side =
        Rect::from_min_max(Pos2::new(viewer.right() + 28.0, card.top() + 26.0), card.max - Vec2::new(28.0, 20.0));
    let mut s = ui.new_child(egui::UiBuilder::new().max_rect(side).layout(egui::Layout::top_down(egui::Align::Min)));
    s.horizontal(|ui| {
        let (face, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
        crate::ui::paint_face(app, ui, face);
        ui.add_space(8.0);
        ui.vertical(|ui| {
            let name = app
                .services
                .skin
                .as_ref()
                .map(|x| x.name.clone())
                .or_else(|| app.state.settings.skin.account.clone())
                .unwrap_or_else(|| "Player".into());
            widgets::para(ui, &name, h2(), TEXT_1);
            let (status, tone) = app.services.skin_status.clone();
            let status = if status.is_empty() { "Pick a source and check your name.".to_string() } else { status };
            widgets::para(ui, &status, small(), tone.color());
        });
    });
    s.add_space(16.0);
    widgets::overline_label(&mut s, "Skin source");
    let gap = 10.0;
    let cw = (side.width() - gap) / 2.0;
    let (grid, _) = s.allocate_exact_size(Vec2::new(side.width(), 2.0 * 62.0 + gap), Sense::hover());
    for (i, source) in SkinSource::ALL.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(grid.left() + (i % 2) as f32 * (cw + gap), grid.top() + (i / 2) as f32 * (62.0 + gap)),
            Vec2::new(cw, 62.0),
        );
        let response = s.interact(r, Id::new(("skin-source", i)), Sense::click());
        let hover = s.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        let on = app.state.settings.skin.source == *source;
        s.painter().rect_filled(r, radius(R_MD), if on { ACCENT_TINT } else { mix(BG_3, BG_4, hover) });
        s.painter().rect_stroke(
            r,
            radius(R_MD),
            if on { egui::Stroke::new(1.5_f32, alpha(ACCENT, 0.8)) } else { line(LINE_2) },
            StrokeKind::Inside,
        );
        let ib = Rect::from_min_size(r.min + Vec2::new(14.0, 15.0), Vec2::splat(32.0));
        s.painter().rect_filled(ib, radius(R_SM + 2), if on { ACCENT } else { BG_4 });
        let ic = match source {
            SkinSource::Local => Icon::Folder,
            SkinSource::Microsoft => Icon::User,
            SkinSource::TLauncher => Icon::Globe,
            SkinSource::ElyBy => Icon::Shield,
        };
        icons::paint(s.painter(), ib.shrink(8.0), ic, if on { Color32::WHITE } else { TEXT_2 });
        let g = widgets::galley(&s, source.label(), semibold(14.0), TEXT_1, f32::INFINITY);
        s.painter().galley(Pos2::new(ib.right() + 12.0, r.top() + 13.0), g, TEXT_1);
        let g = widgets::galley(&s, source.hint(), caption(), TEXT_3, f32::INFINITY);
        s.painter().galley(Pos2::new(ib.right() + 12.0, r.top() + 33.0), g, TEXT_3);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.state.settings.skin.source = *source;
            app.save_soon();
        }
    }
    s.add_space(16.0);
    let source = app.state.settings.skin.source;
    if source == SkinSource::Local {
        widgets::overline_label(&mut s, "PNG file");
        s.horizontal(|ui| {
            Field::new(&mut app.settings_ui.local_path, Id::new("skin-path"))
                .hint("~/Pictures/skin.png")
                .icon(Icon::Image)
                .width(ui.available_width() - 100.0)
                .show(ui);
            if Button::primary("Use").show(ui).clicked() {
                let path = rus_core::paths::expand(&app.settings_ui.local_path);
                match rus_core::skins::from_file(&path, &crate::accounts::active(app).name) {
                    Ok(found) => {
                        app.state.settings.skin.local_path = app.settings_ui.local_path.clone();
                        app.services.skin_status = (format!("{} wears the skin from disk.", found.name), Tone::Success);
                        if crate::accounts::active(app).kind == rus_core::accounts::AccountKind::Offline {
                            for k in ["skin:face", "skin:front", "skin:back"] {
                                app.textures.forget(k);
                            }
                            let data_dir = app.data_dir.clone();
                            app.services.wear(found, &data_dir);
                        }
                        app.save_soon();
                    }
                    Err(error) => app.services.skin_status = (error.to_string(), Tone::Danger),
                }
            }
        });
        s.add_space(8.0);
        widgets::para(
            &mut s,
            &format!("Worn by offline accounts. You play as {}; switch accounts under Accounts.", player.name),
            caption(),
            TEXT_3,
        );
    } else {
        widgets::overline_label(&mut s, &format!("{} name", source.label()));
        s.horizontal(|ui| {
            let r = Field::new(&mut app.settings_ui.nickname, Id::new("skin-nick"))
                .hint("Your nickname")
                .icon(Icon::User)
                .width(ui.available_width() - 110.0)
                .show(ui);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let busy = app.services.skin_job.busy();
            if (Button::primary("Check").busy(busy).show(ui).clicked() || enter) && !busy {
                let nick = app.settings_ui.nickname.trim().to_string();
                app.state.settings.skin.nickname = nick.clone();
                app.services.skin_status = (format!("Looking {nick} up on {}…", source.label()), Tone::Info);
                app.services.skin_job.start(Some(app.waker()), move |_| {
                    rus_core::skins::look_up(source, &nick)?.ok_or_else(|| {
                        rus_core::error::Error::Other(format!("{nick} has no skin on {} yet.", source.label()))
                    })
                });
                app.save_soon();
            }
        });
    }
    ui.add_space(16.0);
    cape_section(app, ui, &player);
    group(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() * 0.6);
                widgets::para(ui, "In game", title(), TEXT_1);
                widgets::para(ui, "For offline and TLauncher accounts, Rus Launcher runs a small skin service on your PC and points the game at it with authlib-injector, so everyone on a server sees your skin. Ely.by accounts use Ely.by's own service.", small(), TEXT_3);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = app.services.skin_server.as_ref().map(|s| s.port());
                if Button::new("Copy args").icon(Icon::Copy).size(Size::Sm).enabled(ready.is_some()).show(ui).clicked() {
                    if let (Some(server), Some(jar)) = (app.services.skin_server.as_ref(), app.services.injector.as_ref()) {
                        let mut args = server.jvm_args(jar);
                        args.extend(server.game_args());
                        ui.ctx().copy_text(args.join(" "));
                        app.toast("Launch arguments copied", "");
                    }
                }
                let (text, color) = match (ready, app.services.injector.is_some()) {
                    (Some(port), true) => (format!("127.0.0.1:{port} · injector ready"), TEXT_2),
                    (Some(port), false) => (format!("127.0.0.1:{port} · fetching injector…"), WARNING),
                    _ => ("Not running: pick a skin first".to_string(), TEXT_3),
                };
                widgets::para(ui, &text, caption(), color);
            });
        });
    });
}

/// Settings > Skin > Cape: pick a cape PNG, see it, take it off.
fn cape_section(app: &mut App, ui: &mut Ui, player: &rus_core::accounts::Account) {
    use rus_core::accounts::AccountKind;
    group(ui, |ui| {
        ui.horizontal(|ui| {
            let (thumb, _) = ui.allocate_exact_size(Vec2::new(70.0, 112.0), Sense::hover());
            ui.painter().rect_filled(thumb, radius(R_MD), BG_3);
            ui.painter().rect_stroke(thumb, radius(R_MD), line(LINE_2), StrokeKind::Inside);
            match crate::ui::cape_texture(app) {
                Some(t) => {
                    let inner = Rect::from_center_size(thumb.center(), Vec2::new(55.0, 88.0));
                    egui::Image::new((t.id(), inner.size())).paint_at(ui, inner);
                }
                None => {
                    let g = widgets::galley(ui, "No cape", caption(), TEXT_4, thumb.width());
                    ui.painter().galley(thumb.center() - g.size() / 2.0, g, TEXT_4);
                }
            }
            ui.add_space(18.0);
            ui.vertical(|ui| {
                widgets::para(ui, "Cape", title(), TEXT_1);
                ui.add_space(2.0);
                match player.kind {
                    AccountKind::ElyBy => {
                        widgets::para(
                            ui,
                            "Your Ely.by cape is managed on ely.by. Ely.by hands it to the game with your skin.",
                            small(),
                            TEXT_3,
                        );
                        ui.add_space(8.0);
                        if Button::new("Open ely.by").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
                            let _ = rus_core::paths::open("https://ely.by");
                        }
                    }
                    AccountKind::Microsoft => {
                        widgets::para(
                            ui,
                            "Your Microsoft cape comes from your Minecraft profile. Pick it at minecraft.net; Mojang hands it to the game.",
                            small(),
                            TEXT_3,
                        );
                    }
                    _ => {
                        let (status, tone) = app.services.cape_status.clone();
                        let (status, color) = if status.is_empty() {
                            ("Pick a cape PNG. Offline and TLauncher accounts wear it.".to_string(), TEXT_3)
                        } else {
                            (status, tone.color())
                        };
                        widgets::para(ui, &status, small(), color);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let r = Field::new(&mut app.settings_ui.cape_path, Id::new("cape-path"))
                                .hint("~/Pictures/cape.png")
                                .icon(Icon::Image)
                                .width((ui.available_width() - 190.0).max(160.0))
                                .show(ui);
                            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if Button::primary("Use").show(ui).clicked() || enter {
                                use_cape(app);
                            }
                            let has = !app.state.settings.skin.cape_path.is_empty() || app.services.cape.is_some();
                            if Button::ghost("Remove").enabled(has).show(ui).clicked() {
                                remove_cape(app);
                            }
                        });
                        ui.add_space(6.0);
                        widgets::para(ui, rus_core::skins::CAPE_SHAPE, caption(), TEXT_4);
                    }
                }
            });
        });
    });
}

fn use_cape(app: &mut App) {
    let typed = app.settings_ui.cape_path.trim().to_string();
    if typed.is_empty() {
        app.services.cape_status = ("Type the path of a cape PNG first.".into(), Tone::Warning);
        return;
    }
    match rus_core::skins::cape_from_file(&rus_core::paths::expand(&typed)) {
        Ok(cape) => {
            app.state.settings.skin.cape_path = typed;
            app.services.cape_status = ("Wearing your own cape.".into(), Tone::Success);
            if crate::accounts::active(app).kind.local_textures() {
                let data_dir = app.data_dir.clone();
                app.services.set_cape(Some(cape), &data_dir);
            }
            app.save_soon();
        }
        Err(error) => app.services.cape_status = (error.to_string(), Tone::Danger),
    }
}

fn remove_cape(app: &mut App) {
    app.state.settings.skin.cape_path.clear();
    app.state.settings.skin.cape_url.clear();
    app.settings_ui.cape_path.clear();
    app.services.cape_status = ("No cape.".into(), Tone::Info);
    let data_dir = app.data_dir.clone();
    app.services.set_cape(None, &data_dir);
    app.save_soon();
}

/* ----------------------------------------------------------------- game */

fn game(app: &mut App, ui: &mut Ui) {
    heading(ui, "Game", "Memory, where games live, and what the launcher does while you play.");
    group(ui, |ui| {
        let gb = app.state.settings.memory_mb as f32 / 1024.0;
        row(
            ui,
            "Memory",
            &format!("{gb:.1} GB for every instance without its own. 4–8 GB suits most modpacks."),
            |ui| {
                let mut value = gb;
                if ui
                    .add(egui::Slider::new(&mut value, 1.0..=16.0).step_by(0.5).suffix(" GB").show_value(true))
                    .changed()
                {
                    app.state.settings.memory_mb = (value * 1024.0) as u32;
                    app.save_soon();
                }
            },
        );
        row(
            ui,
            "Close the launcher when the game starts",
            "It minimizes instead, so play time and your skin keep working.",
            |ui| {
                let mut on = app.state.settings.close_on_play;
                if widgets::switch(ui, &mut on, Id::new("close-on-play")).clicked() {
                    app.state.settings.close_on_play = on;
                    app.save_soon();
                }
            },
        );
        row(ui, "Download threads", "How many files come down at once.", |ui| {
            let mut n = app.state.settings.threads() as u8;
            if ui.add(egui::Slider::new(&mut n, 2..=16)).changed() {
                app.state.settings.download_threads = Some(n);
                app.save_soon();
            }
        });
    });
    group(ui, |ui| {
        widgets::para(ui, "Game folder", semibold(14.5), TEXT_1);
        widgets::para(
            ui,
            "Versions, libraries, assets, Java and instances live here. Changing it does not move existing files.",
            small(),
            TEXT_3,
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let current = app.root.root.display().to_string();
            Field::new(&mut app.settings_ui.game_root, Id::new("game-root"))
                .hint(&current)
                .icon(Icon::Folder)
                .width(ui.available_width() - 200.0)
                .show(ui);
            if Button::new("Apply").show(ui).clicked() {
                app.state.settings.game_root = app.settings_ui.game_root.trim().to_string();
                app.root = app.state.game_root(&app.data_dir);
                app.instance_ui.scans.clear();
                app.save_soon();
                app.toast("Game folder changed", &app.root.root.display().to_string());
            }
            if Button::new("").icon(Icon::Folder).width(38.0).show(ui).clicked() {
                let _ = std::fs::create_dir_all(&app.root.root);
                let _ = rus_core::paths::open(&app.root.root.to_string_lossy());
            }
        });
    });
}

/* ----------------------------------------------------------------- java */

fn java(app: &mut App, ui: &mut Ui) {
    heading(ui, "Java", "Minecraft 1.20.5+ runs on Java 21, 26.x on Java 25, older versions on 17 or 8. Rus Launcher picks the right one for each instance.");
    group(ui, |ui| {
        row(
            ui,
            "Download Java automatically",
            "Mojang's own runtime, checked file by file, when no matching Java is installed.",
            |ui| {
                let mut on = app.state.settings.java_auto;
                if widgets::switch(ui, &mut on, Id::new("java-auto")).clicked() {
                    app.state.settings.java_auto = on;
                    app.save_soon();
                }
            },
        );
        widgets::para(ui, "Extra JVM arguments for every instance", semibold(14.5), TEXT_1);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            Field::new(&mut app.settings_ui.jvm_args, Id::new("jvm-args"))
                .hint("-XX:+UseG1GC -XX:MaxGCPauseMillis=50")
                .width(ui.available_width() - 90.0)
                .show(ui);
            if Button::new("Save").show(ui).clicked() {
                app.state.settings.jvm_args = app.settings_ui.jvm_args.trim().to_string();
                app.save_soon();
                app.toast("Saved", "");
            }
        });
    });
    group(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::para(ui, "Runtimes on this computer", title(), TEXT_1);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let busy = app.services.java_scan.busy();
                if Button::new("Rescan").icon(Icon::Refresh).size(Size::Sm).busy(busy).show(ui).clicked()
                    || (app.settings_ui.java_list.is_none() && !busy)
                {
                    let dir = app.root.runtimes();
                    app.services.java_scan.start(Some(app.waker()), move |_| Ok(rus_core::java::discover(&dir)));
                }
            });
        });
        ui.add_space(10.0);
        let list = app.settings_ui.java_list.clone().unwrap_or_default();
        for major in [25u32, 21, 17, 8] {
            let found = list.iter().find(|r| r.major == major);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
            ui.painter().line_segment([r.left_bottom(), r.right_bottom()], line(LINE_1));
            let g = widgets::galley(ui, &format!("Java {major}"), semibold(15.0), TEXT_1, f32::INFINITY);
            ui.painter().galley(Pos2::new(r.left(), r.top() + 9.0), g, TEXT_1);
            let (text, color) = match found {
                Some(rt) => (
                    format!(
                        "{} · {}{}",
                        rt.version,
                        rt.path.display(),
                        if rt.managed { " · downloaded by Rus" } else { "" }
                    ),
                    TEXT_3,
                ),
                None => ("Not installed".to_string(), WARNING),
            };
            let g = widgets::galley_line(ui, &text, caption(), color, r.width() - 160.0);
            ui.painter().galley(Pos2::new(r.left(), r.top() + 32.0), g, color);
            if found.is_none() {
                let b = Rect::from_min_size(Pos2::new(r.right() - 120.0, r.center().y - 15.0), Vec2::new(120.0, 30.0));
                let busy = app.services.java_job.busy();
                if Button::new("Download")
                    .icon(Icon::Download)
                    .size(Size::Sm)
                    .busy(busy)
                    .show_at(ui, b, Id::new(("java-dl", major)))
                    .clicked()
                    && !busy
                {
                    let dir = app.root.runtimes();
                    let cache = app.cache.clone();
                    app.services.java_job.start(Some(app.waker()), move |p| {
                        rus_core::java::install(&dir, rus_core::java::component_for(major), &cache, p)
                    });
                }
            } else {
                widgets::status_pill(
                    ui,
                    Rect::from_min_size(Pos2::new(r.right() - 90.0, r.center().y - 12.0), Vec2::new(90.0, 24.0)),
                    "Ready",
                    SUCCESS,
                    Some(Icon::Check),
                );
            }
        }
        if let Some(p) = app.services.java_job.progress() {
            ui.add_space(10.0);
            widgets::para(ui, &p.stage(), caption(), TEXT_2);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            widgets::progress(ui.painter(), r, p.fraction(), ACCENT, ui.input(|i| i.time));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    });
}

/* ------------------------------------------------------------- launcher */

fn launcher(app: &mut App, ui: &mut Ui) {
    heading(ui, "Launcher", "Updates, language and startup.");
    group(ui, |ui| {
        let (text, color) = match &app.services.release {
            Some(r) => (
                format!(
                    "Rus Launcher {} is available. You have {}.",
                    rus_core::updater::version_label(&r.tag),
                    rus_core::VERSION
                ),
                ACCENT_HI,
            ),
            None if app.services.release_job.busy() => ("Checking GitHub…".to_string(), TEXT_3),
            None if app.services.release_checked => {
                (format!("Rus Launcher {} is the newest.", rus_core::VERSION), TEXT_2)
            }
            None => (format!("Rus Launcher {}", rus_core::VERSION), TEXT_2),
        };
        row(ui, "Version", &text, |ui| {
            if app.services.release.is_some() {
                if Button::primary("Update").icon(Icon::Download).show(ui).clicked() {
                    app.open_modal(crate::ui::modals::Modal::Update);
                }
            } else {
                let busy = app.services.release_job.busy();
                if Button::new("Check now").icon(Icon::Refresh).busy(busy).show(ui).clicked() && !busy {
                    app.services.release_job.start(Some(app.waker()), |_| rus_core::updater::latest());
                }
            }
        });
        let _ = color;
        row(
            ui,
            "Check for updates on start",
            "The startup window asks GitHub before the launcher opens and installs a new version.",
            |ui| {
                let mut on = app.state.settings.check_updates;
                if widgets::switch(ui, &mut on, Id::new("check-updates")).clicked() {
                    app.state.settings.check_updates = on;
                    app.save_soon();
                }
            },
        );
        row(
            ui,
            "Show startup window",
            "A small Zhufyer Play window that checks for updates, then opens the launcher.",
            |ui| {
                let mut on = app.state.settings.show_startup_logo;
                if widgets::switch(ui, &mut on, Id::new("startup-logo")).clicked() {
                    app.state.settings.show_startup_logo = on;
                    app.save_soon();
                }
            },
        );
        row(ui, "Language", "More languages are coming.", |ui| {
            widgets::chip(ui, "English", None);
        });
    });
}

/* -------------------------------------------------------------- horizon */

fn horizon(app: &mut App, ui: &mut Ui) {
    heading(ui, "Horizon", "Minecraft: Java Edition 26.4.1 rewritten in Rust by the Horizon Team. Rus Launcher plays it through Horizon's own launcher.");
    if !rus_core::horizon::available_here() {
        widgets::notice(
            ui,
            Tone::Warning,
            "Horizon publishes no launcher for this computer.",
            "Windows (x64, ARM64), macOS and Linux x86-64 are supported.",
            None,
        );
        return;
    }
    if app.services.horizon.accounts.is_none()
        && app.services.horizon.installed.is_some()
        && !app.services.horizon_job.busy()
    {
        services::horizon_refresh(app);
    }
    group(ui, |ui| {
        let installed = app.services.horizon.installed.clone();
        let hint = match &installed {
            Some(i) => format!("Version {} · {}", i.version, i.exe.display()),
            None => {
                "Not installed. It comes from github.com/horizon-rust/horizon releases, signature and checksum checked."
                    .into()
            }
        };
        row(ui, "Horizon's launcher", &hint, |ui| {
            let busy = app.services.horizon_job.busy();
            let label = if installed.is_some() { "Update" } else { "Install" };
            if Button::primary(label).icon(Icon::Download).busy(busy).show(ui).clicked() && !busy {
                services::horizon_install(app);
            }
        });
        if !app.services.horizon.busy_label.is_empty() {
            if let Some(p) = app.services.horizon_job.progress() {
                widgets::para(ui, &format!("{} · {}", app.services.horizon.busy_label, p.stage()), caption(), TEXT_3);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                widgets::progress(ui.painter(), r, p.fraction(), HORIZON, ui.input(|i| i.time));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let accounts = app.services.horizon.accounts.clone().unwrap_or_default();
        let hint = if accounts.is_empty() {
            "No Microsoft account signed in. Horizon needs one that owns Java Edition.".to_string()
        } else {
            accounts
                .iter()
                .map(|a| format!("{}{}", a.name, if a.selected { " (plays)" } else { "" }))
                .collect::<Vec<_>>()
                .join(", ")
        };
        row(ui, "Microsoft account", &hint, |ui| {
            if Button::new(if accounts.is_empty() { "Sign in" } else { "Add account" })
                .icon(Icon::User)
                .enabled(installed.is_some())
                .show(ui)
                .clicked()
            {
                app.open_modal(crate::ui::modals::Modal::HorizonSignIn { instance: None });
                services::horizon_sign_in(app);
            }
        });
        if let Some(versions) = &app.services.horizon.versions {
            let text = if versions.is_empty() {
                "None yet: the first Play installs the newest signed release.".to_string()
            } else {
                versions
                    .iter()
                    .map(|v| format!("{}{}", v.tag, if v.prepared { "" } else { " (not prepared)" }))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            row(ui, "Game versions", &text, |_| {});
        }
    });
    group(ui, |ui| {
        widgets::para(ui, "How it works", title(), TEXT_1);
        ui.add_space(6.0);
        for line_text in [
            "1. Rus Launcher downloads Horizon's launcher only from Horizon's GitHub releases and checks SHA256SUMS.sig (Ed25519) and the archive's SHA-256.",
            "2. It installs Minecraft 26.4.1's own files (your copy of the game) through its normal pipeline.",
            "3. Horizon's launcher installs the signed Horizon release, prepares it from those files, and starts it with your Microsoft account.",
            "4. Horizon mods come from Horizon's reviewed registry; Rus asks Horizon's launcher for them.",
        ] {
            widgets::para(ui, line_text, small(), TEXT_2);
            ui.add_space(4.0);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if Button::new("playhorizon.dev").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
                let _ = rus_core::paths::open(rus_core::horizon::WEBSITE);
            }
            if Button::new("Source on GitHub").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
                let _ = rus_core::paths::open("https://github.com/horizon-rust/horizon");
            }
            if Button::new("New Horizon instance").icon(Icon::Plus).size(Size::Sm).show(ui).clicked() {
                let m = crate::ui::modals::Modal::new_horizon(app);
                app.open_modal(m);
            }
        });
    });
    widgets::para(ui, rus_core::horizon::NOTICE, caption(), TEXT_4);
}

/* ---------------------------------------------------------------- about */

/// "Made by" card: the Zhufyer Play logotype (venom Z + HUFYER + PLAY), drawn for dark backgrounds.
fn studio(app: &mut App, ui: &mut Ui) {
    let logotype = app.textures.bundled(crate::ui::STUDIO_LOGOTYPE);
    let width = ui.available_width().min(420.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 84.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, radius(R_LG), BG_2);
    painter.rect_stroke(rect, radius(R_LG), egui::Stroke::new(1.0_f32, LINE_1), StrokeKind::Inside);
    // a short accent bar before MADE BY
    painter.rect_filled(Rect::from_min_size(rect.min + Vec2::new(20.0, 16.0), Vec2::new(26.0, 3.0)), radius(2), ACCENT);
    let g = widgets::galley_spaced(ui, "MADE BY", semibold(10.5), TEXT_3, f32::INFINITY, 1.6);
    painter.galley(Pos2::new(rect.left() + 56.0, rect.top() + 10.5), g, TEXT_3);
    let x = rect.left() + 20.0;
    if let Some(t) = logotype {
        let s = t.size_vec2();
        let h = 30.0;
        let r = Rect::from_min_size(Pos2::new(x, rect.top() + 34.0), Vec2::new(h * s.x / s.y, h));
        egui::Image::new((t.id(), r.size())).paint_at(ui, r);
    } else {
        painter.text(
            Pos2::new(x, rect.top() + 34.0),
            egui::Align2::LEFT_TOP,
            crate::ui::STUDIO,
            semibold(18.0),
            TEXT_1,
        );
    }
    response.on_hover_text(crate::ui::STUDIO);
}

fn about(app: &mut App, ui: &mut Ui) {
    if let Some(t) = app.textures.bundled("brand/rus.png") {
        let s = t.size_vec2();
        let w = 260.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, w * s.y / s.x), Sense::hover());
        egui::Image::new((t.id(), r.size())).paint_at(ui, r);
        ui.add_space(14.0);
    }
    widgets::para(
        ui,
        &format!("Rus Launcher {} · by {} · MIT licence", rus_core::VERSION, crate::ui::STUDIO),
        body_m(),
        TEXT_1,
    );
    ui.add_space(6.0);
    widgets::para(ui, "A fast, native Minecraft launcher written in Rust.", body(), TEXT_2);
    ui.add_space(18.0);
    studio(app, ui);
    ui.add_space(20.0);
    group(ui, |ui| {
        widgets::para(ui, "Credits", title(), TEXT_1);
        ui.add_space(8.0);
        for (name, text) in [
            ("Horizon", rus_core::horizon::NOTICE),
            ("Modrinth", "Mods, resource packs, shaders and modpacks come from Modrinth's public API."),
            ("authlib-injector", "Carries your skin into the game (MIT, yushijinhun)."),
            ("egui / eframe", "The interface toolkit (MIT/Apache-2.0)."),
            ("Inter", "The typeface (SIL Open Font License)."),
        ] {
            widgets::para(ui, name, semibold(14.0), TEXT_1);
            widgets::para(ui, text, small(), TEXT_3);
            ui.add_space(8.0);
        }
    });
    widgets::para(ui, "NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB.", caption(), TEXT_4);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if Button::new("GitHub").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
            let _ = rus_core::paths::open("https://github.com/zhufyer/rus-launcher");
        }
        if Button::new("Data folder").icon(Icon::Folder).size(Size::Sm).show(ui).clicked() {
            let _ = rus_core::paths::open(&app.data_dir.to_string_lossy());
        }
    });
}
