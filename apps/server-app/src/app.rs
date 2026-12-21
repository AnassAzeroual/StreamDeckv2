//! Native egui/eframe StreamDeck Server control center.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::TimeZone as _;
use egui::{
    Align, Align2, Color32, CornerRadius, Layout, RichText, ScrollArea, Stroke, TextureHandle, Vec2,
};
use streamdeck_protocol::{ClientId, ClientPlatform, PROTOCOL_VERSION, PairingPin};
use streamdeck_server::{
    access::{DeviceAccessEntry, DeviceApproval, ExpectedPlatform, random_device_pin},
    logging::{LogHub, UiLogEntry},
    pairing::{ApprovalOutcome, ApprovalPrompt},
};
use uuid::Uuid;

use crate::{
    icon,
    runtime::{PinSnapshot, ServerBoot, UiServer},
    settings::{self, GuiSettings},
    theme,
    tray::{TrayAction, TrayState},
    update::{UpdateHandle, UpdateState},
};

/// Minimum client app version compatible with protocol v6 in this release.
const MIN_CLIENT_VERSION: &str = "0.3.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Overview,
    Clients,
    Access,
    Logs,
    Compatibility,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToastKind {
    Success,
    Error,
    Info,
}

struct Toast {
    text: String,
    kind: ToastKind,
    born: Instant,
}

struct AddForm {
    label: String,
    platform: ExpectedPlatform,
    approval: DeviceApproval,
    pin: String,
}

impl Default for AddForm {
    fn default() -> Self {
        Self {
            label: String::new(),
            platform: ExpectedPlatform::Any,
            approval: DeviceApproval::AskOnPc,
            pin: String::new(),
        }
    }
}

struct PinForm {
    entry_id: Uuid,
    label: String,
    pin: String,
    expected_platform: ExpectedPlatform,
}

enum Modal {
    None,
    AddDevice,
    ChangePin(PinForm),
}

#[derive(Clone)]
enum ConfirmAction {
    RevokeClient { id: ClientId, name: String },
    DeleteAccess { id: Uuid, label: String },
}

#[derive(Clone)]
struct RevealedPin {
    label: String,
    pin: String,
}

struct UiCapture {
    dir: PathBuf,
    pages: Vec<Page>,
    index: usize,
    frames: u32,
    requested: bool,
    seeded: bool,
    started: Option<Instant>,
}

/// The eframe application.
pub struct ServerApp {
    config_path: PathBuf,
    data_dir: PathBuf,
    settings: GuiSettings,
    logs_hub: Arc<LogHub>,
    log_entries: Vec<UiLogEntry>,
    log_seq: u64,
    log_query: String,
    show_info: bool,
    show_warn: bool,
    show_error: bool,
    show_debug: bool,
    log_follow: bool,
    page: Page,
    runtime: Option<ServerBoot>,
    server: Option<UiServer>,
    boot_error: Option<String>,
    pin: PinSnapshot,
    pending_prompt: Option<ApprovalPrompt>,
    prompt_shown_at: Option<Instant>,
    tray: Option<TrayState>,
    icon_texture: Option<TextureHandle>,
    hidden_to_tray: bool,
    quitting: bool,
    new_device: AddForm,
    modal: Modal,
    modal_error: Option<String>,
    confirm: Option<ConfirmAction>,
    revealed_pin: Option<RevealedPin>,
    toasts: Vec<Toast>,
    capture: Option<UiCapture>,
    update: UpdateHandle,
}

impl ServerApp {
    /// Create the app. The server runtime is already starting in the
    /// background; `runtime.ready` delivers its handles on the UI thread.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config_path: PathBuf,
        data_dir: PathBuf,
        settings: GuiSettings,
        runtime: ServerBoot,
        logs_hub: Arc<LogHub>,
        start_hidden: bool,
        capture_ui: Option<PathBuf>,
    ) -> Self {
        theme::configure(&cc.egui_ctx);
        let icon_texture = match icon::rgba() {
            Ok((rgba, width, height)) => {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    &rgba,
                );
                Some(
                    cc.egui_ctx
                        .load_texture("server-icon", color, egui::TextureOptions::LINEAR),
                )
            }
            Err(error) => {
                tracing::warn!(%error, "window icon texture unavailable");
                None
            }
        };
        let tray = match icon::rgba() {
            Ok((rgba, width, height)) => TrayState::new(rgba, width, height),
            Err(error) => {
                tracing::warn!(%error, "tray icon unavailable");
                None
            }
        };
        let update = if capture_ui.is_none() {
            UpdateHandle::new(config_path.clone(), data_dir.clone())
        } else {
            UpdateHandle::disabled()
        };
        Self {
            config_path,
            data_dir,
            settings,
            logs_hub,
            log_entries: Vec::new(),
            log_seq: 0,
            log_query: String::new(),
            show_info: true,
            show_warn: true,
            show_error: true,
            show_debug: false,
            log_follow: true,
            page: Page::Overview,
            runtime: Some(runtime),
            server: None,
            boot_error: None,
            pin: PinSnapshot::default(),
            pending_prompt: None,
            prompt_shown_at: None,
            tray,
            icon_texture,
            hidden_to_tray: start_hidden,
            quitting: false,
            new_device: AddForm::default(),
            modal: Modal::None,
            modal_error: None,
            confirm: None,
            revealed_pin: None,
            toasts: Vec::new(),
            capture: capture_ui.map(|dir| UiCapture {
                dir,
                pages: vec![
                    Page::Overview,
                    Page::Clients,
                    Page::Access,
                    Page::Logs,
                    Page::Compatibility,
                    Page::Settings,
                ],
                index: 0,
                frames: 0,
                requested: false,
                seeded: false,
                started: None,
            }),
            update,
        }
    }

    fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            kind,
            born: Instant::now(),
        });
    }

    fn error_toast(&mut self, text: impl Into<String>) {
        self.toast(ToastKind::Error, text);
    }

    fn ok_toast(&mut self, text: impl Into<String>) {
        self.toast(ToastKind::Success, text);
    }

    // ---------------------------------------------------------------- logic loop

    fn drain_logs(&mut self) {
        let entries = self.logs_hub.since(self.log_seq);
        if let Some(last) = entries.last() {
            self.log_seq = last.seq;
        }
        self.log_entries.extend(entries);
        if self.log_entries.len() > 4000 {
            let drop = self.log_entries.len() - 4000;
            self.log_entries.drain(0..drop);
        }
    }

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
                self.boot_error = Some(message.clone());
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
            self.pin = snapshot;
        }
        for prompt in prompts {
            if self.pending_prompt.is_some() {
                let _ = prompt.respond(ApprovalOutcome::Busy);
            } else {
                tracing::info!("pairing approval requested; showing server prompt");
                self.pending_prompt = Some(prompt);
                self.prompt_shown_at = Some(Instant::now());
                self.show_window(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Critical,
                ));
                ctx.request_repaint();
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

    fn update_tray_status(&mut self) {
        let status = if self.pending_prompt.is_some() {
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

    // Test-only UI capture harness (`--capture-ui DIR`). It renders each page
    // and asks eframe for a framebuffer screenshot, so visual verification works
    // even when the desktop session is locked.
    fn capture_step(&mut self, ctx: &egui::Context) {
        let Some(cap) = self.capture.as_mut() else {
            return;
        };
        let Some(server) = self.server.as_ref() else {
            return;
        };
        if !cap.seeded {
            let wait_ms = std::env::var("STREAMDECK_CAPTURE_WAIT_MS")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            if wait_ms > 0 {
                let started = *cap.started.get_or_insert_with(Instant::now);
                if started.elapsed() < Duration::from_millis(wait_ms) {
                    ctx.request_repaint_after(Duration::from_millis(120));
                    return;
                }
            }
            if server.access.is_empty() && std::env::var_os("STREAMDECK_CAPTURE_SEED").is_some() {
                if let Ok(pin) = PairingPin::new("246810".to_owned()) {
                    let _ = server.access.add(
                        "Galaxy S25",
                        ExpectedPlatform::Phone,
                        DeviceApproval::AskOnPc,
                        &pin,
                    );
                }
                if let Ok(pin) = PairingPin::new("135792".to_owned()) {
                    let _ = server.access.add(
                        "Office PC",
                        ExpectedPlatform::Pc,
                        DeviceApproval::Auto,
                        &pin,
                    );
                }
            }
            cap.seeded = true;
            self.page = cap.pages[0];
        }
        cap.frames += 1;
        let index = cap.index;
        let page = cap.pages[index];
        let path = cap
            .dir
            .join(format!("{}-{}.png", index + 1, page_file_name(page)));
        if !cap.requested {
            if cap.frames < 5 {
                ctx.request_repaint();
                return;
            }
            let callback_path = path.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |image| {
                    save_color_image(&image, &callback_path);
                }),
            ));
            cap.requested = true;
            cap.frames = 0;
            ctx.request_repaint_after(Duration::from_millis(60));
            return;
        }
        if path.exists() && cap.frames > 2 {
            if index + 1 >= cap.pages.len() {
                self.quit_app(ctx);
            } else {
                cap.index = index + 1;
                cap.requested = false;
                cap.frames = 0;
                self.page = cap.pages[cap.index];
                ctx.request_repaint();
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn quit_app(&mut self, ctx: &egui::Context) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        if let Some(prompt) = self.pending_prompt.take() {
            let _ = prompt.deny();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn persist_settings(&mut self) {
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
                    if self.pending_prompt.is_some() {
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
        let clients_badge = self.server.as_ref().map(|s| s.presence.len()).unwrap_or(0);
        let errors = self
            .log_entries
            .iter()
            .filter(|entry| entry.level == "error")
            .count();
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
            let entries = self.log_entries.clone();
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

    fn overview_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Control center",
            "Your server at a glance — live status, clients and recent activity.",
        );
        let Some(server) = self.server.as_ref() else {
            return;
        };
        let local_addr = server.local_addr.to_string();
        let fingerprint = server.fingerprint.clone();
        let server_name = server.identity.info().name.to_string();
        let server_id = server.server_id.to_string();
        let clients = server.presence.len();
        let access_len = server.access.len();
        let profile_count = server.profiles.state().profiles.len();
        let uptime = fmt_duration(server.started_at.elapsed());
        let phone_pinned = server.access.requires_device_pin(ClientPlatform::Android);
        let pc_pinned = server.access.requires_device_pin(ClientPlatform::Windows);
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
                        RichText::new(format!("{} · {}", server_name, local_addr))
                            .color(theme::TEXT)
                            .size(14.0),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("Server ID {}", server_id))
                            .size(11.5)
                            .color(theme::MUTED),
                    );
                    ui.label(
                        RichText::new(format!("TLS fingerprint {}", short_text(&fingerprint, 34)))
                            .size(11.5)
                            .color(theme::MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if ui.button("Copy address").clicked() {
                        ui.ctx().copy_text(local_addr.clone());
                    }
                    if ui.button("Copy fingerprint").clicked() {
                        ui.ctx().copy_text(fingerprint.clone());
                    }
                });
            });
        });
        ui.horizontal_wrapped(|ui| {
            stat_card(ui, "Connected clients", &clients.to_string(), theme::CYAN);
            stat_card(ui, "Access entries", &access_len.to_string(), theme::PURPLE);
            stat_card(ui, "Profiles", &profile_count.to_string(), theme::GREEN);
            stat_card(ui, "Server uptime", &uptime, theme::AMBER);
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Manage access & PINs").clicked() {
                self.page = Page::Access;
            }
            if ui.button("View clients").clicked() {
                self.page = Page::Clients;
            }
            if ui.button("Open logs").clicked() {
                self.page = Page::Logs;
            }
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.label(
                RichText::new("Access mode")
                    .strong()
                    .color(theme::TEXT)
                    .size(15.0),
            );
            if access_len == 0 {
                ui.label(RichText::new("No device PINs yet — legacy pairing settings apply to phones and PCs. Add a Phone or PC device PIN on Access & PINs to require it for that type.").color(theme::MUTED));
            } else {
                ui.label(
                    RichText::new(format!(
                        "Phone: {} · PC: {} · {} device PIN entr{}",
                        if phone_pinned {
                            "PIN required"
                        } else {
                            "legacy pairing"
                        },
                        if pc_pinned {
                            "PIN required"
                        } else {
                            "legacy pairing"
                        },
                        access_len,
                        if access_len == 1 { "y" } else { "ies" }
                    ))
                    .color(theme::TEXT),
                );
                ui.label(RichText::new("Device PIN entries apply only to their device type (or Any for both). A type without a matching entry keeps the legacy server setting.").color(theme::MUTED));
            }
        });
        // Recent activity from the captured log ring.
        let recent: Vec<UiLogEntry> = self
            .log_entries
            .iter()
            .filter(|entry| {
                entry.target.starts_with("streamdeck")
                    && matches!(entry.level.as_str(), "info" | "warn" | "error")
            })
            .rev()
            .take(7)
            .cloned()
            .collect();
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

    fn clients_page(&mut self, ui: &mut egui::Ui) {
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
        for client in &clients {
            let access_label = entries
                .iter()
                .find(|entry| entry.paired_client_id == Some(client.client_id))
                .map(|entry| entry.label.clone());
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
                        if let Some(label) = &access_label {
                            detail.push_str(&format!("  ·  access “{label}”"));
                        }
                        ui.label(RichText::new(detail).size(11.5).color(theme::FAINT));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Revoke & disconnect").color(theme::RED),
                                )
                                .fill(theme::RED_SOFT)
                                .stroke(Stroke::new(1.0, theme::RED))
                                .corner_radius(8),
                            )
                            .clicked()
                        {
                            self.confirm = Some(ConfirmAction::RevokeClient {
                                id: client.client_id,
                                name: client.name.clone(),
                            });
                        }
                        pill(ui, "Connected", theme::GREEN, theme::GREEN_SOFT);
                    });
                });
            });
        }
        ui.add_space(10.0);
        ui.label(
            RichText::new("Paired devices")
                .strong()
                .size(16.0)
                .color(theme::TEXT),
        );
        ui.label(RichText::new("Tokens stored on the PC. Revoking removes the token and unlinks its access entry (if any).").size(12.0).color(theme::MUTED));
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
            let label = connected
                .map(|client| client.name.clone())
                .unwrap_or_else(|| record.name.to_string());
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(label.clone()).strong().color(theme::TEXT));
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  paired {}  ·  {}",
                                short_id(&record.client_id),
                                fmt_timestamp(record.paired_at_ms.as_u64()),
                                if connected.is_some() {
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
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Revoke pairing").color(theme::RED),
                                )
                                .fill(theme::RED_SOFT)
                                .stroke(Stroke::new(1.0, theme::RED))
                                .corner_radius(8),
                            )
                            .clicked()
                        {
                            self.confirm = Some(ConfirmAction::RevokeClient {
                                id: record.client_id,
                                name: label.clone(),
                            });
                        }
                        if connected.is_some() {
                            pill(ui, "Connected", theme::GREEN, theme::GREEN_SOFT);
                        } else {
                            pill(ui, "Offline", theme::MUTED, theme::soft(theme::MUTED));
                        }
                    });
                });
            });
        }
    }

    fn access_page(&mut self, ui: &mut egui::Ui) {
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
        if let Some(revealed) = self.revealed_pin.clone() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("PIN for “{}”", revealed.label)).strong().size(15.0).color(theme::AMBER));
                        ui.label(RichText::new("This PIN is shown once. Store it now; only a hash is saved on the PC.").size(12.0).color(theme::MUTED));
                        ui.label(RichText::new(&revealed.pin).monospace().size(32.0).strong().color(theme::TEXT));
                    });
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if ui.button("Dismiss").clicked() {
                            self.revealed_pin = None;
                        }
                        if ui.button("Copy PIN").clicked() {
                            ui.ctx().copy_text(revealed.pin.clone());
                        }
                    });
                });
            });
        }
        card(ui, |ui| {
            if phone_pinned || pc_pinned {
                ui.label(
                    RichText::new("PIN access is scoped by device type")
                        .strong()
                        .size(16.0)
                        .color(theme::CYAN),
                );
                ui.label(RichText::new("A Phone PIN applies only to Android/iOS. A PC PIN applies only to Windows/macOS/Linux. An Any entry applies to both. A type with no matching entry keeps the legacy server setting.").color(theme::MUTED));
                ui.add_space(4.0);
                policy_row(ui, "Phone", phone_pinned, phone_slots, phone_enabled);
                policy_row(ui, "PC", pc_pinned, pc_slots, pc_enabled);
            }
            let has_legacy = !phone_pinned || !pc_pinned;
            if has_legacy {
                if phone_pinned || pc_pinned {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                let scope = match (phone_pinned, pc_pinned) {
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
                let mode_label = match self.server.as_ref().map(|s| s.config_pairing_mode) {
                    Some(streamdeck_protocol::PairingMode::Pin) => "PIN required",
                    Some(streamdeck_protocol::PairingMode::Disabled) => {
                        "No PIN (trusted-LAN / disabled)"
                    }
                    None => "Unknown",
                };
                ui.label(
                    RichText::new(format!("Legacy pairing setting: {}", mode_label))
                        .color(theme::MUTED),
                );
                let approval_label = match self.server.as_ref().map(|s| s.config_pairing_approval) {
                    Some(streamdeck_server::config::PairingApproval::Auto) => "Auto",
                    Some(streamdeck_server::config::PairingApproval::Console) => "Ask on PC",
                    None => "Unknown",
                };
                ui.label(
                    RichText::new(format!("Legacy approval: {}", approval_label))
                        .color(theme::MUTED),
                );
                if let Some(pin) = self.pin.pin.clone() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&pin)
                                .monospace()
                                .size(27.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                        let expiry = if self.pin.fixed {
                            "Fixed PIN".to_owned()
                        } else {
                            format!("Rotates in {} s", self.pin.remaining_secs.unwrap_or(0))
                        };
                        ui.label(RichText::new(expiry).size(12.0).color(theme::MUTED));
                    });
                } else {
                    ui.label(RichText::new(format!("Legacy pairing is disabled for {scope}. Those clients connect without a PIN; add a device PIN for that type if you want to require one.")).color(theme::TEXT));
                }
                ui.label(RichText::new("Device PIN entries apply only to their matching type; existing paired devices keep working.").size(12.0).color(theme::FAINT));
            }
        });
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
                self.new_device = AddForm::default();
                self.modal_error = None;
                self.modal = Modal::AddDevice;
            }
            ui.label(
                RichText::new("PINs are 6 digits and stored as Argon2id hashes.")
                    .size(12.0)
                    .color(theme::FAINT),
            );
        });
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
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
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
                                pill(ui, "Ask on PC", theme::AMBER, theme::AMBER_SOFT)
                            }
                            DeviceApproval::Auto => {
                                pill(ui, "Auto-approve", theme::PURPLE, theme::PURPLE_SOFT)
                            }
                        }
                        if entry.enabled {
                            pill(ui, "Enabled", theme::GREEN, theme::GREEN_SOFT);
                        } else {
                            pill(ui, "Disabled", theme::MUTED, theme::soft(theme::MUTED));
                        }
                    });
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
                        meta.push_str(&format!(" · last paired {}", fmt_timestamp(last.as_u64())));
                    }
                    ui.label(RichText::new(meta).size(11.0).color(theme::FAINT));
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Delete").color(theme::RED))
                                .fill(theme::RED_SOFT)
                                .stroke(Stroke::new(1.0, theme::RED_SOFT))
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        self.confirm = Some(ConfirmAction::DeleteAccess {
                            id: entry.id,
                            label: entry.label.clone(),
                        });
                    }
                    let toggle = if entry.enabled { "Disable" } else { "Enable" };
                    let toggle_response = ui.button(toggle).on_hover_text(if entry.enabled {
                        "Disable this PIN: revoke and disconnect the linked device; it must pair again after re-enabling"
                    } else {
                        "Enable this PIN so the device can pair again"
                    });
                    if toggle_response.clicked() {
                        let enabled = !entry.enabled;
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
                                    let had_token =
                                        server.paired.remove(&client_id).unwrap_or(false);
                                    let _ = server.access.unlink_client(&client_id);
                                    revoked =
                                        had_token || server.presence.disconnect(&client_id);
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
                    match entry.approval {
                        DeviceApproval::AskOnPc => {
                            if ui.button("Set auto").clicked() {
                                match self
                                    .server
                                    .as_ref()
                                    .map(|s| s.access.set_approval(entry.id, DeviceApproval::Auto))
                                {
                                    Some(Ok(())) => self.ok_toast(format!(
                                        "“{}” will auto-approve its PIN",
                                        entry.label
                                    )),
                                    Some(Err(error)) => self.error_toast(error.to_string()),
                                    None => {}
                                }
                            }
                        }
                        DeviceApproval::Auto => {
                            if ui.button("Set ask").clicked() {
                                match self.server.as_ref().map(|s| {
                                    s.access.set_approval(entry.id, DeviceApproval::AskOnPc)
                                }) {
                                    Some(Ok(())) => self
                                        .ok_toast(format!("“{}” will ask on this PC", entry.label)),
                                    Some(Err(error)) => self.error_toast(error.to_string()),
                                    None => {}
                                }
                            }
                        }
                    }
                    if ui.button("Change PIN").clicked() {
                        self.pin_form_open(entry);
                    }
                });
            });
        });
        ui.add_space(2.0);
    }

    fn pin_form_open(&mut self, entry: &DeviceAccessEntry) {
        self.modal = Modal::ChangePin(PinForm {
            entry_id: entry.id,
            label: entry.label.clone(),
            pin: random_device_pin(),
            expected_platform: entry.expected_platform,
        });
        self.modal_error = None;
    }

    /// Log out every device affected by a newly set/changed PIN scope.
    ///
    /// Connected clients are matched by their reported platform; offline paired
    /// clients are matched through a linked access entry whose scope overlaps.
    /// Each target loses its bearer token, any access link and its live session,
    /// so it must pair again with the PIN.
    fn logout_access_scope(&mut self, scope: ExpectedPlatform) -> (usize, usize) {
        let Some(server) = self.server.as_ref() else {
            return (0, 0);
        };
        let mut targets: Vec<ClientId> = Vec::new();
        for client in server.presence.snapshot() {
            if let Some(platform) = client_platform_from_label(&client.platform)
                && scope.matches(platform)
                && !targets.contains(&client.client_id)
            {
                targets.push(client.client_id);
            }
        }
        for entry in server.access.snapshot() {
            if scopes_overlap(entry.expected_platform, scope)
                && let Some(client_id) = entry.paired_client_id
                && !targets.contains(&client_id)
            {
                targets.push(client_id);
            }
        }
        let mut revoked = 0;
        let mut disconnected = 0;
        for client_id in targets {
            if server.paired.remove(&client_id).unwrap_or(false) {
                revoked += 1;
            }
            let _ = server.access.unlink_client(&client_id);
            if server.presence.disconnect(&client_id) {
                disconnected += 1;
            }
        }
        tracing::info!(
            scope = ?scope,
            revoked,
            disconnected,
            "setting a device PIN logged out matching devices"
        );
        (revoked, disconnected)
    }

    fn logs_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Live logs",
            "Real-time tracing from the server core. Pause following while you read; the file log keeps recording.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Search").size(12.0).color(theme::MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut self.log_query)
                    .hint_text("filter text, target, message…")
                    .desired_width(260.0),
            );
            ui.toggle_value(
                &mut self.show_error,
                RichText::new("ERROR").color(theme::RED),
            );
            ui.toggle_value(
                &mut self.show_warn,
                RichText::new("WARN").color(theme::AMBER),
            );
            ui.toggle_value(
                &mut self.show_info,
                RichText::new("INFO").color(theme::CYAN),
            );
            ui.toggle_value(
                &mut self.show_debug,
                RichText::new("DEBUG").color(theme::MUTED),
            );
            ui.checkbox(&mut self.log_follow, "Auto-follow");
        });
        ui.horizontal(|ui| {
            let total = self.log_entries.len();
            ui.label(
                RichText::new(format!("{total} captured lines · newest at bottom"))
                    .size(11.5)
                    .color(theme::FAINT),
            );
            if ui.button("Copy visible").clicked() {
                let text = self
                    .filtered_logs()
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
                self.log_entries.clear();
                self.log_seq = self.logs_hub.latest_seq();
                self.toast(ToastKind::Info, "Log view cleared (file log untouched)");
            }
            if ui.button("Open log folder").clicked() {
                let path = self.data_dir.join("logs");
                open_folder(&path);
            }
        });
        ui.add_space(6.0);
        let filtered = self.filtered_logs();
        let recent: Vec<UiLogEntry> = filtered
            .into_iter()
            .rev()
            .take(1200)
            .rev()
            .cloned()
            .collect();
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
                    .stick_to_bottom(self.log_follow)
                    .show(ui, |ui| {
                        if recent.is_empty() {
                            ui.label(
                                RichText::new("No log lines match the current filter.")
                                    .color(theme::MUTED),
                            );
                        }
                        for entry in &recent {
                            log_line(ui, entry);
                        }
                    });
            });
    }

    fn filtered_logs(&self) -> Vec<&UiLogEntry> {
        let query = self.log_query.trim().to_lowercase();
        self.log_entries
            .iter()
            .filter(|entry| {
                let shown = match entry.level.as_str() {
                    "error" => self.show_error,
                    "warn" => self.show_warn,
                    "info" | "notice" => self.show_info,
                    _ => self.show_debug,
                };
                shown
                    && (query.is_empty()
                        || entry.message.to_lowercase().contains(&query)
                        || entry.target.to_lowercase().contains(&query))
            })
            .collect()
    }

    fn compatibility_page(&mut self, ui: &mut egui::Ui) {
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
                    PROTOCOL_VERSION
                ))
                .color(theme::TEXT),
            );
            ui.label(RichText::new(format!("Minimum compatible client app version: {MIN_CLIENT_VERSION} (protocol v{PROTOCOL_VERSION}). A different protocol version is rejected at Hello.")).color(theme::MUTED));
        });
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
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.label(
                RichText::new("Connected clients")
                    .strong()
                    .size(16.0)
                    .color(theme::TEXT),
            );
            if clients.is_empty() {
                ui.label(
                    RichText::new("No clients connected to check right now.").color(theme::MUTED),
                );
            }
            for client in &clients {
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
                    if client.protocol_version == PROTOCOL_VERSION
                        && semver_at_least(&client.app_version, MIN_CLIENT_VERSION)
                    {
                        pill(ui, "Compatible", theme::GREEN, theme::GREEN_SOFT);
                    } else {
                        pill(ui, "Update needed", theme::RED, theme::RED_SOFT);
                    }
                });
            }
        });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        page_title(
            ui,
            "Settings",
            "Window, background and startup preferences for this PC.",
        );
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
                    &mut self.settings.close_to_tray,
                    "Closing the window hides it to the tray",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.settings.minimize_to_tray,
                    "Minimizing sends it to the tray",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut self.settings.start_minimized,
                    "Start minimized to the tray",
                )
                .changed();
            ui.label(RichText::new("The server keeps accepting clients and running actions while the window is hidden. Use the tray icon to reopen it or quit.").size(12.0).color(theme::MUTED));
        });
        if changed {
            self.persist_settings();
        }
        if cfg!(windows) {
            let mut start_with_windows = self.settings.start_with_windows;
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
            if toggle {
                match settings::set_start_with_windows(start_with_windows) {
                    Ok(()) => {
                        self.settings.start_with_windows = start_with_windows;
                        self.persist_settings();
                        self.ok_toast(if start_with_windows {
                            "Start with Windows enabled"
                        } else {
                            "Start with Windows disabled"
                        });
                    }
                    Err(error) => {
                        self.error_toast(format!("Could not update startup shortcut: {error}"))
                    }
                }
            }
        }
        card(ui, |ui| {
            ui.label(
                RichText::new("Paths")
                    .strong()
                    .size(16.0)
                    .color(theme::TEXT),
            );
            path_row(ui, "Config", &self.config_path, true);
            path_row(ui, "Data", &self.data_dir, true);
            path_row(
                ui,
                "Server log",
                &self.data_dir.join("logs").join("server.log"),
                false,
            );
        });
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
                    self.server
                        .as_ref()
                        .map(|s| s.server_id.to_string())
                        .unwrap_or_else(|| "—".to_owned())
                ))
                .color(theme::MUTED),
            );
            ui.label(RichText::new("Server core, headless CLI and native UI share config, data, identity and pairings.").size(12.0).color(theme::MUTED));
        });
    }

    // --------------------------------------------------------------- dialogs/modals

    fn modals(&mut self, ctx: &egui::Context) {
        let pending = self.pending_prompt.is_some();
        if pending {
            let mut approve = false;
            let mut deny = false;
            let summary = self
                .pending_prompt
                .as_ref()
                .map(|prompt| prompt.summary.clone())
                .unwrap_or_default();
            egui::Window::new("Pairing request")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(500.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(RichText::new("A device wants to pair").size(19.0).strong().color(theme::AMBER));
                    ui.add_space(4.0);
                    ui.label(RichText::new(&summary).color(theme::TEXT));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Approving issues a device token and links this client to the matching access entry. Only approve devices you recognise.").size(12.0).color(theme::MUTED));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Deny").clicked() {
                            deny = true;
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("✓ Approve").strong().color(theme::BG)).fill(theme::GREEN).corner_radius(8))
                            .clicked()
                        {
                            approve = true;
                        }
                    });
                });
            if deny || approve {
                if let Some(prompt) = self.pending_prompt.take() {
                    let answered = if approve {
                        prompt.approve()
                    } else {
                        prompt.deny()
                    };
                    if answered {
                        self.ok_toast(if approve {
                            "Pairing approved"
                        } else {
                            "Pairing denied"
                        });
                    } else {
                        self.toast(ToastKind::Info, "That pairing request already timed out");
                    }
                }
                self.prompt_shown_at = None;
            }
        }
        match &self.modal {
            Modal::AddDevice => self.add_device_modal(ctx),
            Modal::ChangePin(_) => self.change_pin_modal(ctx),
            Modal::None => {}
        }
        if self.confirm.is_some() && matches!(self.modal, Modal::None) {
            self.confirm_modal(ctx);
        }
    }

    fn add_device_modal(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut submit = false;
        egui::Window::new("Add device PIN")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(480.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("A new access entry")
                        .size(18.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(
                    RichText::new(
                        "Name the device, choose what kind it is and give it a unique 6-digit PIN.",
                    )
                    .size(12.0)
                    .color(theme::MUTED),
                );
                ui.add_space(6.0);
                ui.label("Device name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_device.label)
                        .hint_text("My phone")
                        .desired_width(f32::INFINITY),
                );
                ui.label("Device type");
                egui::ComboBox::from_id_salt("add_device_platform")
                    .selected_text(self.new_device.platform.label())
                    .show_ui(ui, |ui| {
                        for platform in [
                            ExpectedPlatform::Any,
                            ExpectedPlatform::Phone,
                            ExpectedPlatform::Pc,
                        ] {
                            ui.selectable_value(
                                &mut self.new_device.platform,
                                platform,
                                platform.label(),
                            );
                        }
                    });
                // Explicit approval controls (cannot derive Eq on checkbox value directly).
                let mut ask = self.new_device.approval == DeviceApproval::AskOnPc;
                if ui
                    .checkbox(&mut ask, "Ask me on this PC before pairing (recommended)")
                    .changed()
                {
                    self.new_device.approval = if ask {
                        DeviceApproval::AskOnPc
                    } else {
                        DeviceApproval::Auto
                    };
                }
                ui.add_space(4.0);
                ui.label("6-digit PIN");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_device.pin)
                            .hint_text("000000")
                            .desired_width(130.0)
                            .char_limit(6),
                    );
                    if ui.button("Generate").clicked() {
                        self.new_device.pin = random_device_pin();
                    }
                });
                if let Some(error) = &self.modal_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(error).color(theme::RED));
                }
                ui.add_space(2.0);
                ui.label(RichText::new("Setting this PIN logs out matching connected devices (and revokes their tokens); they must pair again with this PIN. Other device types are not affected.").size(11.5).color(theme::AMBER));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Add device").strong().color(theme::BG),
                            )
                            .fill(theme::CYAN)
                            .corner_radius(8),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                });
            });
        if close {
            self.modal = Modal::None;
            self.modal_error = None;
        }
        if submit {
            let label = self.new_device.label.trim().to_owned();
            let pin_ok = PairingPin::new(self.new_device.pin.trim().to_owned()).is_ok();
            if label.is_empty() {
                self.modal_error = Some("Enter a device name.".to_owned());
            } else if !pin_ok {
                self.modal_error = Some("PIN must be exactly 6 digits.".to_owned());
            } else {
                match PairingPin::new(self.new_device.pin.trim().to_owned()) {
                    Ok(pin) => match self.server.as_ref().map(|s| {
                        s.access.add(
                            &label,
                            self.new_device.platform,
                            self.new_device.approval,
                            &pin,
                        )
                    }) {
                        Some(Ok(entry)) => {
                            let (revoked, disconnected) =
                                self.logout_access_scope(entry.expected_platform);
                            self.revealed_pin = Some(RevealedPin {
                                label: label.clone(),
                                pin: self.new_device.pin.trim().to_owned(),
                            });
                            self.modal = Modal::None;
                            self.modal_error = None;
                            let logged_out = disconnected.max(revoked);
                            let suffix = if logged_out > 0 {
                                format!(
                                    " Logged out {} matching {}; they must pair with this PIN.",
                                    logged_out,
                                    if logged_out == 1 { "device" } else { "devices" }
                                )
                            } else {
                                " Existing sessions of this type are now required to log in with a PIN."
                                    .to_owned()
                            };
                            self.ok_toast(format!("Added device PIN for “{label}”.{suffix}"));
                        }
                        Some(Err(error)) => self.modal_error = Some(error.to_string()),
                        None => {}
                    },
                    Err(error) => self.modal_error = Some(error.to_string()),
                }
            }
        }
    }

    fn change_pin_modal(&mut self, ctx: &egui::Context) {
        let Some(PinForm {
            entry_id,
            label,
            pin,
            expected_platform,
        }) = (match &mut self.modal {
            Modal::ChangePin(form) => Some(form),
            _ => None,
        })
        else {
            return;
        };
        let entry_id = *entry_id;
        let label = label.clone();
        let expected_platform = *expected_platform;
        let mut pin_value = pin.clone();
        let mut close = false;
        let mut submit = false;
        let mut generate = false;
        egui::Window::new("Change PIN")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(460.0, 0.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("New PIN for “{label}”")).size(18.0).strong().color(theme::TEXT));
                ui.label(RichText::new("The old PIN stops working immediately. Connected devices of this type are logged out and their tokens revoked; they must pair again with the new PIN.").size(12.0).color(theme::AMBER));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut pin_value).hint_text("000000").desired_width(130.0).char_limit(6));
                    if ui.button("Generate").clicked() {
                        generate = true;
                    }
                });
                if let Some(error) = &self.modal_error {
                    ui.label(RichText::new(error).color(theme::RED));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("Change PIN").strong().color(theme::BG)).fill(theme::CYAN).corner_radius(8))
                        .clicked()
                    {
                        submit = true;
                    }
                });
            });
        if generate {
            pin_value = random_device_pin();
        }
        if let Modal::ChangePin(form) = &mut self.modal {
            form.pin = pin_value.clone();
        }
        if close {
            self.modal = Modal::None;
            self.modal_error = None;
        }
        if submit {
            match PairingPin::new(pin_value.trim().to_owned()) {
                Ok(pin) => {
                    let result = self
                        .server
                        .as_ref()
                        .map(|s| s.access.rotate_pin(entry_id, &pin));
                    match result {
                        Some(Ok(previous)) => {
                            if let Some(client_id) = previous {
                                if let Some(server) = self.server.as_ref() {
                                    let _ = server.paired.remove(&client_id);
                                    let _ = server.access.unlink_client(&client_id);
                                    server.presence.disconnect(&client_id);
                                }
                            }
                            let (revoked, disconnected) =
                                self.logout_access_scope(expected_platform);
                            self.revealed_pin = Some(RevealedPin {
                                label: label.clone(),
                                pin: pin_value.trim().to_owned(),
                            });
                            self.modal = Modal::None;
                            self.modal_error = None;
                            let logged_out = disconnected.max(revoked);
                            let suffix = if logged_out > 0 {
                                format!(
                                    " Logged out {} matching device{}; pair again with the new PIN.",
                                    logged_out,
                                    if logged_out == 1 { "" } else { "s" }
                                )
                            } else {
                                String::new()
                            };
                            self.ok_toast(format!("PIN changed for “{label}”.{suffix}"));
                        }
                        Some(Err(error)) => self.modal_error = Some(error.to_string()),
                        None => {}
                    }
                }
                Err(error) => self.modal_error = Some(error.to_string()),
            }
        }
    }

    fn confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm.as_ref().cloned() else {
            return;
        };
        let (title, text) = match &action {
            ConfirmAction::RevokeClient { name, .. } => (
                "Revoke pairing?".to_owned(),
                format!(
                    "Remove the paired token for “{name}”, unlink its access entry and disconnect it. It will need to pair again with a valid PIN.",
                ),
            ),
            ConfirmAction::DeleteAccess { label, .. } => (
                "Delete access entry?".to_owned(),
                format!(
                    "Delete the PIN entry for “{label}” and revoke any linked device's token. If no entries remain for that device type, its legacy pairing setting applies again.",
                ),
            ),
        };
        let mut close = false;
        let mut confirm = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(460.0, 0.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(text).color(theme::TEXT));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Confirm").strong().color(theme::BG))
                                .fill(theme::RED)
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                });
            });
        if close {
            self.confirm = None;
            self.modal = Modal::None;
        }
        if confirm {
            match action {
                ConfirmAction::RevokeClient { id, name } => {
                    if let Some(server) = self.server.as_ref() {
                        let _ = server.paired.remove(&id);
                        let _ = server.access.unlink_client(&id);
                        server.presence.disconnect(&id);
                        self.ok_toast(format!("Revoked pairing for “{name}”"));
                    }
                }
                ConfirmAction::DeleteAccess { id, label } => {
                    let result = self.server.as_ref().map(|s| s.access.remove(id));
                    match result {
                        Some(Ok(previous)) => {
                            if let Some(client_id) = previous {
                                if let Some(server) = self.server.as_ref() {
                                    let _ = server.paired.remove(&client_id);
                                    server.presence.disconnect(&client_id);
                                }
                            }
                            self.ok_toast(format!("Deleted access entry “{label}”"));
                        }
                        Some(Err(error)) => self.error_toast(error.to_string()),
                        None => {}
                    }
                }
            }
            self.confirm = None;
            self.modal = Modal::None;
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        self.toasts
            .retain(|toast| toast.born.elapsed() < Duration::from_secs(5));
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::unique("streamdeck_toasts"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                for toast in &self.toasts {
                    let (fg, bg) = match toast.kind {
                        ToastKind::Success => (theme::GREEN, theme::GREEN_SOFT),
                        ToastKind::Error => (theme::RED, theme::RED_SOFT),
                        ToastKind::Info => (theme::CYAN, theme::CYAN_SOFT),
                    };
                    egui::Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(1.0, fg))
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&toast.text).color(theme::TEXT));
                        });
                }
            });
    }
}

impl eframe::App for ServerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_logs();
        self.poll_server(ctx);
        self.poll_tray(ctx);
        self.capture_step(ctx);
        let show_request = self.data_dir.join("server_app.show.request");
        if show_request.exists() {
            let _ = std::fs::remove_file(&show_request);
            self.show_window(ctx);
        }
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
        self.modals(&ctx);
        self.toasts(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(prompt) = self.pending_prompt.take() {
            let _ = prompt.deny();
        }
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.stop();
        }
    }
}

fn path_row(ui: &mut egui::Ui, label: &str, path: &Path, folder: bool) {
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

fn open_folder(path: &Path) {
    if !path.exists() {
        return;
    }
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    let _ = command.arg(path).spawn();
}

fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(30))
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(fg));
        });
}

fn page_title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(25.0).strong().color(theme::TEXT));
    ui.label(RichText::new(subtitle).size(13.0).color(theme::MUTED));
    ui.add_space(10.0);
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui);
    });
    ui.add_space(8.0);
}

fn stat_card(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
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

fn platform_pill(ui: &mut egui::Ui, platform: &str) {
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

fn log_line(ui: &mut egui::Ui, entry: &UiLogEntry) {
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

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn policy_row(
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

fn platform_label(platform: &str) -> &'static str {
    match platform {
        "android" => "Android",
        "ios" => "iOS",
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        _ => "Other",
    }
}

fn client_platform_from_label(label: &str) -> Option<ClientPlatform> {
    match label.to_ascii_lowercase().as_str() {
        "android" => Some(ClientPlatform::Android),
        "ios" => Some(ClientPlatform::Ios),
        "windows" => Some(ClientPlatform::Windows),
        "macos" => Some(ClientPlatform::Macos),
        "linux" => Some(ClientPlatform::Linux),
        "other" => Some(ClientPlatform::Other),
        _ => None,
    }
}

fn scopes_overlap(left: ExpectedPlatform, right: ExpectedPlatform) -> bool {
    left == ExpectedPlatform::Any || right == ExpectedPlatform::Any || left == right
}

fn short_id(id: &ClientId) -> String {
    let text = id.to_string();
    text.chars().take(8).collect::<String>()
}

fn short_text(value: &str, max: usize) -> String {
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

fn fmt_time(timestamp_ms: u64) -> String {
    chrono::Local
        .timestamp_millis_opt(i64::try_from(timestamp_ms).unwrap_or(i64::MAX))
        .single()
        .map_or_else(
            || "--:--:--".to_owned(),
            |time| time.format("%H:%M:%S").to_string(),
        )
}

fn fmt_timestamp(timestamp_ms: u64) -> String {
    chrono::Local
        .timestamp_millis_opt(i64::try_from(timestamp_ms).unwrap_or(i64::MAX))
        .single()
        .map_or_else(
            || "unknown time".to_owned(),
            |time| time.format("%d %b %Y, %H:%M:%S").to_string(),
        )
}

fn fmt_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    if total < 60 {
        format!("{total}s")
    } else if total < 3600 {
        format!("{}m {:02}s", total / 60, total % 60)
    } else {
        format!("{}h {:02}m", total / 3600, (total % 3600) / 60)
    }
}

fn semver_at_least(version: &str, minimum: &str) -> bool {
    fn parse(value: &str) -> Option<(u64, u64, u64)> {
        let mut parts = value.trim().trim_start_matches('v').split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        Some((major, minor, patch))
    }
    match (parse(version), parse(minimum)) {
        (Some(v), Some(m)) => v >= m,
        _ => false,
    }
}

fn page_file_name(page: Page) -> &'static str {
    match page {
        Page::Overview => "overview",
        Page::Clients => "clients",
        Page::Access => "access",
        Page::Logs => "logs",
        Page::Compatibility => "compatibility",
        Page::Settings => "settings",
    }
}

fn save_color_image(image: &egui::ColorImage, path: &Path) {
    let [width, height] = image.resolution();
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in image.pixels() {
        let [red, green, blue, alpha] = pixel.to_srgba_unmultiplied();
        rgba.extend_from_slice(&[red, green, blue, alpha]);
    }
    if let Err(error) = image::save_buffer(
        path,
        &rgba,
        u32::try_from(width).unwrap_or(u32::MAX),
        u32::try_from(height).unwrap_or(u32::MAX),
        image::ColorType::Rgba8,
    ) {
        tracing::error!(path = %path.display(), %error, "screenshot save failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_compatibility_checks() {
        assert!(semver_at_least("0.3.0", "0.3.0"));
        assert!(semver_at_least("0.4.0", "0.3.0"));
        assert!(semver_at_least("1.0.0", "0.9.9"));
        assert!(!semver_at_least("0.2.9", "0.3.0"));
        assert!(!semver_at_least("not-a-version", "0.3.0"));
    }

    #[test]
    fn duration_formatting_for_ui() {
        assert_eq!(fmt_duration(Duration::from_secs(42)), "42s");
        assert_eq!(fmt_duration(Duration::from_secs(125)), "2m 05s");
        assert_eq!(fmt_duration(Duration::from_secs(3720)), "1h 02m");
    }
}
