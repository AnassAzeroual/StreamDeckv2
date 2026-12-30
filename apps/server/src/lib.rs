//! StreamDeck v2 PC server library.
//!
//! The binary in `src/main.rs` is a thin CLI wrapper; this library exposes the
//! pieces so integration tests can start a real server (QUIC + mDNS + engine)
//! in-process:
//!
//! * [`config`] — `server.toml` schema, defaults, validation, `--check` inputs.
//! * [`data`] — server UUID, TLS identity directory, paired-client hashes,
//!   atomic writes.
//! * [`pairing`] — six-digit PIN lifecycle, console/auto approval, 256-bit
//!   token generation.
//! * [`profiles`] — server-authoritative shared profile set for real-time
//!   multi-client sync (revisioned, persisted, bootstrapped by first client).
//! * [`exec`] — `streamdeck-input` / `streamdeck-script` adapters and per-run
//!   script logs.
//! * [`session`] — per-connection handshake (`Hello`/`Pair`), authenticated RPC
//!   (`Execute`/`Ping`), snapshot/delta/feedback event streaming, session
//!   replacement.
//! * [`runtime`] — startup, mDNS advertisement, accept loop, connection limit,
//!   graceful shutdown, `--check` summary.
//! * [`logging`] — tracing setup (console + optional append-only file).
//!
//! `--check` maps failures to exit code 2 (configuration) and runtime/startup
//! failures to exit code 1; success is 0.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
// Product names ("StreamDeck", "mDNS", "QUIC", ...) are deliberate; errors are
// documented in prose on each entry point. Long functions are not exempted
// crate-wide: genuinely cohesive ones carry a documented per-function allow.
#![allow(clippy::doc_markdown, clippy::missing_errors_doc)]

pub mod access;
pub mod apps;
pub mod config;
pub mod controls;
pub mod data;
pub mod deck;
pub mod exec;
pub mod install;
pub mod logging;
pub mod pairing;
pub mod presence;
pub mod profiles;
pub mod runtime;
pub mod script_console;
pub mod server_identity;
pub mod session;
pub mod sessions;
pub mod system;
pub mod system_actions;

use std::fmt;

/// Whether a failure was a configuration error (exit code 2) or a runtime /
/// startup error (exit code 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// Invalid or unreadable configuration, scripts, or actions.
    Config,
    /// I/O, identity, bind, or other runtime/startup failure.
    Runtime,
}

/// Top-level CLI error carrying the exit-code classification and the full
/// error chain for reporting.
#[derive(Debug)]
pub struct AppError {
    kind: ErrorKind,
    error: anyhow::Error,
}

impl AppError {
    /// Configuration / validation failure (exit code 2).
    pub fn config(error: impl Into<anyhow::Error>) -> Self {
        Self {
            kind: ErrorKind::Config,
            error: error.into(),
        }
    }

    /// Runtime / startup failure (exit code 1).
    pub fn runtime(error: impl Into<anyhow::Error>) -> Self {
        Self {
            kind: ErrorKind::Runtime,
            error: error.into(),
        }
    }

    /// Error classification.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Process exit code: `2` for configuration errors, `1` for runtime errors.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self.kind {
            ErrorKind::Config => 2,
            ErrorKind::Runtime => 1,
        }
    }

    /// Full error chain (`outer: cause: root cause`).
    #[must_use]
    pub fn report(&self) -> String {
        format!("{:#}", self.error)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.report())
    }
}

impl std::error::Error for AppError {}
