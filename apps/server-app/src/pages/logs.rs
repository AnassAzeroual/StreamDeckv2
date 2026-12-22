//! Live logs page: filter bar, toolbar and captured log list.

use egui::{RichText, ScrollArea, Stroke};
use streamdeck_server::logging::UiLogEntry;

use crate::{
    app::ServerApp,
    state::{LogsState, ToastKind},
    theme,
    widgets::{fmt_time, log_line, open_folder, page_title},
};

impl ServerApp {
    pub(crate) fn logs_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Live logs",
            "Real-time tracing from the server core. Pause following while you read; the file log keeps recording.",
        );
        logs_filter_bar(ui, &mut self.logs);
        ui.horizontal(|ui| {
            let total = self.logs.entries.len();
            ui.label(
                RichText::new(format!("{total} captured lines · newest at bottom"))
                    .size(11.5)
                    .color(theme::FAINT),
            );
            if ui.button("Copy visible").clicked() {
                let text = self
                    .logs
                    .filtered()
                    .into_iter()
                    .take(1500)
                    .map(|entry| {
                        format!(
                            "{} {} {} {}",
                            fmt_time(entry.timestamp_ms),
                            entry.level.to_uppercase(),
                            entry.target,
                            entry.message
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                ui.ctx().copy_text(text);
                self.ok_toast("Visible log lines copied");
            }
            if ui.button("Clear view").clicked() {
                self.logs.clear_view(&self.logs_hub);
                self.toast(ToastKind::Info, "Log view cleared (file log untouched)");
            }
            if ui.button("Open log folder").clicked() {
                let path = self.data_dir.join("logs");
                open_folder(&path);
            }
        });
        ui.add_space(6.0);
        let recent: Vec<UiLogEntry> = self
            .logs
            .filtered()
            .into_iter()
            .rev()
            .take(1200)
            .rev()
            .cloned()
            .collect();
        logs_list(ui, &recent, self.logs.follow);
    }
}

fn logs_filter_bar(ui: &mut egui::Ui, logs: &mut LogsState) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Search").size(12.0).color(theme::MUTED));
        ui.add(
            egui::TextEdit::singleline(&mut logs.query)
                .hint_text("filter text, target, message…")
                .desired_width(260.0),
        );
        ui.toggle_value(
            &mut logs.show_error,
            RichText::new("ERROR").color(theme::RED),
        );
        ui.toggle_value(
            &mut logs.show_warn,
            RichText::new("WARN").color(theme::AMBER),
        );
        ui.toggle_value(
            &mut logs.show_info,
            RichText::new("INFO").color(theme::CYAN),
        );
        ui.toggle_value(
            &mut logs.show_debug,
            RichText::new("DEBUG").color(theme::MUTED),
        );
        ui.checkbox(&mut logs.follow, "Auto-follow");
    });
}

fn logs_list(ui: &mut egui::Ui, recent: &[UiLogEntry], follow: bool) {
    ui.label(
        RichText::new(format!("Showing {} matching lines", recent.len()))
            .size(11.5)
            .color(theme::FAINT),
    );
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER_SOFT))
        .corner_radius(12)
        .inner_margin(10)
        .show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height((ui.available_height()).max(240.0))
                .stick_to_bottom(follow)
                .show(ui, |ui| {
                    if recent.is_empty() {
                        ui.label(
                            RichText::new("No log lines match the current filter.")
                                .color(theme::MUTED),
                        );
                    }
                    for entry in recent {
                        log_line(ui, entry);
                    }
                });
        });
}
