//! Public action catalog and synchronized runtime state.
//!
//! The server owns the executable action library and its state. Clients own
//! presentation (profiles): they bind keys to [`ActionId`]s and react to the
//! catalog and state pushed by the server.

use serde::{Deserialize, Serialize};

use crate::{
    icon::IconName,
    ids::ActionId,
    text::{ColorHex, DisplayName, StateRevision, TimestampMs},
};

/// Maximum number of actions accepted in one catalog.
pub const MAX_ACTIONS_IN_CATALOG: usize = 256;

/// Per-action admission policy for concurrent requests.
///
/// Shared by server configuration and app-authored custom actions; the engine
/// enforces the same semantics for both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConcurrencyPolicy {
    /// Reject a new request while a run is active (`action_busy`).
    #[default]
    Drop,
    /// Accept one waiting request behind the active run; further requests get
    /// `queue_full`.
    Queue,
    /// Cancel the active run, wait for cleanup, then start the new one.
    CancelPrevious,
    /// Start alongside active runs. Rejected with `toggle` feedback because
    /// concurrent toggles have no well-defined final illumination state.
    Parallel,
}

impl ConcurrencyPolicy {
    /// Canonical configuration name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Drop => "drop",
            Self::Queue => "queue",
            Self::CancelPrevious => "cancel_previous",
            Self::Parallel => "parallel",
        }
    }
}

/// How an action's activation indicator behaves after a successful run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackMode {
    /// The button flashes success/error but has no persistent on/off state.
    #[default]
    Momentary,
    /// The server flips `active` after a successful run, providing a persistent
    /// illuminated indicator (for example, recording on/off).
    Toggle,
    /// No post-run flash, badge, or persistent indicator is shown.
    None,
}

/// How a wait/countdown is presented on a key while it is running.
///
/// The visual is driven by the active `ActionCountdown`; this is a client
/// presentation choice, not an execution semantic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitStyle {
    /// Show the remaining whole seconds (the original countdown behaviour).
    #[default]
    Number,
    /// Keep the action icon and show a circular draining ring around it.
    Ring,
    /// Keep the action icon and show a thin draining bar along the key.
    Bar,
    /// Keep the action icon and gently pulse it while waiting.
    Pulse,
    /// No countdown decoration; the normal running indicator remains.
    None,
}

impl WaitStyle {
    /// Stable lowercase name used by profiles and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Ring => "ring",
            Self::Bar => "bar",
            Self::Pulse => "pulse",
            Self::None => "none",
        }
    }

    /// True when serializing this style can be skipped (the default).
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Number)
    }
}

/// Public metadata for one executable action.
///
/// Execution details (macro operations, script paths, arguments, preflight
/// checks) are deliberately absent: they remain on the server and are never
/// trusted to, or disclosed to, clients.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDescriptor {
    /// Stable action identifier used by profiles and execute requests.
    pub id: ActionId,
    /// Default label shown when a key has no label override.
    pub name: DisplayName,
    /// Optional short description shown in the binding picker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Default icon shown when a key has no icon override.
    #[serde(default)]
    pub icon: IconName,
    /// Optional default accent color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorHex>,
    /// Indicator behavior.
    pub feedback: FeedbackMode,
    /// Disabled actions stay visible in bind pickers but cannot run.
    pub enabled: bool,
}

/// Public action catalog delivered during the connection handshake.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionCatalog {
    /// Actions configured on the server, including disabled ones.
    #[serde(default)]
    pub actions: Vec<ActionDescriptor>,
}

impl ActionCatalog {
    /// Look up one action by identifier.
    #[must_use]
    pub fn get(&self, id: &ActionId) -> Option<&ActionDescriptor> {
        self.actions.iter().find(|action| &action.id == id)
    }
}

/// Authoritative runtime state of one action, keyed by action ID (not key or
/// profile), so every connected client sees the same indicator state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionState {
    /// Action this state belongs to.
    pub action_id: ActionId,
    /// Persistent illumination state; only meaningful for [`FeedbackMode::Toggle`]
    /// actions, false for momentary actions.
    pub active: bool,
    /// True while at least one execution of this action is in progress.
    pub running: bool,
    /// Server wall-clock time of the last state mutation.
    pub updated_at_ms: TimestampMs,
}

/// Maximum characters of one optional application icon data URL.
///
/// Icons are small PNG data URLs (`data:image/png;base64,...`) captured by the
/// server; anything larger is dropped so the installed-app list stays bounded.
pub const MAX_APP_ICON_CHARS: usize = 20_000;

/// Maximum combined characters of all application icons in one `HelloAccepted`.
///
/// Keeps the additive icon payload well inside [`crate::MAX_FRAME_BYTES`] even
/// on machines with hundreds of applications, without touching the list itself.
pub const MAX_APP_ICON_TOTAL_CHARS: usize = 1_600_000;

/// One application installed on the PC, offered to the editor's app picker.
///
/// Additive to `HelloAccepted` (optional/defaulted fields) so older peers remain
/// compatible. The server caps the list size and string lengths; clients only
/// display entries and copy `path`/`args` into a Launch step (which the server
/// re-validates).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApplication {
    /// Display name (Start-menu shortcut name or packaged app name).
    pub name: String,
    /// Executable path or launch target (e.g. `explorer.exe` for packaged apps).
    pub path: String,
    /// Fixed arguments (packaged apps use `shell:AppsFolder\\<AppID>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Optional PNG data URL for the application icon, extracted on the server's
    /// OS (Windows executable/packaged-app icon, macOS `.app` icon). Clients
    /// fall back to a generated monogram when absent or malformed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Maximum system/OS actions a server may advertise in one `HelloAccepted`.
pub const MAX_SYSTEM_ACTIONS: usize = 16;

/// Maximum characters of a system action's display name.
pub const MAX_SYSTEM_ACTION_NAME_CHARS: usize = 40;

/// Maximum characters of a system action's description.
pub const MAX_SYSTEM_ACTION_DESCRIPTION_CHARS: usize = 160;

/// One OS-level action the server offers for the current platform.
///
/// Additive to `HelloAccepted` (optional/defaulted field) so older peers remain
/// compatible. The server chooses the list per OS (Windows, macOS, Linux) and
/// clients render it as a chooser category; selecting one creates a Launch
/// custom action from `target`/`args`, which the server re-validates. Nothing is
/// executed until the user presses the bound key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemActionDescriptor {
    /// Stable identifier, e.g. `os.shutdown`.
    pub id: String,
    /// Short display name, e.g. `Shut down`.
    pub name: String,
    /// Optional explanation/tooltip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Icon from the shared protocol vocabulary.
    pub icon: IconName,
    /// Executable/launch target (e.g. `shutdown.exe`, `systemctl`, `osascript`).
    pub target: String,
    /// Fixed launch arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

/// Maximum local user accounts a server may advertise in one `HelloAccepted`.
pub const MAX_USER_ACCOUNTS: usize = 32;

/// One local OS user account with a signed-in session offered for switch keys.
///
/// Additive to `HelloAccepted` (optional/defaulted field). Only accounts that
/// are already signed in are advertised; switching uses the Windows helper's
/// `tscon` session switch. No password or credential is ever sent or stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserAccountDescriptor {
    /// Account name (e.g. `devtips`, `KOCO`).
    pub name: String,
    /// Session ID used to switch to this account's signed-in session.
    pub session_id: u32,
    /// Session state (e.g. `Active`, `Disc`).
    pub session_state: String,
}

/// One action's active wait/countdown at snapshot time (v4).
///
/// Countdowns are transient UI timing state, separate from `StateRevision`.
/// `remaining_ms` is measured when the snapshot/event is produced; clients run
/// a local countdown from receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionCountdown {
    /// Action currently waiting.
    pub action_id: ActionId,
    /// Remaining wait in milliseconds (never 0 in a snapshot; 0 clears an event).
    pub remaining_ms: u32,
    /// Total duration of the active wait, so clients can draw proportional
    /// progress. `None` from older servers means "unknown" (treat as remaining).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_ms: Option<u32>,
    /// Presentation style chosen by the active Wait step. Older servers omit
    /// this and clients fall back to the original number display.
    #[serde(default, skip_serializing_if = "WaitStyle::is_default")]
    pub style: WaitStyle,
}

/// Complete state snapshot, always sent as the first event of an authenticated
/// session (and again after any reconnect).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateSnapshot {
    /// Revision the snapshot was taken at. Clients discard deltas with a
    /// revision less than or equal to this value.
    pub revision: StateRevision,
    /// State for every action in the catalog.
    pub actions: Vec<ActionState>,
    /// Actions currently waiting on a delay/countdown (v4). Additive; older
    /// peers ignore this unknown field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub countdowns: Vec<ActionCountdown>,
}

/// Terminal outcome of one action execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ExecutionOutcome {
    /// Every step completed successfully.
    Succeeded,
    /// A step failed or a preflight check rejected the run. `message` is a
    /// bounded, server-authored summary; detailed stdout/stderr stays in server
    /// logs and never traverses the control channel by default.
    Failed {
        /// Safe, human-readable failure summary.
        message: String,
    },
    /// The run was cancelled by a newer request or server shutdown.
    Cancelled,
}

impl ExecutionOutcome {
    /// Whether the run completed successfully.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        matches!(self, Self::Succeeded)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::ids::ActionId;

    fn descriptor() -> ActionDescriptor {
        ActionDescriptor {
            id: ActionId::new("mic.toggle").unwrap(),
            name: DisplayName::new("Mic").unwrap(),
            description: Some("Toggle the microphone".to_owned()),
            icon: IconName::Mic,
            color: None,
            feedback: FeedbackMode::Toggle,
            enabled: true,
        }
    }

    #[test]
    fn catalog_round_trips() {
        let catalog = ActionCatalog {
            actions: vec![descriptor()],
        };
        let json = serde_json::to_string(&catalog).unwrap();
        let parsed: ActionCatalog = serde_json::from_str(&json).unwrap();
        assert_eq!(catalog, parsed);
        assert!(parsed.get(&ActionId::new("mic.toggle").unwrap()).is_some());
        assert!(parsed.get(&ActionId::new("missing").unwrap()).is_none());
    }

    #[test]
    fn installed_application_icon_is_optional_and_additive() {
        let without: InstalledApplication =
            serde_json::from_str(r#"{"name":"Notepad","path":"notepad.exe"}"#).unwrap();
        assert_eq!(without.icon, None);
        assert!(!serde_json::to_string(&without).unwrap().contains("icon"));

        let with = InstalledApplication {
            name: "Notepad".to_owned(),
            path: "notepad.exe".to_owned(),
            args: Vec::new(),
            icon: Some("data:image/png;base64,AA==".to_owned()),
        };
        let json = serde_json::to_string(&with).unwrap();
        assert!(json.contains(r#""icon":"data:image/png;base64,AA==""#));
        assert_eq!(
            serde_json::from_str::<InstalledApplication>(&json).unwrap(),
            with
        );
    }

    #[test]
    fn outcome_serialization_is_tagged() {
        let success = serde_json::to_value(ExecutionOutcome::Succeeded).unwrap();
        assert_eq!(success["status"], "succeeded");
        let failed = serde_json::to_value(ExecutionOutcome::Failed {
            message: "timed out".to_owned(),
        })
        .unwrap();
        assert_eq!(failed["status"], "failed");
        assert_eq!(failed["message"], "timed out");
    }
}
