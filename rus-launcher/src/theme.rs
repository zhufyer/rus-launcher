//! Design tokens of the "Obsidian" system (prototype/css/tokens.css), ported
//! one for one, plus the egui style that follows from them. The whole token
//! set is kept even where a screen does not use a step yet.
#![allow(dead_code)]

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Vec2};

/* ---- surfaces ---- */
pub const BG_0: Color32 = Color32::from_rgb(0x06, 0x07, 0x09);
pub const BG_1: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0f);
pub const BG_2: Color32 = Color32::from_rgb(0x11, 0x13, 0x17);
pub const BG_3: Color32 = Color32::from_rgb(0x17, 0x1a, 0x1f);
pub const BG_4: Color32 = Color32::from_rgb(0x1e, 0x21, 0x28);
pub const BG_5: Color32 = Color32::from_rgb(0x27, 0x2b, 0x33);
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(12, 13, 16, 184);
pub const GLASS_STRONG: Color32 = Color32::from_rgba_premultiplied(10, 11, 14, 219);
pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(3, 3, 5, 168);

/* ---- lines (white at 5.5 / 9 / 15 %) ---- */
pub const LINE_1: Color32 = Color32::from_rgba_premultiplied(14, 14, 14, 14);
pub const LINE_2: Color32 = Color32::from_rgba_premultiplied(23, 23, 23, 23);
pub const LINE_3: Color32 = Color32::from_rgba_premultiplied(38, 38, 38, 38);
pub const LINE_FOCUS: Color32 = Color32::from_rgba_premultiplied(166, 46, 55, 166);

/* ---- text ---- */
pub const TEXT_1: Color32 = Color32::from_rgb(0xf4, 0xf5, 0xf7);
pub const TEXT_2: Color32 = Color32::from_rgb(0xb3, 0xb7, 0xc0);
pub const TEXT_3: Color32 = Color32::from_rgb(0x7d, 0x82, 0x8d);
pub const TEXT_4: Color32 = Color32::from_rgb(0x55, 0x5a, 0x64);

/* ---- accent: Rus Red ---- */
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0x46, 0x55);
pub const ACCENT_HI: Color32 = Color32::from_rgb(0xff, 0x61, 0x70);
pub const ACCENT_LO: Color32 = Color32::from_rgb(0xd9, 0x2c, 0x3c);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0x8e, 0x16, 0x21);
pub const ACCENT_TINT: Color32 = Color32::from_rgba_premultiplied(31, 8, 10, 31);
pub const ACCENT_TINT_2: Color32 = Color32::from_rgba_premultiplied(51, 14, 17, 51);
pub const ACCENT_GLOW: Color32 = Color32::from_rgba_premultiplied(115, 32, 38, 115);
pub const GRAD_TOP: Color32 = Color32::from_rgb(0xff, 0x56, 0x64);
pub const GRAD_MID: Color32 = Color32::from_rgb(0xf2, 0x32, 0x3f);
pub const GRAD_BOTTOM: Color32 = Color32::from_rgb(0xd8, 0x26, 0x3a);

/* ---- semantic ---- */
pub const SUCCESS: Color32 = Color32::from_rgb(0x3f, 0xd6, 0x8a);
pub const SUCCESS_TINT: Color32 = Color32::from_rgba_premultiplied(8, 26, 17, 31);
pub const WARNING: Color32 = Color32::from_rgb(0xf6, 0xb4, 0x45);
pub const WARNING_TINT: Color32 = Color32::from_rgba_premultiplied(30, 22, 8, 31);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x5a, 0x5f);
pub const DANGER_TINT: Color32 = Color32::from_rgba_premultiplied(31, 11, 11, 31);
pub const INFO: Color32 = Color32::from_rgb(0x63, 0xa8, 0xff);
pub const INFO_TINT: Color32 = Color32::from_rgba_premultiplied(12, 20, 31, 31);

/* ---- identity ---- */
pub const MODRINTH: Color32 = Color32::from_rgb(0x1b, 0xd9, 0x6a);
pub const HORIZON: Color32 = Color32::from_rgb(0x7c, 0x8c, 0xff);
pub const ELYBY: Color32 = Color32::from_rgb(0x3d, 0xc4, 0x95);
pub const TLAUNCHER: Color32 = Color32::from_rgb(0x4d, 0xa3, 0xff);

/// The badge colour of an account kind.
pub fn account_color(kind: rus_core::accounts::AccountKind) -> Color32 {
    match kind {
        rus_core::accounts::AccountKind::Offline => TEXT_3,
        rus_core::accounts::AccountKind::ElyBy => ELYBY,
        rus_core::accounts::AccountKind::TLauncher => TLAUNCHER,
    }
}

/* ---- spacing (4-pt) ---- */
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 20.0;
pub const S6: f32 = 24.0;
pub const S7: f32 = 32.0;
pub const S8: f32 = 40.0;

/* ---- radius ---- */
pub const R_XS: u8 = 4;
pub const R_SM: u8 = 6;
pub const R_MD: u8 = 10;
pub const R_LG: u8 = 14;
pub const R_XL: u8 = 20;
pub const R_PILL: u8 = 255;

/* ---- layout ---- */
pub const TOPBAR_H: f32 = 56.0;
pub const DOCK_W: f32 = 76.0;
pub const PLAYBAR_H: f32 = 88.0;
pub const PAGE_PAD: f32 = 40.0;
/// Top bar grid: outer padding, the window buttons, icon buttons, gaps.
pub const TOP_PAD: f32 = 10.0;
pub const WIN_BTN: Vec2 = Vec2::new(40.0, 32.0);
pub const WIN_GAP: f32 = 2.0;
pub const ICON_BTN: f32 = 36.0;
pub const ICON_GAP: f32 = 6.0;
pub const TOP_GAP: f32 = 14.0;
pub const SEARCH_MIN_W: f32 = 200.0;
pub const SEARCH_MAX_W: f32 = 320.0;

/* ---- motion (seconds) ---- */
pub const D_FAST: f32 = 0.12;
pub const D_BASE: f32 = 0.20;
pub const D_SLOW: f32 = 0.32;
pub const D_PAGE: f32 = 0.42;

pub fn radius(r: u8) -> CornerRadius {
    CornerRadius::same(r)
}

pub fn line(color: Color32) -> Stroke {
    Stroke::new(1.0_f32, color)
}

/// The loader's identity colour.
pub fn loader_color(loader: rus_core::instance::Loader) -> Color32 {
    use rus_core::instance::Loader;
    match loader {
        Loader::Vanilla => Color32::from_rgb(0x62, 0xc3, 0x6a),
        Loader::Fabric => Color32::from_rgb(0xdb, 0xcf, 0xae),
        Loader::Forge => Color32::from_rgb(0xe0, 0x88, 0x4a),
        Loader::NeoForge => Color32::from_rgb(0xf2, 0x8a, 0x3c),
        Loader::Quilt => Color32::from_rgb(0xa8, 0x79, 0xf2),
        Loader::Horizon => HORIZON,
    }
}

/// `color` at `alpha` (0..1), premultiplied the way egui wants.
pub fn alpha(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(alpha.clamp(0.0, 1.0))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/* ---- type ---- */

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn display() -> FontId {
    semibold(60.0)
}
pub fn h1() -> FontId {
    semibold(36.0)
}
pub fn h2() -> FontId {
    semibold(24.0)
}
pub fn h3() -> FontId {
    semibold(18.0)
}
pub fn title() -> FontId {
    semibold(15.0)
}
pub fn body() -> FontId {
    regular(14.0)
}
pub fn body_m() -> FontId {
    medium(14.0)
}
pub fn small() -> FontId {
    regular(13.0)
}
pub fn caption() -> FontId {
    medium(12.0)
}
pub fn overline() -> FontId {
    semibold(11.0)
}
pub fn button() -> FontId {
    semibold(13.0)
}
pub fn button_lg() -> FontId {
    semibold(17.0)
}

const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(FONT_REGULAR)));
    fonts.font_data.insert("inter-md".into(), Arc::new(FontData::from_static(FONT_MEDIUM)));
    fonts.font_data.insert("inter-sb".into(), Arc::new(FontData::from_static(FONT_SEMIBOLD)));
    // keep egui's own fonts behind Inter for symbols and scripts Inter lacks
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let chain = |first: &str| {
        let mut list = vec![first.to_string()];
        list.extend(fallback.iter().cloned());
        list
    };
    fonts.families.insert(FontFamily::Proportional, chain("inter"));
    fonts.families.insert(FontFamily::Monospace, chain("inter"));
    fonts.families.insert(FontFamily::Name("medium".into()), chain("inter-md"));
    fonts.families.insert(FontFamily::Name("semibold".into()), chain("inter-sb"));
    ctx.set_fonts(fonts);

    ctx.style_mut(|style| {
        style.spacing.item_spacing = Vec2::new(S2, S2);
        style.spacing.button_padding = Vec2::new(S3, S2);
        style.spacing.interact_size = Vec2::new(24.0, 24.0);
        style.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 6.0,
            floating: true,
            floating_width: 2.0,
            floating_allocated_width: 0.0,
            dormant_background_opacity: 0.0,
            dormant_handle_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.1,
            active_handle_opacity: 0.35,
            interact_handle_opacity: 0.6,
            ..egui::style::ScrollStyle::floating()
        };
        style.animation_time = D_BASE;
        style.interaction.tooltip_delay = 0.35;
        style.interaction.selectable_labels = false;
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG_1;
        v.window_fill = BG_3;
        v.extreme_bg_color = BG_2;
        v.faint_bg_color = BG_2;
        v.override_text_color = Some(TEXT_1);
        v.hyperlink_color = ACCENT_HI;
        v.selection.bg_fill = ACCENT_TINT_2;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_corner_radius = radius(R_LG);
        v.menu_corner_radius = radius(R_MD);
        v.window_stroke = line(LINE_2);
        v.popup_shadow =
            egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(150) };
        v.text_cursor.stroke = Stroke::new(1.5_f32, ACCENT);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius(R_SM);
            w.bg_stroke = line(LINE_2);
            w.fg_stroke = Stroke::new(1.0_f32, TEXT_2);
        }
        v.widgets.inactive.bg_fill = BG_3;
        v.widgets.inactive.weak_bg_fill = BG_3;
        v.widgets.hovered.bg_fill = BG_4;
        v.widgets.hovered.weak_bg_fill = BG_4;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_1);
        v.widgets.active.bg_fill = BG_5;
        v.widgets.active.weak_bg_fill = BG_5;
        v.widgets.noninteractive.bg_fill = BG_2;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_2);
        v.widgets.noninteractive.bg_stroke = line(LINE_1);
    });
}

/// Ease-out cubic, the prototype's `--ease-out` close enough for egui.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// A small overshoot, like `--ease-spring`.
pub fn ease_spring(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.4;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_bounds() {
        assert_eq!(ease_out(0.0), 0.0);
        assert!((ease_out(1.0) - 1.0).abs() < 1e-6);
        assert!((ease_spring(1.0) - 1.0).abs() < 1e-6);
        assert!(ease_spring(0.7) > 1.0, "spring overshoots");
    }

    #[test]
    fn mixing() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.0), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.0), Color32::WHITE);
    }
}
