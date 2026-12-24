#![cfg_attr(windows, windows_subsystem = "windows")]
// Painting helpers take many plain arguments by design, and the modal enum is
// cloned once per frame at most.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::large_enum_variant)]
//! Rus Launcher: a Minecraft launcher by Zhufyer Play.

mod accounts;
mod app;
mod boot;
mod icons;
mod services;
mod shots;
mod textures;
mod theme;
mod ui;
mod widgets;
mod window;

fn window_icon() -> Option<egui::IconData> {
    let bytes = textures::Textures::bundled_bytes("brand/app-icon.png")?;
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
    Some(egui::IconData { rgba: image.into_raw(), width: 64, height: 64 })
}

fn main() -> eframe::Result {
    let shot = std::env::var_os("RUS_SHOT").is_some();
    // RUS_SHOT_SIZE=1280x800: the window size for a screenshot
    let shot_size = std::env::var("RUS_SHOT_SIZE").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some(egui::Vec2::new(w.trim().parse().ok()?, h.trim().parse().ok()?))
    });
    let data_dir = rus_core::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("rus-launcher"));
    // the startup window (Zhufyer Play logo + update check) opens first, as a
    // small popup; it is skipped when the setting is off, right after an update
    // restarted the launcher, and in screenshots (unless they ask for it)
    let gate = if shot {
        std::env::var("RUS_SHOT_PAGE").is_ok_and(|p| p == "splash")
    } else {
        let _ = std::fs::create_dir_all(&data_dir);
        let enabled = rus_core::state::State::load(&data_dir).settings.show_startup_logo;
        std::env::var_os("RUS_NO_SPLASH").is_none() && rus_core::startup::should_show(&data_dir, enabled)
    };
    let (viewport, centered) = if gate {
        (window::boot_viewport(), true)
    } else {
        window::viewport(&data_dir, if shot { Some(shot_size.unwrap_or(egui::Vec2::new(1440.0, 900.0))) } else { None })
    };
    let mut viewport = viewport.with_title("Rus Launcher").with_app_id("rus-launcher").with_taskbar(true);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, centered, vsync: true, ..Default::default() };
    eframe::run_native("Rus Launcher", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, gate)))))
}
