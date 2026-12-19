//! Connection supervisor: one actor-style session task per selected server.
//!
//! Responsibilities:
//!
//! * pinned TLS connection (`ClientEndpoint::connect`) with address fallback;
//! * `Hello` token authentication, PIN pairing (`Pair` → approval wait →
//!   `PairAccepted` → token `Hello`), and pairing failure reporting;
//! * control-stream RPCs (`Execute`, `Ping`, shared-profile operations) with
//!   timeouts;
//! * event-stream consumption (`Snapshot`, `ActionStateChanged`,
//!   `ExecutionFinished`, `ProfilesChanged`, `ServerShutdown`) into
//!   [`StateProjection`], with shared profiles applied to the local cache;
//! * shared-profile bootstrap on first connect and real-time convergence on
//!   every `ProfilesChanged` event;
//! * optimistic execute + feedback, reconnect with exponential backoff, and
//!   single-tap server switching.
//!
//! The UI never sees bearer tokens: they are read/written only through
//! [`ClientStore`] inside this module and are redacted in `Debug` output.

use std::{
    fmt,
    net::SocketAddr,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use streamdeck_protocol::{
    ActionCatalog, ActionId, ClientInfo, ClientPlatform, ClientRequest, CustomAction, DisplayName,
    ErrorCode, InstalledApplication, PROTOCOL_VERSION, PairingMode, PairingPin, Profile,
    ProfileBundle, ProfileId, ProfileImportMode, ProfilesState, ReplyFrame, RequestFrame,
    RequestId, RpcError, ServerEvent, ServerId, ServerInfo, ServerReply, SystemActionDescriptor,
    UserAccountDescriptor, wire::validate_catalog,
};
use streamdeck_transport::{
    ClientEndpoint, accept_event_stream, open_control_stream,
    quinn::{Connection, RecvStream, SendStream},
    read_frame, write_frame,
};
use tokio::{
    sync::{broadcast, mpsc, oneshot},
    task::AbortHandle,
    time::timeout,
};
use tracing::{debug, warn};

use crate::{
    discovery::{DiscoveryManager, ServerCache, lock_cache},
    error::CoreError,
    events::ClientEvent,
    profiles::ProfileStore,
    state::{ProjectionEffect, StateProjection},
    storage::{ClientStore, now_ms},
};

/// Timeout for normal control RPCs (`Hello`, `Execute`, `Ping`, snapshot).
const RPC_TIMEOUT: Duration = Duration::from_secs(5);
/// Pairing can wait for the operator approval prompt on the PC.
const PAIR_TIMEOUT: Duration = Duration::from_secs(65);
/// Timeout for accepting the event stream and reading the first snapshot.
const EVENT_STREAM_TIMEOUT: Duration = Duration::from_secs(8);
/// Capacity of the internal event forwarding channel.
const EVENT_CHANNEL_CAPACITY: usize = 64;

/// High-level connection phase exposed to the UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionPhase {
    /// No selected server / no session.
    #[default]
    Disconnected,
    /// Resolving an address and performing the pinned QUIC/TLS handshake.
    Connecting,
    /// `Hello` handshake / token authentication in progress.
    Authenticating,
    /// Waiting for a PIN and/or PC approval.
    Pairing,
    /// Authenticated; accepting the event stream and first snapshot.
    Syncing,
    /// Session active; catalog and snapshot received.
    Connected,
    /// Session lost; retrying with backoff.
    Reconnecting,
    /// Non-retryable session error (for example fingerprint change).
    Error,
}

impl ConnectionPhase {
    /// Stable wire name for DTOs/logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "disconnected",
            Self::Connecting => "connecting",
            Self::Authenticating => "authenticating",
            Self::Pairing => "pairing",
            Self::Syncing => "syncing",
            Self::Connected => "connected",
            Self::Reconnecting => "reconnecting",
            Self::Error => "error",
        }
    }
}

/// Pairing sub-state while [`ConnectionPhase::Pairing`] is active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PairingPhase {
    /// Not pairing.
    #[default]
    Idle,
    /// A six-digit PIN is required.
    PinRequired,
    /// PIN submitted; waiting for operator approval on the PC.
    AwaitingApproval,
    /// Last attempt failed; a new PIN may be retried.
    Failed,
}

impl PairingPhase {
    /// Stable wire name for DTOs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::PinRequired => "pin_required",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Failed => "failed",
        }
    }
}

/// UI-facing connection/pairing/state view. Cheap to clone for DTO snapshots.
#[derive(Clone, Debug, Default)]
pub struct SupervisorView {
    /// Current connection phase.
    pub phase: ConnectionPhase,
    /// Server being connected/connected.
    pub server_id: Option<ServerId>,
    /// Server display name, once learned.
    pub server_name: Option<String>,
    /// Human-readable status/diagnostic message.
    pub message: Option<String>,
    /// Reconnect attempt counter (0 when not reconnecting).
    pub attempt: u32,
    /// Next reconnect delay, when known.
    pub reconnect_in_ms: Option<u64>,
    /// Pairing sub-state.
    pub pairing: PairingPhase,
    /// Pairing guidance/error message.
    pub pairing_message: Option<String>,
    /// Catalog, authoritative state, optimistic pending, and flashes.
    pub projection: StateProjection,
    /// Last measured ping RTT.
    pub rtt_ms: Option<u64>,
    /// Applications installed on the connected PC (for the editor's picker).
    pub applications: Vec<InstalledApplication>,
    /// OS-level actions offered by the connected PC (shutdown, sleep, ...).
    pub system_actions: Vec<SystemActionDescriptor>,
    /// Local OS user accounts advertised by the connected PC (switch keys).
    pub user_accounts: Vec<UserAccountDescriptor>,
}

/// One shared-profile mutation requested by the UI/shell.
enum ProfileRequest {
    Save(Profile),
    Delete(ProfileId),
    Activate(ProfileId),
    Import {
        bundle: ProfileBundle,
        mode: ProfileImportMode,
    },
    SaveCustomAction(CustomAction),
    DeleteCustomAction(ActionId),
}

/// Outcome of an accepted shared-profile RPC.
#[derive(Clone, Debug)]
struct ProfileRpcResult {
    state: ProfilesState,
    added: u32,
    replaced: u32,
}

enum SessionCommand {
    SubmitPin(PairingPin),
    Execute {
        request_id: RequestId,
        action_id: ActionId,
    },
    Ping {
        nonce: u64,
        reply: oneshot::Sender<Result<u64, CoreError>>,
    },
    RenameServer {
        name: DisplayName,
        reply: oneshot::Sender<Result<ServerInfo, CoreError>>,
    },
    SetUserCredential {
        username: String,
        password: String,
        reply: oneshot::Sender<Result<(), CoreError>>,
    },
    Profile {
        request: ProfileRequest,
        reply: oneshot::Sender<Result<ProfileRpcResult, CoreError>>,
    },
}

#[derive(Debug)]
struct SupervisorShared {
    view: SupervisorView,
    selected: Option<ServerId>,
    session_tx: Option<mpsc::Sender<SessionCommand>>,
    session_abort: Option<AbortHandle>,
    generation: u64,
}

#[derive(Clone)]
struct SessionContext {
    shared: Arc<Mutex<SupervisorShared>>,
    event_tx: broadcast::Sender<ClientEvent>,
    store: ClientStore,
    profiles: Arc<Mutex<ProfileStore>>,
    cache: Arc<Mutex<ServerCache>>,
    discovery: Option<Arc<DiscoveryManager>>,
    endpoint: Arc<ClientEndpoint>,
    app_version: String,
}

impl fmt::Debug for SessionContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionContext")
            .field("app_version", &self.app_version)
            .finish_non_exhaustive()
    }
}

enum RpcFailure {
    Timeout,
    Closed,
    Transport(String),
    Protocol(String),
}

impl fmt::Display for RpcFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => f.write_str("the PC did not reply in time"),
            Self::Closed => f.write_str("the connection was closed"),
            Self::Transport(message) => write!(f, "connection error: {message}"),
            Self::Protocol(message) => write!(f, "protocol error: {message}"),
        }
    }
}

enum HelloOutcome {
    Accepted {
        server: ServerInfo,
        catalog: ActionCatalog,
        profiles: ProfilesState,
        applications: Vec<InstalledApplication>,
        system_actions: Vec<SystemActionDescriptor>,
        user_accounts: Vec<UserAccountDescriptor>,
    },
    PairingRequired {
        server: ServerInfo,
        pairing: PairingMode,
    },
    Fatal(String),
}

/// Owns the selected server's session task and exposes the typed client API.
pub struct ConnectionSupervisor {
    shared: Arc<Mutex<SupervisorShared>>,
    event_tx: broadcast::Sender<ClientEvent>,
    store: ClientStore,
    profiles: Arc<Mutex<ProfileStore>>,
    cache: Arc<Mutex<ServerCache>>,
    discovery: Option<Arc<DiscoveryManager>>,
    endpoint: Arc<ClientEndpoint>,
    app_version: Arc<String>,
}

impl fmt::Debug for ConnectionSupervisor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionSupervisor")
            .field("view", &self.view())
            .finish_non_exhaustive()
    }
}

impl ConnectionSupervisor {
    /// Create the supervisor. Requires a Tokio runtime context (endpoint bind).
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the QUIC client endpoint cannot be created.
    pub fn new(
        store: ClientStore,
        profiles: Arc<Mutex<ProfileStore>>,
        cache: Arc<Mutex<ServerCache>>,
        discovery: Option<Arc<DiscoveryManager>>,
        event_tx: broadcast::Sender<ClientEvent>,
        app_version: impl Into<String>,
    ) -> Result<Self, CoreError> {
        let endpoint = Arc::new(ClientEndpoint::new()?);
        Ok(Self {
            shared: Arc::new(Mutex::new(SupervisorShared {
                view: SupervisorView::default(),
                selected: None,
                session_tx: None,
                session_abort: None,
                generation: 0,
            })),
            event_tx,
            store,
            profiles,
            cache,
            discovery,
            endpoint,
            app_version: Arc::new(app_version.into()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, SupervisorShared> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Current immutable view for DTO snapshots.
    #[must_use]
    pub fn view(&self) -> SupervisorView {
        self.lock().view.clone()
    }

    /// Currently selected server.
    #[must_use]
    pub fn selected_server(&self) -> Option<ServerId> {
        self.lock().selected
    }

    fn emit(&self, event: ClientEvent) {
        let _ = self.event_tx.send(event);
    }

    fn session_context(&self) -> SessionContext {
        SessionContext {
            shared: Arc::clone(&self.shared),
            event_tx: self.event_tx.clone(),
            store: self.store.clone(),
            profiles: Arc::clone(&self.profiles),
            cache: Arc::clone(&self.cache),
            discovery: self.discovery.clone(),
            endpoint: Arc::clone(&self.endpoint),
            app_version: (*self.app_version).clone(),
        }
    }

    /// Select and connect to a server. Switching aborts the previous session
    /// first (single-tap switch) and clears transient state.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::Store`] when persisting the last selected server fails.
    pub fn select_server(&self, server_id: ServerId) -> Result<(), CoreError> {
        let server_name = {
            let cache = lock_cache(&self.cache);
            cache.display_name(server_id).map(|name| name.to_string())
        };
        let context = self.session_context();
        let generation;
        {
            let mut shared = self.lock();
            shared.generation = shared.generation.wrapping_add(1);
            generation = shared.generation;
            if let Some(abort) = shared.session_abort.take() {
                abort.abort();
            }
            let (tx, rx) = mpsc::channel(32);
            shared.selected = Some(server_id);
            shared.session_tx = Some(tx);
            shared.view = SupervisorView {
                phase: ConnectionPhase::Connecting,
                server_id: Some(server_id),
                server_name,
                message: Some("Connecting…".to_owned()),
                ..SupervisorView::default()
            };
            drop(shared);
            let handle = tokio::spawn(run_session(context, server_id, rx, generation));
            let mut shared = self.lock();
            if shared.generation == generation {
                shared.session_abort = Some(handle.abort_handle());
            }
        }
        let _ = self.store.set_last_server(Some(server_id));
        self.emit(ClientEvent::ConnectionChanged);
        self.emit(ClientEvent::CatalogChanged);
        self.emit(ClientEvent::StateChanged);
        Ok(())
    }

    /// Disconnect and clear the selection.
    pub fn disconnect(&self) {
        self.reset_session(None, "Disconnected");
        let _ = self.store.set_last_server(None);
    }

    /// Cancel an in-progress pairing and return to the server picker.
    pub fn cancel_pairing(&self) {
        self.reset_session(None, "Pairing cancelled");
        let _ = self.store.set_last_server(None);
    }

    fn reset_session(&self, message: Option<&str>, fallback_message: &str) {
        let mut shared = self.lock();
        shared.generation = shared.generation.wrapping_add(1);
        if let Some(abort) = shared.session_abort.take() {
            abort.abort();
        }
        shared.selected = None;
        shared.session_tx = None;
        shared.view = SupervisorView {
            phase: ConnectionPhase::Disconnected,
            message: Some(message.unwrap_or(fallback_message).to_owned()),
            ..SupervisorView::default()
        };
        drop(shared);
        self.emit(ClientEvent::ConnectionChanged);
        self.emit(ClientEvent::CatalogChanged);
        self.emit(ClientEvent::StateChanged);
        self.emit(ClientEvent::PairingChanged);
    }

    /// Forget a server's pinned fingerprint/token. If it is selected, the
    /// session is disconnected; the discovered server then appears unpaired.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::Store`] when the store cannot be written.
    pub fn forget_server(&self, server_id: ServerId) -> Result<(), CoreError> {
        let selected = self.selected_server() == Some(server_id);
        self.store.forget_server(server_id)?;
        if selected {
            self.reset_session(Some("Server pairing forgotten"), "Server pairing forgotten");
            let _ = self.store.set_last_server(None);
        }
        self.emit(ClientEvent::ServersChanged);
        Ok(())
    }

    /// Submit a six-digit pairing PIN for the active pairing session.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::InvalidPin`] for a malformed PIN or
    /// [`CoreError::PairingNotActive`] when no pairing is in progress.
    pub async fn submit_pin(&self, pin: &str) -> Result<(), CoreError> {
        let parsed =
            PairingPin::new(pin).map_err(|error| CoreError::InvalidPin(error.to_string()))?;
        let tx = {
            let shared = self.lock();
            if shared.view.phase != ConnectionPhase::Pairing {
                return Err(CoreError::PairingNotActive);
            }
            shared
                .session_tx
                .clone()
                .ok_or(CoreError::PairingNotActive)?
        };
        tx.send(SessionCommand::SubmitPin(parsed))
            .await
            .map_err(|_| CoreError::PairingNotActive)
    }

    /// Send an optimistic execute request for an action. Rejects duplicates
    /// while a local request for the same action is still in flight.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`], [`CoreError::UnknownAction`],
    /// [`CoreError::ActionDisabled`], or [`CoreError::ActionBusy`].
    pub async fn execute_action(&self, action_id: ActionId) -> Result<(), CoreError> {
        let (tx, generation, request_id) = {
            let mut shared = self.lock();
            if shared.view.phase != ConnectionPhase::Connected {
                return Err(CoreError::NotConnected);
            }
            let descriptor = {
                let catalog = shared
                    .view
                    .projection
                    .catalog()
                    .ok_or(CoreError::NotConnected)?;
                catalog.get(&action_id).cloned()
            };
            let Some(descriptor) = descriptor else {
                return Err(CoreError::UnknownAction);
            };
            if !descriptor.enabled {
                return Err(CoreError::ActionDisabled);
            }
            if shared.view.projection.pending_for_action(&action_id) {
                return Err(CoreError::ActionBusy);
            }
            let tx = shared.session_tx.clone().ok_or(CoreError::NotConnected)?;
            let request_id = RequestId::new();
            shared
                .view
                .projection
                .optimistic_execute(request_id, action_id.clone(), now_ms());
            (tx, shared.generation, request_id)
        };
        self.emit(ClientEvent::StateChanged);
        if tx
            .send(SessionCommand::Execute {
                request_id,
                action_id: action_id.clone(),
            })
            .await
            .is_err()
        {
            let feedback = {
                let mut shared = self.lock();
                if shared.generation != generation {
                    return Err(CoreError::NotConnected);
                }
                shared.view.projection.fail_execute(
                    request_id,
                    action_id,
                    "connection closed before the request was sent".to_owned(),
                    now_ms(),
                )
            };
            self.emit(ClientEvent::ActionFeedback(feedback));
            self.emit(ClientEvent::StateChanged);
            return Err(CoreError::NotConnected);
        }
        Ok(())
    }

    /// Measure round-trip latency with a control-stream `Ping`.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a timeout/transport error.
    pub async fn ping(&self) -> Result<u64, CoreError> {
        let (tx, (reply_tx, reply_rx)) = {
            let shared = self.lock();
            if shared.view.phase != ConnectionPhase::Connected {
                return Err(CoreError::NotConnected);
            }
            let tx = shared.session_tx.clone().ok_or(CoreError::NotConnected)?;
            (tx, oneshot::channel())
        };
        if tx
            .send(SessionCommand::Ping {
                nonce: now_ms(),
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return Err(CoreError::NotConnected);
        }
        let rtt = timeout(RPC_TIMEOUT + Duration::from_secs(1), reply_rx)
            .await
            .map_err(|_| CoreError::Internal("ping timed out".to_owned()))?
            .map_err(|_| CoreError::NotConnected)?
            .map_err(|error| CoreError::Internal(error.to_string()))?;
        {
            let mut shared = self.lock();
            shared.view.rtt_ms = Some(rtt);
        }
        self.emit(ClientEvent::PingResult { rtt_ms: rtt });
        self.emit(ClientEvent::ConnectionChanged);
        Ok(rtt)
    }

    /// Rename the connected PC live.
    ///
    /// The server validates and persists the new name, updates its mDNS
    /// advertisement, and broadcasts the change to every connected client. This
    /// client's header, server-list cache, and stored pairing name are updated
    /// before the method resolves; the rename also arrives as a
    /// `ServerRenamed` event.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] when no session is active, or a
    /// rejected/invalid-input error from the server (for example a read-only
    /// config file).
    pub async fn rename_server(&self, name: DisplayName) -> Result<ServerInfo, CoreError> {
        let (tx, (reply_tx, reply_rx)) = {
            let shared = self.lock();
            if shared.view.phase != ConnectionPhase::Connected {
                return Err(CoreError::NotConnected);
            }
            let tx = shared.session_tx.clone().ok_or(CoreError::NotConnected)?;
            (tx, oneshot::channel())
        };
        if tx
            .send(SessionCommand::RenameServer {
                name,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return Err(CoreError::NotConnected);
        }
        timeout(RPC_TIMEOUT + Duration::from_secs(1), reply_rx)
            .await
            .map_err(|_| CoreError::Internal("rename timed out".to_owned()))?
            .map_err(|_| CoreError::NotConnected)?
    }

    /// Store (or clear, with an empty password) a local account's switch
    /// credential through the server's Windows helper. The password is never
    /// persisted by the client, snapshots, or profiles.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error (for
    /// example a missing switch helper, unknown account, or timeout).
    pub async fn set_user_credential(
        &self,
        username: String,
        password: String,
    ) -> Result<(), CoreError> {
        let (tx, (reply_tx, reply_rx)) = {
            let shared = self.lock();
            if shared.view.phase != ConnectionPhase::Connected {
                return Err(CoreError::NotConnected);
            }
            let tx = shared.session_tx.clone().ok_or(CoreError::NotConnected)?;
            (tx, oneshot::channel())
        };
        if tx
            .send(SessionCommand::SetUserCredential {
                username,
                password,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return Err(CoreError::NotConnected);
        }
        timeout(RPC_TIMEOUT + Duration::from_secs(3), reply_rx)
            .await
            .map_err(|_| CoreError::Internal("credential save timed out".to_owned()))?
            .map_err(|_| CoreError::NotConnected)?
    }

    /// Create or update one shared profile on the connected server.
    ///
    /// The server validates and persists the set, broadcasts the change to every
    /// connected client, and returns the authoritative state. This client's
    /// cache is updated from that state before the method resolves.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] when no session is active, or a
    /// rejected/invalid-input error from the server.
    pub async fn save_profile(&self, profile: Profile) -> Result<ProfilesState, CoreError> {
        self.profile_rpc(ProfileRequest::Save(profile))
            .await
            .map(|r| r.state)
    }

    /// Delete one shared profile.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error (for
    /// example deleting the last profile or an unknown ID).
    pub async fn delete_profile(&self, profile_id: ProfileId) -> Result<ProfilesState, CoreError> {
        self.profile_rpc(ProfileRequest::Delete(profile_id))
            .await
            .map(|r| r.state)
    }

    /// Select the shared active profile for the connected server.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error.
    pub async fn activate_profile(
        &self,
        profile_id: ProfileId,
    ) -> Result<ProfilesState, CoreError> {
        self.profile_rpc(ProfileRequest::Activate(profile_id))
            .await
            .map(|r| r.state)
    }

    /// Merge or replace the shared profile set from a portable bundle.
    ///
    /// Returns `(state, added, replaced)` from the server.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error.
    pub async fn import_profiles(
        &self,
        bundle: ProfileBundle,
        mode: ProfileImportMode,
    ) -> Result<(ProfilesState, u32, u32), CoreError> {
        let result = self
            .profile_rpc(ProfileRequest::Import { bundle, mode })
            .await?;
        Ok((result.state, result.added, result.replaced))
    }

    /// Create or replace one app-authored action (inline script/steps) on the
    /// connected server; the server compiles it and broadcasts `CatalogChanged`.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error.
    pub async fn save_custom_action(
        &self,
        action: CustomAction,
    ) -> Result<ProfilesState, CoreError> {
        self.profile_rpc(ProfileRequest::SaveCustomAction(action))
            .await
            .map(|result| result.state)
    }

    /// Delete one app-authored action; keys bound to it become unavailable.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error.
    pub async fn delete_custom_action(
        &self,
        action_id: ActionId,
    ) -> Result<ProfilesState, CoreError> {
        self.profile_rpc(ProfileRequest::DeleteCustomAction(action_id))
            .await
            .map(|result| result.state)
    }

    async fn profile_rpc(&self, request: ProfileRequest) -> Result<ProfileRpcResult, CoreError> {
        let (tx, reply_rx) = {
            let shared = self.lock();
            if shared.view.phase != ConnectionPhase::Connected {
                return Err(CoreError::NotConnected);
            }
            let tx = shared.session_tx.clone().ok_or(CoreError::NotConnected)?;
            let (reply_tx, reply_rx) = oneshot::channel();
            (tx, (reply_tx, reply_rx))
        };
        let (reply_tx, reply_rx) = reply_rx;
        if tx
            .send(SessionCommand::Profile {
                request,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return Err(CoreError::NotConnected);
        }
        timeout(RPC_TIMEOUT + Duration::from_secs(1), reply_rx)
            .await
            .map_err(|_| CoreError::Internal("profile update timed out".to_owned()))?
            .map_err(|_| CoreError::NotConnected)?
    }
}

fn lock_shared(shared: &Arc<Mutex<SupervisorShared>>) -> MutexGuard<'_, SupervisorShared> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lock_profiles(profiles: &Arc<Mutex<ProfileStore>>) -> MutexGuard<'_, ProfileStore> {
    profiles
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Resolve the local active profile for bootstrap: server-specific preference,
/// then global preference, then the first local profile.
fn local_active_profile(
    ctx: &SessionContext,
    server_id: ServerId,
    profiles: &[Profile],
) -> Option<ProfileId> {
    ctx.store
        .preferences()
        .active_profile_for(Some(server_id))
        .filter(|id| profiles.iter().any(|profile| profile.id == *id))
        .or_else(|| profiles.first().map(|profile| profile.id))
}

/// Apply authoritative shared profile state to the local cache and active
/// preference. Empty/uninitialized state is ignored (never wipes local profiles).
fn apply_profiles_state(
    ctx: &SessionContext,
    server_id: ServerId,
    state: &ProfilesState,
) -> Result<(), CoreError> {
    if !state.is_initialized() {
        return Ok(());
    }
    {
        let mut profiles = lock_profiles(&ctx.profiles);
        profiles.replace_all(state.profiles.clone(), state.custom_actions.clone())?;
    }
    let active = state
        .active_profile_id
        .filter(|id| state.profiles.iter().any(|profile| profile.id == *id))
        .or_else(|| state.profiles.first().map(|profile| profile.id));
    if let Some(active) = active {
        ctx.store.set_active_profile(Some(server_id), active)?;
    }
    Ok(())
}

fn emit_profiles_events(ctx: &SessionContext) {
    emit(ctx, ClientEvent::ProfilesChanged);
    emit(ctx, ClientEvent::ActiveProfileChanged);
}

fn profile_request_frame(request: ProfileRequest) -> RequestFrame {
    let request = match request {
        ProfileRequest::Save(profile) => ClientRequest::ProfileSave { profile },
        ProfileRequest::Delete(profile_id) => ClientRequest::ProfileDelete { profile_id },
        ProfileRequest::Activate(profile_id) => ClientRequest::ProfileActivate { profile_id },
        ProfileRequest::Import { bundle, mode } => ClientRequest::ProfilesImport { bundle, mode },
        ProfileRequest::SaveCustomAction(action) => ClientRequest::CustomActionSave { action },
        ProfileRequest::DeleteCustomAction(action_id) => {
            ClientRequest::CustomActionDelete { action_id }
        }
    };
    RequestFrame {
        id: RequestId::new(),
        request,
    }
}

fn profile_rpc_error(error: RpcError) -> CoreError {
    CoreError::Rejected(format!("{}: {}", error.code, error.message))
}

fn update_view<F: FnOnce(&mut SupervisorView)>(
    ctx: &SessionContext,
    generation: u64,
    update: F,
) -> bool {
    let mut shared = lock_shared(&ctx.shared);
    if shared.generation != generation {
        return false;
    }
    update(&mut shared.view);
    true
}

fn emit(ctx: &SessionContext, event: ClientEvent) {
    let _ = ctx.event_tx.send(event);
}

/// Apply a live PC rename to the header, discovery cache, and stored pairing name.
fn apply_server_renamed(
    ctx: &SessionContext,
    generation: u64,
    server_id: ServerId,
    server: &ServerInfo,
) -> bool {
    let fingerprint = lock_cache(&ctx.cache)
        .route(server_id)
        .map(|route| route.txt.fingerprint);
    let _ = lock_cache(&ctx.cache).rename_server(server_id, server.name.clone());
    {
        let mut shared = lock_shared(&ctx.shared);
        if shared.generation != generation {
            return false;
        }
        if shared.selected == Some(server_id) {
            shared.view.server_name = Some(server.name.to_string());
        }
    }
    if let Some(fingerprint) = fingerprint {
        let _ = ctx
            .store
            .save_pairing(server_id, fingerprint, None, Some(server.name.clone()));
    }
    emit(ctx, ClientEvent::ServersChanged);
    emit(ctx, ClientEvent::ConnectionChanged);
    true
}

fn set_connection(
    ctx: &SessionContext,
    generation: u64,
    phase: ConnectionPhase,
    message: Option<String>,
) -> bool {
    let changed = update_view(ctx, generation, |view| {
        view.phase = phase;
        view.message = message;
        if phase != ConnectionPhase::Reconnecting {
            view.reconnect_in_ms = None;
        }
    });
    if changed {
        emit(ctx, ClientEvent::ConnectionChanged);
    }
    changed
}

fn set_pairing(
    ctx: &SessionContext,
    generation: u64,
    phase: PairingPhase,
    message: Option<String>,
) -> bool {
    let changed = update_view(ctx, generation, |view| {
        view.pairing = phase;
        view.pairing_message = message;
    });
    if changed {
        emit(ctx, ClientEvent::PairingChanged);
        emit(ctx, ClientEvent::ConnectionChanged);
    }
    changed
}

fn backoff_delay(attempt: u32) -> Duration {
    let exponential = 250u64.saturating_mul(1u64 << attempt.min(5));
    let base = exponential.min(5_000);
    let jitter = now_ms() % 200;
    Duration::from_millis(base + jitter)
}

async fn rpc_frame(
    send: &mut SendStream,
    recv: &mut RecvStream,
    frame: &RequestFrame,
    wait: Duration,
) -> Result<ReplyFrame, RpcFailure> {
    write_frame(send, frame)
        .await
        .map_err(|error| RpcFailure::Transport(error.to_string()))?;
    match timeout(wait, read_frame::<ReplyFrame>(recv)).await {
        Ok(Ok(Some(reply))) => {
            if reply.id != frame.id {
                Err(RpcFailure::Protocol(
                    "reply id does not match the request id".to_owned(),
                ))
            } else {
                Ok(reply)
            }
        }
        Ok(Ok(None)) => Err(RpcFailure::Closed),
        Ok(Err(error)) => Err(RpcFailure::Transport(error.to_string())),
        Err(_) => Err(RpcFailure::Timeout),
    }
}

fn client_info(ctx: &SessionContext) -> Result<ClientInfo, CoreError> {
    let identity = ctx.store.identity();
    let info = ClientInfo {
        client_id: identity.client_id,
        name: identity.client_name,
        platform: ClientPlatform::current(),
        app_version: ctx.app_version.clone(),
    };
    info.validate()
        .map_err(|error| CoreError::Internal(error.message))?;
    Ok(info)
}

// The handshake loop keeps `authenticated` and `connection_lost` as loop state;
// every exit path that reads them assigns them first, so the initializers are
// overwritten before use (harmless, but rustc warns).
#[allow(unused_assignments)]
async fn run_session(
    ctx: SessionContext,
    server_id: ServerId,
    mut cmd_rx: mpsc::Receiver<SessionCommand>,
    generation: u64,
) {
    let client_info = match client_info(&ctx) {
        Ok(info) => info,
        Err(error) => {
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Error,
                Some(error.to_string()),
            );
            return;
        }
    };

    // Refresh the discovered server name in the view as early as possible.
    if let Some(name) = lock_cache(&ctx.cache).display_name(server_id) {
        update_view(&ctx, generation, |view| {
            view.server_name = Some(name.to_string());
        });
    }

    let mut attempt: u32 = 0;
    'session: loop {
        let route = { lock_cache(&ctx.cache).route(server_id) };
        let Some(route) = route else {
            let delay = backoff_delay(attempt);
            attempt = attempt.saturating_add(1);
            let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
            if !set_connection(
                &ctx,
                generation,
                ConnectionPhase::Reconnecting,
                Some("Waiting for the PC to appear on the local network…".to_owned()),
            ) {
                return;
            }
            update_view(&ctx, generation, |view| {
                view.attempt = attempt;
                view.reconnect_in_ms = Some(delay_ms);
            });
            emit(&ctx, ClientEvent::ConnectionChanged);
            tokio::time::sleep(delay).await;
            continue;
        };

        let server_name = route.txt.name.to_string();
        update_view(&ctx, generation, |view| {
            view.server_name = Some(server_name.clone());
        });

        // Block auto-connect when the advertised identity no longer matches a
        // stored pin. The user must explicitly forget the server first.
        if let Some(pairing) = ctx.store.pairing(server_id) {
            if pairing.fingerprint != route.txt.fingerprint {
                let _ = set_pairing(&ctx, generation, PairingPhase::Idle, None);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Error,
                    Some(
                        "Server identity changed: the certificate fingerprint no longer matches the stored pairing. Forget the server and pair again."
                            .to_owned(),
                    ),
                );
                return;
            }
        }

        if route.addresses.is_empty() {
            let delay = backoff_delay(attempt);
            attempt = attempt.saturating_add(1);
            let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Reconnecting,
                Some("No address for the PC yet; retrying discovery…".to_owned()),
            );
            update_view(&ctx, generation, |view| {
                view.attempt = attempt;
                view.reconnect_in_ms = Some(delay_ms);
            });
            emit(&ctx, ClientEvent::ConnectionChanged);
            if let Some(discovery) = &ctx.discovery {
                let discovery = Arc::clone(discovery);
                let _ = discovery.verify(server_id).await;
            }
            tokio::time::sleep(delay).await;
            continue;
        }

        // Try every resolved address before backing off.
        set_connection(
            &ctx,
            generation,
            ConnectionPhase::Connecting,
            Some(format!("Connecting to {server_name}…")),
        );
        update_view(&ctx, generation, |view| {
            view.attempt = attempt;
            view.reconnect_in_ms = None;
        });
        emit(&ctx, ClientEvent::ConnectionChanged);
        let mut connection: Option<Connection> = None;
        let mut last_error = String::new();
        for address in &route.addresses {
            let socket = SocketAddr::new(*address, route.port);
            match ctx
                .endpoint
                .connect(socket, server_id, route.txt.fingerprint)
                .await
            {
                Ok(conn) => {
                    connection = Some(conn);
                    break;
                }
                Err(error) => {
                    last_error = error.to_string();
                    debug!(%server_id, %socket, %error, "QUIC connect attempt failed");
                }
            }
        }
        let Some(conn) = connection else {
            if let Some(discovery) = &ctx.discovery {
                let discovery = Arc::clone(discovery);
                let _ = discovery.verify(server_id).await;
            }
            let delay = backoff_delay(attempt);
            attempt = attempt.saturating_add(1);
            let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Reconnecting,
                Some(format!("Could not reach {server_name}; retrying…")),
            );
            update_view(&ctx, generation, |view| {
                view.attempt = attempt;
                view.reconnect_in_ms = Some(delay_ms);
            });
            emit(&ctx, ClientEvent::ConnectionChanged);
            debug!(%server_id, %last_error, "all connect attempts failed");
            tokio::time::sleep(delay).await;
            continue;
        };

        set_connection(
            &ctx,
            generation,
            ConnectionPhase::Authenticating,
            Some(format!("Authenticating with {server_name}…")),
        );

        let (mut send, mut recv) = match open_control_stream(&conn).await {
            Ok(streams) => streams,
            Err(error) => {
                warn!(%server_id, %error, "failed to open control stream");
                let delay = backoff_delay(attempt);
                attempt = attempt.saturating_add(1);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Reconnecting,
                    Some("Connection was interrupted; retrying…".to_owned()),
                );
                tokio::time::sleep(delay).await;
                continue;
            }
        };

        // --- Hello / pairing phase -----------------------------------------
        let mut authenticated: Option<(
            ServerInfo,
            ActionCatalog,
            ProfilesState,
            Vec<InstalledApplication>,
            Vec<SystemActionDescriptor>,
            Vec<UserAccountDescriptor>,
        )> = None;
        loop {
            let token = ctx
                .store
                .pairing(server_id)
                .and_then(|pairing| pairing.token);
            let hello = RequestFrame {
                id: RequestId::new(),
                request: ClientRequest::Hello {
                    protocol_version: PROTOCOL_VERSION,
                    client: client_info.clone(),
                    token: token.clone(),
                },
            };
            let outcome = match rpc_frame(&mut send, &mut recv, &hello, RPC_TIMEOUT).await {
                Ok(reply) => match reply.reply {
                    ServerReply::HelloAccepted {
                        session_id: _,
                        server,
                        catalog,
                        profiles,
                        applications,
                        system_actions,
                        user_accounts,
                    } => HelloOutcome::Accepted {
                        server,
                        catalog,
                        profiles,
                        applications,
                        system_actions,
                        user_accounts,
                    },
                    ServerReply::AuthRequired { server, pairing } => {
                        if token.is_some() {
                            if let Err(error) = ctx.store.clear_token(server_id) {
                                warn!(%error, "failed to clear rejected token");
                            }
                        }
                        HelloOutcome::PairingRequired { server, pairing }
                    }
                    ServerReply::Error { error } => {
                        if error.code == ErrorCode::Unauthorized && token.is_some() {
                            if let Err(clear_error) = ctx.store.clear_token(server_id) {
                                warn!(%clear_error, "failed to clear rejected token");
                            }
                            continue;
                        }
                        HelloOutcome::Fatal(format!("{}: {}", error.code, error.message))
                    }
                    _ => HelloOutcome::Fatal("unexpected reply to Hello".to_owned()),
                },
                Err(failure) => HelloOutcome::Fatal(failure.to_string()),
            };

            match outcome {
                HelloOutcome::Accepted {
                    server,
                    catalog,
                    profiles,
                    applications,
                    system_actions,
                    user_accounts,
                } => {
                    authenticated = Some((
                        server,
                        catalog,
                        profiles,
                        applications,
                        system_actions,
                        user_accounts,
                    ));
                    break;
                }
                HelloOutcome::Fatal(message) => {
                    set_connection(&ctx, generation, ConnectionPhase::Error, Some(message));
                    return;
                }
                HelloOutcome::PairingRequired { server, pairing } => {
                    let server_name = server.name.to_string();
                    let guidance = if pairing == PairingMode::Disabled {
                        "This PC does not require a PIN, but requested authentication.".to_owned()
                    } else {
                        format!("Enter the 6-digit PIN shown on {server_name}.")
                    };
                    update_view(&ctx, generation, |view| {
                        view.server_name = Some(server_name.clone());
                        view.phase = ConnectionPhase::Pairing;
                        view.message = Some("Pairing required".to_owned());
                    });
                    if !set_pairing(&ctx, generation, PairingPhase::PinRequired, Some(guidance)) {
                        return;
                    }
                    emit(&ctx, ClientEvent::ConnectionChanged);

                    // Pairing retry loop: wait for a PIN, submit, wait for approval.
                    loop {
                        let pin = loop {
                            match cmd_rx.recv().await {
                                None => return,
                                Some(SessionCommand::SubmitPin(pin)) => break Some(pin),
                                Some(SessionCommand::Execute { .. }) => {}
                                Some(SessionCommand::Ping { reply, .. }) => {
                                    let _ = reply.send(Err(CoreError::NotConnected));
                                }
                                Some(SessionCommand::RenameServer { reply, .. }) => {
                                    let _ = reply.send(Err(CoreError::NotConnected));
                                }
                                Some(SessionCommand::Profile { reply, .. }) => {
                                    let _ = reply.send(Err(CoreError::NotConnected));
                                }
                                Some(SessionCommand::SetUserCredential { reply, .. }) => {
                                    let _ = reply.send(Err(CoreError::NotConnected));
                                }
                            }
                        };
                        let Some(pin) = pin else { return };
                        if !set_pairing(
                            &ctx,
                            generation,
                            PairingPhase::AwaitingApproval,
                            Some("Waiting for approval on the PC…".to_owned()),
                        ) {
                            return;
                        }
                        let pair_frame = RequestFrame {
                            id: RequestId::new(),
                            request: ClientRequest::Pair {
                                client: client_info.clone(),
                                pin,
                            },
                        };
                        let pair_reply = match rpc_frame(
                            &mut send,
                            &mut recv,
                            &pair_frame,
                            PAIR_TIMEOUT,
                        )
                        .await
                        {
                            Ok(reply) => reply,
                            Err(failure) => {
                                set_pairing(
                                    &ctx,
                                    generation,
                                    PairingPhase::Failed,
                                    Some(failure.to_string()),
                                );
                                continue;
                            }
                        };
                        match pair_reply.reply {
                            ServerReply::PairAccepted {
                                client_id: _,
                                token,
                            } => {
                                if let Err(error) = ctx.store.save_pairing(
                                    server_id,
                                    route.txt.fingerprint,
                                    Some(token.clone()),
                                    Some(server.name.clone()),
                                ) {
                                    set_connection(
                                        &ctx,
                                        generation,
                                        ConnectionPhase::Error,
                                        Some(format!("Could not store pairing: {error}")),
                                    );
                                    return;
                                }
                                let hello = RequestFrame {
                                    id: RequestId::new(),
                                    request: ClientRequest::Hello {
                                        protocol_version: PROTOCOL_VERSION,
                                        client: client_info.clone(),
                                        token: Some(token),
                                    },
                                };
                                let reply = match rpc_frame(
                                    &mut send,
                                    &mut recv,
                                    &hello,
                                    RPC_TIMEOUT,
                                )
                                .await
                                {
                                    Ok(reply) => reply,
                                    Err(failure) => {
                                        set_pairing(
                                            &ctx,
                                            generation,
                                            PairingPhase::Failed,
                                            Some(failure.to_string()),
                                        );
                                        continue;
                                    }
                                };
                                match reply.reply {
                                    ServerReply::HelloAccepted {
                                        session_id: _,
                                        server: accepted_server,
                                        catalog,
                                        profiles,
                                        applications,
                                        system_actions,
                                        user_accounts,
                                    } => {
                                        authenticated = Some((
                                            accepted_server,
                                            catalog,
                                            profiles,
                                            applications,
                                            system_actions,
                                            user_accounts,
                                        ));
                                        break;
                                    }
                                    ServerReply::AuthRequired { .. } => {
                                        if let Err(error) = ctx.store.clear_token(server_id) {
                                            warn!(%error, "failed to clear token after failed Hello");
                                        }
                                        set_pairing(
                                            &ctx,
                                            generation,
                                            PairingPhase::Failed,
                                            Some("The PC did not accept the new pairing token. Try again.".to_owned()),
                                        );
                                    }
                                    ServerReply::Error { error } => {
                                        set_pairing(
                                            &ctx,
                                            generation,
                                            PairingPhase::Failed,
                                            Some(format!("{}: {}", error.code, error.message)),
                                        );
                                    }
                                    _ => {
                                        set_pairing(
                                            &ctx,
                                            generation,
                                            PairingPhase::Failed,
                                            Some("Unexpected reply from the PC.".to_owned()),
                                        );
                                    }
                                }
                            }
                            ServerReply::Error { error } => {
                                let message = format!("{}: {}", error.code, error.message);
                                set_pairing(
                                    &ctx,
                                    generation,
                                    PairingPhase::Failed,
                                    Some(message.clone()),
                                );
                                if matches!(
                                    error.code,
                                    ErrorCode::PairingDisabled | ErrorCode::UnsupportedProtocol
                                ) {
                                    set_connection(
                                        &ctx,
                                        generation,
                                        ConnectionPhase::Error,
                                        Some(message),
                                    );
                                    return;
                                }
                            }
                            _ => {
                                set_pairing(
                                    &ctx,
                                    generation,
                                    PairingPhase::Failed,
                                    Some("Unexpected reply to pairing request.".to_owned()),
                                );
                            }
                        }
                    }
                    if authenticated.is_some() {
                        break;
                    }
                }
            }
        }

        let Some((
            server_info,
            catalog,
            initial_profiles,
            applications,
            system_actions,
            user_accounts,
        )) = authenticated
        else {
            return;
        };

        if let Err(error) = validate_catalog(&catalog) {
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Error,
                Some(format!(
                    "The PC sent an invalid action catalog: {}",
                    error.message
                )),
            );
            return;
        }

        // --- Syncing: install catalog, accept event stream, read Snapshot ----
        {
            let mut shared = lock_shared(&ctx.shared);
            if shared.generation != generation {
                return;
            }
            shared.view.server_name = Some(server_info.name.to_string());
            shared.view.phase = ConnectionPhase::Syncing;
            shared.view.message = Some("Loading deck state…".to_owned());
            shared.view.pairing = PairingPhase::Idle;
            shared.view.pairing_message = None;
            shared.view.attempt = 0;
            shared.view.reconnect_in_ms = None;
            shared.view.applications = applications;
            shared.view.system_actions = system_actions;
            shared.view.user_accounts = user_accounts;
            shared.view.projection.reset();
            shared.view.projection.set_catalog(catalog.clone());
        }
        emit(&ctx, ClientEvent::CatalogChanged);
        emit(&ctx, ClientEvent::PairingChanged);
        emit(&ctx, ClientEvent::ConnectionChanged);

        let event_stream = match timeout(EVENT_STREAM_TIMEOUT, accept_event_stream(&conn)).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(error)) => {
                warn!(%server_id, %error, "failed to accept event stream");
                attempt = attempt.saturating_add(1);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Reconnecting,
                    Some("Connection was interrupted; retrying…".to_owned()),
                );
                tokio::time::sleep(backoff_delay(attempt)).await;
                continue 'session;
            }
            Err(_) => {
                attempt = attempt.saturating_add(1);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Reconnecting,
                    Some("Timed out waiting for the state stream; retrying…".to_owned()),
                );
                tokio::time::sleep(backoff_delay(attempt)).await;
                continue 'session;
            }
        };
        let mut event_stream = event_stream;
        let first_event = match timeout(
            EVENT_STREAM_TIMEOUT,
            read_frame::<ServerEvent>(&mut event_stream),
        )
        .await
        {
            Ok(Ok(Some(event))) => event,
            Ok(Ok(None)) => {
                attempt = attempt.saturating_add(1);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Reconnecting,
                    Some("The PC closed the state stream; retrying…".to_owned()),
                );
                tokio::time::sleep(backoff_delay(attempt)).await;
                continue 'session;
            }
            Ok(Err(error)) => {
                warn!(%server_id, %error, "failed to read initial snapshot");
                attempt = attempt.saturating_add(1);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Reconnecting,
                    Some("Could not read the deck snapshot; retrying…".to_owned()),
                );
                tokio::time::sleep(backoff_delay(attempt)).await;
                continue 'session;
            }
            Err(_) => {
                attempt = attempt.saturating_add(1);
                set_connection(
                    &ctx,
                    generation,
                    ConnectionPhase::Reconnecting,
                    Some("Timed out waiting for the deck snapshot; retrying…".to_owned()),
                );
                tokio::time::sleep(backoff_delay(attempt)).await;
                continue 'session;
            }
        };
        let ServerEvent::Snapshot { snapshot } = first_event else {
            warn!(%server_id, "first event stream message was not a snapshot");
            attempt = attempt.saturating_add(1);
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Reconnecting,
                Some("The PC sent an unexpected state message; retrying…".to_owned()),
            );
            tokio::time::sleep(backoff_delay(attempt)).await;
            continue 'session;
        };

        {
            let mut shared = lock_shared(&ctx.shared);
            if shared.generation != generation {
                return;
            }
            shared
                .view
                .projection
                .apply_snapshot_at(&snapshot, now_ms());
            shared.view.message = Some("Syncing shared profilesâ€¦".to_owned());
        }

        // --- Shared profiles: adopt server state or seed an empty server -----
        //
        // The server owns profiles. If it has none yet, this client publishes
        // its local set as the one-time seed (preserving edits made before
        // sync existed). Otherwise the server's set replaces the local cache.
        let synced_profiles = if initial_profiles.is_initialized() {
            initial_profiles.clone()
        } else {
            let (local_profiles, local_active, local_custom_actions) = {
                let profiles = lock_profiles(&ctx.profiles);
                let list = profiles.profiles().to_vec();
                let active = local_active_profile(&ctx, server_id, &list);
                (list, active, profiles.custom_actions().to_vec())
            };
            if local_profiles.is_empty() {
                ProfilesState::default()
            } else {
                let frame = RequestFrame {
                    id: RequestId::new(),
                    request: ClientRequest::ProfilesBootstrap {
                        profiles: local_profiles,
                        active_profile_id: local_active,
                        custom_actions: local_custom_actions,
                    },
                };
                let reply = match rpc_frame(&mut send, &mut recv, &frame, RPC_TIMEOUT).await {
                    Ok(reply) => reply,
                    Err(failure) => {
                        warn!(%server_id, %failure, "shared profile bootstrap failed");
                        attempt = attempt.saturating_add(1);
                        set_connection(
                            &ctx,
                            generation,
                            ConnectionPhase::Reconnecting,
                            Some("Could not sync shared profiles; retryingâ€¦".to_owned()),
                        );
                        tokio::time::sleep(backoff_delay(attempt)).await;
                        continue 'session;
                    }
                };
                match reply.reply {
                    ServerReply::ProfilesAccepted { state, .. } => state,
                    ServerReply::Error { error } => {
                        warn!(
                            %server_id,
                            code = %error.code,
                            message = %error.message,
                            "shared profile bootstrap rejected"
                        );
                        attempt = attempt.saturating_add(1);
                        set_connection(
                            &ctx,
                            generation,
                            ConnectionPhase::Reconnecting,
                            Some(format!("Could not sync shared profiles: {}", error.message)),
                        );
                        tokio::time::sleep(backoff_delay(attempt)).await;
                        continue 'session;
                    }
                    _ => {
                        warn!(%server_id, "unexpected reply to shared profile bootstrap");
                        attempt = attempt.saturating_add(1);
                        set_connection(
                            &ctx,
                            generation,
                            ConnectionPhase::Reconnecting,
                            Some(
                                "Unexpected reply while syncing shared profiles; retryingâ€¦"
                                    .to_owned(),
                            ),
                        );
                        tokio::time::sleep(backoff_delay(attempt)).await;
                        continue 'session;
                    }
                }
            }
        };
        if synced_profiles.profiles.is_empty() {
            warn!(%server_id, "shared profile synchronization produced no profiles");
            attempt = attempt.saturating_add(1);
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Reconnecting,
                Some("No shared profiles available; retryingâ€¦".to_owned()),
            );
            tokio::time::sleep(backoff_delay(attempt)).await;
            continue 'session;
        }
        if let Err(error) = apply_profiles_state(&ctx, server_id, &synced_profiles) {
            set_connection(
                &ctx,
                generation,
                ConnectionPhase::Error,
                Some(format!("Could not store synced profiles: {error}")),
            );
            return;
        }

        {
            let mut shared = lock_shared(&ctx.shared);
            if shared.generation != generation {
                return;
            }
            shared.view.phase = ConnectionPhase::Connected;
            shared.view.message = None;
            shared.view.attempt = 0;
            shared.view.reconnect_in_ms = None;
        }
        let _ = ctx.store.mark_connected(server_id);
        let _ = ctx.store.save_pairing(
            server_id,
            route.txt.fingerprint,
            None,
            Some(server_info.name.clone()),
        );
        emit(&ctx, ClientEvent::StateChanged);
        emit(&ctx, ClientEvent::ConnectionChanged);
        emit_profiles_events(&ctx);

        // --- Connected loops ------------------------------------------------
        let (event_tx_internal, mut event_rx) =
            mpsc::channel::<ServerEvent>(EVENT_CHANNEL_CAPACITY);
        let reader = tokio::spawn(async move {
            loop {
                match read_frame::<ServerEvent>(&mut event_stream).await {
                    Ok(Some(event)) => {
                        if event_tx_internal.send(event).await.is_err() {
                            break;
                        }
                    }
                    Ok(None) | Err(_) => break,
                }
            }
        });

        let mut ticker = tokio::time::interval(Duration::from_millis(250));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut connection_lost = false;

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let changed = {
                        let mut shared = lock_shared(&ctx.shared);
                        if shared.generation != generation {
                            reader.abort();
                            return;
                        }
                        shared.view.projection.tick(now_ms())
                    };
                    if changed {
                        emit(&ctx, ClientEvent::StateChanged);
                    }
                }
                command = cmd_rx.recv() => {
                    let Some(command) = command else {
                        reader.abort();
                        return;
                    };
                    match command {
                        SessionCommand::SubmitPin(_) => {
                            // Pairing finished; ignore late PIN submissions.
                        }
                        SessionCommand::Execute { request_id, action_id } => {
                            let frame = RequestFrame {
                                id: request_id,
                                request: ClientRequest::Execute { action_id: action_id.clone() },
                            };
                            match rpc_frame(&mut send, &mut recv, &frame, RPC_TIMEOUT).await {
                                Ok(reply) => match reply.reply {
                                    ServerReply::ExecuteAccepted { action_id: accepted, .. } => {
                                        let mut shared = lock_shared(&ctx.shared);
                                        if shared.generation != generation {
                                            reader.abort();
                                            return;
                                        }
                                        let _ = shared.view.projection.register_execute_accepted(request_id, accepted);
                                    }
                                    ServerReply::Error { error } => {
                                        let feedback = {
                                            let mut shared = lock_shared(&ctx.shared);
                                            if shared.generation != generation {
                                                reader.abort();
                                                return;
                                            }
                                            shared.view.projection.fail_execute(
                                                request_id,
                                                action_id.clone(),
                                                format!("{}: {}", error.code, error.message),
                                                now_ms(),
                                            )
                                        };
                                        emit(&ctx, ClientEvent::ActionFeedback(feedback));
                                        emit(&ctx, ClientEvent::StateChanged);
                                    }
                                    _ => {
                                        let feedback = {
                                            let mut shared = lock_shared(&ctx.shared);
                                            if shared.generation != generation {
                                                reader.abort();
                                                return;
                                            }
                                            shared.view.projection.fail_execute(
                                                request_id,
                                                action_id.clone(),
                                                "Unexpected reply from the PC".to_owned(),
                                                now_ms(),
                                            )
                                        };
                                        emit(&ctx, ClientEvent::ActionFeedback(feedback));
                                        emit(&ctx, ClientEvent::StateChanged);
                                    }
                                },
                                Err(failure) => {
                                    let message = failure.to_string();
                                    let feedback = {
                                        let mut shared = lock_shared(&ctx.shared);
                                        if shared.generation != generation {
                                            reader.abort();
                                            return;
                                        }
                                        shared.view.projection.fail_execute(
                                            request_id,
                                            action_id.clone(),
                                            message,
                                            now_ms(),
                                        )
                                    };
                                    emit(&ctx, ClientEvent::ActionFeedback(feedback));
                                    emit(&ctx, ClientEvent::StateChanged);
                                    if matches!(failure, RpcFailure::Transport(_) | RpcFailure::Closed) {
                                        connection_lost = true;
                                        break;
                                    }
                                }
                            }
                        }
                        SessionCommand::Profile { request, reply } => {
                            let frame = profile_request_frame(request);
                            match rpc_frame(&mut send, &mut recv, &frame, RPC_TIMEOUT).await {
                                Ok(reply_frame) => match reply_frame.reply {
                                    ServerReply::ProfilesAccepted {
                                        state,
                                        added,
                                        replaced,
                                    } => {
                                        if let Err(error) =
                                            apply_profiles_state(&ctx, server_id, &state)
                                        {
                                            let _ = reply.send(Err(CoreError::Internal(
                                                format!("could not store shared profiles: {error}"),
                                            )));
                                        } else {
                                            emit_profiles_events(&ctx);
                                            let _ = reply.send(Ok(ProfileRpcResult {
                                                state,
                                                added,
                                                replaced,
                                            }));
                                        }
                                    }
                                    ServerReply::Error { error } => {
                                        let _ = reply.send(Err(profile_rpc_error(error)));
                                    }
                                    _ => {
                                        let _ = reply.send(Err(CoreError::Internal(
                                            "unexpected reply to profile request".to_owned(),
                                        )));
                                    }
                                },
                                Err(failure) => {
                                    let message = failure.to_string();
                                    let _ = reply.send(Err(CoreError::Internal(message)));
                                    if matches!(
                                        failure,
                                        RpcFailure::Transport(_) | RpcFailure::Closed
                                    ) {
                                        connection_lost = true;
                                        break;
                                    }
                                }
                            }
                        }
                        SessionCommand::RenameServer { name, reply } => {
                            let frame = RequestFrame {
                                id: RequestId::new(),
                                request: ClientRequest::RenameServer { name },
                            };
                            match rpc_frame(&mut send, &mut recv, &frame, RPC_TIMEOUT).await {
                                Ok(reply_frame) => match reply_frame.reply {
                                    ServerReply::ServerRenamed { server } => {
                                        if apply_server_renamed(&ctx, generation, server_id, &server) {
                                            let _ = reply.send(Ok(server));
                                        } else {
                                            let _ = reply.send(Err(CoreError::NotConnected));
                                        }
                                    }
                                    ServerReply::Error { error } => {
                                        let _ = reply.send(Err(CoreError::Rejected(format!(
                                            "{}: {}",
                                            error.code, error.message
                                        ))));
                                    }
                                    _ => {
                                        let _ = reply.send(Err(CoreError::Internal(
                                            "unexpected reply to rename request".to_owned(),
                                        )));
                                    }
                                },
                                Err(failure) => {
                                    let message = failure.to_string();
                                    let _ = reply.send(Err(CoreError::Internal(message)));
                                    if matches!(
                                        failure,
                                        RpcFailure::Transport(_) | RpcFailure::Closed
                                    ) {
                                        connection_lost = true;
                                        break;
                                    }
                                }
                            }
                        }
                        SessionCommand::SetUserCredential {
                            username,
                            password,
                            reply,
                        } => {
                            let frame = RequestFrame {
                                id: RequestId::new(),
                                request: ClientRequest::SetUserCredential {
                                    username,
                                    password,
                                },
                            };
                            match rpc_frame(&mut send, &mut recv, &frame, RPC_TIMEOUT).await {
                                Ok(reply_frame) => match reply_frame.reply {
                                    ServerReply::UserCredentialAccepted {} => {
                                        let _ = reply.send(Ok(()));
                                    }
                                    ServerReply::Error { error } => {
                                        let _ = reply.send(Err(CoreError::Rejected(format!(
                                            "{}: {}",
                                            error.code, error.message
                                        ))));
                                    }
                                    _ => {
                                        let _ = reply.send(Err(CoreError::Internal(
                                            "unexpected reply to credential request".to_owned(),
                                        )));
                                    }
                                },
                                Err(failure) => {
                                    let message = failure.to_string();
                                    let _ = reply.send(Err(CoreError::Internal(message)));
                                    if matches!(
                                        failure,
                                        RpcFailure::Transport(_) | RpcFailure::Closed
                                    ) {
                                        connection_lost = true;
                                        break;
                                    }
                                }
                            }
                        }
                        SessionCommand::Ping { nonce, reply } => {
                            let started = Instant::now();
                            let frame = RequestFrame {
                                id: RequestId::new(),
                                request: ClientRequest::Ping { nonce },
                            };
                            match rpc_frame(&mut send, &mut recv, &frame, RPC_TIMEOUT).await {
                                Ok(reply_frame) => match reply_frame.reply {
                                    ServerReply::Pong { nonce: echoed, .. } if echoed == nonce => {
                                        let rtt = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                                        {
                                            let mut shared = lock_shared(&ctx.shared);
                                            if shared.generation == generation {
                                                shared.view.rtt_ms = Some(rtt);
                                            }
                                        }
                                        emit(&ctx, ClientEvent::PingResult { rtt_ms: rtt });
                                        emit(&ctx, ClientEvent::ConnectionChanged);
                                        let _ = reply.send(Ok(rtt));
                                    }
                                    _ => {
                                        let _ = reply.send(Err(CoreError::Internal("unexpected Pong reply".to_owned())));
                                    }
                                },
                                Err(failure) => {
                                    let _ = reply.send(Err(CoreError::Internal(failure.to_string())));
                                }
                            }
                        }
                    }
                }
                event = event_rx.recv() => {
                    let Some(event) = event else {
                        connection_lost = true;
                        break;
                    };
                    let effect = match event {
                        ServerEvent::ServerRenamed { server } => {
                            if !apply_server_renamed(&ctx, generation, server_id, &server) {
                                reader.abort();
                                return;
                            }
                            continue;
                        }
                        other => {
                            let mut shared = lock_shared(&ctx.shared);
                            if shared.generation != generation {
                                reader.abort();
                                return;
                            }
                            shared.view.projection.apply_server_event(other, now_ms())
                        }
                    };
                    match effect {
                        ProjectionEffect::Snapshot | ProjectionEffect::StateChanged(_) => {
                            emit(&ctx, ClientEvent::StateChanged);
                        }
                        ProjectionEffect::IgnoredStale => {}
                        ProjectionEffect::Feedback(feedback) => {
                            emit(&ctx, ClientEvent::ActionFeedback(feedback));
                            emit(&ctx, ClientEvent::StateChanged);
                        }
                        ProjectionEffect::ProfilesChanged(state) => {
                            if let Err(error) = apply_profiles_state(&ctx, server_id, &state) {
                                warn!(
                                    %server_id,
                                    %error,
                                    "could not store shared profiles from event"
                                );
                            } else {
                                emit_profiles_events(&ctx);
                            }
                        }
                        ProjectionEffect::CatalogChanged => {
                            emit(&ctx, ClientEvent::CatalogChanged);
                            emit(&ctx, ClientEvent::StateChanged);
                        }
                        ProjectionEffect::Countdown => {
                            emit(&ctx, ClientEvent::StateChanged);
                        }
                        ProjectionEffect::Shutdown(_) => {
                            connection_lost = true;
                            break;
                        }
                    }
                }
                _ = conn.closed() => {
                    connection_lost = true;
                    break;
                }
            }
        }
        reader.abort();

        if !connection_lost {
            return;
        }

        attempt = attempt.saturating_add(1);
        let delay = backoff_delay(attempt);
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        let changed = update_view(&ctx, generation, |view| {
            view.phase = ConnectionPhase::Reconnecting;
            view.message = Some("Connection lost. Reconnecting…".to_owned());
            view.attempt = attempt;
            view.reconnect_in_ms = Some(delay_ms);
            view.pairing = PairingPhase::Idle;
            view.pairing_message = None;
        });
        if !changed {
            return;
        }
        emit(&ctx, ClientEvent::ConnectionChanged);
        if let Some(discovery) = &ctx.discovery {
            let discovery = Arc::clone(discovery);
            let _ = discovery.verify(server_id).await;
        }
        tokio::time::sleep(delay).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use streamdeck_protocol::DisplayName;

    #[test]
    fn connection_and_pairing_phase_names_are_stable() {
        assert_eq!(ConnectionPhase::Disconnected.as_str(), "disconnected");
        assert_eq!(ConnectionPhase::Connected.as_str(), "connected");
        assert_eq!(ConnectionPhase::Reconnecting.as_str(), "reconnecting");
        assert_eq!(PairingPhase::PinRequired.as_str(), "pin_required");
        assert_eq!(PairingPhase::AwaitingApproval.as_str(), "awaiting_approval");
        assert_eq!(PairingPhase::Failed.as_str(), "failed");
    }

    #[test]
    fn backoff_is_bounded_and_grows() {
        let small = backoff_delay(0);
        let larger = backoff_delay(4);
        let capped = backoff_delay(30);
        assert!(small >= Duration::from_millis(250));
        assert!(larger >= Duration::from_millis(4_000));
        assert!(capped >= Duration::from_millis(5_000));
        assert!(capped <= Duration::from_millis(5_200));
    }

    #[test]
    fn supervisor_view_default_is_disconnected() {
        let view = SupervisorView::default();
        assert_eq!(view.phase, ConnectionPhase::Disconnected);
        assert_eq!(view.pairing, PairingPhase::Idle);
        assert!(view.server_id.is_none());
        assert!(view.projection.catalog().is_none());
    }

    #[test]
    fn rpc_failure_messages_are_presentable() {
        assert!(RpcFailure::Timeout.to_string().contains("did not reply"));
        assert!(RpcFailure::Closed.to_string().contains("closed"));
        assert!(
            RpcFailure::Transport("boom".to_owned())
                .to_string()
                .contains("boom")
        );
        assert!(
            RpcFailure::Protocol("bad".to_owned())
                .to_string()
                .contains("bad")
        );
    }

    #[test]
    fn display_name_conversion_is_safe() {
        let name = DisplayName::new("Studio PC").expect("name");
        assert_eq!(name.to_string(), "Studio PC");
    }

    #[tokio::test]
    async fn supervisor_starts_disconnected_and_rejects_commands_without_a_session() {
        let dir =
            std::env::temp_dir().join(format!("streamdeck-supervisor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let store = ClientStore::open(&dir, "Supervisor Test").expect("store");
        let profiles = Arc::new(Mutex::new(ProfileStore::open(&dir).expect("profile store")));
        let cache = Arc::new(Mutex::new(ServerCache::new()));
        let (event_tx, _receiver) = broadcast::channel(16);
        let supervisor =
            ConnectionSupervisor::new(store, profiles, cache, None, event_tx, "0.1.0-test")
                .expect("supervisor");
        let view = supervisor.view();
        assert_eq!(view.phase, ConnectionPhase::Disconnected);
        assert_eq!(view.pairing, PairingPhase::Idle);
        assert!(view.server_id.is_none());
        assert!(view.projection.catalog().is_none());

        let action = ActionId::new("mic.toggle").expect("action id");
        assert!(matches!(
            supervisor.execute_action(action).await,
            Err(CoreError::NotConnected)
        ));
        assert!(matches!(
            supervisor.ping().await,
            Err(CoreError::NotConnected)
        ));
        assert!(matches!(
            supervisor.submit_pin("123456").await,
            Err(CoreError::PairingNotActive)
        ));
        // Disconnecting an idle supervisor is safe and idempotent.
        supervisor.disconnect();
        supervisor.cancel_pairing();
        assert_eq!(supervisor.view().phase, ConnectionPhase::Disconnected);
        let _ = std::fs::remove_dir_all(dir);
    }
}
