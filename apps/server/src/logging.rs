//! Tracing setup: structured console output (stderr) plus an optional append-only
//! server log under `<data-dir>/logs/server.log`.
//!
//! Console logging goes to **stderr** so stdout stays clean for the human-facing
//! startup banner, pairing PIN, and approval prompts. PINs and tokens are never
//! passed to `tracing`; they are printed directly to the console.
//!
//! Filter precedence: `--log-level` > `RUST_LOG` > `[logging] level`.
//!
//! The file layer is a non-blocking appender writing `logs/server.log`; the
//! returned [`LoggingGuard`] must be kept alive until process exit so buffered
//! lines are flushed.

use std::path::PathBuf;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt as _, util::SubscriberInitExt as _};

use crate::config::LogLevel;

/// Error returned when the global tracing subscriber cannot be installed.
#[derive(Debug, thiserror::Error)]
#[error("could not initialize logging: {0}")]
pub struct LoggingError(pub String);

/// Keeps the non-blocking file appender alive; dropping it flushes pending log
/// lines.
#[derive(Debug)]
pub struct LoggingGuard {
    /// Dropping the worker guard flushes buffered lines; the field is held only
    /// for its `Drop` side effect.
    _file_guard: Option<WorkerGuard>,
}

impl LoggingGuard {
    /// Flush and release the file appender (explicit, for graceful shutdown).
    pub fn flush(self) {
        drop(self);
    }
}

/// Install the global tracing subscriber.
///
/// * `config_level` — `[logging] level`.
/// * `cli_level` — `--log-level`, overriding config and `RUST_LOG`.
/// * `file_path` — when `Some`, write an append-only file log there (the parent
///   directory is created).
pub fn init_logging(
    config_level: LogLevel,
    cli_level: Option<LogLevel>,
    file_path: Option<&PathBuf>,
) -> Result<LoggingGuard, LoggingError> {
    let filter = if let Some(level) = cli_level {
        EnvFilter::new(level.as_str())
    } else if std::env::var_os("RUST_LOG").is_some_and(|value| !value.is_empty()) {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(config_level.as_str()))
    } else {
        EnvFilter::new(config_level.as_str())
    };

    let console_layer = fmt::layer()
        .compact()
        .with_target(false)
        .with_writer(std::io::stderr);

    let mut file_guard = None;
    let file_layer = file_path.map(|path| {
        let (directory, file_name) = match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => {
                (parent.to_path_buf(), name.to_string_lossy().into_owned())
            }
            _ => (PathBuf::from("."), "server.log".to_owned()),
        };
        if let Err(error) = std::fs::create_dir_all(&directory) {
            eprintln!(
                "warning: could not create log directory {}: {error}",
                directory.display()
            );
        }
        // Single append-only file (`server.log`) to match the documented data
        // layout; size/date rotation is a future hardening item.
        let appender = tracing_appender::rolling::never(&directory, &file_name);
        let (writer, guard) = tracing_appender::non_blocking(appender);
        file_guard = Some(guard);
        fmt::layer()
            .with_target(true)
            .with_ansi(false)
            .with_writer(writer)
    });

    tracing_subscriber::registry()
        .with(filter)
        .with(console_layer)
        .with(file_layer)
        .try_init()
        .map_err(|error| LoggingError(error.to_string()))?;

    Ok(LoggingGuard {
        _file_guard: file_guard,
    })
}

/// Build the file path for the append-only server log (`<data>/logs/server.log`).
#[must_use]
pub fn server_log_path(data_dir: &std::path::Path) -> PathBuf {
    crate::data::logs_dir(data_dir).join("server.log")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn server_log_path_is_under_data_logs() {
        let path = server_log_path(std::path::Path::new("/tmp/streamdeck-data"));
        assert!(path.ends_with("logs/server.log") || path.ends_with("logs\\server.log"));
    }

    #[test]
    fn log_levels_round_trip() {
        for level in [
            LogLevel::Error,
            LogLevel::Warn,
            LogLevel::Info,
            LogLevel::Debug,
            LogLevel::Trace,
        ] {
            assert_eq!(level.as_str().parse::<LogLevel>().expect("parse"), level);
        }
        assert!("verbose".parse::<LogLevel>().is_err());
    }
}
