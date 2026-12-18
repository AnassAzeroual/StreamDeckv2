//! Script configuration schema (deserialized from server TOML).

use std::{collections::BTreeMap, fmt, path::PathBuf, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default relative script root (`runner.script_root`).
pub const DEFAULT_SCRIPT_ROOT: &str = "scripts";
/// Default per-stream output cap (`runner.max_output_bytes`).
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 8192;
/// Default script timeout (`runner.default_timeout_ms`).
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// Default maximum script timeout (`runner.max_timeout_ms`).
pub const MAX_TIMEOUT_MS: u64 = 120_000;
/// Default global concurrent script limit (`runner.max_parallel_scripts`).
pub const DEFAULT_MAX_PARALLEL_SCRIPTS: usize = 4;
/// Maximum length attempted for `STREAMDECK_*` correlation context values.
pub const MAX_CONTEXT_VALUE_BYTES: usize = 256;

/// The interpreter family used to run a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptRunnerKind {
    /// Python via `py -3` / `python` / `python3` (Windows) or `python3` /
    /// `python` (Unix).
    Python,
    /// POSIX `sh`.
    Sh,
    /// `bash`.
    Bash,
    /// PowerShell 7 (`pwsh`), available on Windows, macOS, and Linux.
    Pwsh,
    /// Windows PowerShell (`powershell.exe`) on Windows; `pwsh` fallback on
    /// non-Windows hosts where Windows PowerShell does not exist.
    Powershell,
}

impl ScriptRunnerKind {
    /// Canonical lowercase name used in configuration and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::Sh => "sh",
            Self::Bash => "bash",
            Self::Pwsh => "pwsh",
            Self::Powershell => "powershell",
        }
    }

    /// True for `pwsh` and `powershell` (which use `-File` argv rules and the
    /// Windows `.ps1` restriction).
    #[must_use]
    pub const fn is_powershell(self) -> bool {
        matches!(self, Self::Pwsh | Self::Powershell)
    }
}

impl fmt::Display for ScriptRunnerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unknown [`ScriptRunnerKind`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown script runner {0:?} (expected python, sh, bash, pwsh, or powershell)")]
pub struct ScriptRunnerKindError(pub String);

impl FromStr for ScriptRunnerKind {
    type Err = ScriptRunnerKindError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "python" => Ok(Self::Python),
            "sh" => Ok(Self::Sh),
            "bash" => Ok(Self::Bash),
            "pwsh" => Ok(Self::Pwsh),
            "powershell" => Ok(Self::Powershell),
            other => Err(ScriptRunnerKindError(other.to_owned())),
        }
    }
}

/// Operating-system family used by `platform` preflight checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// Windows.
    Windows,
    /// Linux (other Unix-like hosts are also reported as Linux for preflight).
    Linux,
    /// macOS.
    #[serde(rename = "macos")]
    MacOs,
}

impl Platform {
    /// The current host platform.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// Canonical lowercase name used in configuration.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::MacOs => "macos",
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A user-declared preflight check for a script.
///
/// Deserialized with a `kind` tag matching `docs/configuration.md`:
/// `{ kind = "file_exists", path = "..." }`, `{ kind = "env_set", name = "..." }`,
/// `{ kind = "command_available", command = "..." }`,
/// `{ kind = "platform", one_of = ["windows", ...] }`, and
/// `{ kind = "hostname", one_of = ["DESKTOP-ABC"] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PreflightCheck {
    /// A file must exist as a regular file. Relative paths resolve against the
    /// configuration file directory; absolute paths are taken as-is.
    FileExists {
        /// Relative-to-config-dir or absolute path.
        path: String,
    },
    /// An environment variable must be set and non-empty (in the process
    /// environment or in the script's configured `env` overrides).
    EnvSet {
        /// Environment variable name.
        name: String,
    },
    /// A command must resolve on `PATH` (via `which_global`) or be an existing
    /// executable path.
    CommandAvailable {
        /// Command name or absolute executable path.
        command: String,
    },
    /// The current host platform must be one of `one_of`.
    Platform {
        /// Accepted platforms (non-empty).
        one_of: Vec<Platform>,
    },
    /// The current hostname must match one of `one_of` (case-insensitive).
    Hostname {
        /// Accepted hostnames (non-empty strings).
        one_of: Vec<String>,
    },
}

impl PreflightCheck {
    /// Short kind label used in diagnostics and errors.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::FileExists { .. } => "file_exists",
            Self::EnvSet { .. } => "env_set",
            Self::CommandAvailable { .. } => "command_available",
            Self::Platform { .. } => "platform",
            Self::Hostname { .. } => "hostname",
        }
    }
}

/// One configured external script.
///
/// Unknown fields are rejected (`deny_unknown_fields`); `timeout_ms`, `args`,
/// `env`, and `preflight` default when omitted. `env` values are redacted from
/// `Debug` output.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptDef {
    /// Unique validated script ID.
    pub id: crate::id::ScriptId,
    /// Optional display/diagnostic name; never sent to clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Interpreter family.
    pub runner: ScriptRunnerKind,
    /// Path relative to `runner.script_root`; absolute paths and `..` are
    /// rejected at construction.
    pub path: String,
    /// Fixed argv passed after the script path.
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional timeout; defaults to `runner.default_timeout_ms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Environment overrides layered over the inherited process environment.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Ordered user preflight checks evaluated immediately before spawn.
    #[serde(default)]
    pub preflight: Vec<PreflightCheck>,
}

impl fmt::Debug for ScriptDef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScriptDef")
            .field("id", &self.id)
            .field("display_name", &self.display_name)
            .field("runner", &self.runner)
            .field("path", &self.path)
            .field("args_count", &self.args.len())
            .field("timeout_ms", &self.timeout_ms)
            .field("env_keys", &self.env.keys().collect::<Vec<_>>())
            .field("preflight", &self.preflight)
            .finish()
    }
}

/// Runner-level configuration (`[runner]` in the server TOML).
///
/// Defaults match `docs/configuration.md`: root `scripts`, 8192 bytes per
/// stream, 30 s default timeout, 120 s maximum, 4 parallel scripts, and no
/// interpreter overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RunnerConfig {
    /// Script root, relative to the configuration file directory unless
    /// absolute.
    pub script_root: PathBuf,
    /// Per-stream capture cap for stdout and stderr separately.
    pub max_output_bytes: usize,
    /// Timeout used when a script has no explicit `timeout_ms`.
    pub default_timeout_ms: u64,
    /// Upper bound for any script timeout (and for `default_timeout_ms`).
    pub max_timeout_ms: u64,
    /// Global semaphore limit for concurrent script runs.
    pub max_parallel_scripts: usize,
    /// Optional interpreter overrides keyed by runner kind.
    pub interpreters: BTreeMap<ScriptRunnerKind, InterpreterOverride>,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        Self {
            script_root: PathBuf::from(DEFAULT_SCRIPT_ROOT),
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            default_timeout_ms: DEFAULT_TIMEOUT_MS,
            max_timeout_ms: MAX_TIMEOUT_MS,
            max_parallel_scripts: DEFAULT_MAX_PARALLEL_SCRIPTS,
            interpreters: BTreeMap::new(),
        }
    }
}

/// Explicit interpreter program and fixed arguments for a runner kind.
///
/// When present, an override replaces the OS default candidate chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterpreterOverride {
    /// Executable name resolved on `PATH`, or an absolute executable path.
    pub program: String,
    /// Fixed arguments inserted before the runner's own flags.
    #[serde(default)]
    pub args: Vec<String>,
}

/// Correlation values exposed to scripts as environment variables.
///
/// Values are validated at run time (no NUL, at most
/// [`MAX_CONTEXT_VALUE_BYTES`] bytes) and override any same-named configured
/// `env` entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScriptRunContext {
    /// Injected as `STREAMDECK_RUN_ID`.
    pub run_id: String,
    /// Injected as `STREAMDECK_ACTION_ID`.
    pub action_id: String,
    /// Injected as `STREAMDECK_REQUEST_ID`.
    pub request_id: String,
}

impl ScriptRunContext {
    /// Build a context from run, action, and request identifiers.
    #[must_use]
    pub fn new(
        run_id: impl Into<String>,
        action_id: impl Into<String>,
        request_id: impl Into<String>,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            action_id: action_id.into(),
            request_id: request_id.into(),
        }
    }
}

/// Environment variable carrying the run identifier.
pub const ENV_RUN_ID: &str = "STREAMDECK_RUN_ID";
/// Environment variable carrying the action identifier.
pub const ENV_ACTION_ID: &str = "STREAMDECK_ACTION_ID";
/// Environment variable carrying the request/idempotency identifier.
pub const ENV_REQUEST_ID: &str = "STREAMDECK_REQUEST_ID";
