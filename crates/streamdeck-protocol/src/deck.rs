//! App-authored custom actions and inline scripts.
//!
//! Protocol v3 lets a paired client author self-contained actions from the
//! deck editor: inline scripts (stored as source, never as external files), and
//! typed Stream Deck-style steps (hotkey, text, open website, open application,
//! wait, switch profile, and multi-action sequences built from these).
//!
//! Custom actions are part of the server's shared deck state and of portable
//! profile bundles, so exporting a profile bundle includes the code and
//! importing it on another server installs runnable actions. This intentionally
//! crosses the earlier "profiles are presentation only" boundary: treat a
//! paired client and an imported bundle as trusted code-authoring inputs.
//! Clients must only accept bundles they trust, and servers log every custom
//! action change.

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    action::{ConcurrencyPolicy, FeedbackMode, WaitStyle},
    icon::IconName,
    ids::{ActionId, ProfileId},
    text::{ColorHex, DisplayName},
};

/// Maximum number of app-authored actions stored alongside one deck.
pub const MAX_CUSTOM_ACTIONS: usize = 64;
/// Maximum steps in one app-authored action.
pub const MAX_CUSTOM_ACTION_STEPS: usize = 32;
/// Maximum inline script source size (bytes, UTF-8).
pub const MAX_SCRIPT_CODE_BYTES: usize = 64 * 1024;
/// Maximum script timeout accepted from an app-authored action (120 s).
pub const MAX_SCRIPT_TIMEOUT_MS: u64 = 120_000;
/// Minimum repeat delay for a repeating action (100 ms).
pub const MIN_REPEAT_AFTER_MS: u64 = 100;
/// Maximum hotkey/chord string length.
pub const MAX_HOTKEY_CHARS: usize = 128;
/// Maximum literal text length for a text step.
pub const MAX_ACTION_TEXT_CHARS: usize = 4096;
/// Maximum URL length for a website step.
pub const MAX_URL_CHARS: usize = 2048;
/// Maximum target length for an open-application step.
pub const MAX_LAUNCH_TARGET_CHARS: usize = 512;
/// Maximum arguments for an open-application step.
pub const MAX_LAUNCH_ARGS: usize = 16;
/// Maximum length of one launch argument.
pub const MAX_LAUNCH_ARG_CHARS: usize = 512;
/// Maximum description length for a custom action.
pub const MAX_ACTION_DESCRIPTION_CHARS: usize = 160;

/// Visual animation played on keys bound to this action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAnimation {
    /// Signature 3D tilt with an accent flash.
    #[default]
    Classic,
    /// Springy 3D hop with a soft landing.
    Bounce,
    /// Full 3D card flip.
    Flip,
    /// Neon heartbeat pulse.
    Pulse,
    /// Glossy light sweep across the key.
    Shine,
    /// Expanding shockwave rings.
    Ripple,
    /// No key press or completion animation.
    None,
}

impl KeyAnimation {
    /// Whether this is the default animation; its field is omitted on the wire
    /// so pre-v8 peers never see an unknown key.
    #[must_use]
    pub const fn is_classic(&self) -> bool {
        matches!(self, Self::Classic)
    }
}

/// Script language offered by the inline editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptLanguage {
    /// Python 3 (`python`/`py -3`).
    #[default]
    Python,
    /// Windows PowerShell (`powershell.exe`, with `pwsh` fallback).
    Powershell,
    /// POSIX `sh`.
    Sh,
    /// `bash`.
    Bash,
    /// PowerShell 7 (`pwsh`).
    Pwsh,
}

impl ScriptLanguage {
    /// Canonical lowercase name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::Powershell => "powershell",
            Self::Sh => "sh",
            Self::Bash => "bash",
            Self::Pwsh => "pwsh",
        }
    }

    /// File extension used for the server-managed inline script file.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Python => "py",
            Self::Powershell | Self::Pwsh => "ps1",
            Self::Sh | Self::Bash => "sh",
        }
    }
}

/// One typed step of an app-authored action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CustomActionStep {
    /// Inline script source executed by a server-side interpreter.
    Script {
        /// Language/interpreter family.
        language: ScriptLanguage,
        /// Self-contained source code (stored in the bundle, not a file path).
        code: String,
        /// Optional timeout in milliseconds; server default when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u64>,
        /// Wait applied before the script runs.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Tap a key chord such as `ctrl+shift+s` or `mediaplaypause`.
    Hotkey {
        /// Key chord; validated when the server compiles the action.
        key: String,
        /// Wait applied before the tap.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Type literal text.
    Text {
        /// Text to type.
        text: String,
        /// Wait applied before typing.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Open an HTTP(S) URL in the default browser.
    OpenUrl {
        /// URL to open.
        url: String,
        /// Wait applied before opening the URL.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Launch an application, file, or folder directly (no shell).
    Launch {
        /// Executable, application path, or document to launch.
        target: String,
        /// Fixed arguments passed after the target.
        #[serde(default)]
        args: Vec<String>,
        /// Wait applied before launching the target.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Wait for a duration.
    Wait {
        /// Duration in milliseconds.
        ms: u64,
        /// How the countdown is drawn on the key while this step runs.
        #[serde(default, skip_serializing_if = "WaitStyle::is_default")]
        style: WaitStyle,
    },
    /// Switch the server's shared active profile.
    SwitchProfile {
        /// Target profile ID.
        profile_id: ProfileId,
        /// Wait applied before switching profiles.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Open a folder page in the client UI.
    ///
    /// Folder actions are navigation-only: they must be the sole step of their
    /// action, never execute OS/input steps, and open the profile identified by
    /// `profile_id` as a folder (with a Back button that clients always add).
    Folder {
        /// Folder page (a profile in the shared set) to open.
        profile_id: ProfileId,
    },
}

impl CustomActionStep {
    /// Wait-before delay for this step in milliseconds (for `Wait`, its duration).
    #[must_use]
    pub const fn delay_ms(&self) -> u64 {
        match self {
            Self::Script { delay_ms, .. }
            | Self::Hotkey { delay_ms, .. }
            | Self::Text { delay_ms, .. }
            | Self::OpenUrl { delay_ms, .. }
            | Self::Launch { delay_ms, .. }
            | Self::SwitchProfile { delay_ms, .. } => *delay_ms,
            Self::Wait { ms, .. } => *ms,
            Self::Folder { .. } => 0,
        }
    }

    /// Short kind label for diagnostics and UI.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Script { .. } => "script",
            Self::Hotkey { .. } => "hotkey",
            Self::Text { .. } => "text",
            Self::OpenUrl { .. } => "open_url",
            Self::Launch { .. } => "launch",
            Self::Wait { .. } => "wait",
            Self::SwitchProfile { .. } => "switch_profile",
            Self::Folder { .. } => "folder",
        }
    }
}

/// Self-contained action authored in the app.
///
/// The action carries its own inline script source, so exporting a profile
/// bundle includes everything needed to run it after import.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomAction {
    /// Stable action ID referenced by profile keys.
    pub id: ActionId,
    /// Catalog display name.
    pub name: DisplayName,
    /// Optional short description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Default icon for keys bound to this action.
    #[serde(default)]
    pub icon: IconName,
    /// Optional default accent color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorHex>,
    /// Momentary flash or persistent toggle illumination.
    #[serde(default)]
    pub feedback: FeedbackMode,
    /// Key animation preset (defaults to the classic 3D tilt and flash).
    #[serde(default, skip_serializing_if = "KeyAnimation::is_classic")]
    pub animation: KeyAnimation,
    /// Initial toggle state (only valid for toggle actions).
    #[serde(default)]
    pub initial_active: bool,
    /// Concurrency admission policy.
    #[serde(default)]
    pub concurrency: ConcurrencyPolicy,
    /// If set, run the steps again after waiting this many milliseconds.
    ///
    /// The wait uses the normal long-wait countdown. Pressing a repeating
    /// action while it is active stops it instead of starting another run.
    /// Repeating actions require momentary feedback and `drop` concurrency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_after_ms: Option<u64>,
    /// Ordered, non-empty execution steps.
    pub steps: Vec<CustomActionStep>,
}

impl CustomAction {
    /// Validate this action's fields, steps, limits, and feedback/concurrency
    /// invariants. Does not check IDs against a server catalog or profile list.
    ///
    /// # Errors
    ///
    /// Returns a bounded, human-readable [`CustomActionError`].
    pub fn validate(&self) -> Result<(), CustomActionError> {
        let id = &self.id;
        if let Some(description) = &self.description {
            let trimmed = description.trim();
            if trimmed.is_empty()
                || description.chars().any(char::is_control)
                || trimmed != description
                || description.chars().count() > MAX_ACTION_DESCRIPTION_CHARS
            {
                return Err(err(format!(
                    "action \"{id}\": description must be 1-{MAX_ACTION_DESCRIPTION_CHARS} printable characters without surrounding whitespace"
                )));
            }
        }
        if self.feedback == FeedbackMode::Toggle && self.concurrency == ConcurrencyPolicy::Parallel
        {
            return Err(err(format!(
                "action \"{id}\": concurrency \"parallel\" is not allowed with feedback \"toggle\""
            )));
        }
        if self.feedback != FeedbackMode::Toggle && self.initial_active {
            return Err(err(format!(
                "action \"{id}\": initial_active is only allowed with feedback \"toggle\""
            )));
        }
        if let Some(repeat_after_ms) = self.repeat_after_ms {
            if repeat_after_ms < MIN_REPEAT_AFTER_MS {
                return Err(err(format!(
                    "action \"{id}\": repeat_after_ms must be at least {MIN_REPEAT_AFTER_MS}"
                )));
            }
            if self.feedback != FeedbackMode::Momentary {
                return Err(err(format!(
                    "action \"{id}\": repeat_after_ms requires momentary feedback"
                )));
            }
            if self.concurrency != ConcurrencyPolicy::Drop {
                return Err(err(format!(
                    "action \"{id}\": repeat_after_ms requires concurrency \"drop\""
                )));
            }
            if self
                .steps
                .iter()
                .any(|step| matches!(step, CustomActionStep::Folder { .. }))
            {
                return Err(err(format!(
                    "action \"{id}\": folder actions cannot repeat"
                )));
            }
        }
        if self.steps.is_empty() {
            return Err(err(format!("action \"{id}\": steps must not be empty")));
        }
        if self.steps.len() > MAX_CUSTOM_ACTION_STEPS {
            return Err(err(format!(
                "action \"{id}\": {} steps; maximum is {MAX_CUSTOM_ACTION_STEPS}",
                self.steps.len()
            )));
        }
        if self
            .steps
            .iter()
            .any(|step| matches!(step, CustomActionStep::Folder { .. }))
            && self.steps.len() != 1
        {
            return Err(err(format!(
                "action \"{id}\": folder actions must contain exactly one folder step"
            )));
        }
        // Wait-before delays and Wait steps have no upper bound: users may want
        // countdowns of an hour or more (e.g. a delayed shutdown). Only script
        // execution timeout remains bounded.
        for (index, step) in self.steps.iter().enumerate() {
            validate_step(id, index + 1, step)?;
        }
        Ok(())
    }
}

fn err(message: impl Into<String>) -> CustomActionError {
    CustomActionError(message.into())
}

/// Validation error for a custom action, with a bounded human-readable message.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct CustomActionError(String);

impl CustomActionError {
    /// The bounded message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.0
    }
}

fn validate_step(
    action_id: &ActionId,
    step: usize,
    step_value: &CustomActionStep,
) -> Result<(), CustomActionError> {
    let prefix = format!("action \"{action_id}\" step {step}");
    match step_value {
        CustomActionStep::Script {
            language: _,
            code,
            timeout_ms,
            delay_ms: _,
        } => {
            if code.trim().is_empty() {
                return Err(err(format!("{prefix}: script code must not be empty")));
            }
            if code.len() > MAX_SCRIPT_CODE_BYTES {
                return Err(err(format!(
                    "{prefix}: script code is {} bytes; maximum is {MAX_SCRIPT_CODE_BYTES}",
                    code.len()
                )));
            }
            if let Some(timeout) = timeout_ms
                && (*timeout == 0 || *timeout > MAX_SCRIPT_TIMEOUT_MS)
            {
                return Err(err(format!(
                    "{prefix}: timeout_ms must be 1-{MAX_SCRIPT_TIMEOUT_MS}"
                )));
            }
            Ok(())
        }
        CustomActionStep::Hotkey { key, delay_ms: _ } => {
            if key.trim().is_empty()
                || key.chars().count() > MAX_HOTKEY_CHARS
                || key.chars().any(char::is_control)
            {
                return Err(err(format!(
                    "{prefix}: hotkey must be 1-{MAX_HOTKEY_CHARS} printable characters"
                )));
            }
            Ok(())
        }
        CustomActionStep::Text { text, delay_ms: _ } => {
            if text.is_empty()
                || text.chars().count() > MAX_ACTION_TEXT_CHARS
                || text.contains('\0')
            {
                return Err(err(format!(
                    "{prefix}: text must be 1-{MAX_ACTION_TEXT_CHARS} characters with no NUL"
                )));
            }
            Ok(())
        }
        CustomActionStep::OpenUrl { url, delay_ms: _ } => {
            if url.is_empty()
                || url.chars().count() > MAX_URL_CHARS
                || !(url.starts_with("http://") || url.starts_with("https://"))
                || url
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace() || c == '"')
            {
                return Err(err(format!(
                    "{prefix}: url must start with http:// or https://, be at most {MAX_URL_CHARS} characters, and contain no spaces/quotes/control characters"
                )));
            }
            Ok(())
        }
        CustomActionStep::Launch {
            target,
            args,
            delay_ms: _,
        } => {
            if target.trim().is_empty()
                || target.chars().count() > MAX_LAUNCH_TARGET_CHARS
                || target.chars().any(char::is_control)
            {
                return Err(err(format!(
                    "{prefix}: target must be 1-{MAX_LAUNCH_TARGET_CHARS} printable characters"
                )));
            }
            if args.len() > MAX_LAUNCH_ARGS
                || args
                    .iter()
                    .any(|arg| arg.chars().count() > MAX_LAUNCH_ARG_CHARS || arg.contains('\0'))
            {
                return Err(err(format!(
                    "{prefix}: at most {MAX_LAUNCH_ARGS} arguments of at most {MAX_LAUNCH_ARG_CHARS} characters with no NUL"
                )));
            }
            Ok(())
        }
        CustomActionStep::Wait { .. }
        | CustomActionStep::SwitchProfile { .. }
        | CustomActionStep::Folder { .. } => Ok(()),
    }
}

/// Validate a list of custom actions: count, unique IDs, and each action.
///
/// # Errors
///
/// Returns a bounded [`CustomActionError`].
pub fn validate_custom_actions(actions: &[CustomAction]) -> Result<(), CustomActionError> {
    if actions.len() > MAX_CUSTOM_ACTIONS {
        return Err(err(format!(
            "too many custom actions: {} configured; maximum is {MAX_CUSTOM_ACTIONS}",
            actions.len()
        )));
    }
    let mut seen = BTreeSet::new();
    for action in actions {
        if !seen.insert(action.id.clone()) {
            return Err(err(format!("duplicate custom action id \"{}\"", action.id)));
        }
        action.validate()?;
    }
    Ok(())
}

impl fmt::Display for ScriptLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::ids::ActionId;

    fn id(value: &str) -> ActionId {
        ActionId::new(value).unwrap()
    }

    fn script_action(code: &str) -> CustomAction {
        CustomAction {
            id: id("custom.script1"),
            name: DisplayName::new("Hello script").unwrap(),
            description: None,
            icon: IconName::Terminal,
            color: None,
            feedback: FeedbackMode::Momentary,
            animation: KeyAnimation::Classic,
            initial_active: false,
            concurrency: ConcurrencyPolicy::Drop,
            repeat_after_ms: None,
            steps: vec![CustomActionStep::Script {
                language: ScriptLanguage::Python,
                code: code.to_owned(),
                timeout_ms: Some(5_000),
                delay_ms: 0,
            }],
        }
    }

    #[test]
    fn inline_script_action_round_trips() {
        let action = script_action("print('hello')");
        action.validate().unwrap();
        let json = serde_json::to_string(&action).unwrap();
        assert!(json.contains("\"type\":\"script\""));
        assert!(json.contains("print('hello')"));
        let parsed: CustomAction = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, action);
    }

    #[test]
    fn multi_action_steps_validate_and_count_delays() {
        let mut action = script_action("print(1)");
        action.steps.push(CustomActionStep::Hotkey {
            key: "ctrl+shift+s".to_owned(),
            delay_ms: 100,
        });
        action.steps.push(CustomActionStep::Wait {
            ms: 250,
            style: WaitStyle::Number,
        });
        action.steps.push(CustomActionStep::OpenUrl {
            url: "https://example.com/".to_owned(),
            delay_ms: 0,
        });
        action.steps.push(CustomActionStep::SwitchProfile {
            profile_id: ProfileId::new(),
            delay_ms: 0,
        });
        action.validate().unwrap();
        assert_eq!(action.steps[2].kind(), "wait");
    }

    #[test]
    fn folder_action_requires_a_single_folder_step() {
        let folder_id = ProfileId::new();
        let mut action = script_action("print(1)");
        action.steps = vec![CustomActionStep::Folder {
            profile_id: folder_id,
        }];
        action.validate().unwrap();
        let json = serde_json::to_string(&action).unwrap();
        assert!(json.contains("\"type\":\"folder\""));
        let parsed: CustomAction = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, action);
        assert_eq!(action.steps[0].kind(), "folder");

        action.steps.push(CustomActionStep::Wait {
            ms: 0,
            style: WaitStyle::Number,
        });
        let error = action.validate().unwrap_err();
        assert!(error.message().contains("exactly one folder step"));
    }

    #[test]
    fn empty_script_and_bad_url_are_rejected() {
        assert!(script_action("   ").validate().is_err());
        let mut action = script_action("print(1)");
        action.steps = vec![CustomActionStep::OpenUrl {
            url: "file:///etc/passwd".to_owned(),
            delay_ms: 0,
        }];
        assert!(action.validate().is_err());
    }

    #[test]
    fn long_waits_and_wait_before_delays_are_allowed() {
        // No upper cap: hour-long (or longer) countdowns are intentional.
        let mut action = script_action("print(1)");
        action.steps = vec![CustomActionStep::Wait {
            ms: 3_600_000,
            style: WaitStyle::Number,
        }];
        assert!(action.validate().is_ok());

        let mut action = script_action("print(1)");
        action.steps = vec![
            CustomActionStep::Wait {
                ms: 7_200_000,
                style: WaitStyle::Number,
            },
            CustomActionStep::Wait {
                ms: 86_400_000,
                style: WaitStyle::Number,
            },
        ];
        assert!(action.validate().is_ok());

        let mut action = script_action("print(1)");
        action.steps = vec![CustomActionStep::Script {
            language: ScriptLanguage::Bash,
            code: "echo ok".to_owned(),
            timeout_ms: Some(30_000),
            delay_ms: 1_200_000,
        }];
        assert!(action.validate().is_ok());

        // Script execution timeout stays bounded (it is a safety cutoff, not a wait).
        let mut action = script_action("print(1)");
        action.steps = vec![CustomActionStep::Script {
            language: ScriptLanguage::Bash,
            code: "sleep 10".to_owned(),
            timeout_ms: Some(MAX_SCRIPT_TIMEOUT_MS + 1),
            delay_ms: 0,
        }];
        assert!(action.validate().is_err());
    }

    #[test]
    fn toggle_parallel_and_initial_active_rules_hold() {
        let mut action = script_action("print(1)");
        action.feedback = FeedbackMode::Toggle;
        action.concurrency = ConcurrencyPolicy::Parallel;
        assert!(action.validate().is_err());
        let mut action = script_action("print(1)");
        action.initial_active = true;
        assert!(action.validate().is_err());
    }

    #[test]
    fn repeat_rules_are_validated_and_round_trip() {
        let mut action = script_action("print(1)");
        action.repeat_after_ms = Some(MIN_REPEAT_AFTER_MS);
        action.validate().expect("minimum repeat delay");
        let json = serde_json::to_string(&action).expect("serialize repeat");
        assert!(json.contains("\"repeat_after_ms\":100"));
        let parsed: CustomAction = serde_json::from_str(&json).expect("parse repeat");
        assert_eq!(parsed, action);

        action.repeat_after_ms = Some(MIN_REPEAT_AFTER_MS - 1);
        assert!(action.validate().is_err());
        action.repeat_after_ms = Some(60_000);

        action.feedback = FeedbackMode::Toggle;
        assert!(action.validate().is_err());
        action.feedback = FeedbackMode::Momentary;
        action.concurrency = ConcurrencyPolicy::Queue;
        assert!(action.validate().is_err());
        action.concurrency = ConcurrencyPolicy::Drop;

        action.steps = vec![CustomActionStep::Folder {
            profile_id: ProfileId::new(),
        }];
        assert!(action.validate().is_err());

        // Legacy actions omit the optional field entirely.
        let legacy = script_action("print(1)");
        let json = serde_json::to_string(&legacy).expect("serialize legacy");
        assert!(!json.contains("repeat_after_ms"));
        assert_eq!(
            serde_json::from_str::<CustomAction>(&json).expect("parse legacy"),
            legacy
        );
    }

    #[test]
    fn duplicate_ids_and_oversized_code_are_rejected() {
        let a = script_action("print(1)");
        assert!(validate_custom_actions(&[a.clone(), a.clone()]).is_err());
        let huge = format!("print('{}')", "x".repeat(MAX_SCRIPT_CODE_BYTES));
        assert!(script_action(&huge).validate().is_err());
    }
}
