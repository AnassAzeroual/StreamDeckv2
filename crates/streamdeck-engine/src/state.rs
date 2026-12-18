//! Authoritative action-state store.
//!
//! State is keyed by [`ActionId`] (not by profile, key, or client), so every
//! connected client observes the same `active`/`running` indicators. The store
//! owns the monotonic [`StateRevision`]: every mutation that changes observable
//! state bumps it by one and produces a [`StateDelta`] that the engine
//! broadcasts to all sessions.
//!
//! Only the engine actor mutates the store; it is deliberately a plain
//! synchronous struct so ordering is deterministic and testable.

use std::collections::BTreeMap;

use streamdeck_protocol::{
    ActionId, ActionState, ServerEvent, StateRevision, StateSnapshot, TimestampMs,
};

/// One state mutation and the revision it produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateDelta {
    /// Revision after the mutation.
    pub revision: StateRevision,
    /// New state of the mutated action.
    pub state: ActionState,
}

impl StateDelta {
    /// Convert the delta into the wire event sent to sessions.
    #[must_use]
    pub fn into_event(self) -> ServerEvent {
        ServerEvent::ActionStateChanged {
            revision: self.revision,
            state: self.state,
        }
    }
}

/// Authoritative state for every configured action.
///
/// Actions are kept in catalog order so snapshots are deterministic. A
/// mutation that does not change `active` or `running` (for example a second
/// parallel run starting while `running` is already true) does **not** bump the
/// revision and produces no delta.
#[derive(Clone, Debug)]
pub struct StateStore {
    revision: StateRevision,
    order: Vec<ActionId>,
    states: BTreeMap<ActionId, ActionState>,
}

impl StateStore {
    /// Build the initial store from `(action_id, initial_active)` pairs in
    /// catalog order.
    ///
    /// `momentary` actions must pass `initial_active = false` (enforced when
    /// the action registry is built). The initial revision is
    /// [`StateRevision::INITIAL`].
    #[must_use]
    pub fn new(actions: impl IntoIterator<Item = (ActionId, bool)>) -> Self {
        let now = TimestampMs::now();
        let mut order = Vec::new();
        let mut states = BTreeMap::new();
        for (id, initial_active) in actions {
            order.push(id.clone());
            states.insert(
                id.clone(),
                ActionState {
                    action_id: id,
                    active: initial_active,
                    running: false,
                    updated_at_ms: now,
                },
            );
        }
        Self {
            revision: StateRevision::INITIAL,
            order,
            states,
        }
    }

    /// Current state revision. `0` before the first mutation.
    #[must_use]
    pub const fn revision(&self) -> StateRevision {
        self.revision
    }

    /// Reconcile the state map with a new catalog (runtime registry swap).
    ///
    /// Existing actions keep their `active`/`running` state so reloading
    /// app-authored actions does not reset toggles; new actions start from
    /// their declared initial state; removed actions are dropped. The revision
    /// is left unchanged: the engine emits a full `CatalogChanged` snapshot
    /// instead of per-action deltas.
    pub fn sync_actions(&mut self, actions: impl IntoIterator<Item = (ActionId, bool)>) {
        let now = TimestampMs::now();
        let mut order = Vec::new();
        let mut next = BTreeMap::new();
        for (id, initial_active) in actions {
            let state = self.states.remove(&id).unwrap_or(ActionState {
                action_id: id.clone(),
                active: initial_active,
                running: false,
                updated_at_ms: now,
            });
            order.push(id.clone());
            next.insert(id, state);
        }
        self.order = order;
        self.states = next;
    }

    /// Current state for one action.
    #[must_use]
    pub fn state(&self, action_id: &ActionId) -> Option<&ActionState> {
        self.states.get(action_id)
    }

    /// Build a complete snapshot at the current revision.
    #[must_use]
    pub fn snapshot(&self) -> StateSnapshot {
        StateSnapshot {
            revision: self.revision,
            actions: self
                .order
                .iter()
                .filter_map(|id| self.states.get(id).cloned())
                .collect(),
            countdowns: Vec::new(),
        }
    }

    /// Set the `running` flag for an action.
    ///
    /// Returns `None` when the flag already had the requested value (no
    /// observable mutation, no revision bump).
    pub fn set_running(
        &mut self,
        action_id: &ActionId,
        running: bool,
        now: TimestampMs,
    ) -> Option<StateDelta> {
        let state = self.states.get_mut(action_id)?;
        if state.running == running {
            return None;
        }
        state.running = running;
        state.updated_at_ms = now;
        Some(self.bump(action_id))
    }

    /// Finish one run and apply its durable state effects.
    ///
    /// * `toggle` — flip `active` (only called for a successful `toggle`-mode
    ///   run; failed or cancelled runs must pass `false`).
    /// * `running_after` — whether at least one run of this action is still
    ///   active or pending (queued/preempting) after this run finishes.
    ///
    /// Returns `None` when neither `active` nor `running` changed.
    pub fn finish_run(
        &mut self,
        action_id: &ActionId,
        toggle: bool,
        running_after: bool,
        now: TimestampMs,
    ) -> Option<StateDelta> {
        let state = self.states.get_mut(action_id)?;
        let mut changed = false;
        if toggle {
            state.active = !state.active;
            changed = true;
        }
        if state.running != running_after {
            state.running = running_after;
            changed = true;
        }
        if !changed {
            return None;
        }
        state.updated_at_ms = now;
        Some(self.bump(action_id))
    }

    /// Apply a direct `active` change, used by tests and future hooks.
    pub fn set_active(
        &mut self,
        action_id: &ActionId,
        active: bool,
        now: TimestampMs,
    ) -> Option<StateDelta> {
        let state = self.states.get_mut(action_id)?;
        if state.active == active {
            return None;
        }
        state.active = active;
        state.updated_at_ms = now;
        Some(self.bump(action_id))
    }

    fn bump(&mut self, action_id: &ActionId) -> StateDelta {
        self.revision = self.revision.next();
        let state = self
            .states
            .get(action_id)
            .cloned()
            .unwrap_or_else(|| ActionState {
                action_id: action_id.clone(),
                active: false,
                running: false,
                updated_at_ms: TimestampMs::now(),
            });
        StateDelta {
            revision: self.revision,
            state,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use streamdeck_protocol::ServerEvent;

    fn id(value: &str) -> ActionId {
        ActionId::new(value).expect("valid action id")
    }

    fn store() -> StateStore {
        StateStore::new([
            (id("mic.toggle"), true),
            (id("volume.up"), false),
            (id("multi.demo"), false),
        ])
    }

    #[test]
    fn initial_snapshot_preserves_catalog_order_and_initial_state() {
        let store = store();
        let snapshot = store.snapshot();
        assert_eq!(snapshot.revision, StateRevision::INITIAL);
        let ids: Vec<&str> = snapshot
            .actions
            .iter()
            .map(|action| action.action_id.as_str())
            .collect();
        assert_eq!(ids, ["mic.toggle", "volume.up", "multi.demo"]);
        assert!(snapshot.actions[0].active);
        assert!(!snapshot.actions[1].active);
        assert!(snapshot.actions.iter().all(|action| !action.running));
    }

    #[test]
    fn set_running_bumps_revision_only_on_change() {
        let mut store = store();
        let now = TimestampMs::from_unix_ms(1_000);
        let delta = store
            .set_running(&id("volume.up"), true, now)
            .expect("delta");
        assert_eq!(delta.revision, StateRevision::new(1));
        assert!(delta.state.running);
        assert_eq!(delta.state.updated_at_ms, now);

        // Already running: no observable mutation.
        assert!(store.set_running(&id("volume.up"), true, now).is_none());
        assert_eq!(store.revision(), StateRevision::new(1));

        let delta = store
            .set_running(&id("volume.up"), false, now)
            .expect("delta");
        assert_eq!(delta.revision, StateRevision::new(2));
        assert!(!delta.state.running);
    }

    #[test]
    fn finish_run_toggles_active_only_when_asked() {
        let mut store = store();
        let now = TimestampMs::from_unix_ms(2_000);
        let delta = store
            .finish_run(&id("mic.toggle"), true, false, now)
            .expect("delta");
        assert_eq!(delta.revision, StateRevision::new(1));
        assert!(!delta.state.active, "true -> false after successful toggle");
        assert!(!delta.state.running);

        // Failed run: `toggle=false` leaves active untouched.
        store.set_running(&id("mic.toggle"), true, now);
        let delta = store
            .finish_run(&id("mic.toggle"), false, false, now)
            .expect("running delta");
        assert!(!delta.state.active);
        assert!(!delta.state.running);
    }

    #[test]
    fn active_unchanged_and_running_unchanged_yields_no_delta() {
        let mut store = store();
        let now = TimestampMs::from_unix_ms(3_000);
        store.set_running(&id("multi.demo"), true, now);
        // A parallel run finishing while another is still active: no change.
        assert!(
            store
                .finish_run(&id("multi.demo"), false, true, now)
                .is_none()
        );
        let delta = store
            .finish_run(&id("multi.demo"), false, false, now)
            .expect("last run clears running");
        assert_eq!(delta.revision, StateRevision::new(2));
        assert!(!delta.state.running);
    }

    #[test]
    fn snapshot_reflects_current_state_and_revision() {
        let mut store = store();
        let now = TimestampMs::from_unix_ms(4_000);
        store.set_running(&id("volume.up"), true, now);
        store.finish_run(&id("volume.up"), false, false, now);
        let snapshot = store.snapshot();
        assert_eq!(snapshot.revision, StateRevision::new(2));
        let volume = snapshot
            .actions
            .iter()
            .find(|action| action.action_id == id("volume.up"))
            .expect("volume action");
        assert!(!volume.running);
        assert!(!volume.active);
    }

    #[test]
    fn delta_converts_to_action_state_changed_event() {
        let mut store = store();
        let delta = store
            .set_running(&id("volume.up"), true, TimestampMs::from_unix_ms(5))
            .expect("delta");
        let event = delta.into_event();
        match event {
            ServerEvent::ActionStateChanged { revision, state } => {
                assert_eq!(revision, StateRevision::new(1));
                assert_eq!(state.action_id, id("volume.up"));
                assert!(state.running);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
