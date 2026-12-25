//! The action engine actor: admission, concurrency policies, execution, and
//! event broadcasting.
//!
//! The engine is the single writer of action state and execution. It is
//! network-agnostic: the server adapts QUIC sessions to [`EngineHandle`] and
//! forwards the [`ServerEvent`] stream, while tests inject fake executors.
//!
//! # Design
//!
//! * One actor task owns the state store, the dedupe cache, and per-action
//!   admission bookkeeping. Commands arrive over an unbounded channel, so
//!   ordering of admissions/completions is total.
//! * Runs execute in spawned tasks tracked by a [`TaskTracker`]; a run reports
//!   its outcome back to the actor, which performs every state mutation and
//!   emits events. This makes event ordering (start delta, final state delta,
//!   `execution_finished`) deterministic.
//! * Each run gets a cancellation token derived from the engine shutdown token.
//!   Cancelling an engine token stops every run; `cancel_previous` cancels only
//!   the target action's active run.
//! * `Execute` is deduplicated **before** the concurrency check: a duplicate
//!   `(ClientId, RequestId)` returns the cached admission with
//!   `disposition = duplicate` and never produces events.
//!
//! # Event order for one run
//!
//! 1. `action_state_changed` with `running = true` (start; omitted when already
//!    running, e.g. a queued or parallel run starting).
//! 2. On completion, the final `action_state_changed` (toggle flip and/or
//!    `running = false`, omitted when nothing observable changed).
//! 3. `execution_finished` with the run's outcome.
//!
//! A queued run starts after step 3 and keeps `running = true` throughout.

use std::{
    collections::HashMap,
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use streamdeck_input::MacroOp;
use streamdeck_protocol::wire::sanitize_message;
use streamdeck_protocol::{
    ActionCountdown, ActionId, ClientId, ErrorCode, ExecuteDisposition, ExecutionOutcome,
    RequestId, RpcError, RunId, ServerEvent, ServerReply, StateSnapshot, TimestampMs, WaitStyle,
    supports_repeat_actions,
};
use streamdeck_script::ScriptId;
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::{
    action::{ActionDef, ActionRegistry, ActionStep, ConcurrencyPolicy},
    dedupe::{DedupeCache, DedupeEntry, DedupeKey, DedupeLookup},
    state::StateStore,
};

/// Default `Execute` dedupe TTL (5 minutes).
pub const DEFAULT_DEDUPE_TTL: Duration = Duration::from_secs(300);
/// Default maximum number of cached `Execute` admissions.
pub const DEFAULT_DEDUPE_CAPACITY: usize = 1024;
/// Default broadcast capacity for engine events.
///
/// A session that falls further behind than this is closed by the server and
/// reconnects to a fresh snapshot instead of receiving a gap.
pub const DEFAULT_EVENT_CAPACITY: usize = 1024;

/// A failure reported by a script or macro executor.
///
/// The message is a short, server-authored summary (for example
/// `script 'demo_fail' exited with code 1`). The engine sanitizes and bounds
/// it before it is sent in [`ExecutionOutcome::Failed`]; raw stdout/stderr and
/// paths must stay in the server logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepFailure {
    message: String,
}

impl StepFailure {
    /// Construct a failure with a short, safe summary.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The raw summary before engine sanitization.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for StepFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StepFailure {}

/// Identifiers for one run, passed to executors for logging and script
/// environment correlation.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_field_names)] // *_id names are the protocol vocabulary
pub struct RunContext {
    /// Unique run identifier (`.run_id`).
    pub run_id: RunId,
    /// Action being executed (`.action_id`).
    pub action_id: ActionId,
    /// Client request that initiated the run (`.request_id`).
    pub request_id: RequestId,
    /// Client that initiated the run (for logs; not passed to scripts).
    pub client_id: ClientId,
}

/// Executor for `macro` steps.
///
/// The engine calls this with a whole macro batch; implementations must apply
/// it atomically (the server delegates to `streamdeck_input::InputWorker`) and
/// honour `cancel` between operations and during delays.
#[async_trait]
pub trait MacroExecutor: Send + Sync + 'static {
    /// Execute one macro batch. `cancel` is the run token.
    async fn execute_macro(
        &self,
        ops: &[MacroOp],
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure>;
}

/// Executor for `script` steps.
///
/// The server delegates to `streamdeck_script::ScriptRunner`; tests inject
/// fakes. Implementations must honour `cancel`, kill the process tree on
/// timeout/cancel, and return a bounded, safe failure message.
#[async_trait]
pub trait ScriptExecutor: Send + Sync + 'static {
    /// Execute one configured script. `cancel` is the run token.
    async fn execute_script(
        &self,
        script: &ScriptId,
        context: &RunContext,
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure>;
}

/// Executor for system-level steps (`open_url`, `launch`, `switch_profile`).
///
/// The engine stays network-agnostic; the server supplies the implementation
/// that opens URLs/applications and updates the shared active profile. Tests
/// inject fakes. Implementations should return quickly and honour `cancel`
/// where possible (an already-spawned application cannot be recalled).
#[async_trait]
pub trait SystemExecutor: Send + Sync + 'static {
    /// Open an HTTP(S) URL with the OS default handler.
    async fn open_url(&self, url: &str, cancel: &CancellationToken) -> Result<(), StepFailure>;
    /// Launch a target executable/application/document directly with arguments.
    async fn launch(
        &self,
        target: &str,
        args: &[String],
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure>;
    /// Switch the server's shared active profile.
    async fn switch_profile(
        &self,
        profile_id: &streamdeck_protocol::ProfileId,
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure>;
}

/// Default system executor for tests and registry-only setups: every system
/// step fails with a bounded message instead of spawning anything.
#[derive(Debug, Default)]
pub struct UnsupportedSystemExecutor;

#[async_trait]
impl SystemExecutor for UnsupportedSystemExecutor {
    async fn open_url(&self, _url: &str, _cancel: &CancellationToken) -> Result<(), StepFailure> {
        Err(StepFailure::new("system actions are unavailable"))
    }

    async fn launch(
        &self,
        _target: &str,
        _args: &[String],
        _cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        Err(StepFailure::new("system actions are unavailable"))
    }

    async fn switch_profile(
        &self,
        _profile_id: &streamdeck_protocol::ProfileId,
        _cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        Err(StepFailure::new("system actions are unavailable"))
    }
}

/// The executor implementations injected into the engine.
#[derive(Clone)]
pub struct EngineExecutors {
    /// Executes `macro` steps.
    pub macros: Arc<dyn MacroExecutor>,
    /// Executes `script` steps.
    pub scripts: Arc<dyn ScriptExecutor>,
    /// Executes system steps (`open_url`, `launch`, `switch_profile`).
    pub system: Arc<dyn SystemExecutor>,
}

impl EngineExecutors {
    /// Pair a macro executor and a script executor. System steps fail until
    /// [`EngineExecutors::with_system`] supplies an executor.
    #[must_use]
    pub fn new(macros: Arc<dyn MacroExecutor>, scripts: Arc<dyn ScriptExecutor>) -> Self {
        Self {
            macros,
            scripts,
            system: Arc::new(UnsupportedSystemExecutor),
        }
    }

    /// Supply the system-step executor.
    #[must_use]
    pub fn with_system(mut self, system: Arc<dyn SystemExecutor>) -> Self {
        self.system = system;
        self
    }
}

impl fmt::Debug for EngineExecutors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineExecutors").finish_non_exhaustive()
    }
}

/// Tunable engine settings derived from server configuration.
#[derive(Clone, Debug)]
pub struct EngineOptions {
    /// TTL of `Execute` dedupe entries (`[security] dedupe_ttl_secs`).
    pub dedupe_ttl: Duration,
    /// Maximum number of dedupe entries (bounded oldest-first).
    pub dedupe_capacity: usize,
    /// Broadcast channel capacity for events.
    pub event_capacity: usize,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            dedupe_ttl: DEFAULT_DEDUPE_TTL,
            dedupe_capacity: DEFAULT_DEDUPE_CAPACITY,
            event_capacity: DEFAULT_EVENT_CAPACITY,
        }
    }
}

/// Result of an admitted `Execute` request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecuteAdmission {
    /// Action requested.
    pub action_id: ActionId,
    /// Run identifier; stable for duplicates.
    pub run_id: RunId,
    /// `started`, `queued`, or `duplicate`.
    pub disposition: ExecuteDisposition,
}

impl ExecuteAdmission {
    /// Convert into the `execute_accepted` wire reply.
    #[must_use]
    pub fn into_reply(self) -> ServerReply {
        ServerReply::ExecuteAccepted {
            action_id: self.action_id,
            run_id: self.run_id,
            disposition: self.disposition,
        }
    }
}

/// Errors from engine setup or subscription (admission errors are [`RpcError`]).
#[derive(Debug, Error)]
pub enum EngineError {
    /// The engine actor has stopped (server shutdown).
    #[error("engine is shutting down")]
    ShuttingDown,
    /// The engine actor task ended unexpectedly.
    #[error("engine actor stopped: {0}")]
    ActorStopped(String),
}

fn shutting_down_error() -> RpcError {
    RpcError::new(ErrorCode::Overloaded, "server is shutting down").retryable()
}

/// Cloneable handle used by the server and by tests.
#[derive(Clone, Debug)]
pub struct EngineHandle {
    cmd_tx: mpsc::UnboundedSender<EngineCommand>,
    registry: Arc<std::sync::RwLock<Arc<ActionRegistry>>>,
    shutdown: CancellationToken,
    events: broadcast::Sender<ServerEvent>,
}

impl EngineHandle {
    /// Public action catalog (sent in `hello_accepted`).
    ///
    /// Returns an owned snapshot so the registry can be replaced at runtime
    /// (app-authored actions) without holding a lock across the caller.
    #[must_use]
    pub fn catalog(&self) -> streamdeck_protocol::ActionCatalog {
        self.registry
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .catalog()
            .clone()
    }

    /// Publish a server-originated event (shared-profile changes, custom action
    /// state) on the same ordered event stream as engine state/feedback events.
    ///
    /// State events remain engine-owned; this exists so sessions only need one
    /// subscription and one forwarder. Do not use it to fabricate action state.
    pub fn publish_event(&self, event: ServerEvent) {
        let _ = self.events.send(event);
    }

    /// The current validated action registry (catalog plus server-side
    /// definitions), as a cheap shared handle.
    #[must_use]
    pub fn registry(&self) -> Arc<ActionRegistry> {
        Arc::clone(
            &self
                .registry
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// Replace the action registry at runtime (app-authored custom actions).
    ///
    /// State for actions that remain is preserved; new actions start from their
    /// declared initial state; removed actions are dropped. The actor emits
    /// `CatalogChanged` with the new catalog and a matching state snapshot so
    /// clients can refresh without reconnecting. A failed replacement leaves the
    /// old registry active.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::ShuttingDown`] if the actor has stopped.
    pub async fn replace_registry(&self, registry: Arc<ActionRegistry>) -> Result<(), EngineError> {
        if self.shutdown.is_cancelled() {
            return Err(EngineError::ShuttingDown);
        }
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .cmd_tx
            .send(EngineCommand::ReplaceRegistry {
                registry,
                reply: reply_tx,
            })
            .is_err()
        {
            return Err(EngineError::ShuttingDown);
        }
        reply_rx.await.map_err(|_| EngineError::ShuttingDown)?
    }

    /// Whether the engine has begun shutting down.
    #[must_use]
    pub fn is_shutting_down(&self) -> bool {
        self.shutdown.is_cancelled()
    }

    /// Admit an `Execute` request.
    ///
    /// Deduplication happens first; then the action is validated; then the
    /// action's concurrency policy is applied. Errors before admission are not
    /// cached, so a retry with the same request ID may succeed. On success the
    /// admission is cached and the run (or queue slot) is created atomically.
    ///
    /// # Errors
    ///
    /// Returns a sanitized [`RpcError`]: `unknown_action`, `action_disabled`,
    /// `action_busy`, `queue_full`, or `overloaded` (retryable, server shutting
    /// down). The error is never cached.
    pub async fn execute(
        &self,
        client_id: ClientId,
        request_id: RequestId,
        action_id: ActionId,
    ) -> Result<ExecuteAdmission, RpcError> {
        self.execute_with_repeat_policy(client_id, request_id, action_id, true)
            .await
    }

    /// Admit an `Execute` using a negotiated protocol version's feature set.
    ///
    /// A v6 client does not know about repeating actions: a repeat-enabled
    /// action is executed once without a repeat wait, so the server never sends
    /// it the v7-only `stopped` disposition. Update the client to use repeat.
    ///
    /// # Errors
    ///
    /// Same as [`EngineHandle::execute`].
    pub async fn execute_for_protocol(
        &self,
        client_id: ClientId,
        request_id: RequestId,
        action_id: ActionId,
        protocol_version: u16,
    ) -> Result<ExecuteAdmission, RpcError> {
        self.execute_with_repeat_policy(
            client_id,
            request_id,
            action_id,
            supports_repeat_actions(protocol_version),
        )
        .await
    }

    async fn execute_with_repeat_policy(
        &self,
        client_id: ClientId,
        request_id: RequestId,
        action_id: ActionId,
        allow_repeat: bool,
    ) -> Result<ExecuteAdmission, RpcError> {
        if self.shutdown.is_cancelled() {
            return Err(shutting_down_error());
        }
        let (reply_tx, reply_rx) = oneshot::channel();
        let command = EngineCommand::Execute {
            client_id,
            request_id,
            action_id,
            allow_repeat,
            reply: reply_tx,
        };
        if self.cmd_tx.send(command).is_err() {
            return Err(shutting_down_error());
        }
        reply_rx.await.map_err(|_| shutting_down_error())?
    }

    /// Subscribe to the engine event stream and take a consistent snapshot.
    ///
    /// The subscription and snapshot are produced in the same actor step with no
    /// await between them, so the snapshot precedes every event delivered on the
    /// returned receiver and reflects every mutation that happened before it.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::ShuttingDown`] if the engine actor has stopped.
    pub async fn subscribe(
        &self,
    ) -> Result<(broadcast::Receiver<ServerEvent>, StateSnapshot), EngineError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .cmd_tx
            .send(EngineCommand::Subscribe { reply: reply_tx })
            .is_err()
        {
            return Err(EngineError::ShuttingDown);
        }
        reply_rx.await.map_err(|_| EngineError::ShuttingDown)
    }

    /// Take a standalone snapshot without subscribing.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::ShuttingDown`] if the engine actor has stopped.
    pub async fn snapshot(&self) -> Result<StateSnapshot, EngineError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .cmd_tx
            .send(EngineCommand::Snapshot { reply: reply_tx })
            .is_err()
        {
            return Err(EngineError::ShuttingDown);
        }
        reply_rx.await.map_err(|_| EngineError::ShuttingDown)
    }
}

/// The engine actor, its run tracker, and its shutdown token.
pub struct Engine {
    handle: EngineHandle,
    actor: JoinHandle<()>,
    shutdown: CancellationToken,
    tracker: TaskTracker,
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("shutting_down", &self.shutdown.is_cancelled())
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// Spawn the engine actor and return the engine plus its handle.
    ///
    /// Must be called inside a Tokio runtime. The registry is shared with the
    /// handle for catalog lookups.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // options are small and consumed as a config value
    pub fn spawn(
        registry: Arc<ActionRegistry>,
        executors: EngineExecutors,
        options: EngineOptions,
    ) -> Self {
        let shutdown = CancellationToken::new();
        let tracker = TaskTracker::new();
        let event_capacity = options.event_capacity.max(1);
        let (events, _) = broadcast::channel(event_capacity);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let state = StateStore::new(registry.initial_states());
        let dedupe = DedupeCache::new(options.dedupe_ttl, options.dedupe_capacity);

        let shared_registry = Arc::new(std::sync::RwLock::new(Arc::clone(&registry)));
        let actor = EngineActor {
            registry: Arc::clone(&registry),
            shared_registry: Arc::clone(&shared_registry),
            executors,
            state,
            dedupe,
            events: events.clone(),
            runtimes: HashMap::new(),
            countdowns: HashMap::new(),
            shutdown: shutdown.clone(),
            tracker: tracker.clone(),
            completion_tx: cmd_tx.clone(),
        };
        let actor_shutdown = shutdown.clone();
        let actor_task = tokio::spawn(async move {
            actor.run(cmd_rx, actor_shutdown).await;
        });

        let handle = EngineHandle {
            cmd_tx,
            registry: shared_registry,
            shutdown: shutdown.clone(),
            events: events.clone(),
        };
        Self {
            handle,
            actor: actor_task,
            shutdown,
            tracker,
        }
    }

    /// Cloneable handle for sessions and tests.
    #[must_use]
    pub fn handle(&self) -> EngineHandle {
        self.handle.clone()
    }

    /// The current validated action registry.
    #[must_use]
    pub fn registry(&self) -> Arc<ActionRegistry> {
        self.handle.registry()
    }

    /// The engine shutdown token. Cancelling it stops every run and the actor.
    #[must_use]
    pub fn shutdown_token(&self) -> CancellationToken {
        self.shutdown.clone()
    }

    /// Cancel all runs, stop the actor, and wait (bounded) for run cleanup.
    ///
    /// Runs observe cancellation through their tokens; the wait is bounded so a
    /// stuck executor cannot hang process shutdown. Any run still alive after
    /// the grace period is detached and logged.
    pub async fn shutdown(self) {
        self.shutdown.cancel();
        let _ = self.actor.await;
        self.tracker.close();
        if tokio::time::timeout(Duration::from_secs(10), self.tracker.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                "engine: run tasks did not finish within the 10 s shutdown grace period"
            );
        }
    }
}

enum EngineCommand {
    Execute {
        client_id: ClientId,
        request_id: RequestId,
        action_id: ActionId,
        allow_repeat: bool,
        reply: oneshot::Sender<Result<ExecuteAdmission, RpcError>>,
    },
    Subscribe {
        reply: oneshot::Sender<(broadcast::Receiver<ServerEvent>, StateSnapshot)>,
    },
    Snapshot {
        reply: oneshot::Sender<StateSnapshot>,
    },
    ReplaceRegistry {
        registry: Arc<ActionRegistry>,
        reply: oneshot::Sender<Result<(), EngineError>>,
    },
    CountdownStarted {
        action_id: ActionId,
        run_id: RunId,
        duration_ms: u32,
        style: WaitStyle,
    },
    CountdownEnded {
        action_id: ActionId,
        run_id: RunId,
    },
    RunCompleted(RunCompleted),
}

#[allow(clippy::struct_field_names)] // *_id names are the protocol vocabulary
struct RunCompleted {
    action_id: ActionId,
    run_id: RunId,
    request_id: RequestId,
    outcome: ExecutionOutcome,
    duration_ms: u64,
}

#[derive(Default)]
struct ActionRuntime {
    active: HashMap<RunId, ActiveRun>,
    queued: Option<QueuedRun>,
}

struct ActiveRun {
    cancel: CancellationToken,
}

#[derive(Clone)]
#[allow(clippy::struct_field_names)] // *_id names are the protocol vocabulary
struct QueuedRun {
    run_id: RunId,
    request_id: RequestId,
    client_id: ClientId,
}

/// Active wait/countdown for one action. Used to build snapshots and to ignore
/// stale end notifications from an older parallel run.
struct CountdownState {
    run_id: RunId,
    started: Instant,
    duration_ms: u32,
    style: WaitStyle,
}

struct EngineActor {
    registry: Arc<ActionRegistry>,
    shared_registry: Arc<std::sync::RwLock<Arc<ActionRegistry>>>,
    executors: EngineExecutors,
    state: StateStore,
    dedupe: DedupeCache,
    events: broadcast::Sender<ServerEvent>,
    runtimes: HashMap<ActionId, ActionRuntime>,
    countdowns: HashMap<ActionId, CountdownState>,
    shutdown: CancellationToken,
    tracker: TaskTracker,
    completion_tx: mpsc::UnboundedSender<EngineCommand>,
}

impl EngineActor {
    async fn run(
        mut self,
        mut cmd_rx: mpsc::UnboundedReceiver<EngineCommand>,
        shutdown: CancellationToken,
    ) {
        loop {
            tokio::select! {
                biased;
                () = shutdown.cancelled() => break,
                command = cmd_rx.recv() => match command {
                    Some(command) => self.handle_command(command),
                    None => break,
                },
            }
        }
    }

    fn handle_command(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::Execute {
                client_id,
                request_id,
                action_id,
                allow_repeat,
                reply,
            } => {
                let result = self.admit(client_id, request_id, action_id, allow_repeat);
                let _ = reply.send(result);
            }
            EngineCommand::Subscribe { reply } => {
                // Subscribe and snapshot in one synchronous actor step: no
                // event can be emitted between the two.
                let receiver = self.events.subscribe();
                let snapshot = self.snapshot_with_countdowns();
                let _ = reply.send((receiver, snapshot));
            }
            EngineCommand::Snapshot { reply } => {
                let _ = reply.send(self.snapshot_with_countdowns());
            }
            EngineCommand::ReplaceRegistry { registry, reply } => {
                let catalog = registry.catalog().clone();
                self.state.sync_actions(registry.initial_states());
                self.countdowns
                    .retain(|action_id, _| registry.definition(action_id).is_some());
                self.registry = Arc::clone(&registry);
                *self
                    .shared_registry
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = registry;
                let state = self.snapshot_with_countdowns();
                self.emit(ServerEvent::CatalogChanged { catalog, state });
                let _ = reply.send(Ok(()));
            }
            EngineCommand::CountdownStarted {
                action_id,
                run_id,
                duration_ms,
                style,
            } => {
                self.countdowns.insert(
                    action_id.clone(),
                    CountdownState {
                        run_id,
                        started: Instant::now(),
                        duration_ms,
                        style,
                    },
                );
                if duration_ms > 0 {
                    self.emit(ServerEvent::ActionCountdown {
                        action_id,
                        remaining_ms: duration_ms,
                        total_ms: Some(duration_ms),
                        style,
                    });
                }
            }
            EngineCommand::CountdownEnded { action_id, run_id } => {
                if self
                    .countdowns
                    .get(&action_id)
                    .is_some_and(|countdown| countdown.run_id == run_id)
                {
                    self.countdowns.remove(&action_id);
                    self.emit(ServerEvent::ActionCountdown {
                        action_id,
                        remaining_ms: 0,
                        total_ms: None,
                        style: WaitStyle::Number,
                    });
                }
            }
            EngineCommand::RunCompleted(completed) => self.handle_run_completed(completed),
        }
    }

    fn emit(&self, event: ServerEvent) {
        // No receivers is normal before the first session connects.
        let _ = self.events.send(event);
    }

    /// Snapshot augmented with the remaining milliseconds of active waits.
    fn snapshot_with_countdowns(&self) -> StateSnapshot {
        let mut snapshot = self.state.snapshot();
        let mut countdowns: Vec<ActionCountdown> = self
            .countdowns
            .iter()
            .filter_map(|(action_id, countdown)| {
                let elapsed =
                    u32::try_from(countdown.started.elapsed().as_millis()).unwrap_or(u32::MAX);
                let remaining = countdown.duration_ms.saturating_sub(elapsed);
                (remaining > 0).then(|| ActionCountdown {
                    action_id: action_id.clone(),
                    remaining_ms: remaining,
                    total_ms: Some(countdown.duration_ms),
                    style: countdown.style,
                })
            })
            .collect();
        countdowns.sort_by(|left, right| left.action_id.as_str().cmp(right.action_id.as_str()));
        snapshot.countdowns = countdowns;
        snapshot
    }

    fn has_active(&self, action_id: &ActionId) -> bool {
        self.runtimes
            .get(action_id)
            .is_some_and(|runtime| !runtime.active.is_empty())
    }

    #[allow(clippy::too_many_lines)] // one linear admission policy per branch
    fn admit(
        &mut self,
        client_id: ClientId,
        request_id: RequestId,
        action_id: ActionId,
        allow_repeat: bool,
    ) -> Result<ExecuteAdmission, RpcError> {
        let now = Instant::now();
        let key: DedupeKey = (client_id, request_id);

        // 1. Dedupe before anything else: a retry never counts as a new request
        //    and never re-runs the action.
        if let DedupeLookup::Hit(entry) = self.dedupe.lookup(&key, now) {
            return Ok(ExecuteAdmission {
                action_id: entry.action_id,
                run_id: entry.run_id,
                disposition: ExecuteDisposition::Duplicate,
            });
        }

        // 2. Validate the action. Errors here are not cached.
        let mut action = self.registry.definition_owned(&action_id).ok_or_else(|| {
            RpcError::new(
                ErrorCode::UnknownAction,
                format!("unknown action \"{action_id}\""),
            )
        })?;
        if !action.enabled {
            return Err(RpcError::new(
                ErrorCode::ActionDisabled,
                format!("action \"{action_id}\" is disabled"),
            ));
        }
        if !allow_repeat && action.repeat_after_ms.is_some() {
            let mut one_shot = (*action).clone();
            one_shot.repeat_after_ms = None;
            action = Arc::new(one_shot);
        }

        // 3. Apply the concurrency policy and admit atomically.
        let run_id = RunId::new();
        let record = |dedupe: &mut DedupeCache| {
            dedupe.insert(
                key,
                DedupeEntry {
                    action_id: action_id.clone(),
                    run_id,
                },
                now,
            );
        };

        // A repeat action is a start/stop button: while active, another press
        // stops it. This intentionally overrides the ordinary concurrency
        // policy (repeat actions are validated to use `drop`).
        if action.repeat_after_ms.is_some() && self.has_active(&action_id) {
            let (cancels, queued) = {
                let runtime = self.runtimes.entry(action_id.clone()).or_default();
                let cancels: Vec<CancellationToken> = runtime
                    .active
                    .values()
                    .map(|active| active.cancel.clone())
                    .collect();
                (cancels, runtime.queued.take())
            };
            for cancel in &cancels {
                cancel.cancel();
            }
            if let Some(queued) = queued {
                self.emit_cancelled(&action_id, &queued);
            }
            record(&mut self.dedupe);
            return Ok(ExecuteAdmission {
                action_id,
                run_id,
                disposition: ExecuteDisposition::Stopped,
            });
        }

        let disposition = match action.concurrency {
            ConcurrencyPolicy::Drop => {
                if self.has_active(&action_id) {
                    return Err(RpcError::new(
                        ErrorCode::ActionBusy,
                        format!("action \"{action_id}\" is already running"),
                    )
                    .retryable());
                }
                record(&mut self.dedupe);
                self.start_run(Arc::clone(&action), run_id, request_id, client_id);
                ExecuteDisposition::Started
            }
            ConcurrencyPolicy::Queue => {
                if !self.has_active(&action_id) {
                    record(&mut self.dedupe);
                    self.start_run(Arc::clone(&action), run_id, request_id, client_id);
                    ExecuteDisposition::Started
                } else if self
                    .runtimes
                    .get(&action_id)
                    .is_none_or(|runtime| runtime.queued.is_none())
                {
                    record(&mut self.dedupe);
                    self.runtimes.entry(action_id.clone()).or_default().queued = Some(QueuedRun {
                        run_id,
                        request_id,
                        client_id,
                    });
                    ExecuteDisposition::Queued
                } else {
                    return Err(RpcError::new(
                        ErrorCode::QueueFull,
                        format!("action \"{action_id}\" already has a queued request"),
                    )
                    .retryable());
                }
            }
            ConcurrencyPolicy::CancelPrevious => {
                let (cancels, replaced) = {
                    let runtime = self.runtimes.entry(action_id.clone()).or_default();
                    let cancels: Vec<CancellationToken> = runtime
                        .active
                        .values()
                        .map(|active| active.cancel.clone())
                        .collect();
                    (cancels, runtime.queued.take())
                };
                for cancel in &cancels {
                    cancel.cancel();
                }
                if let Some(replaced) = replaced {
                    // The previous pending request was admitted but never ran;
                    // it is superseded by this request and reported cancelled.
                    self.emit_cancelled(&action_id, &replaced);
                }
                record(&mut self.dedupe);
                if cancels.is_empty() {
                    self.start_run(Arc::clone(&action), run_id, request_id, client_id);
                } else {
                    // Wait for the active run's cleanup, then start this run.
                    self.runtimes.entry(action_id.clone()).or_default().queued = Some(QueuedRun {
                        run_id,
                        request_id,
                        client_id,
                    });
                }
                ExecuteDisposition::Started
            }
            ConcurrencyPolicy::Parallel => {
                record(&mut self.dedupe);
                self.start_run(Arc::clone(&action), run_id, request_id, client_id);
                ExecuteDisposition::Started
            }
        };

        Ok(ExecuteAdmission {
            action_id,
            run_id,
            disposition,
        })
    }

    fn emit_cancelled(&self, action_id: &ActionId, queued: &QueuedRun) {
        self.emit(ServerEvent::ExecutionFinished {
            request_id: queued.request_id,
            run_id: queued.run_id,
            action_id: action_id.clone(),
            outcome: ExecutionOutcome::Cancelled,
            duration_ms: 0,
            finished_at_ms: TimestampMs::now(),
        });
    }

    fn start_run(
        &mut self,
        action: Arc<ActionDef>,
        run_id: RunId,
        request_id: RequestId,
        client_id: ClientId,
    ) {
        let cancel = self.shutdown.child_token();
        self.runtimes
            .entry(action.id.clone())
            .or_default()
            .active
            .insert(
                run_id,
                ActiveRun {
                    cancel: cancel.clone(),
                },
            );

        let now = TimestampMs::now();
        if let Some(delta) = self.state.set_running(&action.id, true, now) {
            self.emit(delta.into_event());
        }

        let context = RunContext {
            run_id,
            action_id: action.id.clone(),
            request_id,
            client_id,
        };
        let macros = Arc::clone(&self.executors.macros);
        let scripts = Arc::clone(&self.executors.scripts);
        let system = Arc::clone(&self.executors.system);
        let completion_tx = self.completion_tx.clone();
        let action_id = action.id.clone();
        let countdown_signals = WaitSignals {
            tx: completion_tx.clone(),
            action_id: action.id.clone(),
            run_id,
        };

        self.tracker.spawn(async move {
            tracing::info!(
                run_id = %run_id,
                action_id = %action_id,
                request_id = %request_id,
                client_id = %client_id,
                steps = action.steps.len(),
                "run started"
            );
            let started = Instant::now();
            let outcome = execute_steps(
                &action,
                &context,
                macros.as_ref(),
                scripts.as_ref(),
                system.as_ref(),
                &countdown_signals,
                &cancel,
            )
            .await;
            let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            match &outcome {
                ExecutionOutcome::Succeeded => tracing::info!(
                    run_id = %run_id,
                    action_id = %action_id,
                    request_id = %request_id,
                    duration_ms,
                    "run succeeded"
                ),
                ExecutionOutcome::Failed { message } => tracing::warn!(
                    run_id = %run_id,
                    action_id = %action_id,
                    request_id = %request_id,
                    duration_ms,
                    message = %message,
                    "run failed"
                ),
                ExecutionOutcome::Cancelled => tracing::info!(
                    run_id = %run_id,
                    action_id = %action_id,
                    request_id = %request_id,
                    duration_ms,
                    "run cancelled"
                ),
            }
            let _ = completion_tx.send(EngineCommand::RunCompleted(RunCompleted {
                action_id,
                run_id,
                request_id,
                outcome,
                duration_ms,
            }));
        });
    }

    fn handle_run_completed(&mut self, completed: RunCompleted) {
        let action = self.registry.definition_owned(&completed.action_id);
        let success = completed.outcome.is_success();
        let toggle = success && action.as_ref().is_some_and(|action| action.is_toggle());

        // Safety clear if the run ended without a matching CountdownEnded.
        if self
            .countdowns
            .get(&completed.action_id)
            .is_some_and(|countdown| countdown.run_id == completed.run_id)
        {
            self.countdowns.remove(&completed.action_id);
            self.emit(ServerEvent::ActionCountdown {
                action_id: completed.action_id.clone(),
                remaining_ms: 0,
                total_ms: None,
                style: WaitStyle::Number,
            });
        }

        let (remaining_active, queued) = {
            let runtime = self
                .runtimes
                .entry(completed.action_id.clone())
                .or_default();
            runtime.active.remove(&completed.run_id);
            (runtime.active.len(), runtime.queued.take())
        };
        // A queued/pending run keeps `running` true across the hand-off.
        let running_after = remaining_active > 0 || queued.is_some();

        // Final state change first, then execution feedback (server norm).
        let now = TimestampMs::now();
        if let Some(delta) = self
            .state
            .finish_run(&completed.action_id, toggle, running_after, now)
        {
            self.emit(delta.into_event());
        }
        self.emit(ServerEvent::ExecutionFinished {
            request_id: completed.request_id,
            run_id: completed.run_id,
            action_id: completed.action_id.clone(),
            outcome: completed.outcome,
            duration_ms: completed.duration_ms,
            finished_at_ms: now,
        });

        if let Some(queued) = queued {
            if remaining_active == 0 {
                if let Some(action) = action {
                    self.start_run(action, queued.run_id, queued.request_id, queued.client_id);
                } else {
                    tracing::error!(
                        action_id = %completed.action_id,
                        "queued run dropped: action definition missing"
                    );
                }
            } else {
                // Only `parallel` can have multiple active runs, and it never
                // queues; keep the request anyway rather than losing it.
                self.runtimes
                    .entry(completed.action_id.clone())
                    .or_default()
                    .queued = Some(queued);
            }
        }
    }
}

/// Sends countdown start/end notifications back to the engine actor for one run.
struct WaitSignals {
    tx: mpsc::UnboundedSender<EngineCommand>,
    action_id: ActionId,
    run_id: RunId,
}

impl WaitSignals {
    fn started(&self, ms: u64, style: WaitStyle) {
        let duration_ms = u32::try_from(ms).unwrap_or(u32::MAX);
        if duration_ms > 0 {
            let _ = self.tx.send(EngineCommand::CountdownStarted {
                action_id: self.action_id.clone(),
                run_id: self.run_id,
                duration_ms,
                style,
            });
        }
    }

    fn ended(&self) {
        let _ = self.tx.send(EngineCommand::CountdownEnded {
            action_id: self.action_id.clone(),
            run_id: self.run_id,
        });
    }
}

/// Execute an action's steps sequentially, fail-fast, honouring `cancel`.
async fn execute_steps(
    action: &ActionDef,
    context: &RunContext,
    macros: &dyn MacroExecutor,
    scripts: &dyn ScriptExecutor,
    system: &dyn SystemExecutor,
    signals: &WaitSignals,
    cancel: &CancellationToken,
) -> ExecutionOutcome {
    loop {
        for step in &action.steps {
            if cancel.is_cancelled() {
                return ExecutionOutcome::Cancelled;
            }
            let result = match step {
                ActionStep::Wait { ms, style } => {
                    sleep_with_countdown(cancel, *ms, signals, *style).await
                }
                ActionStep::Script { script, delay_ms } => {
                    match scripts.execute_script(script, context, cancel).await {
                        Ok(()) => {
                            sleep_with_countdown(cancel, *delay_ms, signals, WaitStyle::Number)
                                .await
                        }
                        Err(failure) => Err(failure),
                    }
                }
                ActionStep::Macro { ops, delay_ms } => {
                    match macros.execute_macro(ops, cancel).await {
                        Ok(()) => {
                            sleep_with_countdown(cancel, *delay_ms, signals, WaitStyle::Number)
                                .await
                        }
                        Err(failure) => Err(failure),
                    }
                }
                ActionStep::OpenUrl { url, delay_ms } => match system.open_url(url, cancel).await {
                    Ok(()) => {
                        sleep_with_countdown(cancel, *delay_ms, signals, WaitStyle::Number).await
                    }
                    Err(failure) => Err(failure),
                },
                ActionStep::Launch {
                    target,
                    args,
                    delay_ms,
                } => match system.launch(target, args, cancel).await {
                    Ok(()) => {
                        sleep_with_countdown(cancel, *delay_ms, signals, WaitStyle::Number).await
                    }
                    Err(failure) => Err(failure),
                },
                ActionStep::SwitchProfile {
                    profile_id,
                    delay_ms,
                } => match system.switch_profile(profile_id, cancel).await {
                    Ok(()) => {
                        sleep_with_countdown(cancel, *delay_ms, signals, WaitStyle::Number).await
                    }
                    Err(failure) => Err(failure),
                },
            };
            if let Err(failure) = result {
                if cancel.is_cancelled() {
                    return ExecutionOutcome::Cancelled;
                }
                return ExecutionOutcome::Failed {
                    message: sanitize_message(failure.message()),
                };
            }
        }
        if cancel.is_cancelled() {
            return ExecutionOutcome::Cancelled;
        }
        let Some(repeat_after_ms) = action.repeat_after_ms else {
            return ExecutionOutcome::Succeeded;
        };
        // A repeating action stays in the same admitted run. The repeat wait is
        // cancellation-aware and uses the existing countdown event path.
        if sleep_with_countdown(cancel, repeat_after_ms, signals, WaitStyle::Number)
            .await
            .is_err()
        {
            return ExecutionOutcome::Cancelled;
        }
    }
}

/// Cancellation-aware sleep that announces a countdown to the actor for `ms > 0`.
async fn sleep_with_countdown(
    cancel: &CancellationToken,
    ms: u64,
    signals: &WaitSignals,
    style: WaitStyle,
) -> Result<(), StepFailure> {
    if ms == 0 {
        return sleep_cancel(cancel, 0).await;
    }
    signals.started(ms, style);
    let result = sleep_cancel(cancel, ms).await;
    signals.ended();
    result
}

/// Cancellation-aware sleep. `ms == 0` checks the token once and returns.
async fn sleep_cancel(cancel: &CancellationToken, ms: u64) -> Result<(), StepFailure> {
    if ms == 0 {
        return if cancel.is_cancelled() {
            Err(StepFailure::new("run cancelled"))
        } else {
            Ok(())
        };
    }
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(StepFailure::new("run cancelled")),
        () = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::clone_on_copy,
        clippy::map_unwrap_or
    )]
    use super::*;
    use std::{collections::VecDeque, sync::Mutex};

    use serde_json::json;
    use tokio::sync::Semaphore;

    use crate::action::ActionRegistry;

    // ---------------------------------------------------------------------
    // Fake executors
    // ---------------------------------------------------------------------

    #[derive(Clone)]
    enum ScriptBehavior {
        Succeed,
        Fail(String),
        Gate(Arc<Semaphore>),
        GateThenFail(Arc<Semaphore>, String),
        /// Blocks on the gate and ignores cancellation; used to keep a run
        /// active while later requests race it.
        GateIgnoreCancel(Arc<Semaphore>),
    }

    /// Per-script plan: either one behavior repeated for every call or a
    /// sequence consumed one per call (then defaulting to success).
    #[derive(Clone)]
    enum ScriptPlan {
        Repeat(ScriptBehavior),
        Sequence(VecDeque<ScriptBehavior>),
    }

    impl ScriptPlan {
        fn next(&mut self) -> ScriptBehavior {
            match self {
                Self::Repeat(behavior) => behavior.clone(),
                Self::Sequence(queue) => queue.pop_front().unwrap_or(ScriptBehavior::Succeed),
            }
        }
    }

    #[derive(Clone)]
    enum MacroBehavior {
        Succeed,
        Fail(String),
    }

    struct FakeExecutors {
        calls_tx: mpsc::UnboundedSender<String>,
        log: Mutex<Vec<String>>,
        scripts: Mutex<HashMap<String, ScriptPlan>>,
        macros: Mutex<VecDeque<MacroBehavior>>,
    }

    impl FakeExecutors {
        fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<String>) {
            let (calls_tx, calls_rx) = mpsc::unbounded_channel();
            (
                Arc::new(Self {
                    calls_tx,
                    log: Mutex::new(Vec::new()),
                    scripts: Mutex::new(HashMap::new()),
                    macros: Mutex::new(VecDeque::new()),
                }),
                calls_rx,
            )
        }

        fn set_script(&self, id: &str, behavior: ScriptBehavior) {
            self.scripts
                .lock()
                .expect("script behaviors lock")
                .insert(id.to_owned(), ScriptPlan::Repeat(behavior));
        }

        fn set_script_sequence(&self, id: &str, behaviors: Vec<ScriptBehavior>) {
            self.scripts
                .lock()
                .expect("script behaviors lock")
                .insert(id.to_owned(), ScriptPlan::Sequence(behaviors.into()));
        }

        fn push_macro(&self, behavior: MacroBehavior) {
            self.macros
                .lock()
                .expect("macro behaviors lock")
                .push_back(behavior);
        }

        fn record(&self, label: String) {
            self.log.lock().expect("log lock").push(label.clone());
            let _ = self.calls_tx.send(label);
        }

        fn log(&self) -> Vec<String> {
            self.log.lock().expect("log lock").clone()
        }
    }

    #[async_trait]
    impl ScriptExecutor for FakeExecutors {
        async fn execute_script(
            &self,
            script: &ScriptId,
            _context: &RunContext,
            cancel: &CancellationToken,
        ) -> Result<(), StepFailure> {
            let label = format!("script:{script}");
            self.record(label);
            let behavior = self
                .scripts
                .lock()
                .expect("script behaviors lock")
                .get_mut(&script.to_string())
                .map(ScriptPlan::next)
                .unwrap_or(ScriptBehavior::Succeed);
            match behavior {
                ScriptBehavior::Succeed => Ok(()),
                ScriptBehavior::Fail(message) => Err(StepFailure::new(message)),
                ScriptBehavior::Gate(gate) => wait_gate(&gate, cancel).await,
                ScriptBehavior::GateThenFail(gate, message) => {
                    wait_gate(&gate, cancel).await?;
                    Err(StepFailure::new(message))
                }
                ScriptBehavior::GateIgnoreCancel(gate) => match gate.acquire().await {
                    Ok(permit) => {
                        permit.forget();
                        Ok(())
                    }
                    Err(_) => Err(StepFailure::new("test gate closed")),
                },
            }
        }
    }

    #[async_trait]
    impl MacroExecutor for FakeExecutors {
        async fn execute_macro(
            &self,
            ops: &[MacroOp],
            _cancel: &CancellationToken,
        ) -> Result<(), StepFailure> {
            self.record(format!("macro:{}", ops.len()));
            let behavior = self
                .macros
                .lock()
                .expect("macro behaviors lock")
                .pop_front()
                .unwrap_or(MacroBehavior::Succeed);
            match behavior {
                MacroBehavior::Succeed => Ok(()),
                MacroBehavior::Fail(message) => Err(StepFailure::new(message)),
            }
        }
    }

    async fn wait_gate(
        gate: &Arc<Semaphore>,
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(StepFailure::new("run cancelled")),
            permit = gate.acquire() => {
                match permit {
                    Ok(permit) => {
                        permit.forget();
                        Ok(())
                    }
                    Err(_) => Err(StepFailure::new("test gate closed")),
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Test harness
    // ---------------------------------------------------------------------

    fn script_id(value: &str) -> ScriptId {
        serde_json::from_value(json!(value)).expect("valid script id")
    }

    fn registry(actions: Vec<serde_json::Value>, scripts: &[&str]) -> Arc<ActionRegistry> {
        let known: Vec<ScriptId> = scripts.iter().map(|id| script_id(id)).collect();
        let definitions: Vec<ActionDef> = actions
            .into_iter()
            .map(|value| serde_json::from_value(value).expect("valid action definition"))
            .collect();
        Arc::new(ActionRegistry::new(definitions, known).expect("valid action registry"))
    }

    fn options() -> EngineOptions {
        EngineOptions {
            dedupe_ttl: Duration::from_secs(300),
            dedupe_capacity: 128,
            event_capacity: 128,
        }
    }

    struct Harness {
        engine: Engine,
        handle: EngineHandle,
        fake: Arc<FakeExecutors>,
        calls: mpsc::UnboundedReceiver<String>,
    }

    fn harness(actions: Vec<serde_json::Value>, scripts: &[&str]) -> Harness {
        let (fake, calls) = FakeExecutors::new();
        let executors = EngineExecutors::new(
            Arc::clone(&fake) as Arc<dyn MacroExecutor>,
            Arc::clone(&fake) as Arc<dyn ScriptExecutor>,
        );
        let engine = Engine::spawn(registry(actions, scripts), executors, options());
        let handle = engine.handle();
        Harness {
            engine,
            handle,
            fake,
            calls,
        }
    }

    async fn next_call(calls: &mut mpsc::UnboundedReceiver<String>) -> String {
        tokio::time::timeout(Duration::from_secs(5), calls.recv())
            .await
            .expect("timed out waiting for executor call")
            .expect("executor call channel closed")
    }

    async fn next_event(rx: &mut broadcast::Receiver<ServerEvent>) -> ServerEvent {
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("timed out waiting for engine event")
            .expect("engine event channel closed")
    }

    /// Read the next state/feedback event, skipping transient countdown events
    /// (which are covered by dedicated tests).
    async fn next_event_without_countdown(
        rx: &mut broadcast::Receiver<ServerEvent>,
    ) -> ServerEvent {
        loop {
            let event = next_event(rx).await;
            if !matches!(event, ServerEvent::ActionCountdown { .. }) {
                return event;
            }
        }
    }

    async fn expect_state(
        rx: &mut broadcast::Receiver<ServerEvent>,
        action_id: &str,
        active: bool,
        running: bool,
    ) -> u64 {
        let event = next_event_without_countdown(rx).await;
        match event {
            ServerEvent::ActionStateChanged { revision, state } => {
                assert_eq!(state.action_id.as_str(), action_id, "state action id");
                assert_eq!(state.active, active, "active for {action_id}");
                assert_eq!(state.running, running, "running for {action_id}");
                revision.get()
            }
            other => panic!("expected action_state_changed, got {other:?}"),
        }
    }

    async fn expect_finished(
        rx: &mut broadcast::Receiver<ServerEvent>,
        run_id: RunId,
    ) -> ExecutionOutcome {
        let event = next_event_without_countdown(rx).await;
        match event {
            ServerEvent::ExecutionFinished {
                run_id: got_run_id,
                outcome,
                ..
            } => {
                assert_eq!(got_run_id, run_id, "execution_finished run id");
                outcome
            }
            other => panic!("expected execution_finished, got {other:?}"),
        }
    }

    fn toggle_action(id: &str, script: &str) -> serde_json::Value {
        json!({
            "id": id,
            "name": "Toggle",
            "feedback": "toggle",
            "concurrency": "drop",
            "steps": [{"type": "script", "script": script}],
        })
    }

    fn momentary_action(id: &str, script: &str, policy: &str) -> serde_json::Value {
        json!({
            "id": id,
            "name": "Momentary",
            "feedback": "momentary",
            "concurrency": policy,
            "steps": [{"type": "script", "script": script}],
        })
    }

    // ---------------------------------------------------------------------
    // Tests
    // ---------------------------------------------------------------------

    #[tokio::test]
    async fn toggle_success_flips_active_after_running_and_before_finished() {
        let mut h = harness(
            vec![toggle_action("mic.toggle", "hello_python")],
            &["hello_python"],
        );
        let (mut events, snapshot) = h.handle.subscribe().await.expect("subscribe");
        assert_eq!(snapshot.revision.get(), 0);
        assert_eq!(snapshot.actions.len(), 1);
        assert!(!snapshot.actions[0].active);
        assert!(!snapshot.actions[0].running);

        let client = ClientId::new();
        let request = RequestId::new();
        let admission = h
            .handle
            .execute(client, request, ActionId::new("mic.toggle").unwrap())
            .await
            .expect("admission");
        assert_eq!(admission.disposition, ExecuteDisposition::Started);

        // running=true delta, final active=true/running=false delta, then finished.
        assert_eq!(
            expect_state(&mut events, "mic.toggle", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "mic.toggle", true, false).await,
            2
        );
        let outcome = expect_finished(&mut events, admission.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);

        // Snapshot after completion reflects the final state and revision.
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert_eq!(snapshot.revision.get(), 2);
        assert!(snapshot.actions[0].active);
        assert!(!snapshot.actions[0].running);

        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn failed_run_does_not_toggle_and_reports_bounded_message() {
        let mut h = harness(
            vec![toggle_action("mic.toggle", "hello_python")],
            &["hello_python"],
        );
        h.fake.set_script(
            "hello_python",
            ScriptBehavior::Fail("boom\nwith control chars".to_owned()),
        );
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");

        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("mic.toggle").unwrap(),
            )
            .await
            .expect("admission");

        assert_eq!(
            expect_state(&mut events, "mic.toggle", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "mic.toggle", false, false).await,
            2
        );
        let outcome = expect_finished(&mut events, admission.run_id).await;
        match outcome {
            ExecutionOutcome::Failed { message } => {
                assert_eq!(message, "boom with control chars");
                assert!(
                    message.chars().count()
                        <= streamdeck_protocol::wire::MAX_ERROR_MESSAGE_CHARS + 1
                );
            }
            other => panic!("expected Failure, got {other:?}"),
        }
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(!snapshot.actions[0].active, "failed run must not toggle");
        assert!(!snapshot.actions[0].running);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn momentary_success_never_sets_active() {
        let mut h = harness(
            vec![momentary_action("demo.python", "hello_python", "drop")],
            &["hello_python"],
        );
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("demo.python").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Succeeded
        );
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(!snapshot.actions[0].active);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn steps_execute_in_order_with_delays_and_fail_fast() {
        let action = json!({
            "id": "multi.demo",
            "name": "Multi",
            "steps": [
                {"type": "wait", "ms": 20},
                {"type": "macro", "ops": [{"type": "text", "text": "hi"}], "delay_ms": 10},
                {"type": "script", "script": "hello_python", "delay_ms": 0},
                {"type": "wait", "ms": 5},
                {"type": "macro", "ops": [{"type": "key_tap", "key": "a"}]}
            ],
        });
        let mut h = harness(vec![action], &["hello_python"]);
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("multi.demo").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(
            expect_state(&mut events, "multi.demo", false, true).await,
            1
        );

        assert_eq!(next_call(&mut h.calls).await, "macro:1");
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(next_call(&mut h.calls).await, "macro:1");
        assert_eq!(
            expect_state(&mut events, "multi.demo", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Succeeded
        );
        assert_eq!(
            h.fake.log(),
            vec!["macro:1", "script:hello_python", "macro:1"],
            "steps must execute in declared order"
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn failure_stops_remaining_steps() {
        let action = json!({
            "id": "multi.demo",
            "name": "Multi",
            "steps": [
                {"type": "script", "script": "hello_python"},
                {"type": "script", "script": "demo_fail"},
                {"type": "script", "script": "hello_python"}
            ],
        });
        let mut h = harness(vec![action], &["hello_python", "demo_fail"]);
        h.fake.set_script(
            "demo_fail",
            ScriptBehavior::Fail("script 'demo_fail' exited with code 1".to_owned()),
        );
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("multi.demo").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(
            expect_state(&mut events, "multi.demo", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(next_call(&mut h.calls).await, "script:demo_fail");
        assert_eq!(
            expect_state(&mut events, "multi.demo", false, false).await,
            2
        );
        let outcome = expect_finished(&mut events, admission.run_id).await;
        assert_eq!(
            outcome,
            ExecutionOutcome::Failed {
                message: "script 'demo_fail' exited with code 1".to_owned()
            }
        );
        assert_eq!(
            h.fake.log(),
            vec!["script:hello_python", "script:demo_fail"]
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn macro_failure_is_reported_and_skips_remaining_steps() {
        let action = json!({
            "id": "macro.demo",
            "name": "Macro",
            "steps": [
                {"type": "macro", "ops": [{"type": "key_tap", "key": "a"}], "delay_ms": 500},
                {"type": "wait", "ms": 500}
            ],
        });
        let mut h = harness(vec![action], &[]);
        h.fake
            .push_macro(MacroBehavior::Fail("input worker unavailable".to_owned()));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("macro.demo").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(
            expect_state(&mut events, "macro.demo", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "macro:1");
        assert_eq!(
            expect_state(&mut events, "macro.demo", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Failed {
                message: "input worker unavailable".to_owned()
            }
        );
        // Only the macro ran; the failing step's delay and the following wait
        // were skipped (the test would otherwise take ~1 s).
        assert_eq!(h.fake.log(), vec!["macro:1"]);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn wait_emits_countdown_and_snapshot_reports_remaining() {
        let action = json!({
            "id": "wait.demo",
            "name": "Wait",
            "steps": [{"type": "wait", "ms": 400}],
        });
        let h = harness(vec![action], &[]);
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("wait.demo").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(expect_state(&mut events, "wait.demo", false, true).await, 1);
        match next_event(&mut events).await {
            ServerEvent::ActionCountdown {
                action_id,
                remaining_ms,
                total_ms,
                style,
            } => {
                assert_eq!(action_id.as_str(), "wait.demo");
                assert_eq!(remaining_ms, 400);
                assert_eq!(total_ms, Some(400));
                assert_eq!(style, WaitStyle::Number);
            }
            other => panic!("expected countdown start, got {other:?}"),
        }

        // A late subscriber during the wait sees the remaining time in its
        // snapshot and no stale countdown delta.
        let (mut late_events, snapshot) = h.handle.subscribe().await.expect("subscribe");
        assert_eq!(snapshot.countdowns.len(), 1);
        assert_eq!(snapshot.countdowns[0].action_id.as_str(), "wait.demo");
        assert!(
            snapshot.countdowns[0].remaining_ms > 0 && snapshot.countdowns[0].remaining_ms <= 400,
            "remaining {}",
            snapshot.countdowns[0].remaining_ms
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(30), late_events.recv())
                .await
                .is_err()
        );

        assert_eq!(
            expect_state(&mut events, "wait.demo", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Succeeded
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn repeating_action_runs_again_after_countdown_and_second_press_stops_it() {
        let mut action = momentary_action("repeat.demo", "hello_python", "drop");
        action["repeat_after_ms"] = json!(100);
        let mut h = harness(vec![action], &["hello_python"]);
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("repeat.demo").unwrap();

        let admission = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("first admission");
        assert_eq!(admission.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "repeat.demo", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        match next_event(&mut events).await {
            ServerEvent::ActionCountdown {
                action_id,
                remaining_ms,
                total_ms,
                style,
            } => {
                assert_eq!(action_id.as_str(), "repeat.demo");
                assert_eq!(remaining_ms, 100);
                assert_eq!(total_ms, Some(100));
                assert_eq!(style, WaitStyle::Number);
            }
            other => panic!("expected repeat countdown, got {other:?}"),
        }

        // The interval elapses and the same admitted run executes the step again.
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // A second press while the loop is active stops it, with no new run.
        let stopped = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("stop admission");
        assert_eq!(stopped.disposition, ExecuteDisposition::Stopped);
        assert_eq!(
            expect_state(&mut events, "repeat.demo", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Cancelled
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(200), h.calls.recv())
                .await
                .is_err()
        );
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(!snapshot.actions[0].running);
        assert!(snapshot.countdowns.is_empty());
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn repeating_action_stops_after_a_failed_step() {
        let mut action = momentary_action("repeat.fail", "hello_python", "drop");
        action["repeat_after_ms"] = json!(100);
        let mut h = harness(vec![action], &["hello_python"]);
        h.fake
            .set_script("hello_python", ScriptBehavior::Fail("nope".to_owned()));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("repeat.fail").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(admission.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "repeat.fail", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "repeat.fail", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Failed {
                message: "nope".to_owned()
            }
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(200), h.calls.recv())
                .await
                .is_err()
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn legacy_protocol_runs_a_repeat_action_once_without_countdown() {
        let mut action = momentary_action("repeat.legacy", "hello_python", "drop");
        action["repeat_after_ms"] = json!(100);
        let mut h = harness(vec![action], &["hello_python"]);
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute_for_protocol(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("repeat.legacy").unwrap(),
                6,
            )
            .await
            .expect("legacy admission");
        assert_eq!(admission.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "repeat.legacy", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "repeat.legacy", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, admission.run_id).await,
            ExecutionOutcome::Succeeded
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(200), h.calls.recv())
                .await
                .is_err()
        );
        assert!(
            h.handle
                .snapshot()
                .await
                .expect("snapshot")
                .countdowns
                .is_empty()
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn duplicate_request_returns_same_run_id_and_never_reruns() {
        let mut h = harness(
            vec![momentary_action("demo.python", "hello_python", "drop")],
            &["hello_python"],
        );
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let request = RequestId::new();
        let action_id = ActionId::new("demo.python").unwrap();

        let first = h
            .handle
            .execute(client, request, action_id.clone())
            .await
            .expect("first");
        assert_eq!(first.disposition, ExecuteDisposition::Started);
        // Duplicate while the run is still in flight.
        let second = h
            .handle
            .execute(client, request, action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Duplicate);
        assert_eq!(second.run_id, first.run_id);
        assert_eq!(second.action_id, action_id);

        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, first.run_id).await,
            ExecutionOutcome::Succeeded
        );

        // Duplicate after completion: still cached, still same run id.
        let third = h
            .handle
            .execute(client, request, action_id.clone())
            .await
            .expect("third");
        assert_eq!(third.disposition, ExecuteDisposition::Duplicate);
        assert_eq!(third.run_id, first.run_id);
        // No events were generated by duplicates.
        assert!(
            tokio::time::timeout(Duration::from_millis(100), events.recv())
                .await
                .is_err()
        );
        assert_eq!(h.fake.log(), vec!["script:hello_python"]);

        // The same request id from a different client is a fresh request.
        let other_client = ClientId::new();
        let other = h
            .handle
            .execute(other_client, request, action_id.clone())
            .await
            .expect("other");
        assert_eq!(other.disposition, ExecuteDisposition::Started);
        assert_ne!(other.run_id, first.run_id);
        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            3
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, false).await,
            4
        );
        assert_eq!(
            expect_finished(&mut events, other.run_id).await,
            ExecutionOutcome::Succeeded
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn unknown_and_disabled_actions_are_rejected_before_admission() {
        let mut disabled = momentary_action("demo.python", "hello_python", "drop");
        disabled["enabled"] = json!(false);
        let h = harness(vec![disabled], &["hello_python"]);
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");

        let err = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("missing.action").unwrap(),
            )
            .await
            .expect_err("unknown action");
        assert_eq!(err.code, ErrorCode::UnknownAction);
        assert!(!err.retryable);

        let request = RequestId::new();
        let client = ClientId::new();
        let err = h
            .handle
            .execute(client, request, ActionId::new("demo.python").unwrap())
            .await
            .expect_err("disabled action");
        assert_eq!(err.code, ErrorCode::ActionDisabled);
        assert!(!err.retryable);

        // Errors are not cached: the same request id is re-validated, not
        // reported as a duplicate.
        let err = h
            .handle
            .execute(client, request, ActionId::new("demo.python").unwrap())
            .await
            .expect_err("disabled action again");
        assert_eq!(err.code, ErrorCode::ActionDisabled);

        assert!(
            tokio::time::timeout(Duration::from_millis(100), events.recv())
                .await
                .is_err()
        );
        assert!(h.fake.log().is_empty());
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn drop_policy_allows_new_request_after_completion_and_dedupes_while_running() {
        let gate = Arc::new(Semaphore::new(0));
        let mut h = harness(
            vec![momentary_action("demo.python", "hello_python", "drop")],
            &["hello_python"],
        );
        h.fake
            .set_script("hello_python", ScriptBehavior::Gate(Arc::clone(&gate)));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("demo.python").unwrap();
        let request = RequestId::new();

        let first = h
            .handle
            .execute(client, request, action_id.clone())
            .await
            .expect("first");
        assert_eq!(first.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // Same request id while running: duplicate, not busy.
        let dup = h
            .handle
            .execute(client, request, action_id.clone())
            .await
            .expect("dup");
        assert_eq!(dup.disposition, ExecuteDisposition::Duplicate);
        assert_eq!(dup.run_id, first.run_id);

        // New request id: busy while the first run is still active.
        let busy = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect_err("busy");
        assert_eq!(busy.code, ErrorCode::ActionBusy);

        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "demo.python", false, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, first.run_id).await,
            ExecutionOutcome::Succeeded
        );

        // After completion a fresh request is admitted.
        let second = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Started);
        assert_ne!(second.run_id, first.run_id);
        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            3
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "demo.python", false, false).await,
            4
        );
        assert_eq!(
            expect_finished(&mut events, second.run_id).await,
            ExecutionOutcome::Succeeded
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn cancel_previous_cancels_active_and_starts_new_run() {
        let gate = Arc::new(Semaphore::new(0));
        let mut toggle = toggle_action("brb.toggle", "hello_python");
        toggle["concurrency"] = json!("cancel_previous");
        let mut h = harness(vec![toggle], &["hello_python"]);
        h.fake
            .set_script("hello_python", ScriptBehavior::Gate(Arc::clone(&gate)));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("brb.toggle").unwrap();

        let first = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("first");
        assert_eq!(first.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "brb.toggle", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // Second request cancels the first and is admitted as started.
        let second = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Started);
        assert_ne!(second.run_id, first.run_id);

        // First run finishes cancelled; no state delta (still running), then the
        // queued second run starts.
        let outcome = expect_finished(&mut events, first.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Cancelled);
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // Release the second run; toggle flips once on success.
        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "brb.toggle", true, false).await,
            2
        );
        assert_eq!(
            expect_finished(&mut events, second.run_id).await,
            ExecutionOutcome::Succeeded
        );
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(snapshot.actions[0].active);
        assert!(!snapshot.actions[0].running);
        assert_eq!(h.fake.log().len(), 2);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn parallel_runs_keep_running_true_until_last_finishes() {
        let gate = Arc::new(Semaphore::new(0));
        let mut action = momentary_action("window.cycle", "hello_python", "parallel");
        action["name"] = json!("Cycle");
        let mut h = harness(vec![action], &["hello_python"]);
        h.fake
            .set_script("hello_python", ScriptBehavior::Gate(Arc::clone(&gate)));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("window.cycle").unwrap();

        let first = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("first");
        assert_eq!(first.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "window.cycle", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        let second = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Started);
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // Release the first run only: it finishes, but running stays true (no
        // state delta at all) because the second run is still active.
        gate.add_permits(1);
        let outcome = expect_finished(&mut events, first.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(
            snapshot.actions[0].running,
            "still running while second run active"
        );

        // Release the second run: final delta clears running, then finished.
        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "window.cycle", false, false).await,
            2
        );
        let outcome = expect_finished(&mut events, second.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(!snapshot.actions[0].running);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn queued_duplicate_and_full_queue() {
        let gate = Arc::new(Semaphore::new(0));
        let mut h = harness(
            vec![momentary_action("scene.next", "hello_python", "queue")],
            &["hello_python"],
        );
        h.fake
            .set_script("hello_python", ScriptBehavior::Gate(Arc::clone(&gate)));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("scene.next").unwrap();

        let first = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("first");
        assert_eq!(first.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "scene.next", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        let queued_request = RequestId::new();
        let second = h
            .handle
            .execute(client, queued_request, action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Queued);

        // Duplicate of the queued request: duplicate, not queue_full.
        let dup = h
            .handle
            .execute(client, queued_request, action_id.clone())
            .await
            .expect("dup");
        assert_eq!(dup.disposition, ExecuteDisposition::Duplicate);
        assert_eq!(dup.run_id, second.run_id);

        // Fresh request while queue is full: queue_full.
        let err = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect_err("full");
        assert_eq!(err.code, ErrorCode::QueueFull);
        assert!(err.retryable);

        // Release the active run: its success emits finished, then the queued
        // run starts (still running) and eventually finishes too.
        gate.add_permits(1);
        let outcome = expect_finished(&mut events, first.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(snapshot.actions[0].running, "queued run is now running");

        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "scene.next", false, false).await,
            2
        );
        let outcome = expect_finished(&mut events, second.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn queue_runs_after_active_failure_and_toggle_toggles_once() {
        let gate = Arc::new(Semaphore::new(0));
        let mut action = toggle_action("obs.record.toggle", "hello_python");
        action["concurrency"] = json!("queue");
        let mut h = harness(vec![action], &["hello_python"]);
        h.fake.set_script_sequence(
            "hello_python",
            vec![
                ScriptBehavior::GateThenFail(Arc::clone(&gate), "first run fails".to_owned()),
                ScriptBehavior::Gate(Arc::clone(&gate)),
            ],
        );
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("obs.record.toggle").unwrap();

        let first = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("first");
        assert_eq!(first.disposition, ExecuteDisposition::Started);
        assert_eq!(
            expect_state(&mut events, "obs.record.toggle", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        let second = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Queued);

        gate.add_permits(1);
        let outcome = expect_finished(&mut events, first.run_id).await;
        assert!(matches!(outcome, ExecutionOutcome::Failed { .. }));
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        // No final delta between the failure and the queued run start: running
        // stayed true and active did not change.
        let snapshot = h.handle.snapshot().await.expect("snapshot");
        assert!(snapshot.actions[0].running);
        assert!(!snapshot.actions[0].active);

        // Second run succeeds: only now does the toggle flip.
        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "obs.record.toggle", true, false).await,
            2
        );
        let outcome = expect_finished(&mut events, second.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn cancel_previous_supersedes_a_pending_request() {
        let gate = Arc::new(Semaphore::new(0));
        let mut action = momentary_action("scene.next", "hello_python", "cancel_previous");
        action["name"] = json!("Next Scene");
        let mut h = harness(vec![action], &["hello_python"]);
        // The first run ignores cancellation so it stays active while the
        // second and third requests are admitted; this makes the pending-
        // supersede path deterministic.
        h.fake.set_script(
            "hello_python",
            ScriptBehavior::GateIgnoreCancel(Arc::clone(&gate)),
        );
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let client = ClientId::new();
        let action_id = ActionId::new("scene.next").unwrap();

        let first = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("first");
        assert_eq!(
            expect_state(&mut events, "scene.next", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // Second request: waiting behind the (cancelled) first run.
        let second = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("second");
        assert_eq!(second.disposition, ExecuteDisposition::Started);

        // Third request supersedes the pending second request, which is
        // reported cancelled even though it never ran.
        let third = h
            .handle
            .execute(client, RequestId::new(), action_id.clone())
            .await
            .expect("third");
        assert_eq!(third.disposition, ExecuteDisposition::Started);
        let outcome = expect_finished(&mut events, second.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Cancelled);

        // Release the first run's script. Its token was already cancelled by the
        // second request, so the run is reported cancelled (no toggle) and the
        // third run starts immediately afterwards (running stays true, so no
        // state delta).
        gate.add_permits(1);
        let outcome = expect_finished(&mut events, first.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Cancelled);
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // Release the third run: final state clears running, then finished.
        gate.add_permits(1);
        assert_eq!(
            expect_state(&mut events, "scene.next", false, false).await,
            2
        );
        let outcome = expect_finished(&mut events, third.run_id).await;
        assert_eq!(outcome, ExecutionOutcome::Succeeded);
        assert_eq!(
            h.fake.log().len(),
            2,
            "first and third runs invoked the script; pending second never started"
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn shutdown_cancels_active_runs_and_waits_for_cleanup() {
        let gate = Arc::new(Semaphore::new(0));
        let mut h = harness(
            vec![momentary_action("demo.python", "hello_python", "drop")],
            &["hello_python"],
        );
        h.fake
            .set_script("hello_python", ScriptBehavior::Gate(Arc::clone(&gate)));
        let (mut events, _) = h.handle.subscribe().await.expect("subscribe");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("demo.python").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            1
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");

        // shutdown() cancels the root token; the fake observes cancellation and
        // returns immediately, so the bounded wait completes promptly.
        tokio::time::timeout(Duration::from_secs(10), h.engine.shutdown())
            .await
            .expect("engine shutdown completed within grace period");

        // New admissions after shutdown are rejected without panicking.
        let err = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("demo.python").unwrap(),
            )
            .await
            .expect_err("shutdown");
        assert_eq!(err.code, ErrorCode::Overloaded);
        let _ = admission;
    }

    #[tokio::test]
    async fn subscribe_receives_only_events_after_its_snapshot() {
        let mut h = harness(
            vec![momentary_action("demo.python", "hello_python", "drop")],
            &["hello_python"],
        );
        // Run one action before subscribing.
        let first = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("demo.python").unwrap(),
            )
            .await
            .expect("first");
        // Wait for the run to finish by polling the snapshot.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = h.handle.snapshot().await.expect("snapshot");
            if !snapshot.actions[0].running {
                assert_eq!(snapshot.revision.get(), 2);
                break;
            }
            assert!(Instant::now() < deadline, "run did not finish");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(first.disposition, ExecuteDisposition::Started);

        // A late subscriber sees the final state in its snapshot and no stale
        // deltas on its receiver.
        let (mut events, snapshot) = h.handle.subscribe().await.expect("subscribe");
        assert_eq!(snapshot.revision.get(), 2);
        assert!(!snapshot.actions[0].running);
        assert!(
            tokio::time::timeout(Duration::from_millis(100), events.recv())
                .await
                .is_err(),
            "no stale events should be queued for a new subscriber"
        );

        // The next run's events arrive with strictly increasing revisions.
        let second = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("demo.python").unwrap(),
            )
            .await
            .expect("second");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, true).await,
            3
        );
        assert_eq!(next_call(&mut h.calls).await, "script:hello_python");
        assert_eq!(
            expect_state(&mut events, "demo.python", false, false).await,
            4
        );
        assert_eq!(
            expect_finished(&mut events, second.run_id).await,
            ExecutionOutcome::Succeeded
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn toggle_initial_active_is_reported_in_snapshot() {
        let mut action = toggle_action("mic.toggle", "hello_python");
        action["initial_active"] = json!(true);
        let h = harness(vec![action], &["hello_python"]);
        let (_events, snapshot) = h.handle.subscribe().await.expect("subscribe");
        assert!(snapshot.actions[0].active);
        assert_eq!(snapshot.actions[0].action_id.as_str(), "mic.toggle");
        let admission = h
            .handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("mic.toggle").unwrap(),
            )
            .await
            .expect("admission");
        assert_eq!(admission.disposition, ExecuteDisposition::Started);
        let snapshot = {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let snapshot = h.handle.snapshot().await.expect("snapshot");
                if !snapshot.actions[0].running {
                    break snapshot;
                }
                assert!(Instant::now() < deadline, "run did not finish");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        assert!(
            !snapshot.actions[0].active,
            "successful run flips true -> false"
        );
        h.engine.shutdown().await;
    }

    #[tokio::test]
    async fn failed_engine_shutdown_does_not_break_pending_replies() {
        // Sanity: dropping a handle's receiver path after shutdown yields a
        // retryable overloaded error rather than a panic.
        let h = harness(vec![], &[]);
        let handle = h.handle.clone();
        h.engine.shutdown().await;
        let err = handle
            .execute(
                ClientId::new(),
                RequestId::new(),
                ActionId::new("mic.toggle").unwrap(),
            )
            .await
            .expect_err("shutdown");
        assert_eq!(err.code, ErrorCode::Overloaded);
        assert!(err.retryable);
    }
}
