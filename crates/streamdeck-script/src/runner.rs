//! Validated script definitions, preflight checks, and process-tree-safe
//! execution.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt,
    path::{Component, Path, PathBuf},
    process::{ExitStatus, Stdio},
    sync::Arc,
    time::Duration,
};

#[cfg(unix)]
use process_wrap::tokio::ProcessGroup;
use process_wrap::tokio::{CommandWrap, KillOnDrop};
#[cfg(windows)]
use process_wrap::tokio::{CreationFlags, JobObject};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    sync::Semaphore,
    task::JoinHandle,
    time::{Instant, timeout, timeout_at},
};
use tokio_util::sync::CancellationToken;
#[cfg(windows)]
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::config::{
    ENV_ACTION_ID, ENV_REQUEST_ID, ENV_RUN_ID, MAX_CONTEXT_VALUE_BYTES, PreflightCheck,
    RunnerConfig, ScriptDef, ScriptRunContext, ScriptRunnerKind,
};
use crate::error::{ScriptConfigError, ScriptPreflightError, ScriptRunError};
use crate::id::ScriptId;
use crate::preflight::{
    ScriptPreflightOutcome, ScriptPreflightReport, evaluate_user_check, resolve_interpreter,
};

/// Grace period for reaping the process tree after a timeout/cancel kill.
const KILL_GRACE: Duration = Duration::from_secs(5);
/// Grace period for output readers to finish after the child exits/is killed.
const DRAIN_GRACE: Duration = Duration::from_secs(2);
/// Maximum length of an environment variable name accepted from config.
const MAX_ENV_NAME_LEN: usize = 128;

/// Task handle for one bounded output reader.
type OutputReaderTask = JoinHandle<std::io::Result<(Vec<u8>, bool)>>;

/// Outcome of racing the child wait against timeout and cancellation.
enum WaitOutcome {
    Exited(std::io::Result<ExitStatus>),
    TimedOut,
    Cancelled,
}

/// Terminal or cancellation status of a script run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptRunStatus {
    /// The script process exited on its own (use `exit_code`/`success`).
    Exited,
    /// The timeout elapsed; the whole process tree was killed.
    TimedOut,
    /// The run was cancelled (while waiting for a permit, before spawn, or by
    /// killing the process tree).
    Cancelled,
}

/// Result of a script that was spawned (including timeouts and cancellation).
///
/// Preflight and spawn failures are returned as [`ScriptRunError`] instead.
/// `stdout`/`stderr` hold at most `runner.max_output_bytes` bytes per stream;
/// bytes past the cap are drained and discarded, and the corresponding
/// `*_truncated` flag is set. Check [`ScriptRun::success`] rather than
/// `exit_code == Some(0)` alone, because a timeout kill on Windows can report
/// a synthetic exit code.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRun {
    /// Why the run ended.
    pub status: ScriptRunStatus,
    /// OS exit code when the process exited normally; `None` if killed by a
    /// signal or if the status could not be collected within the grace period.
    pub exit_code: Option<i32>,
    /// Wall-clock duration from just before spawn until the tree was reaped.
    pub duration_ms: u64,
    /// Captured stdout bytes (bounded, may be truncated).
    pub stdout: Vec<u8>,
    /// Captured stderr bytes (bounded, may be truncated).
    pub stderr: Vec<u8>,
    /// True when stdout exceeded `max_output_bytes` and was truncated.
    pub stdout_truncated: bool,
    /// True when stderr exceeded `max_output_bytes` and was truncated.
    pub stderr_truncated: bool,
    /// Convenience copy of `status == TimedOut`.
    pub timed_out: bool,
    /// Convenience copy of `status == Cancelled`.
    pub cancelled: bool,
}

impl ScriptRun {
    fn cancelled() -> Self {
        Self {
            status: ScriptRunStatus::Cancelled,
            exit_code: None,
            duration_ms: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            stdout_truncated: false,
            stderr_truncated: false,
            timed_out: false,
            cancelled: true,
        }
    }

    /// True only for a normal exit with code 0.
    #[must_use]
    pub fn success(&self) -> bool {
        self.status == ScriptRunStatus::Exited && self.exit_code == Some(0)
    }

    /// Bounded, server-authored failure summary for `ExecutionOutcome::Failed`.
    ///
    /// Returns `None` for success and for cancellation (the engine maps
    /// `Cancelled` separately). Never includes stdout/stderr content.
    #[must_use]
    pub fn failure_summary(&self) -> Option<String> {
        match self.status {
            ScriptRunStatus::Exited => match self.exit_code {
                Some(0) => None,
                Some(code) => Some(format!("exited with code {code}")),
                None => Some("terminated by a signal".to_owned()),
            },
            ScriptRunStatus::TimedOut => Some(format!("timed out after {} ms", self.duration_ms)),
            ScriptRunStatus::Cancelled => None,
        }
    }

    /// Lossy UTF-8 view of captured stdout for logging.
    #[must_use]
    pub fn stdout_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.stdout)
    }

    /// Lossy UTF-8 view of captured stderr for logging.
    #[must_use]
    pub fn stderr_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.stderr)
    }
}

/// Validated script configuration and the runtime that executes it.
///
/// Construction validates every [`ScriptDef`] and resolves the script root;
/// missing files, missing interpreters, and user preflight checks are evaluated
/// at run time (and can be inspected without running via
/// [`ScriptRunner::preflight`] / [`ScriptRunner::preflight_all`] for
/// `--check`).
///
/// Runs are bounded by a global semaphore (`max_parallel_scripts`). Each run is
/// spawned in its own process group (Unix) or Job Object (Windows) with
/// `CREATE_NO_WINDOW`, inherits the server environment plus configured `env`
/// overrides, and receives `STREAMDECK_RUN_ID`, `STREAMDECK_ACTION_ID`, and
/// `STREAMDECK_REQUEST_ID` from [`ScriptRunContext`] (these three override any
/// same-named configured `env` entries).
pub struct ScriptRunner {
    config: RunnerConfig,
    config_dir: PathBuf,
    root: PathBuf,
    scripts: BTreeMap<ScriptId, ScriptDef>,
    semaphore: Arc<Semaphore>,
}

impl fmt::Debug for ScriptRunner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScriptRunner")
            .field("script_root", &self.root)
            .field("config_dir", &self.config_dir)
            .field("script_ids", &self.scripts.keys().collect::<Vec<_>>())
            .field("max_output_bytes", &self.config.max_output_bytes)
            .field("default_timeout_ms", &self.config.default_timeout_ms)
            .field("max_timeout_ms", &self.config.max_timeout_ms)
            .field("max_parallel_scripts", &self.config.max_parallel_scripts)
            .finish_non_exhaustive()
    }
}

impl ScriptRunner {
    /// Validate configuration and scripts, resolve the script root, and build
    /// a runner.
    ///
    /// `config_dir` is the directory containing the server configuration file;
    /// relative `runner.script_root` paths and relative `file_exists` preflight
    /// paths resolve against it. Both `config_dir` and the script root are
    /// canonicalized; the script root must exist and be a directory.
    ///
    /// # Errors
    ///
    /// Returns [`ScriptConfigError`] for an invalid runner configuration,
    /// unresolvable config directory/root, duplicate script IDs, absolute or
    /// traversal script paths, timeout bounds, invalid environment/argument
    /// values, invalid preflight checks, invalid interpreter overrides, or
    /// (on Windows) PowerShell scripts whose path is not `.ps1`.
    pub fn new(
        config: RunnerConfig,
        config_dir: impl AsRef<Path>,
        scripts: Vec<ScriptDef>,
    ) -> Result<Self, ScriptConfigError> {
        validate_runner_config(&config)?;

        let config_dir_input = config_dir.as_ref();
        let config_dir = config_dir_input.canonicalize().map_err(|error| {
            ScriptConfigError::InvalidConfigDir {
                path: config_dir_input.display().to_string(),
                message: error.to_string(),
            }
        })?;
        let config_dir_meta = std::fs::metadata(&config_dir).map_err(|error| {
            ScriptConfigError::InvalidConfigDir {
                path: config_dir.display().to_string(),
                message: error.to_string(),
            }
        })?;
        if !config_dir_meta.is_dir() {
            return Err(ScriptConfigError::InvalidConfigDir {
                path: config_dir.display().to_string(),
                message: "config directory is not a directory".to_owned(),
            });
        }

        let root_input = if config.script_root.is_absolute() {
            config.script_root.clone()
        } else {
            config_dir.join(&config.script_root)
        };
        let root =
            root_input
                .canonicalize()
                .map_err(|error| ScriptConfigError::InvalidScriptRoot {
                    path: root_input.display().to_string(),
                    message: error.to_string(),
                })?;
        let root_meta =
            std::fs::metadata(&root).map_err(|error| ScriptConfigError::InvalidScriptRoot {
                path: root.display().to_string(),
                message: error.to_string(),
            })?;
        if !root_meta.is_dir() {
            return Err(ScriptConfigError::InvalidScriptRoot {
                path: root.display().to_string(),
                message: "script root is not a directory".to_owned(),
            });
        }

        let mut validated = BTreeMap::new();
        for def in scripts {
            validate_script_def(&config, &def)?;
            if validated.contains_key(&def.id) {
                return Err(ScriptConfigError::DuplicateScriptId(def.id));
            }
            validated.insert(def.id.clone(), def);
        }

        let semaphore = Arc::new(Semaphore::new(config.max_parallel_scripts));
        Ok(Self {
            config,
            config_dir,
            root,
            scripts: validated,
            semaphore,
        })
    }

    /// Runner configuration as supplied (after defaults).
    #[must_use]
    pub fn config(&self) -> &RunnerConfig {
        &self.config
    }

    /// Canonical script root.
    #[must_use]
    pub fn script_root(&self) -> &Path {
        &self.root
    }

    /// Canonical configuration directory used for `file_exists` checks.
    #[must_use]
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// Configured script IDs in deterministic (sorted) order.
    pub fn script_ids(&self) -> impl Iterator<Item = &ScriptId> + '_ {
        self.scripts.keys()
    }

    /// Look up one configured script definition.
    #[must_use]
    pub fn script(&self, id: &ScriptId) -> Option<&ScriptDef> {
        self.scripts.get(id)
    }

    /// Run preflight checks for one script without spawning anything.
    ///
    /// Evaluates implicit checks (root containment, canonical file existence,
    /// PowerShell extension on Windows, interpreter resolution) followed by the
    /// script's user preflight checks in declared order. Suitable for
    /// `--check`/startup warnings.
    ///
    /// # Errors
    ///
    /// Returns [`ScriptRunError::UnknownScript`] for an unknown ID, or
    /// [`ScriptRunError::Preflight`] with the first failing check.
    pub fn preflight(&self, id: &ScriptId) -> Result<ScriptPreflightReport, ScriptRunError> {
        let def = self
            .scripts
            .get(id)
            .ok_or_else(|| ScriptRunError::UnknownScript { id: id.to_string() })?;
        self.prepare(def)
    }

    /// Run preflight checks for every configured script (for `--check`).
    ///
    /// Scripts are visited in sorted ID order; each entry carries either the
    /// report or the first failure. No script is executed.
    #[must_use]
    pub fn preflight_all(&self) -> Vec<ScriptPreflightOutcome> {
        self.scripts
            .keys()
            .map(|id| ScriptPreflightOutcome {
                script_id: id.clone(),
                result: self.preflight(id),
            })
            .collect()
    }

    fn prepare(&self, def: &ScriptDef) -> Result<ScriptPreflightReport, ScriptRunError> {
        if !self.root.is_dir() {
            return Err(ScriptRunError::Preflight(
                ScriptPreflightError::RootUnavailable {
                    message: "script root is no longer available".to_owned(),
                },
            ));
        }

        let candidate = self.root.join(&def.path);
        let resolved_path = match candidate.canonicalize() {
            Ok(path) => path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(ScriptRunError::Preflight(
                    ScriptPreflightError::MissingFile {
                        path: def.path.clone(),
                    },
                ));
            }
            Err(error) => {
                return Err(ScriptRunError::Preflight(
                    ScriptPreflightError::PathUnavailable {
                        path: candidate.display().to_string(),
                        message: error.to_string(),
                    },
                ));
            }
        };
        if !resolved_path.starts_with(&self.root) {
            return Err(ScriptRunError::Preflight(
                ScriptPreflightError::PathEscape {
                    path: resolved_path.display().to_string(),
                },
            ));
        }
        let metadata = std::fs::metadata(&resolved_path).map_err(|error| {
            ScriptRunError::Preflight(ScriptPreflightError::PathUnavailable {
                path: resolved_path.display().to_string(),
                message: error.to_string(),
            })
        })?;
        if !metadata.is_file() {
            return Err(ScriptRunError::Preflight(ScriptPreflightError::NotAFile {
                path: resolved_path.display().to_string(),
            }));
        }
        if cfg!(windows) && def.runner.is_powershell() && !has_ps1_extension(&resolved_path) {
            return Err(ScriptRunError::Preflight(
                ScriptPreflightError::PowerShellRequiresPs1 {
                    path: resolved_path.display().to_string(),
                },
            ));
        }

        let interpreter = resolve_interpreter(def.runner, &self.config.interpreters)?;

        for (index, check) in def.preflight.iter().enumerate() {
            evaluate_user_check(check, &self.config_dir, def).map_err(|message| {
                ScriptRunError::Preflight(ScriptPreflightError::CheckFailed {
                    index: index + 1,
                    kind: check.kind(),
                    message,
                })
            })?;
        }

        let timeout_ms = def.timeout_ms.unwrap_or(self.config.default_timeout_ms);

        Ok(ScriptPreflightReport {
            script_id: def.id.clone(),
            resolved_path,
            interpreter,
            timeout_ms,
            checks_evaluated: def.preflight.len(),
        })
    }

    /// Preflight and run one script.
    ///
    /// Order of operations: look up the script; validate [`ScriptRunContext`];
    /// return a cancelled [`ScriptRun`] if the token is already cancelled;
    /// acquire a global semaphore permit (cancellable); run implicit + user
    /// preflight immediately before spawn; spawn the interpreter in a process
    /// group / Job Object; drain stdout/stderr concurrently; wait for exit,
    /// timeout, or cancellation; kill the tree and reap with a bounded grace
    /// period; return captured bytes.
    ///
    /// Cancellation before spawn returns `Ok(ScriptRun { status: Cancelled })`.
    /// Cancellation while a permit is awaited is also a cancelled run.
    ///
    /// # Errors
    ///
    /// - [`ScriptRunError::UnknownScript`] for an unknown ID.
    /// - [`ScriptRunError::InvalidContext`] if a context value contains NUL or
    ///   exceeds [`MAX_CONTEXT_VALUE_BYTES`].
    /// - [`ScriptRunError::Preflight`] if implicit or user preflight fails
    ///   (nothing is spawned).
    /// - [`ScriptRunError::Spawn`] if the interpreter cannot be started.
    /// - [`ScriptRunError::Io`] / [`ScriptRunError::Join`] for wait/capture
    ///   failures.
    #[allow(clippy::too_many_lines)]
    pub async fn run(
        &self,
        id: &ScriptId,
        context: &ScriptRunContext,
        cancel: &CancellationToken,
    ) -> Result<ScriptRun, ScriptRunError> {
        let Some(def) = self.scripts.get(id) else {
            return Err(ScriptRunError::UnknownScript { id: id.to_string() });
        };
        validate_context(context)?;

        if cancel.is_cancelled() {
            return Ok(ScriptRun::cancelled());
        }

        let permit = tokio::select! {
            biased;
            () = cancel.cancelled() => return Ok(ScriptRun::cancelled()),
            result = Arc::clone(&self.semaphore).acquire_owned() => match result {
                Ok(permit) => permit,
                Err(_) => {
                    return Err(ScriptRunError::Io {
                        message: "script semaphore is closed".to_owned(),
                    });
                }
            },
        };
        if cancel.is_cancelled() {
            drop(permit);
            return Ok(ScriptRun::cancelled());
        }

        // Implicit + user preflight happens immediately before spawn.
        let prepared = self.prepare(def)?;
        if cancel.is_cancelled() {
            drop(permit);
            return Ok(ScriptRun::cancelled());
        }

        let started = Instant::now();
        let cmd = self.build_command(def, &prepared, context);
        let mut wrap = CommandWrap::from(cmd);
        #[cfg(unix)]
        {
            wrap.wrap(ProcessGroup::leader());
        }
        #[cfg(windows)]
        {
            wrap.wrap(JobObject);
            wrap.wrap(CreationFlags(CREATE_NO_WINDOW.0));
        }
        wrap.wrap(KillOnDrop);

        tracing::debug!(script_id = %def.id, runner = %def.runner, "spawning script");
        let mut child = wrap.spawn().map_err(|error| ScriptRunError::Spawn {
            message: error.to_string(),
        })?;
        let out_task = child
            .stdout()
            .take()
            .map(|stream| tokio::spawn(drain_capped(stream, self.config.max_output_bytes)));
        let err_task = child
            .stderr()
            .take()
            .map(|stream| tokio::spawn(drain_capped(stream, self.config.max_output_bytes)));

        let deadline = Instant::now() + Duration::from_millis(prepared.timeout_ms);
        let wait = tokio::select! {
            biased;
            () = cancel.cancelled() => WaitOutcome::Cancelled,
            result = timeout_at(deadline, child.wait()) => match result {
                Ok(result) => WaitOutcome::Exited(result),
                Err(_) => WaitOutcome::TimedOut,
            },
        };

        let (status, exit_status, wait_error) = match wait {
            WaitOutcome::Exited(Ok(status)) => (ScriptRunStatus::Exited, Some(status), None),
            WaitOutcome::Exited(Err(error)) => {
                let _ = child.start_kill();
                let exit_status = timeout(KILL_GRACE, child.wait())
                    .await
                    .ok()
                    .and_then(std::result::Result::ok);
                (
                    ScriptRunStatus::Exited,
                    exit_status,
                    Some(format!("waiting for script failed: {error}")),
                )
            }
            WaitOutcome::TimedOut => {
                let _ = child.start_kill();
                let exit_status = timeout(KILL_GRACE, child.wait())
                    .await
                    .ok()
                    .and_then(std::result::Result::ok);
                (ScriptRunStatus::TimedOut, exit_status, None)
            }
            WaitOutcome::Cancelled => {
                let _ = child.start_kill();
                let exit_status = timeout(KILL_GRACE, child.wait())
                    .await
                    .ok()
                    .and_then(std::result::Result::ok);
                (ScriptRunStatus::Cancelled, exit_status, None)
            }
        };

        let (stdout, stdout_truncated) = finish_reader(out_task).await?;
        let (stderr, stderr_truncated) = finish_reader(err_task).await?;
        if let Some(message) = wait_error {
            return Err(ScriptRunError::Io { message });
        }

        let exit_code = exit_status.and_then(|status| status.code());
        let timed_out = status == ScriptRunStatus::TimedOut;
        let cancelled = status == ScriptRunStatus::Cancelled;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        drop(permit);

        Ok(ScriptRun {
            status,
            exit_code,
            duration_ms,
            stdout,
            stderr,
            stdout_truncated,
            stderr_truncated,
            timed_out,
            cancelled,
        })
    }

    fn build_command(
        &self,
        def: &ScriptDef,
        prepared: &ScriptPreflightReport,
        context: &ScriptRunContext,
    ) -> Command {
        let mut cmd = Command::new(&prepared.interpreter.program);
        cmd.args(&prepared.interpreter.args);
        cmd.arg(script_argument_path(&prepared.resolved_path, def.runner));
        cmd.args(&def.args);
        let cwd = prepared
            .resolved_path
            .parent()
            .unwrap_or(self.root.as_path());
        cmd.current_dir(cwd);
        cmd.envs(&def.env);
        cmd.env(ENV_RUN_ID, &context.run_id);
        cmd.env(ENV_ACTION_ID, &context.action_id);
        cmd.env(ENV_REQUEST_ID, &context.request_id);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }
}

/// Path argument handed to the interpreter.
///
/// On Windows, Git Bash cannot open `\\?\` verbatim paths and treats backslashes
/// as escapes, so shell scripts get a forward-slash path with the verbatim
/// prefix stripped (`C:/...` or `//server/share/...`). Other interpreters keep
/// the native path.
fn script_argument_path(path: &Path, kind: ScriptRunnerKind) -> std::ffi::OsString {
    #[cfg(windows)]
    if matches!(kind, ScriptRunnerKind::Sh | ScriptRunnerKind::Bash) {
        let raw = path.to_string_lossy();
        let stripped = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!("//{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_owned()
        } else {
            raw.into_owned()
        };
        return std::ffi::OsString::from(stripped.replace('\\', "/"));
    }
    let _ = kind;
    path.as_os_str().to_os_string()
}

fn validate_runner_config(config: &RunnerConfig) -> Result<(), ScriptConfigError> {
    if config.script_root.as_os_str().is_empty() {
        return Err(ScriptConfigError::InvalidRunnerConfig(
            "script_root must not be empty".to_owned(),
        ));
    }
    if config.max_output_bytes == 0 {
        return Err(ScriptConfigError::InvalidRunnerConfig(
            "max_output_bytes must be greater than zero".to_owned(),
        ));
    }
    if config.max_parallel_scripts == 0 {
        return Err(ScriptConfigError::InvalidRunnerConfig(
            "max_parallel_scripts must be greater than zero".to_owned(),
        ));
    }
    if config.default_timeout_ms == 0 {
        return Err(ScriptConfigError::InvalidRunnerConfig(
            "default_timeout_ms must be greater than zero".to_owned(),
        ));
    }
    if config.max_timeout_ms == 0 {
        return Err(ScriptConfigError::InvalidRunnerConfig(
            "max_timeout_ms must be greater than zero".to_owned(),
        ));
    }
    if config.default_timeout_ms > config.max_timeout_ms {
        return Err(ScriptConfigError::InvalidRunnerConfig(format!(
            "default_timeout_ms ({}) must not exceed max_timeout_ms ({})",
            config.default_timeout_ms, config.max_timeout_ms
        )));
    }
    for (kind, override_spec) in &config.interpreters {
        validate_program_spec(&override_spec.program).map_err(|message| {
            ScriptConfigError::InvalidInterpreterOverride {
                runner: *kind,
                message,
            }
        })?;
        for (index, arg) in override_spec.args.iter().enumerate() {
            if arg.contains('\0') {
                return Err(ScriptConfigError::InvalidInterpreterOverride {
                    runner: *kind,
                    message: format!("argument {index} contains a NUL byte"),
                });
            }
        }
    }
    Ok(())
}

fn validate_script_def(config: &RunnerConfig, def: &ScriptDef) -> Result<(), ScriptConfigError> {
    validate_script_path(&def.path).map_err(|message| ScriptConfigError::InvalidScriptPath {
        script_id: def.id.clone(),
        path: def.path.clone(),
        message,
    })?;

    if let Some(display_name) = &def.display_name
        && (display_name.contains('\0') || display_name.chars().any(char::is_control))
    {
        return Err(ScriptConfigError::InvalidScript {
            script_id: def.id.clone(),
            message: "display_name contains a NUL or control character".to_owned(),
        });
    }

    if cfg!(windows) && def.runner.is_powershell() && !has_ps1_extension(Path::new(&def.path)) {
        return Err(ScriptConfigError::PowerShellRequiresPs1 {
            script_id: def.id.clone(),
            path: def.path.clone(),
        });
    }

    for (index, arg) in def.args.iter().enumerate() {
        if arg.contains('\0') {
            return Err(ScriptConfigError::InvalidArg {
                script_id: def.id.clone(),
                index,
            });
        }
    }

    for (name, value) in &def.env {
        if !is_valid_env_name(name) {
            return Err(ScriptConfigError::InvalidEnvName {
                script_id: def.id.clone(),
                name: name.clone(),
            });
        }
        if value.contains('\0') {
            return Err(ScriptConfigError::InvalidEnvValue {
                script_id: def.id.clone(),
                name: name.clone(),
            });
        }
    }

    let effective_timeout = def.timeout_ms.unwrap_or(config.default_timeout_ms);
    if effective_timeout == 0 || effective_timeout > config.max_timeout_ms {
        return Err(ScriptConfigError::InvalidTimeout {
            script_id: def.id.clone(),
            timeout_ms: effective_timeout,
            max_timeout_ms: config.max_timeout_ms,
        });
    }

    for (index, check) in def.preflight.iter().enumerate() {
        validate_preflight_check(check).map_err(|message| ScriptConfigError::InvalidPreflight {
            script_id: def.id.clone(),
            index: index + 1,
            message,
        })?;
    }
    Ok(())
}

fn validate_script_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("path must not be empty".to_owned());
    }
    if path.contains('\0') {
        return Err("path contains a NUL byte".to_owned());
    }
    let parsed = Path::new(path);
    if parsed.is_absolute() {
        return Err("path must be relative to script_root".to_owned());
    }
    let mut has_normal = false;
    for component in parsed.components() {
        match component {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir => return Err("path must not contain '..'".to_owned()),
            Component::RootDir | Component::Prefix(_) => {
                return Err("path must be relative to script_root".to_owned());
            }
        }
    }
    if !has_normal {
        return Err("path must name a file under script_root".to_owned());
    }
    Ok(())
}

fn validate_program_spec(program: &str) -> Result<(), String> {
    if program.trim().is_empty() {
        return Err("program must not be empty".to_owned());
    }
    if program.contains('\0') {
        return Err("program contains a NUL byte".to_owned());
    }
    let path = Path::new(program);
    if program.contains(['/', '\\']) && !path.is_absolute() {
        return Err("program must be a PATH name or an absolute path".to_owned());
    }
    Ok(())
}

fn is_valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    name.len() <= MAX_ENV_NAME_LEN && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn validate_preflight_check(check: &PreflightCheck) -> Result<(), String> {
    match check {
        PreflightCheck::FileExists { path } => {
            if path.is_empty() {
                Err("file_exists path must not be empty".to_owned())
            } else if path.contains('\0') {
                Err("file_exists path contains a NUL byte".to_owned())
            } else {
                Ok(())
            }
        }
        PreflightCheck::EnvSet { name } => {
            if is_valid_env_name(name) {
                Ok(())
            } else {
                Err(format!("invalid env_set name {name:?}"))
            }
        }
        PreflightCheck::CommandAvailable { command } => validate_program_spec(command)
            .map_err(|message| format!("command_available: {message}")),
        PreflightCheck::Platform { one_of } => {
            if one_of.is_empty() {
                Err("platform.one_of must not be empty".to_owned())
            } else {
                Ok(())
            }
        }
        PreflightCheck::Hostname { one_of } => {
            if one_of.is_empty() {
                return Err("hostname.one_of must not be empty".to_owned());
            }
            if one_of.iter().any(|name| {
                name.trim().is_empty() || name.contains('\0') || name.chars().any(char::is_control)
            }) {
                return Err(
                    "hostname.one_of entries must be non-empty without control characters"
                        .to_owned(),
                );
            }
            Ok(())
        }
    }
}

fn has_ps1_extension(path: &Path) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ps1"))
}

fn validate_context(context: &ScriptRunContext) -> Result<(), ScriptRunError> {
    for (name, value) in [
        (ENV_RUN_ID, &context.run_id),
        (ENV_ACTION_ID, &context.action_id),
        (ENV_REQUEST_ID, &context.request_id),
    ] {
        if value.contains('\0') {
            return Err(ScriptRunError::InvalidContext {
                message: format!("{name} contains a NUL byte"),
            });
        }
        if value.len() > MAX_CONTEXT_VALUE_BYTES {
            return Err(ScriptRunError::InvalidContext {
                message: format!(
                    "{name} is {} bytes; the maximum is {MAX_CONTEXT_VALUE_BYTES}",
                    value.len()
                ),
            });
        }
    }
    Ok(())
}

async fn drain_capped<R: AsyncRead + Unpin>(
    mut reader: R,
    cap: usize,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut truncated = false;
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        if out.len() < cap {
            let take = (cap - out.len()).min(n);
            out.extend_from_slice(&buf[..take]);
            truncated |= take < n;
        } else {
            truncated = true;
        }
    }
    Ok((out, truncated))
}

async fn finish_reader(
    mut task: Option<OutputReaderTask>,
) -> Result<(Vec<u8>, bool), ScriptRunError> {
    let Some(handle) = task.as_mut() else {
        return Ok((Vec::new(), false));
    };
    match timeout(DRAIN_GRACE, &mut *handle).await {
        Ok(Ok(Ok(value))) => Ok(value),
        Ok(Ok(Err(error))) => Err(ScriptRunError::Io {
            message: format!("failed to read script output: {error}"),
        }),
        Ok(Err(error)) => Err(ScriptRunError::Join {
            message: format!("output reader task failed: {error}"),
        }),
        Err(_) => {
            // A descendant escaped the process tree and kept the pipe open;
            // drop the reader instead of hanging forever.
            handle.abort();
            Ok((Vec::new(), true))
        }
    }
}
