//! IPC DTOs and conversions: the anti-corruption layer between the typed
//! client-core domain and the TypeScript UI.
//!
//! Design rules:
//! * DTOs are narrow, JSON-friendly view models with strongly typed enums.
//! * IDs are strings; ordering/state numbers are integers.
//! * **No secrets**: bearer tokens and pairing PINs never appear here. The UI
//!   sends a PIN through `submit_pairing_pin` and receives only pairing state.
//! * Protocol newtypes are converted at this boundary, so `specta::Type` never
//!   needs to be derived on shared protocol types.

use std::{str::FromStr, time::SystemTime, time::UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use specta::Type;
use streamdeck_client_core::{
    ActionFeedback, ConnectionPhase, CoreError, CoreSnapshot, FlashKind, ImportMode, ImportReport,
    KeyUnavailableReason, KeyView, PairingPhase, ServerEntry, ServerList, SupervisorView,
    TrustState,
};
use streamdeck_protocol::{
    ActionCatalog, ActionId, Appearance, ColorHex, ConcurrencyPolicy, CustomAction,
    CustomActionStep, DisplayName, ExecutionOutcome, FeedbackMode, GridLayout, IconName,
    KeyAnimation, KeyAppearance, KeyBinding, KeyLabel, KeyPlacement, KeyRole, LayoutOptions,
    Profile, ProfileBundle, ProfileId, ProfileName, ProfileTheme, ScriptLanguage, ServerPlatform,
    SlotIndex, StateSnapshot, SwiperAxis, SwiperConfig, SwiperTarget,
};

/// Structured IPC error returned by every fallible command.
#[derive(Clone, Debug, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
pub struct IpcError {
    /// Stable machine-readable category (`not_connected`, `invalid_input`, ...).
    pub code: String,
    /// Bounded, user-presentable message.
    pub message: String,
}

impl IpcError {
    /// Build an error from a code and message.
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    /// Invalid caller input.
    #[must_use]
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_input", message)
    }
}

impl From<CoreError> for IpcError {
    fn from(error: CoreError) -> Self {
        let code = match &error {
            CoreError::Store(_) => "store",
            CoreError::Profile(_) => "profile",
            CoreError::Transport(_) => "transport",
            CoreError::Discovery(_) => "discovery",
            CoreError::NotConnected => "not_connected",
            CoreError::UnknownAction => "unknown_action",
            CoreError::ActionDisabled => "action_disabled",
            CoreError::ActionBusy => "action_busy",
            CoreError::PairingNotActive => "pairing_not_active",
            CoreError::InvalidPin(_) => "invalid_pin",
            CoreError::NotFound(_) => "not_found",
            CoreError::Rejected(_) => "rejected",
            CoreError::InvalidInput(_) => "invalid_input",
            CoreError::Internal(_) => "internal",
        };
        Self::new(code, error.to_string())
    }
}

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

/// Connection phase union.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionPhaseDto {
    /// Disconnected.
    Disconnected,
    /// Connecting / QUIC handshake.
    Connecting,
    /// Hello/token authentication.
    Authenticating,
    /// Pairing flow active.
    Pairing,
    /// Syncing snapshot.
    Syncing,
    /// Connected and authenticated.
    Connected,
    /// Reconnecting with backoff.
    Reconnecting,
    /// Non-retryable error.
    Error,
}

/// Pairing sub-state union.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PairingPhaseDto {
    /// Not pairing.
    Idle,
    /// PIN required.
    PinRequired,
    /// Waiting for approval on the PC.
    AwaitingApproval,
    /// Last attempt failed; retry allowed.
    Failed,
}

/// Trust state of a discovered server relative to stored pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TrustDto {
    /// Never paired.
    Unpaired,
    /// Pinned fingerprint matches.
    Paired,
    /// Pinned fingerprint no longer matches (blocks auto-connect).
    FingerprintChanged,
    /// Same server ID advertised with multiple fingerprints.
    Conflict,
}

/// Server pairing mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PairingModeDto {
    /// PIN pairing.
    Pin,
    /// Pairing disabled (trusted LAN).
    Disabled,
}

/// Server OS family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ServerPlatformDto {
    /// Windows.
    Windows,
    /// Linux.
    Linux,
    /// macOS.
    Macos,
    /// Other/unknown.
    Other,
}

/// Action feedback mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackModeDto {
    /// Momentary flash only.
    Momentary,
    /// Persistent toggle illumination.
    Toggle,
    /// No flash or persistent indicator.
    None,
}

/// Visual animation preset for keys bound to a custom action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KeyAnimationDto {
    /// Signature 3D tilt and accent flash.
    #[default]
    Classic,
    /// Springy 3D hop.
    Bounce,
    /// Full 3D card flip.
    Flip,
    /// Neon heartbeat pulse.
    Pulse,
    /// Glossy light sweep.
    Shine,
    /// Expanding shockwave rings.
    Ripple,
    /// No key press or completion animation.
    None,
}

/// Inline script language for app-authored actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ScriptLanguageDto {
    /// Python 3.
    Python,
    /// Windows PowerShell.
    Powershell,
    /// POSIX sh.
    Sh,
    /// bash.
    Bash,
    /// PowerShell 7.
    Pwsh,
}

/// Concurrency policy for a custom action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ConcurrencyDto {
    /// Reject while running.
    Drop,
    /// Queue one follow-up run.
    Queue,
    /// Cancel the active run and start the new one.
    CancelPrevious,
    /// Allow overlapping runs (not with toggle feedback).
    Parallel,
}

/// Transient key flash kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKindDto {
    /// Success.
    Success,
    /// Failure.
    Error,
    /// Cancelled.
    Cancelled,
}

/// Why a key is currently not executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum UnavailableReasonDto {
    /// Offline / not connected.
    Offline,
    /// Bound action is not in the connected catalog.
    NotOnServer,
    /// Action exists but is disabled.
    Disabled,
    /// Label-only placeholder tile.
    Placeholder,
}

/// Profile theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ThemeDto {
    /// Deep navy/charcoal.
    Midnight,
    /// Neutral slate.
    Slate,
    /// Light theme.
    Daylight,
}

/// Import policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ImportModeDto {
    /// Replace matching IDs, append new profiles.
    Merge,
    /// Replace the whole profile set.
    Replace,
}

/// Convert the DTO import mode into the client-core mode.
#[must_use]
pub fn import_mode(value: ImportModeDto) -> ImportMode {
    match value {
        ImportModeDto::Merge => ImportMode::Merge,
        ImportModeDto::Replace => ImportMode::Replace,
    }
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

/// Grid geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GridLayoutDto {
    /// Columns (1..=8).
    pub columns: u8,
    /// Rows (1..=8).
    pub rows: u8,
}

/// Semantic role of a key tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KeyRoleDto {
    /// Executable key or action slot.
    Key,
    /// Named decorative controller tile.
    Controller,
    /// Interactive volume/brightness swiper.
    Swiper,
}

/// Explicit grid rectangle for one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct KeyPlacementDto {
    /// Zero-based starting column.
    pub column: u8,
    /// Zero-based starting row.
    pub row: u8,
    /// Number of columns covered.
    pub column_span: u8,
    /// Number of rows covered.
    pub row_span: u8,
}

/// System value controlled by a swiper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SwiperTargetDto {
    /// Output volume.
    Volume,
    /// Display brightness.
    Brightness,
}

/// Drag direction of a swiper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SwiperAxisDto {
    /// Drag up/down.
    Vertical,
    /// Drag left/right.
    Horizontal,
}

/// Swiper target and drag axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct SwiperConfigDto {
    /// System value to change.
    pub target: SwiperTargetDto,
    /// Drag direction.
    pub axis: SwiperAxisDto,
}

impl Default for SwiperConfigDto {
    fn default() -> Self {
        Self {
            target: SwiperTargetDto::Volume,
            axis: SwiperAxisDto::Vertical,
        }
    }
}

/// Custom row heights, column widths, and cell gap.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutOptionsDto {
    /// Relative height weight per row.
    pub row_heights: Vec<u8>,
    /// Relative width weight per column.
    pub column_widths: Vec<u8>,
    /// Gap between cells in CSS pixels.
    pub gap: u8,
}

/// Appearance settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceDto {
    /// Theme family.
    pub theme: ThemeDto,
    /// Optional accent `#rrggbb`.
    pub accent: Option<String>,
}

/// One key binding in the editor representation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileKeyDto {
    /// Zero-based row-major slot.
    pub slot: u16,
    /// Bound action ID, if any.
    pub action_id: Option<String>,
    /// Label override.
    pub label: Option<String>,
    /// Icon override (kebab-case vocabulary name).
    pub icon: Option<String>,
    /// Accent color override `#rrggbb`.
    pub color: Option<String>,
    /// Background, typography, and label-placement overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<KeyAppearanceDto>,
    /// Explicit grid rectangle; absent uses the legacy row-major slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<KeyPlacementDto>,
    /// Semantic role; omitted means a normal key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<KeyRoleDto>,
    /// Target and drag axis for interactive swipers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swiper: Option<SwiperConfigDto>,
}

/// Optional background, typography, and label-placement overrides for one key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct KeyAppearanceDto {
    /// Solid background color `#rrggbb`.
    pub background_color: Option<String>,
    /// Background artwork preset name.
    pub background_image: Option<String>,
    /// Background motion preset name.
    pub background_animation: Option<String>,
    /// Label color `#rrggbb`.
    pub text_color: Option<String>,
    /// Label font preset name.
    pub text_font: Option<String>,
    /// Label size preset name.
    pub text_size: Option<String>,
    /// Horizontal label alignment.
    pub text_align: Option<String>,
    /// Vertical label placement.
    pub text_valign: Option<String>,
}

/// Editable profile document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDto {
    /// Profile UUID string.
    pub id: String,
    /// Profile name.
    pub name: String,
    /// Grid geometry.
    pub layout: GridLayoutDto,
    /// Sparse bound keys.
    pub keys: Vec<ProfileKeyDto>,
    /// Appearance.
    pub appearance: AppearanceDto,
    /// Custom row heights, column widths, and cell gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_options: Option<LayoutOptionsDto>,
}

/// Profile summary for lists/switchers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummaryDto {
    /// Profile UUID string.
    pub id: String,
    /// Profile name.
    pub name: String,
    /// Grid geometry.
    pub layout: GridLayoutDto,
    /// Number of bound keys.
    pub key_count: u32,
    /// True if this is the effective active profile.
    pub active: bool,
}

/// Key presentation for a running Wait step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum WaitStyleDto {
    /// Remaining whole seconds.
    Number,
    /// Circular draining ring with the number in the middle.
    Ring,
    /// Thin draining bar while the normal icon stays visible.
    Bar,
    /// Pulsing icon while waiting.
    Pulse,
    /// No countdown decoration.
    None,
}

impl From<streamdeck_protocol::WaitStyle> for WaitStyleDto {
    fn from(value: streamdeck_protocol::WaitStyle) -> Self {
        match value {
            streamdeck_protocol::WaitStyle::Number => Self::Number,
            streamdeck_protocol::WaitStyle::Ring => Self::Ring,
            streamdeck_protocol::WaitStyle::Bar => Self::Bar,
            streamdeck_protocol::WaitStyle::Pulse => Self::Pulse,
            streamdeck_protocol::WaitStyle::None => Self::None,
        }
    }
}

impl From<WaitStyleDto> for streamdeck_protocol::WaitStyle {
    fn from(value: WaitStyleDto) -> Self {
        match value {
            WaitStyleDto::Number => Self::Number,
            WaitStyleDto::Ring => Self::Ring,
            WaitStyleDto::Bar => Self::Bar,
            WaitStyleDto::Pulse => Self::Pulse,
            WaitStyleDto::None => Self::None,
        }
    }
}

/// One step of an app-authored custom action (editor/wire DTO).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CustomActionStepDto {
    /// Inline script source.
    Script {
        /// Interpreter family.
        language: ScriptLanguageDto,
        /// Inline source code.
        code: String,
        /// Optional timeout in milliseconds.
        #[serde(rename = "timeoutMs", default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u64>,
        /// Delay after the step.
        #[serde(rename = "delayMs", default)]
        delay_ms: u64,
    },
    /// Tap a key chord.
    Hotkey {
        /// Chord string.
        key: String,
        /// Delay after the step.
        #[serde(rename = "delayMs", default)]
        delay_ms: u64,
    },
    /// Type literal text.
    Text {
        /// Text to type.
        text: String,
        /// Delay after the step.
        #[serde(rename = "delayMs", default)]
        delay_ms: u64,
    },
    /// Open a website.
    OpenUrl {
        /// HTTP(S) URL.
        url: String,
        /// Delay after the step.
        #[serde(rename = "delayMs", default)]
        delay_ms: u64,
    },
    /// Open an application/file.
    Launch {
        /// Target executable/application/document.
        target: String,
        /// Fixed arguments.
        #[serde(default)]
        args: Vec<String>,
        /// Delay after the step.
        #[serde(rename = "delayMs", default)]
        delay_ms: u64,
    },
    /// Wait for a duration.
    Wait {
        /// Duration in milliseconds.
        ms: u64,
        /// Countdown presentation; omitted for the original number display.
        #[serde(rename = "style", default, skip_serializing_if = "Option::is_none")]
        style: Option<WaitStyleDto>,
    },
    /// Switch the shared active profile.
    SwitchProfile {
        /// Target profile ID.
        #[serde(rename = "profileId")]
        profile_id: String,
        /// Delay after the step.
        #[serde(rename = "delayMs", default)]
        delay_ms: u64,
    },
    /// Open a folder page (navigation-only).
    Folder {
        /// Folder page profile ID.
        #[serde(rename = "profileId")]
        profile_id: String,
    },
}

/// App-authored action with inline scripts/steps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CustomActionDto {
    /// Stable action ID.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Default icon.
    pub icon: String,
    /// Optional default color `#rrggbb`.
    pub color: Option<String>,
    /// Feedback mode.
    pub feedback: FeedbackModeDto,
    /// Key animation preset. Missing from older local state defaults to classic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<KeyAnimationDto>,
    /// Initial toggle state.
    pub initial_active: bool,
    /// Concurrency policy.
    pub concurrency: ConcurrencyDto,
    /// Repeat interval after each completed run; omitted when not repeating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_after_ms: Option<u64>,
    /// Ordered steps.
    pub steps: Vec<CustomActionStepDto>,
}

/// Import report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportReportDto {
    /// Applied mode.
    pub mode: String,
    /// Profiles added.
    pub added: u32,
    /// Profiles replaced by ID.
    pub replaced: u32,
    /// Total profiles after import.
    pub total: u32,
}

// ---------------------------------------------------------------------------
// Servers / connection / pairing
// ---------------------------------------------------------------------------

/// Discovered server card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerDto {
    /// Server UUID string.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Server OS badge.
    pub platform: ServerPlatformDto,
    /// Advertised protocol version.
    pub protocol_version: u16,
    /// Pairing mode advertised in TXT.
    pub pairing: PairingModeDto,
    /// Full SHA-256 certificate fingerprint (public, advertised in TXT).
    pub fingerprint: String,
    /// First 8 hex characters for compact display.
    pub fingerprint_short: String,
    /// Candidate addresses (IPv4 first).
    pub addresses: Vec<String>,
    /// QUIC port.
    pub port: u16,
    /// Human instance label.
    pub instance_label: String,
    /// Online after the removal grace period.
    pub online: bool,
    /// Last seen Unix ms.
    pub last_seen_ms: u64,
    /// Whether a stored pin exists.
    pub paired: bool,
    /// Trust state.
    pub trust: TrustDto,
    /// Multiple fingerprints observed for this server ID.
    pub fingerprint_conflict: bool,
    /// Last active profile for this server, if any.
    pub last_active_profile: Option<String>,
}

/// Incompatible service entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct IncompatibleServerDto {
    /// DNS-SD instance label (if parseable).
    pub instance_label: String,
    /// Server ID (if parseable).
    pub server_id: Option<String>,
    /// Protocol version advertised by a parsed TXT record, when known.
    pub protocol_version: Option<u16>,
    /// Why it cannot be used.
    pub reason: String,
}

/// Discovery list payload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerListDto {
    /// Discovered servers.
    pub servers: Vec<ServerDto>,
    /// Incompatible services.
    pub incompatible_servers: Vec<IncompatibleServerDto>,
}

/// Connection status banner data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatusDto {
    /// Phase union.
    pub phase: ConnectionPhaseDto,
    /// Selected/connected server ID.
    pub server_id: Option<String>,
    /// Server display name.
    pub server_name: Option<String>,
    /// Server app version reported in the authenticated Hello/server-info event.
    /// Clients use this as an update hint when the GitHub API is rate-limited.
    pub server_version: Option<String>,
    /// Script interpreters the connected server reported as available.
    /// `None` means an older server omitted the capability.
    pub available_script_languages: Option<Vec<ScriptLanguageDto>>,
    /// Status/diagnostic message.
    pub message: Option<String>,
    /// Reconnect attempt counter.
    pub attempt: u32,
    /// Next reconnect delay, if known.
    pub reconnect_in_ms: Option<u64>,
    /// Last ping RTT.
    pub rtt_ms: Option<u64>,
}

/// Pairing modal data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PairingDto {
    /// Pairing phase.
    pub phase: PairingPhaseDto,
    /// Guidance or failure message.
    pub message: Option<String>,
    /// Server being paired.
    pub server_id: Option<String>,
    /// Server display name.
    pub server_name: Option<String>,
}

/// Client identity for diagnostics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ClientDto {
    /// Client UUID string.
    pub id: String,
    /// Device display name.
    pub name: String,
    /// Platform label.
    pub platform: String,
    /// App version.
    pub app_version: String,
}

/// Discovery status for banners.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryStatusDto {
    /// mDNS browser started.
    pub active: bool,
    /// Startup error, if any.
    pub error: Option<String>,
    /// Wi-Fi-only interface policy (Android).
    pub wifi_only: bool,
}

// ---------------------------------------------------------------------------
// Catalog / state / deck
// ---------------------------------------------------------------------------

/// Action catalog entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActionDto {
    /// Action ID.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Default icon name.
    pub icon: String,
    /// Optional default color.
    pub color: Option<String>,
    /// Feedback mode.
    pub feedback: FeedbackModeDto,
    /// Whether the action can run.
    pub enabled: bool,
}

/// Action catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDto {
    /// Actions in catalog order.
    pub actions: Vec<ActionDto>,
}

/// Authoritative action state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ActionStateDto {
    /// Action ID.
    pub action_id: String,
    /// Persistent toggle illumination.
    pub active: bool,
    /// At least one run in progress.
    pub running: bool,
    /// Last state mutation Unix ms.
    pub updated_at_ms: u64,
}

/// Catalog + state command payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStateDto {
    /// Connected server ID.
    pub server_id: Option<String>,
    /// Whether the session is connected.
    pub connected: bool,
    /// Catalog (only while connected).
    pub catalog: Option<CatalogDto>,
    /// Authoritative state revision.
    pub revision: u64,
    /// Authoritative action states.
    pub states: Vec<ActionStateDto>,
}

/// One rendered deck key with effective state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeckKeyDto {
    /// Row-major slot.
    pub slot: u16,
    /// Bound action, if any.
    pub action_id: Option<String>,
    /// Effective label.
    pub label: String,
    /// Effective icon name.
    pub icon: String,
    /// Effective accent color.
    pub color: Option<String>,
    /// Whether tapping sends Execute.
    pub executable: bool,
    /// Why the key is not executable.
    pub unavailable_reason: Option<UnavailableReasonDto>,
    /// Persistent toggle illumination.
    pub active: bool,
    /// Running (authoritative or optimistic).
    pub running: bool,
    /// Local optimistic in-flight.
    pub pending: bool,
    /// Feedback mode from the catalog.
    pub feedback: Option<FeedbackModeDto>,
    /// Current flash.
    pub flash: Option<FeedbackKindDto>,
    /// Action description for tooltips.
    pub description: Option<String>,
    /// Seconds remaining on an active wait/delay; UI shows this in place of the icon.
    pub countdown_seconds: Option<u32>,
    /// Total wait duration in milliseconds, for progress rings/bars.
    pub countdown_total_ms: Option<u32>,
    /// Presentation style selected by the active Wait step.
    pub countdown_style: Option<WaitStyleDto>,
    /// Background, typography, and label-placement overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<KeyAppearanceDto>,
    /// Explicit grid rectangle; absent uses the row-major slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<KeyPlacementDto>,
    /// Semantic role; omitted means a normal key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<KeyRoleDto>,
    /// Target and drag axis for interactive swipers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swiper: Option<SwiperConfigDto>,
}

/// Deck view: active profile geometry + keys + live state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeckDto {
    /// Connected (or selected) server ID.
    pub server_id: Option<String>,
    /// Active profile ID.
    pub profile_id: Option<String>,
    /// Active profile name.
    pub profile_name: Option<String>,
    /// Grid geometry.
    pub layout: GridLayoutDto,
    /// Custom row heights, column widths, and cell gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_options: Option<LayoutOptionsDto>,
    /// Bound keys with effective state.
    pub keys: Vec<DeckKeyDto>,
    /// Authoritative state revision.
    pub revision: u64,
    /// Whether the session is connected.
    pub connected: bool,
}

/// One installed application offered by the PC's app picker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationDto {
    /// Display name.
    pub name: String,
    /// Executable/launch target.
    pub path: String,
    /// Fixed launch arguments.
    pub args: Vec<String>,
}

/// One installed application's extracted icon (PNG data URL).
///
/// Returned by the separate `get_application_icons` command rather than
/// embedded in [`AppSnapshotDto`], so event-driven snapshot refreshes stay small
/// (the icon set only changes when the PC's application list changes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationIconDto {
    /// Display name.
    pub name: String,
    /// Executable/launch target.
    pub path: String,
    /// Fixed launch arguments.
    pub args: Vec<String>,
    /// `data:image/png;base64,...` icon extracted on the server's OS.
    pub icon: String,
}

/// One OS-level action advertised by the connected PC (shutdown, sleep, ...).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SystemActionDto {
    /// Stable identifier, e.g. `os.shutdown`.
    pub id: String,
    /// Display name, e.g. `Shut down`.
    pub name: String,
    /// Optional explanation/tooltip.
    pub description: Option<String>,
    /// Protocol icon name, e.g. `power`.
    pub icon: String,
    /// Executable/launch target.
    pub target: String,
    /// Fixed launch arguments.
    pub args: Vec<String>,
}

/// One signed-in local OS user account advertised by the connected PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UserAccountDto {
    /// Account name.
    pub name: String,
    /// Session ID used to switch to this account's signed-in session.
    pub session_id: u32,
    /// Session state (`Active`, `Disc`, ...).
    pub session_state: String,
}

/// Full app snapshot (the single source of truth for the UI on mount/refresh).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshotDto {
    /// Connection/pairing status.
    pub connection: ConnectionStatusDto,
    /// Pairing modal data.
    pub pairing: PairingDto,
    /// Discovered servers.
    pub servers: Vec<ServerDto>,
    /// Incompatible services.
    pub incompatible_servers: Vec<IncompatibleServerDto>,
    /// Connected catalog (None while offline).
    pub catalog: Option<CatalogDto>,
    /// Active deck view.
    pub deck: Option<DeckDto>,
    /// Live key views for every profile, including folder pages.
    pub profile_decks: Vec<DeckDto>,
    /// Applications installed on the connected PC (editor app picker).
    pub applications: Vec<ApplicationDto>,
    /// OS-level actions advertised by the connected PC (shutdown, sleep, ...).
    pub system_actions: Vec<SystemActionDto>,
    /// Local user accounts advertised by the connected PC (switch keys).
    pub user_accounts: Vec<UserAccountDto>,
    /// Profile summaries.
    pub profiles: Vec<ProfileSummaryDto>,
    /// App-authored actions (inline scripts and typed steps).
    pub custom_actions: Vec<CustomActionDto>,
    /// Older cached pages/actions offered for explicit one-time import after
    /// connecting to a fresh server. `null` when there is no pending offer.
    pub pending_profile_import: Option<PendingProfileImportDto>,
    /// Effective active profile ID.
    pub active_profile_id: Option<String>,
    /// Client identity.
    pub client: ClientDto,
    /// Discovery status.
    pub discovery: DiscoveryStatusDto,
    /// Selected server ID.
    pub selected_server_id: Option<String>,
    /// Last explicitly selected server.
    pub last_server_id: Option<String>,
}

/// Summary of cached older pages preserved for an explicit import offer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PendingProfileImportDto {
    /// Number of older profiles that can be imported.
    pub profile_count: u32,
    /// Number of custom actions/scripts included in the offer.
    pub custom_action_count: u32,
}

/// Ping command result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PingDto {
    /// Round-trip time in ms.
    pub rtt_ms: u64,
}

// ---------------------------------------------------------------------------
// Event payloads (tauri-specta typed events)
// ---------------------------------------------------------------------------

/// Emitted when discovery list, trust, or online state changes.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct ServersChangedEvent {
    /// Current server list.
    pub servers: Vec<ServerDto>,
    /// Incompatible services.
    pub incompatible_servers: Vec<IncompatibleServerDto>,
}

/// Emitted when connection or pairing phase changes.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionChangedEvent {
    /// Connection status.
    pub connection: ConnectionStatusDto,
    /// Pairing state.
    pub pairing: PairingDto,
}

/// Emitted when the connected action catalog changes.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct CatalogChangedEvent {
    /// Connected catalog, or null while offline.
    pub catalog: Option<CatalogDto>,
    /// Connected server ID.
    pub server_id: Option<String>,
}

/// Emitted when deck keys / action state / flashes change.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct DeckStateChangedEvent {
    /// Current deck view.
    pub deck: Option<DeckDto>,
}

/// Emitted when an execution finishes (or fails locally).
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct ActionFeedbackEvent {
    /// Action ID.
    pub action_id: String,
    /// Local request ID, if known.
    pub request_id: Option<String>,
    /// Server run ID, if admitted.
    pub run_id: Option<String>,
    /// Terminal outcome.
    pub outcome: ExecutionOutcomeDto,
    /// Server-reported duration, or 0 for local failures.
    pub duration_ms: u64,
}

/// Terminal outcome union.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ExecutionOutcomeDto {
    /// Completed successfully.
    Succeeded,
    /// Failed with a bounded server-authored message.
    Failed {
        /// Failure summary.
        message: String,
    },
    /// Cancelled.
    Cancelled,
}

/// Emitted when pairing state changes.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct PairingChangedEvent {
    /// Pairing state.
    pub pairing: PairingDto,
}

/// Emitted when profiles or the active profile change.
#[derive(Clone, Debug, Serialize, Deserialize, Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesChangedEvent {
    /// Profile summaries.
    pub profiles: Vec<ProfileSummaryDto>,
    /// Effective active profile.
    pub active_profile_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Conversions from domain types
// ---------------------------------------------------------------------------

fn icon_name(icon: IconName) -> String {
    serde_json::to_value(icon)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "command".to_owned())
}

fn parse_icon(value: &str) -> Result<IconName, IpcError> {
    serde_json::from_value::<IconName>(serde_json::Value::String(value.to_owned()))
        .map_err(|_| IpcError::invalid(format!("unknown icon {value:?}")))
}

fn feedback_mode(mode: FeedbackMode) -> FeedbackModeDto {
    match mode {
        FeedbackMode::Momentary => FeedbackModeDto::Momentary,
        FeedbackMode::Toggle => FeedbackModeDto::Toggle,
        FeedbackMode::None => FeedbackModeDto::None,
    }
}

fn key_animation_dto(animation: KeyAnimation) -> KeyAnimationDto {
    match animation {
        KeyAnimation::Classic => KeyAnimationDto::Classic,
        KeyAnimation::Bounce => KeyAnimationDto::Bounce,
        KeyAnimation::Flip => KeyAnimationDto::Flip,
        KeyAnimation::Pulse => KeyAnimationDto::Pulse,
        KeyAnimation::Shine => KeyAnimationDto::Shine,
        KeyAnimation::Ripple => KeyAnimationDto::Ripple,
        KeyAnimation::None => KeyAnimationDto::None,
    }
}

fn key_animation_from_dto(animation: KeyAnimationDto) -> KeyAnimation {
    match animation {
        KeyAnimationDto::Classic => KeyAnimation::Classic,
        KeyAnimationDto::Bounce => KeyAnimation::Bounce,
        KeyAnimationDto::Flip => KeyAnimation::Flip,
        KeyAnimationDto::Pulse => KeyAnimation::Pulse,
        KeyAnimationDto::Shine => KeyAnimation::Shine,
        KeyAnimationDto::Ripple => KeyAnimation::Ripple,
        KeyAnimationDto::None => KeyAnimation::None,
    }
}

fn flash_kind(kind: FlashKind) -> FeedbackKindDto {
    match kind {
        FlashKind::Success => FeedbackKindDto::Success,
        FlashKind::Error => FeedbackKindDto::Error,
        FlashKind::Cancelled => FeedbackKindDto::Cancelled,
    }
}

fn unavailable_reason(reason: KeyUnavailableReason) -> UnavailableReasonDto {
    match reason {
        KeyUnavailableReason::Offline => UnavailableReasonDto::Offline,
        KeyUnavailableReason::NotOnServer => UnavailableReasonDto::NotOnServer,
        KeyUnavailableReason::Disabled => UnavailableReasonDto::Disabled,
        KeyUnavailableReason::Placeholder => UnavailableReasonDto::Placeholder,
    }
}

fn connection_phase(phase: ConnectionPhase) -> ConnectionPhaseDto {
    match phase {
        ConnectionPhase::Disconnected => ConnectionPhaseDto::Disconnected,
        ConnectionPhase::Connecting => ConnectionPhaseDto::Connecting,
        ConnectionPhase::Authenticating => ConnectionPhaseDto::Authenticating,
        ConnectionPhase::Pairing => ConnectionPhaseDto::Pairing,
        ConnectionPhase::Syncing => ConnectionPhaseDto::Syncing,
        ConnectionPhase::Connected => ConnectionPhaseDto::Connected,
        ConnectionPhase::Reconnecting => ConnectionPhaseDto::Reconnecting,
        ConnectionPhase::Error => ConnectionPhaseDto::Error,
    }
}

fn pairing_phase(phase: PairingPhase) -> PairingPhaseDto {
    match phase {
        PairingPhase::Idle => PairingPhaseDto::Idle,
        PairingPhase::PinRequired => PairingPhaseDto::PinRequired,
        PairingPhase::AwaitingApproval => PairingPhaseDto::AwaitingApproval,
        PairingPhase::Failed => PairingPhaseDto::Failed,
    }
}

fn trust_state(trust: TrustState) -> TrustDto {
    match trust {
        TrustState::Unpaired => TrustDto::Unpaired,
        TrustState::Paired => TrustDto::Paired,
        TrustState::FingerprintChanged => TrustDto::FingerprintChanged,
        TrustState::Conflict => TrustDto::Conflict,
    }
}

fn server_platform(platform: ServerPlatform) -> ServerPlatformDto {
    match platform {
        ServerPlatform::Windows => ServerPlatformDto::Windows,
        ServerPlatform::Linux => ServerPlatformDto::Linux,
        ServerPlatform::Macos => ServerPlatformDto::Macos,
        ServerPlatform::Other => ServerPlatformDto::Other,
    }
}

fn pairing_mode(mode: streamdeck_protocol::PairingMode) -> PairingModeDto {
    match mode {
        streamdeck_protocol::PairingMode::Pin => PairingModeDto::Pin,
        streamdeck_protocol::PairingMode::Disabled => PairingModeDto::Disabled,
    }
}

fn theme(theme: ProfileTheme) -> ThemeDto {
    match theme {
        ProfileTheme::Midnight => ThemeDto::Midnight,
        ProfileTheme::Slate => ThemeDto::Slate,
        ProfileTheme::Daylight => ThemeDto::Daylight,
    }
}

impl From<&ServerEntry> for ServerDto {
    fn from(entry: &ServerEntry) -> Self {
        let fingerprint = entry.fingerprint.to_hex();
        let short: String = fingerprint.chars().take(8).collect();
        Self {
            id: entry.server_id.to_string(),
            name: entry.name.to_string(),
            platform: server_platform(entry.platform),
            protocol_version: entry.protocol_version,
            pairing: pairing_mode(entry.pairing),
            fingerprint,
            fingerprint_short: short,
            addresses: entry.addresses.iter().map(ToString::to_string).collect(),
            port: entry.port,
            instance_label: entry.instance_label.clone(),
            online: entry.online,
            last_seen_ms: entry.last_seen_ms,
            paired: entry.paired,
            trust: trust_state(entry.trust),
            fingerprint_conflict: entry.fingerprint_conflict,
            last_active_profile: entry.last_active_profile.map(|id| id.to_string()),
        }
    }
}

/// Convert a discovery list.
#[must_use]
pub fn server_list_dto(list: &ServerList) -> ServerListDto {
    ServerListDto {
        servers: list.servers.iter().map(ServerDto::from).collect(),
        incompatible_servers: list
            .incompatible
            .iter()
            .map(|entry| IncompatibleServerDto {
                instance_label: entry.instance_label.clone(),
                server_id: entry.server_id.map(|id| id.to_string()),
                protocol_version: entry.protocol_version,
                reason: entry.reason.clone(),
            })
            .collect(),
    }
}

/// Convert a catalog.
#[must_use]
pub fn catalog_dto(catalog: &ActionCatalog) -> CatalogDto {
    CatalogDto {
        actions: catalog
            .actions
            .iter()
            .map(|action| ActionDto {
                id: action.id.to_string(),
                name: action.name.to_string(),
                description: action.description.clone(),
                icon: icon_name(action.icon),
                color: action.color.as_ref().map(|color| color.as_str().to_owned()),
                feedback: feedback_mode(action.feedback),
                enabled: action.enabled,
            })
            .collect(),
    }
}

fn enum_field_name<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn key_appearance_dto(appearance: &KeyAppearance) -> KeyAppearanceDto {
    KeyAppearanceDto {
        background_color: appearance
            .background_color
            .as_ref()
            .map(|color| color.as_str().to_owned()),
        background_image: appearance.background_image.as_ref().map(enum_field_name),
        background_animation: appearance
            .background_animation
            .as_ref()
            .map(enum_field_name),
        text_color: appearance
            .text_color
            .as_ref()
            .map(|color| color.as_str().to_owned()),
        text_font: appearance.text_font.as_ref().map(enum_field_name),
        text_size: appearance.text_size.as_ref().map(enum_field_name),
        text_align: appearance.text_align.as_ref().map(enum_field_name),
        text_valign: appearance.text_valign.as_ref().map(enum_field_name),
    }
}

fn appearance_color(value: Option<String>, field: &str) -> Result<Option<ColorHex>, IpcError> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            ColorHex::new(value.to_owned())
                .map_err(|error| IpcError::invalid(format!("{field} {value:?}: {error}")))
        })
        .transpose()
}

fn appearance_enum<T: serde::de::DeserializeOwned>(
    value: Option<String>,
    field: &str,
) -> Result<Option<T>, IpcError> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            serde_json::from_value::<T>(serde_json::Value::String(value.to_owned()))
                .map_err(|_| IpcError::invalid(format!("{field}: unknown value {value:?}")))
        })
        .transpose()
}

fn key_appearance_from_dto(dto: KeyAppearanceDto) -> Result<KeyAppearance, IpcError> {
    Ok(KeyAppearance {
        background_color: appearance_color(dto.background_color, "background color")?,
        background_image: appearance_enum(dto.background_image, "background image")?,
        background_animation: appearance_enum(dto.background_animation, "background animation")?,
        text_color: appearance_color(dto.text_color, "text color")?,
        text_font: appearance_enum(dto.text_font, "text font")?,
        text_size: appearance_enum(dto.text_size, "text size")?,
        text_align: appearance_enum(dto.text_align, "text align")?,
        text_valign: appearance_enum(dto.text_valign, "text valign")?,
    })
}

impl From<&Profile> for ProfileDto {
    fn from(profile: &Profile) -> Self {
        Self {
            id: profile.id.to_string(),
            name: profile.name.to_string(),
            layout: GridLayoutDto {
                columns: profile.layout.columns(),
                rows: profile.layout.rows(),
            },
            keys: profile
                .keys
                .iter()
                .map(|binding| ProfileKeyDto {
                    slot: binding.slot.get(),
                    action_id: binding.action_id.as_ref().map(ToString::to_string),
                    label: binding
                        .label
                        .as_ref()
                        .map(|label| label.as_str().to_owned()),
                    icon: binding.icon.map(icon_name),
                    color: binding
                        .color
                        .as_ref()
                        .map(|color| color.as_str().to_owned()),
                    appearance: binding
                        .appearance
                        .as_ref()
                        .filter(|appearance| !appearance.is_empty())
                        .map(key_appearance_dto),
                    placement: binding.placement.map(key_placement_dto),
                    role: (!binding.role.is_default()).then(|| key_role_dto(binding.role)),
                    swiper: binding.swiper.map(swiper_dto),
                })
                .collect(),
            appearance: AppearanceDto {
                theme: theme(profile.appearance.theme),
                accent: profile
                    .appearance
                    .accent
                    .as_ref()
                    .map(|color| color.as_str().to_owned()),
            },
            layout_options: profile.layout_options.as_ref().map(layout_options_dto),
        }
    }
}

fn key_role_dto(role: KeyRole) -> KeyRoleDto {
    match role {
        KeyRole::Key => KeyRoleDto::Key,
        KeyRole::Controller => KeyRoleDto::Controller,
        KeyRole::Swiper => KeyRoleDto::Swiper,
    }
}

fn key_role_from_dto(role: KeyRoleDto) -> KeyRole {
    match role {
        KeyRoleDto::Key => KeyRole::Key,
        KeyRoleDto::Controller => KeyRole::Controller,
        KeyRoleDto::Swiper => KeyRole::Swiper,
    }
}

fn swiper_target_dto(target: SwiperTarget) -> SwiperTargetDto {
    match target {
        SwiperTarget::Volume => SwiperTargetDto::Volume,
        SwiperTarget::Brightness => SwiperTargetDto::Brightness,
    }
}

/// Convert a wire swiper target into the protocol domain target.
#[must_use]
pub fn swiper_target_from_dto(target: SwiperTargetDto) -> SwiperTarget {
    match target {
        SwiperTargetDto::Volume => SwiperTarget::Volume,
        SwiperTargetDto::Brightness => SwiperTarget::Brightness,
    }
}

fn swiper_axis_dto(axis: SwiperAxis) -> SwiperAxisDto {
    match axis {
        SwiperAxis::Vertical => SwiperAxisDto::Vertical,
        SwiperAxis::Horizontal => SwiperAxisDto::Horizontal,
    }
}

fn swiper_axis_from_dto(axis: SwiperAxisDto) -> SwiperAxis {
    match axis {
        SwiperAxisDto::Vertical => SwiperAxis::Vertical,
        SwiperAxisDto::Horizontal => SwiperAxis::Horizontal,
    }
}

fn swiper_dto(config: SwiperConfig) -> SwiperConfigDto {
    SwiperConfigDto {
        target: swiper_target_dto(config.target),
        axis: swiper_axis_dto(config.axis),
    }
}

fn swiper_from_dto(config: SwiperConfigDto) -> SwiperConfig {
    SwiperConfig {
        target: swiper_target_from_dto(config.target),
        axis: swiper_axis_from_dto(config.axis),
    }
}

fn key_placement_dto(placement: KeyPlacement) -> KeyPlacementDto {
    KeyPlacementDto {
        column: placement.column,
        row: placement.row,
        column_span: placement.column_span,
        row_span: placement.row_span,
    }
}

fn key_placement_from_dto(placement: KeyPlacementDto) -> KeyPlacement {
    KeyPlacement::new(
        placement.column,
        placement.row,
        placement.column_span,
        placement.row_span,
    )
}

fn layout_options_dto(options: &LayoutOptions) -> LayoutOptionsDto {
    LayoutOptionsDto {
        row_heights: options.row_heights.clone(),
        column_widths: options.column_widths.clone(),
        gap: options.gap,
    }
}

fn profile_theme(theme: ThemeDto) -> ProfileTheme {
    match theme {
        ThemeDto::Midnight => ProfileTheme::Midnight,
        ThemeDto::Slate => ProfileTheme::Slate,
        ThemeDto::Daylight => ProfileTheme::Daylight,
    }
}

/// Convert an edited profile DTO into a validated protocol [`Profile`].
///
/// # Errors
///
/// Returns [`IpcError::invalid`] when a field does not satisfy the portable
/// profile schema (IDs, names, grid bounds, colors, icons, empty bindings).
pub fn profile_from_dto(dto: ProfileDto) -> Result<Profile, IpcError> {
    let id = ProfileId::from_str(&dto.id)
        .map_err(|error| IpcError::invalid(format!("profile id: {error}")))?;
    let name = ProfileName::new(dto.name)
        .map_err(|error| IpcError::invalid(format!("profile name: {error}")))?;
    let layout = GridLayout::new(dto.layout.columns, dto.layout.rows)
        .map_err(|error| IpcError::invalid(format!("grid layout: {error}")))?;
    let mut keys = Vec::with_capacity(dto.keys.len());
    for key in dto.keys {
        let action_id = key
            .action_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                ActionId::new(value.to_owned())
                    .map_err(|error| IpcError::invalid(format!("action id {value:?}: {error}")))
            })
            .transpose()?;
        let label = key
            .label
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                KeyLabel::new(value.to_owned())
                    .map_err(|error| IpcError::invalid(format!("label {value:?}: {error}")))
            })
            .transpose()?;
        let icon = key
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(parse_icon)
            .transpose()?;
        let color = key
            .color
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                ColorHex::new(value.to_owned())
                    .map_err(|error| IpcError::invalid(format!("color {value:?}: {error}")))
            })
            .transpose()?;
        let appearance = key
            .appearance
            .map(key_appearance_from_dto)
            .transpose()?
            .filter(|appearance| !appearance.is_empty());
        let placement = key.placement.map(key_placement_from_dto);
        let role = key.role.map(key_role_from_dto).unwrap_or_default();
        let swiper = key.swiper.map(swiper_from_dto);
        keys.push(KeyBinding {
            slot: SlotIndex::new(key.slot),
            action_id,
            label,
            icon,
            color,
            appearance,
            placement,
            role,
            swiper,
        });
    }
    let accent = dto
        .appearance
        .accent
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            ColorHex::new(value.to_owned())
                .map_err(|error| IpcError::invalid(format!("accent {value:?}: {error}")))
        })
        .transpose()?;
    let profile = Profile {
        id,
        name,
        layout,
        keys,
        appearance: Appearance {
            theme: profile_theme(dto.appearance.theme),
            accent,
        },
        layout_options: dto.layout_options.map(|options| LayoutOptions {
            row_heights: options.row_heights,
            column_widths: options.column_widths,
            gap: options.gap,
        }),
    };
    profile
        .validate()
        .map_err(|error| IpcError::invalid(format!("profile: {error}")))?;
    Ok(profile.sorted())
}

fn feedback_from_dto(mode: FeedbackModeDto) -> FeedbackMode {
    match mode {
        FeedbackModeDto::Momentary => FeedbackMode::Momentary,
        FeedbackModeDto::Toggle => FeedbackMode::Toggle,
        FeedbackModeDto::None => FeedbackMode::None,
    }
}

fn concurrency_dto(policy: ConcurrencyPolicy) -> ConcurrencyDto {
    match policy {
        ConcurrencyPolicy::Drop => ConcurrencyDto::Drop,
        ConcurrencyPolicy::Queue => ConcurrencyDto::Queue,
        ConcurrencyPolicy::CancelPrevious => ConcurrencyDto::CancelPrevious,
        ConcurrencyPolicy::Parallel => ConcurrencyDto::Parallel,
    }
}

fn concurrency_from_dto(policy: ConcurrencyDto) -> ConcurrencyPolicy {
    match policy {
        ConcurrencyDto::Drop => ConcurrencyPolicy::Drop,
        ConcurrencyDto::Queue => ConcurrencyPolicy::Queue,
        ConcurrencyDto::CancelPrevious => ConcurrencyPolicy::CancelPrevious,
        ConcurrencyDto::Parallel => ConcurrencyPolicy::Parallel,
    }
}

fn script_language_dto(language: ScriptLanguage) -> ScriptLanguageDto {
    match language {
        ScriptLanguage::Python => ScriptLanguageDto::Python,
        ScriptLanguage::Powershell => ScriptLanguageDto::Powershell,
        ScriptLanguage::Sh => ScriptLanguageDto::Sh,
        ScriptLanguage::Bash => ScriptLanguageDto::Bash,
        ScriptLanguage::Pwsh => ScriptLanguageDto::Pwsh,
    }
}

fn script_language_from_dto(language: ScriptLanguageDto) -> ScriptLanguage {
    match language {
        ScriptLanguageDto::Python => ScriptLanguage::Python,
        ScriptLanguageDto::Powershell => ScriptLanguage::Powershell,
        ScriptLanguageDto::Sh => ScriptLanguage::Sh,
        ScriptLanguageDto::Bash => ScriptLanguage::Bash,
        ScriptLanguageDto::Pwsh => ScriptLanguage::Pwsh,
    }
}

/// Convert a custom action DTO into a validated protocol [`CustomAction`].
///
/// # Errors
///
/// Returns [`IpcError::invalid`] when IDs, names, icons, colors, steps, or
/// cross-field rules fail validation.
pub fn custom_action_from_dto(dto: CustomActionDto) -> Result<CustomAction, IpcError> {
    let id = ActionId::new(dto.id.trim().to_owned())
        .map_err(|error| IpcError::invalid(format!("action id: {error}")))?;
    let name = DisplayName::new(dto.name.trim().to_owned())
        .map_err(|error| IpcError::invalid(format!("action name: {error}")))?;
    let description = dto
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let icon = if dto.icon.trim().is_empty() {
        IconName::Command
    } else {
        parse_icon(dto.icon.trim())?
    };
    let color = dto
        .color
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            ColorHex::new(value.to_owned())
                .map_err(|error| IpcError::invalid(format!("action color: {error}")))
        })
        .transpose()?;
    let mut steps = Vec::with_capacity(dto.steps.len());
    for (index, step) in dto.steps.into_iter().enumerate() {
        let step_number = index + 1;
        let mapped = match step {
            CustomActionStepDto::Script {
                language,
                code,
                timeout_ms,
                delay_ms,
            } => CustomActionStep::Script {
                language: script_language_from_dto(language),
                code,
                timeout_ms,
                delay_ms,
            },
            CustomActionStepDto::Hotkey { key, delay_ms } => {
                CustomActionStep::Hotkey { key, delay_ms }
            }
            CustomActionStepDto::Text { text, delay_ms } => {
                CustomActionStep::Text { text, delay_ms }
            }
            CustomActionStepDto::OpenUrl { url, delay_ms } => {
                CustomActionStep::OpenUrl { url, delay_ms }
            }
            CustomActionStepDto::Launch {
                target,
                args,
                delay_ms,
            } => CustomActionStep::Launch {
                target,
                args,
                delay_ms,
            },
            CustomActionStepDto::Wait { ms, style } => CustomActionStep::Wait {
                ms,
                style: style.map(Into::into).unwrap_or_default(),
            },
            CustomActionStepDto::SwitchProfile {
                profile_id,
                delay_ms,
            } => CustomActionStep::SwitchProfile {
                profile_id: ProfileId::from_str(profile_id.trim()).map_err(|error| {
                    IpcError::invalid(format!("step {step_number} profile id: {error}"))
                })?,
                delay_ms,
            },
            CustomActionStepDto::Folder { profile_id } => CustomActionStep::Folder {
                profile_id: ProfileId::from_str(profile_id.trim()).map_err(|error| {
                    IpcError::invalid(format!("step {step_number} profile id: {error}"))
                })?,
            },
        };
        steps.push(mapped);
    }
    let action = CustomAction {
        id,
        name,
        description,
        icon,
        color,
        feedback: feedback_from_dto(dto.feedback),
        animation: dto
            .animation
            .map(key_animation_from_dto)
            .unwrap_or_default(),
        initial_active: dto.initial_active,
        concurrency: concurrency_from_dto(dto.concurrency),
        repeat_after_ms: dto.repeat_after_ms,
        steps,
    };
    action
        .validate()
        .map_err(|error| IpcError::invalid(format!("custom action: {error}")))?;
    Ok(action)
}

/// Convert a protocol custom action into its editor DTO.
#[must_use]
pub fn custom_action_dto(action: &CustomAction) -> CustomActionDto {
    CustomActionDto {
        id: action.id.to_string(),
        name: action.name.to_string(),
        description: action.description.clone(),
        icon: icon_name(action.icon),
        color: action.color.as_ref().map(|color| color.as_str().to_owned()),
        feedback: feedback_mode(action.feedback),
        animation: Some(key_animation_dto(action.animation)),
        initial_active: action.initial_active,
        concurrency: concurrency_dto(action.concurrency),
        repeat_after_ms: action.repeat_after_ms,
        steps: action
            .steps
            .iter()
            .map(|step| match step {
                CustomActionStep::Script {
                    language,
                    code,
                    timeout_ms,
                    delay_ms,
                } => CustomActionStepDto::Script {
                    language: script_language_dto(*language),
                    code: code.clone(),
                    timeout_ms: *timeout_ms,
                    delay_ms: *delay_ms,
                },
                CustomActionStep::Hotkey { key, delay_ms } => CustomActionStepDto::Hotkey {
                    key: key.clone(),
                    delay_ms: *delay_ms,
                },
                CustomActionStep::Text { text, delay_ms } => CustomActionStepDto::Text {
                    text: text.clone(),
                    delay_ms: *delay_ms,
                },
                CustomActionStep::OpenUrl { url, delay_ms } => CustomActionStepDto::OpenUrl {
                    url: url.clone(),
                    delay_ms: *delay_ms,
                },
                CustomActionStep::Launch {
                    target,
                    args,
                    delay_ms,
                } => CustomActionStepDto::Launch {
                    target: target.clone(),
                    args: args.clone(),
                    delay_ms: *delay_ms,
                },
                CustomActionStep::Wait { ms, style } => CustomActionStepDto::Wait {
                    ms: *ms,
                    style: (!style.is_default()).then(|| (*style).into()),
                },
                CustomActionStep::SwitchProfile {
                    profile_id,
                    delay_ms,
                } => CustomActionStepDto::SwitchProfile {
                    profile_id: profile_id.to_string(),
                    delay_ms: *delay_ms,
                },
                CustomActionStep::Folder { profile_id } => CustomActionStepDto::Folder {
                    profile_id: profile_id.to_string(),
                },
            })
            .collect(),
    }
}

/// Convert a profile summary.
#[must_use]
pub fn profile_summary(profile: &Profile, active: bool) -> ProfileSummaryDto {
    ProfileSummaryDto {
        id: profile.id.to_string(),
        name: profile.name.to_string(),
        layout: GridLayoutDto {
            columns: profile.layout.columns(),
            rows: profile.layout.rows(),
        },
        key_count: u32::try_from(profile.keys.len()).unwrap_or(u32::MAX),
        active,
    }
}

/// Convert an import report.
#[must_use]
pub fn import_report(report: &ImportReport) -> ImportReportDto {
    ImportReportDto {
        mode: match report.mode {
            ImportMode::Merge => "merge".to_owned(),
            ImportMode::Replace => "replace".to_owned(),
        },
        added: u32::try_from(report.added).unwrap_or(u32::MAX),
        replaced: u32::try_from(report.replaced).unwrap_or(u32::MAX),
        total: u32::try_from(report.total).unwrap_or(u32::MAX),
    }
}

fn connection_status(view: &SupervisorView) -> ConnectionStatusDto {
    ConnectionStatusDto {
        phase: connection_phase(view.phase),
        server_id: view.server_id.map(|id| id.to_string()),
        server_name: view.server_name.clone(),
        server_version: view.server_version.clone(),
        available_script_languages: view
            .available_script_languages
            .as_ref()
            .map(|languages| languages.iter().copied().map(script_language_dto).collect()),
        message: view.message.clone(),
        attempt: view.attempt,
        reconnect_in_ms: view.reconnect_in_ms,
        rtt_ms: view.rtt_ms,
    }
}

fn pairing_dto(view: &SupervisorView) -> PairingDto {
    PairingDto {
        phase: pairing_phase(view.pairing),
        message: view.pairing_message.clone(),
        server_id: view.server_id.map(|id| id.to_string()),
        server_name: view.server_name.clone(),
    }
}

fn outcome_dto(outcome: &ExecutionOutcome) -> ExecutionOutcomeDto {
    match outcome {
        ExecutionOutcome::Succeeded => ExecutionOutcomeDto::Succeeded,
        ExecutionOutcome::Failed { message } => ExecutionOutcomeDto::Failed {
            message: message.clone(),
        },
        ExecutionOutcome::Cancelled => ExecutionOutcomeDto::Cancelled,
    }
}

/// Convert a domain feedback event into the IPC payload.
#[must_use]
pub fn action_feedback_event(feedback: &ActionFeedback) -> ActionFeedbackEvent {
    ActionFeedbackEvent {
        action_id: feedback.action_id.to_string(),
        request_id: feedback.request_id.map(|id| id.to_string()),
        run_id: feedback.run_id.map(|id| id.to_string()),
        outcome: outcome_dto(&feedback.outcome),
        duration_ms: feedback.duration_ms,
    }
}

fn deck_key(key: &KeyView) -> DeckKeyDto {
    DeckKeyDto {
        slot: key.slot,
        action_id: key.action_id.as_ref().map(ToString::to_string),
        label: key.label.clone(),
        icon: icon_name(key.icon),
        color: key.color.clone(),
        executable: key.executable,
        unavailable_reason: key.unavailable_reason.map(unavailable_reason),
        active: key.active,
        running: key.running,
        pending: key.pending,
        feedback: key.feedback.map(feedback_mode),
        flash: key.flash.map(flash_kind),
        description: key.description.clone(),
        countdown_seconds: key.countdown_seconds,
        countdown_total_ms: key.countdown_total_ms,
        countdown_style: key.countdown_style.map(Into::into),
        appearance: (!key.appearance.is_empty()).then(|| key_appearance_dto(&key.appearance)),
        placement: key.placement.map(key_placement_dto),
        role: (!key.role.is_default()).then(|| key_role_dto(key.role)),
        swiper: key.swiper.map(swiper_dto),
    }
}

fn deck_dto(snapshot: &CoreSnapshot) -> Option<DeckDto> {
    deck_dto_for(snapshot, snapshot.active_profile_id?)
}

fn deck_dto_for(snapshot: &CoreSnapshot, profile_id: ProfileId) -> Option<DeckDto> {
    let profile = snapshot
        .profiles
        .iter()
        .find(|profile| profile.id == profile_id)?;
    let connected = snapshot.supervisor.phase == ConnectionPhase::Connected;
    let views = snapshot
        .supervisor
        .projection
        .build_key_views(profile, connected);
    Some(DeckDto {
        server_id: snapshot.supervisor.server_id.map(|id| id.to_string()),
        profile_id: Some(profile.id.to_string()),
        profile_name: Some(profile.name.to_string()),
        layout: GridLayoutDto {
            columns: profile.layout.columns(),
            rows: profile.layout.rows(),
        },
        layout_options: profile.layout_options.as_ref().map(layout_options_dto),
        keys: views.iter().map(deck_key).collect(),
        revision: snapshot.supervisor.projection.revision(),
        connected,
    })
}

fn state_dto(snapshot: &StateSnapshot) -> Vec<ActionStateDto> {
    snapshot
        .actions
        .iter()
        .map(|state| ActionStateDto {
            action_id: state.action_id.to_string(),
            active: state.active,
            running: state.running,
            updated_at_ms: state.updated_at_ms.as_u64(),
        })
        .collect()
}

fn client_platform_label() -> String {
    if cfg!(target_os = "android") {
        "android".to_owned()
    } else {
        std::env::consts::OS.to_owned()
    }
}

/// Build the full IPC snapshot from client-core.
#[must_use]
pub fn app_snapshot_dto(snapshot: &CoreSnapshot) -> AppSnapshotDto {
    let connected = snapshot.supervisor.phase == ConnectionPhase::Connected;
    let catalog = if connected {
        snapshot.supervisor.projection.catalog().map(catalog_dto)
    } else {
        None
    };
    let profiles: Vec<ProfileSummaryDto> = snapshot
        .profiles
        .iter()
        .map(|profile| profile_summary(profile, Some(profile.id) == snapshot.active_profile_id))
        .collect();
    let custom_actions = snapshot
        .custom_actions
        .iter()
        .map(custom_action_dto)
        .collect();
    let pending_profile_import = snapshot
        .pending_profile_import
        .as_deref()
        .and_then(|json| ProfileBundle::from_json(json).ok())
        .map(|bundle| PendingProfileImportDto {
            profile_count: u32::try_from(bundle.profiles.len()).unwrap_or(u32::MAX),
            custom_action_count: u32::try_from(bundle.custom_actions.len()).unwrap_or(u32::MAX),
        });
    AppSnapshotDto {
        connection: connection_status(&snapshot.supervisor),
        pairing: pairing_dto(&snapshot.supervisor),
        servers: snapshot
            .servers
            .servers
            .iter()
            .map(ServerDto::from)
            .collect(),
        incompatible_servers: snapshot
            .servers
            .incompatible
            .iter()
            .map(|entry| IncompatibleServerDto {
                instance_label: entry.instance_label.clone(),
                server_id: entry.server_id.map(|id| id.to_string()),
                protocol_version: entry.protocol_version,
                reason: entry.reason.clone(),
            })
            .collect(),
        catalog,
        deck: deck_dto(snapshot),
        profile_decks: snapshot
            .profiles
            .iter()
            .filter_map(|profile| deck_dto_for(snapshot, profile.id))
            .collect(),
        applications: snapshot
            .supervisor
            .applications
            .iter()
            .map(|application| ApplicationDto {
                name: application.name.clone(),
                path: application.path.clone(),
                args: application.args.clone(),
            })
            .collect(),
        system_actions: snapshot
            .supervisor
            .system_actions
            .iter()
            .map(|action| SystemActionDto {
                id: action.id.clone(),
                name: action.name.clone(),
                description: action.description.clone(),
                icon: icon_name(action.icon),
                target: action.target.clone(),
                args: action.args.clone(),
            })
            .collect(),
        user_accounts: snapshot
            .supervisor
            .user_accounts
            .iter()
            .map(|account| UserAccountDto {
                name: account.name.clone(),
                session_id: account.session_id,
                session_state: account.session_state.clone(),
            })
            .collect(),
        profiles,
        custom_actions,
        pending_profile_import,
        active_profile_id: snapshot.active_profile_id.map(|id| id.to_string()),
        client: ClientDto {
            id: snapshot.identity.client_id.to_string(),
            name: snapshot.identity.client_name.to_string(),
            platform: client_platform_label(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        discovery: DiscoveryStatusDto {
            active: snapshot.discovery_active,
            error: snapshot.discovery_error.clone(),
            wifi_only: snapshot.wifi_only,
        },
        selected_server_id: snapshot.supervisor.server_id.map(|id| id.to_string()),
        last_server_id: snapshot.last_server_id.map(|id| id.to_string()),
    }
}

/// Build the catalog/state command payload.
#[must_use]
pub fn catalog_state_dto(snapshot: &CoreSnapshot) -> CatalogStateDto {
    let connected = snapshot.supervisor.phase == ConnectionPhase::Connected;
    CatalogStateDto {
        server_id: snapshot.supervisor.server_id.map(|id| id.to_string()),
        connected,
        catalog: if connected {
            snapshot.supervisor.projection.catalog().map(catalog_dto)
        } else {
            None
        },
        revision: snapshot.supervisor.projection.revision(),
        states: state_dto(&snapshot.supervisor.projection.state_snapshot()),
    }
}

/// Current time Unix ms (diagnostics for state DTOs).
#[must_use]
pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Parse a profile ID string.
///
/// # Errors
///
/// Returns [`IpcError::invalid`] for malformed IDs.
pub fn parse_profile_id(value: &str) -> Result<ProfileId, IpcError> {
    ProfileId::from_str(value).map_err(|error| IpcError::invalid(format!("profile id: {error}")))
}

/// Parse a server ID string.
///
/// # Errors
///
/// Returns [`IpcError::invalid`] for malformed IDs.
pub fn parse_server_id(value: &str) -> Result<streamdeck_protocol::ServerId, IpcError> {
    streamdeck_protocol::ServerId::from_str(value)
        .map_err(|error| IpcError::invalid(format!("server id: {error}")))
}

/// Parse an action ID string.
///
/// # Errors
///
/// Returns [`IpcError::invalid`] for invalid action identifiers.
pub fn parse_action_id(value: &str) -> Result<ActionId, IpcError> {
    ActionId::new(value.trim().to_owned())
        .map_err(|error| IpcError::invalid(format!("action id: {error}")))
}

/// Parse a profile name string.
///
/// # Errors
///
/// Returns [`IpcError::invalid`] for invalid names.
pub fn parse_profile_name(value: &str) -> Result<ProfileName, IpcError> {
    ProfileName::new(value.trim().to_owned())
        .map_err(|error| IpcError::invalid(format!("profile name: {error}")))
}

/// Parse a server display name string.
///
/// # Errors
///
/// Returns [`IpcError::invalid`] for invalid names.
pub fn parse_display_name(value: &str) -> Result<DisplayName, IpcError> {
    DisplayName::new(value.trim().to_owned())
        .map_err(|error| IpcError::invalid(format!("name: {error}")))
}
