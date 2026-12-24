//! Native egui/eframe StreamDeck Server control center.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use egui::{Align, Align2, Color32, Layout, RichText, ScrollArea, Stroke, TextureHandle, Vec2};
use streamdeck_protocol::{PROTOCOL_VERSION, PairingMode};
use streamdeck_server::{logging::LogHub, pairing::ApprovalOutcome};

use crate::{
    capture::{self, Capture},
    icon, modals,
    runtime::{ServerBoot, UiServer},
    settings::{self, GuiSettings},
    state::{AccessUiState, LogsState, Page, PairingUiState, ToastKind, Toasts},
    theme,
    tray::{TrayAction, TrayState},
    update::{UpdateHandle, UpdateState},
    widgets::{card, log_line, page_title, pairing_qr, pairing_qr_payload, pill},
};

/// How often the UI loop checks the cross-process show-request marker file.
///
/// A second launch can only signal the running instance through the data
/// directory: `single_instance` 0.3 exposes mutex ownership but no message
/// channel, and the app has no IPC socket. Polling at 500 ms keeps the window
/// restore prompt while avoiding a filesystem check on every 200 ms repaint.
const SHOW_REQUEST_POLL_INTERVAL: Duration = Duration::from_millis(500);

/// Inputs required to construct [`ServerApp`].
pub(crate) struct ServerAppDeps {
    pub(crate) config_path: PathBuf,
    pub(crate) data_dir: PathBuf,
    pub(crate) settings: GuiSettings,
    pub(crate) runtime: ServerBoot,
    pub(crate) logs_hub: Arc<LogHub>,
    pub(crate) start_hidden: bool,
    pub(crate) capture_ui: Option<PathBuf>,
}

/// The eframe application.
pub(crate) struct ServerApp {
    pub(crate) config_path: PathBuf,
    pub(crate) data_dir: PathBuf,
    pub(crate) server_name_input: String,
    pub(crate) server_name_loaded: Option<String>,
    pub(crate) settings: GuiSettings,
    pub(crate) logs_hub: Arc<LogHub>,
    pub(crate) logs: LogsState,
    pub(crate) page: Page,
    pub(crate) runtime: Option<ServerBoot>,
    pub(crate) server: Option<UiServer>,
    pub(crate) boot_error: Option<String>,
    pub(crate) pairing: PairingUiState,
    pub(crate) tray: Option<TrayState>,
    pub(crate) icon_texture: Option<TextureHandle>,
    pub(crate) hidden_to_tray: bool,
    pub(crate) quitting: bool,
    pub(crate) access: AccessUiState,
    pub(crate) toasts: Toasts,
    pub(crate) capture: Option<Capture>,
    pub(crate) update: UpdateHandle,
    pub(crate) show_request_next_poll: Instant,
    #[cfg(target_os = "macos")]
    accessibility_settings_opened: bool,
}

impl ServerApp {
    /// Create the app. The server runtime is already starting in the
    /// background; `deps.runtime.ready` delivers its handles on the UI thread.
    pub(crate) fn new(cc: &eframe::CreationContext<'_>, deps: ServerAppDeps) -> Self {
        let ServerAppDeps {
            config_path,
            data_dir,
            settings,
            runtime,
            logs_hub,
            start_hidden,
            capture_ui,
        } = deps;
        theme::configure(&cc.egui_ctx);
        // Decode the embedded icon once and reuse it for the window and tray.
        let (icon_texture, tray) = match icon::rgba() {
            Ok((rgba, width, height)) => {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    &rgba,
                );
                let texture = Some(cc.egui_ctx.load_texture(
                    "server-icon",
                    color,
                    egui::TextureOptions::LINEAR,
                ));
                let tray = TrayState::new(rgba, width, height);
                (texture, tray)
            }
            Err(error) => {
                tracing::warn!(%error, "application icon unavailable");
                (None, None)
            }
        };
        let capture = capture_ui.map(Capture::new);
        let update = if capture.is_none() {
            UpdateHandle::new(config_path.clone(), data_dir.clone())
        } else {
            UpdateHandle::disabled()
        };
        Self {
            config_path,
            data_dir,
            server_name_input: String::new(),
            server_name_loaded: None,
            settings,
            logs_hub,
            logs: LogsState::default(),
            page: Page::Overview,
            runtime: Some(runtime),
            server: None,
            boot_error: None,
            pairing: PairingUiState::default(),
            tray,
            icon_texture,
            hidden_to_tray: start_hidden,
            quitting: false,
            access: AccessUiState::default(),
            toasts: Toasts::default(),
            capture,
            update,
            show_request_next_poll: Instant::now(),
            #[cfg(target_os = "macos")]
            accessibility_settings_opened: false,
        }
    }

    pub(crate) fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toasts.push(kind, text);
    }

    pub(crate) fn error_toast(&mut self, text: impl Into<String>) {
        self.toasts.error(text);
    }

    pub(crate) fn ok_toast(&mut self, text: impl Into<String>) {
        self.toasts.success(text);
    }

    // ---------------------------------------------------------------- logic loop

    fn poll_server(&mut self, ctx: &egui::Context) {
        if self.server.is_none() && self.boot_error.is_none() {
            let mut error = None;
            if let Some(boot) = self.runtime.as_mut() {
                match boot.ready.try_recv() {
                    Ok(Ok(server)) => {
                        tracing::info!(addr = %server.local_addr, "server UI handles ready");
                        self.server = Some(server);
                    }
                    Ok(Err(message)) => error = Some(message),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        error =
                            Some("the server runtime stopped before it became ready".to_owned());
                    }
                }
            }
            if let Some(message) = error {
                self.boot_error = Some(message);
                self.toast(ToastKind::Error, "Server failed to start");
            }
        }
        let mut pin_updates = Vec::new();
        let mut prompts = Vec::new();
        if let Some(server) = self.server.as_mut() {
            while let Ok(snapshot) = server.pin_rx.try_recv() {
                pin_updates.push(snapshot);
            }
            while let Ok(prompt) = server.prompts.try_recv() {
                prompts.push(prompt);
            }
        }
        if let Some(snapshot) = pin_updates.into_iter().last() {
            self.pairing.pin = snapshot;
        }
        #[cfg(target_os = "macos")]
        self.open_accessibility_settings_once();
        for prompt in prompts {
            if self.pairing.pending_prompt.is_some() {
                let _ = prompt.respond(ApprovalOutcome::Busy);
            } else {
                tracing::info!("pairing approval requested; showing server prompt");
                self.pairing.pending_prompt = Some(prompt);
                self.pairing.prompt_shown_at = Some(Instant::now());
                self.show_window(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Critical,
                ));
                ctx.request_repaint();
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn open_accessibility_settings_once(&mut self) {
        if self.accessibility_settings_opened
            || self.capture.is_some()
            || !self
                .server
                .as_ref()
                .is_some_and(|server| server.needs_accessibility_permission)
        {
            return;
        }
        self.accessibility_settings_opened = true;
        self.open_accessibility_settings();
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn open_accessibility_settings(&mut self) {
        match crate::accessibility::open_accessibility_settings() {
            Ok(()) => {
                tracing::info!(
                    "opened macOS Accessibility settings because input permission is missing"
                );
                self.toast(
                    ToastKind::Info,
                    "Accessibility permission is needed — opened System Settings",
                );
            }
            Err(error) => {
                tracing::warn!(%error, "could not open macOS Accessibility settings");
                self.toast(
                    ToastKind::Error,
                    "Could not open Accessibility settings — open System Settings manually",
                );
            }
        }
    }

    fn poll_tray(&mut self, ctx: &egui::Context) {
        let Some(tray) = self.tray.as_mut() else {
            return;
        };
        let actions = tray.poll();
        for action in actions {
            match action {
                TrayAction::Open => self.show_window(ctx),
                TrayAction::Quit => self.quit_app(ctx),
            }
        }
    }

    /// Consume a `server_app.show.request` marker written by a second launch.
    fn poll_show_request(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if now < self.show_request_next_poll {
            return;
        }
        self.show_request_next_poll = now + SHOW_REQUEST_POLL_INTERVAL;
        let show_request = self.data_dir.join("server_app.show.request");
        if !show_request.exists() {
            return;
        }
        if let Err(error) = std::fs::remove_file(&show_request)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(
                %error,
                path = %show_request.display(),
                "could not remove GUI show-request marker"
            );
        }
        self.show_window(ctx);
    }

    fn update_tray_status(&mut self) {
        let status = if self.pairing.pending_prompt.is_some() {
            "StreamDeck Server — pairing request waiting".to_owned()
        } else if let Some(server) = self.server.as_ref() {
            format!(
                "StreamDeck Server — online · {} client{}",
                server.presence.len(),
                if server.presence.len() == 1 { "" } else { "s" }
            )
        } else if self.boot_error.is_some() {
            "StreamDeck Server — failed to start".to_owned()
        } else {
            "StreamDeck Server — starting…".to_owned()
        };
        if let Some(tray) = self.tray.as_mut() {
            tray.set_status(&status);
        }
    }

    pub(crate) fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    pub(crate) fn quit_app(&mut self, ctx: &egui::Context) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        if let Some(prompt) = self.pairing.pending_prompt.take() {
            let _ = prompt.deny();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub(crate) fn persist_settings(&mut self) {
        if let Err(error) = settings::save(&self.data_dir, &self.settings) {
            self.error_toast(format!("Could not save settings: {error}"));
        }
    }

    // ---------------------------------------------------------------------- UI

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            if let Some(texture) = &self.icon_texture {
                ui.add(
                    egui::Image::new(egui::load::SizedTexture::new(
                        texture.id(),
                        Vec2::new(42.0, 42.0),
                    ))
                    .corner_radius(10),
                );
            }
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("StreamDeck Server")
                        .size(22.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(
                    RichText::new(format!(
                        "Native control center · v{} · Protocol {}",
                        env!("CARGO_PKG_VERSION"),
                        PROTOCOL_VERSION
                    ))
                    .size(12.0)
                    .color(theme::MUTED),
                );
            });
            let update_state = self.update.state();
            let mut install_update = false;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (live, label) = if self.server.is_some() {
                    (true, "Online".to_owned())
                } else if self.boot_error.is_some() {
                    (false, "Startup failed".to_owned())
                } else {
                    (false, "Starting…".to_owned())
                };
                pill(
                    ui,
                    &label,
                    theme::BG,
                    if live { theme::GREEN } else { theme::AMBER },
                );
                match &update_state {
                    UpdateState::Available(candidate) => {
                        let response = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("↓ Update {}", candidate.version))
                                        .strong()
                                        .color(theme::BG),
                                )
                                .fill(theme::CYAN)
                                .corner_radius(8),
                            )
                            .on_hover_text(format!(
                                "Download and install StreamDeck Server {} from {}",
                                candidate.version, candidate.release_url
                            ));
                        if response.clicked() {
                            install_update = true;
                        }
                    }
                    UpdateState::Downloading => {
                        ui.label(
                            RichText::new("Downloading update…")
                                .size(12.0)
                                .color(theme::AMBER),
                        );
                    }
                    _ => {}
                }
                if let Some(server) = self.server.as_ref() {
                    let count = server.presence.len();
                    ui.label(
                        RichText::new(format!(
                            "{} client{} connected",
                            count,
                            if count == 1 { "" } else { "s" }
                        ))
                        .size(12.5)
                        .color(theme::MUTED),
                    );
                    if self.pairing.pending_prompt.is_some() {
                        pill(ui, "Pairing request", theme::AMBER, theme::AMBER_SOFT);
                    }
                }
            });
            if install_update {
                self.update.start_install();
                self.toast(
                    ToastKind::Info,
                    "Downloading the server update… The app will restart when installation is ready.",
                );
            }
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(
            RichText::new("CONTROL")
                .size(10.5)
                .strong()
                .color(theme::FAINT),
        );
        ui.add_space(2.0);
        let clients_badge = self.server.as_ref().map_or(0, |s| s.presence.len());
        let errors = self.logs.error_count();
        let nav = [
            (Page::Overview, "Overview", None),
            (Page::Clients, "Clients", Some(clients_badge.to_string())),
            (Page::Access, "Access & PINs", None),
            (Page::Logs, "Logs", (errors > 0).then(|| errors.to_string())),
            (Page::Compatibility, "Compatibility", None),
            (Page::Settings, "Settings", None),
        ];
        for (page, label, badge) in nav {
            let selected = self.page == page;
            let (fill, stroke, text_color) = if selected {
                (theme::CYAN_SOFT, Stroke::new(1.0, theme::CYAN), theme::CYAN)
            } else {
                (Color32::TRANSPARENT, Stroke::NONE, theme::TEXT)
            };
            let response = ui.add(
                egui::Button::new(RichText::new(label).size(14.0).color(text_color))
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(9)
                    .min_size(Vec2::new(ui.available_width(), 36.0)),
            );
            if response.clicked() {
                self.page = page;
            }
            if let Some(badge) = badge {
                let rect = response.rect;
                let pos = egui::pos2(rect.right() - 24.0, rect.center().y);
                ui.painter().text(
                    pos,
                    Align2::CENTER_CENTER,
                    badge,
                    egui::FontId::new(11.0, egui::FontFamily::Proportional),
                    if page == Page::Logs && !selected {
                        theme::RED
                    } else {
                        theme::MUTED
                    },
                );
            }
            ui.add_space(2.0);
        }
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(theme::FAINT),
            );
            ui.label(
                RichText::new("Closing hides to the tray")
                    .size(11.0)
                    .color(theme::FAINT),
            );
            ui.add_space(2.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Quit server").size(12.5).color(theme::RED))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0, theme::RED_SOFT))
                        .corner_radius(8)
                        .min_size(Vec2::new(ui.available_width(), 32.0)),
                )
                .clicked()
            {
                self.quit_app(ui.ctx());
            }
        });
    }

    // ------------------------------------------------------------- content pages

    fn content(&mut self, ui: &mut egui::Ui) {
        if self.server.is_none() {
            self.startup_card(ui);
            return;
        }
        match self.page {
            Page::Overview => self.overview_page(ui),
            Page::Clients => self.clients_page(ui),
            Page::Access => self.access_page(ui),
            Page::Logs => self.logs_page(ui),
            Page::Compatibility => self.compatibility_page(ui),
            Page::Settings => self.settings_page(ui),
        }
    }

    fn startup_card(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Starting server",
            "Bringing up discovery, TLS identity and the action engine…",
        );
        if let Some(error) = self.boot_error.clone() {
            card(ui, |ui| {
                ui.label(
                    RichText::new("The server could not start")
                        .size(18.0)
                        .strong()
                        .color(theme::RED),
                );
                ui.label(RichText::new(error).color(theme::TEXT));
                ui.add_space(6.0);
                ui.label(RichText::new("Check the configuration/data folder below and the log tail. Close the app from the tray, fix the issue and start it again.").color(theme::MUTED));
            });
            card(ui, |ui| {
                ui.label(RichText::new("Paths").strong().color(theme::TEXT));
                ui.label(
                    RichText::new(format!("Config: {}", self.config_path.display()))
                        .monospace()
                        .size(12.0)
                        .color(theme::MUTED),
                );
                ui.label(
                    RichText::new(format!("Data: {}", self.data_dir.display()))
                        .monospace()
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
        } else {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new("Listening for the local server to become ready…")
                            .color(theme::TEXT),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Config: {}", self.config_path.display()))
                        .monospace()
                        .size(12.0)
                        .color(theme::MUTED),
                );
                ui.label(
                    RichText::new(format!("Data: {}", self.data_dir.display()))
                        .monospace()
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
        }
        card(ui, |ui| {
            ui.label(RichText::new("Startup log").strong().color(theme::TEXT));
            ui.add_space(4.0);
            let entries = self.logs.entries.clone();
            ScrollArea::vertical()
                .max_height(260.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for entry in entries.iter().rev().take(80).rev() {
                        log_line(ui, entry);
                    }
                });
        });
    }
}

impl ServerApp {
    /// A fresh server with no paired clients and no per-device PIN entries
    /// opens on a focused pairing screen instead of the dashboard.
    fn is_first_run_setup(&self) -> bool {
        if let Some(capture) = self.capture.as_ref()
            && !capture.is_first_run()
        {
            return false;
        }
        let Some(server) = self.server.as_ref() else {
            return false;
        };
        server.config_pairing_mode == PairingMode::Pin
            && server.paired.len() == 0
            && server.access.len() == 0
    }

    /// First-run setup page: server title, short instructions, the large
    /// rotating pairing PIN and a scannable QR code in the middle of the window.
    fn first_run_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pin = self.pairing.pin.pin.clone();
        let remaining = self.pairing.pin.remaining_secs;
        let fixed = self.pairing.pin.fixed;
        let server_id = self.server.as_ref().map(|server| server.server_id);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(32, 24)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() * 0.07).clamp(18.0, 72.0));
                        ui.label(
                            RichText::new("StreamDeck Server")
                                .size(22.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new("Pair your first device")
                                .size(32.0)
                                .strong()
                                .color(theme::CYAN),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Open StreamDeck on your phone or computer and type this PIN:",
                            )
                            .size(16.0)
                            .color(theme::MUTED),
                        );
                        ui.add_space(14.0);
                        if let Some(pin) = pin.as_deref().filter(|pin| !pin.is_empty()) {
                            let display = pin
                                .chars()
                                .filter(|ch| ch.is_ascii_digit())
                                .map(|ch| ch.to_string())
                                .collect::<Vec<_>>()
                                .join("  ");
                            ui.label(
                                RichText::new(display)
                                    .monospace()
                                    .size(76.0)
                                    .strong()
                                    .color(theme::TEXT),
                            );
                            ui.add_space(4.0);
                            let timing = if fixed {
                                "Fixed PIN".to_owned()
                            } else if let Some(secs) = remaining {
                                format!("New PIN in {secs} s")
                            } else {
                                String::new()
                            };
                            if !timing.is_empty() {
                                ui.label(RichText::new(timing).size(15.0).color(theme::AMBER));
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new("Preparing your PIN…")
                                        .size(18.0)
                                        .color(theme::MUTED),
                                );
                            });
                        }
                        if let (Some(server_id), Some(pin)) = (
                            server_id.as_ref(),
                            pin.as_deref().filter(|pin| !pin.is_empty()),
                        ) {
                            ui.add_space(14.0);
                            let payload = pairing_qr_payload(server_id, pin);
                            if let Err(error) = pairing_qr(ui, &payload, 184.0) {
                                ui.label(
                                    RichText::new(format!("Pairing QR unavailable: {error}"))
                                        .size(13.0)
                                        .color(theme::AMBER),
                                );
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(
                                    "Android: tap “Scan QR code instead” and point the camera here.",
                                )
                                .size(14.0)
                                .color(theme::MUTED),
                            );
                        }
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(
                                "Do it before the code changes, then approve the pairing request here on this PC.",
                            )
                            .size(14.0)
                            .color(theme::MUTED),
                        );
                    });
                });
            });
        // A device PIN is never required for this screen, but the normal
        // approval modal must still appear after the first PIN is submitted.
        modals::show(self, ctx);
        modals::show_toasts(self, ctx);
    }
}

impl eframe::App for ServerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _new_logs = self.logs.drain(&self.logs_hub);
        self.poll_server(ctx);
        #[cfg(target_os = "macos")]
        if self.capture.is_none()
            && _new_logs
                .iter()
                .any(crate::accessibility::is_permission_failure_log)
        {
            self.open_accessibility_settings();
        }
        self.poll_tray(ctx);
        if self.capture.is_some() {
            capture::step(self, ctx);
        }
        self.poll_show_request(ctx);
        // Close-to-tray: cancel an OS close request while we are not quitting.
        if !self.quitting
            && self.settings.close_to_tray
            && ctx.input(|input| input.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window(ctx);
        } else if !self.hidden_to_tray
            && self.settings.minimize_to_tray
            && ctx.input(|input| input.viewport().minimized.unwrap_or(false))
        {
            self.hide_window(ctx);
        }
        self.update_tray_status();
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.is_first_run_setup() {
            self.first_run_setup(ui, &ctx);
            return;
        }
        egui::Panel::top("streamdeck_header")
            .exact_size(74.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::HEADER)
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(ui, |ui| self.header(ui));
        egui::Panel::left("streamdeck_sidebar")
            .exact_size(210.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(22, 16)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.content(ui));
            });
        modals::show(self, &ctx);
        modals::show_toasts(self, &ctx);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(prompt) = self.pairing.pending_prompt.take() {
            let _ = prompt.deny();
        }
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.stop();
        }
    }
}
