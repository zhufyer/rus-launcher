//! Design tokens of the "Rus Forge" look: neutral warm charcoal surfaces,
//! cream text, one rust-red accent (PLAY, primary buttons, the active nav,
//! selection, focus, progress), green only for small status dots, modest
//! 4–8 px rounding and a cut corner on PLAY and the hero card. The whole
//! token set is kept even where a screen does not use a step yet.
#![allow(dead_code)]

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Vec2};

/* ---- surfaces: neutral warm charcoal ("Rus Forge") ---- */
pub const BG_0: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
pub const BG_1: Color32 = Color32::from_rgb(0x17, 0x19, 0x1d);
pub const BG_2: Color32 = Color32::from_rgb(0x1e, 0x20, 0x25);
pub const BG_3: Color32 = Color32::from_rgb(0x26, 0x29, 0x2f);
pub const BG_4: Color32 = Color32::from_rgb(0x2e, 0x31, 0x38);
pub const BG_5: Color32 = Color32::from_rgb(0x38, 0x3b, 0x43);
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(13, 14, 16, 184);
pub const GLASS_STRONG: Color32 = Color32::from_rgba_premultiplied(15, 16, 19, 219);
pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(5, 5, 6, 168);

/* ---- lines: 1 px, opaque ---- */
pub const LINE_1: Color32 = Color32::from_rgb(0x25, 0x27, 0x2c);
pub const LINE_2: Color32 = Color32::from_rgb(0x2e, 0x31, 0x38);
pub const LINE_3: Color32 = Color32::from_rgb(0x3b, 0x3f, 0x47);
/// The focus ring: the accent at 65 %.
pub const LINE_FOCUS: Color32 = Color32::from_rgba_premultiplied(130, 44, 31, 166);

/* ---- text: cream on charcoal ---- */
pub const TEXT_1: Color32 = Color32::from_rgb(0xef, 0xe6, 0xd2);
pub const TEXT_2: Color32 = Color32::from_rgb(0xa9, 0xa3, 0x9a);
pub const TEXT_3: Color32 = Color32::from_rgb(0x80, 0x7b, 0x73);
pub const TEXT_4: Color32 = Color32::from_rgb(0x5a, 0x56, 0x50);
/// Text on the accent (PLAY, primary buttons).
pub const ON_ACCENT: Color32 = Color32::from_rgb(0xfb, 0xf3, 0xe6);

/* ---- the one accent: rust red ---- */
pub const ACCENT: Color32 = Color32::from_rgb(0xc8, 0x43, 0x2f);
pub const ACCENT_HI: Color32 = Color32::from_rgb(0xd9, 0x54, 0x3f);
pub const ACCENT_LO: Color32 = Color32::from_rgb(0xa9, 0x37, 0x26);
pub const ACCENT_DEEP: Color32 = Color32::from_rgb(0x5e, 0x21, 0x17);
pub const ACCENT_TINT: Color32 = Color32::from_rgba_premultiplied(24, 8, 6, 31);
pub const ACCENT_TINT_2: Color32 = Color32::from_rgba_premultiplied(40, 13, 9, 51);
/// No glows in this design; kept so older call sites draw nothing.
pub const ACCENT_GLOW: Color32 = Color32::TRANSPARENT;
/// Flat: the accent has no gradient.
pub const GRAD_TOP: Color32 = ACCENT;
pub const GRAD_MID: Color32 = ACCENT;
pub const GRAD_BOTTOM: Color32 = ACCENT;

/* ---- semantic ---- */
/// Green is only for small status dots ("Ready to play", online).
pub const SUCCESS: Color32 = Color32::from_rgb(0x16, 0xc4, 0x5f);
pub const SUCCESS_TINT: Color32 = Color32::from_rgba_premultiplied(3, 24, 12, 31);
pub const WARNING: Color32 = Color32::from_rgb(0xe2, 0xa6, 0x4b);
pub const WARNING_TINT: Color32 = Color32::from_rgba_premultiplied(28, 21, 9, 31);
pub const DANGER: Color32 = Color32::from_rgb(0xe0, 0x5a, 0x4f);
pub const DANGER_HI: Color32 = Color32::from_rgb(0xea, 0x6c, 0x61);
pub const DANGER_TINT: Color32 = Color32::from_rgba_premultiplied(28, 11, 10, 31);
pub const INFO: Color32 = Color32::from_rgb(0x8f, 0xa6, 0xbf);
pub const INFO_TINT: Color32 = Color32::from_rgba_premultiplied(18, 21, 24, 31);

/* ---- identity (small marks only) ---- */
pub const MODRINTH: Color32 = Color32::from_rgb(0x5a, 0xa8, 0x78);
pub const HORIZON: Color32 = Color32::from_rgb(0x8c, 0x96, 0xd8);
pub const ELYBY: Color32 = Color32::from_rgb(0x5c, 0xa8, 0x90);
pub const TLAUNCHER: Color32 = Color32::from_rgb(0x6f, 0xa0, 0xd8);
pub const MICROSOFT: Color32 = Color32::from_rgb(0x4a, 0x9c, 0xd6);

/// The badge colour of an account kind.
pub fn account_color(kind: rus_core::accounts::AccountKind) -> Color32 {
    match kind {
        rus_core::accounts::AccountKind::Offline => TEXT_3,
        rus_core::accounts::AccountKind::ElyBy => ELYBY,
        rus_core::accounts::AccountKind::TLauncher => TLAUNCHER,
        rus_core::accounts::AccountKind::Microsoft => MICROSOFT,
        rus_core::accounts::AccountKind::Horizon => HORIZON,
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
pub const R_XS: u8 = 3;
pub const R_SM: u8 = 4;
pub const R_MD: u8 = 6;
pub const R_LG: u8 = 6;
pub const R_XL: u8 = 8;
/// The cut corner of the PLAY button and the hero card.
pub const CHAMFER: f32 = 10.0;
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
        Loader::Vanilla => Color32::from_rgb(0x8a, 0xa8, 0x72),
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

/// Barlow Condensed, upper case: page titles, the nav and PLAY only.
pub fn condensed(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("condensed".into()))
}

pub fn display() -> FontId {
    semibold(60.0)
}
/// Page titles ("SETTINGS", "LIBRARY"): condensed, written in upper case.
pub fn h1() -> FontId {
    condensed(40.0)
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
/// Barlow Condensed SemiBold, SIL Open Font License (assets/fonts/OFL-BarlowCondensed.txt).
const FONT_CONDENSED: &[u8] = include_bytes!("../assets/fonts/BarlowCondensed-SemiBold.ttf");

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(FONT_REGULAR)));
    fonts.font_data.insert("inter-md".into(), Arc::new(FontData::from_static(FONT_MEDIUM)));
    fonts.font_data.insert("inter-sb".into(), Arc::new(FontData::from_static(FONT_SEMIBOLD)));
    fonts.font_data.insert("condensed".into(), Arc::new(FontData::from_static(FONT_CONDENSED)));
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
    fonts.families.insert(FontFamily::Name("condensed".into()), chain("condensed"));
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
        v.text_cursor.stroke = Stroke::new(1.5_f32, ACCENT_HI);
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
