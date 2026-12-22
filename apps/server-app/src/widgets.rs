//! Shared egui widgets and formatting helpers for the server control center.

use std::path::Path;
use std::time::Duration;

use chrono::TimeZone as _;
use egui::{Color32, CornerRadius, RichText, Sense, Stroke, Vec2};
use streamdeck_protocol::{ClientId, ServerId};
use streamdeck_server::{access::ExpectedPlatform, logging::UiLogEntry};

use crate::theme;

/// Deep-link payload rendered as the pairing QR code. The Android client only
/// accepts this v1 format for the server that is currently selected; it still
/// goes through the normal PIN + PC approval flow.
#[must_use]
pub(crate) fn pairing_qr_payload(server_id: &ServerId, pin: &str) -> String {
    format!("streamdeck://pair?v=1&server={server_id}&pin={pin}")
}

/// Draw a scannable QR code for the current rotating legacy PIN at `size`
/// points (including a four-module white quiet zone). Uses a high error
/// correction level so a phone camera can read the code from a screen at an
/// angle. The dark modules are painted directly, so no texture or image cache
/// is required on Windows, macOS or Linux.
///
/// # Errors
///
/// Returns a short message when the payload cannot be encoded or is empty.
pub(crate) fn pairing_qr(ui: &mut egui::Ui, payload: &str, size: f32) -> Result<(), String> {
    use qrcode::{Color, EcLevel, QrCode};

    if payload.is_empty() || size <= 0.0 {
        return Err("empty pairing QR payload".to_owned());
    }
    let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M)
        .map_err(|error| format!("could not encode pairing QR: {error}"))?;
    let quiet = 4u32;
    let modules = code.width() as u32;
    let colors = code.to_colors();
    let total = modules + quiet * 2;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), Color32::WHITE);
    let module_size = (size - 8.0) / total as f32;
    let offset = rect.center() - Vec2::splat(((total as f32) * module_size) / 2.0);
    for y in 0..modules {
        for x in 0..modules {
            if colors[(y * modules + x) as usize] == Color::Dark {
                let min = offset
                    + Vec2::new(
                        (x + quiet) as f32 * module_size,
                        (y + quiet) as f32 * module_size,
                    );
                let module_rect = egui::Rect::from_min_size(min, Vec2::splat(module_size + 0.15));
                painter.rect_filled(module_rect, 0.0, Color32::from_rgb(4, 8, 14));
            }
        }
    }
    Ok(())
}

pub(crate) fn path_row(ui: &mut egui::Ui, label: &str, path: &Path, folder: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(theme::MUTED));
        ui.label(
            RichText::new(path.display().to_string())
                .monospace()
                .size(11.5)
                .color(theme::TEXT),
        );
        if ui.button("Open").clicked() {
            if folder {
                open_folder(path);
            } else if let Some(parent) = path.parent() {
                open_folder(parent);
            }
        }
    });
}

pub(crate) fn open_folder(path: &Path) {
    if !path.exists() {
        return;
    }
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    if let Err(error) = command.arg(path).spawn() {
        tracing::warn!(%error, path = %path.display(), "could not open folder in file manager");
    }
}

pub(crate) fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(30))
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(fg));
        });
}

pub(crate) fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(25.0).strong().color(theme::TEXT));
    ui.label(RichText::new(subtitle).size(13.0).color(theme::MUTED));
    ui.add_space(10.0);
}

pub(crate) fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui);
    });
    ui.add_space(8.0);
}

pub(crate) fn stat_card(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
        .corner_radius(13)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_min_width(165.0);
            ui.label(
                RichText::new(label.to_uppercase())
                    .size(10.5)
                    .strong()
                    .color(theme::FAINT),
            );
            ui.label(RichText::new(value).size(25.0).strong().color(accent));
        });
}

pub(crate) fn platform_pill(ui: &mut egui::Ui, platform: &str) {
    let (color, bg) = match platform {
        "android" | "ios" => (theme::GREEN, theme::GREEN_SOFT),
        "windows" => (theme::CYAN, theme::CYAN_SOFT),
        "macos" => (theme::PURPLE, theme::PURPLE_SOFT),
        "linux" => (theme::AMBER, theme::AMBER_SOFT),
        _ => (theme::MUTED, theme::soft(theme::MUTED)),
    };
    pill(
        ui,
        platform_label(platform).to_uppercase().as_str(),
        color,
        bg,
    );
}

pub(crate) fn log_line(ui: &mut egui::Ui, entry: &UiLogEntry) {
    let color = match entry.level.as_str() {
        "error" => theme::RED,
        "warn" => theme::AMBER,
        "info" => theme::CYAN,
        _ => theme::MUTED,
    };
    let response = ui
        .horizontal(|ui| {
            ui.label(
                RichText::new(fmt_time(entry.timestamp_ms))
                    .size(11.0)
                    .monospace()
                    .color(theme::FAINT),
            );
            ui.label(
                RichText::new(entry.level.to_uppercase())
                    .size(10.5)
                    .strong()
                    .color(color),
            );
            ui.add(
                egui::Label::new(RichText::new(&entry.message).size(12.0).color(theme::TEXT))
                    .truncate(),
            );
        })
        .response;
    response.on_hover_text(format!(
        "{}\n{}: {}",
        fmt_timestamp(entry.timestamp_ms),
        entry.target,
        entry.message
    ));
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

pub(crate) fn policy_row(
    ui: &mut egui::Ui,
    label: &str,
    pinned: bool,
    slot_count: usize,
    enabled_count: usize,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong().color(theme::TEXT).size(14.5));
        if pinned {
            pill(ui, "Device PIN required", theme::CYAN, theme::CYAN_SOFT);
            if enabled_count == 0 {
                ui.label(
                    RichText::new("matching entry is disabled — pairing for this type is blocked")
                        .size(12.0)
                        .color(theme::AMBER),
                );
            } else {
                ui.label(
                    RichText::new(format!(
                        "{} PIN entr{} · disabled entries still block fallback to legacy",
                        slot_count,
                        if slot_count == 1 { "y" } else { "ies" }
                    ))
                    .size(12.0)
                    .color(theme::MUTED),
                );
            }
        } else {
            pill(ui, "Legacy pairing", theme::AMBER, theme::AMBER_SOFT);
            ui.label(
                RichText::new("uses the legacy server PIN / no-PIN setting")
                    .size(12.0)
                    .color(theme::MUTED),
            );
        }
    });
}

pub(crate) fn platform_label(platform: &str) -> &'static str {
    match platform {
        "android" => "Android",
        "ios" => "iOS",
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        _ => "Other",
    }
}

pub(crate) fn client_platform_from_label(
    label: &str,
) -> Option<streamdeck_protocol::ClientPlatform> {
    match label.to_ascii_lowercase().as_str() {
        "android" => Some(streamdeck_protocol::ClientPlatform::Android),
        "ios" => Some(streamdeck_protocol::ClientPlatform::Ios),
        "windows" => Some(streamdeck_protocol::ClientPlatform::Windows),
        "macos" => Some(streamdeck_protocol::ClientPlatform::Macos),
        "linux" => Some(streamdeck_protocol::ClientPlatform::Linux),
        "other" => Some(streamdeck_protocol::ClientPlatform::Other),
        _ => None,
    }
}

pub(crate) fn scopes_overlap(left: ExpectedPlatform, right: ExpectedPlatform) -> bool {
    left == ExpectedPlatform::Any || right == ExpectedPlatform::Any || left == right
}

pub(crate) fn short_id(id: &ClientId) -> String {
    let text = id.to_string();
    text.chars().take(8).collect::<String>()
}

pub(crate) fn short_text(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_owned()
    } else {
        format!(
            "{}…",
            value
                .chars()
                .take(max.saturating_sub(1))
                .collect::<String>()
        )
    }
}

pub(crate) fn fmt_time(timestamp_ms: u64) -> String {
    chrono::Local
        .timestamp_millis_opt(i64::try_from(timestamp_ms).unwrap_or(i64::MAX))
        .single()
        .map_or_else(
            || "--:--:--".to_owned(),
            |time| time.format("%H:%M:%S").to_string(),
        )
}

pub(crate) fn fmt_timestamp(timestamp_ms: u64) -> String {
    chrono::Local
        .timestamp_millis_opt(i64::try_from(timestamp_ms).unwrap_or(i64::MAX))
        .single()
        .map_or_else(
            || "unknown time".to_owned(),
            |time| time.format("%d %b %Y, %H:%M:%S").to_string(),
        )
}

pub(crate) fn fmt_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    if total < 60 {
        format!("{total}s")
    } else if total < 3600 {
        format!("{}m {:02}s", total / 60, total % 60)
    } else {
        format!("{}h {:02}m", total / 3600, (total % 3600) / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_formatting_for_ui() {
        assert_eq!(fmt_duration(Duration::from_secs(42)), "42s");
        assert_eq!(fmt_duration(Duration::from_secs(125)), "2m 05s");
        assert_eq!(fmt_duration(Duration::from_mins(62)), "1h 02m");
    }
}
