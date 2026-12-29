//! Home: the hero carousel, "Jump back in", "Trending for <instance>" and the
//! Horizon introduction.

use egui::{Color32, Id, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};
use rus_core::instance::Loader;

use crate::app::{App, Join, Page};
use crate::icons::{self, Icon};
use crate::services;
use crate::theme::*;
use crate::ui::modals::Modal;
use crate::widgets::{self, Button, Size};

const SLIDE_SECS: f64 = 7.0;

#[derive(Clone)]
struct Slide {
    overline: String,
    title: String,
    version: String,
    text: String,
    horizon: bool,
}

fn slides(app: &App) -> Vec<Slide> {
    let releases: Vec<String> =
        app.services.manifest.as_ref().map(|m| m.releases().map(|v| v.id.clone()).collect()).unwrap_or_default();
    let latest = releases.first().cloned().unwrap_or_else(|| "26.4.1".into());
    let mut out = vec![Slide {
        overline: "Latest update".into(),
        title: rus_core::versions::drop_name(&latest).unwrap_or(rus_core::versions::art_for(&latest).name).to_string(),
        version: latest.clone(),
        text: format!("Minecraft {latest} is out. Make an instance and the launcher brings everything down for you."),
        horizon: false,
    }];
    if rus_core::horizon::available_here() {
        out.push(Slide {
            overline: "New in Rus Launcher".into(),
            title: "Horizon".into(),
            version: rus_core::horizon::GAME_VERSION.into(),
            text: "Minecraft: Java Edition 26.4.1, rewritten in Rust by the Horizon Team. Play it from here with your own Java Edition.".into(),
            horizon: true,
        });
    }
    for art in rus_core::versions::ART.iter().take(3) {
        if out.iter().any(|s| s.title == art.name) {
            continue;
        }
        out.push(Slide {
            overline: "Update".into(),
            title: art.name.to_string(),
            version: art.version.to_string(),
            text: format!(
                "Minecraft {}. Every release since 1.7 runs here, with Fabric, Quilt, Forge and NeoForge.",
                art.version
            ),
            horizon: false,
        });
        if out.len() >= 4 {
            break;
        }
    }
    out
}

pub fn show(app: &mut App, ui: &mut Ui) {
    crate::ui::page_scroll(ui, "home", |ui| {
        hero(app, ui);
        ui.add_space(32.0);
        jump_back_in(app, ui);
        ui.add_space(32.0);
        trending(app, ui);
    });
}

fn hero(app: &mut App, ui: &mut Ui) {
    let list = slides(app);
    let now = app.now();
    let width = ui.available_width();
    let rail_w = (width * 0.28).clamp(240.0, 300.0);
    let hero_w = width - rail_w - 18.0;
    let height = 470.0_f32.min(hero_w * 0.52).max(360.0);
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let hero = Rect::from_min_size(row.min, Vec2::new(hero_w, height));
    let hovered = ui.rect_contains_pointer(hero);
    if app.home_slide_since == 0.0 {
        app.home_slide_since = now;
    }
    if !hovered && app.screenshot.is_none() && now - app.home_slide_since > SLIDE_SECS {
        app.home_slide = (app.home_slide + 1) % list.len().max(1);
        app.home_slide_since = now;
    }
    if !hovered && app.screenshot.is_none() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    let index = app.home_slide.min(list.len().saturating_sub(1));
    let Some(slide) = list.get(index).cloned() else { return };
    let fade = ease_out(((now - app.home_slide_since) as f32 / 0.9).min(1.0));
    if fade < 1.0 {
        ui.ctx().request_repaint();
    }
    // ken burns: a slow zoom over the slide's life, a little parallax with the pointer
    let life = ((now - app.home_slide_since) / SLIDE_SECS).min(1.0) as f32;
    let zoom = 1.04 + 0.05 * life;
    if slide.horizon {
        crate::ui::paint_horizon_art(ui, hero, radius(0));
    } else if let Some(t) = crate::ui::version_poster(app, &slide.version) {
        crate::ui::paint_cover(ui, hero, &t, radius(0), zoom, alpha(Color32::WHITE, fade));
    } else {
        widgets::skeleton(ui.painter(), hero, 0, now);
    }
    // scrims for the text
    let painter = ui.painter_at(hero);
    widgets::horizontal_fade(
        &painter,
        Rect::from_min_max(hero.min, Pos2::new(hero.left() + hero.width() * 0.62, hero.bottom())),
        alpha(BG_0, 0.85),
        alpha(BG_0, 0.0),
    );
    widgets::vertical_fade(
        &painter,
        Rect::from_min_max(Pos2::new(hero.left(), hero.center().y), hero.max),
        alpha(BG_0, 0.0),
        alpha(BG_0, 0.6),
    );
    // the cut-corner frame, a thin cream line
    widgets::chamfer_frame(ui.painter(), hero, CHAMFER + 4.0, BG_1, line(alpha(TEXT_1, 0.28)));

    let x = hero.left() + 44.0;
    let mut y = hero.bottom() - 248.0;
    let over = widgets::galley_spaced(ui, &slide.overline.to_uppercase(), overline(), ACCENT_HI, f32::INFINITY, 1.6);
    let ow = over.size().x;
    ui.painter().galley(Pos2::new(x, y + 5.0), over, ACCENT_HI);
    let chip = Rect::from_min_size(
        Pos2::new(x + ow + 12.0, y),
        widgets::chip_size(ui, &slide.version, false) + Vec2::new(16.0, 0.0),
    );
    widgets::glass_chip(ui, chip, &format!("◆ {}", slide.version), None);
    let installed = app
        .state
        .instances
        .iter()
        .find(|i| i.game_version == slide.version && (i.loader == Loader::Horizon) == slide.horizon)
        .cloned();
    if installed.is_some() {
        let r = Rect::from_min_size(Pos2::new(chip.right() + 8.0, y), widgets::chip_size(ui, "In your library", true));
        widgets::glass_chip(ui, r, "In your library", Some(SUCCESS));
    }
    y += 40.0;
    let g = widgets::galley(ui, &slide.title, display(), TEXT_1, hero.width() - 88.0);
    ui.painter().galley(Pos2::new(x - 2.0, y), g, TEXT_1);
    y += 74.0;
    let g = widgets::galley(ui, &slide.text, regular(16.0), TEXT_2, (hero.width() * 0.5).max(360.0));
    let th = g.size().y;
    ui.painter().galley(Pos2::new(x, y), g, TEXT_2);
    y += th + 28.0;
    // calls to action
    let (primary, action): (String, u8) = match (&installed, slide.horizon) {
        (Some(i), _) => (format!("PLAY {}", i.name.to_uppercase()), 0),
        (None, true) => ("GET HORIZON".into(), 1),
        (None, false) => (format!("CREATE {}", slide.version), 2),
    };
    let b = Button::primary(&primary).icon(if action == 0 { Icon::Play } else { Icon::Plus }).size(Size::Lg);
    let size = b.measure(ui);
    if b.show_at(ui, Rect::from_min_size(Pos2::new(x, y), size), Id::new("hero-cta")).clicked() {
        match (installed, action) {
            (Some(i), _) => services::play(app, i.id, Join::None),
            (None, 1) => {
                let m = Modal::new_horizon(app);
                app.open_modal(m);
            }
            _ => {
                let mut m = Modal::new_instance(app);
                if let Modal::NewInstance(s) = &mut m {
                    s.version = Some(slide.version.clone());
                    s.family = Some(rus_core::versions::family_of(&slide.version));
                }
                app.open_modal(m);
            }
        }
    }
    let second = if slide.horizon { "ABOUT HORIZON" } else { "BROWSE MODS" };
    let b2 = Button::new(second).icon(if slide.horizon { Icon::External } else { Icon::Compass }).size(Size::Lg);
    let s2 = b2.measure(ui);
    if b2.show_at(ui, Rect::from_min_size(Pos2::new(x + size.x + 12.0, y), s2), Id::new("hero-cta2")).clicked() {
        if slide.horizon {
            let _ = rus_core::paths::open(rus_core::horizon::WEBSITE);
        } else {
            app.go(Page::Browse);
        }
    }
    if slide.horizon {
        let g = widgets::galley(
            ui,
            "Horizon is made by the Horizon Team · not an official Minecraft product",
            caption(),
            TEXT_3,
            f32::INFINITY,
        );
        ui.painter().galley(Pos2::new(x, hero.bottom() - 30.0), g, TEXT_3);
    }

    // rail of slides
    let rail = Rect::from_min_size(Pos2::new(hero.right() + 18.0, row.top()), Vec2::new(rail_w, height));
    let item_h = ((height - 3.0 * 8.0) / 4.0).min(112.0);
    for (i, s) in list.iter().enumerate().take(4) {
        let r = Rect::from_min_size(
            Pos2::new(rail.left(), rail.top() + i as f32 * (item_h + 8.0)),
            Vec2::new(rail_w, item_h),
        );
        let response = ui.interact(r, Id::new(("slide", i)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        let active = i == index;
        ui.painter().rect_filled(r, radius(R_LG), alpha(BG_3, if active { 1.0 } else { hover }));
        let thumb = Rect::from_min_size(r.min + Vec2::new(10.0, 10.0), Vec2::new((item_h - 20.0) * 1.2, item_h - 20.0));
        if s.horizon {
            crate::ui::paint_horizon_art(ui, thumb, radius(R_MD));
        } else if let Some(t) = crate::ui::version_poster(app, &s.version) {
            crate::ui::paint_cover(ui, thumb, &t, radius(R_MD), 1.0, Color32::WHITE);
        }
        let tx = thumb.right() + 14.0;
        let g = widgets::galley_spaced(
            ui,
            &s.overline.to_uppercase(),
            semibold(10.5),
            if active { ACCENT_HI } else { TEXT_3 },
            f32::INFINITY,
            1.4,
        );
        ui.painter().galley(Pos2::new(tx, r.center().y - 24.0), g, TEXT_3);
        let g = widgets::galley_line(ui, &s.title, semibold(15.0), TEXT_1, r.right() - tx - 10.0);
        ui.painter().galley(Pos2::new(tx, r.center().y - 6.0), g, TEXT_1);
        let g = widgets::galley(ui, &format!("Minecraft {}", s.version), caption(), TEXT_3, f32::INFINITY);
        ui.painter().galley(Pos2::new(tx, r.center().y + 14.0), g, TEXT_3);
        if active {
            let p = ((now - app.home_slide_since) / SLIDE_SECS).min(1.0) as f32;
            let bar = Rect::from_min_size(
                Pos2::new(r.left() + 10.0, r.bottom() - 4.0),
                Vec2::new((r.width() - 20.0) * p, 2.0),
            );
            ui.painter().rect_filled(bar, radius(1), alpha(ACCENT, 0.8));
        }
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.home_slide = i;
            app.home_slide_since = now;
        }
    }
}

fn section_title(ui: &mut Ui, title: &str, link: Option<&str>) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
    let g = widgets::galley_spaced(ui, &title.to_uppercase(), condensed(26.0), TEXT_1, f32::INFINITY, 0.6);
    ui.painter().galley(Pos2::new(rect.left(), rect.center().y - g.size().y / 2.0), g, TEXT_1);
    if let Some(link) = link {
        let g = widgets::galley(ui, link, body_m(), TEXT_2, f32::INFINITY);
        let r = Rect::from_min_size(
            Pos2::new(rect.right() - g.size().x - 20.0, rect.center().y - 12.0),
            Vec2::new(g.size().x + 20.0, 24.0),
        );
        let response = ui.interact(r, Id::new(("section-link", title)), Sense::click());
        let color = if response.hovered() { TEXT_1 } else { TEXT_2 };
        ui.painter().galley(Pos2::new(r.left(), r.center().y - g.size().y / 2.0), g, color);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(r.right() - 6.0, r.center().y), Vec2::splat(12.0)),
            Icon::ChevronRight,
            color,
        );
        return response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    false
}

fn jump_back_in(app: &mut App, ui: &mut Ui) {
    if section_title(ui, "Jump back in", Some("Library")) {
        app.go(Page::Library);
    }
    ui.add_space(12.0);
    let mut list = app.state.instances.clone();
    list.sort_by_key(|i| std::cmp::Reverse(i.last_played.unwrap_or(i.created)));
    if list.is_empty() {
        if widgets::empty_state(
            ui,
            Icon::Cube,
            "No instances yet",
            "An instance is one game: a version, a loader and its own worlds and mods.",
            Some("New instance"),
        ) {
            let m = Modal::new_instance(app);
            app.open_modal(m);
        }
        return;
    }
    let cols = 4;
    let gap = 16.0;
    let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    let h = 150.0;
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    for (i, inst) in list.iter().take(cols).enumerate() {
        let r = Rect::from_min_size(Pos2::new(row.left() + i as f32 * (w + gap), row.top()), Vec2::new(w, h));
        let response = ui.interact(r, Id::new(("jump", inst.id)), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_BASE);
        let lifted = r.translate(Vec2::new(0.0, -3.0 * hover));
        widgets::shadow(ui.painter(), lifted, R_LG, 0.6 + hover * 0.6);
        crate::ui::paint_instance_art(app, ui, lifted, inst, radius(R_LG), 1.0 + 0.05 * hover);
        widgets::vertical_fade(
            ui.painter(),
            Rect::from_min_max(Pos2::new(lifted.left(), lifted.center().y - 20.0), lifted.max),
            alpha(BG_0, 0.0),
            alpha(BG_0, 0.92),
        );
        ui.painter().rect_stroke(lifted, radius(R_LG), line(mix(LINE_2, LINE_3, hover)), StrokeKind::Inside);
        if app.state.selected == Some(inst.id) {
            let label = if matches!(app.session(inst.id), Some(crate::services::Session::Running { .. })) {
                "Playing"
            } else {
                "Selected"
            };
            let s = widgets::chip_size(ui, label, false);
            widgets::glass_chip(ui, Rect::from_min_size(lifted.min + Vec2::new(12.0, 12.0), s), label, None);
        }
        let g = widgets::galley_line(ui, &inst.name, semibold(18.0), TEXT_1, w - 70.0);
        ui.painter().galley(Pos2::new(lifted.left() + 16.0, lifted.bottom() - 48.0), g, TEXT_1);
        let sub = format!("{} · {} · {}", inst.game_version, inst.loader.label(), widgets::ago(inst.last_played));
        let g = widgets::galley_line(ui, &sub, caption(), TEXT_2, w - 70.0);
        ui.painter().galley(Pos2::new(lifted.left() + 16.0, lifted.bottom() - 24.0), g, TEXT_2);
        // round play button
        let play = Rect::from_center_size(
            Pos2::new(lifted.right() - 34.0, lifted.bottom() - 34.0),
            Vec2::splat(40.0 + 2.0 * hover),
        );
        let pr = ui.interact(play, Id::new(("jump-play", inst.id)), Sense::click());
        ui.painter().circle_filled(play.center(), play.width() / 2.0, mix(ACCENT, ACCENT_HI, hover));
        icons::paint(
            ui.painter(),
            Rect::from_center_size(play.center() + Vec2::new(1.5, 0.0), Vec2::splat(15.0)),
            Icon::Play,
            Color32::WHITE,
        );
        if pr.on_hover_text(format!("Play {}", inst.name)).clicked() {
            services::play(app, inst.id, Join::None);
        } else if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.select(inst.id);
            app.go(Page::Instance(inst.id));
        }
    }
}

fn trending(app: &mut App, ui: &mut Ui) {
    let Some(selected) = app.selected_id().and_then(|id| app.state.instance(id).cloned()) else { return };
    if !selected.loader.runs_java_mods() {
        // a Vanilla or Horizon instance: show where to go instead
        let tone_text = if selected.loader == Loader::Horizon {
            ("Horizon mods", "Horizon has its own mod catalogue. Open Browse with a Horizon instance selected, or visit playhorizon.dev/mods.")
        } else {
            ("Mods need a loader", "This instance is Vanilla. Make a Fabric copy from its Mods tab to add mods.")
        };
        section_title(ui, &format!("For {}", selected.name), None);
        ui.add_space(10.0);
        if widgets::notice(ui, widgets::Tone::Info, tone_text.0, tone_text.1, Some("Browse")) {
            app.go(Page::Browse);
        }
        return;
    }
    let modrinth = app.modrinth.clone();
    app.services.load_trending(&modrinth, &selected);
    if section_title(ui, &format!("Popular for {}", selected.name), Some("Browse")) {
        app.go(Page::Browse);
    }
    ui.add_space(12.0);
    let hits = app.services.trending.as_ref().filter(|(id, _)| *id == selected.id).map(|(_, h)| h.clone());
    let cols = 4;
    let gap = 16.0;
    let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    let h = 96.0;
    let rows = 2;
    let (grid, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * (h + gap)), Sense::hover());
    let installed: Vec<String> = selected.content.values().map(|m| m.project_id.clone()).collect();
    for i in 0..cols * rows {
        let r = Rect::from_min_size(
            Pos2::new(grid.left() + (i % cols) as f32 * (w + gap), grid.top() + (i / cols) as f32 * (h + gap)),
            Vec2::new(w, h),
        );
        let Some(hit) = hits.as_ref().and_then(|list| list.get(i)).cloned() else {
            if hits.is_none() {
                widgets::skeleton(ui.painter(), r, R_LG, app.now());
            }
            continue;
        };
        let response = ui.interact(r, Id::new(("trend", hit.project_id.as_str())), Sense::click());
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
        widgets::card(ui.painter(), r, hover);
        let icon = Rect::from_min_size(r.min + Vec2::new(14.0, 14.0), Vec2::splat(44.0));
        crate::ui::paint_project_icon(app, ui, icon, hit.icon_url.as_deref(), &hit.title);
        let g = widgets::galley_line(ui, &hit.title, semibold(14.5), TEXT_1, w - 84.0);
        ui.painter().galley(Pos2::new(icon.right() + 12.0, r.top() + 14.0), g, TEXT_1);
        let g = widgets::galley_line(ui, &hit.description, caption(), TEXT_3, w - 84.0);
        ui.painter().galley(Pos2::new(icon.right() + 12.0, r.top() + 34.0), g, TEXT_3);
        let g = widgets::galley(
            ui,
            &format!("↓ {}", rus_core::modrinth::short_count(hit.downloads)),
            caption(),
            TEXT_3,
            f32::INFINITY,
        );
        ui.painter().galley(Pos2::new(r.left() + 14.0, r.bottom() - 26.0), g, TEXT_3);
        let has = installed.contains(&hit.project_id);
        let b = Rect::from_min_size(Pos2::new(r.right() - 78.0, r.bottom() - 36.0), Vec2::new(66.0, 26.0));
        let busy = app.services.install_busy(selected.id, &hit.project_id)
            || app.services.planning.as_deref() == Some(hit.project_id.as_str());
        let button = if has {
            Button::new("Added").icon(Icon::Check).size(Size::Sm).enabled(false)
        } else {
            Button::primary("Add").size(Size::Sm).busy(busy)
        };
        if button.show_at(ui, b, Id::new(("trend-add", hit.project_id.as_str()))).clicked() && !has && !busy {
            services::plan_install(app, selected.id, rus_core::content::Kind::Mods, hit.project_id.clone(), None);
        } else if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            crate::ui::modals::open_details(app, &hit.project_id, rus_core::content::Kind::Mods, Some(selected.id));
        }
    }
}
