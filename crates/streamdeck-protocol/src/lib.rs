//! # streamdeck-protocol
//!
//! Pure, transport-agnostic domain and wire types shared by every component of
//! `StreamDeck` v2. This crate performs no I/O and spawns no tasks.
//!
//! * [`wire`] — control/event messages, framing, error codes, protocol version.
//! * [`profile`] — portable JSON profile bundle schema and validation.
//! * [`discovery`] — mDNS service type and TXT metadata (identity, certificate
//!   fingerprint, pairing mode, protocol version).
//! * [`action`] — public action catalog and synchronized runtime state.
//! * [`ids`] — newtypes for domain identifiers and secrets.
//! * [`text`] — validated names, labels, colors, slots, timestamps, revisions.
//!
//! ## Trust boundary
//!
//! Server configuration still owns the trusted baseline actions/scripts and all
//! OS capabilities. Protocol v3 additionally lets paired clients author
//! self-contained custom actions (inline scripts and typed system/multi-action
//! steps) and include them in portable bundles. Custom actions are validated,
//! compiled, persisted, and executed only on the server; importing a bundle
//! installs those actions, so both paired clients and imported bundles must be
//! treated as trusted code-authoring inputs.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Default UDP port for the QUIC listener and mDNS SRV record.
///
/// A fixed port makes firewall rules predictable. Multiple server instances on
/// one PC can override it in config; mDNS always advertises the actual port.
pub const DEFAULT_PORT: u16 = 41920;

pub mod action;
pub mod deck;
pub mod discovery;
pub mod icon;
pub mod ids;
pub mod profile;
pub mod text;
pub mod wire;

pub use action::{
    ActionCatalog, ActionCountdown, ActionDescriptor, ActionState, ConcurrencyPolicy,
    ExecutionOutcome, FeedbackMode, InstalledApplication, MAX_ACTIONS_IN_CATALOG,
    MAX_APP_ICON_CHARS, MAX_APP_ICON_TOTAL_CHARS, MAX_SYSTEM_ACTION_DESCRIPTION_CHARS,
    MAX_SYSTEM_ACTION_NAME_CHARS, MAX_SYSTEM_ACTIONS, MAX_USER_ACCOUNTS, StateSnapshot,
    SystemActionDescriptor, UserAccountDescriptor, WaitStyle,
};
pub use deck::{
    CustomAction, CustomActionError, CustomActionStep, KeyAnimation, MAX_ACTION_DESCRIPTION_CHARS,
    MAX_ACTION_TEXT_CHARS, MAX_CUSTOM_ACTION_STEPS, MAX_CUSTOM_ACTIONS, MAX_HOTKEY_CHARS,
    MAX_LAUNCH_ARG_CHARS, MAX_LAUNCH_ARGS, MAX_LAUNCH_TARGET_CHARS, MAX_SCRIPT_CODE_BYTES,
    MAX_SCRIPT_TIMEOUT_MS, MAX_URL_CHARS, MIN_REPEAT_AFTER_MS, ScriptLanguage,
    validate_custom_actions,
};
pub use discovery::{
    CertificateFingerprint, ClientPlatform, DiscoveryTxt, DiscoveryTxtError,
    MAX_INSTANCE_LABEL_BYTES, MDNS_SERVICE_TYPE, PairingMode, ServerPlatform, TransportProtocol,
    mdns_host_name, mdns_instance_name, tls_server_name,
};
pub use icon::IconName;
pub use ids::{
    ActionId, ClientId, ClientToken, PairingPin, ProfileId, RequestId, RunId, ServerId, SessionId,
};
pub use profile::{
    Appearance, GridLayout, GridLayoutError, GridPreset, KeyAppearance, KeyBackgroundAnimation,
    KeyBackgroundImage, KeyBinding, KeyPlacement, KeyRole, KeyTextAlign, KeyTextFont, KeyTextSize,
    KeyTextVAlign, LayoutOptions, MAX_GRID_DIMENSION, MAX_KEYS_PER_PROFILE, MAX_LAYOUT_GAP,
    MAX_LAYOUT_WEIGHT, MAX_PROFILE_BUNDLE_BYTES, MAX_PROFILES_PER_BUNDLE, PROFILE_SCHEMA_VERSION,
    Profile, ProfileBundle, ProfileBundleError, ProfileError, ProfileFormat, ProfileTheme,
    SwiperAxis, SwiperConfig, SwiperTarget,
};
pub use text::{
    ColorHex, DisplayName, KeyLabel, ProfileName, SlotIndex, StateRevision, TextError, TimestampMs,
};
pub use wire::{
    ALPN, ALPN_V6, ALPN_V7, ALPN_V8, ALPN_V9, ClientInfo, ClientRequest, ErrorCode,
    ExecuteDisposition, FrameError, MAX_ERROR_MESSAGE_CHARS, MAX_FRAME_BYTES, PROTOCOL_VERSION,
    ProfileImportMode, ProfilesState, ReplyFrame, RequestFrame, RpcError, SUPPORTED_ALPNS,
    SUPPORTED_PROTOCOL_VERSIONS, ServerEvent, ServerInfo, ServerReply, ShutdownReason,
    alpn_for_protocol_version, decode_frame, decode_payload, encode_frame,
    is_supported_protocol_version, protocol_version_for_alpn, sanitize_message,
    supported_protocol_versions_label, supports_key_animations, supports_layout_geometry,
    supports_none_options, supports_repeat_actions, validate_catalog, validate_frame_length,
};
