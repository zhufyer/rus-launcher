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

## Startup logo (0.5.3)

When the launcher opens it first shows the Zhufyer Play logotype centred on the brand kit's ink
(`#0A0C19`): the logo fades in, holds, fades out, then the ink lifts and the launcher shows through,
about 1.8 s in all. The launcher itself is drawn underneath from the first frame, so settings,
instances, pictures and network checks load while the logo is up; the logotype is decoded before
the first frame so it never pops in late. The window clears to the same ink while the logo shows,
and the borderless-window fix (`rus_core::window_frame`) runs on every frame as usual, so there is
no black strip.

- A click or any key cuts it short (about a third of a second); dragging moves the window.
- `rus_core::startup` decides: off when Settings › Launcher › "Show startup logo" is off, off for a
  launcher the updater restarted (`RUS_LAUNCHER_RESTARTED`), and off when it was shown in the last
  20 s (marker file `startup-logo` in the data folder), so a restart loop never shows it twice.
- `RUS_NO_SPLASH=1` turns it off for one run; `RUS_SHOT_PAGE=splash` holds it for a screenshot.
