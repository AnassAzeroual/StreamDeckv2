//! Test-only UI capture harness (`--capture-ui DIR`).
//!
//! Renders each page and asks eframe for a framebuffer screenshot so visual
//! verification works even when the desktop session is locked. The harness is
//! inert unless the hidden `--capture-ui` flag was passed at startup.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use streamdeck_protocol::PairingPin;
use streamdeck_server::access::{DeviceApproval, ExpectedPlatform};

use crate::{app::ServerApp, runtime::UiServer, state::Page};

/// State of a running `--capture-ui` pass.
pub(crate) struct Capture {
    dir: PathBuf,
    pages: Vec<Page>,
    index: usize,
    frames: u32,
    requested: bool,
    seeded: bool,
    first_run: bool,
    started: Option<Instant>,
}

impl Capture {
    pub(crate) fn new(dir: PathBuf) -> Self {
        let first_run = std::env::var_os("STREAMDECK_CAPTURE_FIRST_RUN").is_some();
        Self {
            dir,
            pages: if first_run {
                vec![Page::Overview]
            } else {
                vec![
                    Page::Overview,
                    Page::Clients,
                    Page::Access,
                    Page::Logs,
                    Page::Compatibility,
                    Page::Settings,
                ]
            },
            index: 0,
            frames: 0,
            requested: false,
            seeded: false,
            first_run,
            started: None,
        }
    }

    /// Test-only mode that captures the first-run pairing screen instead of
    /// hiding it behind the normal dashboard capture pages.
    pub(crate) fn is_first_run(&self) -> bool {
        self.first_run
    }
}

/// Drive the capture state machine for one UI frame. Normal runs never enter
/// this function because [`ServerApp::logic`] only calls it while a capture
/// pass is active.
pub(crate) fn step(app: &mut ServerApp, ctx: &egui::Context) {
    let Some(cap) = app.capture.as_mut() else {
        return;
    };
    let Some(server) = app.server.as_ref() else {
        return;
    };
    if !cap.seeded {
        if waiting_for_settle(cap, ctx) {
            return;
        }
        if server.access.is_empty() && std::env::var_os("STREAMDECK_CAPTURE_SEED").is_some() {
            seed_demo_access(server);
        }
        cap.seeded = true;
        app.page = cap.pages[0];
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
            app.quit_app(ctx);
        } else {
            cap.index = index + 1;
            cap.requested = false;
            cap.frames = 0;
            app.page = cap.pages[cap.index];
            ctx.request_repaint();
        }
    } else {
        ctx.request_repaint_after(Duration::from_millis(60));
    }
}

/// Returns `true` while the optional `STREAMDECK_CAPTURE_WAIT_MS` settle period
/// is still counting down.
fn waiting_for_settle(cap: &mut Capture, ctx: &egui::Context) -> bool {
    let wait_ms = std::env::var("STREAMDECK_CAPTURE_WAIT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    if wait_ms == 0 {
        return false;
    }
    let started = *cap.started.get_or_insert_with(Instant::now);
    if started.elapsed() < Duration::from_millis(wait_ms) {
        ctx.request_repaint_after(Duration::from_millis(120));
        return true;
    }
    false
}

/// Optionally seed two demo access entries for visual capture runs.
fn seed_demo_access(server: &UiServer) {
    if let Ok(pin) = PairingPin::new("246810".to_owned())
        && let Err(error) = server.access.add(
            "Galaxy S25",
            ExpectedPlatform::Phone,
            DeviceApproval::AskOnPc,
            &pin,
        )
    {
        tracing::warn!(%error, "could not seed demo phone access entry for capture");
    }
    if let Ok(pin) = PairingPin::new("135792".to_owned())
        && let Err(error) = server.access.add(
            "Office PC",
            ExpectedPlatform::Pc,
            DeviceApproval::Auto,
            &pin,
        )
    {
        tracing::warn!(%error, "could not seed demo PC access entry for capture");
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
