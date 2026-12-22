//! The command palette (Ctrl K): play or open any instance, jump to any page
//! or settings section, run actions, and search Modrinth, all from the keyboard.

use egui::{Context, Id, Order, Pos2, Rect, Sense, StrokeKind, Vec2};

use crate::app::{App, Join, Page, SettingsSection};
use crate::icons::{self, Icon};
use crate::services;
use crate::theme::*;
use crate::ui::modals::Modal;
use crate::widgets::{self, Field};

pub struct Palette {
    pub query: String,
    pub index: usize,
    pub opened: f64,
}

impl Palette {
    pub fn new(now: f64) -> Self {
        Self { query: String::new(), index: 0, opened: now }
    }
}

#[derive(Clone)]
enum Action {
    Play(u64),
    Open(u64),
    Go(Page),
    NewInstance,
    Import,
    NewHorizon,
    CheckUpdates,
    OpenRoot,
    SearchMods(String),
}

struct Entry {
    icon: Icon,
    title: String,
    hint: String,
    action: Action,
}

fn entries(app: &App, query: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for i in &app.state.instances {
        out.push(Entry {
            icon: Icon::Play,
            title: format!("Play {}", i.name),
            hint: i.subtitle(),
            action: Action::Play(i.id),
        });
        out.push(Entry {
            icon: Icon::Library,
            title: format!("Open {}", i.name),
            hint: "Instance".into(),
            action: Action::Open(i.id),
        });
    }
    for (title, page, icon) in [
        ("Home", Page::Home, Icon::Home),
        ("Library", Page::Library, Icon::Library),
        ("Browse mods", Page::Browse, Icon::Compass),
    ] {
        out.push(Entry { icon, title: format!("Go to {title}"), hint: "Page".into(), action: Action::Go(page) });
    }
    for section in SettingsSection::ALL {
        out.push(Entry {
            icon: Icon::Gear,
            title: format!("Settings: {}", section.label()),
            hint: "Settings".into(),
            action: Action::Go(Page::Settings(section)),
        });
    }
    out.push(Entry {
        icon: Icon::Plus,
        title: "New instance".into(),
        hint: "Action".into(),
        action: Action::NewInstance,
    });
    out.push(Entry {
        icon: Icon::Upload,
        title: "Import instance or modpack".into(),
        hint: "Action".into(),
        action: Action::Import,
    });
    out.push(Entry {
        icon: Icon::Sun,
        title: "New Horizon instance".into(),
        hint: "Action".into(),
        action: Action::NewHorizon,
    });
    out.push(Entry {
        icon: Icon::Refresh,
        title: "Check for launcher updates".into(),
        hint: "Action".into(),
        action: Action::CheckUpdates,
    });
    out.push(Entry {
        icon: Icon::Folder,
        title: "Open the game folder".into(),
        hint: "Action".into(),
        action: Action::OpenRoot,
    });
    let q = query.trim().to_lowercase();
    let mut filtered: Vec<Entry> = if q.is_empty() {
        out.into_iter().filter(|e| !matches!(e.action, Action::Open(_))).take(12).collect()
    } else {
        let mut scored: Vec<(usize, Entry)> =
            out.into_iter().filter_map(|e| score(&e.title.to_lowercase(), &q).map(|s| (s, e))).collect();
        scored.sort_by_key(|(s, _)| *s);
        scored.into_iter().map(|(_, e)| e).take(10).collect()
    };
    if !q.is_empty() {
        filtered.push(Entry {
            icon: Icon::Search,
            title: format!("Search Modrinth for “{}”", query.trim()),
            hint: "Browse".into(),
            action: Action::SearchMods(query.trim().to_string()),
        });
    }
    filtered
}

/// Lower is better; `None` when the letters are not all there in order.
fn score(text: &str, query: &str) -> Option<usize> {
    if let Some(pos) = text.find(query) {
        return Some(pos);
    }
    let mut chars = text.chars().enumerate();
    let mut last = 0;
    for q in query.chars() {
        let (i, _) = chars.by_ref().find(|(_, c)| *c == q)?;
        last = i;
    }
    Some(100 + last)
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut palette) = app.palette.take() else { return };
    let screen = ctx.screen_rect();
    let t = ease_out(((ctx.input(|i| i.time) - palette.opened) as f32 / D_BASE).min(1.0));
    if t < 1.0 {
        ctx.request_repaint();
    }
    egui::Area::new(Id::new("palette-scrim")).order(Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, alpha(SCRIM, t * 0.8));
    });
    let list = entries(app, &palette.query);
    let (down, up, enter) = ctx.input(|i| {
        (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::Enter))
    });
    if down {
        palette.index = (palette.index + 1).min(list.len().saturating_sub(1));
    }
    if up {
        palette.index = palette.index.saturating_sub(1);
    }
    let mut chosen: Option<Action> = None;
    let mut keep = true;
    let area = egui::Area::new(Id::new("palette"))
        .order(Order::Foreground)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(Pos2::new(screen.center().x, 110.0 - 8.0 * (1.0 - t)))
        .show(ctx, |ui| {
            ui.set_opacity(t);
            widgets::popup_frame().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(620.0);
                let before = palette.query.clone();
                let response = Field::new(&mut palette.query, Id::new("palette-input"))
                    .hint("Type a command, an instance or a mod…")
                    .icon(Icon::Search)
                    .kbd("Esc")
                    .height(46.0)
                    .width(ui.available_width())
                    .show(ui);
                response.request_focus();
                if palette.query != before {
                    palette.index = 0;
                }
                ui.add_space(8.0);
                for (i, entry) in list.iter().enumerate() {
                    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
                    if row.hovered() && ui.input(|i| i.pointer.delta().length() > 0.0) {
                        palette.index = i;
                    }
                    let active = i == palette.index;
                    if active {
                        ui.painter().rect_filled(rect, radius(R_SM + 2), BG_5);
                        ui.painter().rect_stroke(rect, radius(R_SM + 2), line(LINE_2), StrokeKind::Inside);
                    }
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(16.0)),
                        entry.icon,
                        if active { ACCENT_HI } else { TEXT_3 },
                    );
                    let g = widgets::galley_line(ui, &entry.title, body_m(), TEXT_1, rect.width() - 200.0);
                    ui.painter().galley(Pos2::new(rect.left() + 42.0, rect.center().y - g.size().y / 2.0), g, TEXT_1);
                    let g = widgets::galley(ui, &entry.hint, caption(), TEXT_3, f32::INFINITY);
                    ui.painter().galley(
                        Pos2::new(rect.right() - 14.0 - g.size().x, rect.center().y - g.size().y / 2.0),
                        g,
                        TEXT_3,
                    );
                    if row.clicked() {
                        chosen = Some(entry.action.clone());
                    }
                }
                if list.is_empty() {
                    widgets::para(ui, "Nothing matches.", small(), TEXT_3);
                }
                ui.add_space(4.0);
                widgets::para(ui, "↑ ↓ to move · Enter to run · Esc to close", caption(), TEXT_4);
            });
        });
    if enter {
        chosen = list.get(palette.index).map(|e| e.action.clone());
    }
    let outside = ctx.input(|i| i.pointer.any_pressed())
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !area.response.rect.contains(p));
    if outside {
        keep = false;
    }
    if let Some(action) = chosen {
        keep = false;
        run(app, action);
    }
    if keep && app.palette.is_none() {
        app.palette = Some(palette);
    }
}

fn run(app: &mut App, action: Action) {
    match action {
        Action::Play(id) => services::play(app, id, Join::None),
        Action::Open(id) => {
            app.select(id);
            app.go(Page::Instance(id));
        }
        Action::Go(page) => app.go(page),
        Action::NewInstance => {
            let m = Modal::new_instance(app);
            app.open_modal(m);
        }
        Action::Import => {
            let m = Modal::import(app);
            app.open_modal(m);
        }
        Action::NewHorizon => {
            let m = Modal::new_horizon(app);
            app.open_modal(m);
        }
        Action::CheckUpdates => {
            app.services.release_job.start(Some(app.waker()), |_| rus_core::updater::latest());
            app.go(Page::Settings(SettingsSection::Launcher));
        }
        Action::OpenRoot => {
            let _ = std::fs::create_dir_all(&app.root.root);
            let _ = rus_core::paths::open(&app.root.root.to_string_lossy());
        }
        Action::SearchMods(q) => {
            app.browse.query = q;
            app.go(Page::Browse);
            crate::ui::browse::search(app, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_scores() {
        assert_eq!(score("play survival", "surv"), Some(5));
        assert!(score("settings: java", "sjv").is_some());
        assert!(score("home", "xyz").is_none());
        assert!(score("abc", "abc").unwrap() < score("a-b-c", "abc").unwrap());
    }
}
