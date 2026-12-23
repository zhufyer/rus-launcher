//! Window geometry for the launcher's and Setup's custom title bars, and the
//! Windows fix for the "black strip at the top, clicks land above the button"
//! bug.
//!
//! # The bug
//!
//! Both windows draw their own title bar (`with_decorations(false)`). winit
//! 0.30 still gives such a window the `WS_CAPTION` style (caption + border)
//! and only hides that frame by answering `WM_NCCALCSIZE` with a client area
//! that covers the whole window. Most systems honour that. Some (seen with
//! OpenGL drivers on Windows 10, older Intel GPUs, and after a maximize,
//! restore, snap or DPI change re-applies the styles) keep reserving the
//! caption for the window surface: the picture is drawn one caption height
//! lower, leaving a black strip at the top, while the mouse still reports
//! plain client coordinates. Every button then answers a little *above* where
//! it is drawn — exactly what users saw in Rus Launcher and in Setup.
//!
//! # The fix
//!
//! [`Frame::maintain`] runs once per frame on Windows. It removes
//! `WS_CAPTION` (which includes `WS_BORDER`) whenever winit has put it back,
//! has Windows recalculate the frame, and nudges the size by one pixel so the
//! GL surface is rebuilt at the true client size. `WS_THICKFRAME` stays, so
//! edge resizing and Aero Snap keep working. A window maximized without a
//! caption would cover the taskbar, so a maximized window's outer rect is
//! trimmed back to the work area plus its own invisible border
//! ([`maximized_rect`]). The pure geometry lives outside the `cfg(windows)`
//! block so it is unit-tested on every platform.

/// `(left, top, right, bottom)` in physical pixels, right/bottom exclusive.
pub type Rect = (i32, i32, i32, i32);

/// `WS_CAPTION` (`WS_BORDER | WS_DLGFRAME`): the OS title bar and its border.
pub const WS_CAPTION: u32 = 0x00C0_0000;
/// `WS_THICKFRAME`: the invisible sizing border. Kept for resize and snap.
pub const WS_THICKFRAME: u32 = 0x0004_0000;

/// How far past the monitor a maximized window's invisible border may reach
/// (about 8 px at 100 %, more at higher DPI). Beyond that the window is being
/// dragged or snapped, not parked, and is left alone.
const MAX_BORDER: i32 = 40;

/// The style a custom-title-bar window should have: no caption or border, all
/// else (sizing border, min/max boxes, system menu) unchanged.
pub fn borderless_style(style: u32) -> u32 {
    style & !WS_CAPTION
}

/// For a maximized window at `rect` on a monitor with `monitor` and `work`
/// rects: the outer rect it should have (the work area grown by its invisible
/// border on every side), or `None` when it already has it or is not a
/// parked maximize.
pub fn maximized_rect(rect: Rect, monitor: Rect, work: Rect) -> Option<Rect> {
    let (l, t, r, b) = rect;
    let (ml, mt, mr, mb) = monitor;
    let (wl, wt, wr, wb) = work;
    if ml >= mr || mt >= mb || wl >= wr || wt >= wb || wl < ml || wt < mt || wr > mr || wb > mb {
        return None;
    }
    // The border shows on an edge where nothing (no taskbar) is docked:
    // there the work area and the monitor share the edge.
    let border = [
        (wl == ml).then(|| ml - l),
        (wt == mt).then(|| mt - t),
        (wr == mr).then(|| r - mr),
        (wb == mb).then(|| b - mb),
    ]
    .into_iter()
    .flatten()
    .filter(|n| (0..=MAX_BORDER).contains(n))
    .min()?;
    // Each edge must sit `border` past either the monitor or the work area.
    let parked = |past_monitor: i32, past_work: i32| past_monitor == border || past_work == border;
    if !parked(ml - l, wl - l) || !parked(mt - t, wt - t) || !parked(r - mr, r - wr) || !parked(b - mb, b - wb) {
        return None;
    }
    let want = (wl - border, wt - border, wr + border, wb + border);
    (want != rect).then_some(want)
}

/// Where a restored window of `size` should go so all of it is on `work`:
/// the saved position when the window fits there, else centred. The size is
/// clamped to the work area first.
pub fn fit_on(work: Rect, pos: Option<(i32, i32)>, size: (i32, i32)) -> Rect {
    let (wl, wt, wr, wb) = work;
    let w = size.0.clamp(1, (wr - wl).max(1));
    let h = size.1.clamp(1, (wb - wt).max(1));
    let (x, y) = match pos {
        Some((x, y)) if x >= wl && y >= wt && x + w <= wr && y + h <= wb => (x, y),
        Some((x, y)) => (x.clamp(wl, wr - w), y.clamp(wt, wb - h)),
        None => (wl + (wr - wl - w) / 2, wt + (wb - wt - h) / 2),
    };
    (x, y, x + w, y + h)
}

#[cfg(windows)]
pub use platform::Frame;

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, GetWindowRect, IsIconic, IsZoomed, SetWindowLongW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    };

    /// A top-level window kept borderless across winit's style changes.
    #[derive(Debug, Clone, Copy)]
    pub struct Frame {
        hwnd: isize,
    }

    impl Frame {
        /// `hwnd` from the window's `RawWindowHandle::Win32`.
        pub fn new(hwnd: isize) -> Self {
            Self { hwnd }
        }

        fn handle(&self) -> HWND {
            self.hwnd as HWND
        }

        /// Strips the caption when winit put it back and keeps a maximized
        /// window off the taskbar. Cheap when nothing changed. Returns true
        /// when it changed the window (repaint soon after).
        pub fn maintain(&self) -> bool {
            if std::env::var_os("RUS_FRAME_FIX").is_some_and(|v| v == "0") {
                return false;
            }
            let hwnd = self.handle();
            // SAFETY: plain Win32 calls on our own live top-level window.
            unsafe {
                if IsIconic(hwnd) != 0 {
                    return false;
                }
                let mut changed = false;
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                let want = super::borderless_style(style);
                if want != style {
                    SetWindowLongW(hwnd, GWL_STYLE, want as i32);
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                    );
                    if IsZoomed(hwnd) == 0 {
                        // rebuild the GL surface at the true client size
                        let mut r: RECT = std::mem::zeroed();
                        if GetWindowRect(hwnd, &mut r) != 0 {
                            let (w, h) = (r.right - r.left, r.bottom - r.top);
                            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE;
                            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w, h + 1, flags);
                            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w, h, flags);
                        }
                    }
                    changed = true;
                }
                if IsZoomed(hwnd) != 0 {
                    changed |= self.keep_off_taskbar();
                }
                changed
            }
        }

        unsafe fn keep_off_taskbar(&self) -> bool {
            let hwnd = self.handle();
            unsafe {
                let mut r: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut r) == 0 {
                    return false;
                }
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return false;
                }
                let m = info.rcMonitor;
                let w = info.rcWork;
                let Some((l, t, rr, b)) = super::maximized_rect(
                    (r.left, r.top, r.right, r.bottom),
                    (m.left, m.top, m.right, m.bottom),
                    (w.left, w.top, w.right, w.bottom),
                ) else {
                    return false;
                };
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    l,
                    t,
                    rr - l,
                    b - t,
                    SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
                );
                true
            }
        }

        /// The work area of the monitor the window is on, in physical pixels.
        pub fn work_area(&self) -> Option<super::Rect> {
            // SAFETY: plain Win32 calls on our own live top-level window.
            unsafe {
                let monitor = MonitorFromWindow(self.handle(), MONITOR_DEFAULTTONEAREST);
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return None;
                }
                let w = info.rcWork;
                Some((w.left, w.top, w.right, w.bottom))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borderless_drops_only_the_caption() {
        const WS_SYSMENU: u32 = 0x0008_0000;
        const WS_MINIMIZEBOX: u32 = 0x0002_0000;
        const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
        const WS_BORDER: u32 = 0x0080_0000;
        let winit = WS_CAPTION | WS_BORDER | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
        let bare = borderless_style(winit);
        assert_eq!(bare & WS_CAPTION, 0, "caption gone");
        assert_eq!(bare & WS_BORDER, 0, "border gone");
        assert_ne!(bare & WS_THICKFRAME, 0, "resize border kept");
        assert_eq!(bare & (WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX), WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX);
        assert_eq!(borderless_style(bare), bare, "idempotent: the per-frame check is a no-op");
    }

    #[test]
    fn maximized_window_stays_off_the_taskbar() {
        let monitor = (0, 0, 1920, 1080);
        let covering = (-8, -8, 1928, 1088);
        for (work, want) in [
            ((0, 0, 1920, 1040), (-8, -8, 1928, 1048)),  // bottom taskbar
            ((0, 40, 1920, 1080), (-8, 32, 1928, 1088)), // top taskbar
            ((48, 0, 1920, 1080), (40, -8, 1928, 1088)), // left taskbar
            ((0, 0, 1872, 1080), (-8, -8, 1880, 1088)),  // right taskbar
        ] {
            assert_eq!(maximized_rect(covering, monitor, work), Some(want));
            assert_eq!(maximized_rect(want, monitor, work), None, "already right");
        }
    }

    #[test]
    fn maximized_border_scales_with_dpi_and_monitor_origin() {
        let monitor = (1920, -200, 4480, 1240);
        let work = (1920, -200, 4480, 1192);
        let rect = (1909, -211, 4491, 1251); // 11 px border at 150 %
        assert_eq!(maximized_rect(rect, monitor, work), Some((1909, -211, 4491, 1203)));
    }

    #[test]
    fn dragged_snapped_or_taskbarless_windows_are_left_alone() {
        let monitor = (0, 0, 1920, 1080);
        assert_eq!(maximized_rect((-8, -8, 1928, 1088), monitor, monitor), None);
        let work = (0, 0, 1920, 1040);
        assert_eq!(maximized_rect((100, 100, 1100, 800), monitor, work), None);
        assert_eq!(maximized_rect((0, 0, 960, 1040), monitor, work), None);
        assert_eq!(maximized_rect((-400, -8, 1528, 1088), monitor, work), None);
    }

    #[test]
    fn restored_window_is_fitted_on_screen() {
        let work = (0, 0, 1366, 728);
        // too big for a small laptop: clamped and centred
        assert_eq!(fit_on(work, None, (1440, 900)), (0, 0, 1366, 728));
        assert_eq!(fit_on(work, None, (1024, 640)), (171, 44, 1195, 684));
        // a saved spot that still fits is kept
        assert_eq!(fit_on(work, Some((10, 20)), (1024, 640)), (10, 20, 1034, 660));
        // a saved spot on a monitor that is gone is pulled back
        assert_eq!(fit_on(work, Some((2500, 300)), (1024, 640)), (342, 88, 1366, 728));
    }
}
