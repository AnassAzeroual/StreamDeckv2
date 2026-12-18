//! Action definitions and the validated action registry.
//!
//! `[[actions]]` in `server.toml` deserializes directly into [`ActionDef`].
//! Deserialization rejects unknown fields and relies on the protocol newtypes
//! for identifier/name/icon/color validation. [`ActionRegistry::new`] performs
//! the cross-field validation that serde cannot express: duplicate IDs, step
//! and delay bounds, macro validation, script references, `toggle`+`parallel`
//! rejection, and `initial_active` only for toggle actions.
//!
//! The registry is immutable after construction and is shared by the engine
//! actor and every session (the public catalog is derived from it).

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use serde::Deserialize;
use streamdeck_input::{MAX_MACRO_OPS, MacroOp, validate_macro};
pub use streamdeck_protocol::ConcurrencyPolicy;
use streamdeck_protocol::{
    ActionCatalog, ActionDescriptor, ActionId, ColorHex, DisplayName, FeedbackMode, IconName,
    MAX_ACTIONS_IN_CATALOG, ProfileId,
};
use streamdeck_script::ScriptId;
use thiserror::Error;

/// Maximum number of steps in one action.
pub const MAX_STEPS: usize = 32;
/// Maximum `delay_ms` after a single `script`/`macro` step (60 seconds).
pub const MAX_STEP_DELAY_MS: u64 = 60_000;
/// Maximum duration of a single `wait` step (10 minutes).
pub const MAX_WAIT_MS: u64 = 600_000;
/// Maximum total declared step delay (sum of `delay_ms` and `wait.ms`) for one
/// action (10 minutes).
pub const MAX_TOTAL_DELAY_MS: u64 = 600_000;
/// Maximum characters in an action description.
pub const MAX_DESCRIPTION_CHARS: usize = 160;
/// Maximum macro operations in one `macro` step.
///
/// Matches `streamdeck_input::MAX_MACRO_OPS`; the action layer additionally
/// enforces the non-empty lower bound.
pub const MAX_MACRO_OPS_PER_STEP: usize = MAX_MACRO_OPS;

/// One step of an action sequence.
///
/// Serialized with an internal `type` tag (`script`, `macro`, `wait`,
/// `open_url`, `launch`, `switch_profile`); unknown fields are rejected.
/// `delay_ms` on non-wait steps is applied *after* the step completes and is
/// cancellation-aware. `wait` has no `delay_ms`.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionStep {
    /// Run a server-side script (preflight -> spawn -> bounded capture).
    Script {
        /// Reference to a `[[scripts]]` entry or an app-authored inline script.
        script: ScriptId,
        /// Delay applied after the script completes.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Send a validated macro batch to the input worker atomically.
    Macro {
        /// Non-empty list of typed macro operations.
        ops: Vec<MacroOp>,
        /// Delay applied after the macro batch completes.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Open an HTTP(S) URL in the default browser.
    OpenUrl {
        /// Validated URL.
        url: String,
        /// Delay applied after the URL is handed to the OS.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Launch an application/file directly (no shell) with arguments.
    Launch {
        /// Executable, application path, or document to open.
        target: String,
        /// Fixed arguments passed after the target.
        #[serde(default)]
        args: Vec<String>,
        /// Delay applied after the process spawns.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Switch the server's shared active profile (all clients follow).
    SwitchProfile {
        /// Target profile that must exist in the shared set.
        profile_id: ProfileId,
        /// Delay applied after the switch.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Sleep for `ms` milliseconds, cancellation-aware.
    Wait {
        /// Duration to wait.
        ms: u64,
    },
}

impl ActionStep {
    /// Delay applied after this step completes, in milliseconds.
    #[must_use]
    pub const fn delay_ms(&self) -> u64 {
        match self {
            Self::Script { delay_ms, .. }
            | Self::Macro { delay_ms, .. }
            | Self::OpenUrl { delay_ms, .. }
            | Self::Launch { delay_ms, .. }
            | Self::SwitchProfile { delay_ms, .. } => *delay_ms,
            Self::Wait { ms } => *ms,
        }
    }

    /// Human-readable step kind for diagnostics.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Script { .. } => "script",
            Self::Macro { .. } => "macro",
            Self::OpenUrl { .. } => "open_url",
            Self::Launch { .. } => "launch",
            Self::SwitchProfile { .. } => "switch_profile",
            Self::Wait { .. } => "wait",
        }
    }
}

/// Validated action definition. Deserialized from one `[[actions]]` table.
///
/// `id`, `name`, and `steps` are required. Optional fields default to:
/// `description = None`, `icon = "command"`, `color = None`,
/// `feedback = "momentary"`, `initial_active = false`, `concurrency = "drop"`,
/// `enabled = true`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionDef {
    /// Stable action ID; unique across the catalog.
    pub id: ActionId,
    /// Catalog display name.
    pub name: DisplayName,
    /// Optional catalog description.
    #[serde(default)]
    pub description: Option<String>,
    /// Catalog icon; defaults to `command`.
    #[serde(default)]
    pub icon: IconName,
    /// Optional catalog accent color.
    #[serde(default)]
    pub color: Option<ColorHex>,
    /// Momentary (flash) or toggle (persistent `active`).
    #[serde(default)]
    pub feedback: FeedbackMode,
    /// Initial toggle state; only valid with `feedback = "toggle"`.
    #[serde(default)]
    pub initial_active: bool,
    /// Admission policy for concurrent requests.
    #[serde(default)]
    pub concurrency: ConcurrencyPolicy,
    /// Disabled actions stay in the catalog but cannot execute.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Ordered, non-empty execution steps.
    pub steps: Vec<ActionStep>,
}

const fn default_enabled() -> bool {
    true
}

impl ActionDef {
    /// Whether this action flips `active` after a successful run.
    #[must_use]
    pub const fn is_toggle(&self) -> bool {
        matches!(self.feedback, FeedbackMode::Toggle)
    }

    /// Public catalog descriptor; execution details are never included.
    #[must_use]
    pub fn descriptor(&self) -> ActionDescriptor {
        ActionDescriptor {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            icon: self.icon,
            color: self.color.clone(),
            feedback: self.feedback,
            enabled: self.enabled,
        }
    }
}

/// Structural validation error for the action configuration.
#[derive(Debug, Error)]
pub enum ActionConfigError {
    /// More actions than the protocol catalog limit.
    #[error("too many actions: {count} configured, maximum is {max}")]
    TooManyActions {
        /// Number of configured actions.
        count: usize,
        /// Protocol catalog limit.
        max: usize,
    },
    /// Two actions share an ID.
    #[error("action \"{id}\": duplicate action id")]
    DuplicateId {
        /// Duplicated action ID.
        id: ActionId,
    },
    /// A step list was empty.
    #[error("action \"{id}\": steps must not be empty")]
    EmptySteps {
        /// Action ID.
        id: ActionId,
    },
    /// Too many steps.
    #[error("action \"{id}\": {count} steps configured, maximum is {max}")]
    TooManySteps {
        /// Action ID.
        id: ActionId,
        /// Number of steps.
        count: usize,
        /// Maximum permitted steps.
        max: usize,
    },
    /// Invalid description text.
    #[error("action \"{id}\": description {reason}")]
    InvalidDescription {
        /// Action ID.
        id: ActionId,
        /// What is wrong with the description.
        reason: &'static str,
    },
    /// A script step references an unknown script.
    #[error("action \"{id}\" step {step}: script \"{script}\" is not defined in [[scripts]]")]
    UnknownScript {
        /// Action ID.
        id: ActionId,
        /// One-based step number.
        step: usize,
        /// Referenced script ID.
        script: ScriptId,
    },
    /// A `script`/`macro` step delay exceeds the per-step limit.
    #[error("action \"{id}\" step {step}: delay_ms {delay_ms} exceeds maximum {max}")]
    StepDelayTooLarge {
        /// Action ID.
        id: ActionId,
        /// One-based step number.
        step: usize,
        /// Configured delay.
        delay_ms: u64,
        /// Maximum permitted delay.
        max: u64,
    },
    /// A `wait` step exceeds the maximum wait.
    #[error("action \"{id}\" step {step}: wait {ms} ms exceeds maximum {max} ms")]
    WaitTooLarge {
        /// Action ID.
        id: ActionId,
        /// One-based step number.
        step: usize,
        /// Configured wait.
        ms: u64,
        /// Maximum permitted wait.
        max: u64,
    },
    /// The sum of declared delays exceeds the per-action limit.
    #[error("action \"{id}\": total declared delay {total_ms} ms exceeds maximum {max} ms")]
    TotalDelayTooLarge {
        /// Action ID.
        id: ActionId,
        /// Sum of all step delays and waits.
        total_ms: u64,
        /// Maximum permitted total.
        max: u64,
    },
    /// A macro step has zero operations or too many operations.
    #[error("action \"{id}\" step {step}: macro must contain 1..={max} operations, found {count}")]
    MacroOpCount {
        /// Action ID.
        id: ActionId,
        /// One-based step number.
        step: usize,
        /// Number of operations supplied.
        count: usize,
        /// Maximum permitted operations.
        max: usize,
    },
    /// A macro step failed `streamdeck-input` validation.
    #[error("action \"{id}\" step {step}: invalid macro: {reason}")]
    InvalidMacro {
        /// Action ID.
        id: ActionId,
        /// One-based step number.
        step: usize,
        /// Validation error from `streamdeck-input`.
        reason: String,
    },
    /// `parallel` concurrency combined with `toggle` feedback.
    #[error("action \"{id}\": concurrency \"parallel\" is not allowed with feedback \"toggle\"")]
    ToggleParallel {
        /// Action ID.
        id: ActionId,
    },
    /// `initial_active` set on a momentary action.
    #[error("action \"{id}\": initial_active is only allowed with feedback \"toggle\"")]
    InitialActiveOnMomentary {
        /// Action ID.
        id: ActionId,
    },
    /// A non-macro step has an invalid field.
    #[error("action \"{id}\" step {step}: {reason}")]
    InvalidStep {
        /// Action ID.
        id: ActionId,
        /// One-based step number.
        step: usize,
        /// What is wrong with the step.
        reason: String,
    },
}

/// Immutable, validated registry of actions in catalog order.
#[derive(Clone, Debug)]
pub struct ActionRegistry {
    definitions: Vec<Arc<ActionDef>>,
    index: HashMap<ActionId, usize>,
    catalog: ActionCatalog,
}

impl ActionRegistry {
    /// Validate `definitions` against the known script IDs and build a registry.
    ///
    /// Validation is all-or-nothing; the returned error points at the first
    /// problem with the action ID and step number.
    ///
    /// # Errors
    ///
    /// Returns [`ActionConfigError`] for duplicate IDs, an empty/oversized
    /// step list, an oversized description, an unknown script reference,
    /// out-of-range delays, invalid macro operations, `toggle` combined with
    /// `parallel`, `initial_active` on a momentary action, or more actions than
    /// the protocol catalog allows.
    pub fn new(
        definitions: Vec<ActionDef>,
        known_scripts: impl IntoIterator<Item = ScriptId>,
    ) -> Result<Self, ActionConfigError> {
        if definitions.len() > MAX_ACTIONS_IN_CATALOG {
            return Err(ActionConfigError::TooManyActions {
                count: definitions.len(),
                max: MAX_ACTIONS_IN_CATALOG,
            });
        }
        let known: HashSet<ScriptId> = known_scripts.into_iter().collect();
        let mut index = HashMap::with_capacity(definitions.len());
        let mut registered = Vec::with_capacity(definitions.len());
        let mut catalog_actions = Vec::with_capacity(definitions.len());

        for definition in definitions {
            validate_definition(&definition, &known)?;
            if index
                .insert(definition.id.clone(), registered.len())
                .is_some()
            {
                return Err(ActionConfigError::DuplicateId {
                    id: definition.id.clone(),
                });
            }
            catalog_actions.push(definition.descriptor());
            registered.push(Arc::new(definition));
        }

        Ok(Self {
            definitions: registered,
            index,
            catalog: ActionCatalog {
                actions: catalog_actions,
            },
        })
    }

    /// Look up one action definition by ID.
    #[must_use]
    pub fn definition(&self, id: &ActionId) -> Option<&ActionDef> {
        self.index
            .get(id)
            .and_then(|index| self.definitions.get(*index))
            .map(Arc::as_ref)
    }

    /// Look up one action definition by ID, returning a cheap shared handle.
    #[must_use]
    pub fn definition_owned(&self, id: &ActionId) -> Option<Arc<ActionDef>> {
        self.index
            .get(id)
            .and_then(|index| self.definitions.get(*index))
            .cloned()
    }

    /// Public action catalog sent in `hello_accepted`.
    #[must_use]
    pub const fn catalog(&self) -> &ActionCatalog {
        &self.catalog
    }

    /// All definitions in catalog order.
    #[must_use]
    pub fn definitions(&self) -> &[Arc<ActionDef>] {
        &self.definitions
    }

    /// Initial `(action_id, active)` pairs for the state store, in catalog
    /// order. Only toggle actions can start active.
    #[must_use]
    pub fn initial_states(&self) -> Vec<(ActionId, bool)> {
        self.definitions
            .iter()
            .map(|definition| (definition.id.clone(), definition.initial_active))
            .collect()
    }

    /// Number of registered actions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.definitions.len()
    }

    /// Whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.definitions.is_empty()
    }
}

fn validate_definition(
    definition: &ActionDef,
    known_scripts: &HashSet<ScriptId>,
) -> Result<(), ActionConfigError> {
    let id = &definition.id;

    if definition.steps.is_empty() {
        return Err(ActionConfigError::EmptySteps { id: id.clone() });
    }
    if definition.steps.len() > MAX_STEPS {
        return Err(ActionConfigError::TooManySteps {
            id: id.clone(),
            count: definition.steps.len(),
            max: MAX_STEPS,
        });
    }

    if let Some(description) = &definition.description {
        if description.trim().is_empty() {
            return Err(ActionConfigError::InvalidDescription {
                id: id.clone(),
                reason: "must not be empty",
            });
        }
        if description.chars().any(char::is_control) {
            return Err(ActionConfigError::InvalidDescription {
                id: id.clone(),
                reason: "must not contain control characters",
            });
        }
        if description.trim() != description {
            return Err(ActionConfigError::InvalidDescription {
                id: id.clone(),
                reason: "must not start or end with whitespace",
            });
        }
        if description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(ActionConfigError::InvalidDescription {
                id: id.clone(),
                reason: "must be at most 160 characters",
            });
        }
    }

    if definition.is_toggle() && definition.concurrency == ConcurrencyPolicy::Parallel {
        return Err(ActionConfigError::ToggleParallel { id: id.clone() });
    }
    if !definition.is_toggle() && definition.initial_active {
        return Err(ActionConfigError::InitialActiveOnMomentary { id: id.clone() });
    }

    let mut total_delay_ms: u64 = 0;
    for (offset, step) in definition.steps.iter().enumerate() {
        let step_number = offset + 1;
        match step {
            ActionStep::Script { script, delay_ms } => {
                if !known_scripts.contains(script) {
                    return Err(ActionConfigError::UnknownScript {
                        id: id.clone(),
                        step: step_number,
                        script: script.clone(),
                    });
                }
                validate_delay(id, step_number, *delay_ms)?;
                total_delay_ms = total_delay_ms.saturating_add(*delay_ms);
            }
            ActionStep::Macro { ops, delay_ms } => {
                if ops.is_empty() || ops.len() > MAX_MACRO_OPS_PER_STEP {
                    return Err(ActionConfigError::MacroOpCount {
                        id: id.clone(),
                        step: step_number,
                        count: ops.len(),
                        max: MAX_MACRO_OPS_PER_STEP,
                    });
                }
                validate_macro(ops).map_err(|err| ActionConfigError::InvalidMacro {
                    id: id.clone(),
                    step: step_number,
                    reason: err.to_string(),
                })?;
                validate_delay(id, step_number, *delay_ms)?;
                total_delay_ms = total_delay_ms.saturating_add(*delay_ms);
            }
            ActionStep::OpenUrl { url, delay_ms } => {
                validate_open_url(id, step_number, url)?;
                validate_delay(id, step_number, *delay_ms)?;
                total_delay_ms = total_delay_ms.saturating_add(*delay_ms);
            }
            ActionStep::Launch {
                target,
                args,
                delay_ms,
            } => {
                validate_launch(id, step_number, target, args)?;
                validate_delay(id, step_number, *delay_ms)?;
                total_delay_ms = total_delay_ms.saturating_add(*delay_ms);
            }
            ActionStep::SwitchProfile {
                profile_id: _,
                delay_ms,
            } => {
                validate_delay(id, step_number, *delay_ms)?;
                total_delay_ms = total_delay_ms.saturating_add(*delay_ms);
            }
            ActionStep::Wait { ms } => {
                if *ms > MAX_WAIT_MS {
                    return Err(ActionConfigError::WaitTooLarge {
                        id: id.clone(),
                        step: step_number,
                        ms: *ms,
                        max: MAX_WAIT_MS,
                    });
                }
                total_delay_ms = total_delay_ms.saturating_add(*ms);
            }
        }
    }

    if total_delay_ms > MAX_TOTAL_DELAY_MS {
        return Err(ActionConfigError::TotalDelayTooLarge {
            id: id.clone(),
            total_ms: total_delay_ms,
            max: MAX_TOTAL_DELAY_MS,
        });
    }
    Ok(())
}

fn validate_open_url(id: &ActionId, step: usize, url: &str) -> Result<(), ActionConfigError> {
    let invalid = |reason: &str| ActionConfigError::InvalidStep {
        id: id.clone(),
        step,
        reason: reason.to_owned(),
    };
    if url.is_empty() || url.chars().count() > 2048 {
        return Err(invalid("url must be 1-2048 characters"));
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(invalid("url must start with http:// or https://"));
    }
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '"')
    {
        return Err(invalid(
            "url must not contain whitespace, quotes, or control characters",
        ));
    }
    Ok(())
}

fn validate_launch(
    id: &ActionId,
    step: usize,
    target: &str,
    args: &[String],
) -> Result<(), ActionConfigError> {
    let invalid = |reason: &str| ActionConfigError::InvalidStep {
        id: id.clone(),
        step,
        reason: reason.to_owned(),
    };
    if target.trim().is_empty() || target.chars().count() > 512 {
        return Err(invalid("launch target must be 1-512 characters"));
    }
    if target.chars().any(char::is_control) {
        return Err(invalid("launch target must not contain control characters"));
    }
    if args.len() > 16 {
        return Err(invalid("launch accepts at most 16 arguments"));
    }
    if args
        .iter()
        .any(|arg| arg.chars().count() > 512 || arg.contains('\0'))
    {
        return Err(invalid(
            "launch arguments must be at most 512 characters and contain no NUL",
        ));
    }
    Ok(())
}

fn validate_delay(id: &ActionId, step: usize, delay_ms: u64) -> Result<(), ActionConfigError> {
    if delay_ms > MAX_STEP_DELAY_MS {
        return Err(ActionConfigError::StepDelayTooLarge {
            id: id.clone(),
            step,
            delay_ms,
            max: MAX_STEP_DELAY_MS,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use serde_json::json;

    fn script_id(value: &str) -> ScriptId {
        serde_json::from_value(json!(value)).expect("valid script id")
    }

    fn parse_action(value: serde_json::Value) -> ActionDef {
        serde_json::from_value(value).expect("valid action definition")
    }

    fn known() -> HashSet<ScriptId> {
        ["hello_python", "obs_record_toggle"]
            .into_iter()
            .map(script_id)
            .collect()
    }

    fn registry_from(values: Vec<serde_json::Value>) -> Result<ActionRegistry, ActionConfigError> {
        ActionRegistry::new(values.into_iter().map(parse_action).collect(), known())
    }

    fn minimal(id: &str) -> serde_json::Value {
        json!({
            "id": id,
            "name": "Test Action",
            "steps": [{"type": "wait", "ms": 10}],
        })
    }

    #[test]
    fn defaults_and_catalog_descriptor() {
        let registry = registry_from(vec![minimal("volume.up")]).expect("registry");
        let definition = registry
            .definition(&ActionId::new("volume.up").unwrap())
            .unwrap();
        assert_eq!(definition.feedback, FeedbackMode::Momentary);
        assert_eq!(definition.concurrency, ConcurrencyPolicy::Drop);
        assert!(definition.enabled);
        assert_eq!(definition.icon, IconName::Command);
        assert!(!definition.initial_active);
        assert!(definition.description.is_none());
        assert!(definition.color.is_none());

        let catalog = registry.catalog();
        assert_eq!(catalog.actions.len(), 1);
        assert_eq!(catalog.actions[0].id.as_str(), "volume.up");
        assert_eq!(catalog.actions[0].name.as_str(), "Test Action");
        assert_eq!(catalog.actions[0].feedback, FeedbackMode::Momentary);
        assert!(catalog.actions[0].enabled);
    }

    #[test]
    fn full_action_parses_all_fields() {
        let definition = parse_action(json!({
            "id": "mic.toggle",
            "name": "Microphone",
            "description": "Toggle the default microphone",
            "icon": "mic",
            "color": "#38BDF8",
            "feedback": "toggle",
            "initial_active": true,
            "concurrency": "cancel_previous",
            "enabled": false,
            "steps": [
                {"type": "macro", "ops": [{"type": "key_tap", "key": "volumeup"}], "delay_ms": 50},
                {"type": "wait", "ms": 250},
                {"type": "script", "script": "hello_python", "delay_ms": 10}
            ],
        }));
        assert_eq!(definition.icon, IconName::Mic);
        assert_eq!(definition.color.as_ref().unwrap().as_str(), "#38bdf8");
        assert!(definition.is_toggle());
        assert!(definition.initial_active);
        assert_eq!(definition.concurrency, ConcurrencyPolicy::CancelPrevious);
        assert!(!definition.enabled);
        assert_eq!(definition.steps.len(), 3);
        assert_eq!(definition.steps[0].delay_ms(), 50);
        assert_eq!(definition.steps[1].delay_ms(), 250);
        assert_eq!(definition.steps[2].kind(), "script");

        let registry = ActionRegistry::new(vec![definition], known()).expect("registry");
        let descriptor = &registry.catalog().actions[0];
        assert_eq!(
            descriptor.description.as_deref(),
            Some("Toggle the default microphone")
        );
        assert!(descriptor.color.is_some());
    }

    #[test]
    fn unknown_action_fields_are_rejected() {
        let mut value = minimal("volume.up");
        value["typo"] = json!(true);
        let err = serde_json::from_value::<ActionDef>(value).expect_err("unknown field");
        assert!(err.to_string().contains("typo"), "error: {err}");
    }

    #[test]
    fn unknown_step_fields_are_rejected() {
        let outcome = serde_json::from_value::<ActionStep>(json!({
            "type": "wait", "ms": 5, "delay_ms": 10
        }));
        assert!(outcome.is_err());
        let outcome = serde_json::from_value::<ActionStep>(json!({
            "type": "script", "script": "hello_python", "extra": 1
        }));
        assert!(outcome.is_err());
        let outcome = serde_json::from_value::<ActionStep>(json!({"type": "bogus"}));
        assert!(outcome.is_err());
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let err =
            registry_from(vec![minimal("volume.up"), minimal("volume.up")]).expect_err("duplicate");
        assert!(matches!(err, ActionConfigError::DuplicateId { .. }));
    }

    #[test]
    fn empty_and_oversized_step_lists_are_rejected() {
        let mut empty = minimal("volume.up");
        empty["steps"] = json!([]);
        assert!(matches!(
            registry_from(vec![empty]).expect_err("empty"),
            ActionConfigError::EmptySteps { .. }
        ));

        let steps: Vec<serde_json::Value> =
            (0..33).map(|_| json!({"type": "wait", "ms": 1})).collect();
        let mut too_many = minimal("volume.up");
        too_many["steps"] = json!(steps);
        assert!(matches!(
            registry_from(vec![too_many]).expect_err("too many steps"),
            ActionConfigError::TooManySteps { .. }
        ));
    }

    #[test]
    fn unknown_script_reference_is_rejected() {
        let mut value = minimal("demo.python");
        value["steps"] = json!([{"type": "script", "script": "does_not_exist"}]);
        let err = registry_from(vec![value]).expect_err("unknown script");
        assert!(matches!(err, ActionConfigError::UnknownScript { .. }));
        assert!(err.to_string().contains("does_not_exist"));
    }

    #[test]
    fn script_reference_to_known_script_is_accepted() {
        let mut value = minimal("demo.python");
        value["steps"] = json!([{"type": "script", "script": "hello_python"}]);
        assert!(registry_from(vec![value]).is_ok());
    }

    #[test]
    fn macro_ops_bounds_and_validation_are_enforced() {
        let mut empty = minimal("macro.demo");
        empty["steps"] = json!([{"type": "macro", "ops": []}]);
        assert!(matches!(
            registry_from(vec![empty]).expect_err("empty macro"),
            ActionConfigError::MacroOpCount { .. }
        ));

        let ops: Vec<serde_json::Value> = (0..257)
            .map(|_| json!({"type": "key_tap", "key": "a"}))
            .collect();
        let mut too_many = minimal("macro.demo");
        too_many["steps"] = json!([{"type": "macro", "ops": ops}]);
        assert!(matches!(
            registry_from(vec![too_many]).expect_err("too many ops"),
            ActionConfigError::MacroOpCount { .. }
        ));

        // Unbalanced key_down (input validation) is rejected.
        let mut unbalanced = minimal("macro.demo");
        unbalanced["steps"] =
            json!([{"type": "macro", "ops": [{"type": "key_down", "key": "ctrl"}]}]);
        let err = registry_from(vec![unbalanced]).expect_err("unbalanced");
        assert!(matches!(err, ActionConfigError::InvalidMacro { .. }));

        // Unknown macro key names are rejected while deserializing the action.
        let mut bad_key = minimal("macro.demo");
        bad_key["steps"] =
            json!([{"type": "macro", "ops": [{"type": "key_tap", "key": "notakey"}]}]);
        assert!(
            serde_json::from_value::<ActionDef>(bad_key).is_err(),
            "unknown macro key must be rejected at parse time"
        );

        // Valid macro with a key chord and text is accepted.
        let mut valid = minimal("macro.demo");
        valid["steps"] = json!([{
            "type": "macro",
            "ops": [
                {"type": "key_tap", "key": "ctrl+shift+s", "delay_ms": 50},
                {"type": "text", "text": "StreamDeck v2"},
            ],
            "delay_ms": 200
        }]);
        assert!(registry_from(vec![valid]).is_ok());
    }

    #[test]
    fn delay_bounds_are_enforced() {
        let mut delay_too_large = minimal("multi.demo");
        delay_too_large["steps"] = json!([
            {"type": "wait", "ms": 60_000},
            {"type": "script", "script": "hello_python", "delay_ms": 60_001}
        ]);
        assert!(matches!(
            registry_from(vec![delay_too_large]).expect_err("delay"),
            ActionConfigError::StepDelayTooLarge { .. }
        ));

        let mut wait_too_large = minimal("multi.demo");
        wait_too_large["steps"] = json!([{"type": "wait", "ms": 600_001}]);
        assert!(matches!(
            registry_from(vec![wait_too_large]).expect_err("wait"),
            ActionConfigError::WaitTooLarge { .. }
        ));

        // 10 minutes total is allowed; one more millisecond is not.
        let allowed: Vec<serde_json::Value> = vec![
            json!({"type": "wait", "ms": 300_000}),
            json!({"type": "wait", "ms": 300_000}),
        ];
        let mut at_limit = minimal("multi.demo");
        at_limit["steps"] = json!(allowed);
        assert!(registry_from(vec![at_limit]).is_ok());

        let over: Vec<serde_json::Value> = vec![
            json!({"type": "wait", "ms": 300_000}),
            json!({"type": "wait", "ms": 300_000}),
            json!({"type": "wait", "ms": 1}),
        ];
        let mut over_limit = minimal("multi.demo");
        over_limit["steps"] = json!(over);
        assert!(matches!(
            registry_from(vec![over_limit]).expect_err("total delay"),
            ActionConfigError::TotalDelayTooLarge { .. }
        ));
    }

    #[test]
    fn toggle_and_parallel_are_rejected() {
        let mut value = minimal("brb.toggle");
        value["feedback"] = json!("toggle");
        value["concurrency"] = json!("parallel");
        let err = registry_from(vec![value]).expect_err("toggle parallel");
        assert!(matches!(err, ActionConfigError::ToggleParallel { .. }));
    }

    #[test]
    fn initial_active_only_allowed_for_toggle() {
        let mut value = minimal("volume.up");
        value["initial_active"] = json!(true);
        let err = registry_from(vec![value]).expect_err("initial active");
        assert!(matches!(
            err,
            ActionConfigError::InitialActiveOnMomentary { .. }
        ));

        let mut toggle = minimal("mic.toggle");
        toggle["feedback"] = json!("toggle");
        toggle["initial_active"] = json!(true);
        toggle["concurrency"] = json!("parallel");
        // Toggle is allowed with parallel? No: explicitly rejected.
        assert!(matches!(
            registry_from(vec![toggle]).expect_err("parallel toggle"),
            ActionConfigError::ToggleParallel { .. }
        ));
    }

    #[test]
    fn description_bounds_are_enforced() {
        let mut long = minimal("volume.up");
        long["description"] = json!("x".repeat(161));
        assert!(matches!(
            registry_from(vec![long]).expect_err("long"),
            ActionConfigError::InvalidDescription { .. }
        ));

        let mut control = minimal("volume.up");
        control["description"] = json!("bad\ndescription");
        assert!(matches!(
            registry_from(vec![control]).expect_err("control"),
            ActionConfigError::InvalidDescription { .. }
        ));

        let mut padded = minimal("volume.up");
        padded["description"] = json!(" padded ");
        assert!(matches!(
            registry_from(vec![padded]).expect_err("padded"),
            ActionConfigError::InvalidDescription { .. }
        ));
    }

    #[test]
    fn disabled_actions_remain_in_catalog() {
        let mut value = minimal("volume.up");
        value["enabled"] = json!(false);
        let registry = registry_from(vec![value]).expect("registry");
        assert_eq!(registry.catalog().actions.len(), 1);
        assert!(!registry.catalog().actions[0].enabled);
        assert!(
            !registry
                .definition(&ActionId::new("volume.up").unwrap())
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn initial_states_follow_catalog_order_and_only_toggle_can_be_active() {
        let mut toggle = minimal("mic.toggle");
        toggle["feedback"] = json!("toggle");
        toggle["initial_active"] = json!(true);
        let registry = registry_from(vec![minimal("volume.up"), toggle]).expect("registry");
        assert_eq!(
            registry.initial_states(),
            vec![
                (ActionId::new("volume.up").unwrap(), false),
                (ActionId::new("mic.toggle").unwrap(), true),
            ]
        );
    }

    #[test]
    fn registry_lookup_and_limits() {
        let registry = registry_from(vec![minimal("volume.up")]).expect("registry");
        assert!(
            registry
                .definition(&ActionId::new("volume.up").unwrap())
                .is_some()
        );
        assert!(
            registry
                .definition(&ActionId::new("missing").unwrap())
                .is_none()
        );
        assert_eq!(registry.len(), 1);
        assert!(!registry.is_empty());
        assert!(
            ActionRegistry::new(Vec::new(), known())
                .expect("empty")
                .is_empty()
        );
    }
}
