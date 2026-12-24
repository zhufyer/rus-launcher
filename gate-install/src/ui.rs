//! The Setup window, in Rus Launcher's design language: the same palette,
//! type and buttons, a poster on the left and the step on the right.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, Vec2,
};

use crate::install::{self, Options, Shared};

const POSTER: &[u8] = include_bytes!("../../rus-launcher/assets/launcher/posters/26.3_cushion.jpg");
const WORDMARK: &[u8] = include_bytes!("../../rus-launcher/assets/launcher/brand/rus.png");
/// The studio, Zhufyer Play: mark and logotype for the sidebar footer (about 2x the drawn size).
const STUDIO_MARK: &[u8] = include_bytes!("../assets/zhufyer-play-mark.png");
const STUDIO_LOGOTYPE: &[u8] = include_bytes!("../assets/zhufyer-play-logotype.png");
const FONT_REGULAR: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../assets/Inter-Medium.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/Inter-SemiBold.ttf");

const SIZE: Vec2 = Vec2::new(880.0, 560.0);
const SIDE: f32 = 300.0;

// Rus Launcher's tokens (rus-launcher/src/theme.rs)
const BG_0: Color32 = Color32::from_rgb(0x06, 0x07, 0x09);
const BG_1: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0f);
const BG_2: Color32 = Color32::from_rgb(0x11, 0x13, 0x17);
const BG_3: Color32 = Color32::from_rgb(0x17, 0x1a, 0x1f);
const BG_4: Color32 = Color32::from_rgb(0x1e, 0x21, 0x28);
const LINE_1: Color32 = Color32::from_rgba_premultiplied(14, 14, 14, 14);
const LINE_2: Color32 = Color32::from_rgba_premultiplied(23, 23, 23, 23);
const LINE_3: Color32 = Color32::from_rgba_premultiplied(38, 38, 38, 38);
const TEXT_1: Color32 = Color32::from_rgb(0xf4, 0xf5, 0xf7);
const TEXT_2: Color32 = Color32::from_rgb(0xb3, 0xb7, 0xc0);
const TEXT_3: Color32 = Color32::from_rgb(0x7d, 0x82, 0x8d);
const ACCENT: Color32 = Color32::from_rgb(0xff, 0x46, 0x55);
const ACCENT_TINT: Color32 = Color32::from_rgba_premultiplied(31, 8, 10, 31);
const GRAD_TOP: Color32 = Color32::from_rgb(0xff, 0x56, 0x64);
const GRAD_BOTTOM: Color32 = Color32::from_rgb(0xd8, 0x26, 0x3a);
const SUCCESS: Color32 = Color32::from_rgb(0x3f, 0xd6, 0x8a);
const WARNING: Color32 = Color32::from_rgb(0xf6, 0xb4, 0x45);
const DANGER: Color32 = Color32::from_rgb(0xff, 0x5a, 0x5f);
const HORIZON: Color32 = Color32::from_rgb(0x7c, 0x8c, 0xff);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Welcome,
    Options,
    Working,
    Done,
    Failed,
}

struct Setup {
    uninstall: bool,
    step: Step,
    options: Options,
    dir_text: String,
    remove_data: bool,
    launch_after: bool,
    shared: Shared,
    worker: Option<JoinHandle<Result<(), String>>>,
    error: Option<String>,
    poster: TextureHandle,
    wordmark: TextureHandle,
    studio_mark: TextureHandle,
    studio_logotype: TextureHandle,
    shot: Option<(String, f64, bool)>,
    started: f64,
    /// Keeps the frameless window borderless on Windows (the black strip /
    /// click offset fix, see `rus_core::window_frame`).
    #[cfg(windows)]
    frame: Option<rus_core::window_frame::Frame>,
    repaint_until: f64,
}

pub fn run(uninstall: bool) -> eframe::Result {
    let shot = std::env::var("RUS_SHOT").ok().filter(|s| !s.is_empty());
    let viewport = egui::ViewportBuilder::default()
        .with_title(if uninstall { "Uninstall Rus Launcher" } else { "Rus Launcher Setup" })
        .with_app_id("rus-launcher-setup")
        .with_inner_size(SIZE)
        .with_min_inner_size(SIZE)
        .with_max_inner_size(SIZE)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_fullscreen(false)
        .with_decorations(false)
        .with_transparent(false);
    let options = eframe::NativeOptions { viewport, centered: shot.is_none(), ..Default::default() };
    eframe::run_native("Rus Launcher Setup", options, Box::new(move |cc| Ok(Box::new(Setup::new(cc, uninstall, shot)))))
}

fn texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let image = image::load_from_memory(bytes)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::from_pixel(1, 1, image::Rgba([20, 20, 24, 255])));
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
}

fn fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [("inter", FONT_REGULAR), ("inter-medium", FONT_MEDIUM), ("inter-semibold", FONT_SEMIBOLD)] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    fonts.families.insert(FontFamily::Name("medium".into()), vec!["inter-medium".into(), "inter".into()]);
    fonts.families.insert(FontFamily::Name("semibold".into()), vec!["inter-semibold".into(), "inter".into()]);
    ctx.set_fonts(fonts);
}

fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

impl Setup {
    fn new(cc: &eframe::CreationContext<'_>, uninstall: bool, shot: Option<String>) -> Self {
        fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let options = Options::default();
        let dir = if uninstall {
            install::installed_dir().unwrap_or_else(|| options.dir.clone())
        } else {
            options.dir.clone()
        };
        let mut setup = Self {
            uninstall,
            step: Step::Welcome,
            dir_text: dir.display().to_string(),
            options: Options { dir, ..options },
            remove_data: false,
            launch_after: true,
            shared: Shared::default(),
            worker: None,
            error: None,
            poster: texture(&cc.egui_ctx, "poster", POSTER),
            wordmark: texture(&cc.egui_ctx, "wordmark", WORDMARK),
            studio_mark: texture(&cc.egui_ctx, "studio-mark", STUDIO_MARK),
            studio_logotype: texture(&cc.egui_ctx, "studio-logotype", STUDIO_LOGOTYPE),
            shot: shot.map(|p| (p, 2.5, false)),
            started: 0.0,
            #[cfg(windows)]
            frame: None,
            repaint_until: 0.0,
        };
        if setup.shot.is_some() {
            match std::env::var("RUS_SHOT_PAGE").unwrap_or_default().as_str() {
                "options" => setup.step = Step::Options,
                "working" => {
                    setup.step = Step::Working;
                    if let Ok(mut r) = setup.shared.lock() {
                        r.stage = "Installing Horizon (from Horizon's GitHub releases)".into();
                        r.fraction = 0.78;
                        r.log = vec![
                            "Preparing the folder".into(),
                            "Unpacking Rus Launcher".into(),
                            "Installing Rus Launcher".into(),
                            "Adding the uninstaller".into(),
                            "Creating shortcuts".into(),
                            "Registering with the system".into(),
                        ];
                    }
                    setup.options.horizon = true;
                }
                "done" => setup.step = Step::Done,
                "failed" => {
                    setup.step = Step::Failed;
                    setup.error = Some("C:\\Users\\you\\AppData\\Local\\Programs\\Rus Launcher\\rus-launcher.exe is in use. Close Rus Launcher and try again.".into());
                }
                _ => {}
            }
        }
        setup
    }

    fn start(&mut self) {
        self.shared = Shared::default();
        self.error = None;
        self.step = Step::Working;
        let shared = self.shared.clone();
        if self.uninstall {
            let dir = self.options.dir.clone();
            let data = self.remove_data;
            self.worker = Some(std::thread::spawn(move || install::uninstall(&dir, data, &shared)));
        } else {
            self.options.dir = PathBuf::from(self.dir_text.trim());
            let options = self.options.clone();
            self.worker = Some(std::thread::spawn(move || install::install(&options, &shared).map(|_| ())));
        }
    }

    fn poll(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            if let Some(worker) = self.worker.take() {
                match worker.join() {
                    Ok(Ok(())) => self.step = Step::Done,
                    Ok(Err(e)) => {
                        self.error = Some(e);
                        self.step = Step::Failed;
                    }
                    Err(_) => {
                        self.error = Some("Setup stopped unexpectedly.".into());
                        self.step = Step::Failed;
                    }
                }
            }
        }
    }

    fn finish(&mut self, ctx: &egui::Context) {
        if self.uninstall {
            install::finish_uninstall(&self.options.dir);
        } else if self.launch_after {
            install::launch(&self.options.dir);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/* ---------------------------------------------------------------- widgets */

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Secondary,
    Danger,
}

fn button(ui: &mut egui::Ui, rect: Rect, id: &str, label: &str, kind: Kind, enabled: bool) -> bool {
    let response = ui.interact(rect, Id::new(id), if enabled { Sense::click() } else { Sense::hover() });
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() && enabled, 0.12);
    let painter = ui.painter();
    let r = CornerRadius::same(10);
    match kind {
        Kind::Primary | Kind::Danger => {
            let (top, bottom) = if kind == Kind::Danger {
                (DANGER, Color32::from_rgb(0xc0, 0x2a, 0x33))
            } else {
                (GRAD_TOP, GRAD_BOTTOM)
            };
            let a = if enabled { 1.0 } else { 0.4 };
            let mut mesh = egui::Mesh::default();
            let t = top.gamma_multiply(a);
            let b = bottom.gamma_multiply(a);
            mesh.colored_vertex(rect.left_top(), t);
            mesh.colored_vertex(rect.right_top(), t);
            mesh.colored_vertex(rect.right_bottom(), b);
            mesh.colored_vertex(rect.left_bottom(), b);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            // rounded clip: paint a rounded rect with the mid colour, then the gradient inset
            painter.rect_filled(rect, r, lerp(t, b, 0.5));
            painter.with_clip_rect(rect.shrink2(Vec2::new(6.0, 0.0))).add(mesh);
            if hover > 0.0 {
                painter.rect_filled(rect, r, Color32::from_white_alpha((18.0 * hover) as u8));
            }
            painter.text(rect.center(), Align2::CENTER_CENTER, label, semibold(14.0), Color32::WHITE);
        }
        Kind::Secondary => {
            painter.rect_filled(rect, r, lerp(BG_3, BG_4, hover));
            painter.rect_stroke(rect, r, Stroke::new(1.0_f32, LINE_3), StrokeKind::Inside);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                medium(14.0),
                if enabled { TEXT_1 } else { TEXT_3 },
            );
        }
    }
    response.clicked()
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

fn checkbox(ui: &mut egui::Ui, rect: Rect, id: &str, on: &mut bool, title: &str, sub: &str, enabled: bool) {
    let response = ui.interact(rect, Id::new(id), if enabled { Sense::click() } else { Sense::hover() });
    if response.clicked() {
        *on = !*on;
    }
    let hover = ui.ctx().animate_bool_with_time(response.id.with("h"), response.hovered() && enabled, 0.12);
    let painter = ui.painter();
    let box_rect = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 2.0), Vec2::splat(18.0));
    if *on {
        painter.rect_filled(box_rect, CornerRadius::same(5), if enabled { ACCENT } else { TEXT_3 });
        let c = box_rect.center();
        painter
            .line_segment([c + Vec2::new(-4.5, 0.0), c + Vec2::new(-1.2, 3.4)], Stroke::new(2.0_f32, Color32::WHITE));
        painter
            .line_segment([c + Vec2::new(-1.2, 3.4), c + Vec2::new(4.8, -3.6)], Stroke::new(2.0_f32, Color32::WHITE));
    } else {
        painter.rect_filled(box_rect, CornerRadius::same(5), lerp(BG_2, BG_3, hover));
        painter.rect_stroke(box_rect, CornerRadius::same(5), Stroke::new(1.0_f32, LINE_3), StrokeKind::Inside);
    }
    painter.text(
        Pos2::new(rect.left() + 30.0, rect.top()),
        Align2::LEFT_TOP,
        title,
        medium(14.0),
        if enabled { TEXT_1 } else { TEXT_2 },
    );
    if !sub.is_empty() {
        let g = painter.layout(sub.to_string(), regular(12.5), TEXT_3, rect.width() - 30.0);
        painter.galley(Pos2::new(rect.left() + 30.0, rect.top() + 21.0), g, TEXT_3);
    }
}

fn wrap(ui: &egui::Ui, pos: Pos2, text: &str, font: FontId, color: Color32, width: f32) -> f32 {
    let g = ui.painter().layout(text.to_string(), font, color, width);
    let h = g.size().y;
    ui.painter().galley(pos, g, color);
    h
}

fn overline(ui: &egui::Ui, pos: Pos2, text: &str, color: Color32) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        egui::TextFormat { font_id: semibold(11.0), color, extra_letter_spacing: 1.6, ..Default::default() },
    );
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos, g, color);
}

fn cover(painter: &egui::Painter, rect: Rect, tex: &TextureHandle) {
    let s = tex.size_vec2();
    let scale = (rect.width() / s.x).max(rect.height() / s.y);
    let shown = rect.size() / (s * scale);
    let uv_min = Pos2::new((1.0 - shown.x) * 0.5, (1.0 - shown.y) * 0.5);
    let uv = Rect::from_min_size(uv_min, shown);
    painter.image(tex.id(), rect, uv, Color32::WHITE);
}

fn fade(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/* ------------------------------------------------------------------ frame */

impl Setup {
    fn keep_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let now = ctx.input(|i| i.time);
        #[cfg(windows)]
        {
            if self.frame.is_none() {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(handle) = frame.window_handle() {
                    if let RawWindowHandle::Win32(h) = handle.as_raw() {
                        self.frame = Some(rus_core::window_frame::Frame::new(h.hwnd.get()));
                    }
                }
            }
            if self.frame.is_some_and(|f| f.maintain()) {
                self.repaint_until = now + 0.3;
            }
        }
        #[cfg(not(windows))]
        let _ = frame;
        // Setup is a fixed-size window: never maximized or full screen
        let (maximized, fullscreen) =
            ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.viewport().fullscreen.unwrap_or(false)));
        if fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        if maximized {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        }
        if now < self.repaint_until {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for Setup {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.024, 0.027, 0.035, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.keep_frame(ctx, frame);
        self.poll();
        if self.started == 0.0 {
            self.started = ctx.input(|i| i.time);
        }
        if self.step == Step::Working {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG_1)).show(ctx, |ui| {
            let full = ui.max_rect();
            self.side(ui, full);
            let content = Rect::from_min_max(Pos2::new(full.left() + SIDE, full.top()), full.max);
            self.title_bar(ui, ctx, content);
            let body = Rect::from_min_max(content.min + Vec2::new(44.0, 64.0), content.max - Vec2::new(44.0, 32.0));
            match self.step {
                Step::Welcome => self.welcome(ui, body),
                Step::Options => self.options_page(ui, body),
                Step::Working => self.working(ui, body),
                Step::Done => self.done(ui, ctx, body),
                Step::Failed => self.failed(ui, body),
            }
        });
        self.screenshot(ctx);
    }
}

impl Setup {
    fn steps(&self) -> Vec<&'static str> {
        if self.uninstall {
            vec!["Confirm", "Remove", "Finish"]
        } else {
            vec!["Welcome", "Options", "Install", "Finish"]
        }
    }

    fn step_index(&self) -> usize {
        match (self.uninstall, self.step) {
            (true, Step::Welcome | Step::Options) => 0,
            (true, Step::Working | Step::Failed) => 1,
            (true, Step::Done) => 2,
            (false, Step::Welcome) => 0,
            (false, Step::Options) => 1,
            (false, Step::Working | Step::Failed) => 2,
            (false, Step::Done) => 3,
        }
    }

    fn side(&self, ui: &mut egui::Ui, full: Rect) {
        let side = Rect::from_min_size(full.min, Vec2::new(SIDE, full.height()));
        let painter = ui.painter_at(side);
        cover(&painter, side, &self.poster);
        fade(&painter, side, Color32::from_black_alpha(90), Color32::from_black_alpha(235));
        // wordmark
        let s = self.wordmark.size_vec2();
        let w = 132.0;
        let r = Rect::from_min_size(side.min + Vec2::new(32.0, 34.0), Vec2::new(w, w * s.y / s.x));
        painter.image(self.wordmark.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        // steps
        let current = self.step_index();
        let mut y = side.bottom() - 70.0 - self.steps().len() as f32 * 34.0;
        for (i, name) in self.steps().iter().enumerate() {
            let done = i < current || self.step == Step::Done;
            let active = i == current;
            let c = Pos2::new(side.left() + 44.0, y + 10.0);
            if done {
                painter.circle_filled(c, 9.0, SUCCESS.gamma_multiply(0.9));
                painter.line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.0, 3.0)], Stroke::new(1.8_f32, BG_0));
                painter.line_segment([c + Vec2::new(-1.0, 3.0), c + Vec2::new(4.2, -3.2)], Stroke::new(1.8_f32, BG_0));
            } else if active {
                painter.circle_filled(c, 9.0, ACCENT);
                painter.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), semibold(11.0), Color32::WHITE);
            } else {
                painter.circle_stroke(c, 8.5, Stroke::new(1.0_f32, Color32::from_white_alpha(70)));
                painter.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), medium(11.0), TEXT_3);
            }
            let color = if active {
                TEXT_1
            } else if done {
                TEXT_2
            } else {
                TEXT_3
            };
            painter.text(
                Pos2::new(side.left() + 64.0, c.y),
                Align2::LEFT_CENTER,
                *name,
                if active { semibold(14.0) } else { medium(14.0) },
                color,
            );
            y += 34.0;
        }
        // the studio: Zhufyer Play mark + logotype, then the version
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let cy = side.bottom() - 30.0;
        let mark = Rect::from_center_size(Pos2::new(side.left() + 42.0, cy), Vec2::splat(20.0));
        painter.image(self.studio_mark.id(), mark, uv, Color32::WHITE);
        let s = self.studio_logotype.size_vec2();
        let h = 9.5;
        let logo = Rect::from_min_size(Pos2::new(mark.right() + 10.0, cy - h / 2.0), Vec2::new(h * s.x / s.y, h));
        painter.image(self.studio_logotype.id(), logo, uv, Color32::from_white_alpha(235));
        painter.text(
            Pos2::new(logo.right() + 8.0, cy),
            Align2::LEFT_CENTER,
            format!("· {}", install::VERSION),
            regular(12.0),
            TEXT_3,
        );
        painter.line_segment([side.right_top(), side.right_bottom()], Stroke::new(1.0_f32, LINE_2));
    }

    fn title_bar(&self, ui: &mut egui::Ui, ctx: &egui::Context, content: Rect) {
        let bar = Rect::from_min_size(content.min, Vec2::new(content.width(), 44.0));
        // the whole top strip, poster side included, moves the window
        let strip = Rect::from_min_max(Pos2::new(content.left() - SIDE, content.top()), bar.max);
        let drag = ui.interact(strip, Id::new("drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let title = if self.uninstall { "Uninstall Rus Launcher" } else { "Rus Launcher Setup" };
        ui.painter().text(
            Pos2::new(bar.left() + 44.0, bar.center().y + 4.0),
            Align2::LEFT_CENTER,
            title,
            medium(12.5),
            TEXT_3,
        );
        let close = Rect::from_center_size(Pos2::new(bar.right() - 24.0, bar.center().y + 4.0), Vec2::splat(30.0));
        let min = Rect::from_center_size(Pos2::new(bar.right() - 58.0, bar.center().y + 4.0), Vec2::splat(30.0));
        for (rect, id, is_close) in [(min, "min", false), (close, "close", true)] {
            let can = !(is_close && self.step == Step::Working);
            let r = ui.interact(rect, Id::new(id), if can { Sense::click() } else { Sense::hover() });
            if r.hovered() && can {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(6),
                    if is_close { DANGER.gamma_multiply(0.85) } else { BG_4 },
                );
            }
            let c = rect.center();
            let color = if can { TEXT_2 } else { TEXT_3.gamma_multiply(0.5) };
            if is_close {
                ui.painter().line_segment([c + Vec2::splat(-5.0), c + Vec2::splat(5.0)], Stroke::new(1.4_f32, color));
                ui.painter()
                    .line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], Stroke::new(1.4_f32, color));
            } else {
                ui.painter()
                    .line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(5.0, 0.0)], Stroke::new(1.4_f32, color));
            }
            if r.clicked() {
                if is_close {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
        }
    }

    fn footer_buttons(&mut self, ui: &mut egui::Ui, body: Rect, buttons: &[(&str, Kind, bool)]) -> Option<usize> {
        let mut x = body.right();
        let y = body.bottom() - 44.0;
        let mut clicked = None;
        for (i, (label, kind, enabled)) in buttons.iter().enumerate().rev() {
            let w = (label.len() as f32 * 8.6 + 44.0).max(112.0);
            let rect = Rect::from_min_size(Pos2::new(x - w, y), Vec2::new(w, 44.0));
            if button(ui, rect, &format!("footer-{label}"), label, *kind, *enabled) {
                clicked = Some(i);
            }
            x -= w + 10.0;
        }
        clicked
    }

    fn welcome(&mut self, ui: &mut egui::Ui, body: Rect) {
        if self.uninstall {
            return self.confirm_uninstall(ui, body);
        }
        let mut y = body.top() + 6.0;
        overline(ui, Pos2::new(body.left(), y), &format!("Setup · version {}", install::VERSION), ACCENT);
        y += 26.0;
        y += wrap(ui, Pos2::new(body.left(), y), "Install Rus Launcher", semibold(34.0), TEXT_1, body.width());
        y += 10.0;
        y += wrap(
            ui,
            Pos2::new(body.left(), y),
            "A fast, native Minecraft launcher written in Rust. Setup installs it for you alone: no administrator rights, nothing outside your own folders.",
            regular(15.0),
            TEXT_2,
            body.width() - 20.0,
        );
        y += 26.0;
        let features = [
            ("Every version, every loader", "Vanilla, Fabric, Quilt, Forge and NeoForge, with Java fetched for you."),
            ("Mods from Modrinth", "Search, install and update mods, packs and shaders."),
            ("Horizon, ready to play", "Minecraft 26.4.1 rewritten in Rust, installed from Horizon's signed releases."),
        ];
        for (title, text) in features {
            let row = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width(), 58.0));
            ui.painter().rect_filled(row, CornerRadius::same(10), BG_2);
            ui.painter().rect_stroke(row, CornerRadius::same(10), Stroke::new(1.0_f32, LINE_1), StrokeKind::Inside);
            ui.painter().circle_filled(
                Pos2::new(row.left() + 22.0, row.center().y),
                4.0,
                if title.starts_with("Horizon") { HORIZON } else { ACCENT },
            );
            ui.painter().text(
                Pos2::new(row.left() + 40.0, row.top() + 11.0),
                Align2::LEFT_TOP,
                title,
                semibold(14.0),
                TEXT_1,
            );
            ui.painter().text(
                Pos2::new(row.left() + 40.0, row.top() + 31.0),
                Align2::LEFT_TOP,
                text,
                regular(12.5),
                TEXT_3,
            );
            y += 66.0;
        }
        if !install::has_payload() {
            wrap(
                ui,
                Pos2::new(body.left(), y + 6.0),
                "This is a development build of Setup without the launcher inside; it cannot install.",
                regular(12.5),
                WARNING,
                body.width(),
            );
        }
        ui.painter().text(
            Pos2::new(body.left(), body.bottom() - 22.0),
            Align2::LEFT_CENTER,
            "MIT licence · by continuing you accept it",
            regular(12.0),
            TEXT_3,
        );
        match self.footer_buttons(
            ui,
            body,
            &[("Options", Kind::Secondary, true), ("Install", Kind::Primary, install::has_payload())],
        ) {
            Some(0) => self.step = Step::Options,
            Some(1) => self.start(),
            _ => {}
        }
    }

    fn confirm_uninstall(&mut self, ui: &mut egui::Ui, body: Rect) {
        let mut y = body.top() + 6.0;
        overline(ui, Pos2::new(body.left(), y), "Uninstall", DANGER);
        y += 26.0;
        y += wrap(ui, Pos2::new(body.left(), y), "Remove Rus Launcher?", semibold(34.0), TEXT_1, body.width());
        y += 10.0;
        y += wrap(
            ui,
            Pos2::new(body.left(), y),
            &format!(
                "This removes the launcher from {}, its shortcuts and its Apps & features entry.",
                self.options.dir.display()
            ),
            regular(15.0),
            TEXT_2,
            body.width(),
        );
        y += 24.0;
        let data = rus_core::paths::data_dir().map(|d| d.display().to_string()).unwrap_or_default();
        let row = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width(), 64.0));
        let mut on = self.remove_data;
        checkbox(
            ui,
            row,
            "remove-data",
            &mut on,
            "Also remove game data",
            &format!("Instances, worlds, screenshots and Horizon in {data}. Off keeps them for a later install."),
            true,
        );
        self.remove_data = on;
        if install::read_manifest(&self.options.dir).is_none() {
            wrap(
                ui,
                Pos2::new(body.left(), y + 84.0),
                "No install record was found in this folder, so there is nothing to remove here.",
                regular(13.0),
                WARNING,
                body.width(),
            );
        }
        let can = install::read_manifest(&self.options.dir).is_some();
        match self.footer_buttons(ui, body, &[("Cancel", Kind::Secondary, true), ("Uninstall", Kind::Danger, can)]) {
            Some(0) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            Some(1) => self.start(),
            _ => {}
        }
    }

    fn options_page(&mut self, ui: &mut egui::Ui, body: Rect) {
        let mut y = body.top() + 6.0;
        overline(ui, Pos2::new(body.left(), y), "Options", ACCENT);
        y += 26.0;
        y += wrap(ui, Pos2::new(body.left(), y), "Where and what", semibold(30.0), TEXT_1, body.width());
        y += 20.0;
        overline(ui, Pos2::new(body.left(), y), "Install location", TEXT_3);
        y += 22.0;
        let field = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width() - 96.0, 40.0));
        ui.painter().rect_filled(field, CornerRadius::same(10), BG_2);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field.shrink2(Vec2::new(12.0, 10.0))));
        child.add(
            egui::TextEdit::singleline(&mut self.dir_text)
                .frame(false)
                .font(regular(14.0))
                .text_color(TEXT_1)
                .desired_width(field.width() - 24.0),
        );
        let reset = Rect::from_min_size(Pos2::new(field.right() + 10.0, y), Vec2::new(86.0, 40.0));
        if button(ui, reset, "reset-dir", "Default", Kind::Secondary, true) {
            self.dir_text = install::default_dir().display().to_string();
        }
        let check = install::check_dir(&PathBuf::from(self.dir_text.trim()));
        let focus = ui.ctx().memory(|m| m.focused().is_some());
        ui.painter().rect_stroke(
            field,
            CornerRadius::same(10),
            Stroke::new(
                1.0_f32,
                if check.is_err() {
                    DANGER.gamma_multiply(0.7)
                } else if focus {
                    ACCENT.gamma_multiply(0.6)
                } else {
                    LINE_3
                },
            ),
            StrokeKind::Inside,
        );
        y += 46.0;
        let note = match &check {
            Ok(()) => "Just for you. No administrator rights needed.".to_string(),
            Err(e) => e.clone(),
        };
        ui.painter().text(
            Pos2::new(body.left(), y),
            Align2::LEFT_TOP,
            note,
            regular(12.5),
            if check.is_ok() { TEXT_3 } else { DANGER },
        );
        y += 30.0;
        overline(ui, Pos2::new(body.left(), y), "Components", TEXT_3);
        y += 22.0;
        let card = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width(), 120.0));
        ui.painter().rect_filled(card, CornerRadius::same(12), BG_2);
        ui.painter().rect_stroke(card, CornerRadius::same(12), Stroke::new(1.0_f32, LINE_1), StrokeKind::Inside);
        let mut always = true;
        checkbox(
            ui,
            Rect::from_min_size(card.min + Vec2::new(16.0, 14.0), Vec2::new(card.width() - 32.0, 40.0)),
            "c-launcher",
            &mut always,
            "Rus Launcher",
            "The launcher itself. Required.",
            false,
        );
        let available = rus_core::horizon::available_here();
        let mut horizon = self.options.horizon && available;
        checkbox(
            ui,
            Rect::from_min_size(card.min + Vec2::new(16.0, 62.0), Vec2::new(card.width() - 32.0, 52.0)),
            "c-horizon",
            &mut horizon,
            "Horizon (optional)",
            if available {
                "Minecraft 26.4.1 in Rust by the Horizon Team (LGPL-3.0+). Downloads Horizon's own launcher from its GitHub releases and checks its signature. Needs your own copy of Java Edition."
            } else {
                "Horizon publishes no launcher for this computer."
            },
            available,
        );
        self.options.horizon = horizon;
        y += 132.0;
        overline(ui, Pos2::new(body.left(), y), "Shortcuts", TEXT_3);
        y += 22.0;
        let half = body.width() / 2.0;
        let mut d = self.options.desktop;
        checkbox(
            ui,
            Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(half, 24.0)),
            "s-desktop",
            &mut d,
            "Desktop",
            "",
            true,
        );
        self.options.desktop = d;
        let mut s = self.options.start_menu;
        let menu = if cfg!(windows) { "Start menu" } else { "Applications menu" };
        checkbox(
            ui,
            Rect::from_min_size(Pos2::new(body.left() + half, y), Vec2::new(half, 24.0)),
            "s-menu",
            &mut s,
            menu,
            "",
            true,
        );
        self.options.start_menu = s;
        match self.footer_buttons(
            ui,
            body,
            &[("Back", Kind::Secondary, true), ("Install", Kind::Primary, check.is_ok() && install::has_payload())],
        ) {
            Some(0) => self.step = Step::Welcome,
            Some(1) => self.start(),
            _ => {}
        }
    }

    fn working(&mut self, ui: &mut egui::Ui, body: Rect) {
        let (stage, fraction, log) =
            self.shared.lock().map(|r| (r.stage.clone(), r.fraction, r.log.clone())).unwrap_or_default();
        let mut y = body.top() + 6.0;
        overline(ui, Pos2::new(body.left(), y), if self.uninstall { "Removing" } else { "Installing" }, ACCENT);
        y += 26.0;
        let title = if self.uninstall { "Removing Rus Launcher" } else { "Installing Rus Launcher" };
        y += wrap(ui, Pos2::new(body.left(), y), title, semibold(30.0), TEXT_1, body.width());
        y += 28.0;
        ui.painter().text(
            Pos2::new(body.left(), y),
            Align2::LEFT_TOP,
            if stage.is_empty() { "Starting…" } else { &stage },
            medium(14.0),
            TEXT_2,
        );
        ui.painter().text(
            Pos2::new(body.right(), y),
            Align2::RIGHT_TOP,
            format!("{:.0}%", fraction * 100.0),
            medium(14.0),
            TEXT_2,
        );
        y += 28.0;
        let track = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width(), 8.0));
        ui.painter().rect_filled(track, CornerRadius::same(4), BG_3);
        let shown = ui.ctx().animate_value_with_time(Id::new("bar"), fraction.clamp(0.0, 1.0), 0.25);
        let fill = Rect::from_min_size(track.min, Vec2::new((track.width() * shown).max(8.0), 8.0));
        ui.painter().rect_filled(fill, CornerRadius::same(4), ACCENT);
        // a soft glow under the bar
        ui.painter().rect_filled(fill.expand2(Vec2::new(0.0, 3.0)), CornerRadius::same(6), ACCENT.gamma_multiply(0.12));
        y += 36.0;
        let logbox = Rect::from_min_max(Pos2::new(body.left(), y), Pos2::new(body.right(), body.bottom() - 6.0));
        ui.painter().rect_filled(logbox, CornerRadius::same(12), BG_0);
        ui.painter().rect_stroke(logbox, CornerRadius::same(12), Stroke::new(1.0_f32, LINE_1), StrokeKind::Inside);
        let mut ly = logbox.top() + 16.0;
        let lines = log.len();
        for (i, line) in log.iter().enumerate().skip(lines.saturating_sub(8)) {
            let last = i + 1 == lines;
            let c = Pos2::new(logbox.left() + 22.0, ly + 8.0);
            if last {
                ui.painter().circle_stroke(c, 5.0, Stroke::new(1.5_f32, ACCENT));
            } else {
                ui.painter().circle_filled(c, 4.0, SUCCESS);
            }
            ui.painter().text(
                Pos2::new(logbox.left() + 38.0, ly),
                Align2::LEFT_TOP,
                line,
                regular(13.0),
                if last { TEXT_1 } else { TEXT_3 },
            );
            ly += 24.0;
        }
    }

    fn done(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, body: Rect) {
        let warnings = self.shared.lock().map(|r| r.warnings.clone()).unwrap_or_default();
        let mut y = body.top() + 30.0;
        let c = Pos2::new(body.left() + 30.0, y + 30.0);
        ui.painter().circle_filled(c, 30.0, SUCCESS.gamma_multiply(0.14));
        ui.painter().circle_stroke(c, 30.0, Stroke::new(1.0_f32, SUCCESS.gamma_multiply(0.5)));
        ui.painter().line_segment([c + Vec2::new(-11.0, 0.0), c + Vec2::new(-3.0, 8.0)], Stroke::new(3.0_f32, SUCCESS));
        ui.painter().line_segment([c + Vec2::new(-3.0, 8.0), c + Vec2::new(12.0, -9.0)], Stroke::new(3.0_f32, SUCCESS));
        y += 84.0;
        let title = if self.uninstall { "Rus Launcher was removed" } else { "Rus Launcher is ready" };
        y += wrap(ui, Pos2::new(body.left(), y), title, semibold(32.0), TEXT_1, body.width());
        y += 10.0;
        let text = if self.uninstall {
            if self.remove_data {
                "The launcher and its game data are gone. Thanks for playing."
            } else {
                "Your instances and worlds were kept in the data folder, ready for a later install."
            }
        } else if self.options.horizon && warnings.is_empty() {
            "Installed with Horizon. Find it in your Library, or make a Horizon instance from New instance."
        } else {
            "Installed. Find it on your desktop and in the menu, or start it now."
        };
        y += wrap(ui, Pos2::new(body.left(), y), text, regular(15.0), TEXT_2, body.width());
        y += 18.0;
        for w in warnings.iter().take(3) {
            let h = wrap(ui, Pos2::new(body.left() + 18.0, y), w, regular(13.0), WARNING, body.width() - 18.0);
            ui.painter().circle_filled(Pos2::new(body.left() + 5.0, y + 8.0), 3.0, WARNING);
            y += h + 8.0;
        }
        if !self.uninstall {
            let row = Rect::from_min_size(Pos2::new(body.left(), body.bottom() - 34.0), Vec2::new(260.0, 24.0));
            let mut on = self.launch_after;
            checkbox(ui, row, "launch-after", &mut on, "Start Rus Launcher now", "", true);
            self.launch_after = on;
        }
        let label = if self.uninstall { "Close" } else { "Finish" };
        if self.footer_buttons(ui, body, &[(label, Kind::Primary, true)]).is_some() {
            self.finish(ctx);
        }
    }

    fn failed(&mut self, ui: &mut egui::Ui, body: Rect) {
        let mut y = body.top() + 6.0;
        overline(ui, Pos2::new(body.left(), y), "Something went wrong", DANGER);
        y += 26.0;
        let title = if self.uninstall { "Uninstall did not finish" } else { "Setup did not finish" };
        y += wrap(ui, Pos2::new(body.left(), y), title, semibold(30.0), TEXT_1, body.width());
        y += 18.0;
        let msg = self.error.clone().unwrap_or_default();
        let card = Rect::from_min_size(Pos2::new(body.left(), y), Vec2::new(body.width(), 90.0));
        ui.painter().rect_filled(card, CornerRadius::same(12), ACCENT_TINT);
        ui.painter().rect_stroke(
            card,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, DANGER.gamma_multiply(0.4)),
            StrokeKind::Inside,
        );
        wrap(ui, card.min + Vec2::new(18.0, 16.0), &msg, regular(14.0), TEXT_1, card.width() - 36.0);
        y += 106.0;
        wrap(
            ui,
            Pos2::new(body.left(), y),
            "Nothing was left half-done: you can fix the cause and try again.",
            regular(13.0),
            TEXT_3,
            body.width(),
        );
        match self.footer_buttons(ui, body, &[("Back", Kind::Secondary, true), ("Try again", Kind::Primary, true)]) {
            Some(0) => self.step = if self.uninstall { Step::Welcome } else { Step::Options },
            Some(1) => self.start(),
            _ => {}
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, wait, requested)) = self.shot.clone() else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let images: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.raw
                .events
                .iter()
                .filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
                .collect()
        });
        if let Some(image) = images.first() {
            let [w, h] = image.size;
            let mut rgba = Vec::with_capacity(w * h * 4);
            for p in &image.pixels {
                rgba.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
            }
            if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                let _ = buffer.save(&path);
            }
            std::process::exit(0);
        }
        let elapsed = ctx.input(|i| i.time) - self.started;
        if !requested && elapsed > wait {
            self.shot = Some((path, wait, true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
    }
}
