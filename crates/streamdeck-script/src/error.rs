//! Error types for configuration validation, preflight checks, and execution.

use thiserror::Error;

use crate::config::ScriptRunnerKind;
use crate::id::ScriptId;

/// Structural configuration error returned by [`crate::ScriptRunner::new`].
///
/// These are server config errors (unknown/duplicate script IDs, bad path
/// shapes, timeout bounds, environment names, PowerShell extension rules, or
/// invalid interpreter overrides). They are detected at construction and can
/// be surfaced by `--check` before any socket is opened.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptConfigError {
    /// A runner-level setting is invalid (for example `max_parallel_scripts =
    /// 0` or `default_timeout_ms > max_timeout_ms`).
    #[error("invalid runner configuration: {0}")]
    InvalidRunnerConfig(String),
    /// The config directory passed to `ScriptRunner::new` cannot be resolved.
    #[error("invalid configuration directory {path}: {message}")]
    InvalidConfigDir {
        /// Directory path as supplied or resolved.
        path: String,
        /// Underlying error message.
        message: String,
    },
    /// `runner.script_root` cannot be resolved or is not a directory.
    #[error("invalid script root {path}: {message}")]
    InvalidScriptRoot {
        /// Root path as supplied or resolved.
        path: String,
        /// Underlying error message.
        message: String,
    },
    /// Two script definitions share an ID.
    #[error("duplicate script id: {0}")]
    DuplicateScriptId(ScriptId),
    /// A script path is absolute, empty, or contains traversal components.
    #[error("script {script_id}: invalid path {path:?}: {message}")]
    InvalidScriptPath {
        /// Owning script ID.
        script_id: ScriptId,
        /// Configured path.
        path: String,
        /// Reason it was rejected.
        message: String,
    },
    /// A script timeout is zero or exceeds `runner.max_timeout_ms`.
    #[error("script {script_id}: invalid timeout {timeout_ms} ms (must be 1..={max_timeout_ms})")]
    InvalidTimeout {
        /// Owning script ID.
        script_id: ScriptId,
        /// Configured timeout.
        timeout_ms: u64,
        /// Maximum permitted timeout.
        max_timeout_ms: u64,
    },
    /// An environment variable name fails validation.
    #[error("script {script_id}: invalid environment variable name {name:?}")]
    InvalidEnvName {
        /// Owning script ID.
        script_id: ScriptId,
        /// Rejected name.
        name: String,
    },
    /// An environment variable value contains a NUL byte.
    #[error("script {script_id}: environment variable {name} contains a NUL byte")]
    InvalidEnvValue {
        /// Owning script ID.
        script_id: ScriptId,
        /// Variable name.
        name: String,
    },
    /// A configured argument contains a NUL byte.
    #[error("script {script_id}: argument {index} contains a NUL byte")]
    InvalidArg {
        /// Owning script ID.
        script_id: ScriptId,
        /// Zero-based argument index.
        index: usize,
    },
    /// A user preflight check is malformed.
    #[error("script {script_id}: invalid preflight check #{index}: {message}")]
    InvalidPreflight {
        /// Owning script ID.
        script_id: ScriptId,
        /// One-based position in the `preflight` list.
        index: usize,
        /// Reason it was rejected.
        message: String,
    },
    /// A PowerShell script on Windows does not use a `.ps1` path.
    #[error("script {script_id}: PowerShell scripts on Windows must use a .ps1 path: {path}")]
    PowerShellRequiresPs1 {
        /// Owning script ID.
        script_id: ScriptId,
        /// Configured path.
        path: String,
    },
    /// An interpreter override is malformed.
    #[error("interpreter override for {runner} is invalid: {message}")]
    InvalidInterpreterOverride {
        /// Runner kind whose override is invalid.
        runner: ScriptRunnerKind,
        /// Reason it was rejected.
        message: String,
    },
    /// A script field other than path/timeout/env/args is invalid.
    #[error("script {script_id}: {message}")]
    InvalidScript {
        /// Owning script ID.
        script_id: ScriptId,
        /// Reason the definition was rejected.
        message: String,
    },
}

/// Runtime preflight failure (implicit checks plus user-declared checks).
///
/// Preflight is evaluated immediately before spawn by `run`, and without
/// spawning by [`crate::ScriptRunner::preflight`] / `preflight_all` for
/// `--check`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptPreflightError {
    /// The script root could not be re-read at preflight time.
    #[error("script root is unavailable: {message}")]
    RootUnavailable {
        /// Underlying error message.
        message: String,
    },
    /// The canonical script target is not under the canonical script root.
    #[error("script path is not confined to the script root: {path}")]
    PathEscape {
        /// Canonical target path.
        path: String,
    },
    /// The configured script file does not exist.
    #[error("script file is missing: {path}")]
    MissingFile {
        /// Configured relative path.
        path: String,
    },
    /// The canonical script target exists but is not a regular file.
    #[error("script path is not a regular file: {path}")]
    NotAFile {
        /// Canonical target path.
        path: String,
    },
    /// The path could not be canonicalized or inspected.
    #[error("script path cannot be resolved: {path}: {message}")]
    PathUnavailable {
        /// Path that failed.
        path: String,
        /// Underlying error message.
        message: String,
    },
    /// Neither the configured/default interpreters nor any fallback resolved.
    #[error("interpreter for {runner} is unavailable; tried: {tried}")]
    InterpreterUnavailable {
        /// Runner kind being resolved.
        runner: ScriptRunnerKind,
        /// Human-readable list of candidates attempted.
        tried: String,
    },
    /// A PowerShell script on Windows does not resolve to a `.ps1` path.
    #[error("PowerShell scripts on Windows must use a .ps1 path: {path}")]
    PowerShellRequiresPs1 {
        /// Canonical or configured path.
        path: String,
    },
    /// A user-declared preflight check failed.
    #[error("preflight check #{index} ({kind}) failed: {message}")]
    CheckFailed {
        /// One-based position in the `preflight` list.
        index: usize,
        /// Check kind (`file_exists`, `env_set`, `command_available`,
        /// `platform`, or `hostname`).
        kind: &'static str,
        /// Bounded, server-authored reason.
        message: String,
    },
}

impl ScriptPreflightError {
    /// Short kind label for logs and outcome summaries.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::RootUnavailable { .. } => "script_root",
            Self::PathEscape { .. } => "root_containment",
            Self::MissingFile { .. } | Self::NotAFile { .. } => "file_exists",
            Self::PathUnavailable { .. } => "path",
            Self::InterpreterUnavailable { .. } => "interpreter",
            Self::PowerShellRequiresPs1 { .. } => "powershell_extension",
            Self::CheckFailed { kind, .. } => kind,
        }
    }
}

/// Error returned by [`crate::ScriptRunner::run`] before a script could run.
///
/// Non-zero exits and timeouts are not errors: they are returned as a
/// [`crate::ScriptRun`] with `status = exited` / `timed_out`. Cancellation is
/// also a [`crate::ScriptRunStatus::Cancelled`] run. This error covers unknown
/// script IDs, preflight rejection, spawn failure, and I/O/task failures.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptRunError {
    /// The requested script ID is not configured.
    #[error("unknown script id: {id}")]
    UnknownScript {
        /// Requested ID.
        id: String,
    },
    /// Implicit or user preflight failed; nothing was spawned.
    #[error(transparent)]
    Preflight(#[from] ScriptPreflightError),
    /// The run context contains a NUL byte or an overlong value.
    #[error("invalid run context: {message}")]
    InvalidContext {
        /// Reason the context was rejected.
        message: String,
    },
    /// The interpreter process could not be spawned.
    #[error("failed to spawn script process: {message}")]
    Spawn {
        /// Underlying OS error message.
        message: String,
    },
    /// Waiting for or capturing the child failed.
    #[error("script execution I/O failed: {message}")]
    Io {
        /// Underlying error message.
        message: String,
    },
    /// A Tokio task involved in output capture failed or panicked.
    #[error("script task failed: {message}")]
    Join {
        /// Underlying error message.
        message: String,
    },
}

impl ScriptRunError {
    /// True when the error is a preflight rejection.
    #[must_use]
    pub const fn is_preflight(&self) -> bool {
        matches!(self, Self::Preflight(_))
    }

    /// True when the error is a spawn failure.
    #[must_use]
    pub const fn is_spawn(&self) -> bool {
        matches!(self, Self::Spawn { .. })
    }
}
