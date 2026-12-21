//! Dark "control center" palette matching the StreamDeck client.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(6, 14, 25);
pub const SIDEBAR: Color32 = Color32::from_rgb(8, 19, 33);
pub const HEADER: Color32 = Color32::from_rgb(8, 18, 32);
pub const CARD: Color32 = Color32::from_rgb(12, 24, 41);
pub const CARD_HOVER: Color32 = Color32::from_rgb(17, 33, 55);
pub const INPUT: Color32 = Color32::from_rgb(8, 19, 34);
pub const BORDER: Color32 = Color32::from_rgb(28, 48, 74);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(21, 37, 58);
pub const TEXT: Color32 = Color32::from_rgb(232, 242, 255);
pub const MUTED: Color32 = Color32::from_rgb(137, 160, 188);
pub const FAINT: Color32 = Color32::from_rgb(84, 107, 134);
pub const CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const CYAN_SOFT: Color32 = Color32::from_rgb(17, 62, 86);
pub const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const GREEN_SOFT: Color32 = Color32::from_rgb(10, 52, 44);
pub const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const AMBER_SOFT: Color32 = Color32::from_rgb(62, 46, 13);
pub const RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const RED_SOFT: Color32 = Color32::from_rgb(69, 24, 29);
pub const PURPLE: Color32 = Color32::from_rgb(167, 139, 250);
pub const PURPLE_SOFT: Color32 = Color32::from_rgb(43, 33, 75);

/// Install the visual style on the egui context.
pub fn configure(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.visuals = egui::Visuals::dark();
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = CARD;
        style.visuals.window_stroke = Stroke::new(1.0, BORDER);
        style.visuals.window_corner_radius = CornerRadius::same(14);
        style.visuals.extreme_bg_color = INPUT;
        style.visuals.faint_bg_color = Color32::from_rgb(9, 20, 36);
        style.visuals.selection.bg_fill = CYAN_SOFT;
        style.visuals.selection.stroke = Stroke::new(1.0, CYAN);
        style.visuals.hyperlink_color = CYAN;
        style.visuals.widgets.noninteractive.bg_fill = CARD;
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
        style.visuals.widgets.inactive.bg_fill = CARD;
        style.visuals.widgets.inactive.weak_bg_fill = CARD;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        style.visuals.widgets.hovered.bg_fill = CARD_HOVER;
        style.visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, CYAN);
        style.visuals.widgets.active.bg_fill = CYAN_SOFT;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, CYAN);
        style.visuals.widgets.open.bg_fill = CARD_HOVER;
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.window_margin = 16.0.into();
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(23.0, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        );
    });
}

/// Fill/stroke for a rounded card.
#[must_use]
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER_SOFT))
        .corner_radius(14)
        .inner_margin(16)
}

/// Convert a color to a soft translucent fill for badges.
#[must_use]
pub fn soft(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36)
}
