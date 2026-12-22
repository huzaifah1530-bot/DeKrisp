//! Colours, fonts and egui style.
//!
//! The layout numbers (sizes, radii, gaps) and the greys were measured from the Cloudflare One Client
//! on screen at 100% scaling; the accent is Discord's blurple. Font is Inter (SIL Open Font License,
//! see assets/fonts/Inter-LICENSE.txt), embedded so the app looks the same on every PC.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, vec2,
};

pub const BLURPLE: Color32 = Color32::from_rgb(0x58, 0x65, 0xF2);
pub const BLURPLE_HOVER: Color32 = Color32::from_rgb(0x47, 0x52, 0xC4);
pub const BLURPLE_LIGHT: Color32 = Color32::from_rgb(0x9B, 0xA3, 0xFA);

// Sampled from the Cloudflare One Client.
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(0x03, 0x03, 0x03);
pub const BG_MAIN: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x0F);
pub const NAV_SELECTED: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
pub const DIVIDER: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF5);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC1);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xA1);
pub const CHEVRON: Color32 = Color32::from_rgb(0x8F, 0x8F, 0x8F);

// Discord's surface steps, for popups and hover states.
pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x12, 0x13);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x18, 0x18, 0x1A);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x20);
pub const NAV_HOVER: Color32 = Color32::from_rgb(0x18, 0x18, 0x1A);

pub const RED: Color32 = Color32::from_rgb(0xF2, 0x3F, 0x43);
pub const TOGGLE_OFF: Color32 = Color32::from_rgb(0x59, 0x5A, 0x63);
pub const RING_IDLE: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
pub const MIC_IDLE: Color32 = Color32::from_rgb(0x6A, 0x6A, 0x6A);

// ---- measured layout (logical px) ----
pub const SIDEBAR_W: f32 = 160.0;
pub const SIDEBAR_COLLAPSED_W: f32 = 56.0;
pub const NAV_PAD: f32 = 8.0;
pub const NAV_ITEM_H: f32 = 40.0;
pub const NAV_GAP: f32 = 4.0;
pub const NAV_RADIUS: u8 = 8;
pub const CONTROL_RADIUS: u8 = 8;
pub const FIELD_RADIUS: u8 = 6;
pub const FIELD_H: f32 = 36.0;
pub const FIELD_W: f32 = 280.0;
pub const BUTTON_H: f32 = 40.0;
pub const WINDOW_W: f32 = 734.0;
pub const WINDOW_H: f32 = 711.0;

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Linear blend between two colours.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let faces: [(&str, &[u8]); 4] = [
        ("inter-regular", include_bytes!("../../assets/fonts/Inter-Regular.ttf")),
        ("inter-medium", include_bytes!("../../assets/fonts/Inter-Medium.ttf")),
        ("inter-semibold", include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")),
        ("inter-bold", include_bytes!("../../assets/fonts/Inter-Bold.ttf")),
    ];
    for (name, bytes) in faces {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, with("inter-regular"));
    fonts.families.insert(FontFamily::Name("medium".into()), with("inter-medium"));
    fonts.families.insert(FontFamily::Name("semibold".into()), with("inter-semibold"));
    fonts.families.insert(FontFamily::Name("bold".into()), with("inter-bold"));
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(TextStyle::Body, regular(14.0));
        s.text_styles.insert(TextStyle::Button, medium(14.0));
        s.text_styles.insert(TextStyle::Small, regular(12.0));
        s.text_styles.insert(TextStyle::Heading, semibold(30.0));
        s.interaction.selectable_labels = false;

        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = FIELD_H;
        s.spacing.menu_margin = Margin::same(4);
        s.spacing.slider_rail_height = 6.0;

        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = BG_MAIN;
        v.window_fill = SURFACE_RAISED;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.extreme_bg_color = SURFACE;
        v.faint_bg_color = SURFACE;
        v.window_corner_radius = CornerRadius::same(FIELD_RADIUS);
        v.menu_corner_radius = CornerRadius::same(FIELD_RADIUS);
        v.selection.bg_fill = BLURPLE;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.slider_trailing_fill = true;
        v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) };
        let w = &mut v.widgets;
        for (wv, fill) in [
            (&mut w.inactive, BG_MAIN),
            (&mut w.hovered, SURFACE_HOVER),
            (&mut w.active, SURFACE_HOVER),
            (&mut w.open, SURFACE_HOVER),
        ] {
            wv.bg_fill = fill;
            wv.weak_bg_fill = fill;
            wv.bg_stroke = Stroke::new(1.0, BORDER);
            wv.corner_radius = CornerRadius::same(FIELD_RADIUS);
            wv.fg_stroke = Stroke::new(1.5, TEXT);
            wv.expansion = 0.0;
        }
        w.noninteractive.bg_fill = BG_MAIN;
        w.noninteractive.weak_bg_fill = BG_MAIN;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_MUTED);
        w.noninteractive.corner_radius = CornerRadius::same(FIELD_RADIUS);
    });
}
