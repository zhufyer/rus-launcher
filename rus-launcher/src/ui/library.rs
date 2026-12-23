//! Library: every instance as a grid or a list, with filters, search, sort,
//! hover cards, a context menu and keyboard navigation.

use egui::{Id, Order, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};
use rus_core::instance::{Instance, Loader};
use rus_core::settings::{LibrarySort, LibraryView};

use crate::app::{App, Join, Page};
use crate::icons::{self, Icon};
use crate::services::{self, Session};
use crate::theme::*;
use crate::ui::modals::Modal;
use crate::ui::shell::Popover;
use crate::widgets::{self, Button, Field, Size};

const FILTERS: [&str; 5] = ["All", "Pinned", "Modded", "Vanilla", "Horizon"];

fn matches_filter(app: &App, i: &Instance, filter: usize) -> bool {
    match filter {
        1 => app.state.is_pinned(i.id),
        2 => i.loader.runs_java_mods(),
        3 => i.loader == Loader::Vanilla,
        4 => i.loader == Loader::Horizon,
        _ => true,
    }
}

fn visible(app: &App) -> Vec<Instance> {
    let q = app.library.query.trim().to_lowercase();
    let mut list: Vec<Instance> = app
        .state
        .instances
        .iter()
        .filter(|i| matches_filter(app, i, app.library.filter))
        .filter(|i| {
            q.is_empty()
                || i.name.to_lowercase().contains(&q)
                || i.game_version.contains(&q)
                || i.loader.label().to_lowercase().contains(&q)
        })
        .cloned()
        .collect();
    match app.state.settings.library_sort {
        LibrarySort::LastPlayed => list.sort_by_key(|i| std::cmp::Reverse(i.last_played.unwrap_or(0).max(i.created))),
        LibrarySort::Name => list.sort_by_key(|i| i.name.to_lowercase()),
        LibrarySort::Version => list.sort_by(|a, b| {
            rus_core::versions::GameVersion::parse(&b.game_version)
                .cmp(&rus_core::versions::GameVersion::parse(&a.game_version))
        }),
        LibrarySort::Created => list.sort_by_key(|i| std::cmp::Reverse(i.created)),
    }
    list
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let list = visible(app);
    keyboard(app, ui, &list);
    crate::ui::page_scroll(ui, "library", |ui| {
        header(app, ui);
        ui.add_space(22.0);
        toolbar(app, ui);
        ui.add_space(22.0);
        if app.state.instances.is_empty() {
            if widgets::empty_state(ui, Icon::Library, "Your library is empty", "Make an instance for any Minecraft release since 1.7, with Fabric, Quilt, Forge or NeoForge — or Horizon.", Some("New instance")) {
                let m = Modal::new_instance(app);
                app.open_modal(m);
            }
            return;
        }
        if list.is_empty() {
            let text = if app.library.query.trim().is_empty() {
                "No instance fits this filter.".to_string()
            } else {
                format!("Nothing called “{}”.", app.library.query.trim())
            };
            let _ = widgets::empty_state(ui, Icon::Search, "No matches", &text, None);
            ui.vertical_centered(|ui| {
                if Button::new("Clear filters").show(ui).clicked() {
                    app.library.query.clear();
                    app.library.filter = 0;
                }
            });
            return;
        }
        match app.state.settings.library_view {
            LibraryView::Grid => grid(app, ui, &list),
            LibraryView::List => rows(app, ui, &list),
        }
    });
    context_menu(app, ui);
    sort_popover(app, ui);
}

fn header(app: &mut App, ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 78.0), Sense::hover());
    let n = app.state.instances.len();
    let over = format!("{n} instance{} on this machine · {}", if n == 1 { "" } else { "s" }, app.root.root.display());
    let g = widgets::overline_galley(ui, &over, TEXT_3);
    ui.painter().galley(rect.min, g, TEXT_3);
    let g = widgets::galley(ui, "Library", h1(), TEXT_1, f32::INFINITY);
    ui.painter().galley(rect.min + Vec2::new(0.0, 24.0), g, TEXT_1);
    let new = Button::primary("New instance").icon(Icon::Plus);
    let ns = new.measure(ui);
    let nr = Rect::from_min_size(Pos2::new(rect.right() - ns.x, rect.top() + 24.0), ns);
    if new.show_at(ui, nr, Id::new("lib-new")).clicked() {
        let m = Modal::new_instance(app);
        app.open_modal(m);
    }
    let import = Button::new("Import").icon(Icon::Upload);
    let is = import.measure(ui);
    let ir = Rect::from_min_size(Pos2::new(nr.left() - 10.0 - is.x, rect.top() + 24.0), is);
    if import.show_at(ui, ir, Id::new("lib-import")).clicked() {
        let m = Modal::import(app);
        app.open_modal(m);
    }
}

fn toolbar(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let labels: Vec<String> = FILTERS
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let n = app.state.instances.iter().filter(|x| matches_filter(app, x, i)).count();
                format!("{f}  {n}")
            })
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        if let Some(i) = widgets::segmented(ui, Id::new("lib-filter"), &refs, app.library.filter) {
            app.library.filter = i;
        }
        ui.add_space(8.0);
        // the search takes what the sort and view controls leave
        let sort_w = widgets::text_width(ui, &format!("Sort  {}", app.state.settings.library_sort.label()), body_m());
        let right = 84.0 + 8.0 + sort_w + 64.0 + 12.0;
        let search_w = (ui.available_width() - right).clamp(150.0, 320.0);
        Field::new(&mut app.library.query, Id::new("lib-search"))
            .hint(if search_w < 230.0 { "Search" } else { "Search installed instances" })
            .icon(Icon::Search)
            .width(search_w)
            .height(36.0)
            .show(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let view = match app.state.settings.library_view {
                LibraryView::Grid => 0,
                LibraryView::List => 1,
            };
            // icons in a two-cell segmented control
            let (rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 36.0), Sense::hover());
            ui.painter().rect_filled(rect, radius(R_SM + 2), BG_2);
            ui.painter().rect_stroke(rect, radius(R_SM + 2), line(LINE_2), StrokeKind::Inside);
            for (i, icon) in [Icon::Grid, Icon::List].iter().enumerate() {
                let cell = Rect::from_min_size(
                    Pos2::new(rect.left() + 3.0 + i as f32 * 39.0, rect.top() + 3.0),
                    Vec2::new(39.0, 30.0),
                );
                let r = ui.interact(cell, Id::new(("lib-view", i)), Sense::click());
                if view == i {
                    ui.painter().rect_filled(cell, radius(R_SM), BG_5);
                }
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(cell.center(), Vec2::splat(15.0)),
                    *icon,
                    if view == i { TEXT_1 } else { TEXT_3 },
                );
                if r.on_hover_text(if i == 0 { "Grid" } else { "List" }).clicked() {
                    app.state.settings.library_view = if i == 0 { LibraryView::Grid } else { LibraryView::List };
                    app.save_soon();
                }
            }
            ui.add_space(8.0);
            let label = format!("Sort  {}", app.state.settings.library_sort.label());
            let b = Button::new(&label).icon(Icon::Sort);
            let r = b.show(ui);
            if r.clicked() {
                crate::ui::shell::toggle(app, Popover::LibrarySort, r.rect);
            }
        });
    });
}

fn keyboard(app: &mut App, ui: &Ui, list: &[Instance]) {
    if ui.ctx().wants_keyboard_input() || app.modal.is_some() || app.palette.is_some() || list.is_empty() {
        return;
    }
    let cols = 4usize;
    let (l, r, u, d, enter, space) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowLeft),
            i.key_pressed(egui::Key::ArrowRight),
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Space),
        )
    });
    let step = if app.state.settings.library_view == LibraryView::Grid { cols } else { 1 };
    let mut focus = app.library.focus.unwrap_or(0).min(list.len() - 1);
    let moved = l || r || u || d;
    if r {
        focus = (focus + 1).min(list.len() - 1);
    }
    if l {
        focus = focus.saturating_sub(1);
    }
    if d {
        focus = (focus + step).min(list.len() - 1);
    }
    if u {
        focus = focus.saturating_sub(step);
    }
    if moved || app.library.focus.is_some() {
        app.library.focus = Some(focus);
    }
    if let Some(i) = app.library.focus.and_then(|f| list.get(f)) {
        if enter {
            let id = i.id;
            app.select(id);
            app.go(Page::Instance(id));
        } else if space {
            services::play(app, i.id, Join::None);
        }
    }
}

fn grid(app: &mut App, ui: &mut Ui, list: &[Instance]) {
    let width = ui.available_width();
    let gap = 18.0;
    let cols = 4;
    let cw = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    let art_h = (cw * 0.62).round();
    let ch = art_h + 64.0;
    let count = list.len() + 1;
    let rows = count.div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, rows as f32 * (ch + gap)), Sense::hover());
    for (i, inst) in list.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(area.left() + (i % cols) as f32 * (cw + gap), area.top() + (i / cols) as f32 * (ch + gap)),
            Vec2::new(cw, ch),
        );
        card(app, ui, r, art_h, inst, app.library.focus == Some(i));
    }
    // the "New instance" tile
    let i = list.len();
    let r = Rect::from_min_size(
        Pos2::new(area.left() + (i % cols) as f32 * (cw + gap), area.top() + (i / cols) as f32 * (ch + gap)),
        Vec2::new(cw, art_h + 8.0),
    );
    let response = ui.interact(r, Id::new("lib-new-tile"), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    crate::ui::shell::dashed_rect(ui.painter(), r, mix(LINE_3, alpha(ACCENT, 0.6), hover));
    ui.painter().circle_filled(r.center() - Vec2::new(0.0, 26.0), 24.0, mix(BG_3, BG_4, hover));
    icons::paint(
        ui.painter(),
        Rect::from_center_size(r.center() - Vec2::new(0.0, 26.0), Vec2::splat(18.0)),
        Icon::Plus,
        mix(TEXT_2, TEXT_1, hover),
    );
    let g = widgets::galley(ui, "New instance", body_m(), TEXT_2, f32::INFINITY);
    ui.painter().galley(Pos2::new(r.center().x - g.size().x / 2.0, r.center().y + 10.0), g, TEXT_2);
    let g = widgets::galley(ui, "Any version from 1.7 to today", caption(), TEXT_3, f32::INFINITY);
    ui.painter().galley(Pos2::new(r.center().x - g.size().x / 2.0, r.center().y + 32.0), g, TEXT_3);
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        let m = Modal::new_instance(app);
        app.open_modal(m);
    }
}

fn card(app: &mut App, ui: &mut Ui, r: Rect, art_h: f32, inst: &Instance, focused: bool) {
    let response = ui.interact(r, Id::new(("lib-card", inst.id)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() || focused, D_BASE);
    let art = Rect::from_min_size(r.min - Vec2::new(0.0, 3.0 * hover), Vec2::new(r.width(), art_h));
    widgets::shadow(ui.painter(), art, R_LG, 0.4 + hover * 0.8);
    crate::ui::paint_instance_art(app, ui, art, inst, radius(R_LG), 1.0 + 0.06 * hover);
    let selected = app.state.selected == Some(inst.id);
    let running = matches!(app.session(inst.id), Some(Session::Running { .. }));
    let stroke = if selected { egui::Stroke::new(2.0_f32, ACCENT) } else { line(mix(LINE_2, LINE_3, hover)) };
    ui.painter().rect_stroke(art, radius(R_LG), stroke, StrokeKind::Inside);
    // chips
    let mut x = art.left() + 12.0;
    let s = widgets::chip_size(ui, inst.loader.label(), true);
    widgets::glass_chip(
        ui,
        Rect::from_min_size(Pos2::new(x, art.top() + 12.0), s),
        inst.loader.label(),
        Some(loader_color(inst.loader)),
    );
    x += s.x + 6.0;
    if app.state.is_pinned(inst.id) {
        let pr = Rect::from_min_size(Pos2::new(x, art.top() + 12.0), Vec2::new(30.0, 24.0));
        ui.painter().rect_filled(pr, radius(R_PILL), GLASS_STRONG);
        ui.painter().rect_stroke(pr, radius(R_PILL), line(LINE_3), StrokeKind::Inside);
        icons::paint(ui.painter(), Rect::from_center_size(pr.center(), Vec2::splat(12.0)), Icon::Pin, TEXT_1);
    }
    if running {
        let label = "Playing";
        let s = widgets::chip_size(ui, label, true);
        widgets::glass_chip(
            ui,
            Rect::from_min_size(Pos2::new(art.right() - s.x - 12.0, art.top() + 12.0), s),
            label,
            Some(SUCCESS),
        );
    }
    // hover overlay: play + kebab
    if hover > 0.02 {
        widgets::vertical_fade(
            ui.painter(),
            Rect::from_min_max(Pos2::new(art.left(), art.center().y), art.max),
            alpha(BG_0, 0.0),
            alpha(BG_0, 0.75 * hover),
        );
        let play = Rect::from_min_size(Pos2::new(art.left() + 14.0, art.bottom() - 48.0), Vec2::new(96.0, 34.0));
        let pb = Button::primary(if running { "Stop" } else { "Play" })
            .icon(if running { Icon::Stop } else { Icon::Play })
            .size(Size::Sm);
        ui.scope(|ui| {
            ui.set_opacity(hover);
            if pb.show_at(ui, play, Id::new(("lib-play", inst.id))).clicked() {
                if running {
                    services::stop(app, inst.id);
                } else {
                    services::play(app, inst.id, Join::None);
                }
            }
            let kebab = Rect::from_min_size(Pos2::new(art.right() - 46.0, art.bottom() - 48.0), Vec2::splat(34.0));
            let kr = ui.interact(kebab, Id::new(("lib-kebab", inst.id)), Sense::click());
            ui.painter().rect_filled(kebab, radius(R_SM + 2), GLASS_STRONG);
            icons::paint(ui.painter(), Rect::from_center_size(kebab.center(), Vec2::splat(16.0)), Icon::More, TEXT_1);
            if kr.clicked() {
                app.library.menu = Some((inst.id, kebab.left_bottom() + Vec2::new(0.0, 6.0)));
            }
        });
        // a little detail card of stats
        let mods = app.instance_ui.scans.get(&(inst.id, rus_core::content::Kind::Mods)).map(|v| v.len());
        if let Some(m) = mods.filter(|m| *m > 0) {
            let label = format!("{m} mods");
            let s = widgets::chip_size(ui, &label, false);
            ui.scope(|ui| {
                ui.set_opacity(hover);
                widgets::glass_chip(
                    ui,
                    Rect::from_min_size(Pos2::new(art.left() + 118.0, art.bottom() - 43.0), s),
                    &label,
                    None,
                );
            });
        }
    }
    // text below
    let ty = art.bottom() + 14.0 + 3.0 * hover;
    let ago = widgets::ago(inst.last_played);
    let ag = widgets::galley(ui, &ago, caption(), TEXT_3, f32::INFINITY);
    let agw = ag.size().x;
    ui.painter().galley(Pos2::new(r.right() - agw - 4.0, ty + 4.0), ag, TEXT_3);
    let g = widgets::galley_line(ui, &inst.name, semibold(17.0), TEXT_1, r.width() - agw - 16.0);
    ui.painter().galley(Pos2::new(r.left() + 4.0, ty), g, TEXT_1);
    let drop = if inst.loader == Loader::Horizon {
        "Horizon".to_string()
    } else {
        rus_core::versions::art_for(&inst.game_version).name.to_string()
    };
    let origin = match &inst.origin {
        rus_core::instance::Origin::Imported { .. } => " · Imported",
        rus_core::instance::Origin::Modpack { .. } => " · Modpack",
        _ => "",
    };
    let g = widgets::galley_line(
        ui,
        &format!("{} · {drop}{origin}", inst.game_version),
        regular(13.5),
        TEXT_3,
        r.width() - 8.0,
    );
    ui.painter().galley(Pos2::new(r.left() + 4.0, ty + 26.0), g, TEXT_3);
    if focused {
        ui.painter().rect_stroke(
            r.expand(5.0),
            radius(R_LG + 4),
            egui::Stroke::new(2.0_f32, LINE_FOCUS),
            StrokeKind::Outside,
        );
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.secondary_clicked() {
        app.library.menu = Some((inst.id, ui.input(|i| i.pointer.interact_pos()).unwrap_or(r.center())));
    } else if response.double_clicked() {
        services::play(app, inst.id, Join::None);
    } else if response.clicked() {
        app.select(inst.id);
        app.go(Page::Instance(inst.id));
    }
}

fn rows(app: &mut App, ui: &mut Ui, list: &[Instance]) {
    // header
    let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    for (label, x) in [("Name", 96.0), ("Version", 0.46), ("Loader", 0.60), ("Last played", 0.74)] {
        let px = if x > 1.0 { head.left() + x } else { head.left() + head.width() * x };
        let g = widgets::overline_galley(ui, label, TEXT_4);
        ui.painter().galley(Pos2::new(px, head.top() + 6.0), g, TEXT_4);
    }
    egui::Frame::NONE.fill(BG_2).corner_radius(radius(R_LG)).stroke(line(LINE_1)).show(ui, |ui| {
        for (i, inst) in list.iter().enumerate() {
            let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 68.0), Sense::click());
            let focused = app.library.focus == Some(i);
            let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() || focused, D_FAST);
            ui.painter().rect_filled(r.shrink(2.0), radius(R_MD), alpha(BG_4, hover));
            if i + 1 < list.len() {
                ui.painter().line_segment(
                    [r.left_bottom() + Vec2::new(16.0, 0.0), r.right_bottom() - Vec2::new(16.0, 0.0)],
                    line(LINE_1),
                );
            }
            let thumb = Rect::from_min_size(r.min + Vec2::new(14.0, 10.0), Vec2::new(72.0, 48.0));
            crate::ui::paint_instance_thumb(app, ui, thumb, inst, R_SM + 2);
            if app.state.selected == Some(inst.id) {
                ui.painter().rect_stroke(
                    thumb,
                    radius(R_SM + 2),
                    egui::Stroke::new(2.0_f32, ACCENT),
                    StrokeKind::Inside,
                );
            }
            let g = widgets::galley_line(ui, &inst.name, semibold(15.0), TEXT_1, r.width() * 0.46 - 120.0);
            ui.painter().galley(Pos2::new(r.left() + 100.0, r.top() + 16.0), g, TEXT_1);
            let sub = crate::ui::instance_line(app, inst);
            let g = widgets::galley_line(ui, &sub, caption(), TEXT_3, r.width() * 0.46 - 120.0);
            ui.painter().galley(Pos2::new(r.left() + 100.0, r.top() + 38.0), g, TEXT_3);
            let g = widgets::galley(ui, &inst.game_version, body(), TEXT_2, f32::INFINITY);
            ui.painter().galley(Pos2::new(r.left() + r.width() * 0.46, r.center().y - g.size().y / 2.0), g, TEXT_2);
            ui.painter().circle_filled(
                Pos2::new(r.left() + r.width() * 0.60 + 4.0, r.center().y),
                4.0,
                loader_color(inst.loader),
            );
            let g = widgets::galley(ui, inst.loader.label(), body(), TEXT_2, f32::INFINITY);
            ui.painter().galley(
                Pos2::new(r.left() + r.width() * 0.60 + 14.0, r.center().y - g.size().y / 2.0),
                g,
                TEXT_2,
            );
            let g = widgets::galley(ui, &widgets::ago(inst.last_played), body(), TEXT_3, f32::INFINITY);
            ui.painter().galley(Pos2::new(r.left() + r.width() * 0.74, r.center().y - g.size().y / 2.0), g, TEXT_3);
            let play = Rect::from_min_size(Pos2::new(r.right() - 140.0, r.center().y - 16.0), Vec2::new(84.0, 32.0));
            let running = matches!(app.session(inst.id), Some(Session::Running { .. }));
            let pb =
                if running { Button::new("Stop").icon(Icon::Stop) } else { Button::primary("Play").icon(Icon::Play) }
                    .size(Size::Sm);
            let mut consumed = false;
            if pb.show_at(ui, play, Id::new(("row-play", inst.id))).clicked() {
                consumed = true;
                if running {
                    services::stop(app, inst.id);
                } else {
                    services::play(app, inst.id, Join::None);
                }
            }
            let kebab = Rect::from_min_size(Pos2::new(r.right() - 48.0, r.center().y - 16.0), Vec2::splat(32.0));
            let kr = ui.interact(kebab, Id::new(("row-kebab", inst.id)), Sense::click());
            if widgets::icon_button_at(ui, kebab, kr, Icon::More, "More", false).clicked() {
                consumed = true;
                app.library.menu = Some((inst.id, kebab.left_bottom()));
            }
            if !consumed {
                if response.secondary_clicked() {
                    app.library.menu = Some((inst.id, ui.input(|i| i.pointer.interact_pos()).unwrap_or(r.center())));
                } else if response.double_clicked() {
                    services::play(app, inst.id, Join::None);
                } else if response.clicked() {
                    app.select(inst.id);
                    app.go(Page::Instance(inst.id));
                }
            }
        }
    });
}

fn context_menu(app: &mut App, ui: &Ui) {
    let Some((id, pos)) = app.library.menu else { return };
    let Some(inst) = app.state.instance(id).cloned() else {
        app.library.menu = None;
        return;
    };
    let mut close = false;
    let area = egui::Area::new(Id::new("lib-menu")).order(Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
        widgets::popup_frame().show(ui, |ui| {
            ui.set_width(220.0);
            let running = app.services.sessions.contains_key(&id);
            if widgets::menu_row(ui, Some(Icon::Play), if running { "Stop" } else { "Play" }, false, false).clicked() {
                if running {
                    services::stop(app, id);
                } else {
                    services::play(app, id, Join::None);
                }
                close = true;
            }
            if widgets::menu_row(ui, Some(Icon::External), "Open", false, false).clicked() {
                app.select(id);
                app.go(Page::Instance(id));
                close = true;
            }
            if widgets::menu_row(ui, Some(Icon::Pencil), "Edit", false, false).clicked() {
                let m = Modal::edit(app, id);
                app.open_modal(m);
                close = true;
            }
            if widgets::menu_row(ui, Some(Icon::Folder), "Open folder", false, false).clicked() {
                let p = inst.path(&app.root);
                let _ = std::fs::create_dir_all(&p);
                let _ = rus_core::paths::open(&p.to_string_lossy());
                close = true;
            }
            let pinned = app.state.is_pinned(id);
            if widgets::menu_row(
                ui,
                Some(Icon::Pin),
                if pinned { "Unpin from dock" } else { "Pin to dock" },
                false,
                false,
            )
            .clicked()
            {
                if !app.state.toggle_pin(id) {
                    app.toast_info("The dock is full", "Five instances at most. Unpin one first.");
                }
                app.save_soon();
                close = true;
            }
            if widgets::menu_row(ui, Some(Icon::Copy), "Duplicate", false, false).clicked() {
                let root = app.root.clone();
                match app.state.duplicate(&root, id) {
                    Ok(_) => {
                        app.save_soon();
                        app.toast(&format!("{} duplicated", inst.name), "");
                    }
                    Err(error) => app.toast_error("Could not duplicate", &error.to_string()),
                }
                close = true;
            }
            widgets::menu_separator(ui);
            if widgets::menu_row(ui, Some(Icon::Trash), "Delete…", false, true).clicked() {
                let mut m = Modal::edit(app, id);
                if let Modal::Edit(s) = &mut m {
                    s.confirm_delete = true;
                }
                app.open_modal(m);
                close = true;
            }
        });
    });
    let outside = ui.input(|i| i.pointer.any_pressed())
        && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !area.response.rect.contains(p));
    if close || outside {
        app.library.menu = None;
    }
}

fn sort_popover(app: &mut App, ui: &Ui) {
    crate::ui::shell::anchored(app, ui.ctx(), Popover::LibrarySort, true, 200.0, |app, ui| {
        for sort in LibrarySort::ALL {
            let on = app.state.settings.library_sort == sort;
            if widgets::menu_row(ui, None, sort.label(), on, false).clicked() {
                app.state.settings.library_sort = sort;
                app.save_soon();
                app.popover = None;
            }
        }
    });
}
