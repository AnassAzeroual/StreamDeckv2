//! One QUIC session: control-stream RPC (`Hello`/`Pair`/`Execute`/`Ping`) and
//! the server-initiated event stream (`Snapshot`, state deltas,
//! `ExecutionFinished`, `ServerShutdown`).
//!
//! # Handshake
//!
//! 1. Accept the client-initiated control stream (timeout: handshake timeout).
//! 2. First frame must be `Hello` (or a `Pair`); malformed frames close the
//!    connection with a protocol error because no request ID can be trusted.
//! 3. `Hello` validates the protocol version and client info, then:
//!    * pairing disabled → accept (trusted-LAN mode);
//!    * pairing `pin` and a valid token for the presented client ID → accept;
//!    * otherwise → `auth_required`, and the connection stays unauthenticated
//!      while the user enters the PIN.
//! 4. `Pair` validates the PIN (constant-time, TTL, attempts), runs the
//!    console/auto approval, issues a 256-bit token, stores its SHA-256, rotates
//!    the PIN, and replies `pair_accepted`. The client then sends `Hello` with
//!    the token on the same connection.
//! 5. On authentication the server subscribes to the engine **and** takes a
//!    snapshot atomically, replies `hello_accepted`, opens the event stream,
//!    sends exactly one `Snapshot`, and then forwards engine events.
//!
//! # Auth timeout
//!
//! `docs/protocol.md` lists a 10 s handshake/auth timeout. The client waits for
//! the user to type the PIN on the same connection, so the server enforces
//! 10 s for the control stream + first Hello and then an unauthenticated idle
//! timeout of `max(180 s, pin TTL + approval timeout + 30 s)` per read. This is
//! a deliberate compatibility extension (see the server report); QUIC's idle
//! timeout still reaps dead connections.
//!
//! # Session replacement
//!
//! At most one authenticated session per `ClientId` is active. A new session for
//! the same client cancels the old one, which closes its QUIC connection with
//! application code [`CLOSE_SESSION_REPLACED`].

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use streamdeck_protocol::{
    ClientId, ClientInfo, ClientPlatform, ClientRequest, ClientToken, CustomAction, ErrorCode,
    FeedbackMode, InstalledApplication, KeyAnimation, PairingMode, PairingPin, Profile,
    ProfilesState, ReplyFrame, RequestFrame, RpcError, ServerEvent, ServerReply, SessionId,
    ShutdownReason, StateSnapshot, SystemActionDescriptor, TimestampMs, UserAccountDescriptor,
    is_supported_protocol_version, supported_protocol_versions_label, supports_key_animations,
    supports_none_options, supports_repeat_actions,
};
use streamdeck_transport::{
    TransportError, accept_control_stream, negotiated_protocol_version, open_event_stream, quinn,
    read_frame, write_frame,
};
use tokio::{sync::broadcast, task::JoinHandle};
use tokio_util::sync::CancellationToken;

use crate::{
    access::{DeviceAccessStore, DevicePinFailure},
    data::PairedClients,
    deck::DeckRuntime,
    pairing::{
        ApprovalCoordinator, ApprovalOutcome, PairingManager, PinFailure, announce_pin,
        generate_token, pairing_summary,
    },
    presence::{ConnectedClient, PresenceRegistry},
    profiles::{ProfileChange, ProfileOpError, SharedProfiles},
    server_identity::ServerIdentity,
};

/// Application close code: normal shutdown / end of session.
pub const CLOSE_NORMAL: u32 = 0;
/// Application close code: server overloaded (connection limit reached).
pub const CLOSE_OVERLOADED: u32 = 1;
/// Application close code: protocol violation (malformed frame, event lag).
pub const CLOSE_PROTOCOL_ERROR: u32 = 2;
/// Application close code: session superseded by a newer session for the same
/// client ID.
pub const CLOSE_SESSION_REPLACED: u32 = 3;
/// Application close code: server is shutting down.
pub const CLOSE_SHUTDOWN: u32 = 4;
/// Application close code: unauthenticated handshake/auth timeout.
pub const CLOSE_AUTH_TIMEOUT: u32 = 5;

/// Default handshake timeout for accepting the control stream and the first
/// Hello frame (protocol default: 10 s).
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Minimum unauthenticated idle timeout after `auth_required`, so a human can
/// read the PIN off the PC and type it on the phone.
pub const MIN_UNAUTH_TIMEOUT: Duration = Duration::from_secs(180);

/// Extra slack added to `pin TTL + approval timeout` for the unauthenticated
/// idle window.
pub const UNAUTH_TIMEOUT_SLACK: Duration = Duration::from_secs(30);

/// Short pause after finishing a stream before closing the connection so a
/// final error reply / `ServerShutdown` event is transmitted first.
const CLOSE_GRACE: Duration = Duration::from_millis(80);
/// Grace period for the event forwarder to send `ServerShutdown` on shutdown.
const SHUTDOWN_FORWARD_GRACE: Duration = Duration::from_secs(2);

/// Registry enforcing one active authenticated session per client ID.
#[derive(Debug, Default)]
pub struct SessionRegistry {
    sessions: Mutex<HashMap<ClientId, SessionSlot>>,
}

#[derive(Debug, Clone)]
struct SessionSlot {
    session_id: SessionId,
    cancel: CancellationToken,
}

impl SessionRegistry {
    /// Create an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register `session_id` as the active session for `client_id`.
    ///
    /// If an older session exists for the same client, its cancellation token is
    /// cancelled (it closes its connection) and the old session ID is returned.
    pub fn register(
        &self,
        client_id: ClientId,
        session_id: SessionId,
        cancel: CancellationToken,
    ) -> Option<SessionId> {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous = sessions.insert(client_id, SessionSlot { session_id, cancel });
        if let Some(previous) = &previous {
            previous.cancel.cancel();
        }
        previous.map(|slot| slot.session_id)
    }

    /// Remove the registration if it still belongs to `session_id`.
    pub fn remove(&self, client_id: &ClientId, session_id: SessionId) {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let matches = sessions
            .get(client_id)
            .is_some_and(|slot| slot.session_id == session_id);
        if matches {
            sessions.remove(client_id);
        }
    }

    /// Number of currently registered sessions (diagnostics/tests).
    #[must_use]
    pub fn len(&self) -> usize {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Whether no sessions are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Everything a session task needs from the running server.
#[derive(Clone, Debug)]
pub struct SessionContext {
    /// Live public server identity (name can change via `RenameServer`).
    pub identity: Arc<ServerIdentity>,
    /// Engine handle for admission, catalog, and event subscription.
    pub engine: streamdeck_engine::EngineHandle,
    /// Pairing PIN state machine.
    pub pairing: Arc<PairingManager>,
    /// Console/auto approval coordinator.
    pub approver: Arc<ApprovalCoordinator>,
    /// Per-device pairing PINs (when non-empty, pairing requires one of these
    /// instead of the legacy global PIN / no-PIN mode).
    pub access: Arc<DeviceAccessStore>,
    /// Live authenticated-client presence for the server UI.
    pub presence: Arc<PresenceRegistry>,
    /// Whether pairing PINs may be printed to the console (false in GUI mode).
    pub console_announcements: bool,
    /// Persisted paired clients (token hashes).
    pub paired: Arc<PairedClients>,
    /// Server-authoritative shared deck state (profiles + custom actions).
    pub profiles: Arc<SharedProfiles>,
    /// Runtime compiler/installer for app-authored custom actions.
    pub deck: Arc<DeckRuntime>,
    /// Active-session registry (one session per client ID).
    pub sessions: Arc<SessionRegistry>,
    /// Server shutdown token.
    pub shutdown: CancellationToken,
    /// Native input worker used for media volume keys (HUD).
    pub input_worker: Option<Arc<streamdeck_input::InputWorker>>,
    /// Timeout for the control stream and the first Hello.
    pub handshake_timeout: Duration,
    /// Idle timeout while unauthenticated (after `auth_required`).
    pub unauth_timeout: Duration,
}

impl SessionContext {
    /// Default unauthenticated idle timeout for the given pairing settings.
    #[must_use]
    pub fn unauth_timeout_for(pin_ttl: Duration, approval_timeout: Duration) -> Duration {
        MIN_UNAUTH_TIMEOUT.max(pin_ttl + approval_timeout + UNAUTH_TIMEOUT_SLACK)
    }
}

/// Result of one session task (for logging).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionExit {
    /// The peer closed the control stream/connection.
    Disconnected,
    /// Protocol violation (malformed frame, invalid first frame, …).
    ProtocolError,
    /// Handshake/authentication timed out.
    AuthTimeout,
    /// Server shutdown (`ServerShutdown` sent on the event stream).
    ServerShutdown,
    /// Superseded by a newer session for the same client.
    Replaced,
    /// Event-stream lag; connection closed for a clean re-sync.
    EventLag,
    /// Stream setup failed.
    StreamError,
}

/// Run one accepted connection to completion.
///
/// Never panics; every failure path logs (without secrets) and closes the
/// connection with a meaningful application close code.
pub async fn run_session(conn: quinn::Connection, ctx: Arc<SessionContext>) {
    let peer = conn.remote_address();
    tracing::info!(%peer, "QUIC connection accepted");
    let Some(protocol_version) = negotiated_protocol_version(&conn) else {
        tracing::warn!(%peer, "connection did not negotiate a supported StreamDeck ALPN");
        conn.close(CLOSE_PROTOCOL_ERROR.into(), b"unsupported protocol");
        return;
    };

    let (mut send, mut recv) =
        match tokio::time::timeout(ctx.handshake_timeout, accept_control_stream(&conn)).await {
            Ok(Ok(streams)) => streams,
            Ok(Err(error)) => {
                tracing::debug!(%peer, %error, "control stream was not opened");
                conn.close(CLOSE_PROTOCOL_ERROR.into(), b"control stream required");
                return;
            }
            Err(_) => {
                tracing::info!(%peer, "control stream handshake timed out");
                conn.close(CLOSE_AUTH_TIMEOUT.into(), b"control stream timeout");
                return;
            }
        };

    // Only one control stream is accepted. Once it is owned, reset any *other*
    // client-opened bidirectional streams. The rejector must start only after
    // the control stream has been accepted: starting it earlier races with
    // `accept_control_stream` and can occasionally reset the control stream
    // itself. The rejector exits when the connection closes.
    spawn_stream_rejector(&conn);

    let exit = run_handshake(&conn, &ctx, &mut send, &mut recv, protocol_version).await;
    match exit {
        SessionExit::Disconnected | SessionExit::ServerShutdown | SessionExit::Replaced => {
            tracing::info!(%peer, ?exit, "session ended");
        }
        SessionExit::AuthTimeout
        | SessionExit::ProtocolError
        | SessionExit::EventLag
        | SessionExit::StreamError => {
            tracing::warn!(%peer, ?exit, "session ended with error");
        }
    }
}

fn spawn_stream_rejector(conn: &quinn::Connection) {
    let conn = conn.clone();
    tokio::spawn(async move {
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let _ = send.reset(0u32.into());
            let _ = recv.stop(0u32.into());
        }
    });
}

/// Handshake loop: accepts `Hello` and `Pair` until the connection is
/// authenticated (then hands off to [`run_authenticated`]) or closed.
#[allow(clippy::too_many_lines)] // one linear Hello/Pair state machine
async fn run_handshake(
    conn: &quinn::Connection,
    ctx: &Arc<SessionContext>,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
    negotiated_version: u16,
) -> SessionExit {
    let mut pair_failures: u32 = 0;
    let mut first_frame = true;

    loop {
        let read_timeout = if first_frame {
            ctx.handshake_timeout
        } else {
            ctx.unauth_timeout
        };
        let read = read_unauth_frame(recv, read_timeout, &ctx.shutdown).await;
        let frame = match read {
            FrameRead::Frame(frame) => frame,
            FrameRead::Eof => return SessionExit::Disconnected,
            FrameRead::Shutdown => {
                conn.close(CLOSE_SHUTDOWN.into(), b"server shutting down");
                return SessionExit::ServerShutdown;
            }
            FrameRead::Timeout => {
                tracing::info!(
                    "closing unauthenticated connection after {:?} without a request",
                    read_timeout
                );
                conn.close(CLOSE_AUTH_TIMEOUT.into(), b"auth timeout");
                return SessionExit::AuthTimeout;
            }
            FrameRead::Error(error) => {
                tracing::warn!(%error, "malformed frame during handshake");
                conn.close(CLOSE_PROTOCOL_ERROR.into(), b"malformed frame");
                return SessionExit::ProtocolError;
            }
        };
        first_frame = false;
        let request_id = frame.id;

        match frame.request {
            ClientRequest::Hello {
                protocol_version,
                client,
                token,
            } => {
                if !is_supported_protocol_version(protocol_version)
                    || protocol_version != negotiated_version
                {
                    tracing::warn!(
                        peer_version = protocol_version,
                        negotiated_version,
                        "client protocol version is not supported"
                    );
                    let reply = ServerReply::Error {
                        error: RpcError::new(
                            ErrorCode::UnsupportedProtocol,
                            format!(
                                "this server supports protocol versions {}; negotiated version is \
                                 {negotiated_version}; update the client",
                                supported_protocol_versions_label()
                            ),
                        ),
                    };
                    return close_with_reply(
                        conn,
                        send,
                        request_id,
                        reply,
                        CLOSE_PROTOCOL_ERROR,
                        b"unsupported protocol",
                        negotiated_version,
                    )
                    .await;
                }
                if let Err(error) = client.validate() {
                    return close_with_reply(
                        conn,
                        send,
                        request_id,
                        ServerReply::Error { error },
                        CLOSE_PROTOCOL_ERROR,
                        b"invalid hello",
                        negotiated_version,
                    )
                    .await;
                }

                // Device PIN entries (managed in the server GUI) take precedence
                // over the legacy config pairing mode for its device type: a
                // client needs a valid token linked to an enabled entry of that
                // type, and Pair must use one of that type's device PINs.
                let device_pin_required = ctx.access.requires_device_pin(client.platform);
                let token_valid = token
                    .as_ref()
                    .is_some_and(|token| ctx.paired.verify_token(&client.client_id, token));
                let blocked_by_access =
                    token_valid && ctx.access.client_is_blocked(&client.client_id);
                let allowed_device_token = token_valid
                    && ctx
                        .access
                        .allows_device_token(&client.client_id, client.platform);
                if blocked_by_access {
                    tracing::info!(
                        client_id = %client.client_id,
                        "client is linked to a disabled device access entry; requiring pairing"
                    );
                }
                let authenticated = if device_pin_required {
                    allowed_device_token && !blocked_by_access
                } else {
                    match ctx.pairing.mode() {
                        PairingMode::Disabled => true,
                        PairingMode::Pin => token_valid && !blocked_by_access,
                    }
                };
                if authenticated {
                    return run_authenticated(
                        conn,
                        ctx,
                        send,
                        recv,
                        request_id,
                        client,
                        negotiated_version,
                    )
                    .await;
                }

                if token.is_some() {
                    tracing::info!(
                        client_id = %client.client_id,
                        "hello presented a token that is not paired; requesting pairing"
                    );
                }
                let reply = ServerReply::AuthRequired {
                    server: ctx.identity.info(),
                    // Report PIN mode when device entries are active so clients
                    // show the PIN-entry UI even if legacy pairing is disabled.
                    pairing: if device_pin_required {
                        PairingMode::Pin
                    } else {
                        ctx.pairing.mode()
                    },
                };
                if write_reply(send, request_id, reply, negotiated_version)
                    .await
                    .is_err()
                {
                    return SessionExit::Disconnected;
                }
            }
            ClientRequest::Pair { client, pin } => {
                let reply = handle_pair(ctx, &client, &pin, &mut pair_failures).await;
                if write_reply(send, request_id, reply, negotiated_version)
                    .await
                    .is_err()
                {
                    return SessionExit::Disconnected;
                }
            }
            ClientRequest::Execute { .. }
            | ClientRequest::Ping { .. }
            | ClientRequest::RenameServer { .. }
            | ClientRequest::ProfileSave { .. }
            | ClientRequest::ProfileDelete { .. }
            | ClientRequest::ProfileActivate { .. }
            | ClientRequest::ProfilesImport { .. }
            | ClientRequest::ProfilesBootstrap { .. }
            | ClientRequest::CustomActionSave { .. }
            | ClientRequest::CustomActionDelete { .. }
            | ClientRequest::SetSwiper { .. } => {
                let reply = ServerReply::Error {
                    error: RpcError::new(
                        ErrorCode::Unauthorized,
                        "not authenticated; send Hello and pair first",
                    ),
                };
                if write_reply(send, request_id, reply, negotiated_version)
                    .await
                    .is_err()
                {
                    return SessionExit::Disconnected;
                }
            }
        }
    }
}

enum FrameRead {
    Frame(RequestFrame),
    Eof,
    Timeout,
    Shutdown,
    Error(TransportError),
}

async fn read_unauth_frame(
    recv: &mut quinn::RecvStream,
    timeout: Duration,
    shutdown: &CancellationToken,
) -> FrameRead {
    tokio::select! {
        biased;
        () = shutdown.cancelled() => FrameRead::Shutdown,
        result = tokio::time::timeout(timeout, read_frame::<RequestFrame>(recv)) => match result {
            Ok(Ok(Some(frame))) => FrameRead::Frame(frame),
            Ok(Ok(None)) => FrameRead::Eof,
            Ok(Err(error)) => FrameRead::Error(error),
            Err(_) => FrameRead::Timeout,
        }
    }
}

/// Guidance returned when legacy console approval is unavailable.
const CONSOLE_APPROVAL_UNAVAILABLE: &str = "console approval is unavailable; run the server interactively or set pairing_approval = \"auto\" on the PC";
/// Guidance returned when a device-PIN approval request is unavailable.
const DEVICE_APPROVAL_UNAVAILABLE: &str = "pairing approval is unavailable on the PC; open the StreamDeck Server app and approve requests interactively, or set this device PIN to auto-approve";

/// The pairing backend an attempt is running against.
///
/// The two backends have different `begin_pairing`/`complete_pairing`
/// contracts (a global rotating PIN vs per-device access entries), so a full
/// shared pairing trait is deliberately deferred; this enum abstracts the
/// abort step shared by the approval and token-issuance helpers below.
#[derive(Clone, Copy)]
enum PairingBackend<'a> {
    /// Legacy global PIN managed by [`PairingManager`].
    Legacy(&'a PairingManager),
    /// Per-device PIN entries managed by [`DeviceAccessStore`].
    Device(&'a DeviceAccessStore),
}

impl PairingBackend<'_> {
    /// Release the pending pairing claim so another client can try.
    async fn abort(self) {
        match self {
            Self::Legacy(pairing) => pairing.abort_pairing().await,
            Self::Device(access) => access.abort_pairing(),
        }
    }
}

/// Apply an approval outcome for the active pairing backend.
///
/// Aborts the pending claim on every non-approved outcome and counts a failed
/// attempt for denied, timed-out, and unavailable approvals (a busy approval
/// does not count). Returns `Ok(())` when approved, else the error reply.
async fn resolve_approval(
    backend: PairingBackend<'_>,
    outcome: ApprovalOutcome,
    pair_failures: &mut u32,
    unavailable_message: &str,
) -> Result<(), Box<ServerReply>> {
    let reply = match outcome {
        ApprovalOutcome::Approved => return Ok(()),
        ApprovalOutcome::Busy => ServerReply::Error {
            error: RpcError::new(
                ErrorCode::RateLimited,
                "another pairing request is already awaiting approval",
            )
            .retryable(),
        },
        ApprovalOutcome::Denied => ServerReply::Error {
            error: RpcError::new(
                ErrorCode::PairingFailed,
                "pairing request was denied on the PC",
            ),
        },
        ApprovalOutcome::TimedOut => ServerReply::Error {
            error: RpcError::new(
                ErrorCode::PairingFailed,
                "pairing approval timed out on the PC; try again",
            ),
        },
        ApprovalOutcome::Unavailable => ServerReply::Error {
            error: RpcError::new(ErrorCode::PairingFailed, unavailable_message),
        },
    };
    backend.abort().await;
    if outcome != ApprovalOutcome::Busy {
        *pair_failures = pair_failures.saturating_add(1);
    }
    Err(Box::new(reply))
}

/// Generate a pairing token and persist its hash for `client`.
///
/// On token-generation or persistence failure the active claim is aborted and
/// the shared internal-error reply is returned. `generate` is injectable so
/// tests can exercise the token-failure path.
async fn issue_token_and_pair<E: std::fmt::Display>(
    paired: &PairedClients,
    backend: PairingBackend<'_>,
    client: &ClientInfo,
    generate: impl FnOnce() -> Result<ClientToken, E>,
) -> Result<(ClientId, ClientToken), Box<ServerReply>> {
    let token = match generate() {
        Ok(token) => token,
        Err(error) => {
            backend.abort().await;
            tracing::error!(%error, "token generation failed");
            return Err(Box::new(ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::Internal,
                    "the PC could not generate a pairing token; try again",
                ),
            }));
        }
    };
    let client_id = client.client_id;
    if let Err(error) = paired.add_or_replace(client_id, client.name.clone(), &token) {
        backend.abort().await;
        tracing::error!(%error, "could not persist pairing");
        return Err(Box::new(ServerReply::Error {
            error: RpcError::new(
                ErrorCode::Internal,
                "the PC could not save the pairing; check the server logs",
            ),
        }));
    }
    Ok((client_id, token))
}

/// Handle one `Pair` request while unauthenticated.
///
/// Validates the PIN, runs the approval prompt, issues a token, rotates the PIN,
/// and returns the reply. Never logs the PIN or token.
async fn handle_pair(
    ctx: &SessionContext,
    client: &ClientInfo,
    pin: &PairingPin,
    pair_failures: &mut u32,
) -> ServerReply {
    let device_pin_required = ctx.access.requires_device_pin(client.platform);
    if !device_pin_required && ctx.pairing.mode() == PairingMode::Disabled {
        return ServerReply::Error {
            error: RpcError::new(
                ErrorCode::PairingDisabled,
                "pairing is disabled on this PC; send Hello without a token",
            ),
        };
    }
    if let Err(error) = client.validate() {
        return ServerReply::Error { error };
    }
    // Per-connection cap on failed attempts (in addition to the per-PIN attempt
    // counter and rotation). Prevents one connection from grinding through
    // rotated PINs.
    let connection_cap = ctx.pairing.max_attempts();
    if *pair_failures >= connection_cap {
        return ServerReply::Error {
            error: RpcError::new(
                ErrorCode::RateLimited,
                "too many pairing attempts on this connection; reconnect and try again",
            )
            .retryable(),
        };
    }

    if device_pin_required {
        return handle_device_pair(ctx, client, pin, pair_failures).await;
    }

    match ctx.pairing.begin_pairing(pin, Instant::now()).await {
        Ok(()) => {}
        Err(failure) => {
            return pin_failure_reply(failure, pair_failures, ctx.console_announcements);
        }
    }

    let summary = pairing_summary(
        client.name.as_str(),
        client_platform_label(client.platform),
        &client.app_version,
        &client.client_id.to_string(),
        ctx.identity.info().name.as_str(),
    );
    let approval = ctx.approver.request(&summary).await;
    let approval_result = resolve_approval(
        PairingBackend::Legacy(&ctx.pairing),
        approval,
        pair_failures,
        CONSOLE_APPROVAL_UNAVAILABLE,
    )
    .await;
    match approval {
        ApprovalOutcome::Denied => tracing::info!(
            client_id = %client.client_id,
            "pairing request denied by the console operator"
        ),
        ApprovalOutcome::TimedOut => tracing::info!(
            client_id = %client.client_id,
            "pairing approval timed out"
        ),
        _ => {}
    }
    if let Err(reply) = approval_result {
        return *reply;
    }

    let (client_id, token) = match issue_token_and_pair(
        ctx.paired.as_ref(),
        PairingBackend::Legacy(&ctx.pairing),
        client,
        generate_token,
    )
    .await
    {
        Ok(pair) => pair,
        Err(reply) => return *reply,
    };
    if let Some(next_pin) = ctx.pairing.complete_pairing(Instant::now()).await
        && ctx.console_announcements
    {
        announce_pin(&next_pin);
    }
    tracing::info!(
        client_id = %client_id,
        client_name = %client.name,
        platform = client_platform_label(client.platform),
        "pairing approved; token issued (hash stored)"
    );
    ServerReply::PairAccepted { client_id, token }
}

/// Pairing using a per-device PIN entry from the server GUI store.
#[allow(clippy::too_many_lines)] // one linear device-PIN pairing flow
async fn handle_device_pair(
    ctx: &SessionContext,
    client: &ClientInfo,
    pin: &PairingPin,
    pair_failures: &mut u32,
) -> ServerReply {
    let claim = match ctx
        .access
        .begin_pairing(pin, client.platform, TimestampMs::now().as_u64())
    {
        Ok(claim) => claim,
        Err(DevicePinFailure::Disabled) => {
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingDisabled,
                    "pairing is disabled on this PC; send Hello without a token",
                ),
            };
        }
        Err(DevicePinFailure::Busy) => {
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::RateLimited,
                    "another pairing request is already awaiting approval",
                )
                .retryable(),
            };
        }
        Err(DevicePinFailure::Incorrect { remaining_attempts }) => {
            *pair_failures = pair_failures.saturating_add(1);
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    format!(
                        "incorrect device PIN ({remaining_attempts} attempt{} remaining)",
                        if remaining_attempts == 1 { "" } else { "s" }
                    ),
                ),
            };
        }
        Err(DevicePinFailure::Locked { retry_after_secs }) => {
            *pair_failures = pair_failures.saturating_add(1);
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::RateLimited,
                    format!("too many incorrect PIN attempts; try again in {retry_after_secs} s"),
                )
                .retryable(),
            };
        }
        Err(DevicePinFailure::PlatformMismatch { expected }) => {
            *pair_failures = pair_failures.saturating_add(1);
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    format!(
                        "this PIN is for a {expected} device; use the PIN for this device type"
                    ),
                ),
            };
        }
    };

    let summary = format!(
        "{} Device access: \"{}\".",
        pairing_summary(
            client.name.as_str(),
            client_platform_label(client.platform),
            &client.app_version,
            &client.client_id.to_string(),
            ctx.identity.info().name.as_str(),
        ),
        claim.label
    );
    let outcome = if claim.approval == crate::access::DeviceApproval::Auto {
        ApprovalOutcome::Approved
    } else {
        // A device entry configured as "Ask on PC" always asks the interactive
        // operator (the GUI channel), even if legacy global approval is auto.
        ctx.approver.request_interactive(&summary).await
    };
    let approval_result = resolve_approval(
        PairingBackend::Device(&ctx.access),
        outcome,
        pair_failures,
        DEVICE_APPROVAL_UNAVAILABLE,
    )
    .await;
    if outcome == ApprovalOutcome::Denied {
        tracing::info!(
            client_id = %client.client_id,
            access_label = %claim.label,
            "device pairing request denied on the PC"
        );
    }
    if let Err(reply) = approval_result {
        return *reply;
    }

    let (client_id, token) = match issue_token_and_pair(
        ctx.paired.as_ref(),
        PairingBackend::Device(&ctx.access),
        client,
        generate_token,
    )
    .await
    {
        Ok(pair) => pair,
        Err(reply) => return *reply,
    };
    if let Err(error) = ctx.access.complete_pairing(
        claim.entry_id,
        client_id,
        client.name.as_str(),
        client_platform_label(client.platform),
        &client.app_version,
    ) {
        // Do not leave a token issued if the access link could not be saved.
        if let Err(cleanup_error) = ctx.paired.remove(&client_id) {
            tracing::warn!(
                %cleanup_error,
                %client_id,
                "could not roll back paired client after access-link failure"
            );
        }
        ctx.access.abort_pairing();
        tracing::error!(%error, "could not link pairing to device access entry");
        return ServerReply::Error {
            error: RpcError::new(
                ErrorCode::Internal,
                "the PC could not save the device access link; check the server logs",
            ),
        };
    }
    tracing::info!(
        client_id = %client_id,
        client_name = %client.name,
        platform = client_platform_label(client.platform),
        access_label = %claim.label,
        "device PIN pairing approved; token issued (hash stored)"
    );
    ServerReply::PairAccepted { client_id, token }
}

fn pin_failure_reply(failure: PinFailure, pair_failures: &mut u32, announce: bool) -> ServerReply {
    match failure {
        PinFailure::Disabled => ServerReply::Error {
            error: RpcError::new(ErrorCode::PairingDisabled, "pairing is disabled on this PC"),
        },
        PinFailure::Expired { new_pin } => {
            if let Some(pin) = new_pin
                && announce
            {
                announce_pin(&pin);
            }
            *pair_failures = pair_failures.saturating_add(1);
            ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "the pairing PIN has expired; a new PIN is shown on the PC",
                ),
            }
        }
        PinFailure::Incorrect { remaining_attempts } => {
            *pair_failures = pair_failures.saturating_add(1);
            ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    format!(
                        "incorrect pairing PIN ({remaining_attempts} attempt{} remaining)",
                        if remaining_attempts == 1 { "" } else { "s" }
                    ),
                ),
            }
        }
        PinFailure::Exhausted { new_pin } => {
            *pair_failures = pair_failures.saturating_add(1);
            if let Some(pin) = new_pin
                && announce
            {
                announce_pin(&pin);
                ServerReply::Error {
                    error: RpcError::new(
                        ErrorCode::PairingFailed,
                        "too many incorrect attempts; a new PIN is shown on the PC",
                    ),
                }
            } else {
                // Fixed PIN: the PIN is locked for a while rather than rotated.
                ServerReply::Error {
                    error: RpcError::new(
                        ErrorCode::PairingFailed,
                        "too many incorrect attempts; wait for the lockout to end and try again",
                    )
                    .retryable(),
                }
            }
        }
        PinFailure::Locked { retry_after_secs } => {
            *pair_failures = pair_failures.saturating_add(1);
            ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::RateLimited,
                    format!("too many incorrect attempts; try again in {retry_after_secs} s"),
                )
                .retryable(),
            }
        }
        PinFailure::Busy => ServerReply::Error {
            error: RpcError::new(
                ErrorCode::RateLimited,
                "another pairing request is already awaiting approval",
            )
            .retryable(),
        },
    }
}

fn client_platform_label(platform: ClientPlatform) -> &'static str {
    match platform {
        ClientPlatform::Android => "android",
        ClientPlatform::Ios => "ios",
        ClientPlatform::Windows => "windows",
        ClientPlatform::Linux => "linux",
        ClientPlatform::Macos => "macos",
        ClientPlatform::Other => "other",
    }
}

/// Client-facing capability lists gathered before superseding an old session.
struct ClientCapabilities {
    applications: Vec<InstalledApplication>,
    system_actions: Vec<SystemActionDescriptor>,
    user_accounts: Vec<UserAccountDescriptor>,
}

/// Enumerate installed applications and OS capabilities.
///
/// Runs before superseding an existing session: if the OS scan is slow (or a
/// cold PowerShell startup), the old session stays connected until the new one
/// is actually ready to receive `HelloAccepted`.
async fn gather_capabilities() -> ClientCapabilities {
    let applications = crate::apps::installed_applications_async().await;
    let system_actions = crate::system_actions::system_actions();
    let user_accounts = match tokio::task::spawn_blocking(crate::sessions::user_accounts).await {
        Ok(accounts) => accounts,
        Err(error) => {
            tracing::warn!(%error, "user account enumeration task failed");
            Vec::new()
        }
    };
    ClientCapabilities {
        applications,
        system_actions,
        user_accounts,
    }
}

/// Subscribe to engine events and take the matching snapshot in one engine
/// step, so the snapshot precedes every event delivered on the receiver and
/// includes every mutation before it.
async fn subscribe_engine(
    ctx: &SessionContext,
    client_id: ClientId,
) -> Result<(broadcast::Receiver<ServerEvent>, StateSnapshot), Box<ServerReply>> {
    ctx.engine.subscribe().await.map_err(|error| {
        tracing::warn!(client_id = %client_id, %error, "engine unavailable during hello");
        Box::new(ServerReply::Error {
            error: RpcError::new(
                ErrorCode::Overloaded,
                "server is shutting down; retry shortly",
            )
            .retryable(),
        })
    })
}

/// Register the authenticated session and log when it supersedes an older one.
fn register_session(
    ctx: &SessionContext,
    client_id: ClientId,
    session_id: SessionId,
    session_cancel: &CancellationToken,
) {
    let previous = ctx
        .sessions
        .register(client_id, session_id, session_cancel.clone());
    if let Some(previous) = previous {
        tracing::info!(
            client_id = %client_id,
            old_session = %previous,
            new_session = %session_id,
            "new session supersedes an existing authenticated session"
        );
    }
}

/// Send `hello_accepted`, open the event stream, and write the initial
/// `Snapshot`. On failure removes the session registration and returns the
/// session exit.
async fn send_hello_and_open_events(
    conn: &quinn::Connection,
    ctx: &SessionContext,
    send: &mut quinn::SendStream,
    client_id: ClientId,
    session_id: SessionId,
    reply_and_snapshot: (ReplyFrame, StateSnapshot),
    protocol_version: u16,
) -> Result<quinn::SendStream, SessionExit> {
    let (hello_reply, snapshot) = reply_and_snapshot;
    let hello_reply = ReplyFrame {
        id: hello_reply.id,
        reply: hello_reply.reply.for_protocol(protocol_version),
    };
    if let Err(error) = write_frame(send, &hello_reply).await {
        tracing::debug!(client_id = %client_id, %error, "could not write hello_accepted");
        ctx.sessions.remove(&client_id, session_id);
        return Err(SessionExit::Disconnected);
    }
    let mut event_send = match open_event_stream(conn).await {
        Ok(stream) => stream,
        Err(error) => {
            tracing::warn!(client_id = %client_id, %error, "could not open event stream");
            ctx.sessions.remove(&client_id, session_id);
            conn.close(CLOSE_PROTOCOL_ERROR.into(), b"event stream failed");
            return Err(SessionExit::StreamError);
        }
    };
    let snapshot_event = ServerEvent::Snapshot { snapshot }.for_protocol(protocol_version);
    if let Err(error) = write_frame(&mut event_send, &snapshot_event).await {
        tracing::warn!(client_id = %client_id, %error, "could not send initial snapshot");
        ctx.sessions.remove(&client_id, session_id);
        conn.close(CLOSE_PROTOCOL_ERROR.into(), b"snapshot failed");
        return Err(SessionExit::StreamError);
    }
    Ok(event_send)
}

/// Register the client in the presence registry and log authentication.
fn publish_presence(
    ctx: &SessionContext,
    conn: &quinn::Connection,
    client: &ClientInfo,
    client_id: ClientId,
    session_id: SessionId,
    session_cancel: &CancellationToken,
    protocol_version: u16,
) {
    ctx.presence.register(ConnectedClient {
        client_id,
        session_id,
        name: client.name.to_string(),
        platform: client_platform_label(client.platform).to_owned(),
        app_version: client.app_version.clone(),
        peer: conn.remote_address().to_string(),
        protocol_version,
        connected_at: TimestampMs::now(),
        last_seen: TimestampMs::now(),
        cancel: session_cancel.clone(),
    });
    tracing::info!(
        client_id = %client_id,
        client_name = %client.name,
        session_id = %session_id,
        "session authenticated"
    );
}

/// Close the connection according to how the authenticated control loop ended.
async fn close_authenticated_session(
    conn: &quinn::Connection,
    forwarder: JoinHandle<SessionExit>,
    client_id: ClientId,
    exit: SessionExit,
) {
    match exit {
        SessionExit::ServerShutdown => {
            // Let the forwarder send ServerShutdown and finish the stream
            // before closing the connection.
            if tokio::time::timeout(SHUTDOWN_FORWARD_GRACE, forwarder)
                .await
                .is_err()
            {
                tracing::debug!(client_id = %client_id, "event forwarder did not finish in time");
            }
            conn.close(CLOSE_SHUTDOWN.into(), b"server shutting down");
        }
        SessionExit::Replaced => {
            if tokio::time::timeout(Duration::from_millis(500), forwarder)
                .await
                .is_err()
            {
                tracing::warn!(%client_id, "event forwarder did not finish after session replacement");
            }
            conn.close(CLOSE_SESSION_REPLACED.into(), b"session replaced");
        }
        SessionExit::Disconnected => {
            forwarder.abort();
            conn.close(CLOSE_NORMAL.into(), b"bye");
        }
        SessionExit::ProtocolError => {
            forwarder.abort();
            conn.close(CLOSE_PROTOCOL_ERROR.into(), b"protocol error");
        }
        other => {
            forwarder.abort();
            conn.close(CLOSE_PROTOCOL_ERROR.into(), b"protocol error");
            tracing::debug!(client_id = %client_id, ?other, "unexpected authenticated exit");
        }
    }
}

/// Authenticate a session: subscribe + snapshot atomically, reply
/// `hello_accepted`, open the event stream, send the snapshot, then run the
/// control loop and event forwarder concurrently.
async fn run_authenticated(
    conn: &quinn::Connection,
    ctx: &Arc<SessionContext>,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
    hello_request_id: streamdeck_protocol::RequestId,
    client: ClientInfo,
    protocol_version: u16,
) -> SessionExit {
    let client_id = client.client_id;
    let session_id = SessionId::new();
    let session_cancel = CancellationToken::new();

    let capabilities = gather_capabilities().await;
    let (events, snapshot) = match subscribe_engine(ctx, client_id).await {
        Ok(pair) => pair,
        Err(reply) => {
            return close_with_reply(
                conn,
                send,
                hello_request_id,
                *reply,
                CLOSE_SHUTDOWN,
                b"server shutting down",
                protocol_version,
            )
            .await;
        }
    };
    register_session(ctx, client_id, session_id, &session_cancel);

    // Read the shared profile state after subscribing to engine events: any
    // profile change after this point is queued on `events`, so the client sees
    // this state first and then the newer `ProfilesChanged` event.
    let hello_reply = ReplyFrame {
        id: hello_request_id,
        reply: ServerReply::HelloAccepted {
            session_id,
            server: ctx.identity.info(),
            catalog: ctx.engine.catalog(),
            profiles: ctx.profiles.state(),
            applications: capabilities.applications,
            system_actions: capabilities.system_actions,
            user_accounts: capabilities.user_accounts,
        },
    };
    let event_send = match send_hello_and_open_events(
        conn,
        ctx,
        send,
        client_id,
        session_id,
        (hello_reply, snapshot),
        protocol_version,
    )
    .await
    {
        Ok(event_send) => event_send,
        Err(exit) => return exit,
    };

    publish_presence(
        ctx,
        conn,
        &client,
        client_id,
        session_id,
        &session_cancel,
        protocol_version,
    );
    let forwarder = tokio::spawn(forward_events(
        conn.clone(),
        event_send,
        events,
        ctx.shutdown.clone(),
        session_cancel.clone(),
        protocol_version,
    ));
    let exit = control_loop(
        ctx,
        send,
        recv,
        client_id,
        &session_cancel,
        protocol_version,
    )
    .await;
    close_authenticated_session(conn, forwarder, client_id, exit).await;
    ctx.presence.remove_if(&client_id, session_id);
    ctx.sessions.remove(&client_id, session_id);
    tracing::info!(client_id = %client_id, session_id = %session_id, ?exit, "session closed");
    exit
}

/// Reply for a `Hello` sent after authentication has already completed.
fn late_hello_reply(first: bool) -> ServerReply {
    let message = if first {
        // Unreachable in normal flow: the handshake consumes the
        // authenticating Hello. Defensive handling only.
        "session is already authenticated"
    } else {
        "Hello was already completed for this session"
    };
    ServerReply::Error {
        error: RpcError::new(ErrorCode::InvalidRequest, message),
    }
}

/// Dispatch one authenticated control request to its handler.
async fn dispatch_request(
    ctx: &Arc<SessionContext>,
    client_id: ClientId,
    request_id: streamdeck_protocol::RequestId,
    first: bool,
    request: ClientRequest,
    protocol_version: u16,
) -> ServerReply {
    match request {
        ClientRequest::Hello { .. } => late_hello_reply(first),
        ClientRequest::Pair { .. } => ServerReply::Error {
            error: RpcError::new(
                ErrorCode::InvalidRequest,
                "session is already authenticated; Pair is only valid before Hello",
            ),
        },
        ClientRequest::Execute { action_id } => {
            match ctx
                .engine
                .execute_for_protocol(client_id, request_id, action_id, protocol_version)
                .await
            {
                Ok(admission) => admission.into_reply(),
                Err(error) => ServerReply::Error { error },
            }
        }
        ClientRequest::SetSwiper { target, value } => {
            if !crate::controls::valid_value(value) {
                ServerReply::Error {
                    error: RpcError::new(
                        ErrorCode::InvalidRequest,
                        "swiper value must be between 0 and 100",
                    ),
                }
            } else {
                match crate::controls::set_control(target, value, ctx.input_worker.as_ref()).await {
                    Ok(()) => ServerReply::SwiperAccepted { target, value },
                    Err(error) => ServerReply::Error {
                        error: RpcError::new(ErrorCode::Internal, error.message()),
                    },
                }
            }
        }
        ClientRequest::ProfileSave { mut profile } => {
            if !supports_key_animations(protocol_version) {
                preserve_key_appearance_for_legacy(
                    std::slice::from_mut(&mut profile),
                    &ctx.profiles.state(),
                );
            }
            let before = ctx.profiles.custom_actions();
            profile_outcome(ctx, ctx.profiles.save(profile), before).await
        }
        ClientRequest::ProfileDelete { profile_id } => {
            let before = ctx.profiles.custom_actions();
            profile_outcome(ctx, ctx.profiles.delete(profile_id), before).await
        }
        ClientRequest::ProfileActivate { profile_id } => {
            let before = ctx.profiles.custom_actions();
            profile_outcome(ctx, ctx.profiles.activate(profile_id), before).await
        }
        ClientRequest::ProfilesImport { mut bundle, mode } => {
            if !supports_repeat_actions(protocol_version) {
                preserve_repeats_for_legacy(&mut bundle.custom_actions, &ctx.profiles.state());
            }
            if !supports_key_animations(protocol_version) {
                preserve_animations_for_legacy(&mut bundle.custom_actions, &ctx.profiles.state());
                preserve_key_appearance_for_legacy(&mut bundle.profiles, &ctx.profiles.state());
            }
            if !supports_none_options(protocol_version) {
                preserve_none_options_for_legacy(&mut bundle.custom_actions, &ctx.profiles.state());
            }
            let before = ctx.profiles.custom_actions();
            profile_outcome(ctx, ctx.profiles.import(&bundle, mode), before).await
        }
        ClientRequest::ProfilesBootstrap {
            mut profiles,
            active_profile_id,
            mut custom_actions,
        } => {
            if !supports_repeat_actions(protocol_version) {
                preserve_repeats_for_legacy(&mut custom_actions, &ctx.profiles.state());
            }
            if !supports_key_animations(protocol_version) {
                preserve_animations_for_legacy(&mut custom_actions, &ctx.profiles.state());
                preserve_key_appearance_for_legacy(&mut profiles, &ctx.profiles.state());
            }
            if !supports_none_options(protocol_version) {
                preserve_none_options_for_legacy(&mut custom_actions, &ctx.profiles.state());
            }
            let before = ctx.profiles.custom_actions();
            profile_outcome(
                ctx,
                ctx.profiles
                    .bootstrap(profiles, active_profile_id, custom_actions),
                before,
            )
            .await
        }
        ClientRequest::CustomActionSave { mut action } => {
            if !supports_repeat_actions(protocol_version) {
                let mut actions = vec![action];
                preserve_repeats_for_legacy(&mut actions, &ctx.profiles.state());
                action = actions.pop().expect("one action");
            }
            if !supports_key_animations(protocol_version) {
                let mut actions = vec![action];
                preserve_animations_for_legacy(&mut actions, &ctx.profiles.state());
                action = actions.pop().expect("one action");
            }
            if !supports_none_options(protocol_version) {
                let mut actions = vec![action];
                preserve_none_options_for_legacy(&mut actions, &ctx.profiles.state());
                action = actions.pop().expect("one action");
            }
            let before = ctx.profiles.custom_actions();
            profile_outcome(ctx, ctx.profiles.save_custom_action(action), before).await
        }
        ClientRequest::CustomActionDelete { action_id } => {
            let before = ctx.profiles.custom_actions();
            profile_outcome(ctx, ctx.profiles.delete_custom_action(&action_id), before).await
        }
        ClientRequest::Ping { nonce } => ServerReply::Pong {
            nonce,
            server_time_ms: TimestampMs::now(),
        },
        // The server display name is owned by the PC's server app (Settings).
        // Keep the request variant for older clients, but reject it with a
        // clear message instead of allowing a remote rename.
        ClientRequest::RenameServer { .. } => ServerReply::Error {
            error: RpcError::new(
                ErrorCode::InvalidRequest,
                "Only the StreamDeck Server app on this PC can rename the server. Open Settings on the PC.",
            ),
        },
    }
}

/// Keep server-owned repeat settings when a v6 client sends a custom-action
/// list that cannot contain the v7 field. Matching IDs inherit their existing
/// interval; actions new to the server remain non-repeating.
fn preserve_repeats_for_legacy(actions: &mut [CustomAction], state: &ProfilesState) {
    for action in actions {
        action.repeat_after_ms = state
            .custom_actions
            .iter()
            .find(|existing| existing.id == action.id)
            .and_then(|existing| existing.repeat_after_ms);
    }
}

/// Keep server-owned animation presets when a pre-v8 client sends a
/// custom-action list that cannot represent the v8 field.
fn preserve_animations_for_legacy(actions: &mut [CustomAction], state: &ProfilesState) {
    for action in actions {
        action.animation = state
            .custom_actions
            .iter()
            .find(|existing| existing.id == action.id)
            .map(|existing| existing.animation)
            .unwrap_or_default();
    }
}

/// Preserve explicit `none` feedback/animation choices when an older client
/// sees their downgraded defaults and saves the action back.
fn preserve_none_options_for_legacy(actions: &mut [CustomAction], state: &ProfilesState) {
    for action in actions {
        let Some(existing) = state
            .custom_actions
            .iter()
            .find(|existing| existing.id == action.id)
        else {
            continue;
        };
        if existing.feedback == FeedbackMode::None && action.feedback == FeedbackMode::Momentary {
            action.feedback = FeedbackMode::None;
        }
        if existing.animation == KeyAnimation::None && action.animation == KeyAnimation::Classic {
            action.animation = KeyAnimation::None;
        }
    }
}

/// Keep server-owned per-key look overrides when a pre-v8 client replaces
/// profiles without being able to represent the appearance field.
fn preserve_key_appearance_for_legacy(profiles: &mut [Profile], state: &ProfilesState) {
    for profile in profiles {
        let Some(existing) = state
            .profiles
            .iter()
            .find(|existing| existing.id == profile.id)
        else {
            continue;
        };
        for key in &mut profile.keys {
            if let Some(existing_key) = existing
                .keys
                .iter()
                .find(|candidate| candidate.slot == key.slot)
            {
                key.appearance = existing_key.appearance.clone();
            }
        }
    }
}

/// Control loop for an authenticated session.
async fn control_loop(
    ctx: &Arc<SessionContext>,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
    client_id: ClientId,
    session_cancel: &CancellationToken,
    protocol_version: u16,
) -> SessionExit {
    let mut first = true;
    loop {
        let frame = tokio::select! {
            biased;
            () = ctx.shutdown.cancelled() => return SessionExit::ServerShutdown,
            () = session_cancel.cancelled() => return SessionExit::Replaced,
            frame = read_frame::<RequestFrame>(recv) => frame,
        };
        let frame = match frame {
            Ok(Some(frame)) => frame,
            Ok(None) => return SessionExit::Disconnected,
            Err(error) => {
                tracing::debug!(client_id = %client_id, %error, "control stream read failed");
                return SessionExit::ProtocolError;
            }
        };
        let request_id = frame.id;
        ctx.presence.touch(&client_id);
        let reply = dispatch_request(
            ctx,
            client_id,
            request_id,
            first,
            frame.request,
            protocol_version,
        )
        .await;
        first = false;
        if write_reply(send, request_id, reply, protocol_version)
            .await
            .is_err()
        {
            return SessionExit::Disconnected;
        }
    }
}

/// Build the reply for one shared-deck operation. When the state changed, the
/// new custom actions are compiled/installed (emitting `CatalogChanged`) and the
/// new shared state is broadcast to every authenticated session.
async fn profile_outcome(
    ctx: &Arc<SessionContext>,
    result: Result<ProfileChange, ProfileOpError>,
    before_custom_actions: Vec<CustomAction>,
) -> ServerReply {
    match result {
        Ok(change) => {
            if change.changed {
                let actions_changed = change.state.custom_actions != before_custom_actions;
                if actions_changed && let Err(message) = ctx.deck.install(&change.state).await {
                    tracing::error!(%message, "could not install app-authored actions");
                    ctx.engine.publish_event(ServerEvent::ProfilesChanged {
                        state: change.state.clone(),
                    });
                    return ServerReply::Error {
                        error: RpcError::new(
                            ErrorCode::Internal,
                            "custom actions were saved but could not be activated; restart the server",
                        ),
                    };
                }
                ctx.engine.publish_event(ServerEvent::ProfilesChanged {
                    state: change.state.clone(),
                });
            }
            ServerReply::ProfilesAccepted {
                state: change.state,
                added: change.added,
                replaced: change.replaced,
            }
        }
        Err(ProfileOpError::Invalid(message)) => ServerReply::Error {
            error: RpcError::new(ErrorCode::InvalidRequest, message),
        },
        Err(ProfileOpError::Persist(error)) => {
            tracing::error!(%error, "could not persist shared profiles");
            ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::Internal,
                    "the PC could not save shared profiles; check the server logs",
                ),
            }
        }
    }
}

/// Forward engine events to the session's event stream.
async fn forward_events(
    conn: quinn::Connection,
    mut event_send: quinn::SendStream,
    mut events: broadcast::Receiver<ServerEvent>,
    shutdown: CancellationToken,
    session_cancel: CancellationToken,
    protocol_version: u16,
) -> SessionExit {
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => {
                let shutdown_event = ServerEvent::ServerShutdown {
                    reason: ShutdownReason::ShuttingDown,
                    retry_after_ms: None,
                }
                .for_protocol(protocol_version);
                if let Err(error) = write_frame(&mut event_send, &shutdown_event).await
                {
                    tracing::warn!(%error, "could not send server-shutdown event");
                }
                let _ = event_send.finish();
                // Give the stream data a moment to be transmitted before the
                // control loop closes the connection.
                tokio::time::sleep(CLOSE_GRACE + Duration::from_millis(70)).await;
                return SessionExit::ServerShutdown;
            }
            () = session_cancel.cancelled() => {
                let _ = event_send.finish();
                return SessionExit::Replaced;
            }
            event = events.recv() => match event {
                Ok(event) => {
                    let event = event.for_protocol(protocol_version);
                    if write_frame(&mut event_send, &event).await.is_err() {
                        session_cancel.cancel();
                        return SessionExit::Disconnected;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(
                        skipped,
                        "session event receiver lagged; closing connection so the client re-syncs from a snapshot"
                    );
                    let _ = event_send.finish();
                    conn.close(CLOSE_PROTOCOL_ERROR.into(), b"event stream lagged");
                    session_cancel.cancel();
                    return SessionExit::EventLag;
                }
                Err(broadcast::error::RecvError::Closed) => {
                    let _ = event_send.finish();
                    return SessionExit::Disconnected;
                }
            },
        }
    }
}

async fn write_reply(
    send: &mut quinn::SendStream,
    request_id: streamdeck_protocol::RequestId,
    reply: ServerReply,
    protocol_version: u16,
) -> Result<(), TransportError> {
    write_frame(
        send,
        &ReplyFrame {
            id: request_id,
            reply: reply.for_protocol(protocol_version),
        },
    )
    .await
}

/// Write one error reply, finish the control stream, pause briefly so the frame
/// is transmitted, then close the connection with `code`.
async fn close_with_reply(
    conn: &quinn::Connection,
    send: &mut quinn::SendStream,
    request_id: streamdeck_protocol::RequestId,
    reply: ServerReply,
    code: u32,
    reason: &'static [u8],
    protocol_version: u16,
) -> SessionExit {
    if let Err(error) = write_reply(send, request_id, reply, protocol_version).await {
        tracing::warn!(%error, "could not send error reply before closing connection");
    }
    if let Err(error) = send.finish() {
        tracing::debug!(%error, "could not finish control stream before closing connection");
    }
    tokio::time::sleep(CLOSE_GRACE).await;
    conn.close(code.into(), reason);
    SessionExit::ProtocolError
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::PathBuf;

    use streamdeck_protocol::DisplayName;

    use super::*;
    use crate::access::{DeviceApproval, ExpectedPlatform};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("streamdeck-session-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn test_client() -> ClientInfo {
        ClientInfo {
            client_id: ClientId::new(),
            name: DisplayName::new("Test Phone").expect("client name"),
            platform: ClientPlatform::Android,
            app_version: "0.4.5".to_owned(),
        }
    }

    async fn fresh_legacy() -> (PairingManager, PairingPin) {
        let manager = PairingManager::new(PairingMode::Pin, Duration::from_secs(60), 3);
        let announcement = manager.current_pin(Instant::now()).await.expect("pin");
        let pin = PairingPin::new(announcement.pin).expect("valid pin");
        (manager, pin)
    }

    #[test]
    fn backend_unavailable_messages_are_stable() {
        assert_eq!(
            CONSOLE_APPROVAL_UNAVAILABLE,
            "console approval is unavailable; run the server interactively or set pairing_approval = \"auto\" on the PC"
        );
        assert_eq!(
            DEVICE_APPROVAL_UNAVAILABLE,
            "pairing approval is unavailable on the PC; open the StreamDeck Server app and approve requests interactively, or set this device PIN to auto-approve"
        );
    }

    #[tokio::test]
    async fn approval_rejections_abort_claim_count_failures_and_map_replies() {
        let cases = [
            (
                ApprovalOutcome::Busy,
                0_u32,
                ErrorCode::RateLimited,
                true,
                "another pairing request is already awaiting approval",
            ),
            (
                ApprovalOutcome::Denied,
                1,
                ErrorCode::PairingFailed,
                false,
                "pairing request was denied on the PC",
            ),
            (
                ApprovalOutcome::TimedOut,
                1,
                ErrorCode::PairingFailed,
                false,
                "pairing approval timed out on the PC; try again",
            ),
            (
                ApprovalOutcome::Unavailable,
                1,
                ErrorCode::PairingFailed,
                false,
                "custom unavailable guidance",
            ),
        ];
        for (outcome, expected_bump, expected_code, expected_retryable, expected_message) in cases {
            let (manager, pin) = fresh_legacy().await;
            manager
                .begin_pairing(&pin, Instant::now())
                .await
                .expect("first claim");
            let mut failures = 0_u32;
            let reply = resolve_approval(
                PairingBackend::Legacy(&manager),
                outcome,
                &mut failures,
                "custom unavailable guidance",
            )
            .await
            .expect_err("rejected outcome returns a reply");
            let ServerReply::Error { error } = *reply else {
                panic!("expected error reply for {outcome:?}");
            };
            assert_eq!(error.code, expected_code, "{outcome:?}");
            assert_eq!(error.retryable, expected_retryable, "{outcome:?}");
            assert_eq!(error.message, expected_message, "{outcome:?}");
            assert_eq!(failures, expected_bump, "{outcome:?}");
            manager
                .begin_pairing(&pin, Instant::now())
                .await
                .expect("claim released after abort");
        }
    }

    #[tokio::test]
    async fn approved_outcome_keeps_claim_and_does_not_count_failure() {
        let (manager, pin) = fresh_legacy().await;
        manager
            .begin_pairing(&pin, Instant::now())
            .await
            .expect("claim");
        let mut failures = 0_u32;
        let result = resolve_approval(
            PairingBackend::Legacy(&manager),
            ApprovalOutcome::Approved,
            &mut failures,
            "unused",
        )
        .await;
        assert!(result.is_ok());
        assert_eq!(failures, 0);
        assert!(matches!(
            manager.begin_pairing(&pin, Instant::now()).await,
            Err(PinFailure::Busy)
        ));
    }

    #[tokio::test]
    async fn device_backend_rejections_abort_pending_claim() {
        let dir = temp_dir("device-abort");
        let store =
            DeviceAccessStore::load(dir.join("device_access.json"), 5, Duration::from_secs(30))
                .expect("store");
        let pin = PairingPin::new("246810").expect("pin");
        store
            .add(
                "My phone",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &pin,
            )
            .expect("entry");
        store
            .begin_pairing(&pin, ClientPlatform::Android, 1)
            .expect("claim");
        let mut failures = 0_u32;
        let reply = resolve_approval(
            PairingBackend::Device(&store),
            ApprovalOutcome::TimedOut,
            &mut failures,
            DEVICE_APPROVAL_UNAVAILABLE,
        )
        .await
        .expect_err("rejected");
        let ServerReply::Error { error } = *reply else {
            panic!("expected error reply");
        };
        assert_eq!(error.code, ErrorCode::PairingFailed);
        assert_eq!(failures, 1);
        store
            .begin_pairing(&pin, ClientPlatform::Android, 2)
            .expect("claim released after abort");
        let mut failures = 0_u32;
        let reply = resolve_approval(
            PairingBackend::Device(&store),
            ApprovalOutcome::Unavailable,
            &mut failures,
            DEVICE_APPROVAL_UNAVAILABLE,
        )
        .await
        .expect_err("rejected");
        let ServerReply::Error { error } = *reply else {
            panic!("expected error reply");
        };
        assert_eq!(error.message, DEVICE_APPROVAL_UNAVAILABLE);
        assert_eq!(failures, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn token_failure_aborts_claim_and_returns_internal_error() {
        let dir = temp_dir("token-fail");
        let paired = PairedClients::load(dir.join("paired_clients.json")).expect("paired store");
        let (manager, pin) = fresh_legacy().await;
        manager
            .begin_pairing(&pin, Instant::now())
            .await
            .expect("claim");
        let client = test_client();
        let result = issue_token_and_pair(
            &paired,
            PairingBackend::Legacy(&manager),
            &client,
            || -> Result<ClientToken, String> { Err("entropy unavailable".to_owned()) },
        )
        .await;
        let Err(reply) = result else {
            panic!("expected error reply");
        };
        let ServerReply::Error { error } = *reply else {
            panic!("expected error reply");
        };
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(
            error.message,
            "the PC could not generate a pairing token; try again"
        );
        assert_eq!(paired.len(), 0);
        manager
            .begin_pairing(&pin, Instant::now())
            .await
            .expect("claim released after token failure");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn persistence_failure_aborts_claim_and_returns_internal_error() {
        let dir = temp_dir("persist-fail");
        let paired_path = dir.join("paired_clients.json");
        let paired = PairedClients::load(paired_path.clone()).expect("paired store");
        // Block the destination path with a directory so the atomic rename fails.
        std::fs::create_dir(&paired_path).expect("blocking directory");
        let (manager, pin) = fresh_legacy().await;
        manager
            .begin_pairing(&pin, Instant::now())
            .await
            .expect("claim");
        let client = test_client();
        let result = issue_token_and_pair(
            &paired,
            PairingBackend::Legacy(&manager),
            &client,
            generate_token,
        )
        .await;
        let Err(reply) = result else {
            panic!("expected error reply");
        };
        let ServerReply::Error { error } = *reply else {
            panic!("expected error reply");
        };
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(
            error.message,
            "the PC could not save the pairing; check the server logs"
        );
        assert_eq!(paired.len(), 0);
        manager
            .begin_pairing(&pin, Instant::now())
            .await
            .expect("claim released after persistence failure");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_custom_action_save_preserves_server_owned_repeat_interval_and_animation() {
        use streamdeck_protocol::{
            ActionId, ConcurrencyPolicy, CustomActionStep, FeedbackMode, IconName, KeyAnimation,
            WaitStyle,
        };

        let mut action = CustomAction {
            id: ActionId::new("custom.repeat").unwrap(),
            name: DisplayName::new("Repeat script").unwrap(),
            description: None,
            icon: IconName::Terminal,
            color: None,
            feedback: FeedbackMode::Momentary,
            animation: KeyAnimation::Classic,
            initial_active: false,
            concurrency: ConcurrencyPolicy::Drop,
            repeat_after_ms: None,
            steps: vec![CustomActionStep::Wait {
                ms: 1,
                style: WaitStyle::Number,
            }],
        };
        let state = ProfilesState {
            revision: 1,
            active_profile_id: None,
            profiles: Vec::new(),
            custom_actions: vec![CustomAction {
                repeat_after_ms: Some(15_000),
                animation: KeyAnimation::Bounce,
                ..action.clone()
            }],
        };
        preserve_repeats_for_legacy(std::slice::from_mut(&mut action), &state);
        preserve_animations_for_legacy(std::slice::from_mut(&mut action), &state);
        assert_eq!(action.repeat_after_ms, Some(15_000));
        assert_eq!(action.animation, KeyAnimation::Bounce);

        let none_state = ProfilesState {
            custom_actions: vec![CustomAction {
                feedback: FeedbackMode::None,
                animation: KeyAnimation::None,
                ..action.clone()
            }],
            ..state
        };
        let mut legacy_view = CustomAction {
            feedback: FeedbackMode::Momentary,
            animation: KeyAnimation::Classic,
            ..action.clone()
        };
        preserve_none_options_for_legacy(std::slice::from_mut(&mut legacy_view), &none_state);
        assert_eq!(legacy_view.feedback, FeedbackMode::None);
        assert_eq!(legacy_view.animation, KeyAnimation::None);

        let mut changed = CustomAction {
            feedback: FeedbackMode::Toggle,
            animation: KeyAnimation::Flip,
            ..action
        };
        preserve_none_options_for_legacy(std::slice::from_mut(&mut changed), &none_state);
        assert_eq!(changed.feedback, FeedbackMode::Toggle);
        assert_eq!(changed.animation, KeyAnimation::Flip);
    }
}
