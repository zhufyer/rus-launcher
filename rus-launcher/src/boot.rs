//! The startup window (0.5.4).
//!
//! Before the launcher opens, a small borderless popup shows the Zhufyer Play
//! logotype with a progress bar under it. The bar is the update gate: it asks
//! GitHub for the newest release, and when there is a newer build for this
//! machine it downloads it, puts it in place and restarts into it. Otherwise
//! (up to date, offline, GitHub slow) the popup grows into the launcher's own
//! window, which opens as a normal window, never maximized or full screen.
//!
//! The launcher itself is not drawn while the popup is up, but everything it
//! needs (settings, instances, the version list, pictures) loads behind it.

use std::time::Duration;

use egui::{Align2, Color32, Context, Id, Order, Pos2, Rect, Sense, Vec2};
use rus_core::task::Slot;
use rus_core::updater::{self, Release};

use crate::app::App;
use crate::icons::{self, Icon};
use crate::theme::*;
use crate::ui::{RUS_MARK, STUDIO, STUDIO_INK, STUDIO_LOGOTYPE_LG, STUDIO_VENOM};

/// The popup stays up at least this long, so it never just flickers.
const MIN_SHOW: f64 = 1.3;
/// GitHub gets this long to answer before the launcher opens anyway.
const CHECK_TIMEOUT: f64 = 8.0;
/// How long "Up to date" (or the reason it skipped) stays before the launcher opens.
const SETTLE: f64 = 0.45;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Not started yet (first frame).
    Idle,
    Checking,
    Downloading(String),
    /// The new build is in place and starting.
    Restarting(String),
    /// Nothing to install; the launcher opens at `at` (ctx time).
    Ready {
        note: String,
        at: f64,
    },
    Done,
}

pub struct Boot {
    logo: Option<egui::TextureHandle>,
    mark: Option<egui::TextureHandle>,
    check: Slot<Option<Release>>,
    download: Slot<std::path::PathBuf>,
    pending: Option<Release>,
    pub step: Step,
    start: Option<f64>,
    /// Screenshot mode: hold the popup mid-check.
    held: bool,
}

fn decode(ctx: &Context, name: &str, path: &str) -> Option<egui::TextureHandle> {
    let bytes = crate::textures::Textures::bundled_bytes(path)?;
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

impl Boot {
    pub fn new(ctx: &Context, held: bool) -> Self {
        Self {
            // decoded before the first frame so nothing pops in late
            logo: decode(ctx, "boot-logo", STUDIO_LOGOTYPE_LG),
            mark: decode(ctx, "boot-mark", RUS_MARK),
            check: Slot::default(),
            download: Slot::default(),
            pending: None,
            step: Step::Idle,
            start: None,
            held,
        }
    }

    /// The bar: Some(fraction) for a download, None while it waits on GitHub.
    fn fraction(&self, now: f64) -> Option<f32> {
        match &self.step {
            Step::Downloading(_) => self.download.progress().and_then(|p| p.fraction()),
            Step::Restarting(_) => Some(1.0),
            Step::Ready { at, .. } => {
                // fills the rest of the way while it settles
                let left = ((at - now) / SETTLE).clamp(0.0, 1.0) as f32;
                Some(1.0 - 0.15 * left)
            }
            _ => None,
        }
    }

    fn status(&self) -> String {
        match &self.step {
            Step::Idle | Step::Checking => "Checking for updates…".into(),
            Step::Downloading(v) => format!("Downloading Rus Launcher {v}…"),
            Step::Restarting(v) => format!("Installing Rus Launcher {v}…"),
            Step::Ready { note, .. } => note.clone(),
            Step::Done => "Starting…".into(),
        }
    }
}

/// What the gate does once GitHub answered: install `release` or open the launcher.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Install,
    /// Newer, but the player said "later" to it (or it has no build here).
    Offer,
    UpToDate,
}

pub fn verdict(release: &Release, current: &str, skipped: &str) -> Verdict {
    if !updater::newer(&release.tag, current) {
        Verdict::UpToDate
    } else if release.asset.is_none() || skipped == release.tag {
        Verdict::Offer
    } else {
        Verdict::Install
    }
}

/// Runs the gate and draws the popup. Returns true while it is up.
pub fn show(app: &mut App, ctx: &Context) -> bool {
    let Some(mut boot) = app.boot.take() else { return false };
    let now = ctx.input(|i| i.time);
    let start = *boot.start.get_or_insert(now);
    let elapsed = now - start;

    if !boot.held {
        advance(app, &mut boot, now, elapsed);
    }
    if boot.step == Step::Done {
        app.window.open_main(ctx);
        app.page_since = now;
        return false;
    }
    draw(&boot, ctx, now, elapsed);
    app.boot = Some(boot);
    ctx.request_repaint_after(Duration::from_millis(16));
    true
}

fn advance(app: &mut App, boot: &mut Boot, now: f64, elapsed: f64) {
    match boot.step.clone() {
        Step::Idle => {
            let check = app.state.settings.check_updates && std::env::var_os("RUS_NO_UPDATE_CHECK").is_none();
            if check {
                boot.check.start(Some(app.waker()), |_| updater::latest());
                boot.step = Step::Checking;
            } else {
                boot.step = Step::Ready { note: format!("Rus Launcher {}", rus_core::VERSION), at: now + SETTLE };
            }
        }
        Step::Checking => {
            if let Some(result) = boot.check.poll() {
                app.services.release_checked = true;
                boot.step = match result {
                    Ok(Some(release)) => match verdict(&release, rus_core::VERSION, &app.state.settings.skip_version) {
                        Verdict::Install => {
                            let label = updater::version_label(&release.tag);
                            let dir = app.data_dir.join("updates");
                            let r = release.clone();
                            boot.download.start(Some(app.waker()), move |p| updater::download(&r, &dir, p));
                            boot.pending = Some(release);
                            Step::Downloading(label)
                        }
                        Verdict::Offer => {
                            let label = updater::version_label(&release.tag);
                            app.notify(
                                &format!("Rus Launcher {label} is out"),
                                "Open Settings → Launcher to update.",
                                crate::widgets::Tone::Info,
                            );
                            app.services.release = Some(release);
                            Step::Ready { note: format!("Rus Launcher {label} is available"), at: now + SETTLE }
                        }
                        Verdict::UpToDate => {
                            Step::Ready { note: format!("Up to date · {}", rus_core::VERSION), at: now + SETTLE }
                        }
                    },
                    Ok(None) => Step::Ready { note: format!("Rus Launcher {}", rus_core::VERSION), at: now + SETTLE },
                    Err(_) => Step::Ready { note: "Offline · starting anyway".into(), at: now + SETTLE },
                };
            } else if elapsed > CHECK_TIMEOUT {
                boot.check.cancel();
                boot.step = Step::Ready { note: "GitHub is slow · starting anyway".into(), at: now + SETTLE };
            }
        }
        Step::Downloading(label) => {
            if let Some(result) = boot.download.poll() {
                match result {
                    Ok(path) => {
                        boot.step = Step::Restarting(label);
                        app.save_now();
                        match updater::replace_and_relaunch(&path) {
                            Ok(()) => {
                                app.window.flush();
                                std::process::exit(0);
                            }
                            Err(error) => {
                                app.toast_error("The update could not be installed", &error.to_string());
                                app.services.release = boot.pending.take();
                                boot.step =
                                    Step::Ready { note: "Update failed · starting anyway".into(), at: now + SETTLE };
                            }
                        }
                    }
                    Err(error) => {
                        app.toast_error("The update did not finish", &error.to_string());
                        app.services.release = boot.pending.take();
                        boot.step = Step::Ready { note: "Update failed · starting anyway".into(), at: now + SETTLE };
                    }
                }
            }
        }
        Step::Ready { at, .. } => {
            if now >= at && elapsed >= MIN_SHOW {
                boot.step = Step::Done;
            }
        }
        Step::Restarting(_) | Step::Done => {}
    }
}

fn draw(boot: &Boot, ctx: &Context, now: f64, elapsed: f64) {
    let screen = ctx.screen_rect();
    let fade = ease_out((elapsed / 0.35).clamp(0.0, 1.0) as f32);
    egui::Area::new(Id::new("boot")).order(Order::Foreground).fixed_pos(screen.min).fade_in(false).show(ctx, |ui| {
        // the whole popup moves the window
        let response = ui.allocate_rect(screen, Sense::click_and_drag());
        if response.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let painter = ui.painter();
        painter.rect_filled(screen, 0.0, STUDIO_INK);
        painter.rect_stroke(screen, 0.0, line(alpha(Color32::WHITE, 0.07)), egui::StrokeKind::Inside);

        // the logotype, a little above centre, with a soft venom glow behind the Z
        let center = Pos2::new(screen.center().x, screen.top() + screen.height() * 0.40);
        let logo_bottom = if let Some(logo) = &boot.logo {
            let s = logo.size_vec2();
            let w = (screen.width() * 0.62).min(340.0) * (0.97 + 0.03 * fade);
            let r = Rect::from_center_size(center, Vec2::new(w, w * s.y / s.x));
            painter.add(
                egui::epaint::Shadow { offset: [0, 0], blur: 70, spread: 0, color: alpha(STUDIO_VENOM, 0.18 * fade) }
                    .as_shape(
                        Rect::from_center_size(
                            r.left_center() + Vec2::new(r.height() * 0.6, 0.0),
                            Vec2::splat(r.height() * 0.7),
                        ),
                        radius(R_XL),
                    ),
            );
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(logo.id(), r, uv, alpha(Color32::WHITE, fade));
            r.bottom()
        } else {
            painter.text(center, Align2::CENTER_CENTER, STUDIO, semibold(28.0), alpha(TEXT_1, fade));
            center.y + 16.0
        };

        // the bar: a moving segment while it waits on GitHub, then real progress
        let bar_w = (screen.width() * 0.62).min(340.0);
        let bar = Rect::from_center_size(Pos2::new(center.x, logo_bottom + 44.0), Vec2::new(bar_w, 4.0));
        painter.rect_filled(bar, radius(2), alpha(Color32::WHITE, 0.08 * fade));
        match boot.fraction(now) {
            Some(f) => {
                let done = Rect::from_min_size(bar.min, Vec2::new(bar.width() * f.clamp(0.0, 1.0), bar.height()));
                painter.rect_filled(done, radius(2), alpha(STUDIO_VENOM, fade));
            }
            None => {
                let t = if boot.held { 0.35 } else { (now * 0.9).fract() as f32 };
                let seg = bar.width() * 0.3;
                let x0 = bar.left() - seg + (bar.width() + seg) * ease_in_out(t);
                let r = Rect::from_min_max(
                    Pos2::new(x0.max(bar.left()), bar.top()),
                    Pos2::new((x0 + seg).min(bar.right()), bar.bottom()),
                );
                if r.width() > 0.0 {
                    painter.rect_filled(r, radius(2), alpha(STUDIO_VENOM, fade));
                }
            }
        }
        // status under the bar: what it is doing, and the percentage while downloading
        painter.text(
            Pos2::new(bar.left(), bar.bottom() + 12.0),
            Align2::LEFT_TOP,
            boot.status(),
            regular(12.0),
            alpha(TEXT_2, fade),
        );
        if let Some(f) = boot.fraction(now).filter(|_| matches!(boot.step, Step::Downloading(_))) {
            painter.text(
                Pos2::new(bar.right(), bar.bottom() + 12.0),
                Align2::RIGHT_TOP,
                format!("{:.0}%", f * 100.0),
                regular(12.0),
                alpha(TEXT_3, fade),
            );
        }

        // footer: the app's own R and its version
        let foot = Pos2::new(screen.left() + 18.0, screen.bottom() - 18.0);
        let mut x = foot.x;
        if let Some(mark) = &boot.mark {
            let r = Rect::from_min_size(Pos2::new(x, foot.y - 16.0), Vec2::splat(16.0));
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(mark.id(), r, uv, alpha(Color32::WHITE, 0.9 * fade));
            x += 24.0;
        }
        painter.text(
            Pos2::new(x, foot.y - 8.0),
            Align2::LEFT_CENTER,
            format!("Rus Launcher {}", rus_core::VERSION),
            regular(11.5),
            alpha(TEXT_3, fade),
        );
        painter.text(
            Pos2::new(screen.right() - 18.0, foot.y - 8.0),
            Align2::RIGHT_CENTER,
            "github.com/zhufyer",
            regular(11.5),
            alpha(TEXT_4, fade),
        );

        // close: quits before the launcher opens
        let close = Rect::from_min_size(Pos2::new(screen.right() - 38.0, screen.top() + 8.0), Vec2::new(30.0, 26.0));
        let r = ui.interact(close, Id::new("boot-close"), Sense::click());
        let hover = ctx.animate_bool_with_time(r.id.with("h"), r.hovered(), D_FAST);
        painter.rect_filled(close, radius(R_SM), alpha(DANGER, 0.85 * hover));
        icons::paint(
            painter,
            Rect::from_center_size(close.center(), Vec2::splat(12.0)),
            Icon::Close,
            mix(TEXT_3, Color32::WHITE, hover),
        );
        if r.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });
}

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rus_core::updater::Asset;

    fn release(tag: &str, asset: bool) -> Release {
        Release {
            tag: tag.into(),
            name: tag.into(),
            notes: String::new(),
            published: String::new(),
            asset: asset.then(|| Asset { name: "x".into(), url: "https://x".into(), size: 1, sha256: None }),
        }
    }

    #[test]
    fn the_gate_installs_only_a_newer_build_for_this_machine() {
        assert_eq!(verdict(&release("v0.5.5", true), "0.5.4", ""), Verdict::Install);
        assert_eq!(verdict(&release("v0.5.4", true), "0.5.4", ""), Verdict::UpToDate);
        assert_eq!(verdict(&release("v0.5.3", true), "0.5.4", ""), Verdict::UpToDate);
        // no build for this machine, or the player said later to it: offered, not forced
        assert_eq!(verdict(&release("v0.5.5", false), "0.5.4", ""), Verdict::Offer);
        assert_eq!(verdict(&release("v0.5.5", true), "0.5.4", "v0.5.5"), Verdict::Offer);
    }
}
