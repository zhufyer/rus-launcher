//! The component library (prototype/css/app.css) as egui widgets: buttons,
//! inputs, chips, switches, segmented controls, tabs, progress, skeletons,
//! empty states, notices and menu rows. Everything reads the tokens in
//! [`crate::theme`], and every hover/press state is animated.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, FontId, Galley, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2,
};
use std::sync::Arc;

use crate::icons::{self, Icon};
use crate::theme::*;

/* ----------------------------------------------------------------- text */

pub fn galley(ui: &Ui, text: &str, font: FontId, color: Color32, wrap: f32) -> Arc<Galley> {
    galley_spaced(ui, text, font, color, wrap, 0.0)
}

pub fn galley_spaced(ui: &Ui, text: &str, font: FontId, color: Color32, wrap: f32, spacing: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() },
    );
    job.wrap.max_width = wrap;
    if wrap.is_finite() {
        job.wrap.max_rows = usize::MAX;
    }
    ui.fonts(|f| f.layout_job(job))
}

/// One line, cut with an ellipsis to fit `max` points.
pub fn galley_line(ui: &Ui, text: &str, font: FontId, color: Color32, max: f32) -> Arc<Galley> {
    let mut job =
        LayoutJob::single_section(text.to_string(), TextFormat { font_id: font, color, ..Default::default() });
    job.wrap.max_width = max.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.fonts(|f| f.layout_job(job))
}

pub fn text_width(ui: &Ui, value: &str, font: FontId) -> f32 {
    galley(ui, value, font, TEXT_1, f32::INFINITY).size().x
}

/// UPPERCASE, small, spaced: section labels.
pub fn overline_galley(ui: &Ui, value: &str, color: Color32) -> Arc<Galley> {
    galley_spaced(ui, &value.to_uppercase(), overline(), color, f32::INFINITY, 1.5)
}

pub fn overline_label(ui: &mut Ui, value: &str) {
    let g = overline_galley(ui, value, TEXT_3);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), g.size().y + 2.0), Sense::hover());
    ui.painter().galley(rect.min, g, TEXT_3);
}

/// A label that wraps to the available width.
pub fn para(ui: &mut Ui, value: &str, font: FontId, color: Color32) -> Response {
    let g = galley(ui, value, font, color, ui.available_width());
    let (rect, response) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, color);
    response
}

/// Centered text inside a rect.
pub fn para_at(ui: &Ui, rect: Rect, value: &str, color: Color32) {
    let g = galley(ui, value, body(), color, rect.width());
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
}

/* -------------------------------------------------------------- buttons */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerSolid,
    Success,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Sm,
    Md,
    Lg,
}

impl Size {
    fn height(self) -> f32 {
        match self {
            Size::Sm => 30.0,
            Size::Md => 38.0,
            Size::Lg => 48.0,
        }
    }
    fn font(self) -> FontId {
        match self {
            Size::Sm => semibold(12.5),
            Size::Md => button(),
            Size::Lg => semibold(15.0),
        }
    }
    fn pad(self) -> f32 {
        match self {
            Size::Sm => 12.0,
            Size::Md => 16.0,
            Size::Lg => 22.0,
        }
    }
}

pub struct Button<'a> {
    pub label: &'a str,
    pub kind: Kind,
    pub size: Size,
    pub icon: Option<Icon>,
    pub enabled: bool,
    pub busy: bool,
    pub width: Option<f32>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { label, kind: Kind::Secondary, size: Size::Md, icon: None, enabled: true, busy: false, width: None }
    }
    pub fn primary(label: &'a str) -> Self {
        Self { kind: Kind::Primary, ..Self::new(label) }
    }
    pub fn ghost(label: &'a str) -> Self {
        Self { kind: Kind::Ghost, ..Self::new(label) }
    }
    pub fn danger(label: &'a str) -> Self {
        Self { kind: Kind::Danger, ..Self::new(label) }
    }
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn measure(&self, ui: &Ui) -> Vec2 {
        let text_w = if self.label.is_empty() { 0.0 } else { text_width(ui, self.label, self.size.font()) };
        let icon_w = if self.icon.is_some() { 16.0 + if self.label.is_empty() { 0.0 } else { 8.0 } } else { 0.0 };
        let w = self.width.unwrap_or(text_w + icon_w + self.size.pad() * 2.0);
        Vec2::new(w.max(self.size.height()), self.size.height())
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let size = self.measure(ui);
        let (rect, response) = ui.allocate_exact_size(size, if self.enabled { Sense::click() } else { Sense::hover() });
        self.paint_at(ui, rect, response)
    }

    pub fn show_at(self, ui: &mut Ui, rect: Rect, id: Id) -> Response {
        let response = ui.interact(rect, id, if self.enabled { Sense::click() } else { Sense::hover() });
        self.paint_at(ui, rect, response)
    }

    fn paint_at(self, ui: &mut Ui, rect: Rect, response: Response) -> Response {
        let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() && self.enabled, D_FAST);
        let pressed = response.is_pointer_button_down_on() && self.enabled;
        let painter = ui.painter();
        let r = radius(R_SM);
        let draw = if pressed { rect.shrink(0.5) } else { rect };
        let (fg, outline) = match self.kind {
            Kind::Primary => {
                // flat rust: hover a step lighter, pressed a step darker
                let fill = if pressed { ACCENT_LO } else { mix(ACCENT, ACCENT_HI, hover) };
                painter.rect_filled(draw, r, fill);
                (ON_ACCENT, Stroke::NONE)
            }
            Kind::Secondary => {
                painter.rect_filled(draw, r, mix(BG_3, BG_4, hover));
                (TEXT_1, line(mix(LINE_2, LINE_3, hover)))
            }
            Kind::Ghost => {
                painter.rect_filled(draw, r, alpha(BG_4, hover));
                (mix(TEXT_2, TEXT_1, hover), Stroke::NONE)
            }
            Kind::Danger => {
                painter.rect_filled(draw, r, mix(DANGER_TINT, alpha(DANGER, 0.2), hover));
                (DANGER, line(alpha(DANGER, 0.35)))
            }
            Kind::DangerSolid => {
                painter.rect_filled(draw, r, mix(DANGER, DANGER_HI, hover));
                (Color32::WHITE, Stroke::NONE)
            }
            Kind::Success => {
                // calm: a neutral button; green stays for status dots
                painter.rect_filled(draw, r, mix(BG_3, BG_4, hover));
                (TEXT_1, line(mix(LINE_2, LINE_3, hover)))
            }
        };
        if outline != Stroke::NONE {
            painter.rect_stroke(draw, r, outline, StrokeKind::Inside);
        }
        if response.has_focus() {
            painter.rect_stroke(
                draw.expand(2.0),
                radius(R_SM + 2),
                Stroke::new(2.0_f32, LINE_FOCUS),
                StrokeKind::Outside,
            );
        }
        let fg = if self.enabled { fg } else { alpha(fg, 0.45) };
        let font = self.size.font();
        let label = if self.busy { "" } else { self.label };
        let text_g = if label.is_empty() { None } else { Some(galley_spaced(ui, label, font, fg, f32::INFINITY, 0.4)) };
        let icon_w = if self.icon.is_some() || self.busy { 16.0 } else { 0.0 };
        let gap = if icon_w > 0.0 && text_g.is_some() { 8.0 } else { 0.0 };
        let content = icon_w + gap + text_g.as_ref().map_or(0.0, |g| g.size().x);
        let mut x = draw.center().x - content / 2.0;
        if self.busy {
            spinner(
                painter,
                Rect::from_center_size(Pos2::new(x + 8.0, draw.center().y), Vec2::splat(16.0)),
                fg,
                ui.input(|i| i.time),
            );
            ui.ctx().request_repaint();
            x += 16.0 + gap;
        } else if let Some(icon) = self.icon {
            icons::paint(
                painter,
                Rect::from_center_size(Pos2::new(x + 8.0, draw.center().y), Vec2::splat(16.0)),
                icon,
                fg,
            );
            x += 16.0 + gap;
        }
        if let Some(g) = text_g {
            painter.galley(Pos2::new(x, draw.center().y - g.size().y / 2.0), g, fg);
        }
        if self.enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            response
        }
    }
}

pub fn icon_button_at(ui: &Ui, rect: Rect, response: Response, icon: Icon, tip: &str, active: bool) -> Response {
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() || active, D_FAST);
    let painter = ui.painter();
    painter.rect_filled(rect, radius(R_SM + 2), alpha(BG_4, hover));
    let color = mix(TEXT_3, TEXT_1, hover);
    icons::paint(
        painter,
        Rect::from_center_size(rect.center(), Vec2::splat((rect.height() * 0.5).min(20.0))),
        icon,
        color,
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tip.is_empty() {
        response
    } else {
        response.on_hover_text(tip)
    }
}

/// The outline of `rect` with its four corners cut by `cut`, clockwise
/// from the top left.
pub fn chamfer_points(rect: Rect, cut: f32) -> Vec<Pos2> {
    let c = cut.min(rect.width() / 2.0).min(rect.height() / 2.0);
    vec![
        Pos2::new(rect.left() + c, rect.top()),
        Pos2::new(rect.right() - c, rect.top()),
        Pos2::new(rect.right(), rect.top() + c),
        Pos2::new(rect.right(), rect.bottom() - c),
        Pos2::new(rect.right() - c, rect.bottom()),
        Pos2::new(rect.left() + c, rect.bottom()),
        Pos2::new(rect.left(), rect.bottom() - c),
        Pos2::new(rect.left(), rect.top() + c),
    ]
}

/// A filled cut-corner shape (PLAY, the hero card).
pub fn chamfer(painter: &Painter, rect: Rect, cut: f32, fill: Color32, stroke: Stroke) {
    painter.add(egui::Shape::convex_polygon(chamfer_points(rect, cut), fill, Stroke::NONE));
    if stroke != Stroke::NONE {
        let half = stroke.width / 2.0;
        painter.add(egui::Shape::closed_line(chamfer_points(rect.shrink(half), (cut - half * 0.4).max(0.0)), stroke));
    }
}

/// Covers the four corners of a picture painted in `rect` with `bg`, so it
/// reads as cut-corner on a flat background, then draws the cut outline.
pub fn chamfer_frame(painter: &Painter, rect: Rect, cut: f32, bg: Color32, stroke: Stroke) {
    let p = chamfer_points(rect, cut);
    let corners = [
        [rect.left_top(), p[0], p[7]],
        [rect.right_top(), p[2], p[1]],
        [rect.right_bottom(), p[4], p[3]],
        [rect.left_bottom(), p[6], p[5]],
    ];
    for tri in corners {
        painter.add(egui::Shape::convex_polygon(tri.to_vec(), bg, Stroke::NONE));
    }
    if stroke != Stroke::NONE {
        let half = stroke.width / 2.0;
        painter.add(egui::Shape::closed_line(chamfer_points(rect.shrink(half), (cut - half * 0.4).max(0.0)), stroke));
    }
}

/// Vertical gradient fill for a rounded rect.
pub fn gradient_rect(painter: &Painter, rect: Rect, r: CornerRadius, top: Color32, bottom: Color32) {
    // a rounded rect in the bottom colour, then the top half blended over it
    painter.rect_filled(rect, r, bottom);
    let steps = 6;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let band = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + rect.height() * t0),
            Pos2::new(rect.right(), rect.top() + rect.height() * t1),
        );
        let color = mix(top, bottom, (t0 + t1) / 2.0);
        let mut cr = CornerRadius::ZERO;
        if i == 0 {
            cr.nw = r.nw;
            cr.ne = r.ne;
        }
        if i == steps - 1 {
            cr.sw = r.sw;
            cr.se = r.se;
        }
        painter.rect_filled(band, cr, color);
    }
}

/// A rect whose colour fades from `top` to `bottom` (alpha allowed), for scrims.
pub fn vertical_fade(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn horizontal_fade(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn spinner(painter: &Painter, rect: Rect, color: Color32, time: f64) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0 - 1.5;
    let start = (time * 6.0) as f32;
    let pts: Vec<Pos2> = (0..=20)
        .map(|i| {
            let a = start + i as f32 / 20.0 * 4.4;
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect();
    painter.add(egui::epaint::PathShape::line(pts, Stroke::new(2.0_f32, color)));
}

/* ---------------------------------------------------------------- input */

pub struct Field<'a> {
    pub value: &'a mut String,
    pub hint: &'a str,
    pub icon: Option<Icon>,
    pub id: Id,
    pub width: f32,
    pub height: f32,
    pub error: bool,
    pub kbd: Option<&'a str>,
    pub password: bool,
}

impl<'a> Field<'a> {
    pub fn new(value: &'a mut String, id: Id) -> Self {
        Self { value, hint: "", icon: None, id, width: 240.0, height: 38.0, error: false, kbd: None, password: false }
    }
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn kbd(mut self, kbd: &'a str) -> Self {
        self.kbd = Some(kbd);
        self
    }
    /// Dots instead of letters.
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }
    /// A red border: this field is what went wrong.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(self.width, self.height), Sense::hover());
        self.show_at(ui, rect)
    }

    pub fn show_at(self, ui: &mut Ui, rect: Rect) -> Response {
        let focused = ui.memory(|m| m.has_focus(self.id));
        let hover = ui.rect_contains_pointer(rect);
        let t = ui.ctx().animate_bool_with_time(self.id.with("f"), focused, D_FAST);
        let painter = ui.painter().clone();
        let r = radius(R_SM + 2);
        painter.rect_filled(rect, r, BG_2);
        let border = if self.error {
            alpha(DANGER, 0.7)
        } else if focused {
            mix(LINE_2, LINE_FOCUS, t)
        } else if hover {
            LINE_3
        } else {
            LINE_2
        };
        painter.rect_stroke(rect, r, line(border), StrokeKind::Inside);
        if t > 0.01 {
            painter.rect_stroke(
                rect.expand(2.0),
                radius(R_SM + 4),
                Stroke::new(3.0_f32, alpha(ACCENT, 0.12 * t)),
                StrokeKind::Outside,
            );
        }
        let mut inner = rect.shrink2(Vec2::new(12.0, 0.0));
        if let Some(icon) = self.icon {
            icons::paint(
                &painter,
                Rect::from_center_size(Pos2::new(inner.left() + 8.0, rect.center().y), Vec2::splat(16.0)),
                icon,
                TEXT_3,
            );
            inner.min.x += 26.0;
        }
        if let Some(kbd) = self.kbd {
            let g = galley(ui, kbd, caption(), TEXT_3, f32::INFINITY);
            let pill = Rect::from_min_size(
                Pos2::new(inner.right() - g.size().x - 12.0, rect.center().y - 10.0),
                Vec2::new(g.size().x + 12.0, 20.0),
            );
            painter.rect_stroke(pill, radius(R_XS), line(LINE_3), StrokeKind::Inside);
            painter.galley(pill.center() - g.size() / 2.0, g, TEXT_3);
            inner.max.x = pill.left() - 8.0;
        }
        let font = if self.height >= 44.0 { regular(15.0) } else { body() };
        let edit = egui::TextEdit::singleline(self.value)
            .id(self.id)
            .frame(false)
            .font(font)
            .text_color(TEXT_1)
            .hint_text(egui::RichText::new(self.hint).color(TEXT_3))
            .vertical_align(egui::Align::Center)
            .password(self.password)
            .margin(Vec2::ZERO);
        let text_rect = Rect::from_min_max(
            Pos2::new(inner.left(), rect.top() + 2.0),
            Pos2::new(inner.right(), rect.bottom() - 2.0),
        );
        ui.put(text_rect, edit)
    }
}

/* ---------------------------------------------------------------- chips */

pub fn chip_size(ui: &Ui, label: &str, dot: bool) -> Vec2 {
    Vec2::new(text_width(ui, label, caption()) + 20.0 + if dot { 12.0 } else { 0.0 }, 24.0)
}

/// A rounded tag. `dot` puts an identity dot before the text.
pub fn chip_at(ui: &Ui, rect: Rect, label: &str, dot: Option<Color32>, fill: Color32, stroke: Color32, color: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, radius(R_PILL), fill);
    if stroke != Color32::TRANSPARENT {
        painter.rect_stroke(rect, radius(R_PILL), line(stroke), StrokeKind::Inside);
    }
    let mut x = rect.left() + 10.0;
    if let Some(dot) = dot {
        painter.circle_filled(Pos2::new(x + 3.0, rect.center().y), 3.0, dot);
        x += 12.0;
    }
    let g = galley(ui, label, caption(), color, f32::INFINITY);
    painter.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, color);
}

pub fn chip(ui: &mut Ui, label: &str, dot: Option<Color32>) -> Response {
    let size = chip_size(ui, label, dot.is_some());
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    chip_at(ui, rect, label, dot, alpha(BG_4, 0.8), LINE_2, TEXT_1);
    response
}

/// A glassy chip for use over pictures.
pub fn glass_chip(ui: &Ui, rect: Rect, label: &str, dot: Option<Color32>) {
    chip_at(ui, rect, label, dot, GLASS_STRONG, LINE_3, TEXT_1);
}

/// A chip you can turn on and off (filters).
pub fn toggle_chip(ui: &mut Ui, label: &str, on: bool, dot: Option<Color32>) -> Response {
    let size = chip_size(ui, label, dot.is_some());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    let (fill, stroke, color) =
        if on { (ACCENT_TINT_2, alpha(ACCENT, 0.55), TEXT_1) } else { (mix(BG_3, BG_4, hover), LINE_2, TEXT_2) };
    chip_at(ui, rect, label, dot, fill, stroke, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A status pill: tinted fill, coloured text. A success pill is neutral
/// with a small green dot instead (green is only ever a dot).
pub fn status_pill(ui: &Ui, rect: Rect, label: &str, color: Color32, icon: Option<Icon>) {
    let painter = ui.painter();
    if color == SUCCESS {
        painter.rect_filled(rect, radius(R_SM), BG_3);
        painter.rect_stroke(rect, radius(R_SM), line(LINE_2), StrokeKind::Inside);
        let g = galley(ui, label, caption(), TEXT_2, f32::INFINITY);
        let x = rect.center().x - g.size().x / 2.0 + 5.0;
        painter.circle_filled(Pos2::new(x - 9.0, rect.center().y), 3.0, SUCCESS);
        painter.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, TEXT_2);
        return;
    }
    painter.rect_filled(rect, radius(R_SM), alpha(color, 0.12));
    painter.rect_stroke(rect, radius(R_SM), line(alpha(color, 0.3)), StrokeKind::Inside);
    let g = galley(ui, label, caption(), color, f32::INFINITY);
    let mut x = rect.center().x - g.size().x / 2.0;
    if let Some(icon) = icon {
        x += 8.0;
        icons::paint(
            painter,
            Rect::from_center_size(Pos2::new(x - 10.0, rect.center().y), Vec2::splat(12.0)),
            icon,
            color,
        );
    }
    painter.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, color);
}

pub fn status_pill_width(ui: &Ui, label: &str, icon: bool) -> f32 {
    text_width(ui, label, caption()) + 20.0 + if icon { 16.0 } else { 0.0 }
}

/* --------------------------------------------------------------- switch */

pub fn switch(ui: &mut Ui, on: &mut bool, id: Id) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    paint_switch(ui, rect, *on, id);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn paint_switch(ui: &Ui, rect: Rect, on: bool, id: Id) {
    let t = ui.ctx().animate_bool_with_time(id.with("sw"), on, D_BASE);
    let painter = ui.painter();
    let fill = mix(BG_5, ACCENT, t);
    painter.rect_filled(rect, radius(R_PILL), fill);
    let knob_x = rect.left() + 11.0 + (rect.width() - 22.0) * ease_spring(t);
    painter.circle_filled(Pos2::new(knob_x, rect.center().y), 8.0, mix(TEXT_2, ON_ACCENT, t));
}

/* ------------------------------------------------------------ segmented */

/// A pill of options; returns the index clicked.
pub fn segmented(ui: &mut Ui, id: Id, options: &[&str], selected: usize) -> Option<usize> {
    let widths: Vec<f32> = options.iter().map(|o| text_width(ui, o, button()) + 28.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 36.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, radius(R_SM + 2), BG_2);
    painter.rect_stroke(rect, radius(R_SM + 2), line(LINE_2), StrokeKind::Inside);
    let mut clicked = None;
    let mut x = rect.left() + 3.0;
    let target_x = rect.left() + 3.0 + widths.iter().take(selected).sum::<f32>();
    let anim_x = ui.ctx().animate_value_with_time(id.with("x"), target_x, D_BASE);
    let anim_w = ui.ctx().animate_value_with_time(id.with("w"), widths.get(selected).copied().unwrap_or(0.0), D_BASE);
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(anim_x, rect.top() + 3.0), Vec2::new(anim_w, rect.height() - 6.0)),
        radius(R_SM),
        BG_5,
    );
    for (i, option) in options.iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(x, rect.top() + 3.0), Vec2::new(widths[i], rect.height() - 6.0));
        let response = ui.interact(cell, id.with(i), Sense::click());
        let color = if i == selected {
            TEXT_1
        } else if response.hovered() {
            TEXT_2
        } else {
            TEXT_3
        };
        let g = galley(ui, option, button(), color, f32::INFINITY);
        ui.painter().galley(cell.center() - g.size() / 2.0, g, color);
        if response.clicked() {
            clicked = Some(i);
        }
        x += widths[i];
    }
    clicked
}

/* ----------------------------------------------------------------- tabs */

/// Tabs with an animated underline and count pills.
pub fn tabs(ui: &mut Ui, id: Id, items: &[(&str, Option<usize>)], selected: usize) -> Option<usize> {
    let mut clicked = None;
    let height = 44.0;
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter().clone();
    painter.line_segment([row.left_bottom(), row.right_bottom()], line(LINE_1));
    let mut x = row.left();
    let mut spans = Vec::new();
    for (i, (label, count)) in items.iter().enumerate() {
        let label_g = galley(ui, label, medium(15.0), TEXT_1, f32::INFINITY);
        let count_w = count.map(|c| text_width(ui, &c.to_string(), caption()) + 14.0).unwrap_or(0.0);
        let w = label_g.size().x + if count.is_some() { count_w + 8.0 } else { 0.0 };
        let cell = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(w, height));
        let response = ui.interact(cell.expand2(Vec2::new(8.0, 0.0)), id.with(i), Sense::click());
        let color = if i == selected {
            TEXT_1
        } else if response.hovered() {
            TEXT_2
        } else {
            TEXT_3
        };
        let g = galley(ui, label, medium(15.0), color, f32::INFINITY);
        painter.galley(Pos2::new(x, cell.center().y - g.size().y / 2.0 - 2.0), g, color);
        if let Some(c) = count {
            let pill = Rect::from_min_size(
                Pos2::new(x + label_g.size().x + 8.0, cell.center().y - 11.0),
                Vec2::new(count_w, 18.0),
            );
            let fill = if i == selected { ACCENT_TINT_2 } else { BG_4 };
            painter.rect_filled(pill, radius(R_PILL), fill);
            let cg =
                galley(ui, &c.to_string(), caption(), if i == selected { ACCENT_HI } else { TEXT_3 }, f32::INFINITY);
            painter.galley(pill.center() - cg.size() / 2.0, cg, TEXT_3);
        }
        if response.clicked() {
            clicked = Some(i);
        }
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        drop(response);
        spans.push((x, w));
        x += w + 28.0;
    }
    if let Some((sx, sw)) = spans.get(selected) {
        let ax = ui.ctx().animate_value_with_time(id.with("ux"), *sx, D_BASE);
        let aw = ui.ctx().animate_value_with_time(id.with("uw"), *sw, D_BASE);
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(ax, row.bottom() - 2.0), Vec2::new(aw, 2.0)),
            radius(1),
            ACCENT,
        );
    }
    clicked
}

/* ------------------------------------------------------------- progress */

/// A progress bar; `None` draws the sliding indeterminate bar.
pub fn progress(painter: &Painter, rect: Rect, fraction: Option<f32>, color: Color32, time: f64) {
    painter.rect_filled(rect, radius(R_PILL), alpha(Color32::WHITE, 0.08));
    match fraction {
        Some(f) => {
            let w = rect.width() * f.clamp(0.0, 1.0);
            if w > 0.5 {
                let bar = Rect::from_min_size(rect.min, Vec2::new(w.max(rect.height()), rect.height()));
                painter.rect_filled(bar, radius(R_PILL), color);
            }
        }
        None => {
            let phase = (time * 0.7).fract() as f32;
            let w = rect.width() * 0.32;
            let x = rect.left() - w + (rect.width() + w) * phase;
            let bar = Rect::from_min_max(
                Pos2::new(x.max(rect.left()), rect.top()),
                Pos2::new((x + w).min(rect.right()), rect.bottom()),
            );
            if bar.width() > 1.0 {
                painter.rect_filled(bar, radius(R_PILL), color);
            }
        }
    }
}

/// A shimmering placeholder where content is still loading.
pub fn skeleton(painter: &Painter, rect: Rect, r: u8, time: f64) {
    painter.rect_filled(rect, radius(r), BG_3);
    let phase = ((time * 0.9) % 1.6) as f32 / 1.6;
    let w = rect.width().max(120.0) * 0.6;
    let x = rect.left() - w + (rect.width() + 2.0 * w) * phase;
    let band = Rect::from_min_max(
        Pos2::new(x.max(rect.left()), rect.top()),
        Pos2::new((x + w).min(rect.right()), rect.bottom()),
    );
    if band.width() > 1.0 {
        let mid = band.center().x;
        horizontal_fade(
            painter,
            Rect::from_min_max(band.min, Pos2::new(mid, band.max.y)),
            alpha(BG_4, 0.0),
            alpha(BG_5, 0.55),
        );
        horizontal_fade(
            painter,
            Rect::from_min_max(Pos2::new(mid, band.min.y), band.max),
            alpha(BG_5, 0.55),
            alpha(BG_4, 0.0),
        );
    }
}

/* ---------------------------------------------------- empty & notices */

/// Centered empty state; returns true when its action was clicked.
pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, text: &str, action: Option<&str>) -> bool {
    let width = ui.available_width();
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(36.0);
        let (circle, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
        ui.painter().circle_filled(circle.center(), 32.0, BG_3);
        ui.painter().circle_stroke(circle.center(), 32.0, line(LINE_2));
        icons::paint(ui.painter(), Rect::from_center_size(circle.center(), Vec2::splat(26.0)), icon, TEXT_3);
        ui.add_space(14.0);
        let g = galley(ui, title, h3(), TEXT_1, width.min(520.0));
        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, TEXT_1);
        ui.add_space(6.0);
        let g = galley(ui, text, body(), TEXT_3, width.min(460.0));
        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
        ui.painter().galley(r.min, g, TEXT_3);
        if let Some(action) = action {
            ui.add_space(16.0);
            if Button::primary(action).icon(Icon::Plus).show(ui).clicked() {
                clicked = true;
            }
        }
        ui.add_space(36.0);
    });
    clicked
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
    Danger,
    Success,
}

impl Tone {
    pub fn color(self) -> Color32 {
        match self {
            Tone::Info => INFO,
            Tone::Warning => WARNING,
            Tone::Danger => DANGER,
            // success reads as calm cream text; green is kept for dots
            Tone::Success => TEXT_2,
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            Tone::Info => Icon::Info,
            Tone::Warning | Tone::Danger => Icon::Warning,
            Tone::Success => Icon::Check,
        }
    }
}

/// A tinted banner with an optional action on the right.
pub fn notice(ui: &mut Ui, tone: Tone, title: &str, text: &str, action: Option<&str>) -> bool {
    let width = ui.available_width();
    let color = tone.color();
    let action_w = action.map(|a| Button::new(a).size(Size::Sm).measure(ui).x + 16.0).unwrap_or(0.0);
    let body = format!("{title}  {text}");
    let g = galley(ui, &body, small(), TEXT_2, width - 64.0 - action_w);
    let height = (g.size().y + 28.0).max(52.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, radius(R_MD), alpha(color, 0.08));
    painter.rect_stroke(rect, radius(R_MD), line(alpha(color, 0.3)), StrokeKind::Inside);
    icons::paint(
        painter,
        Rect::from_center_size(Pos2::new(rect.left() + 24.0, rect.center().y), Vec2::splat(18.0)),
        tone.icon(),
        color,
    );
    let mut job = LayoutJob::default();
    job.append(title, 0.0, TextFormat { font_id: semibold(13.0), color: TEXT_1, ..Default::default() });
    job.append(&format!("  {text}"), 0.0, TextFormat { font_id: small(), color: TEXT_2, ..Default::default() });
    job.wrap.max_width = width - 64.0 - action_w;
    let g = ui.fonts(|f| f.layout_job(job));
    painter.galley(Pos2::new(rect.left() + 44.0, rect.center().y - g.size().y / 2.0), g, TEXT_1);
    if let Some(action) = action {
        let b = Button::new(action).size(Size::Sm);
        let s = b.measure(ui);
        let r = Rect::from_min_size(Pos2::new(rect.right() - s.x - 14.0, rect.center().y - s.y / 2.0), s);
        return b.show_at(ui, r, ui.id().with(("notice", title))).clicked();
    }
    false
}

/* ---------------------------------------------------------------- menus */

/// One row in a popup menu.
pub fn menu_row(ui: &mut Ui, icon: Option<Icon>, label: &str, checked: bool, danger: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(200.0), 34.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered(), D_FAST);
    let painter = ui.painter();
    painter.rect_filled(rect, radius(R_SM), alpha(if danger { DANGER } else { Color32::WHITE }, 0.07 * hover));
    let color = if danger { DANGER } else { mix(TEXT_2, TEXT_1, hover) };
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        icons::paint(
            painter,
            Rect::from_center_size(Pos2::new(x + 8.0, rect.center().y), Vec2::splat(16.0)),
            icon,
            color,
        );
        x += 26.0;
    }
    let g = galley(ui, label, body_m(), color, f32::INFINITY);
    painter.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, color);
    if checked {
        icons::paint(
            painter,
            Rect::from_center_size(Pos2::new(rect.right() - 16.0, rect.center().y), Vec2::splat(14.0)),
            Icon::Check,
            ACCENT,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn menu_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.left() + 6.0, rect.center().y), Pos2::new(rect.right() - 6.0, rect.center().y)],
        line(LINE_2),
    );
}

/// The frame every popup and menu uses.
pub fn popup_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_3)
        .stroke(line(LINE_2))
        .corner_radius(radius(R_MD + 2))
        .inner_margin(egui::Margin::same(6))
        .shadow(egui::epaint::Shadow { offset: [0, 16], blur: 40, spread: 0, color: Color32::from_black_alpha(170) })
}

/// A card: raised surface with a hairline.
pub fn card(painter: &Painter, rect: Rect, hover: f32) {
    painter.rect_filled(rect, radius(R_LG), mix(BG_3, BG_4, hover * 0.6));
    painter.rect_stroke(rect, radius(R_LG), line(mix(LINE_1, LINE_3, hover)), StrokeKind::Inside);
}

/// A soft drop shadow under `rect`.
pub fn shadow(painter: &Painter, rect: Rect, r: u8, strength: f32) {
    painter.add(
        egui::epaint::Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha((120.0 * strength) as u8),
        }
        .as_shape(rect, radius(r)),
    );
}

/// "3.4 MB", "1.2 GB".
pub fn bytes_label(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} KB", b / 1e3)
    } else {
        format!("{bytes} B")
    }
}

/// "2 hours ago", "Yesterday", "3 weeks ago", "Never".
pub fn ago(timestamp: Option<i64>) -> String {
    let Some(ts) = timestamp.filter(|t| *t > 0) else {
        return "Never played".into();
    };
    let secs = (rus_core::now() - ts).max(0);
    match secs {
        0..=59 => "Just now".into(),
        60..=3599 => plural(secs / 60, "minute"),
        3600..=86_399 => plural(secs / 3600, "hour"),
        86_400..=172_799 => "Yesterday".into(),
        172_800..=1_209_599 => plural(secs / 86_400, "day"),
        1_209_600..=5_183_999 => plural(secs / 604_800, "week"),
        5_184_000..=31_535_999 => plural(secs / 2_592_000, "month"),
        _ => plural(secs / 31_536_000, "year"),
    }
}

fn plural(n: i64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{n} {unit}s ago")
    }
}

/// "42.6 h", "35 min".
pub fn played(secs: u64) -> String {
    if secs >= 3600 {
        format!("{:.1} h", secs as f64 / 3600.0)
    } else if secs >= 60 {
        format!("{} min", secs / 60)
    } else if secs > 0 {
        "< 1 min".into()
    } else {
        "0 h".into()
    }
}

/// "12:04" for a running session.
pub fn clock(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(bytes_label(1_800_000_000), "1.8 GB");
        assert_eq!(bytes_label(512), "512 B");
        assert_eq!(played(153_360), "42.6 h");
        assert_eq!(played(2_100), "35 min");
        assert_eq!(clock(3_725), "1:02:05");
        assert_eq!(clock(65), "1:05");
        assert_eq!(ago(None), "Never played");
        assert_eq!(ago(Some(rus_core::now() - 7_300)), "2 hours ago");
        assert_eq!(ago(Some(rus_core::now() - 90_000)), "Yesterday");
    }
}
