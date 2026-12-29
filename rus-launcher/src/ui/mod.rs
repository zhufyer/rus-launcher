//! Pages and overlays. Shared drawing helpers live here.

pub mod browse;
pub mod cosmetics;
pub mod home;
pub mod instance;
pub mod library;
pub mod modals;
pub mod palette;
pub mod settings;
pub mod shell;
pub mod toasts;

use egui::{Color32, CornerRadius, Pos2, Rect, TextureHandle, Ui, Vec2};
use rus_core::instance::{Cover, Instance, Loader};

use crate::app::App;
use crate::theme::*;
use crate::widgets;

/// The studio's name and its bundled pictures (Zhufyer Play, the venom-Z brand kit, dark-background
/// variants). The R stays the app's own logo and icon.
pub use rus_core::STUDIO;
/// The app's own wordmark (RUS over LAUNCHER) and its R mark.
pub const RUS_WORDMARK: &str = "brand/rus-wordmark.png";
pub const RUS_MARK: &str = "brand/mark.png";
pub const STUDIO_MARK_SM: &str = "brand/zhufyer-play-mark-sm.png";
pub const STUDIO_LOGOTYPE: &str = "brand/zhufyer-play-logotype.png";
pub const STUDIO_LOGOTYPE_LG: &str = "brand/zhufyer-play-logotype-lg.png";

/// The picture an instance is shown with, when it is ready.
pub fn cover_texture(app: &mut App, instance: &Instance) -> Option<TextureHandle> {
    match &instance.cover {
        Cover::Custom(path) => {
            let ctx = app.ctx.clone();
            app.textures.file(&ctx, path).or_else(|| version_poster(app, &instance.game_version))
        }
        Cover::Poster(stem) => app.textures.bundled(&format!("posters/{stem}.jpg")),
        Cover::Version => {
            if instance.loader == Loader::Horizon {
                None
            } else {
                version_poster(app, &instance.game_version)
            }
        }
    }
}

pub fn version_poster(app: &mut App, version: &str) -> Option<TextureHandle> {
    let art = rus_core::versions::art_for(version);
    app.textures.bundled(&format!("posters/{}.jpg", art.file))
}

pub fn version_icon(app: &mut App, version: &str) -> Option<TextureHandle> {
    let art = rus_core::versions::art_for(version);
    app.textures.bundled(&format!("icons/{}.png", art.file))
}

/// Paints `texture` into `rect` like CSS `object-fit: cover`, optionally zoomed.
pub fn paint_cover(ui: &Ui, rect: Rect, texture: &TextureHandle, r: CornerRadius, zoom: f32, tint: Color32) {
    let size = texture.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let target = rect.width() / rect.height();
    let source = size.x / size.y;
    let (mut uw, mut uh) = if source > target { (target / source, 1.0) } else { (1.0, source / target) };
    uw /= zoom.max(1.0);
    uh /= zoom.max(1.0);
    let uv = Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(uw, uh));
    egui::Image::new((texture.id(), rect.size())).uv(uv).corner_radius(r).tint(tint).paint_at(ui, rect);
}

/// Horizon's card art: drawn, not bundled, so nothing of Horizon's branding is copied.
pub fn paint_horizon_art(ui: &Ui, rect: Rect, r: CornerRadius) {
    let painter = ui.painter_at(rect);
    let sky_top = Color32::from_rgb(0x12, 0x14, 0x2e);
    let sky_mid = Color32::from_rgb(0x3a, 0x2b, 0x5c);
    let glow = Color32::from_rgb(0xff, 0x9a, 0x5a);
    painter.rect_filled(rect, r, sky_top);
    let horizon_y = rect.top() + rect.height() * 0.62;
    widgets::vertical_fade(
        &painter,
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), horizon_y)),
        sky_top,
        sky_mid,
    );
    widgets::vertical_fade(
        &painter,
        Rect::from_min_max(
            Pos2::new(rect.left(), horizon_y - rect.height() * 0.18),
            Pos2::new(rect.right(), horizon_y),
        ),
        alpha(glow, 0.0),
        alpha(glow, 0.55),
    );
    let sun = Pos2::new(rect.center().x + rect.width() * 0.12, horizon_y);
    painter.circle_filled(sun, rect.height() * 0.16, alpha(Color32::from_rgb(0xff, 0xc8, 0x7a), 0.9));
    painter.circle_filled(sun, rect.height() * 0.24, alpha(glow, 0.18));
    // blocky hills
    let ground = Color32::from_rgb(0x14, 0x12, 0x22);
    let step = (rect.width() / 18.0).max(6.0);
    let mut x = rect.left();
    let mut i = 0u32;
    while x < rect.right() {
        let h = (((i * 7919) % 13) as f32 / 13.0) * rect.height() * 0.08 + rect.height() * 0.02;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x, horizon_y - h), Pos2::new((x + step).min(rect.right()), rect.bottom())),
            CornerRadius::ZERO,
            ground,
        );
        x += step;
        i += 1;
    }
    widgets::vertical_fade(
        &painter,
        Rect::from_min_max(Pos2::new(rect.left(), horizon_y), rect.max),
        alpha(ground, 0.0),
        alpha(BG_0, 0.6),
    );
}

/// The card picture of an instance, with a skeleton until it loads.
pub fn paint_instance_art(app: &mut App, ui: &Ui, rect: Rect, instance: &Instance, r: CornerRadius, zoom: f32) {
    if instance.loader == Loader::Horizon && instance.cover == Cover::Version {
        paint_horizon_art(ui, rect, r);
        return;
    }
    match cover_texture(app, instance) {
        Some(texture) => paint_cover(ui, rect, &texture, r, zoom, Color32::WHITE),
        None => widgets::skeleton(ui.painter(), rect, r.nw, app.now()),
    }
}

/// Small square thumbnail (dock, play bar, lists).
pub fn paint_instance_thumb(app: &mut App, ui: &Ui, rect: Rect, instance: &Instance, r: u8) {
    paint_instance_art(app, ui, rect, instance, radius(r), 1.0);
}

/// A Modrinth project icon, or a generated tile with its initial.
pub fn paint_project_icon(app: &mut App, ui: &Ui, rect: Rect, url: Option<&str>, title: &str) {
    let r = radius(R_MD);
    if let Some(url) = url.filter(|u| !u.is_empty()) {
        if let Some(texture) = app.textures.remote(url, 128) {
            paint_cover(ui, rect, &texture, r, 1.0, Color32::WHITE);
            return;
        }
        if !app.textures.failed(url) {
            widgets::skeleton(ui.painter(), rect, R_MD, app.now());
            return;
        }
    }
    let hash = title.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let palette = [
        Color32::from_rgb(0x2f, 0x8f, 0x5b),
        Color32::from_rgb(0x6c, 0x4c, 0xd6),
        Color32::from_rgb(0xc2, 0x7c, 0x2c),
        Color32::from_rgb(0x2d, 0x6f, 0xc7),
        Color32::from_rgb(0xb8, 0x3b, 0x5e),
        Color32::from_rgb(0x3d, 0x8c, 0x8c),
    ];
    let base = palette[(hash as usize) % palette.len()];
    widgets::gradient_rect(ui.painter(), rect, r, mix(base, Color32::WHITE, 0.15), mix(base, Color32::BLACK, 0.25));
    let initial: String =
        title.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    let g = widgets::galley(ui, &initial, semibold(rect.height() * 0.42), Color32::WHITE, f32::INFINITY);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
}

/// The player's face from the worn skin, or Steve's colours as a stand-in.
pub fn paint_face(app: &mut App, ui: &Ui, rect: Rect) {
    if let Some(texture) = skin_texture(app, "skin:face") {
        egui::Image::new((texture.id(), rect.size())).corner_radius(radius(R_SM)).paint_at(ui, rect);
        return;
    }
    paint_default_face(ui, rect);
}

/// An account's face in a list: the active one's live skin, the others'
/// looked up once.
pub fn paint_avatar(app: &mut App, ui: &Ui, rect: Rect, account: &rus_core::accounts::Account) {
    if app.state.accounts.active.as_deref() == Some(account.id.as_str()) && app.services.skin.is_some() {
        paint_face(app, ui, rect);
        return;
    }
    let key = format!("avatar:{}", account.id);
    let texture = match app.textures.get(&key) {
        Some(t) => Some(t),
        None => crate::accounts::avatar(app, account).and_then(|skin| {
            let views = crate::textures::skin_views(&skin.bytes, skin.model == "slim")?;
            let ctx = app.ctx.clone();
            Some(app.textures.put(&ctx, &key, views.face, true))
        }),
    };
    match texture {
        Some(t) => {
            egui::Image::new((t.id(), rect.size())).corner_radius(radius(R_SM)).paint_at(ui, rect);
        }
        None => paint_default_face(ui, rect),
    }
}

/// Steve's face, drawn, for when there is no skin to show.
pub fn paint_default_face(ui: &Ui, rect: Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect, radius(R_SM), Color32::from_rgb(0x6b, 0x4a, 0x32));
    let unit = rect.width() / 8.0;
    let skin = Color32::from_rgb(0xb7, 0x83, 0x6b);
    painter.rect_filled(
        Rect::from_min_size(rect.min + Vec2::new(0.0, unit * 2.0), Vec2::new(rect.width(), unit * 6.0)),
        radius(R_SM),
        skin,
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min + Vec2::new(unit, unit * 4.0), Vec2::splat(unit)),
        CornerRadius::ZERO,
        Color32::WHITE,
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min + Vec2::new(unit * 2.0, unit * 4.0), Vec2::splat(unit)),
        CornerRadius::ZERO,
        Color32::from_rgb(0x52, 0x3d, 0x89),
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min + Vec2::new(unit * 5.0, unit * 4.0), Vec2::splat(unit)),
        CornerRadius::ZERO,
        Color32::from_rgb(0x52, 0x3d, 0x89),
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min + Vec2::new(unit * 6.0, unit * 4.0), Vec2::splat(unit)),
        CornerRadius::ZERO,
        Color32::WHITE,
    );
}

/// An account kind's service icon: Microsoft's four squares, the Ely.by,
/// TLauncher and Horizon logos, a person for offline accounts. `dim` for a
/// kind that cannot be picked.
pub fn paint_kind_icon(app: &mut App, ui: &Ui, rect: Rect, kind: rus_core::accounts::AccountKind, dim: bool) {
    use rus_core::accounts::AccountKind;
    let fade = |c: Color32| if dim { alpha(c, 0.35) } else { c };
    let painter = ui.painter();
    match kind {
        AccountKind::Microsoft => {
            let gap = (rect.width() * 0.06).max(1.0);
            let side = (rect.width() - gap) / 2.0;
            let colors = [
                Color32::from_rgb(0xF2, 0x50, 0x22),
                Color32::from_rgb(0x7F, 0xBA, 0x00),
                Color32::from_rgb(0x00, 0xA4, 0xEF),
                Color32::from_rgb(0xFF, 0xB9, 0x00),
            ];
            for (i, color) in colors.into_iter().enumerate() {
                let min = rect.min + Vec2::new((i % 2) as f32 * (side + gap), (i / 2) as f32 * (side + gap));
                painter.rect_filled(Rect::from_min_size(min, Vec2::splat(side)), CornerRadius::ZERO, fade(color));
            }
        }
        AccountKind::Offline => {
            painter.rect_filled(rect, radius(R_SM), fade(BG_5));
            crate::icons::paint(painter, rect.shrink(rect.width() * 0.2), crate::icons::Icon::User, fade(TEXT_1));
        }
        kind => {
            let path = match kind {
                AccountKind::ElyBy => "brand/accounts/elyby.png",
                AccountKind::TLauncher => "brand/accounts/tlauncher.png",
                _ => "brand/accounts/horizon.png",
            };
            match app.textures.bundled(path) {
                Some(texture) => {
                    egui::Image::new((texture.id(), rect.size()))
                        .tint(fade(Color32::WHITE))
                        .corner_radius(radius(R_SM))
                        .paint_at(ui, rect);
                }
                None => {
                    painter.rect_filled(rect, radius(R_SM), fade(account_color(kind)));
                }
            }
        }
    }
}

/// The outside of the worn cape, built once per cape (keyed by its bytes,
/// so a new cape shows the next frame).
pub fn cape_texture(app: &mut App) -> Option<TextureHandle> {
    use std::hash::{Hash as _, Hasher as _};
    let cape = app.services.cape.as_ref()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    cape.hash(&mut hasher);
    let key = format!("cape:{:016x}", hasher.finish());
    if let Some(t) = app.textures.get(&key) {
        return Some(t);
    }
    let image = crate::textures::cape_outer(cape)?;
    let ctx = app.ctx.clone();
    Some(app.textures.put(&ctx, &key, image, true))
}

/// Builds (once) and returns one of the skin views.
pub fn skin_texture(app: &mut App, key: &str) -> Option<TextureHandle> {
    if let Some(t) = app.textures.get(key) {
        return Some(t);
    }
    let skin = app.services.skin.clone()?;
    let views = crate::textures::skin_views(&skin.bytes, skin.model == "slim")?;
    let ctx = app.ctx.clone();
    let _ = app.textures.put(&ctx, "skin:face", views.face, true);
    let _ = app.textures.put(&ctx, "skin:front", views.front, true);
    let _ = app.textures.put(&ctx, "skin:back", views.back, true);
    app.textures.get(key)
}

/// "26.3 · Fabric · 4 mods"
pub fn instance_line(app: &App, instance: &Instance) -> String {
    let mods = app.instance_ui.scans.get(&(instance.id, rus_core::content::Kind::Mods)).map(|v| v.len()).unwrap_or(0);
    if instance.loader.runs_java_mods() {
        format!(
            "{} · {} · {mods} mod{}",
            instance.game_version,
            instance.loader.label(),
            if mods == 1 { "" } else { "s" }
        )
    } else {
        format!("{} · {}", instance.game_version, instance.loader.label())
    }
}

/// A page's scroll area: the whole page body scrolls, with gutters.
pub fn page_scroll(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::NONE
            .inner_margin(egui::Margin { left: PAGE_PAD as i8, right: PAGE_PAD as i8, top: 32, bottom: 40 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
    });
}
