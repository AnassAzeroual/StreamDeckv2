//! Clients page: connected devices and paired tokens.

use std::time::Duration;

use egui::{Align, Layout, RichText, Stroke};
use streamdeck_server::{
    data::PairedClient,
    presence::ConnectedClient,
};

use crate::{
    app::ServerApp,
    state::ConfirmAction,
    theme,
    widgets::{
        card, fmt_duration, fmt_timestamp, now_ms, page_title, pill, platform_label,
        platform_pill, short_id,
    },
};

impl ServerApp {
    pub(crate) fn clients_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Clients",
            "Devices currently connected to this server, with platform and app version.",
        );
        let (clients, paired, entries) = match self.server.as_ref() {
            Some(server) => (
                server.presence.snapshot(),
                server.paired.snapshot(),
                server.access.snapshot(),
            ),
            None => return,
        };
        if clients.is_empty() {
            empty_clients_card(ui);
        }
        for client in &clients {
            let access_label = entries
                .iter()
                .find(|entry| entry.paired_client_id == Some(client.client_id))
                .map(|entry| entry.label.clone());
            if let Some(action) = connected_client_card(ui, client, access_label.as_deref()) {
                self.access.confirm = Some(action);
            }
        }
        ui.add_space(10.0);
        paired_devices_header(ui);
        ui.add_space(4.0);
        if paired.is_empty() {
            card(ui, |ui| {
                ui.label(RichText::new("No paired tokens yet.").color(theme::MUTED));
            });
        }
        for record in &paired {
            let connected = clients
                .iter()
                .find(|client| client.client_id == record.client_id);
            let label = connected.map_or_else(
                || record.name.to_string(),
                |client| client.name.clone(),
            );
            if let Some(action) = paired_client_card(ui, record, connected.is_some(), &label) {
                self.access.confirm = Some(action);
            }
        }
    }
}

fn empty_clients_card(ui: &mut egui::Ui) {
    card(ui, |ui| {
        ui.label(
            RichText::new("No clients connected")
                .size(17.0)
                .strong()
                .color(theme::TEXT),
        );
        ui.label(RichText::new("Open StreamDeck on Windows or Android. Paired devices reconnect automatically using their stored token.").color(theme::MUTED));
    });
}

fn revoke_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_owned()).color(theme::RED))
        .fill(theme::RED_SOFT)
        .stroke(Stroke::new(1.0, theme::RED))
        .corner_radius(8)
}

fn connected_client_card(
    ui: &mut egui::Ui,
    client: &ConnectedClient,
    access_label: Option<&str>,
) -> Option<ConfirmAction> {
    let mut action = None;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            platform_pill(ui, &client.platform);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(&client.name)
                        .size(16.5)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(
                    RichText::new(format!(
                        "{} · app {} · protocol {} · {}",
                        platform_label(&client.platform),
                        client.app_version,
                        client.protocol_version,
                        client.peer
                    ))
                    .size(12.0)
                    .color(theme::MUTED),
                );
                let mut detail = format!(
                    "Connected {}  ·  client {}",
                    fmt_duration(Duration::from_millis(
                        now_ms().saturating_sub(client.connected_at.as_u64())
                    )),
                    short_id(&client.client_id)
                );
                if let Some(label) = access_label {
                    detail.push_str("  ·  access “");
                    detail.push_str(label);
                    detail.push('”');
                }
                ui.label(RichText::new(detail).size(11.5).color(theme::FAINT));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(revoke_button("Revoke & disconnect")).clicked() {
                    action = Some(ConfirmAction::RevokeClient {
                        id: client.client_id,
                        name: client.name.clone(),
                    });
                }
                pill(ui, "Connected", theme::GREEN, theme::GREEN_SOFT);
            });
        });
    });
    action
}

fn paired_devices_header(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Paired devices")
            .strong()
            .size(16.0)
            .color(theme::TEXT),
    );
    ui.label(RichText::new("Tokens stored on the PC. Revoking removes the token and unlinks its access entry (if any).").size(12.0).color(theme::MUTED));
}

fn paired_client_card(
    ui: &mut egui::Ui,
    record: &PairedClient,
    connected: bool,
    label: &str,
) -> Option<ConfirmAction> {
    let mut action = None;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(label)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(
                    RichText::new(format!(
                        "{}  ·  paired {}  ·  {}",
                        short_id(&record.client_id),
                        fmt_timestamp(record.paired_at_ms.as_u64()),
                        if connected {
                            "connected now"
                        } else {
                            "offline"
                        }
                    ))
                    .size(11.5)
                    .color(theme::MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(revoke_button("Revoke pairing")).clicked() {
                    action = Some(ConfirmAction::RevokeClient {
                        id: record.client_id,
                        name: label.to_owned(),
                    });
                }
                if connected {
                    pill(ui, "Connected", theme::GREEN, theme::GREEN_SOFT);
                } else {
                    pill(ui, "Offline", theme::MUTED, theme::soft(theme::MUTED));
                }
            });
        });
    });
    action
}
