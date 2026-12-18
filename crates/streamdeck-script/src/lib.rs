//! Validated external script definitions, preflight checks, and process-tree-safe
//! execution.
//!
//! Scripts are configured exclusively on the server. The runner resolves
//! interpreter paths, checks configured preconditions immediately before
//! launch, captures bounded stdout/stderr, enforces timeouts, and kills the
//! entire process tree on timeout or cancellation.
//!
//! # Configuration schema
//!
//! [`RunnerConfig`] maps to the `[runner]` TOML table and [`ScriptDef`] maps to
//! each `[[scripts]]` entry. Unknown fields are rejected at every level.
//! `timeout_ms`, `args`, `env`, and `preflight` are optional; `display_name` is
//! optional and diagnostic only.
//!
//! ```no_run
//! use streamdeck_script::{
//!     Platform, PreflightCheck, RunnerConfig, ScriptDef, ScriptId, ScriptRunner,
//!     ScriptRunContext, ScriptRunnerKind,
//! };
//!
//! let config = RunnerConfig::default(); // script_root = "scripts", 30 s default timeout
//! let scripts = vec![ScriptDef {
//!     id: ScriptId::new("obs_scene")?,
//!     display_name: Some("Switch OBS scene".to_owned()),
//!     runner: ScriptRunnerKind::Python,
//!     path: "obs/switch_scene.py".to_owned(),
//!     args: vec!["--scene".to_owned(), "Gaming".to_owned()],
//!     timeout_ms: Some(15_000),
//!     env: Default::default(),
//!     preflight: vec![
//!         PreflightCheck::FileExists { path: "scripts/obs/switch_scene.py".to_owned() },
//!         PreflightCheck::Platform { one_of: vec![Platform::Windows] },
//!     ],
//! }];
//! let runner = ScriptRunner::new(config, "config", scripts)?;
//! let context = ScriptRunContext::new("run-id", "action.id", "request-id");
//! # let _ = (runner, context);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Preflight and execution
//!
//! `ScriptRunner::new` performs structural validation (duplicate IDs, lexical
//! root containment, timeout bounds, environment names/values, preflight
//! shape, interpreter overrides, and the Windows `.ps1` rule for PowerShell)
//! and returns [`ScriptConfigError`]. It does **not** require script files or
//! interpreters to exist yet: those are runtime preconditions.
//!
//! [`ScriptRunner::preflight`] and [`ScriptRunner::preflight_all`] evaluate
//! implicit checks (script root containment and canonicalization, regular
//! file, interpreter availability, PowerShell extension) plus user-declared
//! checks without spawning anything, for `--check`. [`ScriptRunner::run`]
//! repeats preflight immediately before spawn:
//!
//! - Script path: configured relative to `runner.script_root`; absolute paths
//!   and `..` are rejected structurally. At preflight the canonical target must
//!   stay under the canonical root and be a regular file (symlink escapes are
//!   rejected). The root should be writable only by trusted users.
//! - Interpreter: explicit `[runner.interpreters.<kind>]` override, otherwise
//!   the OS default chain: `python` Windows `py -3`, `python`, `python3` /
//!   Unix `python3`, `python`; `sh` → `sh`; `bash` → `bash`; `pwsh` → `pwsh`;
//!   `powershell` Windows `powershell.exe` then `pwsh`, non-Windows `pwsh`.
//!   Resolution uses `which_global` (never the script directory).
//! - User checks run in declared order after the implicit checks. `file_exists`
//!   paths resolve relative to the configuration directory (or are absolute),
//!   not the script root; `env_set` checks the effective environment
//!   (configured `env` overrides take precedence over the process environment);
//!   `command_available` uses the same resolver as interpreters; `platform`
//!   and `hostname` (case-insensitive) match the current host.
//!
//! # Execution and outcome mapping
//!
//! [`ScriptRunner::run`] spawns the interpreter with stdin null, piped
//! stdout/stderr, and the script's parent directory as cwd. The inherited
//! environment is kept, configured `env` entries are layered on top, and
//! `STREAMDECK_RUN_ID`, `STREAMDECK_ACTION_ID`, and `STREAMDECK_REQUEST_ID`
//! from [`ScriptRunContext`] override any same-named entries.
//!
//! No shell is involved: script path and arguments are passed as argv. On
//! Windows the child runs in a Job Object with `CREATE_NO_WINDOW`; on Unix in
//! its own process group; `KillOnDrop` covers early returns. Timeout and
//! cancellation call `start_kill()` on the whole tree and wait up to 5 s for
//! reaping. `wait()` completes only when the whole tree has exited, so scripts
//! that start long-lived daemons keep the run alive until timeout; run
//! daemons outside this runner. Escaping descendants (`setsid`/breakaway) are
//! an OS-level limitation.
//!
//! Outcomes:
//! - Normal exit with code 0 → `Ok(ScriptRun { status: Exited, exit_code: Some(0) })`;
//!   [`ScriptRun::success`] is true and [`ScriptRun::failure_summary`] is `None`.
//! - Non-zero exit / signal → `Ok(ScriptRun)`; `failure_summary()` gives a
//!   bounded, output-free message (`exited with code N`, `terminated by a
//!   signal`). Timeout → `status: TimedOut`, `timed_out: true`, and a summary
//!   (`timed out after N ms`).
//! - Cancellation before or during execution → `Ok(ScriptRun)` with
//!   `status: Cancelled`, `cancelled: true`; the engine maps this to its
//!   cancelled outcome. A run waiting for a semaphore permit is cancellable.
//! - Preflight rejection, unknown script ID, invalid context, spawn failure,
//!   and I/O/task failure → `Err(ScriptRunError)`; nothing is spawned after a
//!   preflight error.
//!
//! Captured `stdout`/`stderr` are raw bytes up to `runner.max_output_bytes`
//! each; output past the cap is drained and discarded and the corresponding
//! `*_truncated` flag is set. Output is never included in errors or summaries.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod config;
mod error;
mod id;
mod preflight;
mod runner;

pub use config::{
    DEFAULT_MAX_OUTPUT_BYTES, DEFAULT_MAX_PARALLEL_SCRIPTS, DEFAULT_SCRIPT_ROOT,
    DEFAULT_TIMEOUT_MS, ENV_ACTION_ID, ENV_REQUEST_ID, ENV_RUN_ID, InterpreterOverride,
    MAX_CONTEXT_VALUE_BYTES, MAX_TIMEOUT_MS, Platform, PreflightCheck, RunnerConfig, ScriptDef,
    ScriptRunContext, ScriptRunnerKind, ScriptRunnerKindError,
};
pub use error::{ScriptConfigError, ScriptPreflightError, ScriptRunError};
pub use id::{MAX_SCRIPT_ID_LEN, ScriptId, ScriptIdError};
pub use preflight::{
    ResolvedInterpreter, ScriptPreflightOutcome, ScriptPreflightReport, current_hostname,
    find_git_bash,
};
pub use runner::{ScriptRun, ScriptRunStatus, ScriptRunner};
