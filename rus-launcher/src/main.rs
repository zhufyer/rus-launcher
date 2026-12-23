#![cfg_attr(windows, windows_subsystem = "windows")]
// Painting helpers take many plain arguments by design, and the modal enum is
// cloned once per frame at most.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::large_enum_variant)]
//! Rus Launcher: a Minecraft launcher by Obsifox Studio.

mod accounts;
mod app;
mod icons;
mod services;
mod shots;
mod textures;
mod theme;
mod ui;
mod widgets;

fn window_icon() -> Option<egui::IconData> {
    let bytes = textures::Textures::bundled_bytes("brand/mark.png")?;
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
    Some(egui::IconData { rgba: image.into_raw(), width: 64, height: 64 })
}

fn main() -> eframe::Result {
    let shot = std::env::var_os("RUS_SHOT").is_some();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Rus Launcher")
        .with_app_id("rus-launcher")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1180.0, 720.0])
        .with_decorations(false)
        .with_resizable(true)
        .with_taskbar(true);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, centered: !shot, vsync: true, ..Default::default() };
    eframe::run_native("Rus Launcher", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
