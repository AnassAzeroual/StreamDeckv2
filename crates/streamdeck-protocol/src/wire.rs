//! Application protocol messages, framing, and error taxonomy.
//!
//! ## Connection model
//!
//! Every authenticated connection has two QUIC streams:
//!
//! * a **control stream** (client-initiated bidirectional): length-prefixed
//!   [`RequestFrame`] / [`ReplyFrame`] JSON messages, correlated by [`RequestId`];
//! * an **event stream** (server-initiated unidirectional): a snapshot first,
//!   then state changes and execution feedback.
//!
//! The stream is reliable and ordered, so no application-level ACK/retransmit
//! layer is needed. [`RequestId`] doubles as the idempotency key for
//! [`ClientRequest::Execute`]: retrying the same request after a reconnect must
//! not run an action twice. The server keeps a bounded dedupe cache keyed by
//! `RequestId`.
//!
//! ## Framing
//!
//! Each message is `u32` big-endian payload length (at most [`MAX_FRAME_BYTES`])
//! followed by UTF-8 JSON. JSON keeps the protocol inspectable with standard
//! tools and avoids codegen; gameplay/state messages are tiny (<1 KiB) while
//! shared profile sync carries the profile bundle (bounded by [`MAX_FRAME_BYTES`]
//! and the 2 MiB profile-bundle cap). Unknown fields are ignored for additive
//! forward compatibility; enum tags are
//! stable. Breaking changes bump [`PROTOCOL_VERSION`] and the profile
//! `schema_version` independently.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    action::{
        ActionCatalog, ActionState, ExecutionOutcome, FeedbackMode, InstalledApplication,
        MAX_ACTIONS_IN_CATALOG, StateSnapshot, SystemActionDescriptor,
    },
    deck::{CustomAction, KeyAnimation, ScriptLanguage},
    discovery::{ClientPlatform, PairingMode, ServerPlatform},
    ids::{
        ActionId, ClientId, ClientToken, PairingPin, ProfileId, RequestId, RunId, ServerId,
        SessionId,
    },
    profile::{KeyRole, Profile, ProfileBundle, SwiperTarget},
    text::{DisplayName, StateRevision, TimestampMs},
};

/// Application protocol version negotiated in the Hello exchange and advertised
/// as the `pv` mDNS TXT value.
///
/// Version 2 added server-authoritative shared profiles: initial state in
/// `HelloAccepted`, live `ProfilesChanged` events, and profile RPCs.
/// Version 3 added app-authored custom actions and inline scripts in the shared
/// deck state and portable bundles, `CustomActionSave`/`CustomActionDelete`,
/// and live `CatalogChanged` events. Version 4 added transient action wait
/// countdowns (`StateSnapshot.countdowns`, `ServerEvent::ActionCountdown`).
/// Version 5 adds folder actions (`CustomActionStep::Folder`) that open a
/// folder page profile with a client-provided Back button. Version 6 adds
/// live PC renaming: `ClientRequest::RenameServer`, `ServerReply::ServerRenamed`,
/// and broadcast `ServerEvent::ServerRenamed`. Version 7 adds repeating
/// actions (`CustomAction.repeat_after_ms`) and the `stopped` execute
/// disposition used when pressing an active repeat action to stop it.
/// Version 8 adds per-action key animation presets (`CustomAction.animation`).
/// Version 9 adds explicit `none` values for feedback and key animation.
/// Version 10 adds per-key placement/role metadata and custom row/column
/// sizing (`Profile.layout_options`), plus interactive swipers
/// (`ClientRequest::SetSwiper` / `ServerReply::SwiperAccepted`).
///
/// [`SUPPORTED_PROTOCOL_VERSIONS`] is the rolling compatibility window (at most
/// three versions): this build accepts v10, v9 and v8. Older nodes receive a
/// version-specific view rather than
/// unknown fields or enum variants.
pub const PROTOCOL_VERSION: u16 = 10;

/// Wire protocol versions this build can speak.
///
/// The window is rolling and capped at three versions: when a new current
/// version is introduced, the oldest one is dropped. This build speaks v8, v9
/// and v10.
pub const SUPPORTED_PROTOCOL_VERSIONS: [u16; 3] = [8, 9, 10];

/// ALPN identifier for the QUIC/TLS handshake.
///
/// The ALPN is versioned so a future incompatible protocol cannot even complete
/// the TLS handshake against an older server. The in-band `protocol_version` in
/// [`ClientRequest::Hello`] is a second check for fast fail with a structured
/// [`ErrorCode::UnsupportedProtocol`]. mDNS `pv` lets the UI hide incompatible
/// servers before connecting.
pub const ALPN: &[u8] = b"streamdeck/10";

/// ALPN for the previous protocol version (v9).
pub const ALPN_V9: &[u8] = b"streamdeck/9";

/// ALPN for the previous protocol version (v8).
pub const ALPN_V8: &[u8] = b"streamdeck/8";

/// ALPN for the previous protocol version (v7).
pub const ALPN_V7: &[u8] = b"streamdeck/7";

/// ALPN for the previous protocol version.
pub const ALPN_V6: &[u8] = b"streamdeck/6";

/// ALPN identifiers offered/accepted by this build, current version first.
pub const SUPPORTED_ALPNS: [&[u8]; 3] = [ALPN, ALPN_V9, ALPN_V8];

/// Whether this build can speak `version`.
#[must_use]
pub fn is_supported_protocol_version(version: u16) -> bool {
    SUPPORTED_PROTOCOL_VERSIONS.contains(&version)
}

/// ALPN identifier for `version`, or `None` when it is not supported.
#[must_use]
pub const fn alpn_for_protocol_version(version: u16) -> Option<&'static [u8]> {
    match version {
        8 => Some(ALPN_V8),
        9 => Some(ALPN_V9),
        10 => Some(ALPN),
        _ => None,
    }
}

/// Protocol version represented by a negotiated ALPN, or `None` for unknown.
#[must_use]
pub fn protocol_version_for_alpn(alpn: &[u8]) -> Option<u16> {
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|version| alpn_for_protocol_version(*version) == Some(alpn))
}

/// Human-readable list of the supported protocol versions, e.g. `6, 7`.
#[must_use]
pub fn supported_protocol_versions_label() -> String {
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether a protocol version can represent repeating actions and their
/// stop-on-second-press disposition (introduced in v7).
#[must_use]
pub const fn supports_repeat_actions(protocol_version: u16) -> bool {
    protocol_version >= 7
}

/// Whether a protocol version can represent per-action key animation presets
/// and their custom-action field (introduced in v8).
#[must_use]
pub const fn supports_key_animations(protocol_version: u16) -> bool {
    protocol_version >= 8
}

/// Whether a protocol version can represent explicit `none` feedback and
/// animation values (introduced in v9).
#[must_use]
pub const fn supports_none_options(protocol_version: u16) -> bool {
    protocol_version >= 9
}

/// Whether a protocol version can represent custom key placement/role metadata
/// and per-row/column layout sizing (introduced in v10).
#[must_use]
pub const fn supports_layout_geometry(protocol_version: u16) -> bool {
    protocol_version >= 10
}

/// Hard upper bound for one framed message (payload bytes, excluding prefix).
///
/// Ordinary control messages are well under 1 KiB. Profile sync carries a full
/// profile bundle, so the bound accommodates a maximum-size (2 MiB) bundle plus
/// envelope overhead while still limiting per-connection allocation. Profile
/// content is additionally validated against the profile schema and count caps.
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// Maximum characters in a server-authored error/outcome message.
pub const MAX_ERROR_MESSAGE_CHARS: usize = 240;

/// Stable client identity and display metadata sent on every connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    /// Persisted random UUID identifying this installed client.
    pub client_id: ClientId,
    /// User-visible device name, for example "Galaxy S25 Ultra".
    pub name: DisplayName,
    /// Client OS family.
    pub platform: ClientPlatform,
    /// Client application version string (for diagnostics).
    pub app_version: String,
}

impl ClientInfo {
    /// Validate free-form fields the protocol newtypes do not cover.
    ///
    /// # Errors
    ///
    /// Returns [`RpcError`] with [`ErrorCode::InvalidRequest`] when
    /// `app_version` is empty, longer than 32 characters, or contains control
    /// characters.
    pub fn validate(&self) -> Result<(), RpcError> {
        let version = self.app_version.trim();
        if version.is_empty()
            || version.chars().count() > 32
            || version.chars().any(char::is_control)
        {
            return Err(RpcError::new(
                ErrorCode::InvalidRequest,
                "app_version must be 1-32 printable characters",
            ));
        }
        Ok(())
    }
}

/// How a profile bundle is applied to the server's shared profile set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileImportMode {
    /// Replace profiles with matching IDs and append new ones, keeping the rest.
    Merge,
    /// Replace the complete shared profile set (must not be empty).
    Replace,
}

/// Server-authoritative shared deck state for one PC server.
///
/// Includes profiles plus app-authored custom actions (which may contain inline
/// script source). Profiles themselves remain layout/labels/action-ID bindings;
/// custom actions are the executable extension and are covered by the
/// authoring/import trust model. `revision` is monotonic per server and
/// increments on every accepted change; `revision == 0` with no profiles means
/// the server has not been seeded yet (the first authenticated client
/// bootstraps it from its local state).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilesState {
    /// Monotonic shared-state revision (0 = not initialized yet).
    pub revision: u64,
    /// Shared active profile for this server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<ProfileId>,
    /// Shared profiles in server order.
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// App-authored actions with inline scripts/steps, synced and exported with
    /// the profiles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_actions: Vec<CustomAction>,
}

impl ProfilesState {
    /// Return the shared state as representable for `protocol_version`.
    ///
    /// v6 clients use strict custom-action decoding and cannot represent the
    /// v7 repeat interval, so that metadata is omitted from their view.
    #[must_use]
    pub fn for_protocol(mut self, protocol_version: u16) -> Self {
        if !supports_repeat_actions(protocol_version) {
            strip_repeat_after_ms(&mut self);
        }
        if !supports_key_animations(protocol_version) {
            strip_key_animations(&mut self);
            strip_key_appearance(&mut self);
        }
        if !supports_none_options(protocol_version) {
            downgrade_none_options(&mut self);
        }
        if !supports_layout_geometry(protocol_version) {
            strip_layout_geometry(&mut self);
        }
        self
    }

    /// Whether the shared set has been initialized.
    #[must_use]
    pub fn is_initialized(&self) -> bool {
        self.revision > 0 && !self.profiles.is_empty()
    }

    /// Whether this is the uninitialized empty state.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.is_initialized()
    }
}

/// Requests sent by the client on the control stream.
///
/// The frame's [`RequestId`] is the correlation and idempotency key. `Execute`
/// intentionally carries only an [`ActionId`]; all executable details are
/// server-side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientRequest {
    /// First request on every connection. With a valid token the server opens
    /// an authenticated session; without one it replies [`ServerReply::AuthRequired`]
    /// (unless pairing is disabled).
    Hello {
        /// Protocol version proposed by the client.
        protocol_version: u16,
        /// Client identity/display metadata.
        client: ClientInfo,
        /// Persisted token from a previous pairing, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<ClientToken>,
    },
    /// Exchange a one-time PIN for a long-lived client token. Only valid before
    /// the connection is authenticated, and only when pairing is enabled.
    Pair {
        /// Client identity/display metadata.
        client: ClientInfo,
        /// Six-digit PIN shown by the PC server.
        pin: PairingPin,
    },
    /// Execute one server-side action. The enclosing [`RequestFrame::id`]
    /// deduplicates retries.
    Execute {
        /// Action to run from the server's catalog.
        action_id: ActionId,
    },
    /// Set an interactive swiper's system value (volume or brightness).
    SetSwiper {
        /// System value to change.
        target: SwiperTarget,
        /// Desired value, 0–100.
        value: u8,
    },
    /// Round-trip latency / liveness probe.
    Ping {
        /// Opaque client nonce echoed back in `pong`.
        nonce: u64,
    },
    /// Rename this PC (the server identity display name) live.
    ///
    /// The server validates the name, rewrites `[identity] name` in its config
    /// file, updates the mDNS advertisement, broadcasts
    /// [`ServerEvent::ServerRenamed`] to every authenticated session, and
    /// replies [`ServerReply::ServerRenamed`]. Pairings and server ID are
    /// unchanged. Only valid on an authenticated session.
    RenameServer {
        /// New display name, 1–48 characters, already trimmed.
        name: DisplayName,
    },
    /// Create or replace one profile in the server's shared profile set.
    ///
    /// Upsert semantics: an existing profile ID is replaced, a new ID is
    /// appended. The server validates the profile, increments the shared
    /// revision, persists it, broadcasts [`ServerEvent::ProfilesChanged`], and
    /// replies [`ServerReply::ProfilesAccepted`].
    ProfileSave {
        /// Complete validated profile document.
        profile: Profile,
    },
    /// Delete one profile from the shared set (the final profile is protected).
    ProfileDelete {
        /// Profile to remove.
        profile_id: ProfileId,
    },
    /// Select the shared active profile for this server.
    ProfileActivate {
        /// Profile that must already exist in the shared set.
        profile_id: ProfileId,
    },
    /// Merge or replace the shared profile set from a portable bundle.
    ProfilesImport {
        /// Portable bundle; validated all-or-nothing before applying.
        bundle: ProfileBundle,
        /// How to apply the bundle.
        mode: ProfileImportMode,
    },
    /// Create or replace one app-authored action in the shared deck state.
    ///
    /// The action is validated and compiled into the server catalog; the server
    /// persists it, broadcasts [`ServerEvent::ProfilesChanged`] and
    /// [`ServerEvent::CatalogChanged`], and replies
    /// [`ServerReply::ProfilesAccepted`].
    CustomActionSave {
        /// Complete custom action, including inline script source/steps.
        action: CustomAction,
    },
    /// Remove one app-authored action from the shared deck state.
    CustomActionDelete {
        /// Action to remove.
        action_id: ActionId,
    },
    /// One-time seed for an uninitialized server.
    ///
    /// If the server has no shared profiles yet, it adopts these local profiles,
    /// app-authored actions, and the optional active selection (first profile if
    /// absent/invalid). If it is already initialized this is a read: the reply
    /// carries the current shared state and nothing changes. This makes
    /// concurrent first connections race-safe and idempotent.
    ProfilesBootstrap {
        /// The connecting client's local profiles (must be non-empty when
        /// seeding an empty server).
        profiles: Vec<Profile>,
        /// Local active profile, when it exists in `profiles`.
        active_profile_id: Option<ProfileId>,
        /// Local app-authored actions/scripts to seed alongside the profiles.
        #[serde(default)]
        custom_actions: Vec<CustomAction>,
    },
}

/// One request frame on the control stream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestFrame {
    /// Unique request ID; also the idempotency key for `Execute`.
    pub id: RequestId,
    /// Request payload.
    pub request: ClientRequest,
}

/// Machine-readable RPC error codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The request was malformed or invalid for the current session state.
    InvalidRequest,
    /// The client and server protocol versions are incompatible.
    UnsupportedProtocol,
    /// The connection has not completed authentication.
    Unauthorized,
    /// Pairing was attempted while pairing is disabled.
    PairingDisabled,
    /// The pairing PIN was wrong, expired, or already consumed.
    PairingFailed,
    /// Too many attempts or requests; retry later.
    RateLimited,
    /// The action ID is not present in the catalog.
    UnknownAction,
    /// The action exists but is disabled.
    ActionDisabled,
    /// The action is already running and its concurrency policy rejects this request.
    ActionBusy,
    /// The per-action queue is full.
    QueueFull,
    /// The server is shutting down or overloaded; retry later.
    Overloaded,
    /// Internal error; details are in server logs.
    Internal,
}

/// Structured error returned in a [`ServerReply::Error`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcError {
    /// Stable error code for programmatic handling.
    pub code: ErrorCode,
    /// Bounded, safe, server-authored description. Never contains script paths,
    /// arguments, stack traces, or stdout/stderr.
    pub message: String,
    /// Whether retrying the same request later may succeed.
    #[serde(default)]
    pub retryable: bool,
}

impl RpcError {
    /// Construct a sanitized error message bounded to [`MAX_ERROR_MESSAGE_CHARS`].
    #[must_use]
    pub fn new(code: ErrorCode, message: impl AsRef<str>) -> Self {
        Self {
            code,
            message: sanitize_message(message.as_ref()),
            retryable: false,
        }
    }

    /// Mark the error retryable.
    #[must_use]
    pub const fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }
}

/// Sanitize a server-authored message: replace control characters, collapse
/// excess length, and guarantee a non-empty string.
#[must_use]
pub fn sanitize_message(message: &str) -> String {
    let cleaned: String = message
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let trimmed = cleaned.trim();
    let trimmed = if trimmed.is_empty() {
        "request failed"
    } else {
        trimmed
    };
    if trimmed.chars().count() <= MAX_ERROR_MESSAGE_CHARS {
        return trimmed.to_owned();
    }
    let mut truncated: String = trimmed.chars().take(MAX_ERROR_MESSAGE_CHARS).collect();
    truncated.push('…');
    truncated
}

/// How the engine admitted an execute request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecuteDisposition {
    /// The run started immediately.
    Started,
    /// The run was accepted and queued behind the current run.
    Queued,
    /// This request ID was already accepted; it was not re-executed.
    Duplicate,
    /// A repeating action was active; this press stopped it. The returned
    /// `run_id` belongs to the stop request and has no `execution_finished`
    /// event; the cancelled active run reports its own terminal event.
    Stopped,
}

/// Public server identity returned in handshake replies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    /// Stable server ID.
    pub server_id: ServerId,
    /// Configurable display name.
    pub name: DisplayName,
    /// Server application version.
    pub app_version: String,
    /// Application protocol version implemented by the server.
    pub protocol_version: u16,
    /// Server OS family.
    pub platform: ServerPlatform,
    /// Script languages whose interpreter was found on the server.
    ///
    /// `None` is sent by older servers that predate this capability; an empty
    /// list means the server found no usable interpreter. Clients should treat
    /// `None` as unknown (keep the legacy fixed language list) and an empty
    /// list as "no language available".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_script_languages: Option<Vec<ScriptLanguage>>,
}

/// Replies sent by the server on the control stream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServerReply {
    /// Authentication requires pairing (or re-pairing) with a PIN.
    AuthRequired {
        /// Public server info.
        server: ServerInfo,
        /// Pairing mode; `pin` in normal operation.
        pairing: PairingMode,
    },
    /// Pairing succeeded; the token is presented to `Hello` exactly once.
    PairAccepted {
        /// Client the token is bound to.
        client_id: ClientId,
        /// Bearer token; store it in platform-protected app storage.
        token: ClientToken,
    },
    /// Authentication succeeded; control and event streams are active.
    HelloAccepted {
        /// Session ID for diagnostics/log correlation.
        session_id: SessionId,
        /// Public server info.
        server: ServerInfo,
        /// Server action catalog.
        catalog: ActionCatalog,
        /// Shared profile state for this server. `revision == 0` with an empty
        /// list means no client has seeded profiles yet; the client should send
        /// [`ClientRequest::ProfilesBootstrap`] with its local profiles.
        profiles: ProfilesState,
        /// Installed applications offered by the PC's app picker. Additive and
        /// optional: older servers omit it, older clients ignore it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        applications: Vec<InstalledApplication>,
        /// OS-level actions offered by the connected PC (shutdown, sleep, ...).
        /// Additive and optional: the server sends the list for its own OS;
        /// older servers omit it and older clients ignore it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        system_actions: Vec<SystemActionDescriptor>,
        /// Local OS user accounts (and whether each is signed in). Additive
        /// and optional; passwords are never included.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        user_accounts: Vec<crate::UserAccountDescriptor>,
    },
    /// A shared profile operation was accepted. `state` is the authoritative
    /// state after the operation; `added`/`replaced` are non-zero only for
    /// import/bootstrap results.
    ProfilesAccepted {
        /// Shared profile state after the operation.
        state: ProfilesState,
        /// Profiles newly added by this operation (imports/bootstrap).
        #[serde(default)]
        added: u32,
        /// Profiles replaced by ID by this operation (imports).
        #[serde(default)]
        replaced: u32,
    },
    /// An execute request was admitted (or recognized as a duplicate).
    ExecuteAccepted {
        /// Action requested.
        action_id: ActionId,
        /// Unique run identifier; echoed in failure/finish events.
        run_id: RunId,
        /// Admission disposition.
        disposition: ExecuteDisposition,
    },
    /// A swiper value was accepted and applied.
    SwiperAccepted {
        /// System value that was changed.
        target: SwiperTarget,
        /// Value that was applied, 0–100.
        value: u8,
    },
    /// Response to [`ClientRequest::Ping`].
    Pong {
        /// Echoed nonce.
        nonce: u64,
        /// Server wall-clock time when the pong was produced.
        server_time_ms: TimestampMs,
    },
    /// Response to [`ClientRequest::RenameServer`].
    ServerRenamed {
        /// Server info with the new display name. Server ID, platform, version
        /// and protocol version are unchanged.
        server: ServerInfo,
    },
    /// The request failed. Protocol and action-validation failures use this
    /// variant; an execution that was admitted and later failed is reported via
    /// [`ServerEvent::ExecutionFinished`] instead.
    Error {
        /// Structured error.
        error: RpcError,
    },
}

impl ServerReply {
    /// Return the representation this reply must use for an older peer.
    ///
    /// Clients use strict custom-action decoding, so metadata introduced after
    /// their protocol is stripped from shared state. v6 also does not know
    /// [`ExecuteDisposition::Stopped`], so a v7-only stop response is never put
    /// on a v6 wire.
    #[must_use]
    pub fn for_protocol(self, protocol_version: u16) -> Self {
        match self {
            Self::HelloAccepted {
                session_id,
                server,
                mut catalog,
                profiles,
                applications,
                system_actions,
                user_accounts,
            } => {
                if !supports_none_options(protocol_version) {
                    downgrade_catalog(&mut catalog);
                }
                Self::HelloAccepted {
                    session_id,
                    server,
                    catalog,
                    profiles: profiles.for_protocol(protocol_version),
                    applications,
                    system_actions,
                    user_accounts,
                }
            }
            Self::ProfilesAccepted {
                state,
                added,
                replaced,
            } => Self::ProfilesAccepted {
                state: state.for_protocol(protocol_version),
                added,
                replaced,
            },
            Self::ExecuteAccepted {
                disposition: ExecuteDisposition::Stopped,
                ..
            } if !supports_repeat_actions(protocol_version) => Self::Error {
                error: RpcError::new(
                    ErrorCode::UnsupportedProtocol,
                    "repeating actions require a newer client; update StreamDeck",
                ),
            },
            other => other,
        }
    }
}

/// One reply frame, correlated with [`RequestFrame::id`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyFrame {
    /// ID of the request being answered.
    pub id: RequestId,
    /// Reply payload.
    pub reply: ServerReply,
}

/// Why the server is closing the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShutdownReason {
    /// Normal shutdown; wait for discovery before reconnecting.
    ShuttingDown,
    /// Restarting soon; reconnect with backoff.
    Restarting,
}

/// Events pushed by the server on the event stream.
///
/// The first event of every authenticated session is exactly one
/// [`ServerEvent::Snapshot`]. Later events are ordered on the stream and carry
/// monotonically increasing state revisions where applicable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    /// Authoritative complete state snapshot.
    Snapshot {
        /// Snapshot contents and revision.
        snapshot: crate::action::StateSnapshot,
    },
    /// One action's state changed (running flag and/or toggle state).
    ActionStateChanged {
        /// Revision after this mutation.
        revision: StateRevision,
        /// New action state.
        state: ActionState,
    },
    /// A wait/countdown started, changed run, or ended (v4).
    ///
    /// `remaining_ms` is measured when the event is produced; clients run a
    /// local countdown from receipt. `0` clears the countdown. Countdown events
    /// are independent of `StateRevision` and may interleave with state events.
    ActionCountdown {
        /// Action currently waiting.
        action_id: ActionId,
        /// Remaining wait in milliseconds (`0` = clear).
        remaining_ms: u32,
        /// Total duration of this wait (additive; absent on older servers).
        #[serde(default)]
        total_ms: Option<u32>,
        /// Key presentation selected by the active Wait step (additive).
        #[serde(default)]
        style: crate::action::WaitStyle,
    },
    /// A run finished. Drives success/error flashes and clears optimistic UI.
    ExecutionFinished {
        /// Request that initiated the run.
        request_id: RequestId,
        /// Run identifier issued on admission.
        run_id: RunId,
        /// Action that ran.
        action_id: ActionId,
        /// Terminal outcome.
        outcome: ExecutionOutcome,
        /// Total run duration in milliseconds.
        duration_ms: u64,
        /// Server wall-clock time when the run finished.
        finished_at_ms: TimestampMs,
    },
    /// The server's shared deck state (profiles, active profile, and custom
    /// actions) changed.
    ///
    /// Sent to every authenticated session immediately after an accepted
    /// operation (including bootstrap and custom action edits), so all clients
    /// converge in real time. Clients apply the newest `revision`; older/equal
    /// revisions are ignored. Initial state is delivered in
    /// [`ServerReply::HelloAccepted`].
    ProfilesChanged {
        /// Authoritative shared deck state.
        state: ProfilesState,
    },
    /// The action catalog changed at runtime (app-authored custom actions were
    /// added, edited, removed, or imported).
    ///
    /// Carries the complete new catalog and a matching full state snapshot;
    /// clients replace their catalog and action states and refresh the UI.
    CatalogChanged {
        /// New authoritative catalog.
        catalog: ActionCatalog,
        /// Action-state snapshot matching the new catalog.
        state: StateSnapshot,
    },
    /// The PC's display name changed (v6).
    ///
    /// Broadcast to every authenticated session after `RenameServer`; clients
    /// update their header, server list cache, and stored pairing name. Initial
    /// state is delivered in [`ServerReply::HelloAccepted`].
    ServerRenamed {
        /// Server info with the new display name.
        server: ServerInfo,
    },
    /// Server is shutting down; the QUIC connection follows with a close.
    ServerShutdown {
        /// Shutdown reason.
        reason: ShutdownReason,
        /// Optional suggested reconnect delay.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_after_ms: Option<u64>,
    },
}

impl ServerEvent {
    /// Return the representation this event must use for an older peer.
    ///
    /// Only [`ServerEvent::ProfilesChanged`] carries custom actions; newer
    /// fields unknown to the peer are removed there. Other events are unchanged.
    #[must_use]
    pub fn for_protocol(self, protocol_version: u16) -> Self {
        match self {
            Self::ProfilesChanged { state } => Self::ProfilesChanged {
                state: state.for_protocol(protocol_version),
            },
            Self::CatalogChanged { mut catalog, state } => {
                if !supports_none_options(protocol_version) {
                    downgrade_catalog(&mut catalog);
                }
                Self::CatalogChanged { catalog, state }
            }
            other => other,
        }
    }
}

fn downgrade_none_options(state: &mut ProfilesState) {
    for action in &mut state.custom_actions {
        if action.feedback == FeedbackMode::None {
            action.feedback = FeedbackMode::Momentary;
        }
        if action.animation == KeyAnimation::None {
            action.animation = KeyAnimation::Classic;
        }
    }
}

fn downgrade_catalog(catalog: &mut ActionCatalog) {
    for action in &mut catalog.actions {
        if action.feedback == FeedbackMode::None {
            action.feedback = FeedbackMode::Momentary;
        }
    }
}

fn strip_repeat_after_ms(state: &mut ProfilesState) {
    for action in &mut state.custom_actions {
        action.repeat_after_ms = None;
    }
}

fn strip_key_animations(state: &mut ProfilesState) {
    for action in &mut state.custom_actions {
        action.animation = crate::deck::KeyAnimation::Classic;
    }
}

fn strip_key_appearance(state: &mut ProfilesState) {
    for profile in &mut state.profiles {
        for key in &mut profile.keys {
            key.appearance = None;
        }
    }
}

fn strip_layout_geometry(state: &mut ProfilesState) {
    for profile in &mut state.profiles {
        profile.layout_options = None;
        for key in &mut profile.keys {
            key.placement = None;
            key.role = KeyRole::Key;
            key.swiper = None;
        }
    }
}

/// Error returned while encoding or decoding a frame.
#[derive(Debug, Error)]
pub enum FrameError {
    /// Frame payload exceeded [`MAX_FRAME_BYTES`].
    #[error("frame length {len} exceeds maximum {max} bytes")]
    TooLarge {
        /// Declared or actual payload length.
        len: usize,
        /// Maximum allowed.
        max: usize,
    },
    /// A frame buffer did not contain a complete length prefix.
    #[error("frame is missing its 4-byte length prefix")]
    MissingPrefix,
    /// The prefix and actual payload length disagreed.
    #[error("frame prefix declares {declared} payload bytes, but {actual} were provided")]
    LengthMismatch {
        /// Declared payload length.
        declared: usize,
        /// Actual payload length.
        actual: usize,
    },
    /// Zero-length payloads are not valid messages.
    #[error("frame payload must not be empty")]
    EmptyPayload,
    /// Payload was not valid JSON for the expected type.
    #[error("invalid JSON frame payload: {0}")]
    Json(#[from] serde_json::Error),
}

/// Validate a payload length read from the wire before allocating a buffer.
///
/// # Errors
///
/// Returns [`FrameError::EmptyPayload`] for zero or [`FrameError::TooLarge`]
/// above [`MAX_FRAME_BYTES`].
pub fn validate_frame_length(length: usize) -> Result<(), FrameError> {
    if length == 0 {
        return Err(FrameError::EmptyPayload);
    }
    if length > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge {
            len: length,
            max: MAX_FRAME_BYTES,
        });
    }
    Ok(())
}

/// Encode a value as a length-prefixed JSON frame.
///
/// # Errors
///
/// Returns [`FrameError`] when serialization fails or the payload is empty/too
/// large.
pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let payload = serde_json::to_vec(value)?;
    validate_frame_length(payload.len())?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge {
            len: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    let length = u32::try_from(payload.len()).map_err(|_| FrameError::TooLarge {
        len: payload.len(),
        max: MAX_FRAME_BYTES,
    })?;
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Decode a payload that has already had its 4-byte prefix stripped.
///
/// # Errors
///
/// Returns [`FrameError`] when the payload length is invalid or the JSON does
/// not match `T`.
pub fn decode_payload<T: for<'de> Deserialize<'de>>(payload: &[u8]) -> Result<T, FrameError> {
    validate_frame_length(payload.len())?;
    Ok(serde_json::from_slice(payload)?)
}

/// Decode one complete length-prefixed frame.
///
/// # Errors
///
/// Returns [`FrameError`] when the prefix is missing, the declared length is
/// invalid or mismatched, or the payload cannot be decoded.
pub fn decode_frame<T: for<'de> Deserialize<'de>>(frame: &[u8]) -> Result<T, FrameError> {
    if frame.len() < 4 {
        return Err(FrameError::MissingPrefix);
    }
    let declared = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    validate_frame_length(declared)?;
    let actual = frame.len() - 4;
    if declared != actual {
        return Err(FrameError::LengthMismatch { declared, actual });
    }
    decode_payload(&frame[4..])
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidRequest => "invalid_request",
            Self::UnsupportedProtocol => "unsupported_protocol",
            Self::Unauthorized => "unauthorized",
            Self::PairingDisabled => "pairing_disabled",
            Self::PairingFailed => "pairing_failed",
            Self::RateLimited => "rate_limited",
            Self::UnknownAction => "unknown_action",
            Self::ActionDisabled => "action_disabled",
            Self::ActionBusy => "action_busy",
            Self::QueueFull => "queue_full",
            Self::Overloaded => "overloaded",
            Self::Internal => "internal",
        })
    }
}

impl FromStr for ErrorCode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "invalid_request" => Ok(Self::InvalidRequest),
            "unsupported_protocol" => Ok(Self::UnsupportedProtocol),
            "unauthorized" => Ok(Self::Unauthorized),
            "pairing_disabled" => Ok(Self::PairingDisabled),
            "pairing_failed" => Ok(Self::PairingFailed),
            "rate_limited" => Ok(Self::RateLimited),
            "unknown_action" => Ok(Self::UnknownAction),
            "action_disabled" => Ok(Self::ActionDisabled),
            "action_busy" => Ok(Self::ActionBusy),
            "queue_full" => Ok(Self::QueueFull),
            "overloaded" => Ok(Self::Overloaded),
            "internal" => Ok(Self::Internal),
            other => Err(format!("unknown error code {other:?}")),
        }
    }
}

/// Validate a catalog received from a server before exposing it to the UI.
///
/// # Errors
///
/// Returns [`RpcError`] with [`ErrorCode::InvalidRequest`] when the catalog
/// exceeds the size limit or contains duplicate action ids.
pub fn validate_catalog(catalog: &ActionCatalog) -> Result<(), RpcError> {
    if catalog.actions.len() > MAX_ACTIONS_IN_CATALOG {
        return Err(RpcError::new(
            ErrorCode::InvalidRequest,
            "action catalog exceeds the supported size",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for action in &catalog.actions {
        if !seen.insert(action.id.clone()) {
            return Err(RpcError::new(
                ErrorCode::InvalidRequest,
                "action catalog contains duplicate action ids",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::too_many_lines
    )]

    use super::*;
    use crate::{
        action::ActionDescriptor,
        deck::{CustomAction, CustomActionStep, KeyAnimation},
        discovery::PairingMode,
        icon::IconName,
        ids::{ClientId, ProfileId},
    };

    fn client_info() -> ClientInfo {
        ClientInfo {
            client_id: ClientId::new(),
            name: DisplayName::new("Galaxy S25 Ultra").unwrap(),
            platform: ClientPlatform::Android,
            app_version: "0.1.0".to_owned(),
        }
    }

    fn hello_frame() -> RequestFrame {
        RequestFrame {
            id: RequestId::new(),
            request: ClientRequest::Hello {
                protocol_version: PROTOCOL_VERSION,
                client: client_info(),
                token: None,
            },
        }
    }

    #[test]
    fn request_frame_round_trips() {
        let frame = hello_frame();
        let encoded = encode_frame(&frame).expect("encode");
        let decoded: RequestFrame = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, frame);
        assert_eq!(
            u32::from_be_bytes([encoded[0], encoded[1], encoded[2], encoded[3]]) as usize,
            encoded.len() - 4
        );

        let rename = RequestFrame {
            id: RequestId::new(),
            request: ClientRequest::RenameServer {
                name: DisplayName::new("Editing Studio").unwrap(),
            },
        };
        let encoded = encode_frame(&rename).expect("encode");
        let decoded: RequestFrame = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, rename);
    }

    #[test]
    fn server_events_round_trip() {
        let event = ServerEvent::ActionStateChanged {
            revision: StateRevision::new(4),
            state: ActionState {
                action_id: ActionId::new("mic.toggle").unwrap(),
                active: true,
                running: false,
                updated_at_ms: TimestampMs::from_unix_ms(123),
            },
        };
        let encoded = encode_frame(&event).expect("encode");
        let decoded: ServerEvent = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, event);

        let shutdown = ServerEvent::ServerShutdown {
            reason: ShutdownReason::Restarting,
            retry_after_ms: Some(500),
        };
        let encoded = encode_frame(&shutdown).expect("encode");
        let decoded: ServerEvent = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, shutdown);

        let renamed = ServerEvent::ServerRenamed {
            server: ServerInfo {
                server_id: ServerId::new(),
                name: DisplayName::new("Editing Studio").unwrap(),
                app_version: "0.1.0".to_owned(),
                protocol_version: PROTOCOL_VERSION,
                platform: ServerPlatform::Windows,
                available_script_languages: None,
            },
        };
        let encoded = encode_frame(&renamed).expect("encode");
        let decoded: ServerEvent = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, renamed);
    }

    #[test]
    fn reply_frames_round_trip() {
        let reply = ReplyFrame {
            id: RequestId::new(),
            reply: ServerReply::HelloAccepted {
                session_id: SessionId::new(),
                server: ServerInfo {
                    server_id: ServerId::new(),
                    name: DisplayName::new("Streaming Rig").unwrap(),
                    app_version: "0.1.0".to_owned(),
                    protocol_version: PROTOCOL_VERSION,
                    platform: ServerPlatform::Windows,
                    available_script_languages: Some(vec![
                        ScriptLanguage::Python,
                        ScriptLanguage::Pwsh,
                    ]),
                },
                catalog: ActionCatalog {
                    actions: vec![ActionDescriptor {
                        id: ActionId::new("mic.toggle").unwrap(),
                        name: DisplayName::new("Mic").unwrap(),
                        description: None,
                        icon: IconName::Mic,
                        color: None,
                        feedback: crate::action::FeedbackMode::Toggle,
                        enabled: true,
                    }],
                },
                profiles: ProfilesState::default(),
                applications: vec![crate::InstalledApplication {
                    name: "Notepad".to_owned(),
                    path: r"C:\Windows\notepad.exe".to_owned(),
                    args: Vec::new(),
                    icon: None,
                }],
                system_actions: vec![SystemActionDescriptor {
                    id: "os.shutdown".to_owned(),
                    name: "Shut down".to_owned(),
                    description: Some("Shut down the PC".to_owned()),
                    icon: crate::IconName::Power,
                    target: "shutdown.exe".to_owned(),
                    args: vec!["/s".to_owned(), "/t".to_owned(), "0".to_owned()],
                }],
                user_accounts: vec![crate::UserAccountDescriptor {
                    name: "devtips".to_owned(),
                    session_id: 1,
                    session_state: "Active".to_owned(),
                }],
            },
        };
        let encoded = encode_frame(&reply).expect("encode");
        let decoded: ReplyFrame = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, reply);

        let renamed = ReplyFrame {
            id: RequestId::new(),
            reply: ServerReply::ServerRenamed {
                server: ServerInfo {
                    server_id: ServerId::new(),
                    name: DisplayName::new("Editing Studio").unwrap(),
                    app_version: "0.1.0".to_owned(),
                    protocol_version: PROTOCOL_VERSION,
                    platform: ServerPlatform::Windows,
                    available_script_languages: None,
                },
            },
        };
        let encoded = encode_frame(&renamed).expect("encode");
        let decoded: ReplyFrame = decode_frame(&encoded).expect("decode");
        assert_eq!(decoded, renamed);
    }

    #[test]
    fn shared_profile_messages_round_trip() {
        let profile = crate::Profile::new(
            crate::ProfileName::new("Streaming 15").unwrap(),
            crate::GridLayout::KEYS_15,
        );
        let custom_action = CustomAction {
            id: ActionId::new("custom.demo").unwrap(),
            name: DisplayName::new("Demo script").unwrap(),
            description: None,
            icon: IconName::Terminal,
            color: None,
            feedback: crate::FeedbackMode::Momentary,
            animation: crate::deck::KeyAnimation::Classic,
            initial_active: false,
            concurrency: crate::ConcurrencyPolicy::Drop,
            repeat_after_ms: None,
            steps: vec![CustomActionStep::Script {
                language: ScriptLanguage::Python,
                code: "print('hi')".to_owned(),
                timeout_ms: Some(5_000),
                delay_ms: 0,
            }],
        };
        let state = ProfilesState {
            revision: 3,
            active_profile_id: Some(profile.id),
            profiles: vec![profile.clone()],
            custom_actions: vec![custom_action.clone()],
        };
        for request in [
            ClientRequest::ProfileSave {
                profile: profile.clone(),
            },
            ClientRequest::ProfileDelete {
                profile_id: profile.id,
            },
            ClientRequest::ProfileActivate {
                profile_id: profile.id,
            },
            ClientRequest::ProfilesImport {
                bundle: ProfileBundle::new(vec![profile.clone()], None)
                    .with_custom_actions(vec![custom_action.clone()]),
                mode: ProfileImportMode::Replace,
            },
            ClientRequest::ProfilesBootstrap {
                profiles: vec![profile.clone()],
                active_profile_id: Some(profile.id),
                custom_actions: vec![custom_action.clone()],
            },
            ClientRequest::CustomActionSave {
                action: custom_action.clone(),
            },
            ClientRequest::CustomActionDelete {
                action_id: custom_action.id.clone(),
            },
        ] {
            let frame = RequestFrame {
                id: RequestId::new(),
                request,
            };
            let decoded: RequestFrame =
                decode_frame(&encode_frame(&frame).expect("encode")).expect("decode");
            assert_eq!(decoded, frame);
        }

        let reply = ServerReply::ProfilesAccepted {
            state: state.clone(),
            added: 1,
            replaced: 2,
        };
        let decoded: ReplyFrame = decode_frame(
            &encode_frame(&ReplyFrame {
                id: RequestId::new(),
                reply: reply.clone(),
            })
            .expect("encode"),
        )
        .expect("decode");
        assert_eq!(decoded.reply, reply);

        let event = ServerEvent::ProfilesChanged {
            state: state.clone(),
        };
        let decoded: ServerEvent =
            decode_frame(&encode_frame(&event).expect("encode")).expect("decode");
        assert_eq!(decoded, event);
        assert_eq!(state.revision, 3);
        assert!(!state.is_empty());

        let catalog_event = ServerEvent::CatalogChanged {
            catalog: ActionCatalog {
                actions: vec![crate::ActionDescriptor {
                    id: custom_action.id,
                    name: custom_action.name,
                    description: None,
                    icon: custom_action.icon,
                    color: None,
                    feedback: custom_action.feedback,
                    enabled: true,
                }],
            },
            state: crate::StateSnapshot {
                revision: crate::StateRevision::INITIAL,
                actions: Vec::new(),
                countdowns: Vec::new(),
            },
        };
        let decoded: ServerEvent =
            decode_frame(&encode_frame(&catalog_event).expect("encode")).expect("decode");
        assert_eq!(decoded, catalog_event);
    }

    #[test]
    fn supported_protocol_window_maps_all_alpns() {
        assert_eq!(SUPPORTED_PROTOCOL_VERSIONS, [8, 9, 10]);
        assert!(!is_supported_protocol_version(6));
        assert!(!is_supported_protocol_version(7));
        assert!(is_supported_protocol_version(8));
        assert!(is_supported_protocol_version(9));
        assert!(is_supported_protocol_version(10));
        assert!(!is_supported_protocol_version(11));
        assert_eq!(protocol_version_for_alpn(b"streamdeck/6"), None);
        assert_eq!(protocol_version_for_alpn(b"streamdeck/7"), None);
        assert_eq!(protocol_version_for_alpn(b"streamdeck/8"), Some(8));
        assert_eq!(protocol_version_for_alpn(b"streamdeck/9"), Some(9));
        assert_eq!(protocol_version_for_alpn(b"streamdeck/10"), Some(10));
        assert_eq!(SUPPORTED_ALPNS.len(), 3);
        assert_eq!(ALPN, b"streamdeck/10");
        assert_eq!(ALPN_V9, b"streamdeck/9");
        assert_eq!(ALPN_V8, b"streamdeck/8");
        assert!(supports_repeat_actions(7));
        assert!(supports_repeat_actions(8));
        assert!(supports_repeat_actions(9));
        assert!(!supports_key_animations(6));
        assert!(!supports_key_animations(7));
        assert!(supports_key_animations(8));
        assert!(supports_key_animations(9));
        assert!(!supports_none_options(7));
        assert!(!supports_none_options(8));
        assert!(supports_none_options(9));
        assert!(!supports_layout_geometry(9));
        assert!(supports_layout_geometry(10));
    }

    #[test]
    fn pre_v10_views_strip_custom_layout_geometry() {
        use crate::{
            GridLayout, KeyPlacement, KeyRole, LayoutOptions, ProfileName, SlotIndex, SwiperAxis,
            SwiperConfig, SwiperTarget,
        };

        let mut profile = Profile::new(ProfileName::new("Studio").unwrap(), GridLayout::KEYS_15);
        profile.layout_options = Some(LayoutOptions {
            row_heights: vec![2, 1, 1, 1, 1],
            column_widths: vec![1, 2, 1],
            gap: 12,
        });
        profile.keys.push(crate::KeyBinding {
            slot: SlotIndex::new(0),
            action_id: None,
            label: Some(crate::KeyLabel::new("Fader").unwrap()),
            icon: None,
            color: None,
            appearance: None,
            placement: Some(KeyPlacement::new(0, 0, 2, 2)),
            role: KeyRole::Swiper,
            swiper: Some(SwiperConfig {
                target: SwiperTarget::Brightness,
                axis: SwiperAxis::Horizontal,
            }),
        });
        let state = ProfilesState {
            revision: 2,
            active_profile_id: None,
            profiles: vec![profile],
            custom_actions: Vec::new(),
        };
        let v9 = state.clone().for_protocol(9);
        assert!(v9.profiles[0].layout_options.is_none());
        assert!(v9.profiles[0].keys[0].placement.is_none());
        assert!(v9.profiles[0].keys[0].swiper.is_none());
        assert_eq!(v9.profiles[0].keys[0].role, KeyRole::Key);
        assert!(!serde_json::to_string(&v9).unwrap().contains("placement"));
        assert!(!serde_json::to_string(&v9).unwrap().contains("swiper"));
        let v10 = state.for_protocol(10);
        assert!(v10.profiles[0].layout_options.is_some());
        assert_eq!(
            v10.profiles[0].keys[0].placement,
            Some(KeyPlacement::new(0, 0, 2, 2))
        );
        assert_eq!(v10.profiles[0].keys[0].role, KeyRole::Swiper);
        assert_eq!(
            v10.profiles[0].keys[0].swiper,
            Some(SwiperConfig {
                target: SwiperTarget::Brightness,
                axis: SwiperAxis::Horizontal,
            })
        );
    }

    #[test]
    fn swiper_control_request_and_reply_round_trip() {
        let request = RequestFrame {
            id: RequestId::new(),
            request: ClientRequest::SetSwiper {
                target: crate::SwiperTarget::Brightness,
                value: 42,
            },
        };
        let decoded: RequestFrame =
            decode_frame(&encode_frame(&request).expect("encode")).expect("decode");
        assert_eq!(decoded, request);
        assert!(
            serde_json::to_string(&request)
                .unwrap()
                .contains("\"type\":\"set_swiper\"")
        );

        let reply = ReplyFrame {
            id: RequestId::new(),
            reply: ServerReply::SwiperAccepted {
                target: crate::SwiperTarget::Volume,
                value: 80,
            },
        };
        let decoded: ReplyFrame =
            decode_frame(&encode_frame(&reply).expect("encode")).expect("decode");
        assert_eq!(decoded, reply);
    }

    #[test]
    fn pre_v9_views_downgrade_none_feedback_and_animation() {
        let action = CustomAction {
            id: ActionId::new("custom.quiet").unwrap(),
            name: DisplayName::new("Quiet script").unwrap(),
            description: None,
            icon: IconName::Terminal,
            color: None,
            feedback: crate::FeedbackMode::None,
            animation: KeyAnimation::None,
            initial_active: false,
            concurrency: crate::ConcurrencyPolicy::Drop,
            repeat_after_ms: None,
            steps: vec![CustomActionStep::Wait {
                ms: 1,
                style: crate::WaitStyle::Number,
            }],
        };
        let state = ProfilesState {
            revision: 1,
            active_profile_id: None,
            profiles: Vec::new(),
            custom_actions: vec![action],
        };
        let v8 = state.clone().for_protocol(8);
        assert_eq!(
            v8.custom_actions[0].feedback,
            crate::FeedbackMode::Momentary
        );
        assert_eq!(v8.custom_actions[0].animation, KeyAnimation::Classic);
        assert!(!serde_json::to_string(&v8).unwrap().contains("\"none\""));
        let v9 = state.for_protocol(9);
        assert_eq!(v9.custom_actions[0].feedback, crate::FeedbackMode::None);
        assert_eq!(v9.custom_actions[0].animation, KeyAnimation::None);
        assert!(
            serde_json::to_string(&v9)
                .unwrap()
                .contains("\"feedback\":\"none\"")
        );

        let mut catalog = ActionCatalog {
            actions: vec![ActionDescriptor {
                id: ActionId::new("custom.quiet").unwrap(),
                name: DisplayName::new("Quiet script").unwrap(),
                description: None,
                icon: IconName::Terminal,
                color: None,
                feedback: crate::FeedbackMode::None,
                enabled: true,
            }],
        };
        downgrade_catalog(&mut catalog);
        assert_eq!(catalog.actions[0].feedback, crate::FeedbackMode::Momentary);
    }

    #[test]
    fn legacy_views_strip_new_custom_action_fields_and_v6_never_emits_stopped() {
        let custom_action = CustomAction {
            id: ActionId::new("custom.repeat").unwrap(),
            name: DisplayName::new("Repeat script").unwrap(),
            description: None,
            icon: IconName::Terminal,
            color: None,
            feedback: crate::FeedbackMode::Momentary,
            animation: KeyAnimation::Bounce,
            initial_active: false,
            concurrency: crate::ConcurrencyPolicy::Drop,
            repeat_after_ms: Some(1_000),
            steps: vec![CustomActionStep::Script {
                language: ScriptLanguage::Python,
                code: "print('hi')".to_owned(),
                timeout_ms: Some(5_000),
                delay_ms: 0,
            }],
        };
        let mut profile = crate::Profile::new(
            crate::ProfileName::new("Styled").unwrap(),
            crate::GridLayout::KEYS_15,
        );
        profile.keys.push(crate::KeyBinding {
            slot: crate::SlotIndex::new(0),
            action_id: Some(custom_action.id.clone()),
            label: Some(crate::KeyLabel::new("Styled").unwrap()),
            icon: None,
            color: None,
            appearance: Some(crate::KeyAppearance {
                background_image: Some(crate::KeyBackgroundImage::Aurora),
                text_font: Some(crate::KeyTextFont::Mono),
                ..Default::default()
            }),
            placement: None,
            role: crate::KeyRole::Key,
            swiper: None,
        });
        let state = ProfilesState {
            revision: 7,
            active_profile_id: None,
            profiles: vec![profile],
            custom_actions: vec![custom_action.clone()],
        };

        let v6_state = state.clone().for_protocol(6);
        assert!(v6_state.custom_actions[0].repeat_after_ms.is_none());
        assert_eq!(v6_state.custom_actions[0].animation, KeyAnimation::Classic);
        let v6_json = serde_json::to_string(&v6_state).unwrap();
        assert!(!v6_json.contains("repeat_after_ms"));
        assert!(!v6_json.contains("animation"));
        assert!(!v6_json.contains("background_image"));
        assert!(v6_state.profiles[0].keys[0].appearance.is_none());
        let v7_state = state.clone().for_protocol(7);
        assert_eq!(v7_state.custom_actions[0].repeat_after_ms, Some(1_000));
        assert_eq!(v7_state.custom_actions[0].animation, KeyAnimation::Classic);
        assert!(
            !serde_json::to_string(&v7_state)
                .unwrap()
                .contains("animation")
        );
        assert!(
            !serde_json::to_string(&v7_state)
                .unwrap()
                .contains("background_image")
        );
        assert!(v7_state.profiles[0].keys[0].appearance.is_none());
        let v8_state = state.clone().for_protocol(8);
        assert_eq!(v8_state.custom_actions[0].repeat_after_ms, Some(1_000));
        assert_eq!(v8_state.custom_actions[0].animation, KeyAnimation::Bounce);
        assert!(
            serde_json::to_string(&v8_state)
                .unwrap()
                .contains("\"animation\":\"bounce\"")
        );
        assert!(
            serde_json::to_string(&v8_state)
                .unwrap()
                .contains("\"background_image\":\"aurora\"")
        );
        assert!(v8_state.profiles[0].keys[0].appearance.is_some());

        let reply = ServerReply::ProfilesAccepted {
            state: state.clone(),
            added: 0,
            replaced: 0,
        };
        assert!(matches!(
            reply.clone().for_protocol(6),
            ServerReply::ProfilesAccepted { state, .. }
                if state.custom_actions[0].repeat_after_ms.is_none()
                    && state.custom_actions[0].animation == KeyAnimation::Classic
        ));
        assert!(matches!(
            reply.clone().for_protocol(7),
            ServerReply::ProfilesAccepted { state, .. }
                if state.custom_actions[0].repeat_after_ms == Some(1_000)
                    && state.custom_actions[0].animation == KeyAnimation::Classic
        ));
        assert!(matches!(
            reply.for_protocol(8),
            ServerReply::ProfilesAccepted { state, .. }
                if state.custom_actions[0].repeat_after_ms == Some(1_000)
                    && state.custom_actions[0].animation == KeyAnimation::Bounce
        ));
        let event = ServerEvent::ProfilesChanged { state };
        assert!(matches!(
            event.clone().for_protocol(6),
            ServerEvent::ProfilesChanged { state }
                if state.custom_actions[0].repeat_after_ms.is_none()
                    && state.custom_actions[0].animation == KeyAnimation::Classic
        ));
        assert!(matches!(
            event.clone().for_protocol(7),
            ServerEvent::ProfilesChanged { state }
                if state.custom_actions[0].repeat_after_ms == Some(1_000)
                    && state.custom_actions[0].animation == KeyAnimation::Classic
        ));
        assert!(matches!(
            event.for_protocol(8),
            ServerEvent::ProfilesChanged { state }
                if state.custom_actions[0].repeat_after_ms == Some(1_000)
                    && state.custom_actions[0].animation == KeyAnimation::Bounce
        ));

        let stopped = ServerReply::ExecuteAccepted {
            action_id: custom_action.id,
            run_id: RunId::new(),
            disposition: ExecuteDisposition::Stopped,
        };
        assert!(matches!(
            stopped.clone().for_protocol(6),
            ServerReply::Error { error } if error.code == ErrorCode::UnsupportedProtocol
        ));
        assert!(matches!(
            stopped.for_protocol(7),
            ServerReply::ExecuteAccepted {
                disposition: ExecuteDisposition::Stopped,
                ..
            }
        ));
    }

    #[test]
    fn action_countdown_events_and_snapshot_round_trip() {
        let action_id = ActionId::new("custom.mute").unwrap();
        for remaining_ms in [5000, 0] {
            let event = ServerEvent::ActionCountdown {
                action_id: action_id.clone(),
                remaining_ms,
                total_ms: Some(9000),
                style: crate::WaitStyle::Ring,
            };
            let decoded: ServerEvent =
                decode_frame(&encode_frame(&event).expect("encode")).expect("decode");
            assert_eq!(decoded, event);
        }
        let snapshot = crate::StateSnapshot {
            revision: crate::StateRevision::new(3),
            actions: Vec::new(),
            countdowns: vec![crate::ActionCountdown {
                action_id: action_id.clone(),
                remaining_ms: 4200,
                total_ms: Some(9000),
                style: crate::WaitStyle::Ring,
            }],
        };
        let decoded: ServerEvent = decode_frame(
            &encode_frame(&ServerEvent::Snapshot {
                snapshot: snapshot.clone(),
            })
            .expect("encode"),
        )
        .expect("decode");
        match decoded {
            ServerEvent::Snapshot { snapshot: got } => assert_eq!(got, snapshot),
            other => panic!("expected snapshot, got {other:?}"),
        }
    }

    #[test]
    fn auth_required_and_error_round_trip() {
        let reply = ReplyFrame {
            id: RequestId::new(),
            reply: ServerReply::AuthRequired {
                server: ServerInfo {
                    server_id: ServerId::new(),
                    name: DisplayName::new("Rig").unwrap(),
                    app_version: "0.1.0".to_owned(),
                    protocol_version: PROTOCOL_VERSION,
                    platform: ServerPlatform::Linux,
                    available_script_languages: None,
                },
                pairing: PairingMode::Pin,
            },
        };
        let decoded: ReplyFrame =
            decode_frame(&encode_frame(&reply).unwrap()).expect("decode reply");
        assert_eq!(decoded, reply);

        let error = ReplyFrame {
            id: RequestId::new(),
            reply: ServerReply::Error {
                error: RpcError::new(ErrorCode::UnknownAction, "action \"x\" is not configured")
                    .retryable(),
            },
        };
        let decoded: ReplyFrame =
            decode_frame(&encode_frame(&error).unwrap()).expect("decode error");
        assert_eq!(decoded, error);
    }

    #[test]
    fn oversized_frame_is_rejected_on_encode_and_decode() {
        let huge = "x".repeat(MAX_FRAME_BYTES + 1);
        assert!(matches!(
            encode_frame(&huge),
            Err(FrameError::TooLarge { .. })
        ));

        let payload_len = u32::try_from(MAX_FRAME_BYTES + 1).expect("test length fits u32");
        let mut bytes = payload_len.to_be_bytes().to_vec();
        bytes.extend_from_slice(b"{}");
        assert!(matches!(
            decode_frame::<serde_json::Value>(&bytes),
            Err(FrameError::TooLarge { .. })
        ));
    }

    #[test]
    fn malformed_frames_are_rejected() {
        assert!(matches!(
            decode_frame::<serde_json::Value>(&[0, 0, 0]),
            Err(FrameError::MissingPrefix)
        ));
        assert!(matches!(
            decode_frame::<serde_json::Value>(&[0, 0, 0, 0]),
            Err(FrameError::EmptyPayload)
        ));
        let mut mismatch = 5u32.to_be_bytes().to_vec();
        mismatch.extend_from_slice(b"{}");
        assert!(matches!(
            decode_frame::<serde_json::Value>(&mismatch),
            Err(FrameError::LengthMismatch { .. })
        ));
        let mut invalid = 3u32.to_be_bytes().to_vec();
        invalid.extend_from_slice(b"not");
        assert!(matches!(
            decode_frame::<serde_json::Value>(&invalid),
            Err(FrameError::Json(_))
        ));
    }

    #[test]
    fn error_messages_are_bounded_and_control_free() {
        let message = format!("bad\n{}", "x".repeat(MAX_ERROR_MESSAGE_CHARS + 10));
        let error = RpcError::new(ErrorCode::Internal, message);
        assert!(!error.message.contains('\n'));
        assert!(error.message.chars().count() <= MAX_ERROR_MESSAGE_CHARS + 1);
        assert_eq!(
            RpcError::new(ErrorCode::Internal, "  ").message,
            "request failed"
        );
    }

    #[test]
    fn catalog_validation_rejects_duplicates() {
        let action = ActionDescriptor {
            id: ActionId::new("mic.toggle").unwrap(),
            name: DisplayName::new("Mic").unwrap(),
            description: None,
            icon: IconName::Mic,
            color: None,
            feedback: crate::action::FeedbackMode::Toggle,
            enabled: true,
        };
        let catalog = ActionCatalog {
            actions: vec![action.clone(), action],
        };
        assert_eq!(
            validate_catalog(&catalog).unwrap_err().code,
            ErrorCode::InvalidRequest
        );
    }

    #[test]
    fn profile_id_is_not_confused_with_request_id_at_type_level() {
        // Compile-time demonstration: distinct newtypes.
        fn takes_request(_: RequestId) {}
        let request = RequestId::new();
        let _profile = ProfileId::new();
        takes_request(request);
    }
}
