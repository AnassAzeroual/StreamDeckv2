//! Background server runtime and the UI-side handles it exposes.

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use streamdeck_engine::EngineHandle;
use streamdeck_protocol::{PairingMode, ServerId};
use streamdeck_server::{
    access::DeviceAccessStore,
    config::{PairingApproval, load_config},
    data::{PairedClients, ensure_data_dir},
    logging::{LogHub, LoggingGuard, init_logging_with, server_log_path},
    pairing::ApprovalPrompt,
    presence::PresenceRegistry,
    profiles::SharedProfiles,
    runtime::{Presentation, ServeOptions, serve_with_options},
    server_identity::ServerIdentity,
};
use tokio_util::sync::CancellationToken;

/// Latest snapshot of the legacy rotating/fixed server PIN.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinSnapshot {
    /// Current PIN, if legacy PIN pairing is enabled.
    pub pin: Option<String>,
    /// Seconds until the PIN rotates (`None` for a fixed PIN or disabled mode).
    pub remaining_secs: Option<u64>,
    /// Whether the PIN is fixed by config.
    pub fixed: bool,
}

/// A running server plus the handles the egui thread needs.
pub struct UiServer {
    /// Bound QUIC/UDP address.
    pub local_addr: SocketAddr,
    /// Stable server ID.
    pub server_id: ServerId,
    /// Certificate SHA-256 fingerprint.
    pub fingerprint: String,
    /// Live server identity (name can change).
    pub identity: Arc<ServerIdentity>,
    /// Engine event channel used by the server UI to announce identity changes
    /// (for example a rename from Settings) to every connected client.
    pub engine: EngineHandle,
    /// Per-device PIN store.
    pub access: Arc<DeviceAccessStore>,
    /// Live connected clients.
    pub presence: Arc<PresenceRegistry>,
    /// Persisted paired tokens.
    pub paired: Arc<PairedClients>,
    /// Shared profiles (for counts).
    pub profiles: Arc<SharedProfiles>,
    /// Prompts that need Approve/Deny in the GUI.
    pub prompts: tokio::sync::mpsc::UnboundedReceiver<ApprovalPrompt>,
    /// Legacy PIN snapshots from a background watcher.
    pub pin_rx: mpsc::Receiver<PinSnapshot>,
    /// Configured legacy pairing mode.
    pub config_pairing_mode: PairingMode,
    /// Configured approval policy.
    pub config_pairing_approval: PairingApproval,
    /// macOS input is unavailable because Accessibility permission is missing.
    pub needs_accessibility_permission: bool,
    /// When the server became ready (UI uptime display).
    pub started_at: Instant,
}

/// Handle to the background runtime thread.
pub struct ServerBoot {
    /// Delivers the running-server handles or a startup error.
    pub ready: mpsc::Receiver<Result<UiServer, String>>,
    shutdown: CancellationToken,
    join: Option<JoinHandle<()>>,
}

impl ServerBoot {
    /// Signal the background server to shut down and wait for it.
    pub fn stop(&mut self) {
        self.shutdown.cancel();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Start the server runtime on a dedicated thread, initialising logging with an
/// in-memory UI log mirror.
pub fn start(config_path: PathBuf, data_dir: PathBuf, logs: Arc<LogHub>) -> ServerBoot {
    let (ready_tx, ready_rx) = mpsc::channel();
    let shutdown = CancellationToken::new();
    let token = shutdown.clone();
    let join = std::thread::Builder::new()
        .name("streamdeck-server-runtime".to_owned())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_runtime(config_path, data_dir, logs, token, ready_tx);
            }));
            if result.is_err() {
                tracing::error!("server runtime thread panicked");
            }
        });
    match join {
        Ok(join) => ServerBoot {
            ready: ready_rx,
            shutdown,
            join: Some(join),
        },
        Err(error) => {
            let (tx, rx) = mpsc::channel();
            let _ = tx.send(Err(format!("could not start the server thread: {error}")));
            ServerBoot {
                ready: rx,
                shutdown,
                join: None,
            }
        }
    }
}

fn run_runtime(
    config_path: PathBuf,
    data_dir: PathBuf,
    logs: Arc<LogHub>,
    shutdown: CancellationToken,
    ready: mpsc::Sender<Result<UiServer, String>>,
) {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("streamdeck-runtime")
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = ready.send(Err(format!("could not start the async runtime: {error}")));
            return;
        }
    };
    runtime.block_on(async move {
        let start = start_server(&config_path, &data_dir, &logs, shutdown.clone(), &ready).await;
        let Some((server, logging_guard)) = start else {
            return;
        };
        shutdown.cancelled().await;
        if let Err(error) = server.shutdown().await {
            tracing::error!(%error, "server shutdown reported an error");
        }
        logging_guard.flush();
    });
}

/// Boot the headless server for the GUI. Startup order (config validation,
/// data dir, logging, engine, ready hand-off) is sequential and explicit.
#[allow(clippy::too_many_lines)]
async fn start_server(
    config_path: &Path,
    data_dir: &Path,
    logs: &Arc<LogHub>,
    shutdown: CancellationToken,
    ready: &mpsc::Sender<Result<UiServer, String>>,
) -> Option<(streamdeck_server::runtime::RunningServer, LoggingGuard)> {
    let loaded = match load_config(config_path) {
        Ok(loaded) => loaded,
        Err(error) => {
            let _ = ready.send(Err(error.to_string()));
            return None;
        }
    };
    if let Err(error) = ensure_data_dir(data_dir) {
        let _ = ready.send(Err(format!("could not create the data directory: {error}")));
        return None;
    }
    let log_path = if loaded.config.logging.file {
        Some(server_log_path(data_dir))
    } else {
        None
    };
    let logging_guard = match init_logging_with(
        loaded.config.logging.level,
        None,
        log_path.as_ref(),
        Some(Arc::clone(logs)),
    ) {
        Ok(guard) => guard,
        Err(error) => {
            let _ = ready.send(Err(error.to_string()));
            return None;
        }
    };
    let config_pairing_mode = loaded.config.security.pairing;
    let config_pairing_approval = loaded.config.security.pairing_approval;
    tracing::info!(
        config = %config_path.display(),
        data_dir = %data_dir.display(),
        "starting StreamDeck native server app"
    );

    let mut server = match serve_with_options(
        loaded,
        data_dir.to_path_buf(),
        shutdown.clone(),
        ServeOptions {
            presentation: Presentation::Gui,
            seed_default_profile: true,
        },
    )
    .await
    {
        Ok(server) => server,
        Err(error) => {
            tracing::error!(%error, "server startup failed");
            let _ = ready.send(Err(error.report()));
            logging_guard.flush();
            return None;
        }
    };
    let Some(prompts) = server.take_approval_prompts() else {
        let _ = ready.send(Err(
            "server did not expose a GUI approval channel".to_owned()
        ));
        let _ = server.shutdown().await;
        logging_guard.flush();
        return None;
    };

    let (pin_tx, pin_rx) = mpsc::channel();
    let pairing = Arc::clone(server.pairing());
    let pin_token = shutdown.clone();
    tokio::spawn(async move {
        let mut last_sent: Option<PinSnapshot> = None;
        loop {
            let announcement = pairing.current_pin(Instant::now()).await;
            let snapshot = PinSnapshot {
                pin: announcement.as_ref().map(|pin| pin.pin.clone()),
                remaining_secs: announcement
                    .as_ref()
                    .and_then(|pin| (!pin.fixed).then(|| pin.remaining(Instant::now()).as_secs())),
                fixed: announcement.as_ref().is_some_and(|pin| pin.fixed),
            };
            if last_sent.as_ref() != Some(&snapshot) && pin_tx.send(snapshot.clone()).is_err() {
                break;
            }
            last_sent = Some(snapshot);
            tokio::select! {
                biased;
                () = pin_token.cancelled() => break,
                () = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
        }
    });

    let ui = UiServer {
        local_addr: server.local_addr(),
        server_id: server.server_id(),
        fingerprint: server.fingerprint().to_string(),
        identity: Arc::clone(server.identity()),
        engine: server.engine_handle().clone(),
        access: Arc::clone(server.access()),
        presence: Arc::clone(server.presence()),
        paired: Arc::clone(server.paired()),
        profiles: Arc::clone(server.profiles()),
        prompts,
        pin_rx,
        config_pairing_mode,
        config_pairing_approval,
        needs_accessibility_permission: cfg!(target_os = "macos")
            && is_accessibility_permission_failure(
                server.input_health().is_unavailable(),
                server.input_health().detail.as_deref(),
            ),
        started_at: Instant::now(),
    };
    if ready.send(Ok(ui)).is_err() {
        let _ = server.shutdown().await;
        logging_guard.flush();
        return None;
    }
    Some((server, logging_guard))
}

fn is_accessibility_permission_failure(input_unavailable: bool, detail: Option<&str>) -> bool {
    input_unavailable && detail.is_some_and(|detail| detail.contains("Accessibility permission"))
}

#[cfg(test)]
mod tests {
    use super::is_accessibility_permission_failure;

    #[test]
    fn detects_macos_accessibility_permission_failures_only() {
        assert!(is_accessibility_permission_failure(
            true,
            Some("input permission denied (on macOS, grant Accessibility permission and restart)")
        ));
        assert!(!is_accessibility_permission_failure(true, None));
        assert!(!is_accessibility_permission_failure(
            true,
            Some("input backend unavailable")
        ));
        assert!(!is_accessibility_permission_failure(
            false,
            Some("input permission denied (on macOS, grant Accessibility permission and restart)")
        ));
    }
}
