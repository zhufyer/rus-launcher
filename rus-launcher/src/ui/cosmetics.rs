//! Settings > Cosmetics: what other Rus Launcher players see on you, picked
//! from the Rus pack embedded in the launcher (see rus-core/src/cosmetics.rs).
//! The skins, capes and cards shown here are read out of the pack, so a
//! rebuilt pack shows its new pictures without code changes.

use std::sync::OnceLock;

use egui::{Color32, Id, Pos2, Rect, Sense, StrokeKind, TextureHandle, Ui, Vec2};
use rus_core::cosmetics::{self, Catalog, Choice};
use rus_core::share::{self, Look, Part};

use crate::app::App;
use crate::icons::Icon;
use crate::theme::*;
use crate::widgets::{self, Button, Field, Tone};

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(cosmetics::catalog)
}

/// One of the three views of a pack skin: "face", "front" or "back".
fn skin_view(app: &mut App, id: u8, view: &str) -> Option<TextureHandle> {
    let key = format!("cos:skin:{id}:{view}");
    if let Some(t) = app.textures.get(&key) {
        return Some(t);
    }
    let item = catalog().skins.iter().find(|s| s.id == id)?;
    let views = crate::textures::skin_views(&item.png, cosmetics::slim(id))?;
    let ctx = app.ctx.clone();
    for (name, image) in [("face", views.face), ("front", views.front), ("back", views.back)] {
        let _ = app.textures.put(&ctx, &format!("cos:skin:{id}:{name}"), image, true);
    }
    app.textures.get(&key)
}

fn cape_view(app: &mut App, id: u8) -> Option<TextureHandle> {
    let key = format!("cos:cape:{id}");
    if let Some(t) = app.textures.get(&key) {
        return Some(t);
    }
    let item = catalog().capes.iter().find(|s| s.id == id)?;
    let image = crate::textures::cape_outer(&item.png)?;
    let ctx = app.ctx.clone();
    Some(app.textures.put(&ctx, &key, image, true))
}

fn card_view(app: &mut App, id: u8) -> Option<TextureHandle> {
    let key = format!("cos:card:{id}");
    if let Some(t) = app.textures.get(&key) {
        return Some(t);
    }
    let item = catalog().cards.iter().find(|s| s.id == id)?;
    let image = crate::textures::decode(&item.png, 600)?;
    let ctx = app.ctx.clone();
    Some(app.textures.put(&ctx, &key, image, false))
}

fn frame_color(id: u8) -> Color32 {
    let [r, g, b] = cosmetics::COLORS.get(id as usize).map(|c| c.1).unwrap_or(cosmetics::COLORS[0].1);
    Color32::from_rgb(r, g, b)
}

fn card_name(id: u8) -> String {
    cosmetics::CARDS.get(id as usize).map(|s| s.to_string()).unwrap_or_else(|| format!("Card {id}"))
}

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::para(ui, "Cosmetics", h2(), TEXT_1);
    ui.add_space(4.0);
    widgets::para(
        ui,
        "Other Rus Launcher players on the same server see your pick; works on any server, no mods.",
        body(),
        TEXT_2,
    );
    ui.add_space(24.0);

    let mut choice = app.state.settings.cosmetics;
    let before = choice;
    preview(app, ui, &mut choice);
    ui.add_space(24.0);

    let dim = if choice.enabled { 1.0 } else { 0.45 };
    let ids: Vec<u8> = catalog().skins.iter().map(|s| s.id).collect();
    section(ui, "Skin", "Worn instead of your own skin when another Rus player sees you. None keeps yours.");
    if let Some(id) = tile_grid(ui, "cos-skin", Vec2::new(104.0, 112.0), &ids, choice.skin, |ui, rect, id| {
        match id.and_then(|id| skin_view(app, id, "front")) {
            Some(t) => {
                let body = Rect::from_center_size(rect.center() - Vec2::new(0.0, 8.0), Vec2::new(36.0, 72.0));
                egui::Image::new((t.id(), body.size())).tint(alpha(Color32::WHITE, dim)).paint_at(ui, body);
                let id = id.unwrap_or(0);
                let name = cosmetics::skin_name(id).map_or_else(|| format!("#{id}"), str::to_string);
                label_under(ui, rect, &if cosmetics::slim(id) { format!("{name} · slim") } else { name });
            }
            None => none_tile(ui, rect, "Your own"),
        }
    }) {
        choice.skin = id;
    }

    let ids: Vec<u8> = catalog().capes.iter().map(|s| s.id).collect();
    section(ui, "Cape", "A cape from the Rus pack, in HD.");
    if let Some(id) = tile_grid(ui, "cos-cape", Vec2::new(104.0, 112.0), &ids, choice.cape, |ui, rect, id| {
        match id.and_then(|id| cape_view(app, id)) {
            Some(t) => {
                let cape = Rect::from_center_size(rect.center() - Vec2::new(0.0, 8.0), Vec2::new(45.0, 72.0));
                egui::Image::new((t.id(), cape.size())).tint(alpha(Color32::WHITE, dim)).paint_at(ui, cape);
                let id = id.unwrap_or(0);
                label_under(ui, rect, &cosmetics::cape_name(id).map_or_else(|| format!("#{id}"), str::to_string));
            }
            None => none_tile(ui, rect, "No cape"),
        }
    }) {
        choice.cape = id;
    }

    // card 0 is a real style (crystal), so there is no "none" tile here
    let ids: Vec<u8> = catalog().cards.iter().map(|s| s.id).collect();
    section(ui, "Card", "The card behind your name in the tab list and above your head.");
    let cw = ((ui.available_width() - 4.0 * 12.0) / 5.0).clamp(120.0, 170.0);
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(12.0);
        for &id in &ids {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(cw, cw / 2.0 + 26.0), Sense::click());
            let on = choice.card == id;
            let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
            let art = Rect::from_min_size(rect.min, Vec2::new(cw, cw / 2.0));
            match card_view(app, id) {
                Some(t) => {
                    egui::Image::new((t.id(), art.size()))
                        .corner_radius(radius(R_SM))
                        .tint(alpha(Color32::WHITE, dim))
                        .paint_at(ui, art);
                }
                None => {
                    ui.painter().rect_filled(art, radius(R_SM), BG_3);
                }
            }
            let stroke = if on { egui::Stroke::new(2.0_f32, ACCENT) } else { line(mix(LINE_2, LINE_3, hover)) };
            ui.painter().rect_stroke(
                art.expand(if on { 3.0 } else { 0.0 }),
                radius(R_SM + 2),
                stroke,
                StrokeKind::Inside,
            );
            let color = if on { TEXT_1 } else { TEXT_3 };
            let g = widgets::galley(ui, &card_name(id), caption(), color, f32::INFINITY);
            ui.painter().galley(Pos2::new(art.left() + 2.0, art.bottom() + 8.0), g, color);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(id);
            }
        }
    });
    if let Some(id) = picked {
        choice.card = id;
    }
    ui.add_space(24.0);

    section(ui, "Frame colour", "The thin frame around your card.");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for (i, (name, _)) in cosmetics::COLORS.iter().enumerate() {
            let id = i as u8;
            let w = widgets::text_width(ui, name, caption()) + 44.0;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
            let on = choice.color == id;
            let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
            ui.painter().rect_filled(rect, radius(R_SM), mix(BG_3, BG_4, hover));
            ui.painter().rect_stroke(
                rect,
                radius(R_SM),
                if on { egui::Stroke::new(1.5_f32, ACCENT) } else { line(LINE_2) },
                StrokeKind::Inside,
            );
            let dot = Pos2::new(rect.left() + 18.0, rect.center().y);
            ui.painter().circle_filled(dot, 7.0, alpha(frame_color(id), dim));
            ui.painter().circle_stroke(dot, 7.0, line(alpha(Color32::BLACK, 0.4)));
            let color = if on { TEXT_1 } else { TEXT_2 };
            let g = widgets::galley(ui, name, caption(), color, f32::INFINITY);
            ui.painter().galley(Pos2::new(rect.left() + 32.0, rect.center().y - g.size().y / 2.0), g, color);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                choice.color = id;
            }
        }
    });
    ui.add_space(24.0);
    my_own(app, ui, choice.enabled);
    ui.add_space(24.0);
    widgets::para(
        ui,
        "How it works: a small Java agent rides next to the game and a client-only resource pack holds the pictures. Nothing is installed on the server and there is no server of ours. Your own pictures go peer to peer (BitTorrent DHT), and only while another Rus player is on the same server; in menus, in singleplayer and on servers without another Rus player nothing goes online. Players without Rus Launcher see the game as usual.",
        caption(),
        TEXT_3,
    );

    if choice != before {
        app.state.settings.cosmetics = choice;
        app.save_soon();
    }
}

fn section(ui: &mut Ui, title: &str, hint: &str) {
    widgets::para(ui, title, title_font(), TEXT_1);
    ui.add_space(2.0);
    widgets::para(ui, hint, small(), TEXT_3);
    ui.add_space(12.0);
}

fn title_font() -> egui::FontId {
    title()
}

/// A name under a tile; a long name ("Merchant · Crimson") keeps its last
/// parts ("Crimson") when the whole does not fit the tile.
fn label_under(ui: &Ui, rect: Rect, text: &str) {
    let fits = |t: &str| widgets::text_width(ui, t, caption()) <= rect.width() - 10.0;
    let mut text = text;
    while !fits(text) {
        match text.split_once(" · ") {
            Some((_, rest)) => text = rest,
            None => break,
        }
    }
    let g = widgets::galley(ui, text, caption(), TEXT_3, f32::INFINITY);
    ui.painter().galley(Pos2::new(rect.center().x - g.size().x / 2.0, rect.bottom() - 22.0), g, TEXT_3);
}

fn none_tile(ui: &Ui, rect: Rect, text: &str) {
    let c = rect.center() - Vec2::new(0.0, 8.0);
    ui.painter().circle_stroke(c, 16.0, line(LINE_3));
    ui.painter().line_segment([c + Vec2::new(-11.0, 11.0), c + Vec2::new(11.0, -11.0)], line(LINE_3));
    label_under(ui, rect, text);
}

/// A row of tiles, "none" (0) first; returns the id clicked.
fn tile_grid(
    ui: &mut Ui,
    salt: &str,
    size: Vec2,
    ids: &[u8],
    selected: u8,
    mut paint: impl FnMut(&mut Ui, Rect, Option<u8>),
) -> Option<u8> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(12.0);
        let all: Vec<Option<u8>> = std::iter::once(None).chain(ids.iter().copied().map(Some)).collect();
        for id in all {
            let value = id.unwrap_or(0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let response = ui.interact(rect, Id::new((salt, value)), Sense::click());
            let on = selected == value;
            let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
            ui.painter().rect_filled(rect, radius(R_SM), mix(BG_3, BG_4, hover));
            ui.painter().rect_stroke(
                rect,
                radius(R_SM),
                if on { egui::Stroke::new(1.5_f32, ACCENT) } else { line(LINE_2) },
                StrokeKind::Inside,
            );
            paint(ui, rect, id);
            if on {
                let tick = Rect::from_min_size(rect.right_top() + Vec2::new(-22.0, 6.0), Vec2::splat(16.0));
                ui.painter().circle_filled(tick.center(), 8.0, ACCENT);
                crate::icons::paint(ui.painter(), tick.shrink(4.0), Icon::Check, Color32::WHITE);
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(value);
            }
        }
    });
    ui.add_space(24.0);
    picked
}

/// The top card: the switch, the look in game, and a turnable preview.
fn preview(app: &mut App, ui: &mut Ui, choice: &mut Choice) {
    let width = ui.available_width();
    let (card, _) = ui.allocate_exact_size(Vec2::new(width, 344.0), Sense::hover());
    ui.painter().rect_filled(card, radius(R_MD), BG_2);
    ui.painter().rect_stroke(card, radius(R_MD), line(LINE_1), StrokeKind::Inside);

    // the player, wearing the pick
    let viewer = Rect::from_min_size(card.min, Vec2::new(240.0, card.height()));
    ui.painter().line_segment(
        [viewer.right_top() + Vec2::new(0.0, 1.0), viewer.right_bottom() - Vec2::new(0.0, 1.0)],
        line(LINE_1),
    );
    let back = app.settings_ui.cosmetics_back;
    let body = Rect::from_center_size(viewer.center() + Vec2::new(0.0, 4.0), Vec2::new(112.0, 224.0));
    let view = if back { "back" } else { "front" };
    let texture = if choice.skin != 0 {
        skin_view(app, choice.skin, view)
    } else {
        crate::ui::skin_texture(app, if back { "skin:back" } else { "skin:front" })
    };
    match texture {
        Some(t) => {
            egui::Image::new((t.id(), body.size())).paint_at(ui, body);
        }
        None => widgets::para_at(ui, body, "No skin yet", TEXT_3),
    }
    if back && choice.cape != 0 {
        if let Some(t) = cape_view(app, choice.cape) {
            let unit = body.width() / 16.0;
            let on_back =
                Rect::from_min_size(body.min + Vec2::new(3.0 * unit, 8.0 * unit), Vec2::new(10.0 * unit, 16.0 * unit));
            egui::Image::new((t.id(), on_back.size())).paint_at(ui, on_back);
        }
    }
    let turn = Rect::from_center_size(Pos2::new(viewer.right() - 28.0, viewer.top() + 28.0), Vec2::splat(32.0));
    let r = ui.interact(turn, Id::new("cos-turn"), Sense::click());
    ui.painter().rect_stroke(turn, radius(R_SM), line(LINE_2), StrokeKind::Inside);
    if widgets::icon_button_at(ui, turn, r, Icon::Refresh, "Turn around", false).clicked() {
        app.settings_ui.cosmetics_back = !back;
    }

    // right side: switch, then the card as others see it
    let side =
        Rect::from_min_max(Pos2::new(viewer.right() + 24.0, card.top() + 24.0), card.max - Vec2::new(24.0, 24.0));
    let mut s = ui.new_child(egui::UiBuilder::new().max_rect(side).layout(egui::Layout::top_down(egui::Align::Min)));
    s.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 60.0);
            widgets::para(ui, "Rus Cosmetics", title(), TEXT_1);
            let text = if choice.enabled {
                "On. Added to every game you start from Rus Launcher."
            } else {
                "Off. Your game starts without the agent and the pack."
            };
            widgets::para(ui, text, small(), TEXT_3);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::switch(ui, &mut choice.enabled, Id::new("cosmetics-on"));
        });
    });
    s.add_space(16.0);
    widgets::overline_label(&mut s, "Others see");
    s.add_space(4.0);
    let name = crate::accounts::active(app).name;
    let cw = s.available_width().min(360.0);
    let (art, _) = s.allocate_exact_size(Vec2::new(cw, cw / 2.0), Sense::hover());
    let dim = if choice.enabled { 1.0 } else { 0.4 };
    match card_view(app, choice.card) {
        Some(t) => {
            egui::Image::new((t.id(), art.size()))
                .corner_radius(radius(R_SM))
                .tint(alpha(Color32::WHITE, dim))
                .paint_at(ui, art);
        }
        None => {
            ui.painter().rect_filled(art, radius(R_SM), BG_3);
        }
    }
    ui.painter().rect_stroke(
        art,
        radius(R_SM),
        egui::Stroke::new(2.0_f32, alpha(frame_color(choice.color), dim)),
        StrokeKind::Inside,
    );
    // the R tile, the name, the head and the ping, laid out like the in-game card
    let unit = art.width() / 300.0;
    let tile = Rect::from_min_size(art.min + Vec2::new(14.0, 14.0) * unit, Vec2::splat(30.0 * unit));
    ui.painter().rect_filled(tile, radius(R_XS), alpha(BG_0, 0.75 * dim));
    if let Some(mark) = app.textures.bundled("brand/mark.png") {
        egui::Image::new((mark.id(), tile.size()))
            .tint(alpha(Color32::WHITE, dim))
            .paint_at(ui, tile.shrink(4.0 * unit));
    }
    let g = widgets::galley(ui, &name, semibold(18.0 * unit.max(0.8)), alpha(TEXT_1, dim), f32::INFINITY);
    ui.painter().galley(
        Pos2::new(tile.right() + 10.0 * unit, tile.center().y - g.size().y / 2.0),
        g,
        alpha(TEXT_1, dim),
    );
    let head =
        Rect::from_min_size(Pos2::new(art.left() + 16.0 * unit, art.bottom() - 74.0 * unit), Vec2::splat(56.0 * unit));
    let face =
        if choice.skin != 0 { skin_view(app, choice.skin, "face") } else { crate::ui::skin_texture(app, "skin:face") };
    match face {
        Some(t) => {
            egui::Image::new((t.id(), head.size()))
                .corner_radius(radius(R_SM))
                .tint(alpha(Color32::WHITE, dim))
                .paint_at(ui, head);
        }
        None => crate::ui::paint_default_face(ui, head),
    }
    let g = widgets::galley(ui, "Rus Launcher", caption(), alpha(TEXT_2, dim), f32::INFINITY);
    ui.painter().galley(Pos2::new(head.right() + 10.0 * unit, head.top() + 6.0 * unit), g, alpha(TEXT_2, dim));
    let pill =
        Rect::from_min_size(Pos2::new(head.right() + 10.0 * unit, head.bottom() - 22.0 * unit), Vec2::new(54.0, 20.0));
    ui.painter().rect_filled(pill, radius(R_PILL), alpha(BG_0, 0.8 * dim));
    ui.painter().circle_filled(Pos2::new(pill.left() + 10.0, pill.center().y), 3.0, alpha(SUCCESS, dim));
    let g = widgets::galley(ui, "42ms", caption(), alpha(TEXT_1, dim), f32::INFINITY);
    ui.painter().galley(Pos2::new(pill.left() + 18.0, pill.center().y - g.size().y / 2.0), g, alpha(TEXT_1, dim));
    s.add_space(10.0);
    let line_text = format!(
        "{} card · {} frame · {} · {}",
        card_name(choice.card),
        cosmetics::COLORS.get(choice.color as usize).map(|c| c.0).unwrap_or("Cyan"),
        match (choice.skin, cosmetics::skin_name(choice.skin)) {
            (0, _) => "own skin".to_string(),
            (_, Some(name)) => name.to_string(),
            (id, None) => format!("skin #{id}"),
        },
        match (choice.cape, cosmetics::cape_name(choice.cape)) {
            (0, _) => "no cape".to_string(),
            (_, Some(name)) => format!("{name} cape"),
            (id, None) => format!("cape #{id}"),
        },
    );
    widgets::para(&mut s, &line_text, caption(), TEXT_3);
}

/* ----------------------------------------------------------------- my own */

const SLOTS: [(&str, Part); 3] = [("Skin", Part::Skin), ("Cape", Part::Cape), ("Card", Part::Card)];

fn own_look(app: &mut App) -> Look {
    if app.settings_ui.own_look.is_none() {
        app.settings_ui.own_look = Some(share::load_own(&app.data_dir));
    }
    app.settings_ui.own_look.clone().unwrap_or_default()
}

/// A preview of the player's own picture in a slot, made once per change.
fn own_view(app: &mut App, look: &Look, part: Part) -> Option<TextureHandle> {
    let key = format!("cos:own:{:?}:{}", part, app.settings_ui.own_rev);
    if let Some(t) = app.textures.get(&key) {
        return Some(t);
    }
    let (image, nearest) = match part {
        Part::Skin => (crate::textures::skin_views(look.skin.as_deref()?, look.slim)?.front, true),
        Part::Cape => (crate::textures::cape_outer(look.cape.as_deref()?)?, true),
        Part::Card => (crate::textures::decode(look.card.as_deref()?, 600)?, false),
    };
    let ctx = app.ctx.clone();
    Some(app.textures.put(&ctx, &key, image, nearest))
}

fn own_changed(app: &mut App, message: String, tone: Tone) {
    app.settings_ui.own_look = None;
    app.settings_ui.own_rev += 1;
    app.settings_ui.own_status = Some((message, tone));
}

fn use_own(app: &mut App, part: Part, path: &std::path::Path) {
    let name = SLOTS.iter().find(|s| s.1 == part).map_or("Picture", |s| s.0);
    match share::set_own(&app.data_dir, part, path) {
        Ok(()) => own_changed(app, format!("{name} ready. It is used from the next game you start."), Tone::Success),
        Err(e) => app.settings_ui.own_status = Some((e.to_string(), Tone::Danger)),
    }
}

/// Settings > Cosmetics > My own: the player's own skin, cape and card picture.
fn my_own(app: &mut App, ui: &mut Ui, enabled: bool) {
    if app.settings_ui.own_scroll {
        ui.scroll_to_cursor(Some(egui::Align::Min));
    }
    section(
        ui,
        "My own",
        "Your own skin, cape and card picture, instead of the pack ones. Drop a file on a slot, or type its path below.",
    );
    let look = own_look(app);
    let dim = if enabled { 1.0 } else { 0.45 };
    let hovered_file = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let dropped: Vec<std::path::PathBuf> =
        ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
    let mut remove = None;
    let mut drop_on = None;
    let gap = 12.0;
    let w = ((ui.available_width() - 2.0 * gap) / 3.0).clamp(150.0, 260.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for (name, part) in SLOTS {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 176.0), Sense::hover());
            let has = match part {
                Part::Skin => look.skin.is_some(),
                Part::Cape => look.cape.is_some(),
                Part::Card => look.card.is_some(),
            };
            let over = hovered_file && pointer.is_some_and(|p| rect.contains(p));
            ui.painter().rect_filled(rect, radius(R_SM), if over { BG_4 } else { BG_3 });
            let stroke = if over { egui::Stroke::new(1.5_f32, ACCENT) } else { line(LINE_2) };
            ui.painter().rect_stroke(rect, radius(R_SM), stroke, StrokeKind::Inside);
            let art = Rect::from_min_max(rect.min + Vec2::new(12.0, 36.0), rect.max - Vec2::new(12.0, 44.0));
            let g = widgets::galley(ui, name, semibold(14.0), TEXT_1, f32::INFINITY);
            ui.painter().galley(rect.min + Vec2::new(12.0, 10.0), g, TEXT_1);
            match has.then(|| own_view(app, &look, part)).flatten() {
                Some(t) => {
                    let size = t.size_vec2();
                    let scale = (art.width() / size.x).min(art.height() / size.y);
                    let fit = Rect::from_center_size(art.center(), size * scale);
                    egui::Image::new((t.id(), fit.size()))
                        .corner_radius(radius(if part == Part::Card { R_XS } else { 0 }))
                        .tint(alpha(Color32::WHITE, dim))
                        .paint_at(ui, fit);
                }
                None => {
                    let text = if over { "Drop to use" } else { "Drop a file here" };
                    let g = widgets::galley(ui, text, caption(), TEXT_3, f32::INFINITY);
                    ui.painter().galley(art.center() - g.size() / 2.0, g, TEXT_3);
                    let dash = Rect::from_center_size(art.center(), Vec2::new(art.width() * 0.7, art.height() * 0.8));
                    ui.painter().rect_stroke(dash, radius(R_XS), line(LINE_1), StrokeKind::Inside);
                }
            }
            let hint = match part {
                Part::Skin => "64×64 PNG",
                Part::Cape => "2:1 PNG, up to 512×256",
                Part::Card => "any picture, cut to 300×150",
            };
            let g = widgets::galley(ui, hint, caption(), TEXT_4, f32::INFINITY);
            ui.painter().galley(Pos2::new(rect.left() + 12.0, rect.bottom() - 30.0), g, TEXT_4);
            if has {
                let b = Rect::from_min_size(Pos2::new(rect.right() - 34.0, rect.top() + 6.0), Vec2::splat(26.0));
                let r = ui.interact(b, Id::new(("own-remove", name)), Sense::click());
                if widgets::icon_button_at(ui, b, r, Icon::Trash, "Remove", false).clicked() {
                    remove = Some(part);
                }
            }
            if part == Part::Skin && has {
                let chip =
                    Rect::from_min_size(Pos2::new(rect.right() - 82.0, rect.bottom() - 36.0), Vec2::new(70.0, 24.0));
                let r = ui.interact(chip, Id::new("own-slim"), Sense::click());
                let label = if look.slim { "Slim arms" } else { "Wide arms" };
                widgets::chip_at(ui, chip, label, None, BG_2, LINE_2, TEXT_2);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let _ = share::set_own_slim(&app.data_dir, !look.slim);
                    own_changed(app, format!("{label} → {}", if look.slim { "wide" } else { "slim" }), Tone::Info);
                }
            }
            if !dropped.is_empty() && pointer.is_some_and(|p| rect.contains(p)) {
                drop_on = Some(part);
            }
        }
    });
    if let (Some(part), Some(path)) = (drop_on, dropped.first()) {
        use_own(app, part, path);
    }
    if let Some(part) = remove {
        let _ = share::remove_own(&app.data_dir, part);
        own_changed(app, "Removed.".into(), Tone::Info);
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let names: Vec<&str> = SLOTS.iter().map(|s| s.0).collect();
        if let Some(i) = widgets::segmented(ui, Id::new("own-slot"), &names, app.settings_ui.own_slot) {
            app.settings_ui.own_slot = i;
        }
        let r = Field::new(&mut app.settings_ui.own_path, Id::new("own-path"))
            .hint("~/Pictures/my-skin.png")
            .icon(Icon::Image)
            .width((ui.available_width() - 90.0).max(160.0))
            .show(ui);
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if Button::primary("Use").show(ui).clicked() || enter {
            let typed = app.settings_ui.own_path.trim().to_string();
            if typed.is_empty() {
                app.settings_ui.own_status = Some(("Type the path of a picture first.".into(), Tone::Warning));
            } else {
                let part = SLOTS[app.settings_ui.own_slot.min(2)].1;
                use_own(app, part, &rus_core::paths::expand(&typed));
            }
        }
    });
    if let Some((message, tone)) = app.settings_ui.own_status.clone() {
        ui.add_space(6.0);
        widgets::para(ui, &message, small(), tone.color());
    }
    ui.add_space(16.0);

    // the two switches and what the network is doing right now
    let mut switches = app.state.settings.share;
    let before = switches;
    switch_row(
        ui,
        "Share my own look",
        "Other Rus players on the same server see your own skin, cape and card.",
        &mut switches.share,
        "own-share",
    );
    ui.add_space(8.0);
    switch_row(
        ui,
        "Show others' custom cosmetics",
        "See the own skins, capes and cards other Rus players share. Off: they keep their pack look for you.",
        &mut switches.show_others,
        "own-others",
    );
    if switches != before {
        app.state.settings.share = switches;
        app.save_soon();
    }
    ui.add_space(12.0);
    let status = app.share.status();
    let (dot, text) = match status.state {
        share::State::Off => {
            (TEXT_4, "Network off. It turns on only while another Rus player is on the same server as you.".to_string())
        }
        share::State::On => (
            SUCCESS,
            format!(
                "On for this server: {} of {} shared look{} here{}.",
                status.ready,
                status.peers,
                if status.peers == 1 { "" } else { "s" },
                if status.published { ", yours is shared" } else { "" }
            ),
        ),
        share::State::Blocked => {
            (WARNING, "Could not reach the network. Your look still shows for you; others keep the pack look.".into())
        }
    };
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 16.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, dot);
        widgets::para(ui, &text, small(), TEXT_3);
    });
}

fn switch_row(ui: &mut Ui, title: &str, hint: &str, on: &mut bool, id: &str) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 60.0).max(200.0));
            widgets::para(ui, title, body_m(), TEXT_1);
            widgets::para(ui, hint, small(), TEXT_3);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::switch(ui, on, Id::new(id));
        });
    });
}
