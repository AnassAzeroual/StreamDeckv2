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
    ClientId, ClientInfo, ClientPlatform, ClientRequest, CustomAction, ErrorCode, PROTOCOL_VERSION,
    PairingMode, PairingPin, ReplyFrame, RequestFrame, RpcError, ServerEvent, ServerReply,
    SessionId, ShutdownReason, TimestampMs,
};
use streamdeck_transport::{
    TransportError, accept_control_stream, open_event_stream, quinn, read_frame, write_frame,
};
use tokio::sync::broadcast;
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

    let exit = run_handshake(&conn, &ctx, &mut send, &mut recv).await;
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
async fn run_handshake(
    conn: &quinn::Connection,
    ctx: &Arc<SessionContext>,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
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
                if protocol_version != PROTOCOL_VERSION {
                    tracing::warn!(
                        peer_version = protocol_version,
                        "client protocol version is not supported"
                    );
                    let reply = ServerReply::Error {
                        error: RpcError::new(
                            ErrorCode::UnsupportedProtocol,
                            format!(
                                "this server supports protocol version {PROTOCOL_VERSION}; \
                                 update the client"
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
                    return run_authenticated(conn, ctx, send, recv, request_id, client).await;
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
                if write_reply(send, request_id, reply).await.is_err() {
                    return SessionExit::Disconnected;
                }
            }
            ClientRequest::Pair { client, pin } => {
                let reply = handle_pair(ctx, &client, &pin, &mut pair_failures).await;
                if write_reply(send, request_id, reply).await.is_err() {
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
            | ClientRequest::CustomActionDelete { .. } => {
                let reply = ServerReply::Error {
                    error: RpcError::new(
                        ErrorCode::Unauthorized,
                        "not authenticated; send Hello and pair first",
                    ),
                };
                if write_reply(send, request_id, reply).await.is_err() {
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
    match approval {
        ApprovalOutcome::Approved => {}
        ApprovalOutcome::Busy => {
            ctx.pairing.abort_pairing().await;
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::RateLimited,
                    "another pairing request is already awaiting approval",
                )
                .retryable(),
            };
        }
        ApprovalOutcome::Denied => {
            ctx.pairing.abort_pairing().await;
            *pair_failures = pair_failures.saturating_add(1);
            tracing::info!(
                client_id = %client.client_id,
                "pairing request denied by the console operator"
            );
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "pairing request was denied on the PC",
                ),
            };
        }
        ApprovalOutcome::TimedOut => {
            ctx.pairing.abort_pairing().await;
            *pair_failures = pair_failures.saturating_add(1);
            tracing::info!(
                client_id = %client.client_id,
                "pairing approval timed out"
            );
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "pairing approval timed out on the PC; try again",
                ),
            };
        }
        ApprovalOutcome::Unavailable => {
            ctx.pairing.abort_pairing().await;
            *pair_failures = pair_failures.saturating_add(1);
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "console approval is unavailable; run the server interactively or set \
                     pairing_approval = \"auto\" on the PC",
                ),
            };
        }
    }

    let token = match generate_token() {
        Ok(token) => token,
        Err(error) => {
            ctx.pairing.abort_pairing().await;
            tracing::error!(%error, "token generation failed");
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::Internal,
                    "the PC could not generate a pairing token; try again",
                ),
            };
        }
    };
    let client_id = client.client_id;
    if let Err(error) = ctx
        .paired
        .add_or_replace(client_id, client.name.clone(), &token)
    {
        ctx.pairing.abort_pairing().await;
        tracing::error!(%error, "could not persist pairing");
        return ServerReply::Error {
            error: RpcError::new(
                ErrorCode::Internal,
                "the PC could not save the pairing; check the server logs",
            ),
        };
    }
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
    match outcome {
        ApprovalOutcome::Approved => {}
        ApprovalOutcome::Busy => {
            ctx.access.abort_pairing();
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::RateLimited,
                    "another pairing request is already awaiting approval",
                )
                .retryable(),
            };
        }
        ApprovalOutcome::Denied => {
            ctx.access.abort_pairing();
            *pair_failures = pair_failures.saturating_add(1);
            tracing::info!(
                client_id = %client.client_id,
                access_label = %claim.label,
                "device pairing request denied on the PC"
            );
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "pairing request was denied on the PC",
                ),
            };
        }
        ApprovalOutcome::TimedOut => {
            ctx.access.abort_pairing();
            *pair_failures = pair_failures.saturating_add(1);
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "pairing approval timed out on the PC; try again",
                ),
            };
        }
        ApprovalOutcome::Unavailable => {
            ctx.access.abort_pairing();
            *pair_failures = pair_failures.saturating_add(1);
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::PairingFailed,
                    "pairing approval is unavailable on the PC; open the StreamDeck Server app and \
                     approve requests interactively, or set this device PIN to auto-approve",
                ),
            };
        }
    }

    let token = match generate_token() {
        Ok(token) => token,
        Err(error) => {
            ctx.access.abort_pairing();
            tracing::error!(%error, "token generation failed");
            return ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::Internal,
                    "the PC could not generate a pairing token; try again",
                ),
            };
        }
    };
    let client_id = client.client_id;
    if let Err(error) = ctx
        .paired
        .add_or_replace(client_id, client.name.clone(), &token)
    {
        ctx.access.abort_pairing();
        tracing::error!(%error, "could not persist pairing");
        return ServerReply::Error {
            error: RpcError::new(
                ErrorCode::Internal,
                "the PC could not save the pairing; check the server logs",
            ),
        };
    }
    if let Err(error) = ctx.access.complete_pairing(
        claim.entry_id,
        client_id,
        client.name.as_str(),
        client_platform_label(client.platform),
        &client.app_version,
    ) {
        // Do not leave a token issued if the access link could not be saved.
        let _ = ctx.paired.remove(&client_id);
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
) -> SessionExit {
    let client_id = client.client_id;
    let session_id = SessionId::new();
    let session_cancel = CancellationToken::new();

    // Enumerate applications before superseding an existing session: if the
    // OS scan is slow (or a cold PowerShell startup), the old session stays
    // connected until the new one is actually ready to receive HelloAccepted.
    let applications = crate::apps::installed_applications_async().await;
    let system_actions = crate::system_actions::system_actions();
    let user_accounts = tokio::task::spawn_blocking(crate::sessions::user_accounts)
        .await
        .unwrap_or_default();

    // Subscribe and take the snapshot in one engine step so the snapshot
    // precedes every event delivered on `events` and includes every mutation
    // before it.
    let (events, snapshot) = match ctx.engine.subscribe().await {
        Ok(pair) => pair,
        Err(error) => {
            tracing::warn!(client_id = %client_id, %error, "engine unavailable during hello");
            let reply = ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::Overloaded,
                    "server is shutting down; retry shortly",
                )
                .retryable(),
            };
            return close_with_reply(
                conn,
                send,
                hello_request_id,
                reply,
                CLOSE_SHUTDOWN,
                b"server shutting down",
            )
            .await;
        }
    };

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

    // Read the shared profile state after subscribing to engine events: any
    // profile change after this point is queued on `events`, so the client sees
    // this state first and then the newer `ProfilesChanged` event.
    let profile_state = ctx.profiles.state();
    let hello_reply = ReplyFrame {
        id: hello_request_id,
        reply: ServerReply::HelloAccepted {
            session_id,
            server: ctx.identity.info(),
            catalog: ctx.engine.catalog(),
            profiles: profile_state,
            applications,
            system_actions,
            user_accounts,
        },
    };
    if let Err(error) = write_frame(send, &hello_reply).await {
        tracing::debug!(client_id = %client_id, %error, "could not write hello_accepted");
        ctx.sessions.remove(&client_id, session_id);
        return SessionExit::Disconnected;
    }

    let mut event_send = match open_event_stream(conn).await {
        Ok(stream) => stream,
        Err(error) => {
            tracing::warn!(client_id = %client_id, %error, "could not open event stream");
            ctx.sessions.remove(&client_id, session_id);
            conn.close(CLOSE_PROTOCOL_ERROR.into(), b"event stream failed");
            return SessionExit::StreamError;
        }
    };
    if let Err(error) = write_frame(&mut event_send, &ServerEvent::Snapshot { snapshot }).await {
        tracing::warn!(client_id = %client_id, %error, "could not send initial snapshot");
        ctx.sessions.remove(&client_id, session_id);
        conn.close(CLOSE_PROTOCOL_ERROR.into(), b"snapshot failed");
        return SessionExit::StreamError;
    }

    ctx.presence.register(ConnectedClient {
        client_id,
        session_id,
        name: client.name.to_string(),
        platform: client_platform_label(client.platform).to_owned(),
        app_version: client.app_version.clone(),
        peer: conn.remote_address().to_string(),
        protocol_version: PROTOCOL_VERSION,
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

    let forwarder = tokio::spawn(forward_events(
        conn.clone(),
        event_send,
        events,
        ctx.shutdown.clone(),
        session_cancel.clone(),
    ));

    let exit = control_loop(ctx, send, recv, client_id, &session_cancel).await;

    match exit {
        SessionExit::ServerShutdown => {
            // Let the forwarder send ServerShutdown and finish the stream before
            // closing the connection.
            if tokio::time::timeout(SHUTDOWN_FORWARD_GRACE, forwarder)
                .await
                .is_err()
            {
                tracing::debug!(client_id = %client_id, "event forwarder did not finish in time");
                conn.close(CLOSE_SHUTDOWN.into(), b"server shutting down");
            } else {
                conn.close(CLOSE_SHUTDOWN.into(), b"server shutting down");
            }
        }
        SessionExit::Replaced => {
            let _ = tokio::time::timeout(Duration::from_millis(500), forwarder).await;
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
    ctx.presence.remove_if(&client_id, session_id);
    ctx.sessions.remove(&client_id, session_id);
    tracing::info!(client_id = %client_id, session_id = %session_id, ?exit, "session closed");
    exit
}

/// Control loop for an authenticated session.
async fn control_loop(
    ctx: &Arc<SessionContext>,
    send: &mut quinn::SendStream,
    recv: &mut quinn::RecvStream,
    client_id: ClientId,
    session_cancel: &CancellationToken,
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
        let reply = match frame.request {
            ClientRequest::Hello { .. } => {
                if first {
                    // Unreachable in normal flow: the handshake consumes the
                    // authenticating Hello. Defensive handling only.
                    ServerReply::Error {
                        error: RpcError::new(
                            ErrorCode::InvalidRequest,
                            "session is already authenticated",
                        ),
                    }
                } else {
                    ServerReply::Error {
                        error: RpcError::new(
                            ErrorCode::InvalidRequest,
                            "Hello was already completed for this session",
                        ),
                    }
                }
            }
            ClientRequest::Pair { .. } => ServerReply::Error {
                error: RpcError::new(
                    ErrorCode::InvalidRequest,
                    "session is already authenticated; Pair is only valid before Hello",
                ),
            },
            ClientRequest::Execute { action_id } => {
                match ctx.engine.execute(client_id, request_id, action_id).await {
                    Ok(admission) => admission.into_reply(),
                    Err(error) => ServerReply::Error { error },
                }
            }
            ClientRequest::ProfileSave { profile } => {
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
            ClientRequest::ProfilesImport { bundle, mode } => {
                let before = ctx.profiles.custom_actions();
                profile_outcome(ctx, ctx.profiles.import(bundle, mode), before).await
            }
            ClientRequest::ProfilesBootstrap {
                profiles,
                active_profile_id,
                custom_actions,
            } => {
                let before = ctx.profiles.custom_actions();
                profile_outcome(
                    ctx,
                    ctx.profiles
                        .bootstrap(profiles, active_profile_id, custom_actions),
                    before,
                )
                .await
            }
            ClientRequest::CustomActionSave { action } => {
                let before = ctx.profiles.custom_actions();
                profile_outcome(ctx, ctx.profiles.save_custom_action(action), before).await
            }
            ClientRequest::CustomActionDelete { action_id } => {
                let before = ctx.profiles.custom_actions();
                profile_outcome(ctx, ctx.profiles.delete_custom_action(action_id), before).await
            }
            ClientRequest::Ping { nonce } => ServerReply::Pong {
                nonce,
                server_time_ms: TimestampMs::now(),
            },
            ClientRequest::RenameServer { name } => {
                let before = ctx.identity.info().name;
                match ctx.identity.rename_async(name).await {
                    Ok(server) => {
                        if before != server.name {
                            ctx.engine.publish_event(ServerEvent::ServerRenamed {
                                server: server.clone(),
                            });
                            tracing::info!(
                                client_id = %client_id,
                                name = %server.name,
                                "PC renamed by client"
                            );
                        }
                        ServerReply::ServerRenamed { server }
                    }
                    Err(message) => ServerReply::Error {
                        error: RpcError::new(ErrorCode::Internal, message),
                    },
                }
            }
        };
        first = false;
        if write_reply(send, request_id, reply).await.is_err() {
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
) -> SessionExit {
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => {
                let _ = write_frame(
                    &mut event_send,
                    &ServerEvent::ServerShutdown {
                        reason: ShutdownReason::ShuttingDown,
                        retry_after_ms: None,
                    },
                )
                .await;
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
) -> Result<(), TransportError> {
    write_frame(
        send,
        &ReplyFrame {
            id: request_id,
            reply,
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
) -> SessionExit {
    let _ = write_reply(send, request_id, reply).await;
    let _ = send.finish();
    tokio::time::sleep(CLOSE_GRACE).await;
    conn.close(code.into(), reason);
    SessionExit::ProtocolError
}
