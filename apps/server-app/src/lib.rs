//! StreamDeck Server native desktop app library (egui/eframe).
//!
//! A pure-Rust control center around the existing `streamdeck-server` library:
//! system tray/background operation, live logs, connected clients, per-device
//! PIN access and version compatibility.

#![forbid(unsafe_code)]
#![allow(clippy::doc_markdown)]
#![allow(unreachable_pub)]

#[cfg(target_os = "macos")]
mod accessibility;
mod app;
mod capture;
mod icon;
mod modals;
mod pages;
mod runtime;
mod settings;
mod state;
mod theme;
mod tray;
mod update;
mod widgets;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use clap::Parser;
use streamdeck_server::{data::resolve_data_dir, logging::LogHub, runtime::DEFAULT_CONFIG_PATH};

use crate::app::{ServerApp, ServerAppDeps};

/// Native StreamDeck Server control center.
///
/// Boolean CLI flags map directly to switches; an enum or bitfield would
/// obscure clap's flat argument API and conflict rules.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Parser)]
#[command(
    name = "streamdeck-server-app",
    version,
    about = "StreamDeck Server native desktop app"
)]
struct Args {
    /// Server TOML configuration file (defaults to server.toml next to the exe).
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    /// Data directory for identity, certificates, pairings, device PINs, profiles and logs.
    #[arg(long, value_name = "PATH")]
    data_dir: Option<PathBuf>,

    /// Start hidden in the notification-area tray.
    #[arg(long)]
    minimized: bool,

    /// Test hook: render every page and save eframe screenshots into DIR, then quit.
    #[arg(long, hide = true, value_name = "DIR")]
    capture_ui: Option<PathBuf>,

    /// Windows: install this GUI app (and the headless CLI) for the current user.
    #[arg(long, conflicts_with = "uninstall")]
    install: bool,

    /// With `--install`, do not start the app after installing.
    #[arg(long, requires = "install")]
    no_start: bool,

    /// Windows: remove the installed app, shortcuts and startup entry (keeps data by default).
    #[arg(long, conflicts_with = "install")]
    uninstall: bool,

    /// With `--uninstall`, also remove installed data and scripts.
    #[arg(long, requires = "uninstall")]
    purge_data: bool,
}

fn default_config_path() -> PathBuf {
    let cwd = PathBuf::from(DEFAULT_CONFIG_PATH);
    if cwd.exists() {
        return cwd;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [
            dir.join("server.toml"),
            dir.join("config").join("server.toml"),
        ] {
            if candidate.exists() {
                return candidate;
            }
        }
    }
    cwd
}

/// A downloaded release asset (`streamDeckv2-server-windows-64-<version>.exe`)
/// double-clicked from Downloads/Desktop should install itself, not run as an
/// unconfigured portable app that fails looking for `config/server.toml`.
///
/// Never triggers for the installed executable (whose name is
/// `streamdeck-server.exe`), dev builds (`streamdeck-server-app.exe`),
/// screenshot tests, explicit CLI flags, or a portable setup with a config file
/// next to it.
#[cfg(windows)]
fn should_auto_install(args: &Args, config_path: &Path) -> bool {
    if args.install
        || args.uninstall
        || args.minimized
        || args.config.is_some()
        || args.data_dir.is_some()
        || args.capture_ui.is_some()
        || config_path.is_file()
    {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(name) = exe.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    (lower.starts_with("streamdeckv2-server-windows-64-")
        || lower.starts_with("streamdeckv2-server-app-"))
        && lower.ends_with(".exe")
}

/// Run the native server app (CLI entry point).
///
/// # Errors
///
/// Returns an [`eframe::Error`] when the native window or event loop cannot be
/// created or run.
pub fn launch() -> eframe::Result {
    let args = Args::parse();
    let config_path = args.config.clone().unwrap_or_else(default_config_path);
    let data_dir = match args.data_dir.clone() {
        Some(path) => path,
        None => resolve_data_dir(None).unwrap_or_else(|_| PathBuf::from(".streamdeck-data")),
    };
    if args.install {
        let result = streamdeck_server::install::install_from_app(
            &config_path,
            args.data_dir.as_deref(),
            !args.no_start,
        );
        return match result {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!("error: {}", error.report());
                std::process::exit(i32::from(error.exit_code()));
            }
        };
    }
    if args.uninstall {
        return match streamdeck_server::install::uninstall_cli(args.purge_data) {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!("error: {}", error.report());
                std::process::exit(i32::from(error.exit_code()));
            }
        };
    }
    #[cfg(windows)]
    if should_auto_install(&args, &config_path) {
        match streamdeck_server::install::install_from_app(
            &config_path,
            args.data_dir.as_deref(),
            true,
        ) {
            Ok(()) => return Ok(()),
            Err(error) => {
                let report = format!("{}", error.report());
                eprintln!("error: {report}");
                let _ = std::fs::write(
                    std::env::temp_dir().join("StreamDeck-Server-Install-error.log"),
                    &report,
                );
                std::process::exit(i32::from(error.exit_code()));
            }
        }
    }
    let settings = settings::load(&data_dir);
    let start_hidden = args.minimized || settings.start_minimized;
    if let Some(dir) = &args.capture_ui
        && let Err(error) = std::fs::create_dir_all(dir)
    {
        tracing::warn!(%error, path = %dir.display(), "could not create UI capture directory");
    }

    // One server app instance per user/session. A second launch exits quietly;
    // the existing tray icon opens the running window.
    // The hidden screenshot harness may run beside a real server app, so it
    // gets a process-local lock instead of the normal single-instance key.
    let instance_key = if args.capture_ui.is_some() {
        format!("streamdeck-server-app-capture-{}", std::process::id())
    } else {
        "streamdeck-server-app-v1".to_owned()
    };
    let _instance = match single_instance::SingleInstance::new(&instance_key) {
        Ok(instance) => {
            if !instance.is_single() {
                // Ask the already-running instance to show its window (it may be
                // hidden in the tray) and exit this second instance.
                if let Err(error) =
                    std::fs::write(data_dir.join("server_app.show.request"), b"show")
                {
                    tracing::warn!(
                        %error,
                        "could not signal the running server app to show its window"
                    );
                }
                eprintln!("StreamDeck Server is already running; asking it to show its window.");
                return Ok(());
            }
            Some(instance)
        }
        Err(error) => {
            eprintln!("warning: single-instance lock unavailable: {error}");
            None
        }
    };

    let logs = Arc::new(LogHub::new(5000));
    let runtime = runtime::start(config_path.clone(), data_dir.clone(), Arc::clone(&logs));

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("StreamDeck Server")
        .with_inner_size([1240.0, 840.0])
        .with_min_inner_size([1020.0, 660.0])
        .with_visible(!start_hidden);
    if let Ok((rgba, width, height)) = icon::rgba() {
        viewport = viewport.with_icon(Arc::new(egui::IconData {
            rgba,
            width,
            height,
        }));
    }
    let options = eframe::NativeOptions {
        viewport,
        // egui_glow: broad driver compatibility on older Windows PCs and RDP.
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "StreamDeck Server",
        options,
        Box::new(move |cc| {
            let deps = ServerAppDeps {
                config_path,
                data_dir,
                settings,
                runtime,
                logs_hub: logs,
                start_hidden,
                capture_ui: args.capture_ui.clone(),
            };
            Ok(Box::new(ServerApp::new(cc, deps)))
        }),
    )
}
