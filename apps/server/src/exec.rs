//! Engine executor adapters: `streamdeck-input` for macro steps and
//! `streamdeck-script` for script steps, plus per-run script log capture.
//!
//! The engine only knows the [`MacroExecutor`] / [`ScriptExecutor`] traits. This
//! module is the anti-corruption layer that maps crate-specific errors to safe,
//! bounded [`StepFailure`] summaries. Raw script errors (paths, interpreter
//! candidates), stdout/stderr, and environment values stay in the server logs
//! and per-run log files; the wire only ever sees a short server-authored
//! message such as `script 'fail_demo' exited with code 1` or
//! `script 'obs_replay_save' preflight failed: a required file is missing`.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use async_trait::async_trait;
use streamdeck_engine::{MacroExecutor, RunContext, ScriptExecutor, StepFailure};
use streamdeck_input::{InputError, InputWorker, MacroOp};
use streamdeck_script::{
    ScriptId, ScriptPreflightError, ScriptRun, ScriptRunContext, ScriptRunError, ScriptRunStatus,
    ScriptRunner,
};
use tokio_util::sync::CancellationToken;

/// Maximum characters of script stdout/stderr echoed into the structured log.
const LOG_TAIL_CHARS: usize = 1200;

/// Maps `streamdeck-input::InputWorker` onto the engine's [`MacroExecutor`].
#[derive(Debug)]
pub struct InputMacroExecutor {
    worker: Arc<InputWorker>,
}

impl InputMacroExecutor {
    /// Wrap a running input worker.
    #[must_use]
    pub fn new(worker: Arc<InputWorker>) -> Self {
        Self { worker }
    }
}

#[async_trait]
impl MacroExecutor for InputMacroExecutor {
    async fn execute_macro(
        &self,
        ops: &[MacroOp],
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        match self.worker.execute(ops, cancel).await {
            Ok(()) => Ok(()),
            Err(InputError::Cancelled) => Err(StepFailure::new("run cancelled")),
            Err(error) => Err(StepFailure::new(safe_input_error(&error))),
        }
    }
}

/// Safe, bounded summary for an input failure. Details (OS messages) stay in
/// the logs; the wire message is actionable but never a raw OS error.
fn safe_input_error(error: &InputError) -> String {
    match error {
        InputError::PermissionDenied => {
            "input permission denied (on macOS, grant Accessibility permission and restart)"
                .to_owned()
        }
        InputError::Unavailable(_) => "input backend is unavailable on this PC".to_owned(),
        InputError::InvalidMacro(_) => "macro step is invalid".to_owned(),
        InputError::InvalidInput(_) | InputError::Simulate(_) => {
            "input injection failed".to_owned()
        }
        InputError::Cancelled => "run cancelled".to_owned(),
        InputError::WorkerStopped | InputError::RequestDropped => "input worker stopped".to_owned(),
        InputError::WorkerStart(_) => "input worker could not start".to_owned(),
    }
}

/// Fallback macro executor used when the input worker thread could not be
/// started at all. Every macro step fails fast with a bounded message instead
/// of taking down the server; script-only actions still work.
#[derive(Debug, Default)]
pub struct UnavailableMacroExecutor {
    message: String,
}

impl UnavailableMacroExecutor {
    /// Create a failing executor with a safe, bounded message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

#[async_trait]
impl MacroExecutor for UnavailableMacroExecutor {
    async fn execute_macro(
        &self,
        _ops: &[MacroOp],
        _cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        Err(StepFailure::new(self.message.clone()))
    }
}

/// Server-managed inline scripts materialized from custom actions.
///
/// App-authored scripts are stored as source in the shared deck state; the
/// deck compiler writes them to a managed directory and builds this runner.
/// Users never create or manage these files externally.
#[derive(Debug)]
pub struct ManagedScripts {
    runner: Arc<ScriptRunner>,
    ids: HashSet<ScriptId>,
    /// Action titles for managed sh/bash scripts that open a visible console.
    shell_titles: HashMap<ScriptId, String>,
}

impl ManagedScripts {
    /// Build a managed runner from validated script definitions and their IDs.
    #[must_use]
    pub fn new(
        runner: Arc<ScriptRunner>,
        ids: HashSet<ScriptId>,
        shell_titles: HashMap<ScriptId, String>,
    ) -> Self {
        Self {
            runner,
            ids,
            shell_titles,
        }
    }

    /// Whether `id` belongs to the managed inline scripts.
    #[must_use]
    pub fn contains(&self, id: &ScriptId) -> bool {
        self.ids.contains(id)
    }

    /// Action title when this managed script should show a console window.
    #[must_use]
    pub fn shell_title(&self, id: &ScriptId) -> Option<&str> {
        self.shell_titles.get(id).map(String::as_str)
    }
}

/// Shared, swappable managed-script runtime.
pub type ManagedScriptsHandle = Arc<RwLock<Arc<ManagedScripts>>>;

/// Maps `streamdeck-script::ScriptRunner` onto the engine's [`ScriptExecutor`]
/// and writes optional per-run capture logs.
///
/// Resolves script IDs against the managed inline-script runner first (when
/// installed by the deck runtime), then the config-defined runner.
#[derive(Debug)]
pub struct ScriptStepExecutor {
    config_runner: Arc<ScriptRunner>,
    managed: Option<ManagedScriptsHandle>,
    script_log_dir: Option<PathBuf>,
    /// Directory for the optional visible bash/sh console viewer (Windows).
    console_dir: Option<PathBuf>,
}

impl ScriptStepExecutor {
    /// Wrap the config-defined validated script runner. When `script_log_dir`
    /// is `Some`, each run writes `<dir>/<run-id>.log` with metadata plus
    /// captured stdout/stderr.
    #[must_use]
    pub fn new(runner: Arc<ScriptRunner>, script_log_dir: Option<PathBuf>) -> Self {
        Self {
            config_runner: runner,
            managed: None,
            script_log_dir,
            console_dir: None,
        }
    }

    /// Enable the visible bash/sh console viewer on Windows. Managed inline
    /// sh/bash scripts open a console window showing wait status and output.
    #[must_use]
    pub fn with_console_dir(mut self, dir: PathBuf) -> Self {
        self.console_dir = Some(dir);
        self
    }

    /// Add the swappable runner for app-authored inline scripts.
    #[must_use]
    pub fn with_managed(mut self, managed: ManagedScriptsHandle) -> Self {
        self.managed = Some(managed);
        self
    }

    fn managed_shell_title(&self, script: &ScriptId) -> Option<String> {
        let handle = self.managed.as_ref()?;
        let managed = handle
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        managed.shell_title(script).map(str::to_owned)
    }

    fn resolve_runner(&self, script: &ScriptId) -> Arc<ScriptRunner> {
        if let Some(handle) = &self.managed {
            let managed = handle
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if managed.contains(script) {
                return Arc::clone(&managed.runner);
            }
        }
        Arc::clone(&self.config_runner)
    }
}

#[async_trait]
impl ScriptExecutor for ScriptStepExecutor {
    async fn execute_script(
        &self,
        script: &ScriptId,
        context: &RunContext,
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        let runner = self.resolve_runner(script);
        let run_context = ScriptRunContext::new(
            context.run_id.to_string(),
            context.action_id.to_string(),
            context.request_id.to_string(),
        );
        let shell_title = self.managed_shell_title(script);
        let console = match (&self.console_dir, &shell_title) {
            (Some(dir), Some(title)) => {
                crate::script_console::open_console(dir, &context.run_id.to_string(), title)
            }
            _ => None,
        };
        let script_label = script.to_string();
        let result = runner.run(script, &run_context, cancel).await;
        match result {
            Ok(run) => {
                log_script_run(context, script, &run);
                if let Some(dir) = &self.script_log_dir
                    && let Err(error) = write_script_log(dir, context, script, &run)
                {
                    tracing::warn!(
                        run_id = %context.run_id,
                        script = %script,
                        error = %error,
                        "could not write per-run script log"
                    );
                }
                if let Some(console) = &console {
                    let title = shell_title.as_deref().unwrap_or("bash script");
                    console.finish(&crate::script_console::transcript(
                        title,
                        &script_label,
                        Some(&run),
                        None,
                    ));
                }
                if run.success() {
                    Ok(())
                } else if run.cancelled || run.status == ScriptRunStatus::Cancelled {
                    Err(StepFailure::new("run cancelled"))
                } else {
                    let summary = run.failure_summary().unwrap_or_else(|| "failed".to_owned());
                    Err(StepFailure::new(format!("script '{script}' {summary}")))
                }
            }
            Err(error) => {
                tracing::warn!(
                    run_id = %context.run_id,
                    action_id = %context.action_id,
                    request_id = %context.request_id,
                    script = %script,
                    error = %error,
                    "script step failed before execution"
                );
                let safe = safe_script_error(script, &error);
                if let Some(console) = &console {
                    let title = shell_title.as_deref().unwrap_or("bash script");
                    console.finish(&crate::script_console::transcript(
                        title,
                        &script_label,
                        None,
                        Some(&safe),
                    ));
                }
                Err(StepFailure::new(safe))
            }
        }
    }
}

/// Map a script-crate error to a bounded, path-free message for the wire.
fn safe_script_error(script: &ScriptId, error: &ScriptRunError) -> String {
    match error {
        ScriptRunError::UnknownScript { .. } => {
            format!("script '{script}' is not configured on this PC")
        }
        ScriptRunError::Preflight(preflight) => {
            let detail = match preflight {
                ScriptPreflightError::RootUnavailable { .. } => "the script root is unavailable",
                ScriptPreflightError::PathEscape { .. } => {
                    "the script file is outside the configured script root"
                }
                ScriptPreflightError::MissingFile { .. }
                | ScriptPreflightError::NotAFile { .. }
                | ScriptPreflightError::PathUnavailable { .. } => "the script file is unavailable",
                ScriptPreflightError::InterpreterUnavailable { runner, .. } => {
                    return format!(
                        "script '{script}' preflight failed: interpreter '{runner}' is unavailable"
                    );
                }
                ScriptPreflightError::PowerShellRequiresPs1 { .. } => {
                    "PowerShell scripts require a .ps1 path"
                }
                ScriptPreflightError::CheckFailed { kind, .. } => match *kind {
                    "file_exists" => "preflight failed: a required file is missing",
                    "env_set" => "preflight failed: a required environment variable is not set",
                    "command_available" => "preflight failed: a required command is unavailable",
                    "platform" => "preflight failed: this platform is not allowed",
                    "hostname" => "preflight failed: this hostname is not allowed",
                    _ => "preflight failed",
                },
            };
            format!("script '{script}' {detail}")
        }
        ScriptRunError::InvalidContext { .. } => {
            format!("script '{script}' failed: invalid run context")
        }
        ScriptRunError::Spawn { .. } => format!("script '{script}' could not be started"),
        ScriptRunError::Io { .. } | ScriptRunError::Join { .. } => {
            format!("script '{script}' failed while running")
        }
    }
}

fn log_script_run(context: &RunContext, script: &ScriptId, run: &ScriptRun) {
    tracing::info!(
        run_id = %context.run_id,
        action_id = %context.action_id,
        request_id = %context.request_id,
        script = %script,
        status = ?run.status,
        exit_code = ?run.exit_code,
        duration_ms = run.duration_ms,
        stdout_bytes = run.stdout.len(),
        stderr_bytes = run.stderr.len(),
        stdout_truncated = run.stdout_truncated,
        stderr_truncated = run.stderr_truncated,
        "script finished"
    );
    // Bounded tails only, and only at info/debug level; full output is in the
    // per-run log file. Logged output is server-side and never sent to clients.
    let stdout_tail = tail_chars(&run.stdout_lossy(), LOG_TAIL_CHARS);
    if !stdout_tail.is_empty() {
        tracing::info!(
            run_id = %context.run_id,
            script = %script,
            "script stdout tail: {}",
            stdout_tail.replace('\n', "\\n")
        );
    }
    let stderr_tail = tail_chars(&run.stderr_lossy(), LOG_TAIL_CHARS);
    if !stderr_tail.is_empty() {
        tracing::warn!(
            run_id = %context.run_id,
            script = %script,
            "script stderr tail: {}",
            stderr_tail.replace('\n', "\\n")
        );
    }
}

fn tail_chars(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_owned();
    }
    value.chars().skip(count - max_chars).collect()
}

/// Write one per-run script log (`<data>/logs/scripts/<run-id>.log`).
///
/// Contents: run/action/request/client IDs, script ID, status, exit code,
/// duration, truncation flags, and captured stdout/stderr (already bounded by
/// `runner.max_output_bytes` per stream).
fn write_script_log(
    directory: &Path,
    context: &RunContext,
    script: &ScriptId,
    run: &ScriptRun,
) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join(format!("{}.log", context.run_id));
    let mut file = fs::File::create(&path)?;
    writeln!(file, "streamdeck v2 script run log")?;
    writeln!(file, "run_id: {}", context.run_id)?;
    writeln!(file, "action_id: {}", context.action_id)?;
    writeln!(file, "request_id: {}", context.request_id)?;
    writeln!(file, "client_id: {}", context.client_id)?;
    writeln!(file, "script: {script}")?;
    writeln!(file, "status: {:?}", run.status)?;
    writeln!(file, "exit_code: {:?}", run.exit_code)?;
    writeln!(file, "duration_ms: {}", run.duration_ms)?;
    writeln!(file, "timed_out: {}", run.timed_out)?;
    writeln!(file, "cancelled: {}", run.cancelled)?;
    writeln!(
        file,
        "stdout_truncated: {} (bytes: {})",
        run.stdout_truncated,
        run.stdout.len()
    )?;
    writeln!(
        file,
        "stderr_truncated: {} (bytes: {})",
        run.stderr_truncated,
        run.stderr.len()
    )?;
    writeln!(file, "--- stdout ---")?;
    file.write_all(run.stdout_lossy().as_bytes())?;
    if !run.stdout.ends_with(b"\n") {
        writeln!(file)?;
    }
    writeln!(file, "--- stderr ---")?;
    file.write_all(run.stderr_lossy().as_bytes())?;
    if !run.stderr.ends_with(b"\n") {
        writeln!(file)?;
    }
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use streamdeck_protocol::{ActionId, ClientId, RequestId, RunId};

    fn script_id(value: &str) -> ScriptId {
        ScriptId::new(value).expect("valid script id")
    }

    fn context() -> RunContext {
        RunContext {
            run_id: RunId::new(),
            action_id: ActionId::new("demo.fail").expect("action id"),
            request_id: RequestId::new(),
            client_id: ClientId::new(),
        }
    }

    #[test]
    fn safe_script_errors_never_include_paths_or_raw_messages() {
        let script = script_id("obs_replay_save");
        let cases: Vec<(ScriptRunError, &str)> = vec![
            (
                ScriptRunError::Preflight(ScriptPreflightError::MissingFile {
                    path: "C:\\secret\\scripts\\obs.py".to_owned(),
                }),
                "script file is unavailable",
            ),
            (
                ScriptRunError::Preflight(ScriptPreflightError::PathEscape {
                    path: "/etc/passwd".to_owned(),
                }),
                "outside the configured script root",
            ),
            (
                ScriptRunError::Preflight(ScriptPreflightError::CheckFailed {
                    index: 1,
                    kind: "file_exists",
                    message: "file \"../secret/path\" cannot be resolved: nope".to_owned(),
                }),
                "a required file is missing",
            ),
            (
                ScriptRunError::Preflight(ScriptPreflightError::CheckFailed {
                    index: 1,
                    kind: "env_set",
                    message: "environment variable SUPER_SECRET is not set".to_owned(),
                }),
                "a required environment variable is not set",
            ),
            (
                ScriptRunError::Preflight(ScriptPreflightError::InterpreterUnavailable {
                    runner: streamdeck_script::ScriptRunnerKind::Sh,
                    tried: "sh".to_owned(),
                }),
                "interpreter 'sh' is unavailable",
            ),
            (
                ScriptRunError::Spawn {
                    message: "CreateProcess failed for C:\\secret\\python.exe".to_owned(),
                },
                "could not be started",
            ),
            (
                ScriptRunError::Io {
                    message: "pipe error at C:\\secret".to_owned(),
                },
                "failed while running",
            ),
        ];
        for (error, expected) in cases {
            let message = safe_script_error(&script, &error);
            assert!(
                message.contains(expected),
                "expected {expected:?} in {message:?}"
            );
            assert!(!message.contains("secret"), "leaked detail: {message}");
            assert!(!message.contains("SUPER_SECRET"), "leaked env: {message}");
            assert!(message.chars().count() <= 240);
        }
    }

    #[test]
    fn safe_input_errors_are_bounded_and_actionable() {
        assert!(safe_input_error(&InputError::PermissionDenied).contains("Accessibility"));
        for error in [
            InputError::Unavailable("X11 display :99 missing".to_owned()),
            InputError::InvalidInput("bad keycode".to_owned()),
            InputError::Simulate("SendInput failed".to_owned()),
            InputError::WorkerStart("thread spawn failed".to_owned()),
            InputError::WorkerStopped,
            InputError::RequestDropped,
        ] {
            let message = safe_input_error(&error);
            assert!(!message.is_empty());
            assert!(!message.contains("X11"));
            assert!(!message.contains("SendInput"));
        }
    }

    #[test]
    fn tail_chars_keeps_the_end_of_output() {
        assert_eq!(tail_chars("hello", 10), "hello");
        assert_eq!(tail_chars("hello world", 5), "world");
        assert_eq!(tail_chars("héllo wörld", 5), "wörld");
    }

    #[test]
    fn per_run_log_contains_metadata_and_captured_output() {
        let dir = std::env::temp_dir().join(format!(
            "streamdeck-server-exec-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let ctx = context();
        let run = ScriptRun {
            status: ScriptRunStatus::Exited,
            exit_code: Some(1),
            duration_ms: 42,
            stdout: b"failed on purpose\n".to_vec(),
            stderr: b"diagnostic\n".to_vec(),
            stdout_truncated: false,
            stderr_truncated: false,
            timed_out: false,
            cancelled: false,
        };
        write_script_log(&dir, &ctx, &script_id("fail_demo"), &run).expect("write log");
        let path = dir.join(format!("{}.log", ctx.run_id));
        let text = fs::read_to_string(&path).expect("read log");
        assert!(text.contains("run_id: "));
        assert!(text.contains("action_id: demo.fail"));
        assert!(text.contains("script: fail_demo"));
        assert!(text.contains("exit_code: Some(1)"));
        assert!(text.contains("failed on purpose"));
        assert!(text.contains("diagnostic"));
        let _ = fs::remove_dir_all(&dir);
    }
}
