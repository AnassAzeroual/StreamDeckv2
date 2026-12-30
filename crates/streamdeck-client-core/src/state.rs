//! Authoritative action-state projection and deck-key view building.
//!
//! Reduces `Snapshot`/`ActionStateChanged`/`ExecutionFinished` events plus local
//! optimistic execution into deterministic UI state. Event ordering follows the
//! protocol: the final `ActionStateChanged` is emitted before
//! `ExecutionFinished`, but the projection also tolerates the reverse order
//! because pending requests and flashes are tracked independently.

use std::collections::BTreeMap;

use streamdeck_protocol::{
    ActionCatalog, ActionDescriptor, ActionId, ActionState, ExecutionOutcome, FeedbackMode,
    IconName, KeyAppearance, KeyBinding, KeyPlacement, KeyRole, Profile, ProfilesState, RequestId,
    RunId, ServerEvent, ShutdownReason, StateRevision, StateSnapshot, SwiperConfig, WaitStyle,
};

use crate::events::ActionFeedback;

/// How long a success/error flash stays visible.
pub const FLASH_TTL_MS: u64 = 1_200;
/// Safety expiry for optimistic pending requests if no reply/event arrives.
pub const PENDING_TTL_MS: u64 = 65_000;

/// Visual flash kind for a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashKind {
    /// Execution succeeded.
    Success,
    /// Execution failed (or the RPC failed before admission).
    Error,
    /// Execution was cancelled.
    Cancelled,
}

impl FlashKind {
    fn from_outcome(outcome: &ExecutionOutcome) -> Self {
        match outcome {
            ExecutionOutcome::Succeeded => Self::Success,
            ExecutionOutcome::Failed { .. } => Self::Error,
            ExecutionOutcome::Cancelled => Self::Cancelled,
        }
    }
}

/// Why a key cannot be executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyUnavailableReason {
    /// No server is connected (or the catalog is not synced yet).
    Offline,
    /// The bound action is not in the connected server's catalog.
    NotOnServer,
    /// The action exists but is disabled on the server.
    Disabled,
    /// Label-only decorative tile.
    Placeholder,
}

/// UI-ready state for one bound key.
///
/// The boolean fields are independent capability/indicator flags; a bitset
/// would obscure the UI model.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyView {
    /// Row-major cell index.
    pub slot: u16,
    /// Bound action, if any.
    pub action_id: Option<ActionId>,
    /// Effective label (profile override, catalog name, or fallback).
    pub label: String,
    /// Effective icon (profile override, catalog icon, or default).
    pub icon: IconName,
    /// Effective accent color as `#rrggbb`.
    pub color: Option<String>,
    /// Background, typography, and label-placement overrides.
    pub appearance: KeyAppearance,
    /// Semantic role (controller tiles are named decorative controls).
    pub role: KeyRole,
    /// Explicit grid rectangle; absent uses the row-major slot position.
    pub placement: Option<KeyPlacement>,
    /// Target/axis for interactive swipers.
    pub swiper: Option<SwiperConfig>,
    /// Whether tapping the key should send an execute request.
    pub executable: bool,
    /// Non-executable reason, if any.
    pub unavailable_reason: Option<KeyUnavailableReason>,
    /// Persistent toggle illumination.
    pub active: bool,
    /// Authoritative running flag or optimistic in-flight pointer.
    pub running: bool,
    /// This client has an in-flight execute for the action.
    pub pending: bool,
    /// Server-declared feedback mode.
    pub feedback: Option<FeedbackMode>,
    /// Current transient flash.
    pub flash: Option<FlashKind>,
    /// Optional action description for tooltips/editor.
    pub description: Option<String>,
    /// Seconds remaining on a wait/delay countdown for this action; when present
    /// the UI replaces the key icon with this number.
    pub countdown_seconds: Option<u32>,
    /// Total duration of the active wait in milliseconds (for progress rings
    /// and bars), when this action is waiting.
    pub countdown_total_ms: Option<u32>,
    /// Presentation style selected by the active Wait step.
    pub countdown_style: Option<WaitStyle>,
}

#[derive(Clone, Debug)]
struct CountdownDisplay {
    ends_at_ms: u64,
    remaining_seconds: u32,
    total_ms: u32,
    style: WaitStyle,
}

#[derive(Clone, Debug)]
struct PendingExecution {
    action_id: ActionId,
    started_ms: u64,
}

#[derive(Clone, Debug)]
struct FlashState {
    kind: FlashKind,
    message: Option<String>,
    at_ms: u64,
}

/// Effect produced by applying one protocol event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectionEffect {
    /// A full snapshot replaced the state.
    Snapshot,
    /// A newer state delta was applied.
    StateChanged(ActionState),
    /// A stale delta was ignored.
    IgnoredStale,
    /// An execution finished; drives a flash/toast.
    Feedback(ActionFeedback),
    /// Shared profiles changed on the server; the supervisor applies the state
    /// to the local profile store and emits profile events.
    ProfilesChanged(ProfilesState),
    /// The action catalog changed at runtime; the projection and supervisor
    /// replace the catalog and action states and emit a catalog event.
    CatalogChanged,
    /// A wait/countdown started, changed, or ended; UI should refresh key views.
    Countdown,
    /// The server is shutting down.
    Shutdown(ShutdownReason),
}

/// Per-connection action state and local optimistic/transient state.
#[derive(Clone, Debug, Default)]
pub struct StateProjection {
    revision: u64,
    snapshot_received: bool,
    catalog: Option<ActionCatalog>,
    states: BTreeMap<ActionId, ActionState>,
    pending: BTreeMap<RequestId, PendingExecution>,
    flashes: BTreeMap<ActionId, FlashState>,
    countdowns: BTreeMap<ActionId, CountdownDisplay>,
}

impl StateProjection {
    /// Fresh, disconnected projection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear everything (server switch).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Replace the catalog (on `HelloAccepted`).
    pub fn set_catalog(&mut self, catalog: ActionCatalog) {
        self.catalog = Some(catalog);
    }

    /// Current catalog, if any.
    #[must_use]
    pub fn catalog(&self) -> Option<&ActionCatalog> {
        self.catalog.as_ref()
    }

    /// Whether a snapshot has been received for this session.
    #[must_use]
    pub fn snapshot_received(&self) -> bool {
        self.snapshot_received
    }

    /// Current state revision (0 before the first snapshot).
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Authoritative state for one action.
    #[must_use]
    pub fn state_for(&self, action_id: &ActionId) -> Option<&ActionState> {
        self.states.get(action_id)
    }

    /// Snapshot of authoritative state (for diagnostics/DTOs).
    #[must_use]
    pub fn state_snapshot(&self) -> StateSnapshot {
        StateSnapshot {
            revision: StateRevision::new(self.revision),
            actions: self.states.values().cloned().collect(),
            countdowns: self
                .countdowns
                .iter()
                .map(
                    |(action_id, display)| streamdeck_protocol::ActionCountdown {
                        action_id: action_id.clone(),
                        remaining_ms: display.remaining_seconds.saturating_mul(1000),
                        total_ms: Some(display.total_ms),
                        style: display.style,
                    },
                )
                .collect(),
        }
    }

    /// Whether this client has an in-flight execute for the action.
    #[must_use]
    pub fn pending_for_action(&self, action_id: &ActionId) -> bool {
        self.pending
            .values()
            .any(|pending| pending.action_id == *action_id)
    }

    /// Current transient flash for an action.
    #[must_use]
    pub fn flash_for(&self, action_id: &ActionId) -> Option<FlashKind> {
        self.flashes.get(action_id).map(|flash| flash.kind)
    }

    /// Current transient flash message (for failures).
    #[must_use]
    pub fn flash_message(&self, action_id: &ActionId) -> Option<&str> {
        self.flashes
            .get(action_id)
            .and_then(|flash| flash.message.as_deref())
    }

    /// Replace all state from a snapshot; clears pending and flashes. Countdown
    /// ages are anchored to `now = 0`; use [`StateProjection::apply_snapshot_at`]
    /// with a real clock when timing matters.
    pub fn apply_snapshot(&mut self, snapshot: &StateSnapshot) {
        self.apply_snapshot_at(snapshot, 0);
    }

    /// Replace all state from a snapshot at local time `now_ms`, seeding active
    /// wait countdowns with their remaining milliseconds.
    pub fn apply_snapshot_at(&mut self, snapshot: &StateSnapshot, now_ms: u64) {
        self.states = snapshot
            .actions
            .iter()
            .map(|state| (state.action_id.clone(), state.clone()))
            .collect();
        self.countdowns = snapshot
            .countdowns
            .iter()
            .filter(|countdown| countdown.remaining_ms > 0)
            .map(|countdown| {
                (
                    countdown.action_id.clone(),
                    CountdownDisplay {
                        ends_at_ms: now_ms.saturating_add(u64::from(countdown.remaining_ms)),
                        remaining_seconds: remaining_seconds(countdown.remaining_ms),
                        total_ms: countdown.total_ms.unwrap_or(countdown.remaining_ms),
                        style: countdown.style,
                    },
                )
            })
            .collect();
        self.revision = snapshot.revision.get();
        self.snapshot_received = true;
        self.pending.clear();
        self.flashes.clear();
    }

    /// Apply one delta. Deltas at or below the current revision are ignored, and
    /// deltas before the first snapshot are dropped.
    pub fn apply_action_state(&mut self, revision: u64, state: ActionState) -> bool {
        if !self.snapshot_received || revision <= self.revision {
            return false;
        }
        self.revision = revision;
        self.states.insert(state.action_id.clone(), state);
        true
    }

    /// Mark an execute request as optimistically in flight.
    pub fn optimistic_execute(&mut self, request_id: RequestId, action_id: ActionId, now_ms: u64) {
        self.flashes.remove(&action_id);
        self.pending.insert(
            request_id,
            PendingExecution {
                action_id,
                started_ms: now_ms,
            },
        );
    }

    /// Record admission of a pending request; returns false if it is no longer
    /// pending (for example after a reconnect snapshot cleared it).
    pub fn register_execute_accepted(
        &mut self,
        request_id: RequestId,
        action_id: &ActionId,
    ) -> bool {
        matches!(
            self.pending.get(&request_id),
            Some(pending) if &pending.action_id == action_id
        )
    }

    /// Clear a pending request after the server replies that it stopped an
    /// active repeating action. A stop has no `execution_finished` event for
    /// this request; the cancelled active run reports its own terminal event.
    pub fn register_execute_stopped(
        &mut self,
        request_id: RequestId,
        action_id: &ActionId,
    ) -> bool {
        let matched = matches!(
            self.pending.get(&request_id),
            Some(pending) if &pending.action_id == action_id
        );
        if matched {
            self.pending.remove(&request_id);
        }
        matched
    }

    /// Clear a pending request after a pre-admission RPC error or timeout.
    pub fn fail_execute(
        &mut self,
        request_id: RequestId,
        action_id: ActionId,
        message: String,
        now_ms: u64,
    ) -> ActionFeedback {
        self.pending.remove(&request_id);
        let outcome = ExecutionOutcome::Failed {
            message: message.clone(),
        };
        self.flashes.insert(
            action_id.clone(),
            FlashState {
                kind: FlashKind::Error,
                message: Some(message),
                at_ms: now_ms,
            },
        );
        ActionFeedback {
            action_id,
            request_id: Some(request_id),
            run_id: None,
            outcome,
            duration_ms: 0,
        }
    }

    /// Apply an `ExecutionFinished` event: clear the matching pending request and
    /// set a success/error/cancel flash on the action.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_execution_finished(
        &mut self,
        request_id: RequestId,
        run_id: RunId,
        action_id: ActionId,
        outcome: ExecutionOutcome,
        duration_ms: u64,
        now_ms: u64,
    ) -> ActionFeedback {
        self.pending.remove(&request_id);
        let kind = FlashKind::from_outcome(&outcome);
        let message = match &outcome {
            ExecutionOutcome::Failed { message } => Some(message.clone()),
            _ => None,
        };
        self.flashes.insert(
            action_id.clone(),
            FlashState {
                kind,
                message,
                at_ms: now_ms,
            },
        );
        ActionFeedback {
            action_id,
            request_id: Some(request_id),
            run_id: Some(run_id),
            outcome,
            duration_ms,
        }
    }

    /// Remove expired flashes and stale optimistic pending entries, and advance
    /// countdown displays to their current whole-second value. Returns true when
    /// anything changed (so the caller can emit a state event).
    pub fn tick(&mut self, now_ms: u64) -> bool {
        let before_flashes = self.flashes.len();
        self.flashes
            .retain(|_, flash| now_ms.saturating_sub(flash.at_ms) < FLASH_TTL_MS);
        let before_pending = self.pending.len();
        self.pending
            .retain(|_, pending| now_ms.saturating_sub(pending.started_ms) < PENDING_TTL_MS);
        let mut countdown_changed = false;
        let ids: Vec<ActionId> = self.countdowns.keys().cloned().collect();
        for id in ids {
            let Some(countdown) = self.countdowns.get(&id) else {
                continue;
            };
            if now_ms >= countdown.ends_at_ms {
                self.countdowns.remove(&id);
                countdown_changed = true;
            } else {
                let remaining_ms = u32::try_from(countdown.ends_at_ms - now_ms).unwrap_or(u32::MAX);
                let seconds = remaining_seconds(remaining_ms);
                if let Some(countdown) = self.countdowns.get_mut(&id)
                    && countdown.remaining_seconds != seconds
                {
                    countdown.remaining_seconds = seconds;
                    countdown_changed = true;
                }
            }
        }
        before_flashes != self.flashes.len()
            || before_pending != self.pending.len()
            || countdown_changed
    }

    /// Apply one server event, returning its projection effect.
    pub fn apply_server_event(&mut self, event: ServerEvent, now_ms: u64) -> ProjectionEffect {
        match event {
            ServerEvent::Snapshot { snapshot } => {
                self.apply_snapshot_at(&snapshot, now_ms);
                ProjectionEffect::Snapshot
            }
            ServerEvent::ActionStateChanged { revision, state } => {
                if self.apply_action_state(revision.get(), state.clone()) {
                    ProjectionEffect::StateChanged(state)
                } else {
                    ProjectionEffect::IgnoredStale
                }
            }
            ServerEvent::ExecutionFinished {
                request_id,
                run_id,
                action_id,
                outcome,
                duration_ms,
                ..
            } => ProjectionEffect::Feedback(self.apply_execution_finished(
                request_id,
                run_id,
                action_id,
                outcome,
                duration_ms,
                now_ms,
            )),
            ServerEvent::ProfilesChanged { state } => ProjectionEffect::ProfilesChanged(state),
            ServerEvent::ActionCountdown {
                action_id,
                remaining_ms,
                total_ms,
                style,
            } => {
                if remaining_ms == 0 {
                    self.countdowns.remove(&action_id);
                } else {
                    self.countdowns.insert(
                        action_id,
                        CountdownDisplay {
                            ends_at_ms: now_ms.saturating_add(u64::from(remaining_ms)),
                            remaining_seconds: remaining_seconds(remaining_ms),
                            total_ms: total_ms.unwrap_or(remaining_ms),
                            style,
                        },
                    );
                }
                ProjectionEffect::Countdown
            }
            ServerEvent::CatalogChanged { catalog, state } => {
                self.catalog = Some(catalog);
                self.apply_snapshot_at(&state, now_ms);
                ProjectionEffect::CatalogChanged
            }
            // Server identity/name changes are handled by the connection
            // supervisor (header, discovery cache, stored pairing name); they do
            // not affect action state.
            ServerEvent::ServerRenamed { .. } => ProjectionEffect::IgnoredStale,
            ServerEvent::ServerShutdown { reason, .. } => ProjectionEffect::Shutdown(reason),
        }
    }

    /// Build key views for a profile using the current catalog/state.
    ///
    /// Precedence: offline/missing/disabled/placeholder → running (state or
    /// optimistic pending) → active → flash → idle.
    #[must_use]
    pub fn build_key_views(&self, profile: &Profile, connected: bool) -> Vec<KeyView> {
        let mut keys = profile.keys.clone();
        keys.sort_by_key(|binding| binding.slot.get());
        keys.into_iter()
            .map(|binding| self.key_view(&binding, connected))
            .collect()
    }

    fn key_view(&self, binding: &KeyBinding, connected: bool) -> KeyView {
        let descriptor: Option<&ActionDescriptor> = binding
            .action_id
            .as_ref()
            .and_then(|id| self.catalog.as_ref().and_then(|catalog| catalog.get(id)));
        let action_id = binding.action_id.clone();

        let label = binding
            .label
            .as_ref()
            .map(|label| label.as_str().to_owned())
            .or_else(|| descriptor.map(|descriptor| descriptor.name.as_str().to_owned()))
            .or_else(|| action_id.as_ref().map(std::string::ToString::to_string))
            .unwrap_or_else(|| "Unavailable".to_owned());
        let icon = binding
            .icon
            .or_else(|| descriptor.map(|descriptor| descriptor.icon))
            .unwrap_or_default();
        let color = binding
            .color
            .as_ref()
            .map(|color| color.as_str().to_owned())
            .or_else(|| {
                descriptor.and_then(|descriptor| {
                    descriptor
                        .color
                        .as_ref()
                        .map(|color| color.as_str().to_owned())
                })
            });

        let (executable, unavailable_reason) = match &action_id {
            None => (false, Some(KeyUnavailableReason::Placeholder)),
            Some(_) if !connected || self.catalog.is_none() => {
                (false, Some(KeyUnavailableReason::Offline))
            }
            Some(_) => match descriptor {
                None => (false, Some(KeyUnavailableReason::NotOnServer)),
                Some(descriptor) if !descriptor.enabled => {
                    (false, Some(KeyUnavailableReason::Disabled))
                }
                Some(_) => (true, None),
            },
        };

        let state = action_id.as_ref().and_then(|id| self.states.get(id));
        let pending = action_id
            .as_ref()
            .is_some_and(|id| self.pending_for_action(id));
        let active = state.is_some_and(|state| state.active);
        let running = state.is_some_and(|state| state.running) || pending;
        let flash = action_id.as_ref().and_then(|id| self.flash_for(id));
        let feedback = descriptor.map(|descriptor| descriptor.feedback);
        let description = descriptor.and_then(|descriptor| descriptor.description.clone());
        let countdown = action_id.as_ref().and_then(|id| self.countdowns.get(id));
        let countdown_seconds = countdown.map(|countdown| countdown.remaining_seconds);

        KeyView {
            slot: binding.slot.get(),
            action_id,
            label,
            icon,
            color,
            appearance: binding.appearance.clone().unwrap_or_default(),
            role: binding.role,
            placement: binding.placement,
            swiper: binding.swiper,
            executable,
            unavailable_reason,
            active,
            running,
            pending,
            feedback,
            flash,
            description,
            countdown_seconds,
            countdown_total_ms: countdown.map(|countdown| countdown.total_ms),
            countdown_style: countdown.map(|countdown| countdown.style),
        }
    }
}

fn remaining_seconds(ms: u32) -> u32 {
    ms.div_ceil(1000).max(1)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use streamdeck_protocol::{
        ActionCountdown, ActionDescriptor, Appearance, ColorHex, DisplayName, KeyLabel,
        ProfileName, ServerId, SlotIndex, StateSnapshot, TimestampMs,
    };

    fn action_id(value: &str) -> ActionId {
        ActionId::new(value).expect("valid action id")
    }

    fn descriptor(id: &str, feedback: FeedbackMode, enabled: bool) -> ActionDescriptor {
        ActionDescriptor {
            id: action_id(id),
            name: DisplayName::new(format!("Action {id}")).expect("name"),
            description: Some(format!("Runs {id}")),
            icon: IconName::Zap,
            color: Some(ColorHex::new("#38bdf8").expect("color")),
            feedback,
            enabled,
        }
    }

    fn projection_with_catalog() -> StateProjection {
        let mut projection = StateProjection::new();
        projection.set_catalog(ActionCatalog {
            actions: vec![
                descriptor("mic.toggle", FeedbackMode::Toggle, true),
                descriptor("obs.record", FeedbackMode::Momentary, true),
                descriptor("old.action", FeedbackMode::Momentary, false),
            ],
        });
        projection
    }

    fn snapshot(revision: u64, states: Vec<ActionState>) -> StateSnapshot {
        StateSnapshot {
            revision: StateRevision::new(revision),
            actions: states,
            countdowns: Vec::new(),
        }
    }

    fn state(id: &str, active: bool, running: bool) -> ActionState {
        ActionState {
            action_id: action_id(id),
            active,
            running,
            updated_at_ms: TimestampMs::from_unix_ms(1),
        }
    }

    fn profile_with(keys: Vec<KeyBinding>) -> Profile {
        let mut profile = Profile::new(
            ProfileName::new("Test Profile").expect("name"),
            streamdeck_protocol::GridLayout::KEYS_15,
        );
        profile.appearance = Appearance::default();
        profile.keys = keys;
        profile
    }

    fn binding(slot: u16, action: Option<&str>, label: Option<&str>) -> KeyBinding {
        KeyBinding {
            slot: SlotIndex::new(slot),
            action_id: action.map(action_id),
            label: label.map(|text| KeyLabel::new(text).expect("label")),
            icon: None,
            color: None,
            appearance: None,
            placement: None,
            role: Default::default(),
            swiper: None,
        }
    }

    #[test]
    fn snapshot_then_deltas_respect_revision_order() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(7, vec![state("mic.toggle", false, false)]));
        assert!(projection.snapshot_received());
        assert_eq!(projection.revision(), 7);
        assert!(
            !projection
                .state_for(&action_id("mic.toggle"))
                .expect("state")
                .active
        );

        let applied = projection.apply_action_state(8, state("mic.toggle", true, false));
        assert!(applied);
        assert!(
            projection
                .state_for(&action_id("mic.toggle"))
                .expect("state")
                .active
        );
        assert_eq!(projection.revision(), 8);

        // Stale delta is ignored.
        assert!(!projection.apply_action_state(8, state("mic.toggle", false, false)));
        assert!(!projection.apply_action_state(5, state("mic.toggle", false, false)));
        assert!(
            projection
                .state_for(&action_id("mic.toggle"))
                .expect("state")
                .active
        );
    }

    #[test]
    fn deltas_before_snapshot_are_ignored() {
        let mut projection = projection_with_catalog();
        assert!(!projection.apply_action_state(3, state("mic.toggle", true, false)));
        assert_eq!(projection.revision(), 0);
        assert!(projection.state_for(&action_id("mic.toggle")).is_none());
    }

    #[test]
    fn optimistic_execute_and_finished_feedback() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(1, vec![state("mic.toggle", false, false)]));
        let request_id = RequestId::new();
        let action = action_id("mic.toggle");

        projection.optimistic_execute(request_id, action.clone(), 1_000);
        assert!(projection.pending_for_action(&action));
        let views = projection.build_key_views(
            &profile_with(vec![binding(0, Some("mic.toggle"), Some("Mic"))]),
            true,
        );
        assert!(views[0].running);
        assert!(views[0].pending);
        assert!(views[0].executable);

        assert!(projection.register_execute_accepted(request_id, &action));

        // Protocol norm: final ActionStateChanged first, then ExecutionFinished.
        let final_state = state("mic.toggle", true, false);
        assert!(projection.apply_action_state(2, final_state));
        let feedback = projection.apply_execution_finished(
            request_id,
            RunId::new(),
            action.clone(),
            ExecutionOutcome::Succeeded,
            42,
            2_000,
        );
        assert_eq!(feedback.outcome, ExecutionOutcome::Succeeded);
        assert_eq!(feedback.duration_ms, 42);
        assert!(!projection.pending_for_action(&action));
        assert_eq!(projection.flash_for(&action), Some(FlashKind::Success));
        assert!(projection.state_for(&action).expect("state").active);

        // Flash expires after the TTL.
        assert!(!projection.tick(2_000 + FLASH_TTL_MS - 1));
        assert!(projection.tick(2_000 + FLASH_TTL_MS));
        assert_eq!(projection.flash_for(&action), None);
    }

    #[test]
    fn execution_finished_before_final_state_is_tolerated() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(1, vec![state("mic.toggle", false, true)]));
        let request_id = RequestId::new();
        let action = action_id("mic.toggle");
        projection.optimistic_execute(request_id, action.clone(), 100);
        let feedback = projection.apply_execution_finished(
            request_id,
            RunId::new(),
            action.clone(),
            ExecutionOutcome::Failed {
                message: "script failed".to_owned(),
            },
            10,
            150,
        );
        assert_eq!(projection.flash_for(&action), Some(FlashKind::Error));
        assert_eq!(projection.flash_message(&action), Some("script failed"));
        assert!(!projection.pending_for_action(&action));
        assert!(matches!(feedback.outcome, ExecutionOutcome::Failed { .. }));

        // A late final delta still applies by revision.
        assert!(projection.apply_action_state(2, state("mic.toggle", false, false)));
    }

    #[test]
    fn stopped_execute_clears_pending_without_a_flash() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(1, vec![state("mic.toggle", false, true)]));
        let request_id = RequestId::new();
        let action = action_id("mic.toggle");
        projection.optimistic_execute(request_id, action.clone(), 1_000);
        assert!(projection.pending_for_action(&action));

        assert!(projection.register_execute_stopped(request_id, &action));
        assert!(!projection.pending_for_action(&action));
        assert_eq!(projection.flash_for(&action), None);
        assert!(!projection.register_execute_stopped(request_id, &action));
    }

    #[test]
    fn snapshot_clears_pending_and_flashes_and_stale_deltas() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(1, vec![state("mic.toggle", false, false)]));
        let request_id = RequestId::new();
        let action = action_id("mic.toggle");
        projection.optimistic_execute(request_id, action.clone(), 10);
        projection.apply_execution_finished(
            request_id,
            RunId::new(),
            action.clone(),
            ExecutionOutcome::Succeeded,
            5,
            20,
        );
        assert!(!projection.pending_for_action(&action));

        // Reconnect snapshot replaces state and resets revision/pending/flashes.
        projection.apply_snapshot(&snapshot(10, vec![state("mic.toggle", true, false)]));
        assert_eq!(projection.revision(), 10);
        assert_eq!(projection.flash_for(&action), None);
        assert!(!projection.pending_for_action(&action));
        assert!(!projection.apply_action_state(9, state("mic.toggle", false, false)));
        assert!(projection.state_for(&action).expect("state").active);
    }

    #[test]
    fn local_rpc_failure_clears_pending_and_flashes_error() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(1, vec![state("mic.toggle", false, false)]));
        let request_id = RequestId::new();
        let action = action_id("mic.toggle");
        projection.optimistic_execute(request_id, action.clone(), 1_000);
        let feedback = projection.fail_execute(
            request_id,
            action.clone(),
            "request timed out".to_owned(),
            1_100,
        );
        assert!(matches!(feedback.outcome, ExecutionOutcome::Failed { .. }));
        assert_eq!(projection.flash_for(&action), Some(FlashKind::Error));
        assert!(!projection.pending_for_action(&action));
    }

    #[test]
    fn key_view_precedence_and_unavailable_reasons() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(
            3,
            vec![
                state("mic.toggle", true, false),
                state("obs.record", false, true),
            ],
        ));
        let profile = profile_with(vec![
            binding(0, Some("mic.toggle"), None),
            binding(1, Some("obs.record"), Some("Rec")),
            binding(2, Some("missing.action"), Some("Missing")),
            binding(3, Some("old.action"), Some("Old")),
            binding(4, None, Some("Label only")),
        ]);

        let connected = projection.build_key_views(&profile, true);
        assert_eq!(connected.len(), 5);
        let mic = &connected[0];
        assert_eq!(mic.label, "Action mic.toggle");
        assert_eq!(mic.icon, IconName::Zap);
        assert_eq!(mic.color.as_deref(), Some("#38bdf8"));
        assert!(mic.executable);
        assert_eq!(mic.unavailable_reason, None);
        assert!(mic.active);
        assert!(!mic.running);
        assert_eq!(mic.feedback, Some(FeedbackMode::Toggle));
        assert_eq!(mic.flash, None);

        let record = &connected[1];
        assert_eq!(record.label, "Rec");
        assert!(record.executable);
        assert!(record.running);

        let missing = &connected[2];
        assert!(!missing.executable);
        assert_eq!(
            missing.unavailable_reason,
            Some(KeyUnavailableReason::NotOnServer)
        );

        let disabled = &connected[3];
        assert!(!disabled.executable);
        assert_eq!(
            disabled.unavailable_reason,
            Some(KeyUnavailableReason::Disabled)
        );

        let placeholder = &connected[4];
        assert!(!placeholder.executable);
        assert_eq!(
            placeholder.unavailable_reason,
            Some(KeyUnavailableReason::Placeholder)
        );
        assert!(placeholder.action_id.is_none());

        // Disconnected: every action key becomes Offline; placeholders stay placeholders.
        let offline = projection.build_key_views(&profile, false);
        assert_eq!(
            offline[0].unavailable_reason,
            Some(KeyUnavailableReason::Offline)
        );
        assert!(!offline[0].executable);
        assert_eq!(
            offline[4].unavailable_reason,
            Some(KeyUnavailableReason::Placeholder)
        );
    }

    #[test]
    fn apply_server_event_maps_snapshot_delta_feedback_and_shutdown() {
        let mut projection = projection_with_catalog();
        let effect = projection.apply_server_event(
            ServerEvent::Snapshot {
                snapshot: snapshot(1, vec![state("mic.toggle", false, false)]),
            },
            100,
        );
        assert_eq!(effect, ProjectionEffect::Snapshot);

        let effect = projection.apply_server_event(
            ServerEvent::ActionStateChanged {
                revision: StateRevision::new(2),
                state: state("mic.toggle", true, false),
            },
            110,
        );
        assert!(matches!(effect, ProjectionEffect::StateChanged(_)));

        let request_id = RequestId::new();
        projection.optimistic_execute(request_id, action_id("mic.toggle"), 120);
        let effect = projection.apply_server_event(
            ServerEvent::ExecutionFinished {
                request_id,
                run_id: RunId::new(),
                action_id: action_id("mic.toggle"),
                outcome: ExecutionOutcome::Succeeded,
                duration_ms: 12,
                finished_at_ms: TimestampMs::from_unix_ms(130),
            },
            130,
        );
        assert!(matches!(effect, ProjectionEffect::Feedback(_)));

        let effect = projection.apply_server_event(
            ServerEvent::ServerShutdown {
                reason: ShutdownReason::Restarting,
                retry_after_ms: Some(500),
            },
            140,
        );
        assert_eq!(
            effect,
            ProjectionEffect::Shutdown(ShutdownReason::Restarting)
        );
    }

    #[test]
    fn countdown_events_tick_down_and_feed_key_views() {
        let mut projection = projection_with_catalog();
        projection.apply_snapshot(&snapshot(1, vec![state("mic.toggle", false, true)]));
        let profile = profile_with(vec![binding(0, Some("mic.toggle"), Some("Mute"))]);
        let action = action_id("mic.toggle");

        let effect = projection.apply_server_event(
            ServerEvent::ActionCountdown {
                action_id: action.clone(),
                remaining_ms: 5000,
                total_ms: Some(8000),
                style: WaitStyle::Ring,
            },
            1_000,
        );
        assert_eq!(effect, ProjectionEffect::Countdown);
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_seconds,
            Some(5)
        );
        let view = &projection.build_key_views(&profile, true)[0];
        assert_eq!(view.countdown_total_ms, Some(8000));
        assert_eq!(view.countdown_style, Some(WaitStyle::Ring));
        // No change within the same whole second.
        assert!(!projection.tick(1_000));
        // 4000 ms left -> 4; 500 ms left -> 1.
        assert!(projection.tick(2_000));
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_seconds,
            Some(4)
        );
        assert!(projection.tick(5_500));
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_seconds,
            Some(1)
        );
        assert!(projection.tick(6_000));
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_seconds,
            None
        );

        // A reconnect snapshot seeds a mid-wait countdown.
        let mut mid_wait = snapshot(2, vec![state("mic.toggle", false, true)]);
        mid_wait.countdowns = vec![ActionCountdown {
            action_id: action.clone(),
            remaining_ms: 4_200,
            total_ms: Some(8000),
            style: WaitStyle::Bar,
        }];
        projection.apply_snapshot_at(&mid_wait, 10_000);
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_seconds,
            Some(5)
        );
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_style,
            Some(WaitStyle::Bar)
        );
        // Explicit clear event from the server removes it immediately.
        let effect = projection.apply_server_event(
            ServerEvent::ActionCountdown {
                action_id: action,
                remaining_ms: 0,
                total_ms: None,
                style: WaitStyle::Number,
            },
            10_100,
        );
        assert_eq!(effect, ProjectionEffect::Countdown);
        assert_eq!(
            projection.build_key_views(&profile, true)[0].countdown_seconds,
            None
        );
    }

    #[test]
    fn server_id_type_is_unused_but_state_remains_per_session() {
        // Compile-time sanity that projection does not depend on a server id.
        let _ = ServerId::new();
        let projection = StateProjection::new();
        assert!(!projection.snapshot_received());
        assert_eq!(projection.revision(), 0);
        assert!(projection.state_snapshot().actions.is_empty());
    }
}
