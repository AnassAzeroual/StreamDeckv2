//! Overview page: live server summary, counts, access mode and recent activity.

use egui::{Align, Layout, RichText};
use streamdeck_protocol::ClientPlatform;
use streamdeck_server::logging::UiLogEntry;

use crate::{
    app::ServerApp,
    state::Page,
    theme,
    widgets::{card, fmt_duration, log_line, page_title, short_text, stat_card},
};

struct ServerSummary {
    local_addr: String,
    fingerprint: String,
    server_name: String,
    server_id: String,
    clients: usize,
    access_len: usize,
    profile_count: usize,
    uptime: String,
    phone_pinned: bool,
    pc_pinned: bool,
}

impl ServerApp {
    pub(crate) fn overview_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Control center",
            "Your server at a glance — live status, clients and recent activity.",
        );
        let Some(summary) = self.server_summary() else {
            return;
        };
        server_summary_card(ui, &summary);
        ui.horizontal_wrapped(|ui| {
            stat_card(
                ui,
                "Connected clients",
                &summary.clients.to_string(),
                theme::CYAN,
            );
            stat_card(
                ui,
                "Access entries",
                &summary.access_len.to_string(),
                theme::PURPLE,
            );
            stat_card(
                ui,
                "Profiles",
                &summary.profile_count.to_string(),
                theme::GREEN,
            );
            stat_card(ui, "Server uptime", &summary.uptime, theme::AMBER);
        });
        ui.add_space(4.0);
        if let Some(target) = quick_links(ui) {
            self.page = target;
        }
        ui.add_space(8.0);
        access_mode_card(ui, &summary);
        recent_activity_card(ui, &self.logs.recent_activity(7));
    }

    fn server_summary(&self) -> Option<ServerSummary> {
        let server = self.server.as_ref()?;
        Some(ServerSummary {
            local_addr: server.local_addr.to_string(),
            fingerprint: server.fingerprint.clone(),
            server_name: server.identity.info().name.to_string(),
            server_id: server.server_id.to_string(),
            clients: server.presence.len(),
            access_len: server.access.len(),
            profile_count: server.profiles.state().profiles.len(),
            uptime: fmt_duration(server.started_at.elapsed()),
            phone_pinned: server.access.requires_device_pin(ClientPlatform::Android),
            pc_pinned: server.access.requires_device_pin(ClientPlatform::Windows),
        })
    }
}

fn server_summary_card(ui: &mut egui::Ui, summary: &ServerSummary) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Server is online")
                        .size(19.0)
                        .strong()
                        .color(theme::GREEN),
                );
                ui.label(
                    RichText::new(format!("{} · {}", summary.server_name, summary.local_addr))
                        .color(theme::TEXT)
                        .size(14.0),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!("Server ID {}", summary.server_id))
                        .size(11.5)
                        .color(theme::MUTED),
                );
                ui.label(
                    RichText::new(format!(
                        "TLS fingerprint {}",
                        short_text(&summary.fingerprint, 34)
                    ))
                    .size(11.5)
                    .color(theme::MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                if ui.button("Copy address").clicked() {
                    ui.ctx().copy_text(summary.local_addr.clone());
                }
                if ui.button("Copy fingerprint").clicked() {
                    ui.ctx().copy_text(summary.fingerprint.clone());
                }
            });
        });
    });
}

fn quick_links(ui: &mut egui::Ui) -> Option<Page> {
    let mut target = None;
    ui.horizontal(|ui| {
        if ui.button("Manage access & PINs").clicked() {
            target = Some(Page::Access);
        }
        if ui.button("View clients").clicked() {
            target = Some(Page::Clients);
        }
        if ui.button("Open logs").clicked() {
            target = Some(Page::Logs);
        }
    });
    target
}

fn access_mode_card(ui: &mut egui::Ui, summary: &ServerSummary) {
    card(ui, |ui| {
        ui.label(
            RichText::new("Access mode")
                .strong()
                .color(theme::TEXT)
                .size(15.0),
        );
        if summary.access_len == 0 {
            ui.label(RichText::new("No device PINs yet — legacy pairing settings apply to phones and PCs. Add a Phone or PC device PIN on Access & PINs to require it for that type.").color(theme::MUTED));
        } else {
            ui.label(
                RichText::new(format!(
                    "Phone: {} · PC: {} · {} device PIN entr{}",
                    if summary.phone_pinned {
                        "PIN required"
                    } else {
                        "legacy pairing"
                    },
                    if summary.pc_pinned {
                        "PIN required"
                    } else {
                        "legacy pairing"
                    },
                    summary.access_len,
                    if summary.access_len == 1 { "y" } else { "ies" }
                ))
                .color(theme::TEXT),
            );
            ui.label(RichText::new("Device PIN entries apply only to their device type (or Any for both). A type without a matching entry keeps the legacy server setting.").color(theme::MUTED));
        }
    });
}

fn recent_activity_card(ui: &mut egui::Ui, recent: &[UiLogEntry]) {
    card(ui, |ui| {
        ui.label(
            RichText::new("Recent activity")
                .strong()
                .color(theme::TEXT)
                .size(15.0),
        );
        if recent.is_empty() {
            ui.label(RichText::new("No activity captured yet.").color(theme::MUTED));
        }
        for entry in recent.iter().rev() {
            log_line(ui, entry);
        }
    });
}
