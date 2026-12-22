//! Compatibility page: server/protocol matrix and connected-client versions.

use egui::{RichText, Stroke};
use streamdeck_server::presence::ConnectedClient;

use crate::{
    app::ServerApp,
    theme,
    widgets::{card, page_title, pill, platform_pill},
};

/// Minimum client app version compatible with protocol v6 in this release.
const MIN_CLIENT_VERSION: &str = "0.3.0";

impl ServerApp {
    pub(crate) fn compatibility_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Compatibility",
            "Server, protocol and client version matrix — clients must speak the same protocol version.",
        );
        let clients = self
            .server
            .as_ref()
            .map(|s| s.presence.snapshot())
            .unwrap_or_default();
        server_compat_card(ui);
        platform_matrix(ui);
        ui.add_space(8.0);
        connected_clients_compat(ui, &clients);
    }
}

fn server_compat_card(ui: &mut egui::Ui) {
    card(ui, |ui| {
        ui.label(
            RichText::new("This server")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        ui.label(
            RichText::new(format!(
                "StreamDeck Server app {} · protocol v{}",
                env!("CARGO_PKG_VERSION"),
                streamdeck_protocol::PROTOCOL_VERSION
            ))
            .color(theme::TEXT),
        );
        ui.label(RichText::new(format!("Minimum compatible client app version: {MIN_CLIENT_VERSION} (protocol v{}). A different protocol version is rejected at Hello.", streamdeck_protocol::PROTOCOL_VERSION)).color(theme::MUTED));
    });
}

fn platform_matrix(ui: &mut egui::Ui) {
    let rows = [
        (
            "Windows Server",
            "Supported · verified",
            theme::GREEN,
            theme::GREEN_SOFT,
        ),
        (
            "Windows Client",
            "Supported · verified",
            theme::GREEN,
            theme::GREEN_SOFT,
        ),
        (
            "Android",
            "Supported · verified",
            theme::GREEN,
            theme::GREEN_SOFT,
        ),
        (
            "macOS",
            "Build only · validation parked",
            theme::AMBER,
            theme::AMBER_SOFT,
        ),
        (
            "Linux",
            "Parked · no prebuilt artifact",
            theme::MUTED,
            theme::soft(theme::MUTED),
        ),
    ];
    egui::Grid::new("compatibility_platforms")
        .num_columns(3)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            for (index, (name, status, fg, bg)) in rows.into_iter().enumerate() {
                egui::Frame::new()
                    .fill(theme::CARD)
                    .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_min_width(224.0);
                        ui.set_max_width(224.0);
                        ui.label(RichText::new(name).strong().color(theme::TEXT));
                        pill(ui, status, fg, bg);
                    });
                if index % 3 == 2 {
                    ui.end_row();
                }
            }
            ui.end_row();
        });
}

fn connected_clients_compat(ui: &mut egui::Ui, clients: &[ConnectedClient]) {
    card(ui, |ui| {
        ui.label(
            RichText::new("Connected clients")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        if clients.is_empty() {
            ui.label(RichText::new("No clients connected to check right now.").color(theme::MUTED));
        }
        for client in clients {
            ui.horizontal(|ui| {
                platform_pill(ui, &client.platform);
                ui.label(
                    RichText::new(format!("{} · app {}", client.name, client.app_version))
                        .color(theme::TEXT),
                );
                ui.label(
                    RichText::new(format!("protocol v{}", client.protocol_version))
                        .color(theme::MUTED),
                );
                if client.protocol_version == streamdeck_protocol::PROTOCOL_VERSION
                    && streamdeck_update::at_least(&client.app_version, MIN_CLIENT_VERSION)
                {
                    pill(ui, "Compatible", theme::GREEN, theme::GREEN_SOFT);
                } else {
                    pill(ui, "Update needed", theme::RED, theme::RED_SOFT);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_compatibility_checks() {
        assert!(streamdeck_update::at_least("0.3.0", MIN_CLIENT_VERSION));
        assert!(streamdeck_update::at_least("0.4.0", MIN_CLIENT_VERSION));
        assert!(streamdeck_update::at_least("1.0.0", MIN_CLIENT_VERSION));
        assert!(!streamdeck_update::at_least("0.2.9", MIN_CLIENT_VERSION));
        assert!(!streamdeck_update::at_least(
            "not-a-version",
            MIN_CLIENT_VERSION
        ));
    }
}
