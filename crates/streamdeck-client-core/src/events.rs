//! Domain events emitted by client-core for the shell/UI.
//!
//! Events carry no secrets: bearer tokens and pairing PINs never appear here.
//! The Tauri shell maps these domain events to typed UI events and refreshes
//! its DTO snapshot from [`crate::ClientCore`].

use streamdeck_protocol::{ActionId, ExecutionOutcome, RequestId, RunId};

/// A transient execution result for UI flash/toast feedback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionFeedback {
    /// Action that was executed.
    pub action_id: ActionId,
    /// Local request that initiated the run (`None` for unsolicited events).
    pub request_id: Option<RequestId>,
    /// Server run ID when the run was admitted.
    pub run_id: Option<RunId>,
    /// Terminal outcome.
    pub outcome: ExecutionOutcome,
    /// Server-reported run duration, or 0 for local RPC failures.
    pub duration_ms: u64,
}

/// Events broadcast by client-core. Payload-light by design: the shell reads a
/// fresh DTO snapshot after each event, so no protocol secrets can leak here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientEvent {
    /// Discovery list/trust/online state changed.
    ServersChanged,
    /// Connection phase, pairing state, server, or reconnect state changed.
    ConnectionChanged,
    /// Catalog or active server changed.
    CatalogChanged,
    /// Authoritative/optimistic action state or flashes changed.
    StateChanged,
    /// One execution finished (or failed locally); drives flashes/toasts.
    ActionFeedback(ActionFeedback),
    /// Pairing state changed (PIN required, approval pending, failed, ...).
    PairingChanged,
    /// Local profile set changed.
    ProfilesChanged,
    /// Active profile selection changed.
    ActiveProfileChanged,
    /// A ping completed.
    PingResult {
        /// Measured round-trip time in milliseconds.
        rtt_ms: u64,
    },
}
