//! Settings page: window/tray preferences, startup shortcut, paths, about.

use std::path::Path;

use egui::RichText;
use streamdeck_protocol::PROTOCOL_VERSION;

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
            "Window, background and startup preferences for this PC.",
        );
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
