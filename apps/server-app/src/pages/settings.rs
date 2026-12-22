//! Settings page: server identity, window/tray preferences, startup shortcut,
//! paths, about.

use std::path::Path;

use egui::{RichText, TextEdit};
use streamdeck_protocol::{DisplayName, PROTOCOL_VERSION, ServerEvent};

use crate::{
    app::ServerApp,
    settings, theme,
    widgets::{card, page_title, path_row},
};

impl ServerApp {
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Settings",
            "Server name, window, background and startup preferences for this PC.",
        );
        server_identity_card(self, ui);
        if window_tray_card(ui, &mut self.settings) {
            self.persist_settings();
        }
        if cfg!(windows) {
            startup_with_windows_card(self, ui);
        }
        paths_card(ui, &self.config_path, &self.data_dir);
        let server_id = self.server.as_ref().map(|s| s.server_id.to_string());
        about_card(ui, server_id.as_deref());
    }
}

fn server_identity_card(app: &mut ServerApp, ui: &mut egui::Ui) {
    let Some(server) = app.server.as_ref() else {
        return;
    };
    let identity = server.identity.clone();
    let engine = server.engine.clone();
    let current = identity.info().name.to_string();
    // Sync the input when Settings opens or after a rename, without clobbering
    // an in-progress edit on unrelated repaint frames.
    if app.server_name_loaded.as_deref() != Some(current.as_str()) {
        app.server_name_input = current.clone();
        app.server_name_loaded = Some(current.clone());
    }
    let mut rename_clicked = false;
    card(ui, |ui| {
        ui.label(
            RichText::new("Server name")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        ui.label(
            RichText::new(format!(
                "Shown on this PC, in the server list and in every connected StreamDeck app (current: {current})."
            ))
            .size(12.0)
            .color(theme::MUTED),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut app.server_name_input)
                    .hint_text("e.g. Editing Studio")
                    .desired_width(360.0)
                    .char_limit(48),
            );
            let trimmed = app.server_name_input.trim();
            let can_save = !trimmed.is_empty() && trimmed != current;
            if ui
                .add_enabled(
                    can_save,
                    egui::Button::new(RichText::new("Rename server").strong()),
                )
                .clicked()
            {
                rename_clicked = true;
            }
        });
        ui.label(
            RichText::new("Only this PC's server app can change the name; connected clients receive the new name automatically. 1–48 characters.")
                .size(12.0)
                .color(theme::FAINT),
        );
    });
    if !rename_clicked {
        return;
    }
    let trimmed = app.server_name_input.trim().to_owned();
    let parsed = match DisplayName::new(trimmed) {
        Ok(name) => name,
        Err(error) => {
            app.error_toast(format!("Invalid server name: {error}"));
            return;
        }
    };
    let previous = identity.info().name;
    match identity.rename(&parsed) {
        Ok(server) => {
            if previous != server.name {
                engine.publish_event(ServerEvent::ServerRenamed {
                    server: server.clone(),
                });
            }
            app.server_name_input = server.name.to_string();
            app.server_name_loaded = Some(server.name.to_string());
            app.ok_toast("Server renamed — connected clients update automatically.");
            tracing::info!(name = %server.name, "server renamed from Settings");
        }
        Err(message) => app.error_toast(message),
    }
}

fn window_tray_card(ui: &mut egui::Ui, settings: &mut settings::GuiSettings) -> bool {
    let mut changed = false;
    card(ui, |ui| {
        ui.label(
            RichText::new("Window & tray")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        changed |= ui
            .checkbox(
                &mut settings.close_to_tray,
                "Closing the window hides it to the tray",
            )
            .changed();
        changed |= ui
            .checkbox(
                &mut settings.minimize_to_tray,
                "Minimizing sends it to the tray",
            )
            .changed();
        changed |= ui
            .checkbox(&mut settings.start_minimized, "Start minimized to the tray")
            .changed();
        ui.label(RichText::new("The server keeps accepting clients and running actions while the window is hidden. Use the tray icon to reopen it or quit.").size(12.0).color(theme::MUTED));
    });
    changed
}

#[cfg_attr(not(windows), allow(dead_code))]
fn startup_with_windows_card(app: &mut ServerApp, ui: &mut egui::Ui) {
    let mut start_with_windows = app.settings.start_with_windows;
    let mut toggle = false;
    card(ui, |ui| {
        ui.label(
            RichText::new("Startup")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        toggle = ui
            .checkbox(
                &mut start_with_windows,
                "Start StreamDeck Server with Windows (minimized to tray)",
            )
            .changed();
        ui.label(RichText::new("Creates or removes the per-user Startup shortcut “StreamDeck Server”. No elevation is required.").size(12.0).color(theme::MUTED));
    });
    if !toggle {
        return;
    }
    match settings::set_start_with_windows(start_with_windows) {
        Ok(()) => {
            app.settings.start_with_windows = start_with_windows;
            app.persist_settings();
            app.ok_toast(if start_with_windows {
                "Start with Windows enabled"
            } else {
                "Start with Windows disabled"
            });
        }
        Err(error) => {
            app.error_toast(format!("Could not update startup shortcut: {error}"));
        }
    }
}

fn paths_card(ui: &mut egui::Ui, config_path: &Path, data_dir: &Path) {
    card(ui, |ui| {
        ui.label(
            RichText::new("Paths")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        path_row(ui, "Config", config_path, true);
        path_row(ui, "Data", data_dir, true);
        path_row(
            ui,
            "Server log",
            &data_dir.join("logs").join("server.log"),
            false,
        );
    });
}

fn about_card(ui: &mut egui::Ui, server_id: Option<&str>) {
    card(ui, |ui| {
        ui.label(
            RichText::new("About")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        ui.label(
            RichText::new(format!(
                "StreamDeck Server app {} (native Rust / egui)",
                env!("CARGO_PKG_VERSION")
            ))
            .color(theme::TEXT),
        );
        ui.label(
            RichText::new(format!(
                "Protocol v{PROTOCOL_VERSION} · server ID {}",
                server_id.unwrap_or("—")
            ))
            .color(theme::MUTED),
        );
        ui.label(RichText::new("Server core, headless CLI and native UI share config, data, identity and pairings.").size(12.0).color(theme::MUTED));
    });
}
