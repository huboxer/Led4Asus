//! Colours, fonts and shared motion.

use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, vec2};

pub const BACKGROUND: Color32 = Color32::from_rgb(13, 15, 25);
pub const INK: Color32 = Color32::from_rgb(255, 250, 243);
pub const SUBTLE: Color32 = Color32::from_rgb(164, 173, 195);
/// The accent when the lights have no colour of their own
pub const GOLD: Color32 = Color32::from_rgb(255, 224, 173);
pub const GOOD: Color32 = Color32::from_rgb(140, 220, 170);
pub const BAD: Color32 = Color32::from_rgb(255, 146, 130);

pub fn card() -> Color32 {
    white(12)
}

pub fn edge() -> Color32 {
    white(26)
}

pub fn white(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(228, 242, 255, alpha)
}

pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn fade(color: Color32, amount: f32) -> Color32 {
    color.gamma_multiply(amount.clamp(0.0, 1.0))
}

pub fn blend(a: Color32, b: Color32, amount: f32) -> Color32 {
    a.lerp_to_gamma(b, amount.clamp(0.0, 1.0))
}

/// Overshoots a little before it settles, like something springy.
pub fn spring(t: f32) -> f32 {
    let back = 2.2;
    let t = t - 1.0;
    1.0 + (back + 1.0) * t.powi(3) + back * t.powi(2)
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, data: &'static [u8], family: FontFamily| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(data)));
        // The built-in fonts stay behind it for characters it lacks.
        let mut order = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        order.insert(0, name.into());
        fonts.families.insert(family, order);
    };
    add(
        "Newsreader",
        include_bytes!("../../../assets/fonts/Newsreader.ttf"),
        FontFamily::Name("title".into()),
    );
    add(
        "DM Sans",
        include_bytes!("../../../assets/fonts/DMSans.ttf"),
        FontFamily::Proportional,
    );
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        for font in style.text_styles.values_mut() {
            font.size = 14.0;
        }
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.window_fill = Color32::from_rgb(20, 25, 36);
        style.visuals.window_stroke = Stroke::new(1.0, edge());
        style.visuals.override_text_color = Some(INK);
        style.visuals.selection.stroke = Stroke::new(1.5, GOLD);
    });
}

pub const PAGE_MARGIN: f32 = 18.0;
