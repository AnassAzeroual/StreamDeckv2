//! Server runtime: startup validation, identity/TLS, mDNS advertisement, QUIC
//! accept loop, session tracking, and graceful shutdown.
//!
//! `--check` uses only [`load_config`](crate::config::load_config) plus a
//! read-only identity lookup; [`serve`] performs the side-effecting startup and
//! returns a [`RunningServer`] handle. [`run_cli`] wires logging, signals, and
//! `serve` together.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use streamdeck_discovery::{Advertiser, DiscoveryOptions};
use streamdeck_engine::{
    DEFAULT_DEDUPE_CAPACITY, DEFAULT_EVENT_CAPACITY, Engine, EngineExecutors, EngineHandle,
    EngineOptions, MacroExecutor,
};
use streamdeck_input::{InputHealth, InputStatus, InputWorker};
use streamdeck_protocol::{
    CertificateFingerprint, ClientId, ClientPlatform, DiscoveryTxt, FeedbackMode, PROTOCOL_VERSION,
    PairingMode, ProfileBundle, ProfileImportMode, ProfilesState, SUPPORTED_PROTOCOL_VERSIONS,
    ScriptLanguage, ServerId, ServerInfo, ServerPlatform, TransportProtocol,
};
use streamdeck_script::ScriptRunnerKind;
use streamdeck_transport::{ServerEndpoint, ServerOptions, TransportError};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::{
    AppError,
    access::{DEVICE_ACCESS_FILE, DeviceAccessStore},
    config::{
        LoadedConfig, LogLevel, PairingApproval, PairingOverrides, apply_pairing_overrides,
        load_config,
    },
    data::{
        PAIRED_CLIENTS_FILE, PairedClients, ensure_data_dir, load_or_create_server_id,
        load_or_create_tls_identity, logs_dir, read_server_id, resolve_data_dir, scripts_log_dir,
        tls_dir,
    },
    deck::{DeckRuntime, custom_scripts_dir},
    exec::{InputMacroExecutor, ScriptStepExecutor, UnavailableMacroExecutor},
    logging::{init_logging, server_log_path},
    pairing::{
        ApprovalCoordinator, ApprovalPrompt, PairingManager, PinAnnouncement, announce_pin,
        coordinator, spawn_console_reader,
    },
    presence::PresenceRegistry,
    profiles::{SHARED_PROFILES_FILE, SharedProfiles},
    server_identity::ServerIdentity,
    session::{
        self, CLOSE_OVERLOADED, CLOSE_SHUTDOWN, HANDSHAKE_TIMEOUT, SessionContext, SessionRegistry,
    },
    system::SystemStepExecutor,
};

/// Environment variable overriding the default data directory.
pub const DATA_DIR_ENV: &str = "STREAMDECK_DATA_DIR";
/// Default config path when `--config` is omitted.
pub const DEFAULT_CONFIG_PATH: &str = "config/server.toml";
/// Maximum time to wait for the accept loop to stop during shutdown.
const ACCEPT_SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
/// Maximum time to wait for session tasks to finish during shutdown.
const SESSION_SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// Maximum time to wait for QUIC connections to finish closing.
const ENDPOINT_IDLE_GRACE: Duration = Duration::from_secs(2);
/// PIN rotation tick interval.
const PIN_TICK_INTERVAL: Duration = Duration::from_millis(500);

/// Presentation mode for [`serve_with_options`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    /// Interactive console: print the startup banner/PIN and approve pairing via
    /// stdin.
    #[default]
    Console,
    /// Native GUI: no startup banner or console PIN announcements; interactive
    /// pairing approval is delivered through
    /// [`RunningServer::take_approval_prompts`].
    Gui,
}

/// Options for embedding the server runtime in the native desktop app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServeOptions {
    /// Whether this runtime is hosted by the GUI or by the headless CLI.
    pub presentation: Presentation,
    /// Seed a brand-new data directory with the empty Home profile. Enabled by
    /// the production CLI/GUI entry points; embedders and in-process tests keep
    /// the historical uninitialized behavior unless they opt in.
    pub seed_default_profile: bool,
}

/// A running server: QUIC endpoint, mDNS advertisement, engine, and accept loop.
///
/// Call [`RunningServer::shutdown`] for a graceful stop (`ServerShutdown`
/// events, cancelled runs, closed endpoint, mDNS goodbye, flushed logs).
pub struct RunningServer {
    endpoint: Arc<ServerEndpoint>,
    advertiser: Option<Arc<Advertiser>>,
    accept_task: Option<JoinHandle<()>>,
    sessions: TaskTracker,
    engine: Option<Engine>,
    input_worker: Option<Arc<InputWorker>>,
    maintenance: Option<JoinHandle<()>>,
    shutdown: CancellationToken,
    local_addr: std::net::SocketAddr,
    server_id: ServerId,
    fingerprint: CertificateFingerprint,
    paired: Arc<PairedClients>,
    profiles: Arc<SharedProfiles>,
    deck: Arc<DeckRuntime>,
    pairing: Arc<PairingManager>,
    access: Arc<DeviceAccessStore>,
    presence: Arc<PresenceRegistry>,
    identity: Arc<ServerIdentity>,
    approval_prompts: Option<tokio::sync::mpsc::UnboundedReceiver<ApprovalPrompt>>,
    engine_handle: EngineHandle,
    input_health: InputHealth,
    data_dir: PathBuf,
    config_path: PathBuf,
}

impl std::fmt::Debug for RunningServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningServer")
            .field("local_addr", &self.local_addr)
            .field("server_id", &self.server_id)
            .field("fingerprint", &self.fingerprint)
            .field("discovery", &self.advertiser.is_some())
            .field("shutting_down", &self.shutdown.is_cancelled())
            .finish_non_exhaustive()
    }
}

impl RunningServer {
    /// Actual bound QUIC/UDP address (port is resolved when config asked for 0).
    #[must_use]
    pub fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    /// Stable server UUID.
    #[must_use]
    pub fn server_id(&self) -> ServerId {
        self.server_id
    }

    /// SHA-256 certificate fingerprint advertised in mDNS `fp`.
    #[must_use]
    pub fn fingerprint(&self) -> CertificateFingerprint {
        self.fingerprint
    }

    /// Persisted paired-client store (token hashes).
    #[must_use]
    pub fn paired(&self) -> &Arc<PairedClients> {
        &self.paired
    }

    /// Shared profile store (server-authoritative, synced to all clients).
    #[must_use]
    pub fn profiles(&self) -> &Arc<SharedProfiles> {
        &self.profiles
    }

    /// Runtime compiler/installer for app-authored custom actions.
    #[must_use]
    pub fn deck(&self) -> &Arc<DeckRuntime> {
        &self.deck
    }

    /// In-process access to the pairing manager (diagnostics and integration
    /// tests). Never expose this over the network: it can read the current PIN.
    #[must_use]
    pub fn pairing(&self) -> &Arc<PairingManager> {
        &self.pairing
    }

    /// Per-device pairing PIN store (GUI only; in-process access only).
    #[must_use]
    pub fn access(&self) -> &Arc<DeviceAccessStore> {
        &self.access
    }

    /// Live authenticated client presence (in-process GUI access only).
    #[must_use]
    pub fn presence(&self) -> &Arc<PresenceRegistry> {
        &self.presence
    }

    /// Live server identity (name can change via a client `RenameServer`).
    #[must_use]
    pub fn identity(&self) -> &Arc<ServerIdentity> {
        &self.identity
    }

    /// Engine handle for catalog/state diagnostics.
    #[must_use]
    pub fn engine_handle(&self) -> &EngineHandle {
        &self.engine_handle
    }

    /// Input worker health captured at startup.
    #[must_use]
    pub fn input_health(&self) -> &InputHealth {
        &self.input_health
    }

    /// Server data directory.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Configuration file path.
    #[must_use]
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// Take the interactive approval prompt receiver (GUI presentation only).
    ///
    /// The receiver is created once; subsequent calls return `None`.
    pub fn take_approval_prompts(
        &mut self,
    ) -> Option<tokio::sync::mpsc::UnboundedReceiver<ApprovalPrompt>> {
        self.approval_prompts.take()
    }

    /// Gracefully stop the server:
    ///
    /// 1. signal sessions (they send `ServerShutdown` and close),
    /// 2. stop the accept loop,
    /// 3. cancel runs and stop the engine,
    /// 4. wait for session tasks (bounded),
    /// 5. close the QUIC endpoint and wait for it to go idle (bounded),
    /// 6. unregister the mDNS service,
    /// 7. stop the maintenance task and the input worker.
    pub async fn shutdown(mut self) -> Result<(), AppError> {
        tracing::info!("shutting down");
        self.shutdown.cancel();

        if let Some(accept_task) = self.accept_task.take()
            && tokio::time::timeout(ACCEPT_SHUTDOWN_GRACE, accept_task)
                .await
                .is_err()
        {
            tracing::warn!("accept loop did not stop within grace period");
        }

        // Runs are cancelled by the engine shutdown token; the engine waits
        // (bounded) for executor cleanup so script process trees are killed
        // before the process exits.
        if let Some(engine) = self.engine.take() {
            engine.shutdown().await;
        }

        self.sessions.close();
        if tokio::time::timeout(SESSION_SHUTDOWN_GRACE, self.sessions.wait())
            .await
            .is_err()
        {
            tracing::warn!("session tasks did not finish within grace period");
        }

        self.endpoint.close(CLOSE_SHUTDOWN, b"server shutting down");
        if tokio::time::timeout(ENDPOINT_IDLE_GRACE, self.endpoint.wait_idle())
            .await
            .is_err()
        {
            tracing::warn!("QUIC endpoint did not become idle within grace period");
        }

        if let Some(advertiser) = self.advertiser.take()
            && let Err(error) = advertiser.shutdown().await
        {
            tracing::warn!(%error, "mDNS unregister reported an error");
        }
        if let Some(maintenance) = self.maintenance.take() {
            maintenance.abort();
        }
        if let Some(worker) = self.input_worker.take() {
            if let Ok(worker) = Arc::try_unwrap(worker) {
                if let Err(error) = worker.shutdown().await {
                    tracing::debug!(%error, "input worker shutdown reported an error");
                }
            } else {
                tracing::debug!("input worker still referenced at shutdown; dropping");
            }
        }
        tracing::info!("server stopped");
        Ok(())
    }
}

/// Target for the offline `--unpair` maintenance command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnpairTarget {
    /// Remove every paired client.
    All,
    /// Remove one paired client by its UUID.
    Client(ClientId),
}

impl std::str::FromStr for UnpairTarget {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.eq_ignore_ascii_case("all") {
            return Ok(Self::All);
        }
        value
            .parse::<ClientId>()
            .map(Self::Client)
            .map_err(|_| format!("invalid client ID {value:?}: expected a UUID or \"all\""))
    }
}

/// `--list-paired`: list paired clients in the data directory and exit.
///
/// This offline command does not load the server config, open sockets, or
/// modify anything.
pub fn list_paired_cli(data_dir_override: Option<&Path>) -> Result<(), AppError> {
    let data_dir = resolve_data_dir(data_dir_override).map_err(AppError::runtime)?;
    let path = data_dir.join(PAIRED_CLIENTS_FILE);
    let paired = PairedClients::load(path).map_err(AppError::runtime)?;
    let records = paired.snapshot();
    if records.is_empty() {
        println!("No paired clients in {}.", data_dir.display());
    } else {
        println!(
            "Paired clients in {} ({}):",
            data_dir.display(),
            records.len()
        );
        for (index, record) in records.iter().enumerate() {
            println!(
                "  {}. {}  name={}  paired_at_ms={}",
                index + 1,
                record.client_id,
                record.name,
                record.paired_at_ms
            );
        }
    }
    println!();
    println!("Note: a running server keeps pairings in memory. Stop it before pairing changes,");
    println!("or restart it afterwards so it reloads paired_clients.json.");
    Ok(())
}

/// `--unpair`: remove one client or all pairings from the data directory and exit.
///
/// This offline command does not load the server config, open sockets, or touch
/// the running server's in-memory pairings. Stop the server first, then start it
/// again so it reloads the file.
pub fn unpair_cli(data_dir_override: Option<&Path>, target: &UnpairTarget) -> Result<(), AppError> {
    let data_dir = resolve_data_dir(data_dir_override).map_err(AppError::runtime)?;
    let path = data_dir.join(PAIRED_CLIENTS_FILE);
    let paired = PairedClients::load(path.clone()).map_err(AppError::runtime)?;
    match target {
        UnpairTarget::All => {
            let removed = paired.remove_all().map_err(AppError::runtime)?;
            if removed == 0 {
                println!("No paired clients to remove in {}.", data_dir.display());
            } else {
                println!(
                    "Removed {removed} paired client(s) from {}.",
                    path.display()
                );
            }
        }
        UnpairTarget::Client(client_id) => {
            let removed = paired.remove(client_id).map_err(AppError::runtime)?;
            if removed {
                println!(
                    "Removed pairing for client {client_id} from {}.",
                    path.display()
                );
            } else {
                println!(
                    "No pairing found for client {client_id} in {}.",
                    data_dir.display()
                );
            }
        }
    }
    println!();
    println!(
        "Restart a running server so it reloads pairings; existing sessions end when it stops."
    );
    Ok(())
}

/// `--import-profiles`: replace the server's shared profile set from a portable
/// `ProfileBundle` JSON file, then exit. Offline; stop a running server before
/// importing and restart it afterwards.
///
/// The imported bundle's first profile becomes active when the server had no
/// shared profiles; an existing still-valid active profile is preserved. This is
/// also the migration path for seeding shared profiles from a client export.
pub fn import_profiles_cli(
    data_dir_override: Option<&Path>,
    bundle_path: &Path,
) -> Result<(), AppError> {
    let data_dir = resolve_data_dir(data_dir_override).map_err(AppError::runtime)?;
    let text = std::fs::read_to_string(bundle_path).map_err(|error| {
        AppError::runtime(anyhow::anyhow!(
            "could not read profile bundle {}: {error}",
            bundle_path.display()
        ))
    })?;
    let bundle = ProfileBundle::from_json(&text).map_err(AppError::config)?;
    let out_path = data_dir.join(SHARED_PROFILES_FILE);
    let store = SharedProfiles::load(out_path.clone()).map_err(AppError::runtime)?;
    let change =
        store
            .import(&bundle, ProfileImportMode::Replace)
            .map_err(|error| match error {
                crate::profiles::ProfileOpError::Invalid(message) => {
                    AppError::config(anyhow::anyhow!(message))
                }
                crate::profiles::ProfileOpError::Persist(error) => {
                    AppError::runtime(anyhow::anyhow!(error))
                }
            })?;
    println!(
        "Imported {} shared profile(s) into {} (revision {}; added {}, replaced {}).",
        change.state.profiles.len(),
        out_path.display(),
        change.state.revision,
        change.added,
        change.replaced
    );
    if let Some(active) = change.state.active_profile_id
        && let Some(profile) = change
            .state
            .profiles
            .iter()
            .find(|profile| profile.id == active)
    {
        println!("Active profile: {} ({})", profile.name, profile.id);
    }
    println!();
    println!(
        "Restart a running server so it reloads shared profiles; connected clients receive them on connect."
    );
    Ok(())
}

/// `--check`: load and validate the configuration, print a summary, and exit
/// without opening sockets, creating the data directory, or running scripts.
pub fn check_cli(
    config_path: &Path,
    data_dir_override: Option<&Path>,
    log_level_override: Option<LogLevel>,
    pairing_overrides: &PairingOverrides,
) -> Result<(), AppError> {
    let mut loaded = load_config(config_path).map_err(AppError::config)?;
    apply_pairing_overrides(&mut loaded, pairing_overrides).map_err(AppError::config)?;
    let data_dir = resolve_data_dir(data_dir_override).map_err(AppError::runtime)?;
    let server_id = read_server_id(&data_dir).map_err(AppError::runtime)?;
    let summary = build_check_summary(&loaded, &data_dir, server_id, log_level_override);
    println!("{summary}");
    Ok(())
}

/// Build the human-readable `--check` summary.
fn build_check_summary(
    loaded: &LoadedConfig,
    data_dir: &Path,
    server_id: Option<ServerId>,
    log_level_override: Option<LogLevel>,
) -> String {
    let mut out = String::new();
    write_check_overview(&mut out, loaded, data_dir, server_id, log_level_override);
    write_check_actions(&mut out, loaded);
    write_check_scripts(&mut out, loaded);
    write_check_warnings(&mut out, &loaded.preflight_warnings());
    let _ = writeln!(
        out,
        "\nNote: --check does not bind sockets, create the data directory, or run scripts."
    );
    out
}

/// Write the configuration, identity, listener, pairing, and path overview.
fn write_check_overview(
    out: &mut String,
    loaded: &LoadedConfig,
    data_dir: &Path,
    server_id: Option<ServerId>,
    log_level_override: Option<LogLevel>,
) {
    let cfg = &loaded.config;
    let catalog = loaded.registry.catalog();
    let toggles = catalog
        .actions
        .iter()
        .filter(|action| action.feedback == FeedbackMode::Toggle)
        .count();
    let momentary = catalog.actions.len() - toggles;
    let disabled = catalog
        .actions
        .iter()
        .filter(|action| !action.enabled)
        .count();
    let _ = writeln!(out, "StreamDeck v2 server configuration: OK");
    let _ = writeln!(out, "  config file:    {}", loaded.config_path.display());
    let _ = writeln!(out, "  config dir:     {}", loaded.config_dir.display());
    let _ = writeln!(out, "  identity name:  {}", cfg.identity.name);
    match server_id {
        Some(id) => {
            let _ = writeln!(
                out,
                "  server id:      {id}  (existing identity in data dir)"
            );
        }
        None => {
            let _ = writeln!(
                out,
                "  server id:      (not created yet; generated on first run under {})",
                data_dir.display()
            );
        }
    }
    let _ = writeln!(out, "  data dir:       {}", data_dir.display());
    let _ = writeln!(
        out,
        "  listener:       {}  (UDP/QUIC, ALPN streamdeck/2, protocol v{PROTOCOL_VERSION})",
        loaded.bind_addr
    );
    if cfg.discovery.enabled {
        let _ = writeln!(
            out,
            "  discovery:      enabled (mDNS _streamdeck._udp.local.; host TTL {}s, other TTL {}s)",
            cfg.discovery.host_ttl_secs, cfg.discovery.other_ttl_secs
        );
    } else {
        let _ = writeln!(
            out,
            "  discovery:      disabled (direct-address connections only)"
        );
    }
    let pairing_detail = match (cfg.security.pairing, cfg.security.pairing_pin.is_some()) {
        (PairingMode::Pin, true) => format!(
            "fixed PIN set; {}s wrong-attempt lockout, {} attempts",
            cfg.security.pairing_pin_ttl_secs, cfg.security.max_pairing_attempts
        ),
        (PairingMode::Pin, false) => format!(
            "rotating PIN; TTL {}s, {} attempts",
            cfg.security.pairing_pin_ttl_secs, cfg.security.max_pairing_attempts
        ),
        (PairingMode::Disabled, _) => "no PIN required (trusted LAN only)".to_owned(),
    };
    let _ = writeln!(
        out,
        "  pairing:        {} / {} approval ({pairing_detail}, approval timeout {}s)",
        cfg.security.pairing,
        cfg.security.pairing_approval,
        cfg.security.pairing_approval_timeout_secs
    );
    let _ = writeln!(
        out,
        "  dedupe:         {}s TTL, bounded {DEFAULT_DEDUPE_CAPACITY} entries",
        cfg.security.dedupe_ttl_secs
    );
    let _ = writeln!(
        out,
        "  log level:      {} (from {})",
        log_level_override.unwrap_or(cfg.logging.level),
        if log_level_override.is_some() {
            "--log-level"
        } else {
            "[logging] level"
        }
    );
    let _ = writeln!(
        out,
        "  actions:        {} ({} toggle, {} momentary, {} disabled)",
        catalog.actions.len(),
        toggles,
        momentary,
        disabled
    );
    let _ = writeln!(out, "  scripts:        {}", loaded.config.scripts.len());
    let _ = writeln!(
        out,
        "  tls identity:   {} (created/loaded on first run)",
        tls_dir(data_dir).display()
    );
    let _ = writeln!(out, "  logs:           {}", logs_dir(data_dir).display());
    let _ = writeln!(out);
}

/// Write the configured action table of the `--check` summary.
fn write_check_actions(out: &mut String, loaded: &LoadedConfig) {
    let catalog = loaded.registry.catalog();
    let _ = writeln!(out, "Actions:");
    for action in &catalog.actions {
        let definition = loaded.registry.definition(&action.id);
        let steps = definition.map_or(0, |definition| definition.steps.len());
        let _ = writeln!(
            out,
            "  {:<20} {:<18} {:<10} {:<15} {} step(s){}",
            action.id.as_str(),
            action.name.as_str(),
            match action.feedback {
                FeedbackMode::Toggle => "toggle",
                FeedbackMode::Momentary => "momentary",
                FeedbackMode::None => "none",
            },
            definition.map_or("?", |definition| definition.concurrency.as_str()),
            steps,
            if action.enabled { "" } else { "  [disabled]" }
        );
    }
    let _ = writeln!(out);
}

/// Write the configured script and preflight table of the `--check` summary.
fn write_check_scripts(out: &mut String, loaded: &LoadedConfig) {
    let cfg = &loaded.config;
    let _ = writeln!(out, "Scripts:");
    for script in &loaded.config.scripts {
        let outcome = loaded
            .preflight
            .iter()
            .find(|outcome| outcome.script_id == script.id);
        let (status, detail) = match outcome.map(|outcome| &outcome.result) {
            Some(Ok(report)) => (
                "ok",
                format!(
                    "{}  (timeout {} ms, {} preflight check(s))",
                    report.interpreter.display_command(),
                    report.timeout_ms,
                    report.checks_evaluated
                ),
            ),
            Some(Err(error)) => ("WARNING", error.to_string()),
            None => ("?", "not evaluated".to_owned()),
        };
        let label = script.display_name.as_deref().unwrap_or("");
        let _ = writeln!(
            out,
            "  {:<20} {:<20} {:<11} {:<32} args={} timeout={} -> {}: {}",
            script.id.as_str(),
            label,
            script.runner.as_str(),
            script.path,
            script.args.len(),
            script.timeout_ms.map_or_else(
                || format!("default({})", cfg.runner.default_timeout_ms),
                |ms| ms.to_string()
            ),
            status,
            detail
        );
    }
}

/// Write the preflight-warning section of the `--check` summary.
fn write_check_warnings(out: &mut String, warnings: &[String]) {
    if warnings.is_empty() {
        let _ = writeln!(out, "\nPreflight warnings: none");
    } else {
        let _ = writeln!(
            out,
            "\nPreflight warnings ({}; runtime preconditions, re-checked immediately before each run):",
            warnings.len()
        );
        for warning in warnings {
            let _ = writeln!(out, "  - {warning}");
        }
    }
}

/// `serve`: perform the side-effecting startup and start accepting sessions.
///
/// The caller owns the `shutdown` token (Ctrl-C / SIGTERM in [`run_cli`],
/// tests in-process) and must call [`RunningServer::shutdown`] for a graceful
/// stop.
pub async fn serve(
    loaded: LoadedConfig,
    data_dir: PathBuf,
    shutdown: CancellationToken,
) -> Result<RunningServer, AppError> {
    serve_with_options(loaded, data_dir, shutdown, ServeOptions::default()).await
}

/// Identity material loaded or created during startup.
struct StartupIdentity {
    server_id: ServerId,
    tls: streamdeck_transport::ServerIdentity,
    fingerprint: CertificateFingerprint,
}

/// Load (or create) the server ID and TLS identity.
fn load_startup_identity(data_dir: &Path) -> Result<StartupIdentity, AppError> {
    ensure_data_dir(data_dir).map_err(AppError::runtime)?;
    let server_id = load_or_create_server_id(data_dir).map_err(AppError::runtime)?;
    let tls = load_or_create_tls_identity(data_dir, server_id).map_err(AppError::runtime)?;
    let fingerprint = tls.fingerprint();
    tracing::info!(
        server_id = %server_id,
        fingerprint = %fingerprint,
        "loaded server identity"
    );
    Ok(StartupIdentity {
        server_id,
        tls,
        fingerprint,
    })
}

/// Persistent/coordination stores loaded from the data directory.
struct ServerStores {
    paired: Arc<PairedClients>,
    shared_profiles: Arc<SharedProfiles>,
    access: Arc<DeviceAccessStore>,
    pairing: Arc<PairingManager>,
    approver: Arc<ApprovalCoordinator>,
    approval_prompts: Option<tokio::sync::mpsc::UnboundedReceiver<ApprovalPrompt>>,
}

/// Load pairings, shared profiles, device access store, pairing manager, and
/// the approval coordinator for the selected presentation mode.
fn load_server_stores(
    loaded: &LoadedConfig,
    data_dir: &Path,
    gui: bool,
    seed_default_profile: bool,
) -> Result<ServerStores, AppError> {
    let paired_path = data_dir.join(PAIRED_CLIENTS_FILE);
    let paired = Arc::new(PairedClients::load(paired_path.clone()).map_err(AppError::runtime)?);
    tracing::info!(paired_clients = paired.len(), path = %paired_path.display(), "loaded pairings");

    let profiles_path = data_dir.join(SHARED_PROFILES_FILE);
    let shared_profiles =
        Arc::new(SharedProfiles::load(profiles_path.clone()).map_err(AppError::runtime)?);
    if seed_default_profile {
        let seeded_default = shared_profiles
            .ensure_default_profile()
            .map_err(|error| AppError::runtime(anyhow::anyhow!(error)))?;
        if seeded_default.changed {
            tracing::info!(
                profile = %seeded_default.state.profiles[0].name,
                layout = "5x3",
                "created a clean default Home profile for this fresh server data directory"
            );
        }
    }
    let shared_profile_state = shared_profiles.state();
    tracing::info!(
        shared_profiles = shared_profile_state.profiles.len(),
        profiles_revision = shared_profile_state.revision,
        path = %profiles_path.display(),
        "loaded shared profiles"
    );

    let security = &loaded.config.security;
    let pin_ttl = Duration::from_secs(security.pairing_pin_ttl_secs);
    let approval_timeout = Duration::from_secs(security.pairing_approval_timeout_secs);
    let access = Arc::new(
        DeviceAccessStore::load(
            data_dir.join(DEVICE_ACCESS_FILE),
            security.max_pairing_attempts,
            Duration::from_secs(security.pairing_pin_ttl_secs.max(1)),
        )
        .map_err(|error| AppError::runtime(anyhow::Error::new(error)))?,
    );
    tracing::info!(
        device_entries = access.len(),
        phone_pin_required = access.requires_device_pin(ClientPlatform::Android),
        pc_pin_required = access.requires_device_pin(ClientPlatform::Windows),
        path = %access.path().display(),
        "loaded device access PINs"
    );
    let pairing = Arc::new(match &security.pairing_pin {
        Some(pin) => PairingManager::new_fixed(pin, pin_ttl, security.max_pairing_attempts),
        None => PairingManager::new(security.pairing, pin_ttl, security.max_pairing_attempts),
    });
    let (approver, approval_prompts): (
        Arc<ApprovalCoordinator>,
        Option<tokio::sync::mpsc::UnboundedReceiver<ApprovalPrompt>>,
    ) = if gui {
        let (approver, receiver) =
            ApprovalCoordinator::channel(security.pairing_approval, approval_timeout);
        (approver, Some(receiver))
    } else {
        let approval_input = match security.pairing_approval {
            PairingApproval::Console => Some(spawn_console_reader()),
            PairingApproval::Auto => None,
        };
        (
            coordinator(security.pairing_approval, approval_timeout, approval_input),
            None,
        )
    };
    Ok(ServerStores {
        paired,
        shared_profiles,
        access,
        pairing,
        approver,
        approval_prompts,
    })
}

/// Spawn the OS input worker. A failed start degrades macro actions only;
/// script actions and the server still work.
async fn spawn_input_worker() -> (
    Arc<dyn MacroExecutor>,
    Option<Arc<InputWorker>>,
    InputHealth,
) {
    let (macro_executor, input_worker, input_health): (
        Arc<dyn MacroExecutor>,
        Option<Arc<InputWorker>>,
        InputHealth,
    ) = match InputWorker::spawn() {
        Ok(worker) => {
            let worker = Arc::new(worker);
            // The worker initializes `Enigo` on its thread; give it a brief
            // moment so the startup banner reports `ready`/`unavailable`
            // instead of the transient `starting` state.
            let health = settled_input_health(&worker).await;
            (
                Arc::new(InputMacroExecutor::new(Arc::clone(&worker))),
                Some(worker),
                health,
            )
        }
        Err(error) => {
            tracing::error!(%error, "input worker could not start; macro steps will fail");
            (
                Arc::new(UnavailableMacroExecutor::new(
                    "input backend is unavailable on this PC",
                )),
                None,
                InputHealth {
                    status: InputStatus::Unavailable,
                    detail: Some(error.to_string()),
                },
            )
        }
    };
    tracing::info!(
        status = ?input_health.status,
        detail = ?input_health.detail,
        "input worker status"
    );
    (macro_executor, input_worker, input_health)
}

/// Compile app-authored custom actions, assemble executors, and spawn the
/// action engine.
fn build_engine(
    loaded: &LoadedConfig,
    shared_profiles: &Arc<SharedProfiles>,
    data_dir: &Path,
    macro_executor: Arc<dyn MacroExecutor>,
) -> Result<(Arc<DeckRuntime>, Engine, EngineHandle), AppError> {
    let script_log_dir = if loaded.config.logging.script_logs {
        Some(scripts_log_dir(data_dir))
    } else {
        None
    };

    // Compile app-authored custom actions from the shared deck state before
    // starting the engine. Inline script source is materialized under the
    // managed data directory; the engine gets the combined registry.
    let deck = Arc::new(
        DeckRuntime::new(
            loaded.config.actions.clone(),
            loaded.config.scripts.iter().map(|script| script.id.clone()),
            loaded.config.runner.clone(),
            &custom_scripts_dir(data_dir),
        )
        .map_err(|message| AppError::runtime(anyhow::anyhow!("custom actions: {message}")))?,
    );
    let initial_deck_state = shared_profiles.state();
    let prepared = deck
        .prepare_initial(&initial_deck_state)
        .map_err(|message| AppError::runtime(anyhow::anyhow!("custom actions: {message}")))?;
    deck.activate_managed(&prepared);
    let script_executor = Arc::new(
        ScriptStepExecutor::new(Arc::clone(&loaded.runner), script_log_dir)
            .with_managed(deck.managed_handle())
            .with_console_dir(data_dir.join("console")),
    );
    let system_executor = Arc::new(SystemStepExecutor::new(
        Arc::clone(shared_profiles),
        deck.engine_cell(),
    ));
    let executors =
        EngineExecutors::new(macro_executor, script_executor).with_system(system_executor);
    let security = &loaded.config.security;
    let engine_options = EngineOptions {
        dedupe_ttl: Duration::from_secs(security.dedupe_ttl_secs),
        dedupe_capacity: DEFAULT_DEDUPE_CAPACITY,
        event_capacity: DEFAULT_EVENT_CAPACITY,
    };
    let engine = Engine::spawn(Arc::clone(&prepared.registry), executors, engine_options);
    let engine_handle: EngineHandle = engine.handle();
    if deck.engine_cell().set(engine_handle.clone()).is_err() {
        tracing::warn!("engine cell was already initialized; keeping the existing handle");
    }
    {
        let deck_for_validator = Arc::clone(&deck);
        shared_profiles.set_validator(Arc::new(move |state| deck_for_validator.validate(state)));
    }
    Ok((deck, engine, engine_handle))
}

/// Public server identity announced to clients.
fn build_server_info(server_id: ServerId, loaded: &LoadedConfig) -> ServerInfo {
    ServerInfo {
        server_id,
        name: loaded.config.identity.name.clone(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        protocol_version: PROTOCOL_VERSION,
        platform: ServerPlatform::current(),
        available_script_languages: Some(
            loaded
                .config
                .runner
                .available_runners()
                .into_iter()
                .map(script_language_from_runner)
                .collect(),
        ),
    }
}

fn script_language_from_runner(runner: ScriptRunnerKind) -> ScriptLanguage {
    match runner {
        ScriptRunnerKind::Python => ScriptLanguage::Python,
        ScriptRunnerKind::Sh => ScriptLanguage::Sh,
        ScriptRunnerKind::Bash => ScriptLanguage::Bash,
        ScriptRunnerKind::Pwsh => ScriptLanguage::Pwsh,
        ScriptRunnerKind::Powershell => ScriptLanguage::Powershell,
    }
}

/// Bind the QUIC endpoint on the configured listener address.
fn bind_endpoint(
    loaded: &LoadedConfig,
    identity: &streamdeck_transport::ServerIdentity,
) -> Result<(Arc<ServerEndpoint>, std::net::SocketAddr), AppError> {
    let network = &loaded.config.network;
    let transport_options = ServerOptions::new(
        Duration::from_secs(network.keepalive_secs),
        Duration::from_secs(network.idle_timeout_secs),
    );
    let endpoint = bind_with_stale_takeover(loaded.bind_addr, identity, transport_options)
        .map_err(|error| {
            AppError::runtime(anyhow::anyhow!(
                "could not bind QUIC endpoint on {}: {error}. If an old StreamDeck Server is still running, quit it from the tray; otherwise set a different [network] port in server.toml.",
                loaded.bind_addr
            ))
        })?;
    let local_addr = endpoint.local_addr().map_err(|error| {
        AppError::runtime(anyhow::anyhow!("could not read bound address: {error}"))
    })?;
    tracing::info!(%local_addr, "QUIC endpoint bound");
    Ok((Arc::new(endpoint), local_addr))
}

/// Bind the QUIC endpoint, taking over the UDP port from a stale StreamDeck
/// server if the initial bind reports `AddrInUse`.
fn bind_with_stale_takeover(
    bind_addr: std::net::SocketAddr,
    identity: &streamdeck_transport::ServerIdentity,
    options: ServerOptions,
) -> Result<ServerEndpoint, TransportError> {
    match ServerEndpoint::bind_with(bind_addr, identity, options) {
        Ok(endpoint) => Ok(endpoint),
        Err(first_error) => {
            #[cfg(target_os = "windows")]
            if is_address_in_use(&first_error) {
                if let Some((pid, name)) = take_over_streamdeck_port(bind_addr.port()) {
                    tracing::warn!(
                        pid,
                        process = %name,
                        port = bind_addr.port(),
                        "stopped a stale StreamDeck Server holding the UDP port; retrying bind"
                    );
                    let mut last_error = first_error;
                    for _ in 0..10 {
                        std::thread::sleep(Duration::from_millis(300));
                        match ServerEndpoint::bind_with(bind_addr, identity, options) {
                            Ok(endpoint) => return Ok(endpoint),
                            Err(error) => last_error = error,
                        }
                    }
                    return Err(last_error);
                }
            }
            Err(first_error)
        }
    }
}

/// True for an OS "address already in use" bind error (Windows WSAEADDRINUSE is
/// 10048; `ErrorKind::AddrInUse` covers other platforms).
#[cfg(any(target_os = "windows", test))]
fn is_address_in_use(error: &TransportError) -> bool {
    matches!(
        error,
        TransportError::Io(error)
            if error.kind() == std::io::ErrorKind::AddrInUse || error.raw_os_error() == Some(10048)
    )
}

/// Find the process that owns `port`, and if it is an old StreamDeck server
/// (installed `streamdeck-server.exe`, a CLI/app variant, or a downloaded
/// `streamDeckv2-server-*` asset), force-stop it and wait for exit.
///
/// Only the process owning the configured UDP port is considered. Elgato's
/// unrelated `StreamDeck.exe` / `streamdeck-mcp.exe` processes are never matched.
#[cfg(target_os = "windows")]
fn take_over_streamdeck_port(port: u16) -> Option<(u32, String)> {
    let script = r#"
$ErrorActionPreference = 'Stop'
$port = __PORT__
$self = __SELF__
$ep = Get-NetUDPEndpoint -LocalPort $port -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $ep) { Write-Output 'NO_OWNER'; exit 0 }
$p = Get-CimInstance Win32_Process -Filter ('ProcessId=' + $ep.OwningProcess) -ErrorAction SilentlyContinue
if (-not $p) { Write-Output 'NO_PROCESS'; exit 0 }
if ($p.ProcessId -eq $self) { Write-Output 'SELF'; exit 0 }
$name = [IO.Path]::GetFileNameWithoutExtension([string]$p.Name).ToLowerInvariant()
if (-not ($name -eq 'streamdeck-server' -or $name -eq 'streamdeck-server-app' -or $name -eq 'streamdeck-server-cli' -or $name.StartsWith('streamdeckv2-server-'))) {
  Write-Output ('OTHER ' + $p.ProcessId + ' ' + $p.Name)
  exit 0
}
try {
  Stop-Process -Id $p.ProcessId -Force -ErrorAction Stop
  Wait-Process -Id $p.ProcessId -Timeout 10 -ErrorAction SilentlyContinue
  Write-Output ('KILLED ' + $p.ProcessId + ' ' + $p.Name)
} catch {
  Write-Output ('FAILED ' + $p.ProcessId + ' ' + $p.Name + ' ' + $_.Exception.Message)
}
"#
    .replace("__PORT__", &port.to_string())
    .replace("__SELF__", &std::process::id().to_string());
    match streamdeck_update::run_powershell(&script, &[]) {
        Ok(output) => {
            let line = output
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("");
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("KILLED") => {
                    let pid = parts.next().and_then(|value| value.parse::<u32>().ok());
                    let name = parts.next().unwrap_or("streamdeck-server").to_owned();
                    if let Some(pid) = pid {
                        Some((pid, name))
                    } else {
                        tracing::warn!(%line, "could not parse stopped server PID");
                        None
                    }
                }
                Some("OTHER") => {
                    let pid = parts.next().unwrap_or("?");
                    let name = parts.next().unwrap_or("?");
                    tracing::warn!(
                        owner_pid = %pid,
                        owner_process = %name,
                        port,
                        "UDP port is held by a non-StreamDeck process; not killing it"
                    );
                    None
                }
                Some("FAILED") => {
                    tracing::warn!(%line, "could not stop the stale StreamDeck server");
                    None
                }
                Some("NO_OWNER" | "NO_PROCESS" | "SELF") => None,
                _ => {
                    tracing::warn!(%line, "unexpected UDP port-owner lookup result");
                    None
                }
            }
        }
        Err(error) => {
            tracing::warn!(%error, port, "UDP port-owner lookup failed");
            None
        }
    }
}

/// Start the mDNS advertisement. Failure is degraded (direct-IP connections
/// still work), matching the architecture's discovery contract.
fn start_advertiser(
    loaded: &LoadedConfig,
    server_id: ServerId,
    fingerprint: CertificateFingerprint,
    local_addr: std::net::SocketAddr,
) -> Option<Arc<Advertiser>> {
    if !loaded.config.discovery.enabled {
        tracing::info!("mDNS discovery is disabled in configuration");
        return None;
    }
    let security = &loaded.config.security;
    let txt = DiscoveryTxt {
        server_id,
        name: loaded.config.identity.name.clone(),
        protocol_version: PROTOCOL_VERSION,
        protocol: TransportProtocol::Quic,
        fingerprint,
        pairing: security.pairing,
        platform: ServerPlatform::current(),
    };
    let options = DiscoveryOptions::new(
        loaded.config.discovery.host_ttl_secs,
        loaded.config.discovery.other_ttl_secs,
    );
    match Advertiser::start_with_supported_protocols(
        txt,
        local_addr.port(),
        options,
        &SUPPORTED_PROTOCOL_VERSIONS,
    ) {
        Ok(advertiser) => {
            tracing::info!(fullname = %advertiser.fullname(), "mDNS service advertised");
            Some(Arc::new(advertiser))
        }
        Err(error) => {
            tracing::error!(
                %error,
                "mDNS advertisement failed; continuing without discovery (clients can still connect by address)"
            );
            None
        }
    }
}

fn log_preflight_warnings(loaded: &LoadedConfig) {
    for warning in loaded.preflight_warnings() {
        tracing::warn!(%warning, "script preflight warning (re-checked before each run)");
    }
}

/// Spawn the PIN rotation task. Fixed PINs never rotate, so no maintenance
/// task is needed for them.
fn spawn_pin_maintenance(
    shutdown: &CancellationToken,
    pairing: &Arc<PairingManager>,
    gui: bool,
    fixed_pin: bool,
) -> Option<JoinHandle<()>> {
    if fixed_pin {
        return None;
    }
    let pairing = Arc::clone(pairing);
    let token = shutdown.clone();
    Some(tokio::spawn(async move {
        let mut interval = tokio::time::interval(PIN_TICK_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                () = token.cancelled() => break,
                _ = interval.tick() => {
                    if let Some(pin) = pairing.tick(Instant::now()).await && !gui {
                        println!();
                        println!("  The pairing PIN expired; a new PIN is shown below.");
                        announce_pin(&pin);
                    }
                }
            }
        }
    }))
}

/// Inputs for the console startup banner.
struct StartupBanner<'a> {
    loaded: &'a LoadedConfig,
    data_dir: &'a Path,
    server_id: ServerId,
    fingerprint: CertificateFingerprint,
    local_addr: std::net::SocketAddr,
    advertiser: Option<&'a Advertiser>,
    input_health: &'a InputHealth,
    profiles: &'a ProfilesState,
}

/// Print the console startup banner (headless presentation only).
async fn announce_startup(banner: StartupBanner<'_>, pairing: &PairingManager) {
    let current_pin = pairing.current_pin(Instant::now()).await;
    print_startup_banner(
        banner.loaded,
        banner.data_dir,
        banner.server_id,
        banner.fingerprint,
        banner.local_addr,
        banner.advertiser,
        banner.input_health,
        current_pin.as_ref(),
        banner.profiles,
    );
}

/// Spawn the accept loop with the configured connection limit.
fn spawn_accept_task(
    endpoint: &Arc<ServerEndpoint>,
    session_ctx: &Arc<SessionContext>,
    max_connections: usize,
    sessions: &TaskTracker,
    shutdown: &CancellationToken,
) -> JoinHandle<()> {
    let permits = Arc::new(Semaphore::new(max_connections));
    let endpoint = Arc::clone(endpoint);
    let ctx = Arc::clone(session_ctx);
    let tracker = sessions.clone();
    let token = shutdown.clone();
    tokio::spawn(async move {
        accept_loop(endpoint, ctx, permits, tracker, token).await;
    })
}

/// `serve` with a choice of presentation (headless console or native GUI
/// hosting).
///
/// In [`Presentation::Gui`] the runtime suppresses the stdout startup banner
/// and console PIN announcements. Interactive pairing approval is delivered as
/// [`ApprovalPrompt`]s through [`RunningServer::take_approval_prompts`]; the
/// GUI must keep the runtime alive and call [`RunningServer::shutdown`] on exit.
pub async fn serve_with_options(
    loaded: LoadedConfig,
    data_dir: PathBuf,
    shutdown: CancellationToken,
    options: ServeOptions,
) -> Result<RunningServer, AppError> {
    let gui = options.presentation == Presentation::Gui;
    let StartupIdentity {
        server_id,
        tls: transport_identity,
        fingerprint,
    } = load_startup_identity(&data_dir)?;
    let stores = load_server_stores(&loaded, &data_dir, gui, options.seed_default_profile)?;
    let (macro_executor, input_worker, input_health) = spawn_input_worker().await;
    let (deck, engine, engine_handle) =
        build_engine(&loaded, &stores.shared_profiles, &data_dir, macro_executor)?;
    let server_info = build_server_info(server_id, &loaded);
    let (endpoint, local_addr) = bind_endpoint(&loaded, &transport_identity)?;
    let advertiser = start_advertiser(&loaded, server_id, fingerprint, local_addr);
    log_preflight_warnings(&loaded);

    if !gui {
        let profiles = stores.shared_profiles.state();
        let banner = StartupBanner {
            loaded: &loaded,
            data_dir: &data_dir,
            server_id,
            fingerprint,
            local_addr,
            advertiser: advertiser.as_deref(),
            input_health: &input_health,
            profiles: &profiles,
        };
        announce_startup(banner, &stores.pairing).await;
    }

    let ServerStores {
        paired,
        shared_profiles,
        access,
        pairing,
        approver,
        approval_prompts,
    } = stores;
    let security = &loaded.config.security;
    let pin_ttl = Duration::from_secs(security.pairing_pin_ttl_secs);
    let approval_timeout = Duration::from_secs(security.pairing_approval_timeout_secs);
    let maintenance =
        spawn_pin_maintenance(&shutdown, &pairing, gui, security.pairing_pin.is_some());

    let identity = Arc::new(ServerIdentity::new(
        server_info,
        loaded.config_path.clone(),
        advertiser.clone(),
    ));
    let presence = Arc::new(PresenceRegistry::new());
    let session_ctx = Arc::new(SessionContext {
        identity: Arc::clone(&identity),
        engine: engine_handle.clone(),
        pairing: Arc::clone(&pairing),
        approver,
        access: Arc::clone(&access),
        presence: Arc::clone(&presence),
        console_announcements: !gui,
        paired: Arc::clone(&paired),
        profiles: Arc::clone(&shared_profiles),
        deck: Arc::clone(&deck),
        sessions: Arc::new(SessionRegistry::new()),
        shutdown: shutdown.clone(),
        input_worker: input_worker.clone(),
        handshake_timeout: HANDSHAKE_TIMEOUT,
        unauth_timeout: SessionContext::unauth_timeout_for(pin_ttl, approval_timeout),
    });

    // Warm the installed-application cache off the critical path so the first
    // client Hello rarely pays for PowerShell/OS enumeration.
    tokio::spawn(async {
        let _ = crate::apps::installed_applications_async().await;
    });

    let sessions = TaskTracker::new();
    let accept_task = spawn_accept_task(
        &endpoint,
        &session_ctx,
        loaded.config.network.max_connections,
        &sessions,
        &shutdown,
    );

    Ok(RunningServer {
        endpoint,
        advertiser,
        accept_task: Some(accept_task),
        sessions,
        engine: Some(engine),
        input_worker,
        maintenance,
        shutdown,
        local_addr,
        server_id,
        fingerprint,
        paired,
        profiles: shared_profiles,
        deck,
        pairing,
        access,
        presence,
        identity,
        approval_prompts,
        engine_handle,
        input_health: input_health.clone(),
        data_dir,
        config_path: loaded.config_path.clone(),
    })
}

/// Poll the input worker's health briefly until it leaves `Starting` (or the
/// short budget elapses). Failure to become ready is reported through health,
/// not as a startup error: macro steps fail fast while scripts keep working.
async fn settled_input_health(worker: &InputWorker) -> InputHealth {
    for _ in 0..20 {
        let health = worker.health();
        if !matches!(health.status, InputStatus::Starting) {
            return health;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    worker.health()
}

/// Accept loop: bounds concurrent connections with a semaphore; excess
/// connections are closed with `overloaded`. Handshake failures are logged at
/// debug level and do not stop the loop.
async fn accept_loop(
    endpoint: Arc<ServerEndpoint>,
    ctx: Arc<SessionContext>,
    permits: Arc<Semaphore>,
    sessions: TaskTracker,
    shutdown: CancellationToken,
) {
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            result = endpoint.accept() => match result {
                Ok(conn) => {
                    if let Ok(permit) = Arc::clone(&permits).try_acquire_owned() {
                        let ctx = Arc::clone(&ctx);
                        sessions.spawn(async move {
                            let _permit = permit;
                            session::run_session(conn, ctx).await;
                        });
                    } else {
                        tracing::warn!(
                            peer = %conn.remote_address(),
                            "connection limit reached; rejecting connection"
                        );
                        conn.close(CLOSE_OVERLOADED.into(), b"too many connections");
                    }
                }
                Err(TransportError::EndpointClosed) => break,
                Err(error) => {
                    // Failed handshake (including wrong pin / missing ALPN);
                    // the peer is already gone. Keep accepting.
                    tracing::debug!(%error, "connection handshake failed");
                }
            }
        }
    }
    tracing::debug!("accept loop stopped");
}

/// Print the human-facing startup banner (console only; no secrets other than
/// the PIN, which is printed separately by [`announce_pin`]).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // one cohesive banner for the operator
fn print_startup_banner(
    loaded: &LoadedConfig,
    data_dir: &Path,
    server_id: ServerId,
    fingerprint: CertificateFingerprint,
    local_addr: std::net::SocketAddr,
    advertiser: Option<&Advertiser>,
    input_health: &InputHealth,
    pin: Option<&PinAnnouncement>,
    profiles: &ProfilesState,
) {
    use std::io::Write as _;

    let cfg = &loaded.config;
    let catalog = loaded.registry.catalog();
    let toggles = catalog
        .actions
        .iter()
        .filter(|action| action.feedback == FeedbackMode::Toggle)
        .count();
    let disabled = catalog
        .actions
        .iter()
        .filter(|action| !action.enabled)
        .count();

    println!();
    println!("StreamDeck v2 server \"{}\" is running", cfg.identity.name);
    println!("  server id:    {server_id}");
    println!("  protocol:     v{PROTOCOL_VERSION} (ALPN streamdeck/2, QUIC over UDP)");
    println!("  listening:    {local_addr}");
    println!("  certificate:  sha256 {fingerprint}");
    println!("  data dir:     {}", data_dir.display());
    println!(
        "  actions:      {} ({} toggle, {} momentary, {} disabled)",
        catalog.actions.len(),
        toggles,
        catalog.actions.len() - toggles,
        disabled
    );
    println!("  scripts:      {}", cfg.scripts.len());
    if profiles.is_initialized() {
        println!(
            "  profiles:     {} shared (revision {}; synced live to all clients)",
            profiles.profiles.len(),
            profiles.revision
        );
    } else {
        println!("  profiles:     none yet (first connected client seeds the shared set)");
    }

    let input_label = match input_health.status {
        InputStatus::Ready => "ready".to_owned(),
        InputStatus::Starting => "starting".to_owned(),
        InputStatus::Unavailable => match &input_health.detail {
            Some(detail) => format!("unavailable ({detail})"),
            None => "unavailable".to_owned(),
        },
        InputStatus::ShuttingDown => "shutting down".to_owned(),
        InputStatus::Stopped => "stopped".to_owned(),
    };
    println!("  input worker: {input_label}");

    match advertiser {
        Some(advertiser) => {
            println!("  mDNS:         {}", advertiser.fullname());
            let status = advertiser.status();
            let addresses: Vec<String> = status
                .local_addresses
                .iter()
                .map(|ip| format!("{ip}:{}", local_addr.port()))
                .collect();
            if !addresses.is_empty() {
                println!("  LAN address:  {}", addresses.join(", "));
            }
            if status.name_conflict {
                println!(
                    "  note:         mDNS instance name was renamed after a conflict; clients key on the server ID"
                );
            }
        }
        None if cfg.discovery.enabled => {
            println!(
                "  mDNS:         unavailable (advertisement failed; see log; connect by address)"
            );
        }
        None => println!("  mDNS:         disabled (connect by address)"),
    }

    if cfg.security.pairing == PairingMode::Pin {
        let pin_kind = if cfg.security.pairing_pin.is_some() {
            "fixed PIN"
        } else {
            "rotating PIN"
        };
        println!(
            "  pairing:      PIN required ({pin_kind}), {} approval",
            cfg.security.pairing_approval
        );
    } else {
        println!("  pairing:      DISABLED — any client on this LAN can connect without a PIN");
    }
    let warnings = loaded.preflight_warnings();
    if !warnings.is_empty() {
        println!(
            "  warnings:     {} script preflight warning(s); re-checked before each run (run --check for details)",
            warnings.len()
        );
    }
    println!();
    if let Some(pin) = pin {
        println!("  Pairing PIN (enter on the phone):");
        announce_pin(pin);
    }
    if cfg.security.pairing == PairingMode::Pin {
        println!(
            "  The operator sees pairing requests in this console and must approve them ({} approval).",
            cfg.security.pairing_approval
        );
    }
    println!("  Press Ctrl-C to stop the server.");
    println!();
    if let Err(error) = std::io::stdout().flush() {
        tracing::warn!(%error, "could not flush stdout after printing the startup banner");
    }
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(error) => {
                tracing::warn!(%error, "could not install SIGTERM handler; waiting for Ctrl-C only");
                if let Err(error) = tokio::signal::ctrl_c().await {
                    tracing::warn!(%error, "Ctrl-C handler failed");
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::warn!(%error, "Ctrl-C handler failed");
        }
    }
}

/// Full CLI run: load + validate config, initialize logging, install the
/// shutdown signal handler, start serving, and shut down gracefully.
pub async fn run_cli(
    config_path: &Path,
    data_dir_override: Option<&Path>,
    log_level_override: Option<LogLevel>,
    pairing_overrides: &PairingOverrides,
) -> Result<(), AppError> {
    let mut loaded = load_config(config_path).map_err(AppError::config)?;
    apply_pairing_overrides(&mut loaded, pairing_overrides).map_err(AppError::config)?;
    let data_dir = resolve_data_dir(data_dir_override).map_err(AppError::runtime)?;
    ensure_data_dir(&data_dir).map_err(AppError::runtime)?;

    let log_path = if loaded.config.logging.file {
        Some(server_log_path(&data_dir))
    } else {
        None
    };
    let logging_guard = init_logging(
        loaded.config.logging.level,
        log_level_override,
        log_path.as_ref(),
    )
    .map_err(|error| AppError::runtime(anyhow::Error::new(error)))?;

    tracing::info!(
        config = %loaded.config_path.display(),
        data_dir = %data_dir.display(),
        "starting StreamDeck v2 server"
    );

    let shutdown = CancellationToken::new();
    let signal_token = shutdown.clone();
    let signal_task = tokio::spawn(async move {
        wait_for_shutdown_signal().await;
        tracing::info!("shutdown signal received");
        signal_token.cancel();
    });

    let server = match serve_with_options(
        loaded,
        data_dir,
        shutdown.clone(),
        ServeOptions {
            seed_default_profile: true,
            ..ServeOptions::default()
        },
    )
    .await
    {
        Ok(server) => server,
        Err(error) => {
            signal_task.abort();
            logging_guard.flush();
            return Err(error);
        }
    };

    shutdown.cancelled().await;
    signal_task.abort();
    let result = server.shutdown().await;
    tracing::info!("shutdown complete");
    logging_guard.flush();
    result
}

/// Resolve the data directory for CLI use (`--data-dir` or
/// `STREAMDECK_DATA_DIR` or OS app data).
pub fn resolve_cli_data_dir(explicit: Option<&Path>) -> Result<PathBuf, AppError> {
    resolve_data_dir(explicit).map_err(AppError::runtime)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use std::path::Path;

    fn repo_config() -> PathBuf {
        // Test fixture with the 16 fixture actions / 9 fixture scripts.
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("demo")
            .join("server.toml")
    }

    #[test]
    fn check_summary_lists_actions_scripts_and_identity() {
        let loaded = load_config(&repo_config()).expect("example config");
        let data_dir = std::env::temp_dir().join("streamdeck-server-check-summary-does-not-exist");
        let summary = build_check_summary(&loaded, &data_dir, None, None);
        assert!(summary.contains("configuration: OK"));
        assert!(summary.contains("Streaming Rig"));
        assert!(summary.contains("mic.toggle"));
        assert!(summary.contains("demo.fail"));
        assert!(summary.contains("hello_python"));
        assert!(summary.contains("actions:        16"));
        assert!(summary.contains("scripts:        9"));
        assert!(summary.contains("not created yet"));
    }

    #[test]
    fn check_summary_reflects_pairing_overrides_without_printing_the_pin() {
        let mut loaded = load_config(&repo_config()).expect("example config");
        apply_pairing_overrides(
            &mut loaded,
            &PairingOverrides {
                pairing_pin: Some(streamdeck_protocol::PairingPin::new("246810").expect("pin")),
                pairing_approval: Some(PairingApproval::Auto),
                ..PairingOverrides::default()
            },
        )
        .expect("override");
        let data_dir = std::env::temp_dir().join("streamdeck-check-fixed-pin");
        let summary = build_check_summary(&loaded, &data_dir, None, None);
        assert!(summary.contains("fixed PIN set"));
        assert!(summary.contains("auto approval"));
        assert!(
            !summary.contains("246810"),
            "--check must never print the fixed PIN"
        );

        let mut loaded = load_config(&repo_config()).expect("example config");
        apply_pairing_overrides(
            &mut loaded,
            &PairingOverrides {
                pairing: Some(PairingMode::Disabled),
                ..PairingOverrides::default()
            },
        )
        .expect("disable");
        let summary = build_check_summary(&loaded, &data_dir, None, None);
        assert!(summary.contains("no PIN required"));
    }

    #[test]
    fn unpair_target_parses_all_and_client_ids() {
        assert_eq!(
            "all".parse::<UnpairTarget>().expect("all"),
            UnpairTarget::All
        );
        assert_eq!(
            "ALL".parse::<UnpairTarget>().expect("all uppercase"),
            UnpairTarget::All
        );
        let id = ClientId::new();
        assert_eq!(
            id.to_string().parse::<UnpairTarget>().expect("uuid"),
            UnpairTarget::Client(id)
        );
        assert!("not-a-client-id".parse::<UnpairTarget>().is_err());
    }

    #[test]
    fn offline_list_and_unpair_commands_edit_the_pairings_file() {
        use streamdeck_protocol::DisplayName;

        let dir = std::env::temp_dir().join(format!("streamdeck-unpair-cli-{}", ServerId::new()));
        ensure_data_dir(&dir).expect("temp data dir");
        let path = dir.join(PAIRED_CLIENTS_FILE);
        let store = PairedClients::load(path.clone()).expect("empty store");
        let client = ClientId::new();
        let token = crate::pairing::generate_token().expect("token");
        store
            .add_or_replace(client, DisplayName::new("Phone").expect("name"), &token)
            .expect("add pairing");

        list_paired_cli(Some(&dir)).expect("list command");
        unpair_cli(Some(&dir), &UnpairTarget::All).expect("unpair all");
        let reloaded = PairedClients::load(path).expect("reload");
        assert!(reloaded.is_empty());
        assert!(!reloaded.verify_token(&client, &token));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_summary_reports_existing_identity() {
        let loaded = load_config(&repo_config()).expect("example config");
        let server_id = ServerId::new();
        let summary = build_check_summary(
            &loaded,
            Path::new("/tmp/streamdeck-data"),
            Some(server_id),
            Some(LogLevel::Debug),
        );
        assert!(summary.contains(&server_id.to_string()));
        assert!(summary.contains("existing identity"));
        assert!(summary.contains("log level:      debug (from --log-level)"));
    }

    #[test]
    fn server_info_reports_resolvable_script_languages_and_honors_overrides() {
        use streamdeck_script::InterpreterOverride;

        let mut loaded = load_config(&repo_config()).expect("example config");
        for runner in [
            ScriptRunnerKind::Python,
            ScriptRunnerKind::Sh,
            ScriptRunnerKind::Bash,
            ScriptRunnerKind::Pwsh,
            ScriptRunnerKind::Powershell,
        ] {
            loaded.config.runner.interpreters.insert(
                runner,
                InterpreterOverride {
                    program: "definitely-not-a-real-interpreter-xyz".to_owned(),
                    args: Vec::new(),
                },
            );
        }

        let unavailable = build_server_info(ServerId::new(), &loaded);
        assert_eq!(unavailable.available_script_languages, Some(Vec::new()));

        loaded.config.runner.interpreters.insert(
            ScriptRunnerKind::Python,
            InterpreterOverride {
                program: std::env::current_exe()
                    .expect("current test executable")
                    .to_string_lossy()
                    .into_owned(),
                args: Vec::new(),
            },
        );
        let available = build_server_info(ServerId::new(), &loaded);
        assert_eq!(
            available.available_script_languages,
            Some(vec![ScriptLanguage::Python])
        );
    }
}

#[cfg(test)]
mod bind_error_tests {
    use super::is_address_in_use;
    use streamdeck_transport::TransportError;

    #[test]
    fn detects_windows_address_in_use_error() {
        let error = TransportError::Io(std::io::Error::from_raw_os_error(10048));
        assert!(is_address_in_use(&error));
    }

    #[test]
    fn ignores_other_io_errors() {
        let error = TransportError::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "denied",
        ));
        assert!(!is_address_in_use(&error));
    }
}
