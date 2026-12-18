//! Dedicated input worker thread and typed execution errors.

use std::{
    fmt,
    sync::{Arc, RwLock},
    thread,
    time::{Duration, Instant},
};

use enigo::{
    Axis, Coordinate, Direction, Enigo, InputError as EnigoInputError, Keyboard, Mouse,
    NewConError, Settings,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::keys::KeyChord;
use crate::ops::{MacroOp, MacroValidationError, MouseButton, validate_macro};

/// Default bounded inbox capacity for [`InputWorker::spawn`].
pub const DEFAULT_QUEUE_CAPACITY: usize = 64;

/// Delay cancellation polling granularity.
const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Lifecycle state reported by [`InputWorker::health`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputStatus {
    /// The worker thread is starting and has not finished creating `Enigo`.
    Starting,
    /// `Enigo` was created; macros can be executed.
    Ready,
    /// `Enigo` could not be created (for example, macOS has not granted
    /// Accessibility, or no X11/Wayland display is reachable). The worker
    /// stays alive and reports the error on every execution.
    Unavailable,
    /// Shutdown was requested; the worker is draining/exiting.
    ShuttingDown,
    /// The worker thread has exited (normally or unexpectedly).
    Stopped,
}

/// Snapshot of the input worker's health.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputHealth {
    /// Current lifecycle state.
    pub status: InputStatus,
    /// Human-readable startup error or exit reason, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl InputHealth {
    /// True when the input backend is ready.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        matches!(self.status, InputStatus::Ready)
    }

    /// True when the input backend failed to start.
    #[must_use]
    pub const fn is_unavailable(&self) -> bool {
        matches!(self.status, InputStatus::Unavailable)
    }
}

/// Errors returned by [`InputWorker`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InputError {
    /// The operating system denied input injection. On macOS this means the
    /// Accessibility permission has not been granted to the responsible app.
    #[error("input permission denied (on macOS, grant Accessibility permission and restart)")]
    PermissionDenied,
    /// No usable input backend could be created or used.
    #[error("input backend unavailable: {0}")]
    Unavailable(String),
    /// The macro failed validation before or during execution.
    #[error("invalid macro: {0}")]
    InvalidMacro(#[from] MacroValidationError),
    /// enigo rejected a value (for example, invalid text or keycode).
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The operating system call failed while injecting input.
    #[error("input simulation failed: {0}")]
    Simulate(String),
    /// The macro was cancelled before completing.
    #[error("macro cancelled")]
    Cancelled,
    /// The worker thread stopped before accepting the request.
    #[error("input worker stopped")]
    WorkerStopped,
    /// The worker thread could not be spawned.
    #[error("input worker could not start: {0}")]
    WorkerStart(String),
    /// The worker accepted the request but dropped its reply channel.
    #[error("input request was dropped before completion")]
    RequestDropped,
}

impl From<EnigoInputError> for InputError {
    fn from(error: EnigoInputError) -> Self {
        match error {
            EnigoInputError::InvalidInput(message) => Self::InvalidInput(message.to_owned()),
            EnigoInputError::Mapping(message) => {
                Self::Simulate(format!("key mapping failed: {message}"))
            }
            EnigoInputError::Unmapping(message) => {
                Self::Simulate(format!("key unmapping failed: {message}"))
            }
            EnigoInputError::NoEmptyKeycodes => {
                Self::Simulate("the X11 keymap has no free keycodes".to_owned())
            }
            EnigoInputError::Simulate(message) => Self::Simulate(message.to_owned()),
        }
    }
}

impl From<NewConError> for InputError {
    fn from(error: NewConError) -> Self {
        match error {
            NewConError::NoPermission => Self::PermissionDenied,
            NewConError::EstablishCon(message) => Self::Unavailable(message.to_owned()),
            NewConError::Reply => Self::Unavailable("display server reply error".to_owned()),
            NewConError::NoEmptyKeycodes => Self::Unavailable("no unused keycodes".to_owned()),
        }
    }
}

enum WorkerCommand {
    Execute {
        ops: Vec<MacroOp>,
        cancel: CancellationToken,
        reply: oneshot::Sender<Result<(), InputError>>,
    },
    Shutdown {
        reply: oneshot::Sender<()>,
    },
}

/// One dedicated OS thread owning an [`Enigo`] connection and executing whole
/// macros serially.
///
/// Clone the worker via an `Arc` when sharing it; `execute` takes `&self` and
/// may be called concurrently, but requests are queued and applied one macro at
/// a time in submission order. The worker never runs scripts and does not
/// block Tokio worker threads.
pub struct InputWorker {
    tx: mpsc::Sender<WorkerCommand>,
    health: Arc<RwLock<InputHealth>>,
    join: Option<thread::JoinHandle<()>>,
}

impl fmt::Debug for InputWorker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputWorker")
            .field("health", &self.health())
            .finish_non_exhaustive()
    }
}

impl InputWorker {
    /// Spawn the input worker with [`DEFAULT_QUEUE_CAPACITY`].
    ///
    /// Returns an error only if the OS thread cannot be created. A failure to
    /// create `Enigo` (for example missing macOS Accessibility permission or no
    /// display) is reported through [`InputWorker::health`] and on execution;
    /// the worker stays alive so callers can surface a recoverable status.
    ///
    /// # Errors
    ///
    /// Returns [`InputError::WorkerStart`] when the worker thread cannot be
    /// spawned.
    pub fn spawn() -> Result<Self, InputError> {
        Self::spawn_with_capacity(DEFAULT_QUEUE_CAPACITY)
    }

    /// Spawn the input worker with an explicit bounded inbox capacity.
    ///
    /// # Errors
    ///
    /// Returns [`InputError::WorkerStart`] when `capacity` is zero or the
    /// worker thread cannot be spawned.
    pub fn spawn_with_capacity(capacity: usize) -> Result<Self, InputError> {
        if capacity == 0 {
            return Err(InputError::WorkerStart(
                "queue capacity must be greater than zero".to_owned(),
            ));
        }
        let (tx, rx) = mpsc::channel::<WorkerCommand>(capacity);
        let health = Arc::new(RwLock::new(InputHealth {
            status: InputStatus::Starting,
            detail: None,
        }));
        let worker_health = Arc::clone(&health);
        let join = thread::Builder::new()
            .name("streamdeck-input".to_owned())
            .spawn(move || worker_main(rx, &worker_health))
            .map_err(|error| InputError::WorkerStart(error.to_string()))?;
        Ok(Self {
            tx,
            health,
            join: Some(join),
        })
    }

    /// Snapshot the worker's current health.
    ///
    /// This reads shared state and never queues behind a running macro.
    #[must_use]
    pub fn health(&self) -> InputHealth {
        read_health(&self.health)
    }

    /// Convenience shortcut for `health().is_ready()`.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.health().is_ready()
    }

    /// Validate and execute a whole macro atomically on the input worker.
    ///
    /// The macro is validated before it is queued. The worker checks `cancel`
    /// before every operation and during delays (at most ~10 ms latency), then
    /// best-effort releases any keys/buttons still held by the macro. The
    /// future resolves only after the worker has finished cleanup, so a
    /// subsequent `execute` on another task cannot observe half-released state.
    ///
    /// # Errors
    ///
    /// - [`InputError::InvalidMacro`] if [`validate_macro`] rejects `ops`.
    /// - [`InputError::Cancelled`] if `cancel` is cancelled before or during
    ///   execution.
    /// - [`InputError::PermissionDenied`] / [`InputError::Unavailable`] if the
    ///   backend failed to start.
    /// - [`InputError::Simulate`] / [`InputError::InvalidInput`] if enigo
    ///   reports a failure.
    /// - [`InputError::WorkerStopped`] / [`InputError::RequestDropped`] if the
    ///   worker is gone.
    pub async fn execute(
        &self,
        ops: &[MacroOp],
        cancel: &CancellationToken,
    ) -> Result<(), InputError> {
        validate_macro(ops)?;
        if cancel.is_cancelled() {
            return Err(InputError::Cancelled);
        }
        let (reply, reply_rx) = oneshot::channel();
        let command = WorkerCommand::Execute {
            ops: ops.to_vec(),
            cancel: cancel.clone(),
            reply,
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(InputError::Cancelled),
            result = self.tx.send(command) => {
                result.map_err(|_| InputError::WorkerStopped)?;
            }
        }
        reply_rx.await.map_err(|_| InputError::RequestDropped)?
    }

    /// Gracefully stop the worker and wait for its thread to finish.
    ///
    /// Queued commands ahead of the shutdown request are processed first, so
    /// cancel active runs before awaiting shutdown. Dropping an `InputWorker`
    /// without calling `shutdown` still closes the inbox; the thread exits
    /// after its current command, but is not joined.
    ///
    /// # Errors
    ///
    /// Returns [`InputError::WorkerStopped`] if the worker thread panicked.
    pub async fn shutdown(mut self) -> Result<(), InputError> {
        let (reply, reply_rx) = oneshot::channel();
        let _ = self.tx.send(WorkerCommand::Shutdown { reply }).await;
        let _ = reply_rx.await;
        let Some(handle) = self.join.take() else {
            return Ok(());
        };
        match tokio::task::spawn_blocking(move || handle.join()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) | Err(_) => Err(InputError::WorkerStopped),
        }
    }
}

struct WorkerExitGuard {
    health: Arc<RwLock<InputHealth>>,
    clean: bool,
}

impl Drop for WorkerExitGuard {
    fn drop(&mut self) {
        if !self.clean {
            set_health(
                &self.health,
                InputStatus::Stopped,
                Some("input worker thread exited unexpectedly".to_owned()),
            );
        }
    }
}

fn worker_main(mut commands: mpsc::Receiver<WorkerCommand>, health: &Arc<RwLock<InputHealth>>) {
    let mut exit_guard = WorkerExitGuard {
        health: Arc::clone(health),
        clean: false,
    };
    let settings = Settings {
        // A daemon must not block on a macOS TCC prompt; surface NoPermission
        // through health/execute instead. Interactive onboarding can use the
        // default prompt settings in its own Enigo creation if desired.
        open_prompt_to_get_permissions: false,
        ..Settings::default()
    };
    let (mut enigo, startup_error) = match Enigo::new(&settings) {
        Ok(enigo) => {
            set_health(health, InputStatus::Ready, None);
            (Some(enigo), None)
        }
        Err(error) => {
            let mapped = InputError::from(error);
            set_health(health, InputStatus::Unavailable, Some(mapped.to_string()));
            (None, Some(mapped))
        }
    };

    while let Some(command) = commands.blocking_recv() {
        match command {
            WorkerCommand::Execute { ops, cancel, reply } => {
                let result = if cancel.is_cancelled() {
                    Err(InputError::Cancelled)
                } else if let Some(enigo) = enigo.as_mut() {
                    execute_macro(enigo, &ops, &cancel)
                } else {
                    Err(startup_error.clone().unwrap_or_else(|| {
                        InputError::Unavailable("input worker is not initialized".to_owned())
                    }))
                };
                let _ = reply.send(result);
            }
            WorkerCommand::Shutdown { reply } => {
                set_health(health, InputStatus::ShuttingDown, None);
                let _ = reply.send(());
                break;
            }
        }
    }

    // Dropping Enigo releases any keys it still tracks when
    // `release_keys_when_dropped` is enabled (the default).
    drop(enigo);
    exit_guard.clean = true;
    set_health(health, InputStatus::Stopped, None);
}

fn set_health(health: &RwLock<InputHealth>, status: InputStatus, detail: Option<String>) {
    let mut guard = match health.write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = InputHealth { status, detail };
}

fn read_health(health: &RwLock<InputHealth>) -> InputHealth {
    match health.read() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

#[derive(Default)]
struct HeldState {
    keys: Vec<crate::keys::KeyTarget>,
    buttons: Vec<MouseButton>,
}

fn execute_macro(
    enigo: &mut Enigo,
    ops: &[MacroOp],
    cancel: &CancellationToken,
) -> Result<(), InputError> {
    let mut held = HeldState::default();
    let outcome = (|| -> Result<(), InputError> {
        for op in ops {
            if cancel.is_cancelled() {
                return Err(InputError::Cancelled);
            }
            apply_op(enigo, op, &mut held)?;
            let delay_ms = op.delay_ms();
            if delay_ms > 0 {
                sleep_cancellable(delay_ms, cancel)?;
            }
        }
        Ok(())
    })();
    release_held(enigo, &mut held);
    outcome
}

fn apply_op(enigo: &mut Enigo, op: &MacroOp, held: &mut HeldState) -> Result<(), InputError> {
    match op {
        MacroOp::KeyTap { key, .. } => tap_chord(enigo, key, held),
        MacroOp::KeyDown { key, .. } => {
            if held.keys.contains(key) {
                return Err(InputError::Simulate(format!("key {key} is already held")));
            }
            enigo.key(key.enigo_key(), Direction::Press)?;
            held.keys.push(*key);
            Ok(())
        }
        MacroOp::KeyUp { key, .. } => {
            let Some(position) = held.keys.iter().position(|held_key| held_key == key) else {
                return Err(InputError::Simulate(format!("key {key} is not held")));
            };
            enigo.key(key.enigo_key(), Direction::Release)?;
            held.keys.remove(position);
            Ok(())
        }
        MacroOp::Text { text, .. } => {
            enigo.text(text)?;
            Ok(())
        }
        MacroOp::MouseMoveAbs { x, y, .. } => {
            enigo.move_mouse(*x, *y, Coordinate::Abs)?;
            Ok(())
        }
        MacroOp::MouseMoveRel { dx, dy, .. } => {
            enigo.move_mouse(*dx, *dy, Coordinate::Rel)?;
            Ok(())
        }
        MacroOp::MouseClick { button, .. } => {
            if held.buttons.contains(button) {
                return Err(InputError::Simulate(format!(
                    "mouse button {button} is already held"
                )));
            }
            enigo.button(button.enigo_button(), Direction::Click)?;
            Ok(())
        }
        MacroOp::MouseDown { button, .. } => {
            if held.buttons.contains(button) {
                return Err(InputError::Simulate(format!(
                    "mouse button {button} is already held"
                )));
            }
            enigo.button(button.enigo_button(), Direction::Press)?;
            held.buttons.push(*button);
            Ok(())
        }
        MacroOp::MouseUp { button, .. } => {
            let Some(position) = held
                .buttons
                .iter()
                .position(|held_button| held_button == button)
            else {
                return Err(InputError::Simulate(format!(
                    "mouse button {button} is not held"
                )));
            };
            enigo.button(button.enigo_button(), Direction::Release)?;
            held.buttons.remove(position);
            Ok(())
        }
        MacroOp::Scroll { dx, dy, .. } => {
            if *dy != 0 {
                enigo.scroll(*dy, Axis::Vertical)?;
            }
            if *dx != 0 {
                enigo.scroll(*dx, Axis::Horizontal)?;
            }
            Ok(())
        }
    }
}

fn tap_chord(enigo: &mut Enigo, chord: &KeyChord, held: &mut HeldState) -> Result<(), InputError> {
    let mut added = Vec::new();
    for modifier in chord.modifiers() {
        let target = crate::keys::KeyTarget::Modifier(*modifier);
        if !held.keys.contains(&target) {
            enigo.key(modifier.enigo_key(), Direction::Press)?;
            held.keys.push(target);
            added.push(target);
        }
    }
    let tap_result = enigo.key(chord.key().enigo_key(), Direction::Click);
    let mut release_error = None;
    for target in added.into_iter().rev() {
        match enigo.key(target.enigo_key(), Direction::Release) {
            Ok(()) => held.keys.retain(|held_key| *held_key != target),
            Err(error) => {
                if release_error.is_none() {
                    release_error = Some(InputError::from(error));
                }
            }
        }
    }
    match tap_result {
        Err(error) => Err(InputError::from(error)),
        Ok(()) => match release_error {
            Some(error) => Err(error),
            None => Ok(()),
        },
    }
}

fn release_held(enigo: &mut Enigo, held: &mut HeldState) {
    for button in held.buttons.drain(..).rev() {
        let _ = enigo.button(button.enigo_button(), Direction::Release);
    }
    for key in held.keys.drain(..).rev() {
        let _ = enigo.key(key.enigo_key(), Direction::Release);
    }
}

fn sleep_cancellable(delay_ms: u64, cancel: &CancellationToken) -> Result<(), InputError> {
    let deadline = Instant::now() + Duration::from_millis(delay_ms);
    loop {
        if cancel.is_cancelled() {
            return Err(InputError::Cancelled);
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(now);
        thread::sleep(remaining.min(CANCEL_POLL_INTERVAL));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    async fn settle(worker: &InputWorker) -> InputHealth {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let health = worker.health();
            if health.status != InputStatus::Starting {
                return health;
            }
            if tokio::time::Instant::now() >= deadline {
                return health;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[test]
    fn public_types_are_send_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<InputWorker>();
        assert_send_sync::<InputHealth>();
        assert_send_sync::<InputStatus>();
        assert_send_sync::<InputError>();
        assert_send_sync::<MacroOp>();
    }

    #[test]
    fn maps_startup_and_input_errors() {
        assert_eq!(
            InputError::from(NewConError::NoPermission),
            InputError::PermissionDenied
        );
        assert_eq!(
            InputError::from(NewConError::EstablishCon("no display")),
            InputError::Unavailable("no display".to_owned())
        );
        assert_eq!(
            InputError::from(NewConError::Reply),
            InputError::Unavailable("display server reply error".to_owned())
        );
        assert_eq!(
            InputError::from(EnigoInputError::InvalidInput("bad")),
            InputError::InvalidInput("bad".to_owned())
        );
        assert_eq!(
            InputError::from(EnigoInputError::Simulate("nope")),
            InputError::Simulate("nope".to_owned())
        );
        assert_eq!(
            InputError::from(EnigoInputError::NoEmptyKeycodes),
            InputError::Simulate("the X11 keymap has no free keycodes".to_owned())
        );
    }

    #[tokio::test]
    async fn rejects_zero_capacity() {
        assert!(matches!(
            InputWorker::spawn_with_capacity(0),
            Err(InputError::WorkerStart(_))
        ));
    }

    #[tokio::test]
    async fn health_reports_startup_and_shutdown() {
        let worker = InputWorker::spawn().unwrap();
        let health = settle(&worker).await;
        assert_ne!(health.status, InputStatus::Starting);
        assert!(matches!(
            health.status,
            InputStatus::Ready | InputStatus::Unavailable | InputStatus::Stopped
        ));
        if health.status == InputStatus::Unavailable {
            assert!(health.detail.is_some());
            assert!(health.is_unavailable());
        }
        if health.status == InputStatus::Ready {
            assert!(health.is_ready());
        }

        // Validation happens before touching the worker/OS, even when the
        // backend is unavailable.
        let invalid = [MacroOp::Text {
            text: "a\0b".to_owned(),
            delay_ms: 0,
        }];
        assert!(matches!(
            worker.execute(&invalid, &CancellationToken::new()).await,
            Err(InputError::InvalidMacro(_))
        ));

        // A valid macro with an already-cancelled token must not reach enigo;
        // validation passes, then the cancellation short-circuit returns.
        let valid = [MacroOp::Text {
            text: "x".to_owned(),
            delay_ms: 0,
        }];
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert_eq!(
            worker.execute(&valid, &cancelled).await,
            Err(InputError::Cancelled)
        );

        worker.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn rejects_empty_macro_and_reports_unavailable_backend() {
        let worker = InputWorker::spawn().unwrap();
        let health = settle(&worker).await;
        assert_ne!(health.status, InputStatus::Starting);
        assert_eq!(
            worker.execute(&[], &CancellationToken::new()).await,
            Err(InputError::InvalidMacro(MacroValidationError::EmptyMacro))
        );
        if health.status == InputStatus::Unavailable {
            // With no Enigo backend the macro never reaches input injection.
            let valid = [MacroOp::Text {
                text: "x".to_owned(),
                delay_ms: 0,
            }];
            let error = worker
                .execute(&valid, &CancellationToken::new())
                .await
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    InputError::PermissionDenied | InputError::Unavailable(_)
                ),
                "unexpected error: {error:?}"
            );
        }
        worker.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn sleep_cancellable_honors_token() {
        let token = CancellationToken::new();
        let cancel = token.clone();
        let handle = tokio::task::spawn_blocking(move || {
            let started = Instant::now();
            let result = sleep_cancellable(500, &token);
            (result, started.elapsed())
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        cancel.cancel();
        let (result, elapsed) = handle.await.unwrap();
        assert_eq!(result, Err(InputError::Cancelled));
        assert!(elapsed < Duration::from_secs(2), "sleep took {elapsed:?}");

        // Without cancellation the delay completes normally.
        assert_eq!(sleep_cancellable(10, &CancellationToken::new()), Ok(()));
    }
}
