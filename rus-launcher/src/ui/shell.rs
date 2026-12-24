//! The frame around every page: top bar (brand, nav, search, bell, settings,
//! profile, window controls), the dock of pinned instances, the persistent
//! play bar, the popovers they open, and the boot splash.

use egui::{Align2, Color32, Context, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use rus_core::instance::Loader;

use crate::app::{App, Join, Page, SettingsSection};
use crate::icons::{self, Icon};
use crate::services::{self, Session};
use crate::theme::*;
use crate::ui::modals::Modal;
use crate::ui::{STUDIO, STUDIO_INK, STUDIO_LOGOTYPE_LG, STUDIO_MARK_SM, STUDIO_VENOM};
use crate::widgets::{self, Button, Size};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popover {
    Notifications,
    Profile,
    Switcher,
    LibrarySort,
    BrowseSort,
    BrowseTarget,
}

/// The startup logo: the Zhufyer Play logotype on the brand kit's ink, over the
/// launcher, which is already drawn (and loading) underneath it.
#[derive(Clone, Default)]
pub struct Splash {
    /// The logotype, decoded before the first frame so it never pops in late.
    logo: Option<egui::TextureHandle>,
    /// `ctx` time of its first frame (the window may take a moment to appear).
    start: Option<f64>,
    /// When a click or key asked to skip it.
    skip: Option<f64>,
    revealed: bool,
}

/// Seconds from the first frame: logo fades in, holds, fades out, then the ink
/// lifts and the launcher shows through. About 1.8 s in all; a click or key
/// cuts it to about a third of a second.
const LOGO_IN: f32 = 0.45;
const LOGO_OUT_AT: f32 = 1.1;
const LOGO_OUT: f32 = 0.3;
const REVEAL_AT: f32 = 1.42;
const REVEAL: f32 = 0.38;
const SKIP: f32 = 0.22;

impl Splash {
    pub fn new(ctx: &Context) -> Self {
        let logo = crate::textures::Textures::bundled_bytes(STUDIO_LOGOTYPE_LG)
            .and_then(|bytes| image::load_from_memory(bytes).ok())
            .map(|image| {
                let image = image.to_rgba8();
                let size = [image.width() as usize, image.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                ctx.load_texture("startup-logo", color, egui::TextureOptions::LINEAR)
            });
        Self { logo, ..Self::default() }
    }

    /// (logo opacity, logo scale, ink opacity) at `t`, skipped at `skip` if asked.
    fn at(t: f32, skip: Option<f32>) -> (f32, f32, f32) {
        let fade_in = ease_out(t / LOGO_IN);
        let mut logo = fade_in * (1.0 - ease_in_out((t - LOGO_OUT_AT) / LOGO_OUT));
        let mut ink = 1.0 - ease_in_out((t - REVEAL_AT) / REVEAL);
        if let Some(s) = skip {
            let k = t - s;
            logo = logo.min(1.0 - (k / SKIP).clamp(0.0, 1.0));
            ink = ink.min(1.0 - ease_in_out((k - SKIP * 0.4) / SKIP));
        }
        (logo.clamp(0.0, 1.0), 0.96 + 0.04 * fade_in, ink.clamp(0.0, 1.0))
    }
}

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Draws the startup logo over the launcher; returns false once it is done.
pub fn splash(app: &mut App, ctx: &Context) -> bool {
    let Some(mut state) = app.splash.take() else { return false };
    let now = ctx.input(|i| i.time);
    let start = *state.start.get_or_insert(now);
    // screenshot mode holds the logo at full strength
    let held = app.screenshot.as_ref().is_some_and(|plan| plan.page == "splash");
    let t = if held { 0.9 } else { (now - start) as f32 };
    let skip_asked = ctx.input(|i| {
        i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
    });
    if skip_asked && state.skip.is_none() && !held {
        state.skip = Some(now);
    }
    let (logo_a, scale, ink) = Splash::at(t, state.skip.map(|s| (s - start) as f32));
    if ink <= 0.0 {
        return false;
    }
    if ink < 1.0 && !state.revealed {
        // the page eases in as the ink lifts
        state.revealed = true;
        app.page_since = now;
    }
    let screen = ctx.screen_rect();
    // input: an invisible cover above the launcher, so clicks and keys only skip
    // the logo (it still lets the window be moved)
    egui::Area::new(Id::new("startup-logo-input"))
        .order(Order::Tooltip)
        .fixed_pos(screen.min)
        .fade_in(false)
        .interactable(true)
        .show(ctx, |ui| {
            let response = ui.allocate_rect(screen, Sense::click_and_drag());
            if response.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        });
    // picture: painted straight onto a top layer, so it is there from the very first frame
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("startup-logo")));
    painter.rect_filled(screen, 0.0, alpha(STUDIO_INK, ink));
    if logo_a > 0.0 {
        let center = screen.center() - Vec2::new(0.0, 10.0);
        if let Some(studio) = &state.logo {
            let s = studio.size_vec2();
            let w = (screen.width() * 0.4).clamp(300.0, 540.0) * scale;
            let r = Rect::from_center_size(center, Vec2::new(w, w * s.y / s.x));
            // a soft venom glow behind the Z
            painter.add(
                egui::epaint::Shadow { offset: [0, 0], blur: 90, spread: 0, color: alpha(STUDIO_VENOM, 0.16 * logo_a) }
                    .as_shape(
                        Rect::from_center_size(
                            r.left_center() + Vec2::new(r.height() * 0.6, 0.0),
                            Vec2::splat(r.height() * 0.7),
                        ),
                        radius(R_XL),
                    ),
            );
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(studio.id(), r, uv, alpha(Color32::WHITE, logo_a));
            // a thin venom line that fills while the launcher gets ready
            let fill = if held { 0.62 } else { (t / LOGO_OUT_AT).clamp(0.0, 1.0) };
            let bar = Rect::from_center_size(Pos2::new(center.x, r.bottom() + 40.0), Vec2::new(120.0, 2.0));
            painter.rect_filled(bar, radius(1), alpha(Color32::WHITE, 0.08 * logo_a));
            let done = Rect::from_min_size(bar.min, Vec2::new(bar.width() * ease_out(fill), bar.height()));
            painter.rect_filled(done, radius(1), alpha(STUDIO_VENOM, logo_a));
        } else {
            painter.text(center, Align2::CENTER_CENTER, STUDIO, semibold(28.0), alpha(TEXT_1, logo_a));
        }
    }
    app.splash = Some(state);
    ctx.request_repaint();
    true
}

pub fn frame(app: &mut App, ctx: &Context) {
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG_1)).show(ctx, |ui| {
        let full = ui.max_rect();
        let top = Rect::from_min_size(full.min, Vec2::new(full.width(), TOPBAR_H));
        let dock =
            Rect::from_min_max(Pos2::new(full.left(), top.bottom()), Pos2::new(full.left() + DOCK_W, full.bottom()));
        let bar = Rect::from_min_max(Pos2::new(dock.right(), full.bottom() - PLAYBAR_H), full.max);
        let main = Rect::from_min_max(Pos2::new(dock.right(), top.bottom()), Pos2::new(full.right(), bar.top()));

        // the page
        let since = (app.now() - app.page_since) as f32;
        let enter = ease_out((since / D_PAGE).min(1.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(main)
                .layout(egui::Layout::top_down(egui::Align::Min))
                .id_salt(app.page.key()),
        );
        child.set_clip_rect(main);
        if enter < 1.0 {
            child.set_opacity(enter);
            child.ctx().request_repaint();
        }
        match app.page {
            Page::Home => crate::ui::home::show(app, &mut child),
            Page::Library => crate::ui::library::show(app, &mut child),
            Page::Browse => crate::ui::browse::show(app, &mut child),
            Page::Instance(id) => crate::ui::instance::show(app, &mut child, id),
            Page::Settings(section) => crate::ui::settings::show(app, &mut child, section),
        }

        top_bar(app, ui, top);
        dock_column(app, ui, dock);
        play_bar(app, ui, bar);
    });
    popovers(app, ctx);
}

/* -------------------------------------------------------------- top bar */

fn top_bar(app: &mut App, ui: &mut Ui, rect: Rect) {
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, BG_0);
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], line(LINE_1));

    // drag to move the window, double-click to maximize or restore
    let drag = ui.interact(rect, Id::new("topbar-drag"), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        crate::window::toggle_maximized(ui.ctx());
    }

    // brand
    if let Some(mark) = app.textures.bundled("brand/mark.png") {
        let r = Rect::from_min_size(Pos2::new(rect.left() + 23.0, rect.center().y - 15.0), Vec2::splat(30.0));
        egui::Image::new((mark.id(), r.size())).paint_at(ui, r);
    }
    let g = widgets::galley_spaced(ui, "RUS", semibold(14.0), TEXT_1, f32::INFINITY, 2.2);
    painter.galley(Pos2::new(rect.left() + 58.0, rect.center().y - 14.0), g, TEXT_1);
    let g = widgets::galley_spaced(ui, "LAUNCHER", semibold(9.5), TEXT_3, f32::INFINITY, 2.0);
    painter.galley(Pos2::new(rect.left() + 58.0, rect.center().y + 2.0), g, TEXT_3);

    // nav
    let items = [
        (Page::Home, "HOME", Icon::Home),
        (Page::Library, "LIBRARY", Icon::Library),
        (Page::Browse, "BROWSE", Icon::Compass),
    ];
    // narrower windows pull the nav in so the search keeps its room
    let compact = rect.width() < 1240.0;
    let nav_gap = if compact { 22.0 } else { 34.0 };
    let mut x = rect.left() + if compact { DOCK_W + 112.0 } else { 230.0 };
    for (page, label, icon) in items {
        let active = match (app.page, page) {
            (Page::Instance(_), Page::Library) => true,
            (a, b) => a == b,
        };
        let g = widgets::galley_spaced(ui, label, semibold(13.5), TEXT_1, f32::INFINITY, 1.6);
        let w = g.size().x + 26.0;
        let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, rect.height()));
        let response = ui.interact(cell, Id::new(("nav", label)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        let color = if active { TEXT_1 } else { mix(TEXT_3, TEXT_2, hover) };
        icons::paint(
            &painter,
            Rect::from_center_size(Pos2::new(x + 8.0, rect.center().y), Vec2::splat(16.0)),
            icon,
            color,
        );
        let g = widgets::galley_spaced(ui, label, semibold(13.5), color, f32::INFINITY, 1.6);
        painter.galley(Pos2::new(x + 26.0, rect.center().y - g.size().y / 2.0), g, color);
        let underline = ui.ctx().animate_bool_with_time(Id::new(("nav-u", label)), active, D_BASE);
        if underline > 0.01 {
            let uw = (w) * underline;
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(cell.center().x, rect.bottom() - 1.0), Vec2::new(uw, 2.0)),
                radius(1),
                ACCENT,
            );
        }
        if response.clicked() {
            app.go(page);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
        x += w + nav_gap;
    }
    let nav_end = x - nav_gap;

    // right side, laid out from the right edge on one grid: window buttons,
    // a divider, the profile chip, then settings, bell and search
    let cy = rect.center().y;
    let mut right = rect.right() - TOP_PAD;
    for (id, icon, tip) in [
        ("win-close", Icon::Close, "Close"),
        ("win-max", if crate::window::is_maximized(ui.ctx()) { Icon::Restore } else { Icon::Maximize }, ""),
        ("win-min", Icon::Minimize, "Minimize"),
    ] {
        let cell = Rect::from_min_max(
            Pos2::new(right - WIN_BTN.x, cy - WIN_BTN.y / 2.0),
            Pos2::new(right, cy + WIN_BTN.y / 2.0),
        );
        let r = ui.interact(cell, Id::new(id), Sense::click());
        if id == "win-close" {
            let hover = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered(), D_FAST);
            painter.rect_filled(cell, radius(R_SM + 2), alpha(DANGER, 0.85 * hover));
            icons::paint(
                &painter,
                Rect::from_center_size(cell.center(), Vec2::splat(14.0)),
                icon,
                mix(TEXT_3, Color32::WHITE, hover),
            );
        } else {
            let tip = if id == "win-max" {
                if crate::window::is_maximized(ui.ctx()) {
                    "Restore"
                } else {
                    "Maximize"
                }
            } else {
                tip
            };
            widgets::icon_button_at(ui, cell, r.clone(), icon, tip, false);
        }
        if r.clicked() {
            match id {
                "win-close" => {
                    if app.running_any() {
                        app.open_modal(Modal::QuitWhileRunning);
                    } else {
                        app.save_now();
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                "win-max" => crate::window::toggle_maximized(ui.ctx()),
                _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            }
        }
        right = cell.left() - WIN_GAP;
    }
    right -= TOP_GAP - WIN_GAP;
    painter.line_segment([Pos2::new(right, cy - 12.0), Pos2::new(right, cy + 12.0)], line(LINE_2));
    right -= TOP_GAP;

    // profile chip: the active account
    let account = crate::accounts::active(app);
    let name = account.name.clone();
    let (sub, ready) = account_line(app, &account);
    let sub_w = widgets::text_width(ui, &sub, regular(11.5));
    let name_w = widgets::text_width(ui, &name, semibold(13.5));
    let chip_w = 4.0 + 32.0 + 10.0 + sub_w.max(name_w).min(150.0) + 30.0;
    let chip = Rect::from_min_size(Pos2::new(right - chip_w, cy - 20.0), Vec2::new(chip_w, 40.0));
    let r = ui.interact(chip, Id::new("profile-chip"), Sense::click());
    let hover =
        ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered() || app.popover == Some(Popover::Profile), D_FAST);
    painter.rect_filled(chip, radius(R_MD), alpha(BG_4, hover));
    let face = Rect::from_min_size(Pos2::new(chip.left() + 4.0, chip.top() + 4.0), Vec2::splat(32.0));
    crate::ui::paint_face(app, ui, face);
    painter.circle_filled(face.right_bottom() - Vec2::splat(2.0), 4.0, ready);
    painter.circle_stroke(face.right_bottom() - Vec2::splat(2.0), 4.0, Stroke::new(2.0_f32, BG_0));
    let g = widgets::galley_line(ui, &name, semibold(13.5), TEXT_1, 150.0);
    painter.galley(Pos2::new(face.right() + 10.0, cy - 1.0 - g.size().y), g, TEXT_1);
    let g = widgets::galley_line(ui, &sub, regular(11.5), TEXT_3, 150.0);
    painter.galley(Pos2::new(face.right() + 10.0, cy + 1.0), g, TEXT_3);
    icons::paint(
        &painter,
        Rect::from_center_size(Pos2::new(chip.right() - 14.0, chip.center().y), Vec2::splat(14.0)),
        Icon::ChevronDown,
        TEXT_3,
    );
    if r.clicked() {
        app.popover = if app.popover == Some(Popover::Profile) { None } else { Some(Popover::Profile) };
    }
    right = chip.left() - TOP_GAP;

    // settings and bell
    let gear = Rect::from_min_size(Pos2::new(right - ICON_BTN, cy - ICON_BTN / 2.0), Vec2::splat(ICON_BTN));
    let r = ui.interact(gear, Id::new("top-gear"), Sense::click());
    let active = matches!(app.page, Page::Settings(_));
    let r = widgets::icon_button_at(ui, gear, r, Icon::Gear, "Settings", active);
    if r.clicked() {
        app.go(Page::Settings(SettingsSection::Accounts));
    }
    right = gear.left() - ICON_GAP;
    let bell = Rect::from_min_size(Pos2::new(right - ICON_BTN, cy - ICON_BTN / 2.0), Vec2::splat(ICON_BTN));
    let r = ui.interact(bell, Id::new("top-bell"), Sense::click());
    let r =
        widgets::icon_button_at(ui, bell, r, Icon::Bell, "Notifications", app.popover == Some(Popover::Notifications));
    if app.unread {
        painter.circle_filled(bell.center() + Vec2::new(7.0, -8.0), 4.0, ACCENT);
        painter.circle_stroke(bell.center() + Vec2::new(7.0, -8.0), 4.0, Stroke::new(2.0_f32, BG_0));
    }
    if r.clicked() {
        app.popover = if app.popover == Some(Popover::Notifications) { None } else { Some(Popover::Notifications) };
        app.unread = false;
    }
    right = bell.left() - TOP_GAP;

    // search: opens the command palette; an icon when the bar is too narrow
    let room = right - (nav_end + TOP_GAP);
    if room < SEARCH_MIN_W {
        let cell = Rect::from_min_size(Pos2::new(right - ICON_BTN, cy - ICON_BTN / 2.0), Vec2::splat(ICON_BTN));
        let r = ui.interact(cell, Id::new("top-search"), Sense::click());
        if widgets::icon_button_at(ui, cell, r, Icon::Search, "Search (Ctrl K)", app.palette.is_some()).clicked() {
            app.palette = Some(crate::ui::palette::Palette::new(app.now()));
        }
        return;
    }
    let search_w = room.min(SEARCH_MAX_W);
    let search = Rect::from_min_size(Pos2::new(right - search_w, cy - ICON_BTN / 2.0), Vec2::new(search_w, ICON_BTN));
    let r = ui.interact(search, Id::new("top-search"), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered(), D_FAST);
    painter.rect_filled(search, radius(R_SM + 2), BG_2);
    painter.rect_stroke(search, radius(R_SM + 2), line(mix(LINE_2, LINE_3, hover)), StrokeKind::Inside);
    icons::paint(
        &painter,
        Rect::from_center_size(Pos2::new(search.left() + 20.0, search.center().y), Vec2::splat(15.0)),
        Icon::Search,
        TEXT_3,
    );
    let kbd = widgets::galley(ui, "Ctrl K", caption(), TEXT_3, f32::INFINITY);
    let pill = Rect::from_min_size(
        Pos2::new(search.right() - kbd.size().x - 20.0, search.center().y - 10.0),
        Vec2::new(kbd.size().x + 12.0, 20.0),
    );
    painter.rect_stroke(pill, radius(R_XS), line(LINE_3), StrokeKind::Inside);
    painter.galley(pill.center() - kbd.size() / 2.0, kbd, TEXT_3);
    let hint = widgets::galley_line(
        ui,
        "Search instances, mods, settings…",
        small(),
        TEXT_3,
        pill.left() - search.left() - 46.0,
    );
    painter.galley(Pos2::new(search.left() + 36.0, search.center().y - hint.size().y / 2.0), hint, TEXT_3);
    if r.on_hover_cursor(egui::CursorIcon::Text).clicked() {
        app.palette = Some(crate::ui::palette::Palette::new(app.now()));
    }
}

/* ----------------------------------------------------------------- dock */

fn dock_column(app: &mut App, ui: &mut Ui, rect: Rect) {
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, BG_0);
    painter.line_segment([rect.right_top(), rect.right_bottom()], line(LINE_1));
    let g = widgets::overline_galley(ui, "Pinned", TEXT_4);
    painter.galley(Pos2::new(rect.center().x - g.size().x / 2.0, rect.top() + 16.0), g, TEXT_4);
    let mut y = rect.top() + 40.0;
    let pins = app.state.pins.clone();
    for id in pins {
        let Some(instance) = app.state.instance(id).cloned() else { continue };
        let cell = Rect::from_center_size(Pos2::new(rect.center().x, y + 24.0), Vec2::splat(48.0));
        let response = ui.interact(cell, Id::new(("dock", id)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        let selected = app.state.selected == Some(id);
        let draw = cell.expand(hover * 1.5);
        crate::ui::paint_instance_thumb(app, ui, draw, &instance, R_MD);
        if selected {
            painter.rect_stroke(draw.expand(3.0), radius(R_MD + 3), Stroke::new(2.0_f32, ACCENT), StrokeKind::Outside);
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(rect.left(), cell.top() + 12.0), Vec2::new(3.0, 24.0)),
                radius(2),
                ACCENT,
            );
        } else {
            painter.rect_stroke(draw, radius(R_MD), line(LINE_2), StrokeKind::Inside);
        }
        if matches!(app.session(id), Some(Session::Running { .. })) {
            painter.circle_filled(cell.right_bottom() - Vec2::splat(2.0), 5.0, SUCCESS);
            painter.circle_stroke(cell.right_bottom() - Vec2::splat(2.0), 5.0, Stroke::new(2.0_f32, BG_0));
        }
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!(
            "{}  ·  {}",
            instance.name,
            instance.subtitle()
        ));
        if response.clicked() {
            app.select(id);
            app.go(Page::Instance(id));
        }
        if response.double_clicked() {
            services::play(app, id, Join::None);
        }
        y += 60.0;
    }
    if !app.state.pins.is_empty() {
        painter.line_segment(
            [Pos2::new(rect.left() + 22.0, y + 4.0), Pos2::new(rect.right() - 22.0, y + 4.0)],
            line(LINE_2),
        );
        y += 16.0;
    }
    let add = Rect::from_center_size(Pos2::new(rect.center().x, y + 24.0), Vec2::splat(48.0));
    let response = ui.interact(add, Id::new("dock-add"), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    dashed_rect(&painter, add, mix(LINE_3, alpha(ACCENT, 0.7), hover));
    icons::paint(
        &painter,
        Rect::from_center_size(add.center(), Vec2::splat(18.0)),
        Icon::Plus,
        mix(TEXT_3, TEXT_1, hover),
    );
    if response.on_hover_text("New instance").clicked() {
        app.open_modal(Modal::new_instance(app));
    }
    if let Some(studio) = app.textures.bundled(STUDIO_MARK_SM) {
        let r = Rect::from_center_size(Pos2::new(rect.center().x, rect.bottom() - 36.0), Vec2::splat(30.0));
        let response = ui.interact(r, Id::new("dock-studio"), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        egui::Image::new((studio.id(), r.size())).tint(alpha(Color32::WHITE, 0.75 + 0.25 * hover)).paint_at(ui, r);
        if response.on_hover_text(STUDIO).clicked() {
            app.go(Page::Settings(SettingsSection::About));
        }
    }
}

pub fn dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let r = rect.shrink(0.5);
    let dash = 5.0;
    let gap = 4.0;
    let mut segments = Vec::new();
    for (a, b) in [
        (r.left_top(), r.right_top()),
        (r.right_top(), r.right_bottom()),
        (r.right_bottom(), r.left_bottom()),
        (r.left_bottom(), r.left_top()),
    ] {
        let len = (b - a).length();
        let dir = (b - a) / len;
        let mut t = 6.0;
        while t < len - 6.0 {
            let end = (t + dash).min(len - 6.0);
            segments.push([a + dir * t, a + dir * end]);
            t += dash + gap;
        }
    }
    for s in segments {
        painter.line_segment(s, Stroke::new(1.2_f32, color));
    }
}

/* ------------------------------------------------------------- play bar */

/// What the big button shows for an instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayState {
    Play,
    Install,
    Launching(Option<f32>),
    Running,
    Failed,
    None,
}

pub fn play_state(app: &App, id: Option<u64>) -> PlayState {
    let Some(id) = id else { return PlayState::None };
    match app.session(id) {
        Some(Session::Preparing { job, .. }) => PlayState::Launching(job.progress.fraction()),
        Some(Session::Running { .. }) => PlayState::Running,
        Some(Session::Failed { .. }) => PlayState::Failed,
        None => match app.state.instance(id) {
            Some(i) if i.installed_profile.is_some() => PlayState::Play,
            Some(_) => PlayState::Install,
            None => PlayState::None,
        },
    }
}

/// The big PLAY button with its states. Used in the play bar and on the instance hero.
pub fn play_button(app: &mut App, ui: &mut Ui, rect: Rect, id: Option<u64>, key: &str) {
    let state = play_state(app, id);
    let response = ui.interact(rect, Id::new(("play-btn", key)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    let painter = ui.painter().clone();
    let time = ui.input(|i| i.time);
    let r = radius(R_MD);
    let (label, icon, top, bottom, glow) = match state {
        PlayState::Play => ("PLAY", Icon::Play, GRAD_TOP, GRAD_BOTTOM, ACCENT),
        PlayState::Install => ("INSTALL", Icon::Download, GRAD_TOP, GRAD_BOTTOM, ACCENT),
        PlayState::Launching(_) => {
            ("LAUNCHING", Icon::Play, mix(GRAD_TOP, BG_4, 0.55), mix(GRAD_BOTTOM, BG_4, 0.55), ACCENT)
        }
        PlayState::Running if hover > 0.5 => {
            ("STOP", Icon::Stop, Color32::from_rgb(0x3a, 0x3f, 0x49), Color32::from_rgb(0x2a, 0x2e, 0x36), DANGER)
        }
        PlayState::Running => {
            ("RUNNING", Icon::Play, Color32::from_rgb(0x2c, 0xb8, 0x72), Color32::from_rgb(0x1f, 0x8f, 0x57), SUCCESS)
        }
        PlayState::Failed => {
            ("FIX IT", Icon::Wrench, Color32::from_rgb(0xf6, 0xb4, 0x45), Color32::from_rgb(0xd8, 0x8f, 0x1f), WARNING)
        }
        PlayState::None => ("NEW", Icon::Plus, BG_4, BG_3, ACCENT),
    };
    painter.add(
        egui::epaint::Shadow { offset: [0, 10], blur: 34, spread: 0, color: alpha(glow, 0.22 + 0.2 * hover) }
            .as_shape(rect, r),
    );
    widgets::gradient_rect(&painter, rect, r, mix(top, Color32::WHITE, 0.08 * hover), bottom);
    painter.rect_stroke(rect, r, line(alpha(Color32::WHITE, 0.12)), StrokeKind::Inside);
    // sheen sweep on hover
    if hover > 0.05 && matches!(state, PlayState::Play | PlayState::Install) {
        let phase = ((time * 0.9) % 1.4) as f32 / 1.4;
        let x = rect.left() - 60.0 + (rect.width() + 120.0) * phase;
        let sheen = Rect::from_min_max(
            Pos2::new(x.max(rect.left()), rect.top()),
            Pos2::new((x + 40.0).min(rect.right()), rect.bottom()),
        );
        if sheen.width() > 1.0 {
            painter.rect_filled(sheen, radius(2), alpha(Color32::WHITE, 0.10 * hover));
        }
        ui.ctx().request_repaint();
    }
    let font = if rect.height() >= 52.0 { button_lg() } else { semibold(15.0) };
    let g = widgets::galley_spaced(ui, label, font, Color32::WHITE, f32::INFINITY, 2.2);
    let content = 18.0 + 10.0 + g.size().x;
    let x = rect.center().x - content / 2.0;
    if matches!(state, PlayState::Launching(_)) {
        widgets::spinner(
            &painter,
            Rect::from_center_size(Pos2::new(x + 9.0, rect.center().y), Vec2::splat(18.0)),
            Color32::WHITE,
            time,
        );
        ui.ctx().request_repaint();
    } else {
        icons::paint(
            &painter,
            Rect::from_center_size(Pos2::new(x + 9.0, rect.center().y), Vec2::splat(17.0)),
            icon,
            Color32::WHITE,
        );
    }
    painter.galley(Pos2::new(x + 28.0, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
    if let PlayState::Launching(fraction) = state {
        let bar = Rect::from_min_max(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 5.0),
            Pos2::new(rect.right() - 10.0, rect.bottom() - 3.0),
        );
        widgets::progress(&painter, bar, fraction, Color32::WHITE, time);
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        match (state, id) {
            (PlayState::None, _) => app.open_modal(Modal::new_instance(app)),
            (PlayState::Running, Some(id)) => services::stop(app, id),
            (PlayState::Launching(_), Some(id)) => services::stop(app, id),
            (PlayState::Failed, Some(id)) => {
                let major = match app.session(id) {
                    Some(Session::Failed { java_major, .. }) => *java_major,
                    _ => None,
                };
                app.services.sessions.remove(&id);
                match major {
                    Some(major) => app.open_modal(Modal::JavaMissing { instance: id, major }),
                    None => services::play(app, id, Join::None),
                }
            }
            (_, Some(id)) => services::play(app, id, Join::None),
            _ => {}
        }
    }
}

fn play_bar(app: &mut App, ui: &mut Ui, rect: Rect) {
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, GLASS_STRONG);
    let selected = app.selected_id();
    let state = play_state(app, selected);
    let hair = match state {
        PlayState::Launching(_) => alpha(ACCENT, 0.7),
        PlayState::Running => alpha(SUCCESS, 0.6),
        PlayState::Failed => alpha(WARNING, 0.6),
        _ => LINE_2,
    };
    painter.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, hair));
    // the bar sits on the page grid: its edges line up with the page content
    let pad = PAGE_PAD;
    let button_w = if rect.width() < 1100.0 { 204.0 } else { 232.0 };
    let button = Rect::from_min_size(
        Pos2::new(rect.right() - pad - button_w, rect.center().y - 29.0),
        Vec2::new(button_w, 58.0),
    );

    let Some(id) = selected else {
        let g = widgets::galley(ui, "No instance yet", title(), TEXT_1, f32::INFINITY);
        painter.galley(Pos2::new(rect.left() + pad, rect.center().y - 18.0), g, TEXT_1);
        let g = widgets::galley(ui, "Create one to start playing.", small(), TEXT_3, f32::INFINITY);
        painter.galley(Pos2::new(rect.left() + pad, rect.center().y + 2.0), g, TEXT_3);
        play_button(app, ui, button, None, "bar");
        return;
    };
    let Some(instance) = app.state.instance(id).cloned() else { return };

    // selected instance + switcher
    let thumb = Rect::from_min_size(Pos2::new(rect.left() + pad, rect.center().y - 24.0), Vec2::new(76.0, 48.0));
    crate::ui::paint_instance_thumb(app, ui, thumb, &instance, R_SM + 2);
    painter.rect_stroke(thumb, radius(R_SM + 2), line(LINE_2), StrokeKind::Inside);
    let tx = thumb.right() + 14.0;
    let g = widgets::overline_galley(ui, "Selected instance", TEXT_3);
    painter.galley(Pos2::new(tx, rect.center().y - 25.0), g, TEXT_3);
    let g = widgets::galley_line(ui, &instance.name, semibold(16.5), TEXT_1, 190.0);
    painter.galley(Pos2::new(tx, rect.center().y - 10.0), g, TEXT_1);
    let sub_y = rect.center().y + 12.0;
    let g = widgets::galley(ui, &format!("{} ·", instance.game_version), small(), TEXT_3, f32::INFINITY);
    let w = g.size().x;
    painter.galley(Pos2::new(tx, sub_y), g, TEXT_3);
    painter.circle_filled(Pos2::new(tx + w + 8.0, sub_y + 8.0), 3.0, loader_color(instance.loader));
    let rest = crate::ui::instance_line(app, &instance);
    let rest = rest.split(" · ").skip(1).collect::<Vec<_>>().join(" · ");
    let g = widgets::galley_line(ui, &rest, small(), TEXT_3, 150.0);
    painter.galley(Pos2::new(tx + w + 15.0, sub_y), g, TEXT_3);
    let switcher = Rect::from_center_size(Pos2::new(tx + 228.0, rect.center().y), Vec2::splat(30.0));
    let r = ui.interact(switcher, Id::new("bar-switcher"), Sense::click());
    let r = widgets::icon_button_at(
        ui,
        switcher,
        r,
        Icon::ChevronUp,
        "Switch instance",
        app.popover == Some(Popover::Switcher),
    );
    if r.clicked() {
        app.popover = if app.popover == Some(Popover::Switcher) { None } else { Some(Popover::Switcher) };
    }
    let name_click = ui.interact(
        Rect::from_min_max(thumb.min, Pos2::new(switcher.left() - 4.0, thumb.bottom())),
        Id::new("bar-open"),
        Sense::click(),
    );
    if name_click.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.go(Page::Instance(id));
    }

    // status in the middle
    let mx = switcher.right() + 32.0;
    let middle_right = button.left() - 112.0;
    match app.session(id) {
        Some(Session::Preparing { job, .. }) => {
            let stage = job.progress.stage();
            let detail = job.progress.detail();
            let fraction = job.progress.fraction();
            let stage = if stage.is_empty() { "Getting ready".to_string() } else { stage };
            let g = widgets::galley_line(ui, &stage, semibold(14.0), TEXT_1, middle_right - mx - 60.0);
            painter.galley(Pos2::new(mx, rect.center().y - 22.0), g, TEXT_1);
            if let Some(f) = fraction {
                let g = widgets::galley(ui, &format!("{:.0}%", f * 100.0), semibold(13.0), TEXT_2, f32::INFINITY);
                painter.galley(Pos2::new(middle_right - g.size().x, rect.center().y - 21.0), g, TEXT_2);
            }
            let bar =
                Rect::from_min_max(Pos2::new(mx, rect.center().y), Pos2::new(middle_right, rect.center().y + 4.0));
            widgets::progress(&painter, bar, fraction, ACCENT, ui.input(|i| i.time));
            let info = if !detail.is_empty() {
                detail
            } else if job.progress.total() > 1_000_000 {
                format!(
                    "{} of {}",
                    widgets::bytes_label(job.progress.done()),
                    widgets::bytes_label(job.progress.total())
                )
            } else {
                String::new()
            };
            if !info.is_empty() {
                let g = widgets::galley_line(ui, &info, caption(), TEXT_3, middle_right - mx);
                painter.galley(Pos2::new(mx, rect.center().y + 12.0), g, TEXT_3);
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        Some(Session::Running { started, .. }) => {
            let secs = (rus_core::now() - started).max(0) as u64;
            painter.circle_filled(Pos2::new(mx + 5.0, rect.center().y - 10.0), 4.5, SUCCESS);
            let pulse = ((ui.input(|i| i.time) * 2.0).sin() as f32 + 1.0) / 2.0;
            painter.circle_stroke(
                Pos2::new(mx + 5.0, rect.center().y - 10.0),
                4.5 + 4.0 * pulse,
                Stroke::new(1.0_f32, alpha(SUCCESS, 0.5 * (1.0 - pulse))),
            );
            let g = widgets::galley(
                ui,
                &format!("Playing  ·  {}", widgets::clock(secs)),
                semibold(14.0),
                TEXT_1,
                f32::INFINITY,
            );
            painter.galley(Pos2::new(mx + 18.0, rect.center().y - 19.0), g, TEXT_1);
            let player = crate::accounts::active(app);
            let note = match player.kind {
                _ if instance.loader == Loader::Horizon => "Signed in with Horizon's own launcher.".to_string(),
                rus_core::accounts::AccountKind::ElyBy => {
                    format!("Playing as {} with Ely.by: skins and Ely.by servers work.", player.name)
                }
                kind => format!(
                    "Playing as {} ({}). The launcher keeps your skin service running.",
                    player.name,
                    kind.label()
                ),
            };
            let g = widgets::galley_line(ui, &note, caption(), TEXT_3, middle_right - mx);
            painter.galley(Pos2::new(mx, rect.center().y + 6.0), g, TEXT_3);
        }
        Some(Session::Failed { message, .. }) => {
            icons::paint(
                &painter,
                Rect::from_center_size(Pos2::new(mx + 8.0, rect.center().y - 10.0), Vec2::splat(16.0)),
                Icon::Warning,
                WARNING,
            );
            let g = widgets::galley(ui, "Launch failed", semibold(14.0), WARNING, f32::INFINITY);
            painter.galley(Pos2::new(mx + 24.0, rect.center().y - 19.0), g, WARNING);
            let g = widgets::galley_line(ui, message, caption(), TEXT_2, middle_right - mx);
            painter.galley(Pos2::new(mx, rect.center().y + 6.0), g, TEXT_2);
        }
        None => {
            let (dot, label) = if instance.installed_profile.is_some() {
                (SUCCESS, "Ready to play")
            } else if instance.loader == Loader::Horizon {
                (HORIZON, "Installs Horizon on first play")
            } else {
                (WARNING, "Downloads on first play")
            };
            painter.circle_filled(Pos2::new(mx + 5.0, rect.center().y), 4.5, dot);
            let g = widgets::galley_line(ui, label, body_m(), TEXT_1, (middle_right - mx - 18.0).max(40.0));
            let gs = g.size();
            painter.galley(Pos2::new(mx + 18.0, rect.center().y - gs.y / 2.0), g, TEXT_1);
            let mut x = mx + 18.0 + gs.x + 26.0;
            let memory = instance.memory_mb.unwrap_or(app.state.settings.memory_mb);
            let player = crate::accounts::active(app);
            let who = if instance.loader == Loader::Horizon {
                "Horizon account".to_string()
            } else {
                format!("{} · {}", player.name, player.status())
            };
            let items = [
                (Icon::User, who),
                (Icon::Gauge, format!("{} GB memory", (memory as f32 / 1024.0 * 10.0).round() / 10.0)),
                (Icon::Clock, widgets::ago(instance.last_played)),
            ];
            for (icon, text) in items {
                let g = widgets::galley(ui, &text, small(), TEXT_3, f32::INFINITY);
                let gs = g.size();
                if x + 20.0 + gs.x > middle_right {
                    break;
                }
                icons::paint(
                    &painter,
                    Rect::from_center_size(Pos2::new(x + 7.0, rect.center().y), Vec2::splat(14.0)),
                    icon,
                    TEXT_3,
                );
                painter.galley(Pos2::new(x + 20.0, rect.center().y - gs.y / 2.0), g, TEXT_3);
                x += 20.0 + gs.x + 22.0;
            }
        }
    }

    // folder + settings + play
    let folder = Rect::from_center_size(
        Pos2::new(button.left() - 24.0 - ICON_BTN - ICON_GAP - ICON_BTN / 2.0, rect.center().y),
        Vec2::splat(ICON_BTN),
    );
    let r = ui.interact(folder, Id::new("bar-folder"), Sense::click());
    if widgets::icon_button_at(ui, folder, r, Icon::Folder, "Open the instance folder", false).clicked() {
        let path = instance.path(&app.root);
        let _ = std::fs::create_dir_all(&path);
        let _ = rus_core::paths::open(&path.to_string_lossy());
    }
    let sliders = Rect::from_center_size(
        Pos2::new(button.left() - 24.0 - ICON_BTN / 2.0, rect.center().y),
        Vec2::splat(ICON_BTN),
    );
    let r = ui.interact(sliders, Id::new("bar-edit"), Sense::click());
    if widgets::icon_button_at(ui, sliders, r, Icon::Sliders, "Instance settings", false).clicked() {
        app.open_modal(Modal::edit(app, id));
    }
    if matches!(app.session(id), Some(Session::Preparing { .. })) {
        let cancel =
            Rect::from_center_size(Pos2::new(folder.left() - 8.0 - 35.0, rect.center().y), Vec2::new(70.0, 30.0));
        if Button::ghost("Cancel").size(Size::Sm).show_at(ui, cancel, Id::new("bar-cancel")).clicked() {
            services::stop(app, id);
        }
    }
    play_button(app, ui, button, Some(id), "bar");
}

/* ------------------------------------------------------------- popovers */

/// Remembers the button a popover belongs to, and toggles it.
pub fn toggle(app: &mut App, which: Popover, anchor: Rect) {
    if app.popover == Some(which) {
        app.popover = None;
    } else {
        app.popover = Some(which);
        app.popover_anchor = anchor;
    }
}

/// A popover under its button; a press anywhere else closes it.
pub fn anchored(
    app: &mut App,
    ctx: &Context,
    which: Popover,
    align_right: bool,
    width: f32,
    add: impl FnOnce(&mut App, &mut Ui),
) {
    if app.popover != Some(which) {
        return;
    }
    let anchor = app.popover_anchor;
    let (pos, pivot) = if align_right {
        (anchor.right_bottom() + Vec2::new(0.0, 6.0), Align2::RIGHT_TOP)
    } else {
        (anchor.left_bottom() + Vec2::new(0.0, 6.0), Align2::LEFT_TOP)
    };
    let area = egui::Area::new(Id::new(("anchored", format!("{which:?}"))))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            widgets::popup_frame().show(ui, |ui| {
                ui.set_width(width);
                add(app, ui);
            });
        });
    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p));
    if outside && app.popover == Some(which) {
        app.popover = None;
    }
}

fn popovers(app: &mut App, ctx: &Context) {
    let Some(which) = app.popover else { return };
    let screen = ctx.screen_rect();
    let (pos, pivot, width) = match which {
        Popover::Notifications => (Pos2::new(screen.right() - 330.0, TOPBAR_H + 6.0), Align2::RIGHT_TOP, 380.0),
        Popover::Profile => (Pos2::new(screen.right() - 100.0, TOPBAR_H + 6.0), Align2::RIGHT_TOP, 330.0),
        Popover::Switcher => (Pos2::new(DOCK_W + 24.0, screen.bottom() - PLAYBAR_H - 8.0), Align2::LEFT_BOTTOM, 340.0),
        _ => return,
    };
    let area = egui::Area::new(Id::new(("popover", format!("{which:?}"))))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            widgets::popup_frame().show(ui, |ui| {
                ui.set_width(width);
                match which {
                    Popover::Notifications => notifications(app, ui),
                    Popover::Profile => profile(app, ui),
                    Popover::Switcher => switcher(app, ui),
                    _ => {}
                }
            });
        });
    let clicked_outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !area.response.rect.contains(p));
    if clicked_outside && app.popover == Some(which) {
        // the button that opened it toggles it itself
        let on_trigger = ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| p.y < TOPBAR_H || p.y > screen.bottom() - PLAYBAR_H);
        if !on_trigger {
            app.popover = None;
        }
    }
}

fn notifications(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        widgets::para(ui, "Notifications", title(), TEXT_1);
    });
    ui.add_space(6.0);
    if app.notifications.is_empty() {
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            widgets::para(ui, "You are all caught up.", small(), TEXT_3);
        });
        ui.add_space(18.0);
        return;
    }
    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        let list = app.notifications.clone();
        for n in list {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            let top = rect.top();
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                icons::paint(ui.painter(), r, n.tone.icon(), n.tone.color());
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 8.0);
                    widgets::para(ui, &n.title, semibold(13.5), TEXT_1);
                    if !n.text.is_empty() {
                        widgets::para(ui, &n.text, small(), TEXT_2);
                    }
                    widgets::para(ui, &widgets::ago(Some(n.at)).replace("Never played", ""), caption(), TEXT_4);
                });
            });
            ui.add_space(6.0);
            let _ = top;
            widgets::menu_separator(ui);
        }
    });
    if widgets::menu_row(ui, Some(Icon::Close), "Clear all", false, false).clicked() {
        app.notifications.clear();
        app.popover = None;
    }
}

/// The second line under an account's name, and the colour of its dot.
pub fn account_line(app: &App, account: &rus_core::accounts::Account) -> (String, Color32) {
    use rus_core::accounts::AccountKind;
    let skin = app.services.skin.as_ref();
    match account.kind {
        AccountKind::ElyBy if account.needs_sign_in => ("Ely.by · sign in again".into(), WARNING),
        AccountKind::ElyBy if app.services.accounts.checking() => ("Ely.by · checking…".into(), TEXT_4),
        AccountKind::ElyBy => ("Ely.by · signed in".into(), SUCCESS),
        AccountKind::TLauncher => match skin {
            Some(_) => ("TLauncher · skin".into(), if app.services.skin_server.is_some() { SUCCESS } else { TEXT_4 }),
            None => ("TLauncher · no skin".into(), TEXT_4),
        },
        AccountKind::Offline => match skin {
            Some(skin) => (
                format!("Offline · {} skin", skin.model),
                if app.services.skin_server.is_some() { SUCCESS } else { TEXT_4 },
            ),
            None => ("Offline · no skin".into(), TEXT_4),
        },
    }
}

/// A small badge with the account kind, for lists.
pub fn kind_badge(ui: &Ui, pos: Pos2, kind: rus_core::accounts::AccountKind) -> f32 {
    let color = account_color(kind);
    let g = widgets::galley(ui, kind.label(), semibold(11.0), color, f32::INFINITY);
    let rect = Rect::from_min_size(pos, Vec2::new(g.size().x + 14.0, 18.0));
    ui.painter().rect_filled(rect, radius(R_PILL), alpha(color, 0.14));
    ui.painter().rect_stroke(rect, radius(R_PILL), line(alpha(color, 0.35)), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
    rect.width()
}

fn profile(app: &mut App, ui: &mut Ui) {
    let active = crate::accounts::active(app);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
        crate::ui::paint_face(app, ui, r);
        ui.vertical(|ui| {
            widgets::para(ui, &active.name, title(), TEXT_1);
            let (line, color) = account_line(app, &active);
            widgets::para(ui, &line, caption(), if color == TEXT_4 { TEXT_3 } else { color });
        });
    });
    ui.add_space(8.0);
    widgets::menu_separator(ui);
    widgets::overline_label(ui, "  Accounts");
    ui.add_space(2.0);
    let list = app.state.accounts.list.clone();
    egui::ScrollArea::vertical().id_salt("profile-accounts").max_height(260.0).show(ui, |ui| {
        for account in list {
            let on = account.id == active.id;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
            ui.painter().rect_filled(rect, radius(R_SM + 2), alpha(BG_5, hover.max(if on { 0.55 } else { 0.0 })));
            let face = Rect::from_min_size(rect.min + Vec2::new(8.0, 9.0), Vec2::splat(32.0));
            crate::ui::paint_avatar(app, ui, face, &account);
            let g = widgets::galley_line(ui, &account.name, semibold(14.0), TEXT_1, rect.width() - 120.0);
            ui.painter().galley(Pos2::new(face.right() + 12.0, rect.top() + 7.0), g, TEXT_1);
            let w = kind_badge(ui, Pos2::new(face.right() + 12.0, rect.top() + 26.0), account.kind);
            if account.needs_sign_in {
                let g = widgets::galley(ui, "Sign in again", caption(), WARNING, f32::INFINITY);
                ui.painter().galley(Pos2::new(face.right() + 20.0 + w, rect.top() + 27.0), g, WARNING);
            }
            let mark = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), Vec2::splat(15.0));
            if on {
                icons::paint(ui.painter(), mark, Icon::Check, ACCENT);
            } else if account.needs_sign_in {
                icons::paint(ui.painter(), mark, Icon::Warning, WARNING);
            }
            let tip = if on { "Playing as this account".to_string() } else { format!("Play as {}", account.name) };
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                app.popover = None;
                crate::accounts::switch(app, &account.id);
            }
        }
    });
    if widgets::menu_row(ui, Some(Icon::Plus), "Add account", false, false).clicked() {
        app.popover = None;
        app.open_modal(Modal::AddAccount(crate::ui::modals::AddAccountState::new(
            rus_core::accounts::AccountKind::ElyBy,
        )));
    }
    if widgets::menu_row(ui, Some(Icon::User), "Manage accounts", false, false).clicked() {
        app.go(Page::Settings(SettingsSection::Accounts));
        app.popover = None;
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, Some(Icon::Image), "Skin", false, false).clicked() {
        app.go(Page::Settings(SettingsSection::Skin));
        app.popover = None;
    }
    if widgets::menu_row(ui, Some(Icon::Sun), "Horizon account", false, false).clicked() {
        app.go(Page::Settings(SettingsSection::Horizon));
        app.popover = None;
    }
    if widgets::menu_row(ui, Some(Icon::Gear), "Settings", false, false).clicked() {
        app.go(Page::Settings(SettingsSection::Game));
        app.popover = None;
    }
}

fn switcher(app: &mut App, ui: &mut Ui) {
    widgets::overline_label(ui, "  Switch instance");
    ui.add_space(4.0);
    let list = app.state.instances.clone();
    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
        for instance in list {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
            let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
            let selected = app.state.selected == Some(instance.id);
            ui.painter().rect_filled(rect, radius(R_SM + 2), alpha(BG_5, hover.max(if selected { 0.6 } else { 0.0 })));
            let thumb = Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::new(64.0, 40.0));
            crate::ui::paint_instance_thumb(app, ui, thumb, &instance, R_SM);
            let g = widgets::galley_line(ui, &instance.name, semibold(14.0), TEXT_1, rect.width() - 120.0);
            ui.painter().galley(Pos2::new(thumb.right() + 12.0, rect.top() + 8.0), g, TEXT_1);
            let g = widgets::galley(ui, &instance.subtitle(), caption(), TEXT_3, f32::INFINITY);
            ui.painter().galley(Pos2::new(thumb.right() + 12.0, rect.top() + 28.0), g, TEXT_3);
            if selected {
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), Vec2::splat(14.0)),
                    Icon::Check,
                    ACCENT,
                );
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.select(instance.id);
                app.popover = None;
            }
        }
    });
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, Some(Icon::Plus), "New instance", false, false).clicked() {
        app.popover = None;
        let modal = Modal::new_instance(app);
        app.open_modal(modal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_logo_timing() {
        let (logo, _, ink) = Splash::at(0.0, None);
        assert_eq!((logo, ink), (0.0, 1.0));
        let (logo, scale, ink) = Splash::at(0.9, None);
        assert!(logo > 0.99 && (scale - 1.0).abs() < 1e-3 && ink == 1.0);
        // the logo is gone before the ink lifts
        assert_eq!(Splash::at(REVEAL_AT, None).0, 0.0);
        let total = REVEAL_AT + REVEAL;
        assert!((1.5..=2.0).contains(&total), "about 1.5-2 s in all");
        assert_eq!(Splash::at(total, None).2, 0.0);
        // a skip at 0.5 s finishes within about a third of a second
        assert_eq!(Splash::at(0.5 + SKIP * 1.4, Some(0.5)).2, 0.0);
        assert!(Splash::at(0.5 + SKIP, Some(0.5)).0 == 0.0);
    }
}
