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
    ActionCatalog, ActionId, CertificateFingerprint, ClientInfo, ClientPlatform, ClientRequest,
    ClientToken, CustomAction, ErrorCode, ExecuteDisposition, InstalledApplication, PairingMode,
    PairingPin, Profile, ProfileBundle, ProfileId, ProfileImportMode, ProfilesState, ReplyFrame,
    RequestFrame, RequestId, RpcError, ScriptLanguage, ServerEvent, ServerId, ServerInfo,
    ServerReply, StateSnapshot, SwiperTarget, SystemActionDescriptor, UserAccountDescriptor,
    wire::validate_catalog,
};
use streamdeck_transport::{
    ClientEndpoint, accept_event_stream, negotiated_protocol_version, open_control_stream,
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
    discovery::{DiscoveryManager, ServerCache, ServerRoute, lock_cache},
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
    /// Server application version reported by the latest HelloAccepted / server
    /// info event. Used as an update hint when GitHub's API is unavailable.
    pub server_version: Option<String>,
    /// Interpreter families reported by the server's latest `ServerInfo`.
    /// `None` means an older server omitted the capability (unknown, not none).
    pub available_script_languages: Option<Vec<ScriptLanguage>>,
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
    Swiper {
        target: SwiperTarget,
        value: u8,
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
        if self.event_tx.send(event).is_err() {
            warn!("client event channel closed; dropped supervisor event");
        }
    }

    fn persist_last_server(&self, server_id: Option<ServerId>) {
        if let Err(error) = self.store.set_last_server(server_id) {
            warn!(%error, "could not persist last selected server");
        }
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
        self.persist_last_server(Some(server_id));
        self.emit(ClientEvent::ConnectionChanged);
        self.emit(ClientEvent::CatalogChanged);
        self.emit(ClientEvent::StateChanged);
        Ok(())
    }

    /// Disconnect and clear the selection.
    pub fn disconnect(&self) {
        self.reset_session(None, "Disconnected");
        self.persist_last_server(None);
    }

    /// Cancel an in-progress pairing and return to the server picker.
    pub fn cancel_pairing(&self) {
        self.reset_session(None, "Pairing cancelled");
        self.persist_last_server(None);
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
            self.persist_last_server(None);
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
    /// while a local request for the same action is still in flight, except
    /// for a repeating action: its second press must reach the server so the
    /// active loop can be stopped.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`], [`CoreError::UnknownAction`],
    /// [`CoreError::ActionDisabled`], or [`CoreError::ActionBusy`].
    pub async fn execute_action(&self, action_id: ActionId) -> Result<(), CoreError> {
        let repeating = lock_profiles(&self.profiles)
            .custom_actions()
            .iter()
            .any(|action| action.id == action_id && action.repeat_after_ms.is_some());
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
            if !repeating && shared.view.projection.pending_for_action(&action_id) {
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

    /// Set an interactive swiper's value (0–100) on the connected server.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server/transport failure.
    pub async fn set_swiper_value(&self, target: SwiperTarget, value: u8) -> Result<(), CoreError> {
        let (tx, reply_tx, reply_rx) = {
            let shared = self.lock();
            if shared.view.phase != ConnectionPhase::Connected {
                return Err(CoreError::NotConnected);
            }
            let tx = shared.session_tx.clone().ok_or(CoreError::NotConnected)?;
            let (reply_tx, reply_rx) = oneshot::channel();
            (tx, reply_tx, reply_rx)
        };
        if tx
            .send(SessionCommand::Swiper {
                target,
                value,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return Err(CoreError::NotConnected);
        }
        timeout(RPC_TIMEOUT + Duration::from_secs(2), reply_rx)
            .await
            .map_err(|_| CoreError::Internal("swiper request timed out".to_owned()))?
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
        // A brand-new server now starts with its own empty Home profile. Do
        // not silently lose pages/actions cached by this client from an older
        // PC: keep them as a one-time import offer before applying the new
        // server's authoritative state.
        if server_is_fresh_default(state)
            && let (local_profiles, local_actions) = (
                profiles.profiles().to_vec(),
                profiles.custom_actions().to_vec(),
            )
            && (!local_actions.is_empty()
                || local_profiles
                    .iter()
                    .any(|profile| !profile.keys.is_empty()))
            && let Err(error) = profiles.save_import_offer(&local_profiles, &local_actions)
        {
            warn!(%error, "could not preserve cached profiles as an import offer");
        }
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

/// True only for the untouched Home profile seeded on a fresh server. A user
/// who has edited Home, added keys/actions, or has more profiles never matches.
fn server_is_fresh_default(state: &ProfilesState) -> bool {
    state.revision == 1 && state.custom_actions.is_empty() && state.profiles.len() == 1 && {
        let profile = &state.profiles[0];
        profile.name.as_str() == "Home"
            && profile.layout.columns() == 5
            && profile.layout.rows() == 3
            && profile.keys.is_empty()
    }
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

fn profile_rpc_error(error: &RpcError) -> CoreError {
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
    if ctx.event_tx.send(event).is_err() {
        warn!("client event channel closed; dropped session event");
    }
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
    if !lock_cache(&ctx.cache).rename_server(server_id, server.name.clone()) {
        debug!(server_id = %server_id, "server was not in discovery cache during rename");
    }
    {
        let mut shared = lock_shared(&ctx.shared);
        if shared.generation != generation {
            return false;
        }
        if shared.selected == Some(server_id) {
            shared.view.server_name = Some(server.name.to_string());
            shared.view.server_version = Some(server.app_version.clone());
            shared
                .view
                .available_script_languages
                .clone_from(&server.available_script_languages);
        }
    }
    if let Some(fingerprint) = fingerprint
        && let Err(error) =
            ctx.store
                .save_pairing(server_id, fingerprint, None, Some(server.name.clone()))
    {
        warn!(server_id = %server_id, %error, "could not persist renamed server pairing");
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
            if reply.id == frame.id {
                Ok(reply)
            } else {
                Err(RpcFailure::Protocol(
                    "reply id does not match the request id".to_owned(),
                ))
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

/// Result of one session step. `Reconnect` carries the delay to wait before
/// the next attempt; the other variants end the session task.
#[derive(Debug, PartialEq, Eq)]
enum SessionStep {
    /// Transient failure: sleep, then start a fresh attempt.
    Reconnect(Duration),
    /// Non-retryable failure already reported in the view.
    Fatal,
    /// The session was cancelled, superseded, or shut down.
    Stopped,
}

type StepResult<T> = Result<T, SessionStep>;

/// Payload of a successful `Hello` reply, kept together for the sync phase.
struct AuthenticatedSession {
    server: ServerInfo,
    catalog: ActionCatalog,
    profiles: ProfilesState,
    applications: Vec<InstalledApplication>,
    system_actions: Vec<SystemActionDescriptor>,
    user_accounts: Vec<UserAccountDescriptor>,
}

/// Classification of one Hello round-trip.
enum HelloOutcome {
    Accepted(AuthenticatedSession),
    PairingRequired {
        server: ServerInfo,
        pairing: PairingMode,
    },
    /// The Hello exchange was lost or timed out (for example after Android
    /// resumed from a long freeze). Retry with backoff instead of giving up.
    Retry(String),
    Fatal(String),
}

/// Result of one `Pair` plus follow-up `Hello` attempt.
enum PairAttempt {
    Authenticated(Box<AuthenticatedSession>),
    /// A failure was shown in the view; wait for the next PIN.
    Retry,
}

/// Outcome of a connected-loop command or event handler.
enum LoopControl {
    Continue,
    /// The session was stopped or superseded; abort the reader and end.
    Stopped,
    /// The transport dropped; reconnect with backoff.
    ConnectionLost,
}

/// Session state shared by the per-phase helpers below.
struct SessionRun {
    ctx: SessionContext,
    server_id: ServerId,
    generation: u64,
    client_info: ClientInfo,
}

const IDENTITY_CHANGED_MESSAGE: &str = "Server identity changed: the certificate fingerprint no longer matches the stored pairing. Forget the server and pair again.";

/// Whether a stored pairing fingerprint conflicts with the advertised one.
fn identity_changed(
    stored: Option<&CertificateFingerprint>,
    advertised: &CertificateFingerprint,
) -> bool {
    stored.is_some_and(|fingerprint| *fingerprint != *advertised)
}

/// Classification of a `Hello` reply for the auth and pairing paths.
enum HelloReply {
    Accepted(Box<AuthenticatedSession>),
    AuthRequired {
        server: ServerInfo,
        pairing: PairingMode,
    },
    Error(RpcError),
    Unexpected,
}

fn classify_hello_reply(reply: ServerReply) -> HelloReply {
    match reply {
        ServerReply::HelloAccepted {
            server,
            catalog,
            profiles,
            applications,
            system_actions,
            user_accounts,
            ..
        } => HelloReply::Accepted(Box::new(AuthenticatedSession {
            server,
            catalog,
            profiles,
            applications,
            system_actions,
            user_accounts,
        })),
        ServerReply::AuthRequired { server, pairing } => {
            HelloReply::AuthRequired { server, pairing }
        }
        ServerReply::Error { error } => HelloReply::Error(error),
        _ => HelloReply::Unexpected,
    }
}

fn hello_frame(
    client: &ClientInfo,
    token: Option<ClientToken>,
    protocol_version: u16,
) -> RequestFrame {
    RequestFrame {
        id: RequestId::new(),
        request: ClientRequest::Hello {
            protocol_version,
            client: client.clone(),
            token,
        },
    }
}

/// Runs one selected server's session task until cancelled or superseded.
///
/// The task loops over connection attempts ([`SessionRun::run_attempt`]):
/// resolve the discovered route and verify the pinned identity, connect over
/// QUIC with address fallback, authenticate (Hello plus optional PIN pairing),
/// sync the event stream and shared profiles, then serve the connected command
/// and event loops. Transient failures return [`SessionStep::Reconnect`] with
/// a backoff delay; cancellations, superseded generations, and fatal errors
/// return [`SessionStep::Fatal`] or [`SessionStep::Stopped`].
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

    let run = SessionRun {
        ctx,
        server_id,
        generation,
        client_info,
    };
    let mut attempt: u32 = 0;
    loop {
        let step = match run.run_attempt(&mut cmd_rx, &mut attempt).await {
            Ok(step) | Err(step) => step,
        };
        match step {
            SessionStep::Reconnect(delay) => tokio::time::sleep(delay).await,
            SessionStep::Fatal | SessionStep::Stopped => return,
        }
    }
}

impl SessionRun {
    /// Run one full connection attempt. Early failures return `Err(step)`;
    /// the connected loop returns its `Reconnect` step as `Ok`.
    async fn run_attempt(
        &self,
        cmd_rx: &mut mpsc::Receiver<SessionCommand>,
        attempt: &mut u32,
    ) -> StepResult<SessionStep> {
        let route = self.resolve_route(attempt).await?;
        let conn = self.connect_peer(&route, attempt).await?;
        let Some(protocol_version) = negotiated_protocol_version(&conn) else {
            set_connection(
                &self.ctx,
                self.generation,
                ConnectionPhase::Error,
                Some("The server negotiated an unsupported StreamDeck protocol.".to_owned()),
            );
            return Err(SessionStep::Fatal);
        };
        let (mut send, mut recv) = self.open_control(&conn, &route, attempt).await?;
        let session = self
            .authenticate(
                &mut send,
                &mut recv,
                cmd_rx,
                &route,
                attempt,
                protocol_version,
            )
            .await?;

        if let Err(error) = validate_catalog(&session.catalog) {
            set_connection(
                &self.ctx,
                self.generation,
                ConnectionPhase::Error,
                Some(format!(
                    "The PC sent an invalid action catalog: {}",
                    error.message
                )),
            );
            return Err(SessionStep::Fatal);
        }

        if !self.begin_sync(&session) {
            return Err(SessionStep::Stopped);
        }
        let (event_stream, snapshot) = self.accept_initial_state(&conn, attempt).await?;
        if !self.apply_initial_snapshot(&snapshot) {
            return Err(SessionStep::Stopped);
        }
        self.sync_shared_profiles(&session, attempt).await?;
        if !self.mark_connected(&session, &route) {
            return Err(SessionStep::Stopped);
        }
        self.run_connected(&conn, send, recv, cmd_rx, event_stream, attempt)
            .await
    }

    async fn verify_discovery(&self) {
        if let Some(discovery) = &self.ctx.discovery {
            let discovery = Arc::clone(discovery);
            if !discovery.verify(self.server_id).await {
                debug!(
                    server_id = %self.server_id,
                    "mDNS verification did not confirm server presence"
                );
            }
        }
    }

    /// Put the view into `Reconnecting` with the new attempt number and delay,
    /// emitting `ConnectionChanged`. Returns `false` when superseded.
    fn show_reconnect_attempt(&self, attempt: u32, delay: Duration, message: String) -> bool {
        if !set_connection(
            &self.ctx,
            self.generation,
            ConnectionPhase::Reconnecting,
            Some(message),
        ) {
            return false;
        }
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        update_view(&self.ctx, self.generation, |view| {
            view.attempt = attempt;
            view.reconnect_in_ms = Some(delay_ms);
        });
        emit(&self.ctx, ClientEvent::ConnectionChanged);
        true
    }

    /// Advance the attempt counter and show a reconnecting notice for a
    /// mid-handshake or sync failure; returns the backoff delay.
    fn retry_delay(&self, attempt: &mut u32, message: &str) -> StepResult<Duration> {
        *attempt = attempt.saturating_add(1);
        let delay = backoff_delay(*attempt);
        if !set_connection(
            &self.ctx,
            self.generation,
            ConnectionPhase::Reconnecting,
            Some(message.to_owned()),
        ) {
            return Err(SessionStep::Stopped);
        }
        Ok(delay)
    }

    /// Resolve discovery state for the server: wait for a route, verify the
    /// pinned identity, and wait for at least one address.
    async fn resolve_route(&self, attempt: &mut u32) -> StepResult<ServerRoute> {
        let route = { lock_cache(&self.ctx.cache).route(self.server_id) };
        let Some(route) = route else {
            let delay = backoff_delay(*attempt);
            *attempt = attempt.saturating_add(1);
            if !self.show_reconnect_attempt(
                *attempt,
                delay,
                "Waiting for the PC to appear on the local network…".to_owned(),
            ) {
                return Err(SessionStep::Stopped);
            }
            return Err(SessionStep::Reconnect(delay));
        };

        let server_name = route.txt.name.to_string();
        update_view(&self.ctx, self.generation, |view| {
            view.server_name = Some(server_name);
        });

        // Block auto-connect when the advertised identity no longer matches a
        // stored pin. The user must explicitly forget the server first.
        if let Some(pairing) = self.ctx.store.pairing(self.server_id)
            && identity_changed(Some(&pairing.fingerprint), &route.txt.fingerprint)
        {
            let _ = set_pairing(&self.ctx, self.generation, PairingPhase::Idle, None);
            set_connection(
                &self.ctx,
                self.generation,
                ConnectionPhase::Error,
                Some(IDENTITY_CHANGED_MESSAGE.to_owned()),
            );
            return Err(SessionStep::Fatal);
        }

        if route.addresses.is_empty() {
            let delay = backoff_delay(*attempt);
            *attempt = attempt.saturating_add(1);
            if !self.show_reconnect_attempt(
                *attempt,
                delay,
                "No address for the PC yet; retrying discovery…".to_owned(),
            ) {
                return Err(SessionStep::Stopped);
            }
            self.verify_discovery().await;
            return Err(SessionStep::Reconnect(delay));
        }
        Ok(route)
    }

    /// Try every resolved address; on failure show reconnecting and back off.
    async fn connect_peer(&self, route: &ServerRoute, attempt: &mut u32) -> StepResult<Connection> {
        let server_name = route.txt.name.to_string();
        set_connection(
            &self.ctx,
            self.generation,
            ConnectionPhase::Connecting,
            Some(format!("Connecting to {server_name}…")),
        );
        update_view(&self.ctx, self.generation, |view| {
            view.attempt = *attempt;
            view.reconnect_in_ms = None;
        });
        emit(&self.ctx, ClientEvent::ConnectionChanged);

        let mut last_error = String::new();
        for address in &route.addresses {
            let socket = SocketAddr::new(*address, route.port);
            match self
                .ctx
                .endpoint
                .connect(socket, self.server_id, route.txt.fingerprint)
                .await
            {
                Ok(conn) => return Ok(conn),
                Err(error) => {
                    last_error = error.to_string();
                    debug!(server_id = %self.server_id, %socket, %error, "QUIC connect attempt failed");
                }
            }
        }

        self.verify_discovery().await;
        let delay = backoff_delay(*attempt);
        *attempt = attempt.saturating_add(1);
        if !self.show_reconnect_attempt(
            *attempt,
            delay,
            format!("Could not reach {server_name}; retrying…"),
        ) {
            return Err(SessionStep::Stopped);
        }
        debug!(server_id = %self.server_id, %last_error, "all connect attempts failed");
        Err(SessionStep::Reconnect(delay))
    }

    /// Move through `Authenticating` and open the control stream.
    async fn open_control(
        &self,
        conn: &Connection,
        route: &ServerRoute,
        attempt: &mut u32,
    ) -> StepResult<(SendStream, RecvStream)> {
        let server_name = route.txt.name.to_string();
        set_connection(
            &self.ctx,
            self.generation,
            ConnectionPhase::Authenticating,
            Some(format!("Authenticating with {server_name}…")),
        );
        match open_control_stream(conn).await {
            Ok(streams) => Ok(streams),
            Err(error) => {
                warn!(server_id = %self.server_id, %error, "failed to open control stream");
                let delay = backoff_delay(*attempt);
                *attempt = attempt.saturating_add(1);
                if !set_connection(
                    &self.ctx,
                    self.generation,
                    ConnectionPhase::Reconnecting,
                    Some("Connection was interrupted; retrying…".to_owned()),
                ) {
                    return Err(SessionStep::Stopped);
                }
                Err(SessionStep::Reconnect(delay))
            }
        }
    }

    /// Run the Hello/pairing handshake until authenticated or ended.
    async fn authenticate(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        cmd_rx: &mut mpsc::Receiver<SessionCommand>,
        route: &ServerRoute,
        attempt: &mut u32,
        protocol_version: u16,
    ) -> StepResult<AuthenticatedSession> {
        match self.perform_hello(send, recv, protocol_version).await {
            HelloOutcome::Accepted(session) => Ok(session),
            HelloOutcome::Retry(message) => {
                let delay = self.retry_delay(attempt, &message)?;
                Err(SessionStep::Reconnect(delay))
            }
            HelloOutcome::Fatal(message) => {
                set_connection(
                    &self.ctx,
                    self.generation,
                    ConnectionPhase::Error,
                    Some(message),
                );
                Err(SessionStep::Fatal)
            }
            HelloOutcome::PairingRequired { server, pairing } => {
                self.run_pairing(
                    send,
                    recv,
                    cmd_rx,
                    route,
                    &server,
                    pairing,
                    protocol_version,
                )
                .await
            }
        }
    }

    /// Send `Hello`; a rejected stored token is cleared and retried once.
    async fn perform_hello(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        protocol_version: u16,
    ) -> HelloOutcome {
        loop {
            let token = self
                .ctx
                .store
                .pairing(self.server_id)
                .and_then(|pairing| pairing.token);
            let hello = hello_frame(&self.client_info, token.clone(), protocol_version);
            let reply = match rpc_frame(send, recv, &hello, RPC_TIMEOUT).await {
                Ok(reply) => reply,
                Err(failure) => return HelloOutcome::Retry(failure.to_string()),
            };
            match classify_hello_reply(reply.reply) {
                HelloReply::Accepted(session) => return HelloOutcome::Accepted(*session),
                HelloReply::AuthRequired { server, pairing } => {
                    if token.is_some()
                        && let Err(error) = self.ctx.store.clear_token(self.server_id)
                    {
                        warn!(%error, "failed to clear rejected token");
                    }
                    return HelloOutcome::PairingRequired { server, pairing };
                }
                HelloReply::Error(error) => {
                    if error.code == ErrorCode::Unauthorized && token.is_some() {
                        if let Err(clear_error) = self.ctx.store.clear_token(self.server_id) {
                            warn!(%clear_error, "failed to clear rejected token");
                        }
                        continue;
                    }
                    return HelloOutcome::Fatal(format!("{}: {}", error.code, error.message));
                }
                HelloReply::Unexpected => {
                    return HelloOutcome::Fatal("unexpected reply to Hello".to_owned());
                }
            }
        }
    }

    /// Drive the PIN pairing retry loop until a token is accepted.
    async fn run_pairing(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        cmd_rx: &mut mpsc::Receiver<SessionCommand>,
        route: &ServerRoute,
        server: &ServerInfo,
        pairing: PairingMode,
        protocol_version: u16,
    ) -> StepResult<AuthenticatedSession> {
        let server_name = server.name.to_string();
        let guidance = if pairing == PairingMode::Disabled {
            "This PC does not require a PIN, but requested authentication.".to_owned()
        } else {
            format!("Enter the 6-digit PIN shown on {server_name}.")
        };
        update_view(&self.ctx, self.generation, |view| {
            view.server_name = Some(server_name);
            view.server_version = Some(server.app_version.clone());
            view.available_script_languages = server.available_script_languages.clone();
            view.phase = ConnectionPhase::Pairing;
            view.message = Some("Pairing required".to_owned());
        });
        if !set_pairing(
            &self.ctx,
            self.generation,
            PairingPhase::PinRequired,
            Some(guidance),
        ) {
            return Err(SessionStep::Stopped);
        }
        emit(&self.ctx, ClientEvent::ConnectionChanged);

        loop {
            let pin = self.wait_for_submitted_pin(cmd_rx).await?;
            if !set_pairing(
                &self.ctx,
                self.generation,
                PairingPhase::AwaitingApproval,
                Some("Waiting for approval on the PC…".to_owned()),
            ) {
                return Err(SessionStep::Stopped);
            }
            match self
                .pair_attempt(send, recv, route, server, pin, protocol_version)
                .await?
            {
                PairAttempt::Authenticated(session) => return Ok(*session),
                PairAttempt::Retry => {}
            }
        }
    }

    /// Wait for the user's PIN while rejecting other commands.
    async fn wait_for_submitted_pin(
        &self,
        cmd_rx: &mut mpsc::Receiver<SessionCommand>,
    ) -> StepResult<PairingPin> {
        loop {
            match cmd_rx.recv().await {
                None => return Err(SessionStep::Stopped),
                Some(SessionCommand::SubmitPin(pin)) => return Ok(pin),
                Some(SessionCommand::Execute { .. }) => {}
                Some(SessionCommand::Ping { reply, .. }) => {
                    let _ = reply.send(Err(CoreError::NotConnected));
                }
                Some(SessionCommand::Swiper { reply, .. }) => {
                    let _ = reply.send(Err(CoreError::NotConnected));
                }
                Some(SessionCommand::Profile { reply, .. }) => {
                    let _ = reply.send(Err(CoreError::NotConnected));
                }
            }
        }
    }

    async fn pair_attempt(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        route: &ServerRoute,
        server: &ServerInfo,
        pin: PairingPin,
        protocol_version: u16,
    ) -> StepResult<PairAttempt> {
        let pair_frame = RequestFrame {
            id: RequestId::new(),
            request: ClientRequest::Pair {
                client: self.client_info.clone(),
                pin,
            },
        };
        let pair_reply = match rpc_frame(send, recv, &pair_frame, PAIR_TIMEOUT).await {
            Ok(reply) => reply,
            Err(failure) => {
                self.fail_pairing(failure.to_string());
                return Ok(PairAttempt::Retry);
            }
        };
        match pair_reply.reply {
            ServerReply::PairAccepted {
                client_id: _,
                token,
            } => {
                self.finish_pairing(send, recv, route, server, token, protocol_version)
                    .await
            }
            ServerReply::Error { error } => {
                let message = format!("{}: {}", error.code, error.message);
                self.fail_pairing(message.clone());
                if matches!(
                    error.code,
                    ErrorCode::PairingDisabled | ErrorCode::UnsupportedProtocol
                ) {
                    set_connection(
                        &self.ctx,
                        self.generation,
                        ConnectionPhase::Error,
                        Some(message),
                    );
                    return Err(SessionStep::Fatal);
                }
                Ok(PairAttempt::Retry)
            }
            _ => {
                self.fail_pairing("Unexpected reply to pairing request.".to_owned());
                Ok(PairAttempt::Retry)
            }
        }
    }

    /// Store the issued token and complete authentication with a fresh Hello.
    async fn finish_pairing(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        route: &ServerRoute,
        server: &ServerInfo,
        token: ClientToken,
        protocol_version: u16,
    ) -> StepResult<PairAttempt> {
        if let Err(error) = self.ctx.store.save_pairing(
            self.server_id,
            route.txt.fingerprint,
            Some(token.clone()),
            Some(server.name.clone()),
        ) {
            set_connection(
                &self.ctx,
                self.generation,
                ConnectionPhase::Error,
                Some(format!("Could not store pairing: {error}")),
            );
            return Err(SessionStep::Fatal);
        }
        let hello = hello_frame(&self.client_info, Some(token), protocol_version);
        let reply = match rpc_frame(send, recv, &hello, RPC_TIMEOUT).await {
            Ok(reply) => reply,
            Err(failure) => {
                self.fail_pairing(failure.to_string());
                return Ok(PairAttempt::Retry);
            }
        };
        match classify_hello_reply(reply.reply) {
            HelloReply::Accepted(session) => Ok(PairAttempt::Authenticated(session)),
            HelloReply::AuthRequired { .. } => {
                if let Err(error) = self.ctx.store.clear_token(self.server_id) {
                    warn!(%error, "failed to clear token after failed Hello");
                }
                self.fail_pairing(
                    "The PC did not accept the new pairing token. Try again.".to_owned(),
                );
                Ok(PairAttempt::Retry)
            }
            HelloReply::Error(error) => {
                self.fail_pairing(format!("{}: {}", error.code, error.message));
                Ok(PairAttempt::Retry)
            }
            HelloReply::Unexpected => {
                self.fail_pairing("Unexpected reply from the PC.".to_owned());
                Ok(PairAttempt::Retry)
            }
        }
    }

    fn fail_pairing(&self, message: String) {
        set_pairing(
            &self.ctx,
            self.generation,
            PairingPhase::Failed,
            Some(message),
        );
    }

    /// Switch the view to `Syncing` with the accepted catalog and capabilities.
    fn begin_sync(&self, session: &AuthenticatedSession) -> bool {
        let mut shared = lock_shared(&self.ctx.shared);
        if shared.generation != self.generation {
            return false;
        }
        shared.view.server_name = Some(session.server.name.to_string());
        shared.view.server_version = Some(session.server.app_version.clone());
        shared.view.available_script_languages = session.server.available_script_languages.clone();
        shared.view.phase = ConnectionPhase::Syncing;
        shared.view.message = Some("Loading deck state…".to_owned());
        shared.view.pairing = PairingPhase::Idle;
        shared.view.pairing_message = None;
        shared.view.attempt = 0;
        shared.view.reconnect_in_ms = None;
        shared.view.applications.clone_from(&session.applications);
        shared
            .view
            .system_actions
            .clone_from(&session.system_actions);
        shared.view.user_accounts.clone_from(&session.user_accounts);
        shared.view.projection.reset();
        shared.view.projection.set_catalog(session.catalog.clone());
        drop(shared);
        emit(&self.ctx, ClientEvent::CatalogChanged);
        emit(&self.ctx, ClientEvent::PairingChanged);
        emit(&self.ctx, ClientEvent::ConnectionChanged);
        true
    }

    /// Accept the event stream and read its first `Snapshot` message.
    async fn accept_initial_state(
        &self,
        conn: &Connection,
        attempt: &mut u32,
    ) -> StepResult<(RecvStream, StateSnapshot)> {
        let event_stream = match timeout(EVENT_STREAM_TIMEOUT, accept_event_stream(conn)).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(error)) => {
                warn!(server_id = %self.server_id, %error, "failed to accept event stream");
                let delay = self.retry_delay(attempt, "Connection was interrupted; retrying…")?;
                return Err(SessionStep::Reconnect(delay));
            }
            Err(_) => {
                let delay =
                    self.retry_delay(attempt, "Timed out waiting for the state stream; retrying…")?;
                return Err(SessionStep::Reconnect(delay));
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
                let delay =
                    self.retry_delay(attempt, "The PC closed the state stream; retrying…")?;
                return Err(SessionStep::Reconnect(delay));
            }
            Ok(Err(error)) => {
                warn!(server_id = %self.server_id, %error, "failed to read initial snapshot");
                let delay =
                    self.retry_delay(attempt, "Could not read the deck snapshot; retrying…")?;
                return Err(SessionStep::Reconnect(delay));
            }
            Err(_) => {
                let delay = self.retry_delay(
                    attempt,
                    "Timed out waiting for the deck snapshot; retrying…",
                )?;
                return Err(SessionStep::Reconnect(delay));
            }
        };
        let ServerEvent::Snapshot { snapshot } = first_event else {
            warn!(server_id = %self.server_id, "first event stream message was not a snapshot");
            let delay = self.retry_delay(
                attempt,
                "The PC sent an unexpected state message; retrying…",
            )?;
            return Err(SessionStep::Reconnect(delay));
        };
        Ok((event_stream, snapshot))
    }

    fn apply_initial_snapshot(&self, snapshot: &StateSnapshot) -> bool {
        let mut shared = lock_shared(&self.ctx.shared);
        if shared.generation != self.generation {
            return false;
        }
        shared.view.projection.apply_snapshot_at(snapshot, now_ms());
        shared.view.message = Some("Syncing shared profiles…".to_owned());
        true
    }

    /// Adopt the server's shared profile state. Never upload local profiles
    /// automatically: a fresh server seeds its own empty Home profile, and an
    /// import of an old deck is an explicit user decision.
    async fn sync_shared_profiles(
        &self,
        session: &AuthenticatedSession,
        attempt: &mut u32,
    ) -> StepResult<()> {
        if !session.profiles.is_initialized() {
            let delay = self.retry_delay(
                attempt,
                "Server has no shared profiles yet; waiting for its default page…",
            )?;
            return Err(SessionStep::Reconnect(delay));
        }
        let synced_profiles = session.profiles.clone();
        if synced_profiles.profiles.is_empty() {
            warn!(server_id = %self.server_id, "shared profile synchronization produced no profiles");
            let delay = self.retry_delay(attempt, "No shared profiles available; retrying…")?;
            return Err(SessionStep::Reconnect(delay));
        }
        if let Err(error) = apply_profiles_state(&self.ctx, self.server_id, &synced_profiles) {
            set_connection(
                &self.ctx,
                self.generation,
                ConnectionPhase::Error,
                Some(format!("Could not store synced profiles: {error}")),
            );
            return Err(SessionStep::Fatal);
        }
        Ok(())
    }

    /// Move the view to `Connected` and persist connection metadata.
    fn mark_connected(&self, session: &AuthenticatedSession, route: &ServerRoute) -> bool {
        {
            let mut shared = lock_shared(&self.ctx.shared);
            if shared.generation != self.generation {
                return false;
            }
            shared.view.phase = ConnectionPhase::Connected;
            shared.view.message = None;
            shared.view.attempt = 0;
            shared.view.reconnect_in_ms = None;
        }
        if let Err(error) = self.ctx.store.mark_connected(self.server_id) {
            warn!(server_id = %self.server_id, %error, "could not mark server connected in store");
        }
        if let Err(error) = self.ctx.store.save_pairing(
            self.server_id,
            route.txt.fingerprint,
            None,
            Some(session.server.name.clone()),
        ) {
            warn!(server_id = %self.server_id, %error, "could not persist server pairing after connect");
        }
        emit(&self.ctx, ClientEvent::StateChanged);
        emit(&self.ctx, ClientEvent::ConnectionChanged);
        emit_profiles_events(&self.ctx);
        true
    }

    /// Serve commands and server events while the session is connected.
    async fn run_connected(
        &self,
        conn: &Connection,
        mut send: SendStream,
        mut recv: RecvStream,
        cmd_rx: &mut mpsc::Receiver<SessionCommand>,
        event_stream: RecvStream,
        attempt: &mut u32,
    ) -> StepResult<SessionStep> {
        let (event_tx_internal, mut event_rx) =
            mpsc::channel::<ServerEvent>(EVENT_CHANNEL_CAPACITY);
        let reader = tokio::spawn(async move {
            let mut event_stream = event_stream;
            while let Ok(Some(event)) = read_frame::<ServerEvent>(&mut event_stream).await {
                if event_tx_internal.send(event).await.is_err() {
                    break;
                }
            }
        });

        let mut ticker = tokio::time::interval(Duration::from_millis(250));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let changed = {
                        let mut shared = lock_shared(&self.ctx.shared);
                        if shared.generation != self.generation {
                            reader.abort();
                            return Err(SessionStep::Stopped);
                        }
                        shared.view.projection.tick(now_ms())
                    };
                    if changed {
                        emit(&self.ctx, ClientEvent::StateChanged);
                    }
                }
                command = cmd_rx.recv() => {
                    let Some(command) = command else {
                        reader.abort();
                        return Err(SessionStep::Stopped);
                    };
                    match self.handle_command(command, &mut send, &mut recv).await {
                        LoopControl::Continue => {}
                        LoopControl::Stopped => {
                            reader.abort();
                            return Err(SessionStep::Stopped);
                        }
                        LoopControl::ConnectionLost => break,
                    }
                }
                event = event_rx.recv() => {
                    let Some(event) = event else {
                        break;
                    };
                    match self.handle_server_event(event) {
                        LoopControl::Continue => {}
                        LoopControl::Stopped => {
                            reader.abort();
                            return Err(SessionStep::Stopped);
                        }
                        LoopControl::ConnectionLost => break,
                    }
                }
                _ = conn.closed() => {
                    break;
                }
            }
        }
        reader.abort();
        self.reconnect_after_loss(attempt).await
    }

    /// Record a lost connection and return the backoff step.
    async fn reconnect_after_loss(&self, attempt: &mut u32) -> StepResult<SessionStep> {
        *attempt = attempt.saturating_add(1);
        let delay = backoff_delay(*attempt);
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        let changed = update_view(&self.ctx, self.generation, |view| {
            view.phase = ConnectionPhase::Reconnecting;
            view.message = Some("Connection lost. Reconnecting…".to_owned());
            view.attempt = *attempt;
            view.reconnect_in_ms = Some(delay_ms);
            view.pairing = PairingPhase::Idle;
            view.pairing_message = None;
        });
        if !changed {
            return Err(SessionStep::Stopped);
        }
        emit(&self.ctx, ClientEvent::ConnectionChanged);
        self.verify_discovery().await;
        Ok(SessionStep::Reconnect(delay))
    }

    async fn handle_command(
        &self,
        command: SessionCommand,
        send: &mut SendStream,
        recv: &mut RecvStream,
    ) -> LoopControl {
        match command {
            SessionCommand::SubmitPin(_) => LoopControl::Continue,
            SessionCommand::Execute {
                request_id,
                action_id,
            } => self.handle_execute(request_id, action_id, send, recv).await,
            SessionCommand::Profile { request, reply } => {
                self.handle_profile(request, reply, send, recv).await
            }
            SessionCommand::Ping { nonce, reply } => {
                self.handle_ping(nonce, reply, send, recv).await
            }
            SessionCommand::Swiper {
                target,
                value,
                reply,
            } => self.handle_swiper(target, value, reply, send, recv).await,
        }
    }

    async fn handle_execute(
        &self,
        request_id: RequestId,
        action_id: ActionId,
        send: &mut SendStream,
        recv: &mut RecvStream,
    ) -> LoopControl {
        let frame = RequestFrame {
            id: request_id,
            request: ClientRequest::Execute {
                action_id: action_id.clone(),
            },
        };
        match rpc_frame(send, recv, &frame, RPC_TIMEOUT).await {
            Ok(reply) => match reply.reply {
                ServerReply::ExecuteAccepted {
                    action_id: accepted,
                    disposition,
                    ..
                } => {
                    let mut shared = lock_shared(&self.ctx.shared);
                    if shared.generation != self.generation {
                        return LoopControl::Stopped;
                    }
                    let registered = if disposition == ExecuteDisposition::Stopped {
                        shared
                            .view
                            .projection
                            .register_execute_stopped(request_id, &accepted)
                    } else {
                        shared
                            .view
                            .projection
                            .register_execute_accepted(request_id, &accepted)
                    };
                    if !registered {
                        debug!(?request_id, "accepted execute was no longer pending");
                    }
                    LoopControl::Continue
                }
                ServerReply::Error { error } => {
                    let message = format!("{}: {}", error.code, error.message);
                    self.finish_failed_execute(request_id, &action_id, message)
                }
                _ => self.finish_failed_execute(
                    request_id,
                    &action_id,
                    "Unexpected reply from the PC".to_owned(),
                ),
            },
            Err(failure) => {
                let message = failure.to_string();
                if matches!(
                    self.finish_failed_execute(request_id, &action_id, message),
                    LoopControl::Stopped
                ) {
                    return LoopControl::Stopped;
                }
                if matches!(failure, RpcFailure::Transport(_) | RpcFailure::Closed) {
                    LoopControl::ConnectionLost
                } else {
                    LoopControl::Continue
                }
            }
        }
    }

    fn finish_failed_execute(
        &self,
        request_id: RequestId,
        action_id: &ActionId,
        message: String,
    ) -> LoopControl {
        let feedback = {
            let mut shared = lock_shared(&self.ctx.shared);
            if shared.generation != self.generation {
                return LoopControl::Stopped;
            }
            shared
                .view
                .projection
                .fail_execute(request_id, action_id.clone(), message, now_ms())
        };
        emit(&self.ctx, ClientEvent::ActionFeedback(feedback));
        emit(&self.ctx, ClientEvent::StateChanged);
        LoopControl::Continue
    }

    async fn handle_profile(
        &self,
        request: ProfileRequest,
        reply: oneshot::Sender<Result<ProfileRpcResult, CoreError>>,
        send: &mut SendStream,
        recv: &mut RecvStream,
    ) -> LoopControl {
        let frame = profile_request_frame(request);
        match rpc_frame(send, recv, &frame, RPC_TIMEOUT).await {
            Ok(reply_frame) => match reply_frame.reply {
                ServerReply::ProfilesAccepted {
                    state,
                    added,
                    replaced,
                } => {
                    if let Err(error) = apply_profiles_state(&self.ctx, self.server_id, &state) {
                        let _ = reply.send(Err(CoreError::Internal(format!(
                            "could not store shared profiles: {error}"
                        ))));
                    } else {
                        emit_profiles_events(&self.ctx);
                        let _ = reply.send(Ok(ProfileRpcResult {
                            state,
                            added,
                            replaced,
                        }));
                    }
                }
                ServerReply::Error { error } => {
                    let _ = reply.send(Err(profile_rpc_error(&error)));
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
                if matches!(failure, RpcFailure::Transport(_) | RpcFailure::Closed) {
                    return LoopControl::ConnectionLost;
                }
            }
        }
        LoopControl::Continue
    }

    async fn handle_ping(
        &self,
        nonce: u64,
        reply: oneshot::Sender<Result<u64, CoreError>>,
        send: &mut SendStream,
        recv: &mut RecvStream,
    ) -> LoopControl {
        let started = Instant::now();
        let frame = RequestFrame {
            id: RequestId::new(),
            request: ClientRequest::Ping { nonce },
        };
        match rpc_frame(send, recv, &frame, RPC_TIMEOUT).await {
            Ok(reply_frame) => match reply_frame.reply {
                ServerReply::Pong { nonce: echoed, .. } if echoed == nonce => {
                    let rtt = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                    {
                        let mut shared = lock_shared(&self.ctx.shared);
                        if shared.generation == self.generation {
                            shared.view.rtt_ms = Some(rtt);
                        }
                    }
                    emit(&self.ctx, ClientEvent::PingResult { rtt_ms: rtt });
                    emit(&self.ctx, ClientEvent::ConnectionChanged);
                    let _ = reply.send(Ok(rtt));
                }
                _ => {
                    let _ =
                        reply.send(Err(CoreError::Internal("unexpected Pong reply".to_owned())));
                }
            },
            Err(failure) => {
                let _ = reply.send(Err(CoreError::Internal(failure.to_string())));
            }
        }
        LoopControl::Continue
    }

    async fn handle_swiper(
        &self,
        target: SwiperTarget,
        value: u8,
        reply: oneshot::Sender<Result<(), CoreError>>,
        send: &mut SendStream,
        recv: &mut RecvStream,
    ) -> LoopControl {
        let frame = RequestFrame {
            id: RequestId::new(),
            request: ClientRequest::SetSwiper { target, value },
        };
        match rpc_frame(send, recv, &frame, RPC_TIMEOUT + Duration::from_secs(2)).await {
            Ok(reply_frame) => match reply_frame.reply {
                ServerReply::SwiperAccepted { .. } => {
                    let _ = reply.send(Ok(()));
                }
                ServerReply::Error { error } => {
                    let _ = reply.send(Err(CoreError::Internal(error.message)));
                }
                _ => {
                    let _ = reply.send(Err(CoreError::Internal(
                        "unexpected swiper reply".to_owned(),
                    )));
                }
            },
            Err(failure) => {
                let _ = reply.send(Err(CoreError::Internal(failure.to_string())));
            }
        }
        LoopControl::Continue
    }

    fn handle_server_event(&self, event: ServerEvent) -> LoopControl {
        let effect = match event {
            ServerEvent::ServerRenamed { server } => {
                if !apply_server_renamed(&self.ctx, self.generation, self.server_id, &server) {
                    return LoopControl::Stopped;
                }
                return LoopControl::Continue;
            }
            other => {
                let mut shared = lock_shared(&self.ctx.shared);
                if shared.generation != self.generation {
                    return LoopControl::Stopped;
                }
                shared.view.projection.apply_server_event(other, now_ms())
            }
        };
        match effect {
            ProjectionEffect::Snapshot
            | ProjectionEffect::StateChanged(_)
            | ProjectionEffect::Countdown => {
                emit(&self.ctx, ClientEvent::StateChanged);
            }
            ProjectionEffect::IgnoredStale => {}
            ProjectionEffect::Feedback(feedback) => {
                emit(&self.ctx, ClientEvent::ActionFeedback(feedback));
                emit(&self.ctx, ClientEvent::StateChanged);
            }
            ProjectionEffect::ProfilesChanged(state) => {
                if let Err(error) = apply_profiles_state(&self.ctx, self.server_id, &state) {
                    warn!(
                        server_id = %self.server_id,
                        %error,
                        "could not store shared profiles from event"
                    );
                } else {
                    emit_profiles_events(&self.ctx);
                }
            }
            ProjectionEffect::CatalogChanged => {
                emit(&self.ctx, ClientEvent::CatalogChanged);
                emit(&self.ctx, ClientEvent::StateChanged);
            }
            ProjectionEffect::Shutdown(_) => return LoopControl::ConnectionLost,
        }
        LoopControl::Continue
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use streamdeck_protocol::{
        ClientId, DisplayName, PROTOCOL_VERSION, ServerPlatform, SessionId, TimestampMs,
    };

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

    fn test_client_info() -> ClientInfo {
        ClientInfo {
            client_id: ClientId::new(),
            name: DisplayName::new("Test Client").expect("client name"),
            platform: ClientPlatform::current(),
            app_version: "0.1.0-test".to_owned(),
        }
    }

    fn test_server_info() -> ServerInfo {
        ServerInfo {
            server_id: ServerId::new(),
            name: DisplayName::new("Studio PC").expect("server name"),
            app_version: "0.4.5".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            platform: ServerPlatform::Linux,
            available_script_languages: Some(vec![ScriptLanguage::Python, ScriptLanguage::Bash]),
        }
    }

    fn test_session_run(generation: u64) -> (SessionRun, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("streamdeck-session-run-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let store = ClientStore::open(&dir, "Supervisor Test").expect("store");
        let profiles = Arc::new(Mutex::new(ProfileStore::open(&dir).expect("profile store")));
        let cache = Arc::new(Mutex::new(ServerCache::new()));
        let (event_tx, _receiver) = broadcast::channel(16);
        let endpoint = Arc::new(ClientEndpoint::new().expect("endpoint"));
        let ctx = SessionContext {
            shared: Arc::new(Mutex::new(SupervisorShared {
                view: SupervisorView::default(),
                selected: None,
                session_tx: None,
                session_abort: None,
                generation,
            })),
            event_tx,
            store,
            profiles,
            cache,
            discovery: None,
            endpoint,
            app_version: "0.1.0-test".to_owned(),
        };
        let run = SessionRun {
            ctx,
            server_id: ServerId::new(),
            generation,
            client_info: test_client_info(),
        };
        (run, dir)
    }

    #[test]
    fn identity_change_is_detected_against_stored_fingerprint() {
        let stored = CertificateFingerprint::from_bytes([0x11; 32]);
        let advertised = CertificateFingerprint::from_bytes([0x11; 32]);
        let other = CertificateFingerprint::from_bytes([0x22; 32]);
        assert!(!identity_changed(None, &advertised));
        assert!(!identity_changed(Some(&stored), &advertised));
        assert!(identity_changed(Some(&stored), &other));
    }

    #[test]
    fn hello_reply_classification_separates_accepted_auth_error_and_unexpected() {
        let server = test_server_info();
        let accepted = ServerReply::HelloAccepted {
            session_id: SessionId::new(),
            server: server.clone(),
            catalog: ActionCatalog::default(),
            profiles: ProfilesState::default(),
            applications: Vec::new(),
            system_actions: Vec::new(),
            user_accounts: Vec::new(),
        };
        match classify_hello_reply(accepted) {
            HelloReply::Accepted(session) => {
                assert_eq!(session.server.server_id, server.server_id);
            }
            _ => panic!("expected Accepted"),
        }
        match classify_hello_reply(ServerReply::AuthRequired {
            server: server.clone(),
            pairing: PairingMode::Pin,
        }) {
            HelloReply::AuthRequired {
                server: returned,
                pairing,
            } => {
                assert_eq!(returned.server_id, server.server_id);
                assert_eq!(pairing, PairingMode::Pin);
            }
            _ => panic!("expected AuthRequired"),
        }
        match classify_hello_reply(ServerReply::Error {
            error: RpcError::new(ErrorCode::Unauthorized, "token rejected"),
        }) {
            HelloReply::Error(error) => assert_eq!(error.code, ErrorCode::Unauthorized),
            _ => panic!("expected Error"),
        }
        assert!(matches!(
            classify_hello_reply(ServerReply::Pong {
                nonce: 1,
                server_time_ms: TimestampMs::from_unix_ms(0),
            }),
            HelloReply::Unexpected
        ));
    }

    #[test]
    fn hello_frame_carries_protocol_version_and_client() {
        let client = test_client_info();
        let frame = hello_frame(&client, None, PROTOCOL_VERSION);
        match frame.request {
            ClientRequest::Hello {
                protocol_version,
                client: sent,
                token,
            } => {
                assert_eq!(protocol_version, PROTOCOL_VERSION);
                assert_eq!(sent, client);
                assert!(token.is_none());
            }
            other => panic!("unexpected request: {other:?}"),
        }
        let legacy = hello_frame(&client, None, 6);
        assert!(matches!(
            legacy.request,
            ClientRequest::Hello {
                protocol_version: 6,
                ..
            }
        ));
    }

    #[tokio::test]
    async fn begin_sync_retains_server_script_language_availability() {
        let (run, dir) = test_session_run(5);
        let mut server = test_server_info();
        server.available_script_languages = Some(vec![ScriptLanguage::Sh, ScriptLanguage::Bash]);
        let session = AuthenticatedSession {
            server,
            catalog: ActionCatalog::default(),
            profiles: ProfilesState::default(),
            applications: Vec::new(),
            system_actions: Vec::new(),
            user_accounts: Vec::new(),
        };

        assert!(run.begin_sync(&session));
        let view = lock_shared(&run.ctx.shared).view.clone();
        assert_eq!(
            view.available_script_languages,
            Some(vec![ScriptLanguage::Sh, ScriptLanguage::Bash])
        );
        drop(view);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn retry_delay_records_reconnecting_state_and_advances_attempts() {
        let (run, dir) = test_session_run(3);
        let mut attempt = 0;
        let delay = run.retry_delay(&mut attempt, "retrying").expect("delay");
        assert_eq!(attempt, 1);
        assert!(delay >= Duration::from_millis(500));
        assert!(delay < Duration::from_millis(700));
        let view = lock_shared(&run.ctx.shared).view.clone();
        assert_eq!(view.phase, ConnectionPhase::Reconnecting);
        assert_eq!(view.message.as_deref(), Some("retrying"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn transient_hello_failure_schedules_a_reconnect_instead_of_stopping() {
        let (run, dir) = test_session_run(3);
        let mut attempt = 0;
        // This is the outcome produced when the Hello RPC times out after a
        // long Android freeze (the server accepted QUIC but the reply missed
        // the 5 s window). It must re-enter the retry loop, not go Fatal.
        let HelloOutcome::Retry(message) =
            HelloOutcome::Retry("Reply was not received before the timeout".to_owned())
        else {
            unreachable!()
        };
        let delay = run
            .retry_delay(&mut attempt, &message)
            .expect("transient hello failure should schedule a retry");
        assert_eq!(attempt, 1);
        assert!(delay >= Duration::from_millis(500));
        assert!(delay < Duration::from_millis(700));
        let view = lock_shared(&run.ctx.shared).view.clone();
        assert_eq!(view.phase, ConnectionPhase::Reconnecting);
        assert_eq!(view.message.as_deref(), Some(message.as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn superseded_generation_stops_retry_transitions() {
        let (run, dir) = test_session_run(3);
        let stale = SessionRun {
            ctx: run.ctx.clone(),
            server_id: run.server_id,
            generation: 99,
            client_info: run.client_info.clone(),
        };
        let mut attempt = 0;
        assert!(matches!(
            stale.retry_delay(&mut attempt, "retrying"),
            Err(SessionStep::Stopped)
        ));
        assert!(!stale.show_reconnect_attempt(2, Duration::from_millis(250), "waiting".to_owned()));
        let view = lock_shared(&run.ctx.shared).view.clone();
        assert_eq!(view.phase, ConnectionPhase::Disconnected);
        assert_eq!(view.attempt, 0);
        let _ = std::fs::remove_dir_all(dir);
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

    #[tokio::test]
    async fn repeating_action_can_stop_while_its_first_execute_is_pending() {
        use streamdeck_protocol::{
            ActionDescriptor, ConcurrencyPolicy, CustomActionStep, FeedbackMode, WaitStyle,
        };

        let dir =
            std::env::temp_dir().join(format!("streamdeck-supervisor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let store = ClientStore::open(&dir, "Supervisor Test").expect("store");
        let mut profile_store = ProfileStore::open(&dir).expect("profile store");
        let profile_list = profile_store.profiles().to_vec();
        let repeat_id = ActionId::new("custom.repeat").expect("repeat id");
        let normal_id = ActionId::new("custom.once").expect("normal id");
        let make_action = |id: ActionId, repeat_after_ms| CustomAction {
            id,
            name: DisplayName::new("Test action").expect("name"),
            description: None,
            icon: Default::default(),
            color: None,
            feedback: FeedbackMode::Momentary,
            animation: streamdeck_protocol::KeyAnimation::Classic,
            initial_active: false,
            concurrency: ConcurrencyPolicy::Drop,
            repeat_after_ms,
            steps: vec![CustomActionStep::Wait {
                ms: 10,
                style: WaitStyle::Number,
            }],
        };
        let repeat_action = make_action(repeat_id.clone(), Some(100));
        let normal_action = make_action(normal_id.clone(), None);
        let catalog = ActionCatalog {
            actions: [&repeat_action, &normal_action]
                .into_iter()
                .map(|action| ActionDescriptor {
                    id: action.id.clone(),
                    name: action.name.clone(),
                    description: None,
                    icon: action.icon,
                    color: None,
                    feedback: action.feedback,
                    enabled: true,
                })
                .collect(),
        };
        profile_store
            .replace_all(profile_list, vec![repeat_action, normal_action])
            .expect("replace profiles");
        let profiles = Arc::new(Mutex::new(profile_store));
        let cache = Arc::new(Mutex::new(ServerCache::new()));
        let (event_tx, _receiver) = broadcast::channel(16);
        let supervisor =
            ConnectionSupervisor::new(store, profiles, cache, None, event_tx, "0.1.0-test")
                .expect("supervisor");
        let (session_tx, mut session_rx) = mpsc::channel(8);
        {
            let mut shared = lock_shared(&supervisor.shared);
            shared.view.phase = ConnectionPhase::Connected;
            shared.view.projection.set_catalog(catalog);
            shared.session_tx = Some(session_tx);
        }

        // The first press is still pending (the repeat loop never finishes on
        // its own), but the second press must be sent so the server can stop it.
        supervisor
            .execute_action(repeat_id.clone())
            .await
            .expect("first repeat press");
        supervisor
            .execute_action(repeat_id.clone())
            .await
            .expect("stop press must bypass the pending guard");

        // Non-repeating actions keep the duplicate-press guard.
        supervisor
            .execute_action(normal_id.clone())
            .await
            .expect("first normal press");
        assert!(matches!(
            supervisor.execute_action(normal_id).await,
            Err(CoreError::ActionBusy)
        ));

        let mut repeat_sent = 0;
        let mut normal_sent = 0;
        while let Ok(SessionCommand::Execute { action_id, .. }) = session_rx.try_recv() {
            if action_id == repeat_id {
                repeat_sent += 1;
            } else if action_id.as_str() == "custom.once" {
                normal_sent += 1;
            }
        }
        assert_eq!(repeat_sent, 2);
        assert_eq!(normal_sent, 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
