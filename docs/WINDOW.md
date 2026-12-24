# The window (Rus Launcher 0.5.1)

## Black strip at the top, clicks land above the buttons (Windows)

**Symptom.** Sometimes, in the launcher and in Setup, a black band appeared
along the top of the window and everything was pushed down by it, while the
mouse still worked on the old positions: to press a button you had to click a
little above it.

**Cause.** Both windows draw their own title bar, so they are created without
OS decorations (`with_decorations(false)`). winit 0.30, which eframe uses,
still gives such a window the `WS_CAPTION` style (title bar + border) and only
*hides* that frame by answering `WM_NCCALCSIZE` with a client area that covers
the whole window. Some systems keep reserving the caption for the window's
drawing surface anyway: seen with OpenGL drivers on Windows 10 and older Intel
GPUs, and after anything that makes winit re-apply its styles (maximize,
restore, snap, minimize, focus, a DPI change). The picture is then presented
one caption height lower (the black strip), but mouse positions are still
reported in plain client coordinates, so egui's hit-testing is offset from
what is drawn by exactly the strip's height.

**Fix.** `rus_core::window_frame::Frame::maintain` runs once per frame in both
programs on Windows:

* it removes `WS_CAPTION` (which includes `WS_BORDER`) whenever winit has put
  it back, has Windows recalculate the frame (`SWP_FRAMECHANGED`), and nudges
  the window size by one pixel so the OpenGL surface is rebuilt at the true
  client size;
* `WS_THICKFRAME` stays, so edge resizing and Aero Snap keep working;
* a window maximized without a caption would cover the taskbar, so a maximized
  window's outer rect is trimmed back to the monitor's work area plus its own
  invisible border (`maximized_rect`, unit-tested for taskbars on every edge,
  other monitor origins and DPI-scaled borders);
* for 0.3 s after any such change the window keeps repainting, because some
  drivers show the old frame stretched over the new geometry until a new one
  is drawn.

`RUS_FRAME_FIX=0` turns the fix off, to compare.

## Window behaviour

* The launcher opens as a normal window, never full screen: 1280 x 800 on a
  first start, centred, and never larger than the screen's work area less a
  48 pt margin (so on a 1366 x 768 laptop it no longer fills the screen). The
  old build asked for 1440 x 900 with a 1180 x 720 minimum, which on many
  laptop screens (1366 x 768, 1440 x 900, 1920 x 1080 at 125-150 %) was clamped
  to the whole monitor and looked like full screen.
* Minimum size 1024 x 640; every page is laid out to work there.
* Size, position and maximized state are remembered in `window.json` in the
  data dir. A saved position that is no longer on a screen (a monitor was
  unplugged) is pulled back onto the nearest one.
* Title bar: drag to move, double-click to maximize/restore, buttons for
  minimize, maximize/restore and close. Restoring returns to the size the
  window had before it was maximized.
* Resize from any edge or corner (5 pt edges, 12 pt corners) while not
  maximized.
* Setup is a fixed 880 x 560 window, centred; it cannot be maximized or made
  full screen.

## Startup window (0.5.4)

The launcher now opens in two steps:

1. **A small popup** (520 x 320, borderless, not resizable, never maximized or full screen) on the
   brand kit's ink (`#0A0C19`): the Zhufyer Play logotype, a venom-green progress bar under it, the
   status line ("Checking for updates…", "Downloading Rus Launcher 0.5.x… 42%", "Up to date · 0.5.4")
   and, at the bottom, the Rus Launcher R with the version. The popup can be dragged and has a close
   button.
2. **The update gate**: while it is up, the popup asks GitHub for the newest release
   (`rus_core::updater::latest`). A newer build for this machine is downloaded (the bar shows real
   progress), put in place and started; the new build opens straight into the launcher. A version
   the player said "Later" to, or one without a build for this machine, is only offered (bell and
   Settings › Launcher). Offline, an error, or no answer within 8 s: the launcher opens anyway.
3. **The launcher window**: the popup grows around its own centre into the launcher's window at the
   remembered size, fitted to the screen (`window::fit_size`) and pulled back onto it
   (`window::centered_on`). It always opens as a normal window: a maximized state saved when the
   launcher was closed is not restored.

The popup shows for at least 1.3 s. It is skipped (the launcher opens directly, and the update check
runs in the background as before) when Settings › Launcher › "Show startup window" is off, right after
the updater restarted the launcher (`RUS_LAUNCHER_RESTARTED`), when it was shown in the last 20 s
(`rus_core::startup`), and with `RUS_NO_SPLASH=1`. `RUS_SHOT_PAGE=splash` holds it for a screenshot.
