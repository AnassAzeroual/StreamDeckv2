//! Access & PINs page: device PIN entries, scope summary and per-entry actions.

use egui::{Align, Layout, RichText, Stroke};
use streamdeck_protocol::{ClientPlatform, PairingMode};
use streamdeck_server::{
    access::{DeviceAccessEntry, DeviceApproval, ExpectedPlatform, random_device_pin},
    config::PairingApproval,
};

use crate::{
    app::ServerApp,
    runtime::{PinSnapshot, UiServer},
    state::{AddForm, ConfirmAction, Modal, PinForm, RevealedPin},
    theme,
    widgets::{
        card, fmt_timestamp, page_title, pairing_qr, pairing_qr_payload, pill, policy_row, short_id,
    },
};

impl ServerApp {
    pub(crate) fn access_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Access & PINs",
            "Give each phone or PC its own PIN. Add, change or revoke access without restarting the server.",
        );
        let (entries, phone_pinned, pc_pinned) = match self.server.as_ref() {
            Some(server) => (
                server.access.snapshot(),
                server.access.requires_device_pin(ClientPlatform::Android),
                server.access.requires_device_pin(ClientPlatform::Windows),
            ),
            None => return,
        };
        let summary = ScopeSummary::from_entries(&entries, phone_pinned, pc_pinned);
        if let Some(revealed) = self.access.revealed_pin.clone()
            && revealed_pin_card(ui, &revealed)
        {
            self.access.revealed_pin = None;
        }
        access_policy_card(ui, &summary, self.server.as_ref(), &self.pairing.pin);
        if add_device_button_row(ui) {
            self.access.new_device = AddForm::default();
            self.access.modal_error = None;
            self.access.modal = Modal::AddDevice;
        }
        ui.add_space(8.0);
        if entries.is_empty() {
            card(ui, |ui| {
                ui.label(
                    RichText::new("No device PINs yet")
                        .size(16.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(RichText::new("Add “My phone” or “Office PC” above with its own PIN. The device enters that PIN to pair; you approve it here when asked.").color(theme::MUTED));
            });
        }
        for entry in &entries {
            self.access_entry_card(ui, entry);
        }
    }

    fn access_entry_card(&mut self, ui: &mut egui::Ui, entry: &DeviceAccessEntry) {
        let mut action = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    entry_header(ui, entry);
                    entry_metadata(ui, entry);
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    action = entry_actions(ui, entry);
                });
            });
        });
        ui.add_space(2.0);
        if let Some(action) = action {
            self.apply_entry_action(entry, &action);
        }
    }

    fn apply_entry_action(&mut self, entry: &DeviceAccessEntry, action: &EntryAction) {
        match action {
            EntryAction::Delete => {
                self.access.confirm = Some(ConfirmAction::DeleteAccess {
                    id: entry.id,
                    label: entry.label.clone(),
                });
            }
            EntryAction::SetEnabled(enabled) => self.set_entry_enabled(entry, *enabled),
            EntryAction::SetApproval(approval) => self.set_entry_approval(entry, *approval),
            EntryAction::ChangePin => self.pin_form_open(entry),
        }
    }

    fn set_entry_enabled(&mut self, entry: &DeviceAccessEntry, enabled: bool) {
        let result = self
            .server
            .as_ref()
            .map(|s| s.access.set_enabled(entry.id, enabled));
        match result {
            Some(Ok(())) if enabled => {
                tracing::info!(
                    access_label = %entry.label,
                    "device access entry enabled from the server UI"
                );
                self.ok_toast(format!(
                    "Enabled “{}” — the device can pair again with its PIN",
                    entry.label
                ));
            }
            Some(Ok(())) => {
                let mut revoked = false;
                if let Some(client_id) = entry.paired_client_id
                    && let Some(server) = self.server.as_ref()
                {
                    let had_token = server.paired.remove(&client_id).unwrap_or(false);
                    if let Err(error) = server.access.unlink_client(&client_id) {
                        tracing::warn!(
                            %error,
                            %client_id,
                            "could not unlink access entry while disabling it"
                        );
                    }
                    revoked = had_token || server.presence.disconnect(&client_id);
                }
                tracing::info!(
                    access_label = %entry.label,
                    client_revoked = revoked,
                    "device access entry disabled from the server UI (linked token revoked)"
                );
                self.ok_toast(format!(
                    "Disabled “{}”{}",
                    entry.label,
                    if revoked {
                        " — device revoked and disconnected"
                    } else {
                        " — new pairings with this PIN are blocked"
                    }
                ));
            }
            Some(Err(error)) => self.error_toast(error.to_string()),
            None => {}
        }
    }

    fn set_entry_approval(&mut self, entry: &DeviceAccessEntry, approval: DeviceApproval) {
        let result = self
            .server
            .as_ref()
            .map(|s| s.access.set_approval(entry.id, approval));
        match result {
            Some(Ok(())) => self.ok_toast(match approval {
                DeviceApproval::Auto => format!("“{}” will auto-approve its PIN", entry.label),
                DeviceApproval::AskOnPc => format!("“{}” will ask on this PC", entry.label),
            }),
            Some(Err(error)) => self.error_toast(error.to_string()),
            None => {}
        }
    }

    fn pin_form_open(&mut self, entry: &DeviceAccessEntry) {
        self.access.modal = Modal::ChangePin(PinForm {
            entry_id: entry.id,
            label: entry.label.clone(),
            pin: random_device_pin(),
            expected_platform: entry.expected_platform,
        });
        self.access.modal_error = None;
    }
}

enum EntryAction {
    Delete,
    SetEnabled(bool),
    SetApproval(DeviceApproval),
    ChangePin,
}

struct ScopeSummary {
    phone_pinned: bool,
    pc_pinned: bool,
    phone_slots: usize,
    phone_enabled: usize,
    pc_slots: usize,
    pc_enabled: usize,
}

impl ScopeSummary {
    fn from_entries(entries: &[DeviceAccessEntry], phone_pinned: bool, pc_pinned: bool) -> Self {
        let phone_slots = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.expected_platform,
                    ExpectedPlatform::Phone | ExpectedPlatform::Any
                )
            })
            .count();
        let phone_enabled = entries
            .iter()
            .filter(|entry| {
                entry.enabled
                    && matches!(
                        entry.expected_platform,
                        ExpectedPlatform::Phone | ExpectedPlatform::Any
                    )
            })
            .count();
        let pc_slots = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.expected_platform,
                    ExpectedPlatform::Pc | ExpectedPlatform::Any
                )
            })
            .count();
        let pc_enabled = entries
            .iter()
            .filter(|entry| {
                entry.enabled
                    && matches!(
                        entry.expected_platform,
                        ExpectedPlatform::Pc | ExpectedPlatform::Any
                    )
            })
            .count();
        Self {
            phone_pinned,
            pc_pinned,
            phone_slots,
            phone_enabled,
            pc_slots,
            pc_enabled,
        }
    }
}

fn revealed_pin_card(ui: &mut egui::Ui, revealed: &RevealedPin) -> bool {
    let mut dismissed = false;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!("PIN for “{}”", revealed.label))
                        .strong()
                        .size(15.0)
                        .color(theme::AMBER),
                );
                ui.label(
                    RichText::new(
                        "This PIN is shown once. Store it now; only a hash is saved on the PC.",
                    )
                    .size(12.0)
                    .color(theme::MUTED),
                );
                ui.label(
                    RichText::new(&revealed.pin)
                        .monospace()
                        .size(32.0)
                        .strong()
                        .color(theme::TEXT),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                if ui.button("Dismiss").clicked() {
                    dismissed = true;
                }
                if ui.button("Copy PIN").clicked() {
                    ui.ctx().copy_text(revealed.pin.clone());
                }
            });
        });
    });
    dismissed
}

fn access_policy_card(
    ui: &mut egui::Ui,
    summary: &ScopeSummary,
    server: Option<&UiServer>,
    pin: &PinSnapshot,
) {
    card(ui, |ui| {
        if summary.phone_pinned || summary.pc_pinned {
            ui.label(
                RichText::new("PIN access is scoped by device type")
                    .strong()
                    .size(16.0)
                    .color(theme::CYAN),
            );
            ui.label(RichText::new("A Phone PIN applies only to Android/iOS. A PC PIN applies only to Windows/macOS/Linux. An Any entry applies to both. A type with no matching entry keeps the legacy server setting.").color(theme::MUTED));
            ui.add_space(4.0);
            policy_row(
                ui,
                "Phone",
                summary.phone_pinned,
                summary.phone_slots,
                summary.phone_enabled,
            );
            policy_row(
                ui,
                "PC",
                summary.pc_pinned,
                summary.pc_slots,
                summary.pc_enabled,
            );
        }
        let has_legacy = !summary.phone_pinned || !summary.pc_pinned;
        if !has_legacy {
            return;
        }
        if summary.phone_pinned || summary.pc_pinned {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
        }
        let scope = match (summary.phone_pinned, summary.pc_pinned) {
            (false, false) => "Phones and PCs",
            (false, true) => "Phones only",
            (true, false) => "PCs only",
            (true, true) => "",
        };
        ui.label(
            RichText::new(format!("Legacy pairing for {scope}"))
                .strong()
                .size(16.0)
                .color(theme::AMBER),
        );
        let mode_label = match server.map(|s| s.config_pairing_mode) {
            Some(PairingMode::Pin) => "PIN required",
            Some(PairingMode::Disabled) => "No PIN (trusted-LAN / disabled)",
            None => "Unknown",
        };
        ui.label(
            RichText::new(format!("Legacy pairing setting: {mode_label}")).color(theme::MUTED),
        );
        let approval_label = match server.map(|s| s.config_pairing_approval) {
            Some(PairingApproval::Auto) => "Auto",
            Some(PairingApproval::Console) => "Ask on PC",
            None => "Unknown",
        };
        ui.label(RichText::new(format!("Legacy approval: {approval_label}")).color(theme::MUTED));
        if let Some(legacy_pin) = &pin.pin {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(legacy_pin)
                        .monospace()
                        .size(27.0)
                        .strong()
                        .color(theme::TEXT),
                );
                let expiry = if pin.fixed {
                    "Fixed PIN".to_owned()
                } else {
                    format!("Rotates in {} s", pin.remaining_secs.unwrap_or(0))
                };
                ui.label(RichText::new(expiry).size(12.0).color(theme::MUTED));
            });
            if let Some(server) = server {
                ui.add_space(8.0);
                let payload = pairing_qr_payload(&server.server_id, legacy_pin);
                if let Err(error) = pairing_qr(ui, &payload, 168.0) {
                    ui.label(
                        RichText::new(format!("Pairing QR unavailable: {error}"))
                            .size(12.0)
                            .color(theme::AMBER),
                    );
                }
                ui.label(
                    RichText::new(
                        "Android: scan this QR code from the pairing page to join without typing the PIN.",
                    )
                    .size(12.0)
                    .color(theme::MUTED),
                );
            }
        } else {
            ui.label(RichText::new(format!("Legacy pairing is disabled for {scope}. Those clients connect without a PIN; add a device PIN for that type if you want to require one.")).color(theme::TEXT));
        }
        ui.label(RichText::new("Device PIN entries apply only to their matching type; existing paired devices keep working.").size(12.0).color(theme::FAINT));
    });
}

fn add_device_button_row(ui: &mut egui::Ui) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        if ui
            .add(
                egui::Button::new(RichText::new("＋ Add device PIN").strong())
                    .fill(theme::CYAN_SOFT)
                    .stroke(Stroke::new(1.0, theme::CYAN))
                    .corner_radius(9),
            )
            .clicked()
        {
            clicked = true;
        }
        ui.label(
            RichText::new("PINs are 6 digits and stored as Argon2id hashes.")
                .size(12.0)
                .color(theme::FAINT),
        );
    });
    clicked
}

fn entry_header(ui: &mut egui::Ui, entry: &DeviceAccessEntry) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&entry.label)
                .size(16.5)
                .strong()
                .color(theme::TEXT),
        );
        pill(
            ui,
            entry.expected_platform.label(),
            theme::CYAN,
            theme::CYAN_SOFT,
        );
        match entry.approval {
            DeviceApproval::AskOnPc => {
                pill(ui, "Ask on PC", theme::AMBER, theme::AMBER_SOFT);
            }
            DeviceApproval::Auto => {
                pill(ui, "Auto-approve", theme::PURPLE, theme::PURPLE_SOFT);
            }
        }
        if entry.enabled {
            pill(ui, "Enabled", theme::GREEN, theme::GREEN_SOFT);
        } else {
            pill(ui, "Disabled", theme::MUTED, theme::soft(theme::MUTED));
        }
    });
}

fn entry_metadata(ui: &mut egui::Ui, entry: &DeviceAccessEntry) {
    let linked = if let Some(client_id) = entry.paired_client_id {
        format!(
            "Linked to {} ({}) · {} · client {}",
            entry.paired_client_name.as_deref().unwrap_or("Device"),
            entry.paired_platform.as_deref().unwrap_or("unknown"),
            entry.paired_app_version.as_deref().unwrap_or("?"),
            short_id(&client_id)
        )
    } else {
        "Not paired yet".to_owned()
    };
    ui.label(RichText::new(linked).size(12.0).color(theme::MUTED));
    let mut meta = format!(
        "PIN updated {}",
        fmt_timestamp(entry.updated_at_ms.as_u64())
    );
    if let Some(last) = entry.last_used_at_ms {
        meta.push_str(" · last paired ");
        meta.push_str(&fmt_timestamp(last.as_u64()));
    }
    ui.label(RichText::new(meta).size(11.0).color(theme::FAINT));
}

fn entry_actions(ui: &mut egui::Ui, entry: &DeviceAccessEntry) -> Option<EntryAction> {
    let mut action = None;
    if ui
        .add(
            egui::Button::new(RichText::new("Delete").color(theme::RED))
                .fill(theme::RED_SOFT)
                .stroke(Stroke::new(1.0, theme::RED_SOFT))
                .corner_radius(8),
        )
        .clicked()
    {
        action = Some(EntryAction::Delete);
    }
    let toggle = if entry.enabled { "Disable" } else { "Enable" };
    let toggle_response = ui.button(toggle).on_hover_text(if entry.enabled {
        "Disable this PIN: revoke and disconnect the linked device; it must pair again after re-enabling"
    } else {
        "Enable this PIN so the device can pair again"
    });
    if toggle_response.clicked() {
        action = Some(EntryAction::SetEnabled(!entry.enabled));
    }
    match entry.approval {
        DeviceApproval::AskOnPc => {
            if ui.button("Set auto").clicked() {
                action = Some(EntryAction::SetApproval(DeviceApproval::Auto));
            }
        }
        DeviceApproval::Auto => {
            if ui.button("Set ask").clicked() {
                action = Some(EntryAction::SetApproval(DeviceApproval::AskOnPc));
            }
        }
    }
    if ui.button("Change PIN").clicked() {
        action = Some(EntryAction::ChangePin);
    }
    action
}
