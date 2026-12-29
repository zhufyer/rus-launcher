//! Browse: Modrinth mods, resource packs, shaders and modpacks with a filter
//! column, sort, skeletons while loading, empty and offline states. With a
//! Horizon instance as the target it searches Horizon's catalogue through
//! Horizon's launcher instead.

use egui::{Id, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};
use rus_core::content::Kind;
use rus_core::horizon::ModSource;
use rus_core::instance::{Instance, Loader};
use rus_core::modrinth::{Hit, Query, Sort};

use crate::app::{App, BROWSE_TYPES};
use crate::icons::{self, Icon};
use crate::services;
use crate::theme::*;
use crate::ui::shell::Popover;
use crate::widgets::{self, Button, Field, Size, Tone};

const PAGE: usize = 20;

fn target(app: &App) -> Option<Instance> {
    app.browse.target.or(app.selected_id()).and_then(|id| app.state.instance(id).cloned())
}

fn kind_of(index: usize) -> Option<Kind> {
    match index {
        0 => Some(Kind::Mods),
        1 => Some(Kind::ResourcePacks),
        2 => Some(Kind::ShaderPacks),
        _ => None,
    }
}

/// Starts a search with the current filters. `more` loads the next page.
pub fn search(app: &mut App, more: bool) {
    let inst = target(app);
    if let Some(i) = inst.as_ref().filter(|i| i.loader == Loader::Horizon) {
        let Some(installed) = app.services.horizon.installed.clone() else {
            app.browse.error = Some("Horizon's launcher is not installed yet.".into());
            app.browse.searched = true;
            return;
        };
        let (text, source) = (app.browse.query.clone(), app.browse.horizon_source);
        let name = i.horizon.as_ref().map(|h| h.instance.clone()).unwrap_or_else(|| i.name.clone());
        app.browse.horizon_hits.clear();
        app.browse.searched = false;
        app.services.horizon_search.start(Some(app.waker()), move |_| {
            rus_core::horizon::Cli::new(&installed.exe).search_mods(&text, source, Some(&name))
        });
        return;
    }
    let (project_type, _) = BROWSE_TYPES[app.browse.kind.min(3)];
    let follow = app.browse.follow_instance;
    let loader = if project_type == "mod" || project_type == "modpack" {
        app.browse
            .loader
            .or_else(|| if follow { inst.as_ref().map(|i| i.loader) } else { None })
            .and_then(|l| l.modrinth())
            .map(str::to_string)
    } else {
        None
    };
    let game_version = app.browse.version_filter.clone().or_else(|| {
        if follow && project_type != "modpack" {
            inst.as_ref().map(|i| i.game_version.clone())
        } else {
            None
        }
    });
    let query = Query {
        text: app.browse.query.trim().to_string(),
        project_type: project_type.into(),
        loader,
        game_version,
        categories: app.browse.categories.iter().cloned().collect(),
        sort: app.browse.sort,
        offset: if more { app.browse.hits.len() } else { 0 },
        limit: PAGE,
    };
    if !more {
        app.browse.hits.clear();
        app.browse.searched = false;
    }
    app.browse.last_query = Some(query.clone());
    let client = app.modrinth.clone();
    app.services.search.start(Some(app.waker()), move |_| Ok((client.search(&query)?, more)));
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if !app.browse.searched
        && !app.services.search.busy()
        && !app.services.horizon_search.busy()
        && app.browse.error.is_none()
    {
        search(app, false);
    }
    let rect = ui.max_rect();
    let side_w = 290.0;
    let side = Rect::from_min_max(
        rect.min + Vec2::new(PAGE_PAD, 0.0),
        Pos2::new(rect.left() + PAGE_PAD + side_w, rect.bottom()),
    );
    let main = Rect::from_min_max(
        Pos2::new(side.right() + 32.0, rect.top()),
        Pos2::new(rect.right() - PAGE_PAD, rect.bottom()),
    );
    let mut side_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(side).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt("browse-side").auto_shrink([false, false]).show(&mut side_ui, |ui| {
        ui.add_space(30.0);
        filters(app, ui);
        ui.add_space(30.0);
    });
    // the scroll area reaches 14 px past the cards so its bar sits in the gutter
    let scroll = Rect::from_min_max(main.min, main.max + Vec2::new(14.0, 0.0));
    let mut main_ui =
        ui.new_child(egui::UiBuilder::new().max_rect(scroll).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt("browse-main").auto_shrink([false, false]).show(&mut main_ui, |ui| {
        ui.add_space(30.0);
        ui.set_width(main.width());
        results(app, ui);
        ui.add_space(40.0);
    });
    popovers(app, ui);
}

fn filters(app: &mut App, ui: &mut Ui) {
    let inst = target(app);
    widgets::overline_label(ui, "Install to");
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    ui.painter().rect_filled(r, radius(R_LG), mix(BG_3, BG_4, hover));
    ui.painter().rect_stroke(r, radius(R_LG), line(LINE_2), StrokeKind::Inside);
    match &inst {
        Some(i) => {
            let thumb = Rect::from_min_size(r.min + Vec2::new(10.0, 11.0), Vec2::new(62.0, 40.0));
            crate::ui::paint_instance_thumb(app, ui, thumb, i, R_SM);
            let g = widgets::galley_line(ui, &i.name, semibold(15.0), TEXT_1, r.width() - 120.0);
            ui.painter().galley(Pos2::new(thumb.right() + 12.0, r.top() + 13.0), g, TEXT_1);
            let g = widgets::galley(ui, &i.subtitle(), caption(), TEXT_3, f32::INFINITY);
            ui.painter().galley(Pos2::new(thumb.right() + 12.0, r.top() + 34.0), g, TEXT_3);
        }
        None => {
            let g = widgets::galley(ui, "No instance", body_m(), TEXT_3, f32::INFINITY);
            ui.painter().galley(Pos2::new(r.left() + 16.0, r.center().y - 9.0), g, TEXT_3);
        }
    }
    icons::paint(
        ui.painter(),
        Rect::from_center_size(Pos2::new(r.right() - 20.0, r.center().y), Vec2::splat(14.0)),
        Icon::ChevronDown,
        TEXT_3,
    );
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        crate::ui::shell::toggle(app, Popover::BrowseTarget, r);
    }
    ui.add_space(22.0);
    if inst.as_ref().is_some_and(|i| i.loader == Loader::Horizon) {
        widgets::overline_label(ui, "Catalogue");
        for (source, label, hint) in [
            (ModSource::Horizon, "Horizon registry", "Reviewed .hmod mods"),
            (ModSource::Modrinth, "Modrinth", "Java mods Horizon ports"),
        ] {
            if side_row(ui, label, Some(hint), app.browse.horizon_source == source, None) {
                app.browse.horizon_source = source;
                search(app, false);
            }
        }
        ui.add_space(16.0);
        widgets::para(
            ui,
            "Horizon reads its own catalogue through its launcher, which checks every file's checksum and signature.",
            caption(),
            TEXT_3,
        );
        return;
    }
    widgets::overline_label(ui, "Type");
    for (i, (_, label)) in BROWSE_TYPES.iter().enumerate() {
        let icon = [Icon::Puzzle, Icon::Layers, Icon::Sun, Icon::Cube][i];
        if side_row(ui, label, None, app.browse.kind == i, Some(icon)) && app.browse.kind != i {
            app.browse.kind = i;
            app.browse.categories.clear();
            search(app, false);
        }
    }
    ui.add_space(18.0);
    widgets::overline_label(ui, "Source");
    side_row(ui, "Modrinth", Some("modrinth.com"), true, None);
    ui.add_space(18.0);
    let project_type = BROWSE_TYPES[app.browse.kind.min(3)].0;
    if project_type == "mod" || project_type == "modpack" {
        widgets::overline_label(ui, "Loader");
        let current = app.browse.loader.or_else(|| {
            if app.browse.follow_instance {
                inst.as_ref().map(|i| i.loader).filter(|l| l.runs_java_mods())
            } else {
                None
            }
        });
        ui.horizontal_wrapped(|ui| {
            if widgets::toggle_chip(ui, "Any", current.is_none(), None).clicked() {
                app.browse.loader = None;
                app.browse.follow_instance = false;
                search(app, false);
            }
            for l in [Loader::Fabric, Loader::Quilt, Loader::Forge, Loader::NeoForge] {
                if widgets::toggle_chip(ui, l.label(), current == Some(l), Some(loader_color(l))).clicked() {
                    app.browse.loader = Some(l);
                    search(app, false);
                }
            }
        });
        ui.add_space(18.0);
    }
    widgets::overline_label(ui, "Game version");
    let current_version = app.browse.version_filter.clone().or_else(|| {
        if app.browse.follow_instance {
            inst.as_ref().map(|i| i.game_version.clone())
        } else {
            None
        }
    });
    let mut versions: Vec<String> = vec![];
    if let Some(i) = &inst {
        versions.push(i.game_version.clone());
    }
    if let Some(m) = &app.services.manifest {
        for v in m.releases().take(10) {
            if !versions.contains(&v.id) {
                versions.push(v.id.clone());
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        if widgets::toggle_chip(ui, "Any", current_version.is_none(), None).clicked() {
            app.browse.version_filter = None;
            app.browse.follow_instance = false;
            search(app, false);
        }
        for v in versions.iter().take(10) {
            if widgets::toggle_chip(ui, v, current_version.as_deref() == Some(v.as_str()), None).clicked() {
                app.browse.version_filter = Some(v.clone());
                search(app, false);
            }
        }
    });
    ui.add_space(18.0);
    if let Some(categories) = app.services.categories.clone() {
        let mine: Vec<_> =
            categories.iter().filter(|c| c.project_type == project_type && c.header == "categories").take(14).collect();
        if !mine.is_empty() {
            widgets::overline_label(ui, "Categories");
            for c in mine {
                let on = app.browse.categories.contains(&c.name);
                let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                let box_r = Rect::from_min_size(Pos2::new(r.left(), r.center().y - 9.0), Vec2::splat(18.0));
                ui.painter().rect_filled(box_r, radius(R_XS), if on { ACCENT } else { BG_2 });
                ui.painter().rect_stroke(
                    box_r,
                    radius(R_XS),
                    line(if on { ACCENT } else { LINE_3 }),
                    StrokeKind::Inside,
                );
                if on {
                    icons::paint(ui.painter(), box_r.shrink(3.0), Icon::Check, egui::Color32::WHITE);
                }
                let label = capitalize(&c.name.replace('-', " "));
                let g = widgets::galley(
                    ui,
                    &label,
                    body(),
                    if response.hovered() { TEXT_1 } else { TEXT_2 },
                    f32::INFINITY,
                );
                ui.painter().galley(Pos2::new(box_r.right() + 12.0, r.center().y - g.size().y / 2.0), g, TEXT_2);
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if on {
                        app.browse.categories.remove(&c.name);
                    } else {
                        app.browse.categories.insert(c.name.clone());
                    }
                    search(app, false);
                }
            }
        }
    }
    ui.add_space(14.0);
    if Button::ghost("Reset filters").icon(Icon::Refresh).size(Size::Sm).show(ui).clicked() {
        app.browse.loader = None;
        app.browse.version_filter = None;
        app.browse.categories.clear();
        app.browse.follow_instance = true;
        search(app, false);
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn side_row(ui: &mut Ui, label: &str, hint: Option<&str>, on: bool, icon: Option<Icon>) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    if on {
        ui.painter().rect_filled(r, radius(R_SM + 2), BG_4);
    } else {
        ui.painter().rect_filled(r, radius(R_SM + 2), alpha(BG_3, hover));
    }
    let mut x = r.left() + 12.0;
    if let Some(icon) = icon {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(x + 8.0, r.center().y), Vec2::splat(16.0)),
            icon,
            if on { TEXT_1 } else { TEXT_3 },
        );
        x += 28.0;
    } else {
        ui.painter().circle_filled(Pos2::new(x + 4.0, r.center().y), 4.0, if on { MODRINTH } else { TEXT_4 });
        x += 18.0;
    }
    let g = widgets::galley(ui, label, body_m(), if on { TEXT_1 } else { TEXT_2 }, f32::INFINITY);
    ui.painter().galley(Pos2::new(x, r.center().y - g.size().y / 2.0), g, TEXT_1);
    if let Some(hint) = hint {
        let g = widgets::galley(ui, hint, caption(), TEXT_3, f32::INFINITY);
        ui.painter().galley(Pos2::new(r.right() - 10.0 - g.size().x, r.center().y - g.size().y / 2.0), g, TEXT_3);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn results(app: &mut App, ui: &mut Ui) {
    let inst = target(app);
    let horizon = inst.as_ref().is_some_and(|i| i.loader == Loader::Horizon);
    // search row
    ui.horizontal(|ui| {
        let sort_w = 190.0;
        let r = Field::new(&mut app.browse.query, Id::new("browse-search"))
            .hint(if horizon { "Search Horizon mods" } else { "Search Modrinth" })
            .icon(Icon::Search)
            .kbd("Enter")
            .height(48.0)
            .width(ui.available_width() - sort_w - 12.0)
            .show(ui);
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            search(app, false);
        }
        if r.changed() && !horizon {
            // live search a moment after typing stops
            app.browse.typed_at = ui.input(|i| i.time);
        }
        if !horizon {
            let label = format!("Sort  {}", app.browse.sort.label());
            let sr = Button::new(&label).icon(Icon::Sort).width(sort_w).size(Size::Lg).show(ui);
            if sr.clicked() {
                crate::ui::shell::toggle(app, Popover::BrowseSort, sr.rect);
            }
        }
    });
    live_search(app, ui);
    ui.add_space(16.0);
    if horizon {
        horizon_results(app, ui, inst.as_ref());
        return;
    }
    let busy = app.services.search.busy();
    let kind_label = BROWSE_TYPES[app.browse.kind.min(3)].1.to_lowercase();
    // summary line
    let summary = if busy && app.browse.hits.is_empty() {
        "Searching Modrinth…".to_string()
    } else {
        let for_inst = inst
            .as_ref()
            .filter(|_| app.browse.follow_instance)
            .map(|i| format!(" · for {} {} {}", i.name, i.game_version, i.loader.label()))
            .unwrap_or_default();
        let q = if app.browse.query.trim().is_empty() {
            String::new()
        } else {
            format!(" for “{}”", app.browse.query.trim())
        };
        format!("{} {kind_label} on Modrinth{q}{for_inst}", rus_core::modrinth::short_count(app.browse.total as u64))
    };
    widgets::para(ui, &summary, body(), TEXT_2);
    ui.add_space(12.0);
    if let Some(error) = app.browse.error.clone() {
        let _ = widgets::empty_state(
            ui,
            Icon::Globe,
            "Modrinth could not be reached",
            &format!("{error} Check your connection and try again."),
            None,
        );
        ui.vertical_centered(|ui| {
            if Button::primary("Try again").icon(Icon::Refresh).show(ui).clicked() {
                app.browse.error = None;
                search(app, false);
            }
        });
        return;
    }
    if busy && app.browse.hits.is_empty() {
        for _ in 0..5 {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 112.0), Sense::hover());
            widgets::skeleton(ui.painter(), r, R_LG, app.now());
            ui.add_space(10.0);
        }
        return;
    }
    if app.browse.searched && app.browse.hits.is_empty() {
        widgets::empty_state(
            ui,
            Icon::Search,
            "Nothing found",
            "Try other words, or loosen the filters on the left.",
            None,
        );
        return;
    }
    let hits = app.browse.hits.clone();
    let kind = kind_of(app.browse.kind);
    for hit in &hits {
        result_row(app, ui, hit, inst.as_ref(), kind);
        ui.add_space(10.0);
    }
    if app.browse.hits.len() < app.browse.total {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            if Button::new("Load more").busy(busy).show(ui).clicked() && !busy {
                search(app, true);
            }
        });
    }
}

fn live_search(app: &mut App, ui: &Ui) {
    if app.browse.typed_at <= 0.0 {
        return;
    }
    let now = ui.input(|i| i.time);
    let text = app.browse.query.trim().to_string();
    let last = app.browse.last_query.as_ref().map(|q| q.text.clone()).unwrap_or_default();
    if text == last {
        app.browse.typed_at = 0.0;
        return;
    }
    if now - app.browse.typed_at > 0.45 {
        app.browse.typed_at = 0.0;
        search(app, false);
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
}

fn result_row(app: &mut App, ui: &mut Ui, hit: &Hit, inst: Option<&Instance>, kind: Option<Kind>) {
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 112.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with(&hit.project_id), response.hovered(), D_FAST);
    widgets::card(ui.painter(), r, hover);
    let icon = Rect::from_min_size(r.min + Vec2::new(18.0, 22.0), Vec2::splat(64.0));
    crate::ui::paint_project_icon(app, ui, icon, hit.icon_url.as_deref(), &hit.title);
    let tx = icon.right() + 18.0;
    let right_w = 210.0;
    let text_w = r.right() - right_w - tx;
    let mut job = egui::text::LayoutJob::default();
    job.append(&hit.title, 0.0, egui::TextFormat { font_id: semibold(17.0), color: TEXT_1, ..Default::default() });
    job.append(
        &format!("  by {}", hit.author),
        0.0,
        egui::TextFormat { font_id: small(), color: TEXT_3, ..Default::default() },
    );
    job.wrap.max_width = text_w;
    job.wrap.max_rows = 1;
    let g = ui.fonts(|f| f.layout_job(job));
    ui.painter().galley(Pos2::new(tx, r.top() + 18.0), g, TEXT_1);
    let g = widgets::galley_line(ui, &hit.description, body(), TEXT_2, text_w);
    ui.painter().galley(Pos2::new(tx, r.top() + 46.0), g, TEXT_2);
    // stats + categories
    let mut x = tx;
    let y = r.top() + 76.0;
    let date = hit.date_modified.get(0..10).unwrap_or("").to_string();
    for (ic, text) in [
        (Icon::Download, rus_core::modrinth::short_count(hit.downloads)),
        (Icon::Heart, rus_core::modrinth::short_count(hit.follows)),
        (Icon::Clock, date),
    ] {
        icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(x + 6.0, y + 10.0), Vec2::splat(12.0)), ic, TEXT_3);
        let g = widgets::galley(ui, &text, caption(), TEXT_3, f32::INFINITY);
        let w = g.size().x;
        ui.painter().galley(Pos2::new(x + 16.0, y + 3.0), g, TEXT_3);
        x += w + 34.0;
    }
    for c in hit.display_categories.iter().take(3) {
        let label = capitalize(&c.replace('-', " "));
        let s = widgets::chip_size(ui, &label, false);
        if x + s.x > r.right() - right_w {
            break;
        }
        widgets::chip_at(ui, Rect::from_min_size(Pos2::new(x, y - 2.0), s), &label, None, BG_4, LINE_2, TEXT_2);
        x += s.x + 6.0;
    }
    // compatibility + action
    let ax = r.right() - 18.0;
    let modpack = kind.is_none();
    match (inst, kind) {
        (Some(i), Some(k)) => {
            let fits = hit.versions.contains(&i.game_version)
                && (k != Kind::Mods || i.loader.modrinth().is_some_and(|l| hit.categories.iter().any(|c| c == l)));
            let (txt, color, ic) = if fits {
                (format!("Works on {} {}", i.game_version, i.loader.label()), TEXT_2, Icon::Check)
            } else {
                (format!("Not for {} {}", i.game_version, i.loader.label()), WARNING, Icon::Warning)
            };
            let g = widgets::galley_line(ui, &txt, caption(), color, right_w - 20.0);
            let gw = g.size().x;
            ui.painter().galley(Pos2::new(ax - gw, r.top() + 22.0), g, color);
            icons::paint(
                ui.painter(),
                Rect::from_center_size(Pos2::new(ax - gw - 10.0, r.top() + 29.0), Vec2::splat(12.0)),
                ic,
                color,
            );
            let installed = i.content.values().any(|m| m.project_id == hit.project_id);
            let busy = app.services.install_busy(i.id, &hit.project_id)
                || app.services.planning.as_deref() == Some(hit.project_id.as_str());
            let b = if installed {
                Button::new("Installed").kind(widgets::Kind::Success).icon(Icon::Check).size(Size::Sm).enabled(false)
            } else {
                Button::primary("Add")
                    .icon(Icon::Plus)
                    .size(Size::Sm)
                    .busy(busy)
                    .enabled(i.loader.runs_java_mods() || k != Kind::Mods)
            };
            let s = b.measure(ui);
            let br = Rect::from_min_size(Pos2::new(ax - s.x.max(96.0), r.top() + 46.0), Vec2::new(s.x.max(96.0), s.y));
            if b.show_at(ui, br, Id::new(("add", hit.project_id.as_str()))).clicked() && !installed && !busy {
                services::plan_install(app, i.id, k, hit.project_id.clone(), None);
                return;
            }
        }
        _ if modpack => {
            let busy = app.services.modpack_job.busy() || app.services.pack_install.is_some();
            let b = Button::primary("Create instance").icon(Icon::Plus).size(Size::Sm).busy(busy);
            let s = b.measure(ui);
            let br = Rect::from_min_size(Pos2::new(ax - s.x, r.top() + 46.0), s);
            if b.show_at(ui, br, Id::new(("pack", hit.project_id.as_str()))).clicked() && !busy {
                services::install_modpack(app, hit.project_id.clone(), hit.title.clone(), hit.icon_url.clone());
                return;
            }
        }
        _ => {}
    }
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if let Some(k) = kind {
            crate::ui::modals::open_details(app, &hit.project_id, k, inst.map(|i| i.id));
        } else {
            let _ = rus_core::paths::open(&format!("https://modrinth.com/modpack/{}", hit.slug));
        }
    }
}

fn horizon_results(app: &mut App, ui: &mut Ui, inst: Option<&Instance>) {
    let Some(inst) = inst else { return };
    if app.services.horizon.installed.is_none() {
        if widgets::notice(
            ui,
            Tone::Info,
            "Horizon's launcher is not installed yet.",
            "It comes from Horizon's GitHub releases, signature checked.",
            Some("Install"),
        ) {
            services::horizon_install(app);
        }
        return;
    }
    if let Some(error) = app.browse.error.clone() {
        widgets::notice(ui, Tone::Danger, "Horizon's catalogue did not answer.", &error, None);
        return;
    }
    if app.services.horizon_search.busy() {
        for _ in 0..4 {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.0), Sense::hover());
            widgets::skeleton(ui.painter(), r, R_LG, app.now());
            ui.add_space(10.0);
        }
        return;
    }
    let hits = app.browse.horizon_hits.clone();
    if hits.is_empty() {
        widgets::empty_state(ui, Icon::Search, "Nothing found", "Try other words or the other catalogue.", None);
        return;
    }
    let name = inst.horizon.as_ref().map(|h| h.instance.clone()).unwrap_or_else(|| inst.name.clone());
    for m in hits {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.0), Sense::hover());
        widgets::card(ui.painter(), r, 0.0);
        let icon = Rect::from_min_size(r.min + Vec2::new(18.0, 18.0), Vec2::splat(60.0));
        crate::ui::paint_project_icon(app, ui, icon, None, &m.title);
        let g = widgets::galley_line(
            ui,
            &format!("{}  by {}", m.title, m.author),
            semibold(16.0),
            TEXT_1,
            r.width() - 300.0,
        );
        ui.painter().galley(Pos2::new(icon.right() + 16.0, r.top() + 18.0), g, TEXT_1);
        let g = widgets::galley_line(ui, &m.summary, body(), TEXT_2, r.width() - 300.0);
        ui.painter().galley(Pos2::new(icon.right() + 16.0, r.top() + 44.0), g, TEXT_2);
        if !m.support.is_empty() {
            let g = widgets::galley(ui, &m.support, caption(), TEXT_3, f32::INFINITY);
            ui.painter().galley(Pos2::new(icon.right() + 16.0, r.top() + 68.0), g, TEXT_3);
        }
        let b = Rect::from_min_size(Pos2::new(r.right() - 116.0, r.center().y - 15.0), Vec2::new(96.0, 30.0));
        if Button::primary("Add")
            .icon(Icon::Plus)
            .size(Size::Sm)
            .busy(app.services.horizon_job.busy())
            .show_at(ui, b, Id::new(("hz-add", m.slug.as_str())))
            .clicked()
        {
            if let Some(installed) = app.services.horizon.installed.clone() {
                let (slug, source, name, id) = (m.slug.clone(), app.browse.horizon_source, name.clone(), inst.id);
                services::start_horizon(app, "Installing", move |p| {
                    let cli = rus_core::horizon::Cli::new(&installed.exe);
                    cli.install_mod(&slug, source, &name, p)?;
                    Ok(services::HorizonOutcome::Mods(id, cli.installed_mods(&name).unwrap_or_default()))
                });
            }
        }
        ui.add_space(10.0);
    }
}

fn popovers(app: &mut App, ui: &Ui) {
    crate::ui::shell::anchored(app, ui.ctx(), Popover::BrowseSort, true, 200.0, |app, ui| {
        for sort in Sort::ALL {
            if widgets::menu_row(ui, None, sort.label(), app.browse.sort == sort, false).clicked() {
                app.browse.sort = sort;
                app.popover = None;
                search(app, false);
            }
        }
    });
    crate::ui::shell::anchored(app, ui.ctx(), Popover::BrowseTarget, false, 290.0, |app, ui| {
        let list = app.state.instances.clone();
        for i in list {
            let on = target(app).is_some_and(|t| t.id == i.id);
            if widgets::menu_row(ui, None, &format!("{}  ·  {}", i.name, i.subtitle()), on, false).clicked() {
                app.browse.target = Some(i.id);
                app.browse.follow_instance = true;
                app.browse.loader = None;
                app.browse.version_filter = None;
                app.popover = None;
                search(app, false);
            }
        }
    });
}
