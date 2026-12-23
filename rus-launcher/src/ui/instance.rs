//! The instance page (Steam-style): hero with stats and the big Play button,
//! then tabs: Overview, Mods, Resource packs, Shader packs, Servers, Worlds.

use egui::{Color32, Id, Pos2, Rect, Sense, StrokeKind, Ui, Vec2};
use rus_core::content::{Item, Kind};
use rus_core::instance::{ContentSource, Instance, Loader, Server};

use crate::app::{App, InstanceTab, Join, Page};
use crate::icons::{self, Icon};
use crate::services::{self, PingState};
use crate::theme::*;
use crate::ui::modals::Modal;
use crate::ui::toasts::Undo;
use crate::widgets::{self, Button, Field, Size, Tone};

pub fn show(app: &mut App, ui: &mut Ui, id: u64) {
    let Some(inst) = app.state.instance(id).cloned() else {
        app.go(Page::Library);
        return;
    };
    if !app.instance_ui.scans.contains_key(&(id, Kind::Mods)) {
        app.refresh_instance(id);
    }
    egui::ScrollArea::vertical().id_salt(("instance", id)).auto_shrink([false, false]).show(ui, |ui| {
        hero(app, ui, &inst);
        egui::Frame::NONE
            .inner_margin(egui::Margin { left: PAGE_PAD as i8, right: PAGE_PAD as i8, top: 8, bottom: 40 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                tabs(app, ui, &inst);
                ui.add_space(20.0);
                match app.instance_ui.tab.unwrap_or(InstanceTab::Overview) {
                    InstanceTab::Overview => overview(app, ui, &inst),
                    InstanceTab::Content(kind) => content(app, ui, &inst, kind),
                    InstanceTab::Servers => servers(app, ui, &inst),
                    InstanceTab::Worlds => worlds(app, ui, &inst),
                }
            });
    });
}

fn hero(app: &mut App, ui: &mut Ui, inst: &Instance) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 300.0), Sense::hover());
    let painter = ui.painter_at(rect);
    crate::ui::paint_instance_art(app, ui, rect, inst, egui::CornerRadius::ZERO, 1.04);
    widgets::vertical_fade(&painter, rect, alpha(BG_1, 0.25), BG_1);
    widgets::horizontal_fade(
        &painter,
        Rect::from_min_max(rect.min, Pos2::new(rect.left() + rect.width() * 0.6, rect.bottom())),
        alpha(BG_1, 0.85),
        alpha(BG_1, 0.0),
    );
    let x = rect.left() + PAGE_PAD;
    let mut y = rect.top() + 52.0;
    // chips
    let mut cx = x;
    let chips: Vec<(String, Option<Color32>)> = {
        let mut v = vec![(inst.loader.label().to_string(), Some(loader_color(inst.loader)))];
        let drop = rus_core::versions::drop_name(&inst.game_version).map(|d| format!(" {d}")).unwrap_or_default();
        v.push((format!("◆ {}{drop}", inst.game_version), None));
        if app.state.selected == Some(inst.id) {
            v.push(("Selected".into(), None));
        }
        match &inst.origin {
            rus_core::instance::Origin::Imported { .. } => v.push(("Imported".into(), None)),
            rus_core::instance::Origin::Modpack { project, .. } => v.push((format!("Modpack · {project}"), None)),
            _ => {}
        }
        v
    };
    for (label, dot) in chips {
        let s = widgets::chip_size(ui, &label, dot.is_some());
        widgets::glass_chip(ui, Rect::from_min_size(Pos2::new(cx, y), s), &label, dot);
        cx += s.x + 8.0;
    }
    y += 36.0;
    // stat tiles on the right; the name keeps clear of them
    let tw = if width < 1100.0 { 140.0 } else { 164.0 };
    let tiles_left = rect.right() - PAGE_PAD - 3.0 * (tw + 10.0) + 10.0;
    let g = widgets::galley_line(ui, &inst.name, semibold(56.0), TEXT_1, (tiles_left - x - 24.0).max(200.0));
    ui.painter().galley(Pos2::new(x - 2.0, y), g, TEXT_1);
    y += 84.0;
    // buttons
    let play = Rect::from_min_size(Pos2::new(x, y), Vec2::new(176.0, 52.0));
    crate::ui::shell::play_button(app, ui, play, Some(inst.id), "hero");
    let edit = Button::new("Edit").icon(Icon::Pencil);
    let es = edit.measure(ui);
    let er = Rect::from_min_size(Pos2::new(play.right() + 10.0, y + 7.0), es);
    if edit.show_at(ui, er, Id::new("hero-edit")).clicked() {
        let m = Modal::edit(app, inst.id);
        app.open_modal(m);
    }
    let folder = Rect::from_min_size(Pos2::new(er.right() + 8.0, y + 7.0), Vec2::splat(38.0));
    if Button::new("")
        .icon(Icon::Folder)
        .show_at(ui, folder, Id::new("hero-folder"))
        .on_hover_text("Open folder")
        .clicked()
    {
        let p = inst.path(&app.root);
        let _ = std::fs::create_dir_all(&p);
        let _ = rus_core::paths::open(&p.to_string_lossy());
    }
    let pin = Rect::from_min_size(Pos2::new(folder.right() + 8.0, y + 7.0), Vec2::splat(38.0));
    let pinned = app.state.is_pinned(inst.id);
    if Button::new("")
        .icon(Icon::Pin)
        .kind(if pinned { widgets::Kind::Success } else { widgets::Kind::Secondary })
        .show_at(ui, pin, Id::new("hero-pin"))
        .on_hover_text(if pinned { "Unpin from dock" } else { "Pin to dock" })
        .clicked()
    {
        if !app.state.toggle_pin(inst.id) {
            app.toast_info("The dock is full", "Five instances at most. Unpin one first.");
        }
        app.save_soon();
    }
    // stat tiles on the right
    let disk = app.services.disk.get(&inst.id).copied();
    let tiles = [
        ("Played", widgets::played(inst.play_secs)),
        ("Last played", widgets::ago(inst.last_played)),
        ("On disk", disk.map(widgets::bytes_label).unwrap_or_else(|| "…".into())),
    ];
    let mut tx = tiles_left;
    for (label, value) in tiles {
        let t = Rect::from_min_size(Pos2::new(tx, rect.top() + 88.0), Vec2::new(tw, 72.0));
        ui.painter().rect_filled(t, radius(R_LG), GLASS);
        ui.painter().rect_stroke(t, radius(R_LG), line(LINE_2), StrokeKind::Inside);
        let g = widgets::overline_galley(ui, label, TEXT_3);
        ui.painter().galley(t.min + Vec2::new(16.0, 14.0), g, TEXT_3);
        let g = widgets::galley_line(ui, &value, semibold(19.0), TEXT_1, tw - 28.0);
        ui.painter().galley(t.min + Vec2::new(16.0, 34.0), g, TEXT_1);
        tx += tw + 10.0;
    }
    // facts line
    let memory = inst.memory_mb.unwrap_or(app.state.settings.memory_mb);
    let java = if inst.loader == Loader::Horizon {
        "Rust engine".to_string()
    } else {
        format!("Java {}", java_for(&inst.game_version))
    };
    let path = inst.path(&app.root);
    let facts = [
        (Icon::Cup, java),
        (Icon::Gauge, format!("{} GB", (memory as f32 / 1024.0 * 10.0).round() / 10.0)),
        (Icon::Folder, path.display().to_string()),
    ];
    // facts line right of the buttons; the path gives way first when narrow
    let mut fx = rect.right() - PAGE_PAD;
    let room = fx - (pin.right() + 24.0);
    let short: f32 = facts[..2].iter().map(|(_, t)| widgets::text_width(ui, t, small()) + 34.0).sum();
    let path_w = (room - short - 34.0).min(300.0);
    for (i, (icon, text)) in facts.iter().enumerate().rev() {
        let max_w = if i == 2 { path_w } else { f32::INFINITY };
        if max_w < 80.0 {
            continue;
        }
        let g = widgets::galley_line(ui, text, small(), TEXT_3, max_w);
        fx -= g.size().x;
        ui.painter().galley(Pos2::new(fx, play.center().y - g.size().y / 2.0), g, TEXT_3);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(fx - 12.0, play.center().y), Vec2::splat(14.0)),
            *icon,
            TEXT_3,
        );
        fx -= 34.0;
    }
}

/// The Java major a version needs, as Mojang publishes it (no network).
pub fn java_for(version: &str) -> u32 {
    let v = rus_core::versions::GameVersion::parse(version);
    let p = rus_core::versions::GameVersion::parse;
    if v >= p("26.1") {
        25
    } else if v >= p("1.20.5") {
        21
    } else if v >= p("1.18") {
        17
    } else if v >= p("1.17") {
        16
    } else {
        8
    }
}

fn tabs(app: &mut App, ui: &mut Ui, inst: &Instance) {
    let count = |kind| app.instance_ui.scans.get(&(inst.id, kind)).map(|v: &Vec<Item>| v.len());
    let horizon = inst.loader == Loader::Horizon;
    let mods = if horizon {
        app.services.horizon.mods.get(&inst.id).map(|m| m.len())
    } else {
        count(Kind::Mods).map(|n| n + inst.pending.iter().filter(|p| p.kind == "mod").count())
    };
    let worlds = app.instance_ui.worlds.get(&inst.id).map(|w| w.len());
    let mut list: Vec<(InstanceTab, &str, Option<usize>)> = vec![
        (InstanceTab::Overview, "Overview", None),
        (InstanceTab::Content(Kind::Mods), "Mods", mods),
        (InstanceTab::Content(Kind::ResourcePacks), "Resource packs", count(Kind::ResourcePacks)),
        (InstanceTab::Content(Kind::ShaderPacks), "Shader packs", count(Kind::ShaderPacks)),
        (InstanceTab::Servers, "Servers", Some(inst.servers.len())),
        (InstanceTab::Worlds, "Worlds", worlds),
    ];
    if horizon {
        // Horizon keeps packs inside its own launcher's data; Rus shows its mods, servers and worlds.
        list.retain(|(t, _, _)| !matches!(t, InstanceTab::Content(Kind::ResourcePacks | Kind::ShaderPacks)));
    }
    let current = app.instance_ui.tab.unwrap_or(InstanceTab::Overview);
    let selected = list.iter().position(|(t, _, _)| *t == current).unwrap_or(0);
    let items: Vec<(&str, Option<usize>)> = list.iter().map(|(_, l, c)| (*l, *c)).collect();
    if let Some(i) = widgets::tabs(ui, Id::new(("inst-tabs", inst.id)), &items, selected) {
        app.instance_ui.tab = Some(list[i].0);
        app.instance_ui.filter.clear();
        if list[i].0 == InstanceTab::Content(Kind::Mods) && horizon {
            load_horizon_mods(app, inst);
        }
    }
}

fn load_horizon_mods(app: &mut App, inst: &Instance) {
    let Some(installed) = app.services.horizon.installed.clone() else { return };
    let name = inst.horizon.as_ref().map(|h| h.instance.clone()).unwrap_or_else(|| inst.name.clone());
    let id = inst.id;
    services::start_horizon(app, "Reading Horizon mods", move |_| {
        let cli = rus_core::horizon::Cli::new(&installed.exe);
        Ok(services::HorizonOutcome::Mods(id, cli.installed_mods(&name).unwrap_or_default()))
    });
}

fn panel(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(BG_2)
        .stroke(line(LINE_1))
        .corner_radius(radius(R_LG))
        .inner_margin(egui::Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::overline_label(ui, title);
            ui.add_space(8.0);
            add(ui);
        });
}

/* ------------------------------------------------------------- overview */

fn overview(app: &mut App, ui: &mut Ui, inst: &Instance) {
    let width = ui.available_width();
    let gap = 18.0;
    let col = (width - gap) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.vertical(|ui| {
            ui.set_width(col);
            panel(ui, "Version", |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
                let icon = Rect::from_min_size(r.min, Vec2::splat(64.0));
                if inst.loader == Loader::Horizon {
                    crate::ui::paint_horizon_art(ui, icon, radius(R_MD));
                } else if let Some(t) = crate::ui::version_icon(app, &inst.game_version) {
                    crate::ui::paint_cover(ui, icon, &t, radius(R_MD), 1.0, Color32::WHITE);
                }
                let g =
                    widgets::galley(ui, &format!("Minecraft {}", inst.game_version), title(), TEXT_1, f32::INFINITY);
                ui.painter().galley(Pos2::new(icon.right() + 14.0, r.top() + 8.0), g, TEXT_1);
                let loader = match (&inst.loader, &inst.loader_version) {
                    (Loader::Vanilla, _) => "Vanilla, no mod loader".to_string(),
                    (Loader::Horizon, _) => format!(
                        "Horizon {}",
                        inst.horizon.as_ref().and_then(|h| h.version.clone()).unwrap_or_else(|| "latest".into())
                    ),
                    (l, Some(v)) => format!("{} {v}", l.label()),
                    (l, None) => format!("{} · newest stable", l.label()),
                };
                let g = widgets::galley(ui, &loader, small(), TEXT_2, f32::INFINITY);
                ui.painter().galley(Pos2::new(icon.right() + 14.0, r.top() + 32.0), g, TEXT_2);
                ui.add_space(10.0);
                let status = match &inst.installed_profile {
                    Some(p) => (Tone::Success, format!("Installed ({p}). Play starts straight away.")),
                    None if inst.loader == Loader::Horizon => (
                        Tone::Info,
                        "First play installs Horizon's launcher from its signed GitHub release, then vanilla 26.4.1 for Horizon to build from.".into(),
                    ),
                    None => (Tone::Info, "Downloads on first play: game, libraries, assets and Java if needed.".into()),
                };
                widgets::para(ui, &status.1, small(), status.0.color());
            });
            if inst.loader != Loader::Horizon {
                ui.add_space(gap);
                panel(ui, "Content health", |ui| {
                    let all: Vec<Item> = Kind::ALL
                        .iter()
                        .flat_map(|k| app.instance_ui.scans.get(&(inst.id, *k)).cloned().unwrap_or_default())
                        .collect();
                    let off = all.iter().filter(|i| !i.enabled).count();
                    let updates = app.services.updates.keys().filter(|(i, _)| *i == inst.id).count();
                    let pending = inst.pending.len();
                    let rows = [
                        (
                            Icon::Refresh,
                            format!("{updates} update{} available", if updates == 1 { "" } else { "s" }),
                            if updates > 0 { WARNING } else { TEXT_2 },
                        ),
                        (Icon::Close, format!("{off} item{} switched off", if off == 1 { "" } else { "s" }), TEXT_2),
                        (
                            Icon::Download,
                            format!("{pending} listed from an older version, not downloaded"),
                            if pending > 0 { INFO } else { TEXT_2 },
                        ),
                    ];
                    for (icon, text, color) in rows {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                            icons::paint(ui.painter(), r, icon, color);
                            widgets::para(ui, &text, body(), color);
                        });
                    }
                    ui.add_space(8.0);
                    if inst.loader != Loader::Horizon {
                        let busy = app.services.update_job.busy();
                        if Button::new("Check for updates").icon(Icon::Refresh).size(Size::Sm).busy(busy).show(ui).clicked()
                            && !busy
                        {
                            services::check_updates(app, inst.id);
                        }
                    }
                });
            }
        });
        ui.vertical(|ui| {
            ui.set_width(col);
            panel(ui, "Worlds", |ui| {
                let worlds = app.instance_ui.worlds.get(&inst.id).cloned().unwrap_or_default();
                if worlds.is_empty() {
                    widgets::para(ui, "No worlds yet. Make one in game and it shows here.", small(), TEXT_3);
                }
                for w in worlds.iter().take(3) {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        icons::paint(ui.painter(), r, Icon::World, TEXT_3);
                        widgets::para(ui, &format!("{}  ·  {}", w.name, w.mode), body(), TEXT_1);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if Button::new("Play").size(Size::Sm).show(ui).clicked() {
                                services::play(app, inst.id, Join::World(w.folder.clone()));
                            }
                        });
                    });
                }
            });
            ui.add_space(gap);
            panel(ui, "Servers", |ui| {
                if inst.servers.is_empty() {
                    widgets::para(ui, "No servers. Add one on the Servers tab.", small(), TEXT_3);
                }
                for s in inst.servers.iter().take(3) {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        icons::paint(ui.painter(), r, Icon::Server, TEXT_3);
                        widgets::para(ui, &format!("{}  ·  {}", s.name, s.address), body(), TEXT_1);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if Button::new("Join").size(Size::Sm).show(ui).clicked() {
                                services::play(app, inst.id, Join::Server(s.address.clone()));
                            }
                        });
                    });
                }
            });
            ui.add_space(gap);
            if inst.loader == Loader::Horizon {
                panel(ui, "Horizon", |ui| {
                    widgets::para(ui, rus_core::horizon::NOTICE, small(), TEXT_3);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if Button::new("playhorizon.dev").icon(Icon::External).size(Size::Sm).show(ui).clicked() {
                            let _ = rus_core::paths::open(rus_core::horizon::WEBSITE);
                        }
                        if Button::new("Horizon settings").icon(Icon::Gear).size(Size::Sm).show(ui).clicked() {
                            app.go(Page::Settings(crate::app::SettingsSection::Horizon));
                        }
                    });
                });
            }
        });
    });
}

/* -------------------------------------------------------------- content */

fn content(app: &mut App, ui: &mut Ui, inst: &Instance, kind: Kind) {
    if inst.loader == Loader::Horizon {
        if kind == Kind::Mods {
            horizon_mods(app, ui, inst);
            return;
        }
    } else if kind == Kind::Mods && inst.loader == Loader::Vanilla {
        if widgets::empty_state(
            ui,
            Icon::Puzzle,
            "Vanilla runs no mods",
            "Mods need a loader. Make a Fabric copy of this instance: same worlds and settings, with Fabric.",
            Some("Make a Fabric copy"),
        ) {
            let root = app.root.clone();
            match app.state.duplicate(&root, inst.id) {
                Ok(id) => {
                    if let Some(copy) = app.state.instance_mut(id) {
                        copy.loader = Loader::Fabric;
                        copy.name = format!("{} (Fabric)", inst.name);
                        copy.installed_profile = None;
                    }
                    app.save_soon();
                    app.go(Page::Instance(id));
                }
                Err(error) => app.toast_error("Could not copy", &error.to_string()),
            }
        }
        return;
    }
    let dir = inst.path(&app.root);
    // toolbar
    ui.horizontal(|ui| {
        Field::new(&mut app.instance_ui.filter, Id::new("content-filter"))
            .hint(&format!("Filter {}", kind.label().to_lowercase()))
            .icon(Icon::Search)
            .width(260.0)
            .show(ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if Button::new("").icon(Icon::Folder).width(38.0).show(ui).on_hover_text("Open folder").clicked() {
                let p = dir.join(kind.folder());
                let _ = std::fs::create_dir_all(&p);
                let _ = rus_core::paths::open(&p.to_string_lossy());
            }
            let browse_label = format!("Browse {}", kind.label().to_lowercase());
            if Button::primary(&browse_label).icon(Icon::Compass).show(ui).clicked() {
                app.browse.target = Some(inst.id);
                app.browse.kind = match kind {
                    Kind::Mods => 0,
                    Kind::ResourcePacks => 1,
                    Kind::ShaderPacks => 2,
                };
                app.go(Page::Browse);
                crate::ui::browse::search(app, false);
            }
            let can = !app.instance_ui.add_name.trim().is_empty();
            if Button::new("Add").enabled(can).busy(app.services.plan_job.busy()).show(ui).clicked() {
                add_by_name(app, inst, kind);
            }
            let r = Field::new(&mut app.instance_ui.add_name, Id::new("content-add"))
                .hint(&format!("Add a {} by name", kind.singular()))
                .icon(Icon::Plus)
                .width(290.0)
                .show(ui);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add_by_name(app, inst, kind);
            }
            if kind == Kind::Mods
                && Button::new("")
                    .icon(Icon::Refresh)
                    .width(38.0)
                    .busy(app.services.update_job.busy())
                    .show(ui)
                    .on_hover_text("Check for updates")
                    .clicked()
            {
                services::check_updates(app, inst.id);
            }
        });
    });
    ui.add_space(14.0);
    let filter = app.instance_ui.filter.trim().to_lowercase();
    let items: Vec<Item> = app
        .instance_ui
        .scans
        .get(&(inst.id, kind))
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| {
            filter.is_empty()
                || i.title().to_lowercase().contains(&filter)
                || i.file_name.to_lowercase().contains(&filter)
        })
        .collect();
    let pending: Vec<rus_core::instance::Pending> =
        inst.pending.iter().filter(|p| p.kind == kind.project_type()).cloned().collect();
    // installs in flight for this instance
    let busy: Vec<String> =
        app.services.installs.iter().filter(|j| j.instance == inst.id).map(|j| j.title.clone()).collect();
    if items.is_empty() && pending.is_empty() && busy.is_empty() {
        let text = if filter.is_empty() {
            format!(
                "Find {} on Browse, add one by name above, or drop files into the {} folder.",
                kind.label().to_lowercase(),
                kind.folder()
            )
        } else {
            "Nothing matches the filter.".into()
        };
        let _ = widgets::empty_state(ui, Icon::Cube, &format!("No {} yet", kind.label().to_lowercase()), &text, None);
        return;
    }
    // header row
    let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let w = head.width();
    for (label, x) in [("Name", 134.0), ("Source", w * 0.66), ("Status", w * 0.79), ("", w - 80.0)] {
        let g = widgets::overline_galley(ui, label, TEXT_4);
        ui.painter().galley(Pos2::new(head.left() + x, head.top() + 4.0), g, TEXT_4);
    }
    egui::Frame::NONE.fill(BG_2).stroke(line(LINE_1)).corner_radius(radius(R_LG)).show(ui, |ui| {
        for title in &busy {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
            widgets::spinner(
                ui.painter(),
                Rect::from_center_size(Pos2::new(r.left() + 40.0, r.center().y), Vec2::splat(18.0)),
                ACCENT,
                ui.input(|i| i.time),
            );
            let g = widgets::galley(ui, &format!("Installing {title}…"), body_m(), TEXT_2, f32::INFINITY);
            ui.painter().galley(Pos2::new(r.left() + 134.0, r.center().y - g.size().y / 2.0), g, TEXT_2);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        for p in &pending {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.0), Sense::hover());
            let icon = Rect::from_min_size(Pos2::new(r.left() + 76.0, r.center().y - 22.0), Vec2::splat(44.0));
            crate::ui::paint_project_icon(app, ui, icon, p.icon_url.as_deref(), &p.title);
            let g = widgets::galley(ui, &p.title, semibold(15.0), TEXT_2, f32::INFINITY);
            ui.painter().galley(Pos2::new(r.left() + 134.0, r.top() + 12.0), g, TEXT_2);
            let g = widgets::galley_line(
                ui,
                "Listed by an older Rus Launcher, never downloaded.",
                small(),
                TEXT_3,
                r.width() * 0.5,
            );
            ui.painter().galley(Pos2::new(r.left() + 134.0, r.top() + 36.0), g, TEXT_3);
            let b = Rect::from_min_size(Pos2::new(r.right() - 190.0, r.center().y - 15.0), Vec2::new(90.0, 30.0));
            if Button::primary("Install")
                .size(Size::Sm)
                .show_at(ui, b, Id::new(("pending", p.title.as_str())))
                .clicked()
            {
                match &p.slug {
                    Some(slug) => services::plan_install(app, inst.id, kind, slug.clone(), None),
                    None => {
                        app.instance_ui.add_name = p.title.clone();
                        add_by_name(app, inst, kind);
                    }
                }
            }
            let x = Rect::from_min_size(Pos2::new(r.right() - 90.0, r.center().y - 15.0), Vec2::new(70.0, 30.0));
            if Button::ghost("Forget").size(Size::Sm).show_at(ui, x, Id::new(("pending-x", p.title.as_str()))).clicked()
            {
                let title = p.title.clone();
                if let Some(i) = app.state.instance_mut(inst.id) {
                    i.pending.retain(|q| q.title != title);
                }
                app.save_soon();
            }
        }
        for (n, item) in items.iter().enumerate() {
            content_row(app, ui, inst, kind, item, n + 1 < items.len());
        }
    });
}

fn content_row(app: &mut App, ui: &mut Ui, inst: &Instance, kind: Kind, item: &Item, divider: bool) {
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 72.0), Sense::hover());
    let hover = ui.ctx().animate_bool_with_time(response.id.with(&item.key), response.hovered(), D_FAST);
    ui.painter().rect_filled(r.shrink(2.0), radius(R_MD), alpha(BG_3, hover));
    if divider {
        ui.painter().line_segment(
            [r.left_bottom() + Vec2::new(18.0, 0.0), r.right_bottom() - Vec2::new(18.0, 0.0)],
            line(LINE_1),
        );
    }
    let dim = if item.enabled { 1.0 } else { 0.5 };
    // switch
    let sw = Rect::from_min_size(Pos2::new(r.left() + 18.0, r.center().y - 11.0), Vec2::new(40.0, 22.0));
    let sid = Id::new(("content-switch", inst.id, item.key.as_str()));
    let sr = ui.interact(sw, sid, Sense::click());
    widgets::paint_switch(ui, sw, item.enabled, sid);
    if sr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        match rus_core::content::set_enabled(&inst.path(&app.root), &item.rel, !item.enabled) {
            Ok(_) => app.refresh_instance(inst.id),
            Err(error) => app.toast_error("Could not switch it", &error.to_string()),
        }
    }
    let icon = Rect::from_min_size(Pos2::new(r.left() + 76.0, r.center().y - 22.0), Vec2::splat(44.0));
    let title = item.title();
    ui.scope(|ui| {
        ui.set_opacity(dim);
        crate::ui::paint_project_icon(app, ui, icon, item.meta.as_ref().and_then(|m| m.icon_url.as_deref()), &title);
    });
    let tx = r.left() + 134.0;
    let name_w = r.width() * 0.66 - 150.0;
    let g = widgets::galley_line(ui, &title, semibold(15.0), alpha(TEXT_1, dim), name_w * 0.6);
    let gw = g.size().x;
    ui.painter().galley(Pos2::new(tx, r.top() + 14.0), g, TEXT_1);
    let version = item
        .meta
        .as_ref()
        .map(|m| m.version_number.clone())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| widgets::bytes_label(item.size));
    let g = widgets::galley_line(ui, &version, small(), TEXT_3, name_w - gw - 10.0);
    ui.painter().galley(Pos2::new(tx + gw + 10.0, r.top() + 16.0), g, TEXT_3);
    let desc = item
        .meta
        .as_ref()
        .map(|m| m.description.clone())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| item.file_name.clone());
    let g = widgets::galley_line(ui, &desc, small(), alpha(TEXT_2, dim), name_w);
    ui.painter().galley(Pos2::new(tx, r.top() + 40.0), g, TEXT_2);
    // source
    let (source, dot) = match item.meta.as_ref().map(|m| m.source) {
        Some(ContentSource::Modrinth) => ("Modrinth", Some(MODRINTH)),
        Some(ContentSource::Dependency) => ("Auto-installed", None),
        Some(ContentSource::Modpack) => ("Modpack", None),
        _ if item.meta.as_ref().is_some_and(|m| !m.project_id.is_empty()) => ("Added by hand · on Modrinth", None),
        _ => ("Added by hand", None),
    };
    let sx = r.left() + r.width() * 0.66;
    if let Some(dot) = dot {
        ui.painter().circle_filled(Pos2::new(sx + 4.0, r.center().y), 4.0, dot);
    } else {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(sx + 5.0, r.center().y), Vec2::splat(12.0)),
            if source == "Auto-installed" { Icon::Key } else { Icon::Folder },
            TEXT_3,
        );
    }
    let g = widgets::galley_line(ui, source, small(), TEXT_2, r.width() * 0.13 - 20.0);
    ui.painter().galley(Pos2::new(sx + 16.0, r.center().y - g.size().y / 2.0), g, TEXT_2);
    // status
    let update = app.services.updates.get(&(inst.id, item.key.clone())).cloned();
    let stx = r.left() + r.width() * 0.79;
    let (label, color, ic) = match (&update, item.enabled) {
        (Some(u), _) => (format!("Update {}", u.version.version_number), INFO, Some(Icon::Refresh)),
        (None, true) => ("Enabled".to_string(), SUCCESS, None),
        (None, false) => ("Disabled".to_string(), TEXT_3, None),
    };
    let pw = widgets::status_pill_width(ui, &label, ic.is_some()).min(r.width() * 0.13);
    let pill = Rect::from_min_size(Pos2::new(stx, r.center().y - 12.0), Vec2::new(pw, 24.0));
    widgets::status_pill(ui, pill, &label, color, ic);
    if let Some(u) = update {
        let pr = ui.interact(pill, Id::new(("update", inst.id, item.key.as_str())), Sense::click());
        if pr.on_hover_text("Install this update").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            services::plan_install(app, inst.id, kind, u.version.project_id.clone(), Some(u.version.id.clone()));
        }
    }
    // actions
    let trash = Rect::from_center_size(Pos2::new(r.right() - 32.0, r.center().y), Vec2::splat(32.0));
    let tr = ui.interact(trash, Id::new(("remove", inst.id, item.key.as_str())), Sense::click());
    if widgets::icon_button_at(ui, trash, tr, Icon::Trash, "Remove", false).clicked() {
        match rus_core::content::remove(&inst.path(&app.root), &item.rel) {
            Ok(trashed) => {
                let meta = app.state.instance_mut(inst.id).and_then(|i| i.content.remove(&item.key));
                app.save_soon();
                app.refresh_instance(inst.id);
                app.toast_undo(
                    &format!("{title} removed"),
                    "",
                    Undo::Restore { instance: inst.id, trashed, rel: item.rel.clone(), meta },
                );
            }
            Err(error) => app.toast_error("Could not remove it", &error.to_string()),
        }
    }
    if let Some(meta) = item.meta.as_ref().filter(|m| !m.project_id.is_empty()) {
        let info = Rect::from_center_size(Pos2::new(r.right() - 68.0, r.center().y), Vec2::splat(32.0));
        let ir = ui.interact(info, Id::new(("info", inst.id, item.key.as_str())), Sense::click());
        if widgets::icon_button_at(ui, info, ir, Icon::Info, "Details", false).clicked() {
            crate::ui::modals::open_details(app, &meta.project_id.clone(), kind, Some(inst.id));
        }
    }
}

/// Looks a typed name up on Modrinth (in the background) and installs the best match.
fn add_by_name(app: &mut App, inst: &Instance, kind: Kind) {
    let name = app.instance_ui.add_name.trim().to_string();
    if name.is_empty() {
        return;
    }
    app.instance_ui.add_name.clear();
    services::plan_by_name(app, inst.id, kind, name);
}

fn horizon_mods(app: &mut App, ui: &mut Ui, inst: &Instance) {
    if app.services.horizon.installed.is_none() {
        widgets::notice(
            ui,
            Tone::Info,
            "Horizon mods come through Horizon's launcher.",
            "It is installed on first play, or from Settings → Horizon.",
            Some("Install now"),
        )
        .then(|| services::horizon_install(app));
        return;
    }
    ui.horizontal(|ui| {
        if Button::primary("Browse Horizon mods").icon(Icon::Compass).show(ui).clicked() {
            app.browse.target = Some(inst.id);
            app.go(Page::Browse);
            crate::ui::browse::search(app, false);
        }
        if Button::new("Mod catalogue on playhorizon.dev").icon(Icon::External).show(ui).clicked() {
            let _ = rus_core::paths::open(rus_core::horizon::MODS_PAGE);
        }
        if Button::new("").icon(Icon::Refresh).width(38.0).busy(app.services.horizon_job.busy()).show(ui).clicked() {
            load_horizon_mods(app, inst);
        }
    });
    ui.add_space(14.0);
    let list = app.services.horizon.mods.get(&inst.id).cloned();
    match list {
        None => {
            if !app.services.horizon_job.busy() {
                load_horizon_mods(app, inst);
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 160.0), Sense::hover());
            for i in 0..2 {
                widgets::skeleton(
                    ui.painter(),
                    Rect::from_min_size(r.min + Vec2::new(0.0, i as f32 * 76.0), Vec2::new(r.width(), 66.0)),
                    R_LG,
                    app.now(),
                );
            }
        }
        Some(list) if list.is_empty() => {
            widgets::empty_state(
                ui,
                Icon::Puzzle,
                "No Horizon mods yet",
                "Horizon mods (.hmod) come from Horizon's reviewed registry, and Horizon can port some Java mods.",
                None,
            );
        }
        Some(list) => {
            let name = inst.horizon.as_ref().map(|h| h.instance.clone()).unwrap_or_else(|| inst.name.clone());
            for m in list {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
                widgets::card(ui.painter(), r, 0.0);
                let icon = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0), Vec2::splat(40.0));
                crate::ui::paint_project_icon(app, ui, icon, None, &m.title);
                let g =
                    widgets::galley(ui, &format!("{}  {}", m.title, m.version), semibold(14.5), TEXT_1, f32::INFINITY);
                ui.painter().galley(Pos2::new(icon.right() + 12.0, r.top() + 12.0), g, TEXT_1);
                let g = widgets::galley_line(ui, &m.slug, caption(), TEXT_3, r.width() - 200.0);
                ui.painter().galley(Pos2::new(icon.right() + 12.0, r.top() + 34.0), g, TEXT_3);
                let b = Rect::from_min_size(Pos2::new(r.right() - 100.0, r.center().y - 15.0), Vec2::new(84.0, 30.0));
                if Button::ghost("Remove")
                    .size(Size::Sm)
                    .show_at(ui, b, Id::new(("hz-remove", m.slug.as_str())))
                    .clicked()
                {
                    if let Some(installed) = app.services.horizon.installed.clone() {
                        let (slug, name, id) = (m.slug.clone(), name.clone(), inst.id);
                        services::start_horizon(app, "Removing", move |_| {
                            let cli = rus_core::horizon::Cli::new(&installed.exe);
                            cli.remove_mod(&slug, &name)?;
                            Ok(services::HorizonOutcome::Mods(id, cli.installed_mods(&name).unwrap_or_default()))
                        });
                    }
                }
                ui.add_space(8.0);
            }
        }
    }
}

/* -------------------------------------------------------------- servers */

fn servers(app: &mut App, ui: &mut Ui, inst: &Instance) {
    let now = app.now();
    if inst.servers.is_empty() {
        widgets::empty_state(
            ui,
            Icon::Server,
            "No servers yet",
            "Add a server below. It also shows in the game's Multiplayer list.",
            None,
        );
    }
    for (index, s) in inst.servers.iter().enumerate() {
        app.services.ping(&s.address, now);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 72.0), Sense::hover());
        widgets::card(ui.painter(), r, 0.0);
        let icon = Rect::from_min_size(r.min + Vec2::new(14.0, 14.0), Vec2::splat(44.0));
        ui.painter().rect_filled(icon, radius(R_MD), BG_4);
        icons::paint(ui.painter(), Rect::from_center_size(icon.center(), Vec2::splat(20.0)), Icon::Server, TEXT_2);
        let g = widgets::galley(ui, &s.name, semibold(15.0), TEXT_1, f32::INFINITY);
        ui.painter().galley(Pos2::new(icon.right() + 14.0, r.top() + 14.0), g, TEXT_1);
        let (status, color) = match app.services.pings.get(&s.address).map(|(p, _)| p.clone()) {
            Some(PingState::Online(st)) => (
                format!(
                    "{}  ·  {}/{} players  ·  {} ms  ·  {}",
                    s.address,
                    st.online,
                    st.max,
                    st.latency_ms,
                    st.motd.lines().next().unwrap_or("")
                ),
                SUCCESS,
            ),
            Some(PingState::Offline) => (format!("{}  ·  not answering", s.address), DANGER),
            _ => (format!("{}  ·  pinging…", s.address), TEXT_3),
        };
        ui.painter().circle_filled(Pos2::new(icon.right() + 18.0, r.top() + 46.0), 3.5, color);
        let g = widgets::galley_line(ui, &status, small(), TEXT_3, r.width() - 330.0);
        ui.painter().galley(Pos2::new(icon.right() + 28.0, r.top() + 38.0), g, TEXT_3);
        let join = Rect::from_min_size(Pos2::new(r.right() - 150.0, r.center().y - 17.0), Vec2::new(90.0, 34.0));
        if Button::primary("Join").icon(Icon::Play).size(Size::Sm).show_at(ui, join, Id::new(("join", index))).clicked()
        {
            services::play(app, inst.id, Join::Server(s.address.clone()));
        }
        let trash = Rect::from_center_size(Pos2::new(r.right() - 32.0, r.center().y), Vec2::splat(32.0));
        let tr = ui.interact(trash, Id::new(("server-x", index)), Sense::click());
        if widgets::icon_button_at(ui, trash, tr, Icon::Trash, "Remove", false).clicked() {
            let removed = s.clone();
            if let Some(i) = app.state.instance_mut(inst.id) {
                i.servers.remove(index);
            }
            app.save_soon();
            app.toast_undo(
                &format!("{} removed", removed.name),
                "",
                Undo::Server { instance: inst.id, index, server: removed },
            );
        }
        ui.add_space(8.0);
    }
    ui.add_space(10.0);
    panel(ui, "Add a server", |ui| {
        ui.horizontal(|ui| {
            Field::new(&mut app.instance_ui.server_name, Id::new("server-name")).hint("Name").width(200.0).show(ui);
            Field::new(&mut app.instance_ui.server_address, Id::new("server-address"))
                .hint("Address, e.g. play.example.net")
                .icon(Icon::Globe)
                .width(ui.available_width() - 120.0)
                .show(ui);
            let can = !app.instance_ui.server_address.trim().is_empty();
            if Button::primary("Add").icon(Icon::Plus).enabled(can).show(ui).clicked() {
                let address = app.instance_ui.server_address.trim().to_string();
                let name = if app.instance_ui.server_name.trim().is_empty() {
                    address.clone()
                } else {
                    app.instance_ui.server_name.trim().to_string()
                };
                if let Some(i) = app.state.instance_mut(inst.id) {
                    i.servers.push(Server { name, address });
                }
                app.instance_ui.server_name.clear();
                app.instance_ui.server_address.clear();
                app.save_soon();
            }
        });
    });
}

/* --------------------------------------------------------------- worlds */

fn worlds(app: &mut App, ui: &mut Ui, inst: &Instance) {
    let list = app.instance_ui.worlds.get(&inst.id).cloned().unwrap_or_default();
    if list.is_empty() {
        widgets::empty_state(
            ui,
            Icon::World,
            "No worlds yet",
            "Play and create a world; it shows up here with Quick Play and backups.",
            None,
        );
        return;
    }
    let cols = 3;
    let gap = 16.0;
    let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    let h = 150.0;
    let rows = list.len().div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * (h + gap)), Sense::hover());
    let dir = inst.path(&app.root);
    for (i, world) in list.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(area.left() + (i % cols) as f32 * (w + gap), area.top() + (i / cols) as f32 * (h + gap)),
            Vec2::new(w, h),
        );
        widgets::card(ui.painter(), r, 0.0);
        let icon = Rect::from_min_size(r.min + Vec2::new(16.0, 16.0), Vec2::splat(56.0));
        let ctx = app.ctx.clone();
        match world.icon.as_ref().and_then(|p| app.textures.file(&ctx, &p.to_string_lossy())) {
            Some(t) => crate::ui::paint_cover(ui, icon, &t, radius(R_MD), 1.0, Color32::WHITE),
            None => {
                ui.painter().rect_filled(icon, radius(R_MD), BG_4);
                icons::paint(
                    ui.painter(),
                    Rect::from_center_size(icon.center(), Vec2::splat(24.0)),
                    Icon::World,
                    TEXT_3,
                );
            }
        }
        let g = widgets::galley_line(ui, &world.name, semibold(16.0), TEXT_1, w - 100.0);
        ui.painter().galley(Pos2::new(icon.right() + 14.0, r.top() + 18.0), g, TEXT_1);
        let sub = format!(
            "{}{} · {}",
            world.mode,
            if world.hardcore { " · Hardcore" } else { "" },
            widgets::bytes_label(world.size)
        );
        let g = widgets::galley(ui, &sub, small(), TEXT_3, f32::INFINITY);
        ui.painter().galley(Pos2::new(icon.right() + 14.0, r.top() + 42.0), g, TEXT_3);
        let g = widgets::galley(ui, &widgets::ago(Some(world.last_played / 1000)), caption(), TEXT_4, f32::INFINITY);
        ui.painter().galley(Pos2::new(icon.right() + 14.0, r.top() + 60.0), g, TEXT_4);
        let y = r.bottom() - 46.0;
        if Button::primary("Play")
            .icon(Icon::Play)
            .size(Size::Sm)
            .show_at(
                ui,
                Rect::from_min_size(Pos2::new(r.left() + 16.0, y), Vec2::new(86.0, 30.0)),
                Id::new(("world-play", i)),
            )
            .clicked()
        {
            services::play(app, inst.id, Join::World(world.folder.clone()));
        }
        if Button::new("Back up")
            .icon(Icon::Download)
            .size(Size::Sm)
            .show_at(
                ui,
                Rect::from_min_size(Pos2::new(r.left() + 110.0, y), Vec2::new(98.0, 30.0)),
                Id::new(("world-backup", i)),
            )
            .clicked()
        {
            match rus_core::worlds::backup(&dir, &world.folder) {
                Ok(path) => app.toast(
                    "World backed up",
                    &path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                ),
                Err(error) => app.toast_error("Backup failed", &error.to_string()),
            }
        }
        let folder = Rect::from_min_size(Pos2::new(r.left() + 216.0, y), Vec2::splat(30.0));
        let fr = ui.interact(folder, Id::new(("world-folder", i)), Sense::click());
        if widgets::icon_button_at(ui, folder, fr, Icon::Folder, "Open folder", false).clicked() {
            let _ = rus_core::paths::open(&dir.join("saves").join(&world.folder).to_string_lossy());
        }
    }
}
