//! Toasts: top-right, at most three, each with a life bar and an optional
//! Undo. They spring in and slide out, and never cover the play bar.

use std::path::PathBuf;

use egui::{Context, Id, Order, Pos2, Rect, Sense, StrokeKind, Vec2};

use crate::app::App;
use crate::icons::{self, Icon};
use crate::theme::*;
use crate::widgets::{self, Tone};

const LIFE: f64 = 5.0;

/// What Undo puts back.
#[derive(Debug, Clone)]
pub enum Undo {
    /// A removed file: back from the trash to its place.
    Restore {
        instance: u64,
        trashed: PathBuf,
        rel: String,
        meta: Option<rus_core::instance::ContentMeta>,
    },
    /// A removed server.
    Server { instance: u64, index: usize, server: rus_core::instance::Server },
}

pub struct Toast {
    pub id: u64,
    pub born: f64,
    pub tone: Tone,
    pub title: String,
    pub text: String,
    pub undo: Option<Undo>,
    pub leaving: Option<f64>,
}

#[derive(Default)]
pub struct Toasts {
    pub list: Vec<Toast>,
    next: u64,
}

impl Toasts {
    pub fn push(&mut self, now: f64, tone: Tone, title: &str, text: &str, undo: Option<Undo>) {
        self.next += 1;
        self.list.push(Toast {
            id: self.next,
            born: now,
            tone,
            title: title.to_string(),
            text: text.to_string(),
            undo,
            leaving: None,
        });
        if self.list.len() > 3 {
            let excess = self.list.len() - 3;
            for t in self.list.iter_mut().take(excess) {
                t.leaving.get_or_insert(now);
            }
        }
    }
}

pub fn show(app: &mut App, ctx: &Context) {
    if app.toasts.list.is_empty() {
        return;
    }
    let now = ctx.input(|i| i.time);
    let screen = ctx.screen_rect();
    let mut y = TOPBAR_H + 14.0;
    let mut undo_clicked: Option<(u64, Undo)> = None;
    let mut closed: Vec<u64> = Vec::new();
    let width = 360.0;
    for toast in app.toasts.list.iter_mut() {
        if toast.leaving.is_none() && now - toast.born > LIFE {
            toast.leaving = Some(now);
        }
        let enter = ease_spring(((now - toast.born) as f32 / 0.42).min(1.0));
        let leave = toast.leaving.map_or(0.0, |at| ease_out(((now - at) as f32 / 0.25).min(1.0)));
        let x = screen.right() - width - 18.0 + (1.0 - enter) * 40.0 + leave * 60.0;
        let opacity = enter.min(1.0) * (1.0 - leave);
        let text_h = if toast.text.is_empty() { 0.0 } else { 18.0 };
        let height = 58.0 + text_h + if toast.undo.is_some() { 4.0 } else { 0.0 };
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height));
        egui::Area::new(Id::new(("toast", toast.id)))
            .order(Order::Tooltip)
            .fixed_pos(rect.min)
            .show(ctx, |ui| {
                ui.set_opacity(opacity);
                let (r, response) = ui.allocate_exact_size(rect.size(), Sense::click());
                let painter = ui.painter();
                widgets::shadow(painter, r, R_LG, 1.0);
                painter.rect_filled(r, radius(R_LG), BG_3);
                painter.rect_stroke(r, radius(R_LG), line(LINE_2), StrokeKind::Inside);
                let color = toast.tone.color();
                painter.circle_filled(Pos2::new(r.left() + 26.0, r.top() + 26.0), 13.0, alpha(color, 0.15));
                icons::paint(painter, Rect::from_center_size(Pos2::new(r.left() + 26.0, r.top() + 26.0), Vec2::splat(14.0)), toast.tone.icon(), color);
                let right_space = if toast.undo.is_some() { 80.0 } else { 40.0 };
                let g = widgets::galley_line(ui, &toast.title, semibold(14.0), TEXT_1, r.width() - 60.0 - right_space);
                painter.galley(Pos2::new(r.left() + 50.0, r.top() + 16.0), g, TEXT_1);
                if !toast.text.is_empty() {
                    let g = widgets::galley_line(ui, &toast.text, small(), TEXT_2, r.width() - 60.0 - right_space + 30.0);
                    painter.galley(Pos2::new(r.left() + 50.0, r.top() + 36.0), g, TEXT_2);
                }
                // life bar
                let life = (1.0 - ((now - toast.born) / LIFE) as f32).clamp(0.0, 1.0);
                let bar = Rect::from_min_size(Pos2::new(r.left() + 14.0, r.bottom() - 6.0), Vec2::new((r.width() - 28.0) * life, 2.0));
                painter.rect_filled(bar, radius(1), alpha(color, 0.6));
                if toast.undo.is_some() {
                    let b = Rect::from_min_size(Pos2::new(r.right() - 74.0, r.top() + 14.0), Vec2::new(60.0, 28.0));
                    if widgets::Button::new("Undo").size(widgets::Size::Sm).show_at(ui, b, Id::new(("toast-undo", toast.id))).clicked() {
                        if let Some(undo) = toast.undo.clone() {
                            undo_clicked = Some((toast.id, undo));
                        }
                    }
                } else {
                    let c = Rect::from_center_size(Pos2::new(r.right() - 22.0, r.top() + 22.0), Vec2::splat(24.0));
                    icons::paint(painter, Rect::from_center_size(c.center(), Vec2::splat(12.0)), Icon::Close, TEXT_3);
                    if response.clicked() {
                        closed.push(toast.id);
                    }
                }
            });
        y += (height + 10.0) * (1.0 - leave);
    }
    app.toasts.list.retain(|t| t.leaving.is_none_or(|at| now - at < 0.26) && !closed.contains(&t.id));
    if !app.toasts.list.is_empty() {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
    if let Some((id, undo)) = undo_clicked {
        app.toasts.list.retain(|t| t.id != id);
        apply_undo(app, undo);
    }
}

fn apply_undo(app: &mut App, undo: Undo) {
    match undo {
        Undo::Restore { instance, trashed, rel, meta } => {
            let Some(inst) = app.state.instance(instance).cloned() else { return };
            match rus_core::content::restore(&inst.path(&app.root), &trashed, &rel) {
                Ok(()) => {
                    if let (Some(meta), Some(i)) = (meta, app.state.instance_mut(instance)) {
                        i.content.insert(rus_core::content::meta_key(&rel), meta);
                    }
                    app.save_soon();
                    app.refresh_instance(instance);
                }
                Err(error) => app.toast_error("Could not undo", &error.to_string()),
            }
        }
        Undo::Server { instance, index, server } => {
            if let Some(i) = app.state.instance_mut(instance) {
                let at = index.min(i.servers.len());
                i.servers.insert(at, server);
            }
            app.save_soon();
        }
    }
}
