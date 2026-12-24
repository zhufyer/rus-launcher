//! The launcher's window: opening size and place, remembering them, the
//! resize edges of the frameless window, and (on Windows) keeping the custom
//! title bar's window truly borderless (see `rus_core::window_frame` for the
//! black-strip / click-offset bug that fixes).

use std::path::{Path, PathBuf};

use egui::{Context, Id, Order, Pos2, Rect, Sense, Vec2, ViewportCommand};
use serde::{Deserialize, Serialize};

/// The size a first start opens at (points), before fitting it to the screen.
pub const DEFAULT_SIZE: Vec2 = Vec2::new(1280.0, 800.0);
/// The smallest the window may get; every page is laid out to work here.
pub const MIN_SIZE: Vec2 = Vec2::new(1024.0, 640.0);
/// The startup window: a small fixed popup, never resizable, never full screen.
pub const BOOT_SIZE: Vec2 = Vec2::new(520.0, 320.0);
/// Room left around a fitted window so it never looks full screen.
const SCREEN_MARGIN: f32 = 48.0;
/// The grab zone of the window's edges and corners.
const EDGE: f32 = 5.0;
const CORNER: f32 = 12.0;

/// What is remembered between runs (`window.json` in the data dir), in points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    /// Outer top-left of the restored window.
    #[serde(default)]
    pub pos: Option<[f32; 2]>,
    /// Inner size of the restored window.
    pub size: [f32; 2],
    #[serde(default)]
    pub maximized: bool,
}

impl Default for Geometry {
    fn default() -> Self {
        Self { pos: None, size: [DEFAULT_SIZE.x, DEFAULT_SIZE.y], maximized: false }
    }
}

impl Geometry {
    fn file(data_dir: &Path) -> PathBuf {
        data_dir.join("window.json")
    }

    pub fn load(data_dir: &Path) -> Self {
        std::fs::read(Self::file(data_dir))
            .ok()
            .and_then(|b| serde_json::from_slice::<Geometry>(&b).ok())
            .filter(|g| g.size.iter().all(|v| v.is_finite() && *v >= 200.0))
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) {
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(Self::file(data_dir), json);
        }
    }
}

/// The inner size a window that wants `want` gets on a screen whose usable
/// area is `screen` (points): never larger than the screen less a margin, never
/// smaller than [`MIN_SIZE`] unless the screen itself is smaller.
pub fn fit_size(want: Vec2, screen: Vec2) -> Vec2 {
    let room = (screen - Vec2::splat(SCREEN_MARGIN)).max(Vec2::splat(320.0));
    let min = MIN_SIZE.min(screen);
    want.min(room).max(min)
}

/// The viewport the launcher opens with.
pub fn viewport(data_dir: &Path, shot_size: Option<Vec2>) -> (egui::ViewportBuilder, bool) {
    let mut builder = egui::ViewportBuilder::default()
        .with_min_inner_size(MIN_SIZE)
        .with_decorations(false)
        .with_resizable(true)
        .with_maximize_button(true)
        .with_minimize_button(true)
        .with_fullscreen(false)
        .with_clamp_size_to_monitor_size(true);
    if let Some(size) = shot_size {
        return (builder.with_inner_size(size).with_position([0.0, 0.0]), false);
    }
    let saved = Geometry::load(data_dir);
    builder = builder.with_inner_size(Vec2::from(saved.size).max(MIN_SIZE));
    let centered = match saved.pos {
        Some(pos) => {
            builder = builder.with_position(pos);
            false
        }
        None => true,
    };
    // the launcher always opens as a normal window, even if it was maximized
    // when it was closed
    (builder, centered)
}

/// The viewport for the startup window (see `crate::boot`). It grows into the
/// launcher's window with [`Window::open_main`].
pub fn boot_viewport() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_inner_size(BOOT_SIZE)
        .with_min_inner_size(BOOT_SIZE)
        .with_decorations(false)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_minimize_button(true)
        .with_fullscreen(false)
        .with_maximized(false)
}

/// Where a window of outer `size` goes so its centre stays at `center`, kept
/// inside `work` when the usable screen area is known.
pub fn centered_on(center: Pos2, size: Vec2, work: Option<Rect>) -> Pos2 {
    let mut pos = center - size / 2.0;
    if let Some(work) = work {
        pos.x = pos.x.min(work.right() - size.x).max(work.left());
        pos.y = pos.y.min(work.bottom() - size.y).max(work.top());
    }
    pos
}

/// Per-window bookkeeping, owned by the app.
pub struct Window {
    data_dir: PathBuf,
    shot: bool,
    fitted: bool,
    /// The startup window is up: the launcher's size is neither fitted nor remembered.
    booting: bool,
    saved: Geometry,
    pending: Option<(Geometry, f64)>,
    repaint_until: f64,
    #[cfg(windows)]
    frame: Option<rus_core::window_frame::Frame>,
}

impl Window {
    pub fn new(data_dir: &Path, shot: bool, booting: bool) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            shot,
            fitted: shot,
            booting,
            saved: Geometry::load(data_dir),
            pending: None,
            repaint_until: 0.0,
            #[cfg(windows)]
            frame: None,
        }
    }

    /// Call at the top of every frame.
    pub fn update(&mut self, ctx: &Context, frame: &eframe::Frame) {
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
            if let Some(f) = self.frame {
                if f.maintain() {
                    self.repaint_until = now + 0.3;
                }
            }
        }
        #[cfg(not(windows))]
        let _ = frame;

        let info = ctx.input(|i| i.viewport().clone());
        // never full screen: a launcher is a window
        if info.fullscreen == Some(true) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        if self.booting {
            if info.maximized == Some(true) {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            }
        } else {
            if !self.fitted {
                self.fit(ctx, &info);
            }
            self.remember(ctx, &info, now);
        }
        if now < self.repaint_until {
            // some drivers keep showing the old frame stretched over a changed
            // window until a new one is drawn
            ctx.request_repaint();
        }
    }

    /// The usable area of the screen the window is on, in points (Windows
    /// knows it exactly; elsewhere the monitor's size is all there is).
    fn work_area(&self, info: &egui::ViewportInfo) -> Option<Rect> {
        #[cfg(windows)]
        {
            let ppp = info.native_pixels_per_point.unwrap_or(1.0).max(0.25);
            self.frame.and_then(|f| f.work_area()).map(|(l, t, r, b)| {
                Rect::from_min_max(Pos2::new(l as f32, t as f32) / ppp, Pos2::new(r as f32, b as f32) / ppp)
            })
        }
        #[cfg(not(windows))]
        {
            let _ = info;
            None
        }
    }

    /// The startup window is done: it grows, around its own centre, into the
    /// launcher's window at the remembered size (fitted to the screen, never
    /// maximized, never full screen) and becomes resizable.
    pub fn open_main(&mut self, ctx: &Context) {
        self.booting = false;
        self.fitted = true;
        let info = ctx.input(|i| i.viewport().clone());
        let work = self.work_area(&info);
        let screen = work.map(|w| w.size()).or(info.monitor_size);
        let want = Vec2::from(self.saved.size).max(MIN_SIZE);
        let size = match screen {
            Some(screen) => fit_size(want, screen),
            None => want,
        };
        ctx.send_viewport_cmd(ViewportCommand::Resizable(true));
        ctx.send_viewport_cmd(ViewportCommand::EnableButtons { close: true, minimized: true, maximize: true });
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_SIZE.min(size)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        if let Some(outer) = info.outer_rect {
            let frame = info.inner_rect.map(|i| outer.size() - i.size()).unwrap_or(Vec2::ZERO);
            let pos = centered_on(outer.center(), size + frame, work);
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        self.repaint_until = ctx.input(|i| i.time) + 0.5;
        ctx.request_repaint();
    }

    /// First frame: make sure the window fits the screen it opened on and is
    /// on it, now that the monitor is known.
    fn fit(&mut self, ctx: &Context, info: &egui::ViewportInfo) {
        let (Some(inner), Some(outer)) = (info.inner_rect, info.outer_rect) else { return };
        self.fitted = true;
        if info.maximized == Some(true) {
            return;
        }
        let ppp = info.native_pixels_per_point.unwrap_or(1.0).max(0.25);
        #[cfg(windows)]
        let work = self.frame.and_then(|f| f.work_area()).map(|(l, t, r, b)| {
            Rect::from_min_max(Pos2::new(l as f32, t as f32) / ppp, Pos2::new(r as f32, b as f32) / ppp)
        });
        #[cfg(not(windows))]
        let work: Option<Rect> = None;
        let screen = work.map(|w| w.size()).or(info.monitor_size);
        let Some(screen) = screen else { return };
        let size = fit_size(inner.size(), screen);
        if (size - inner.size()).length() > 1.0 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
        if let Some(work) = work {
            let frame = outer.size() - inner.size();
            let rect = rus_core::window_frame::fit_on(
                (work.left() as i32, work.top() as i32, work.right() as i32, work.bottom() as i32),
                Some((outer.left() as i32, outer.top() as i32)),
                ((size.x + frame.x) as i32, (size.y + frame.y) as i32),
            );
            let pos = Pos2::new(rect.0 as f32, rect.1 as f32);
            if (pos - outer.min).length() > 1.0 {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            }
        }
        let _ = ppp;
    }

    fn remember(&mut self, ctx: &Context, info: &egui::ViewportInfo, now: f64) {
        if self.shot || info.minimized == Some(true) || info.fullscreen == Some(true) {
            return;
        }
        let maximized = info.maximized == Some(true);
        let mut next = self.saved;
        next.maximized = maximized;
        if !maximized {
            if let (Some(inner), Some(outer)) = (info.inner_rect, info.outer_rect) {
                next.size = [inner.width().round(), inner.height().round()];
                next.pos = Some([outer.left().round(), outer.top().round()]);
            }
        }
        if next != self.saved {
            if self.pending.map(|(g, _)| g) != Some(next) {
                self.pending = Some((next, now));
            }
        } else {
            self.pending = None;
        }
        if let Some((geometry, since)) = self.pending {
            let busy = ctx.input(|i| i.pointer.any_down());
            if !busy && now - since > 0.8 {
                geometry.save(&self.data_dir);
                self.saved = geometry;
                self.pending = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(900));
            }
        }
    }

    /// Writes whatever is still pending (on exit).
    pub fn flush(&mut self) {
        if let Some((geometry, _)) = self.pending.take() {
            geometry.save(&self.data_dir);
            self.saved = geometry;
        }
    }
}

pub fn is_maximized(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Maximize or restore, the title bar's double-click and button.
pub fn toggle_maximized(ctx: &Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

/// The grab zones of a frameless window's edges, in a layer above everything.
/// Nothing while maximized.
pub fn resize_edges(ctx: &Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let screen = ctx.screen_rect();
    for (zone, direction, cursor) in edge_zones(screen) {
        egui::Area::new(Id::new(("resize-edge", format!("{direction:?}"))))
            .order(Order::Foreground)
            .fixed_pos(zone.min)
            .constrain(false)
            .show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(zone.size(), Sense::drag());
                let response = response.on_hover_cursor(cursor);
                if response.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
                }
            });
    }
}

/// The eight grab zones of a window `screen`: corners first so they win.
pub fn edge_zones(screen: Rect) -> Vec<(Rect, egui::ResizeDirection, egui::CursorIcon)> {
    use egui::CursorIcon as C;
    use egui::ResizeDirection as D;
    let (l, t, r, b) = (screen.left(), screen.top(), screen.right(), screen.bottom());
    let corner = |x: f32, y: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::splat(CORNER));
    vec![
        (corner(l, t), D::NorthWest, C::ResizeNorthWest),
        (corner(r - CORNER, t), D::NorthEast, C::ResizeNorthEast),
        (corner(l, b - CORNER), D::SouthWest, C::ResizeSouthWest),
        (corner(r - CORNER, b - CORNER), D::SouthEast, C::ResizeSouthEast),
        (Rect::from_min_max(Pos2::new(l + CORNER, t), Pos2::new(r - CORNER, t + EDGE)), D::North, C::ResizeNorth),
        (Rect::from_min_max(Pos2::new(l + CORNER, b - EDGE), Pos2::new(r - CORNER, b)), D::South, C::ResizeSouth),
        (Rect::from_min_max(Pos2::new(l, t + CORNER), Pos2::new(l + EDGE, b - CORNER)), D::West, C::ResizeWest),
        (Rect::from_min_max(Pos2::new(r - EDGE, t + CORNER), Pos2::new(r, b - CORNER)), D::East, C::ResizeEast),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_size_fits_small_and_large_screens() {
        // 1366x768 laptop, taskbar 40 px: never full screen, never below the minimum
        assert_eq!(fit_size(DEFAULT_SIZE, Vec2::new(1366.0, 728.0)), Vec2::new(1280.0, 680.0));
        // 1920x1080 at 125 % (1536x864, work 1536x816)
        assert_eq!(fit_size(DEFAULT_SIZE, Vec2::new(1536.0, 816.0)), Vec2::new(1280.0, 768.0));
        // a big monitor keeps the remembered size
        assert_eq!(fit_size(Vec2::new(1700.0, 1000.0), Vec2::new(2560.0, 1400.0)), Vec2::new(1700.0, 1000.0));
        // the old 1440x900 default on a 1440x900 screen no longer fills it
        assert_eq!(fit_size(Vec2::new(1440.0, 900.0), Vec2::new(1440.0, 860.0)), Vec2::new(1392.0, 812.0));
        // a screen smaller than the minimum: the screen wins
        assert_eq!(fit_size(DEFAULT_SIZE, Vec2::new(1000.0, 600.0)), Vec2::new(1000.0, 600.0));
    }

    #[test]
    fn edge_zones_cover_the_border_and_not_the_inside() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let zones = edge_zones(screen);
        assert_eq!(zones.len(), 8);
        for p in [Pos2::new(1.0, 1.0), Pos2::new(640.0, 2.0), Pos2::new(1279.0, 400.0), Pos2::new(640.0, 799.0)] {
            assert!(zones.iter().any(|(z, _, _)| z.contains(p)), "{p:?} grabs");
        }
        // the title bar's buttons sit at least 8 pt inside: not covered
        for p in [Pos2::new(640.0, 8.0), Pos2::new(1260.0, 28.0), Pos2::new(8.0, 400.0)] {
            assert!(!zones.iter().any(|(z, _, _)| z.contains(p)), "{p:?} free");
        }
        for (z, _, _) in &zones {
            assert!(screen.contains_rect(*z));
        }
    }

    #[test]
    fn the_launcher_grows_around_the_startup_window() {
        let work = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1536.0, 816.0));
        // centred on the popup's centre
        assert_eq!(centered_on(Pos2::new(768.0, 408.0), Vec2::new(1280.0, 768.0), Some(work)), Pos2::new(128.0, 24.0));
        // a popup near an edge: the launcher is pulled back onto the screen
        assert_eq!(centered_on(Pos2::new(100.0, 100.0), Vec2::new(1280.0, 768.0), Some(work)), Pos2::new(0.0, 0.0));
        assert_eq!(centered_on(Pos2::new(1500.0, 800.0), Vec2::new(1280.0, 768.0), Some(work)), Pos2::new(256.0, 48.0));
        // the startup window is a small popup, not a full window
        const { assert!(BOOT_SIZE.x < MIN_SIZE.x && BOOT_SIZE.y < MIN_SIZE.y) };
    }

    #[test]
    fn geometry_round_trips_and_rejects_nonsense() {
        let dir = std::env::temp_dir().join(format!("rus-window-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let g = Geometry { pos: Some([12.0, 34.0]), size: [1300.0, 820.0], maximized: true };
        g.save(&dir);
        assert_eq!(Geometry::load(&dir), g);
        std::fs::write(dir.join("window.json"), br#"{"size":[0,0]}"#).unwrap();
        assert_eq!(Geometry::load(&dir), Geometry::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
