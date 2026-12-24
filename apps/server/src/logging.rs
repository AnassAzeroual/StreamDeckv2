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

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{
    EnvFilter, fmt,
    layer::{Context, SubscriberExt as _},
    registry::LookupSpan,
    util::SubscriberInitExt as _,
};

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

/// One log line captured for the native server UI's live viewer.
#[derive(Clone, Debug)]
pub struct UiLogEntry {
    /// Monotonic sequence number (starts at 1).
    pub seq: u64,
    /// Wall-clock timestamp (Unix milliseconds).
    pub timestamp_ms: u64,
    /// Lowercase tracing level (`info`, `warn`, `error`, …).
    pub level: String,
    /// Tracing target/module path.
    pub target: String,
    /// Formatted message plus structured fields.
    pub message: String,
}

/// Bounded in-memory mirror of the tracing log for the GUI.
#[derive(Debug)]
pub struct LogHub {
    state: Mutex<LogState>,
}

#[derive(Debug)]
struct LogState {
    entries: VecDeque<UiLogEntry>,
    next_seq: u64,
    capacity: usize,
}

impl LogHub {
    /// Create a hub retaining at most `capacity` recent entries.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            state: Mutex::new(LogState {
                entries: VecDeque::new(),
                next_seq: 1,
                capacity: capacity.max(1),
            }),
        }
    }

    /// Append one entry, dropping the oldest when the capacity is reached.
    pub fn push(&self, level: &str, target: &str, message: &str) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let seq = state.next_seq;
        state.next_seq = state.next_seq.saturating_add(1);
        let timestamp_ms = u64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        )
        .unwrap_or(u64::MAX);
        state.entries.push_back(UiLogEntry {
            seq,
            timestamp_ms,
            level: level.to_ascii_lowercase(),
            target: target.to_owned(),
            message: message.to_owned(),
        });
        while state.entries.len() > state.capacity {
            state.entries.pop_front();
        }
    }

    /// Entries newer than `after_seq` (use `0` to get all retained entries).
    #[must_use]
    pub fn since(&self, after_seq: u64) -> Vec<UiLogEntry> {
        self.state.lock().map_or_else(
            |_| Vec::new(),
            |state| {
                state
                    .entries
                    .iter()
                    .filter(|entry| entry.seq > after_seq)
                    .cloned()
                    .collect()
            },
        )
    }

    /// Latest sequence number (0 when nothing has been logged).
    #[must_use]
    pub fn latest_seq(&self) -> u64 {
        self.state
            .lock()
            .map_or(0, |state| state.next_seq.saturating_sub(1))
    }

    /// Number of retained entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state.lock().map_or(0, |state| state.entries.len())
    }

    /// Whether the buffer is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug)]
struct UiLogLayer {
    hub: Arc<LogHub>,
}

#[derive(Default)]
struct LogFieldVisitor {
    message: Option<String>,
    fields: Vec<String>,
}

impl tracing::field::Visit for LogFieldVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let text = format!("{value:?}");
        if field.name() == "message" {
            self.message = Some(text.trim_matches('"').to_owned());
        } else {
            self.fields.push(format!("{}={}", field.name(), text));
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(value.to_owned());
        } else {
            self.fields.push(format!("{}={value}", field.name()));
        }
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        self.fields.push(format!("{}={value}", field.name()));
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.fields.push(format!("{}={value}", field.name()));
    }

    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        self.fields.push(format!("{}={value}", field.name()));
    }
}

impl<S> tracing_subscriber::Layer<S> for UiLogLayer
where
    S: tracing::Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_event(&self, event: &tracing::Event<'_>, _context: Context<'_, S>) {
        let mut visitor = LogFieldVisitor::default();
        event.record(&mut visitor);
        let mut message = visitor.message.unwrap_or_default();
        if !visitor.fields.is_empty() {
            if !message.is_empty() {
                message.push(' ');
            }
            message.push_str(&visitor.fields.join(" "));
        }
        self.hub.push(
            event.metadata().level().as_str(),
            event.metadata().target(),
            &message,
        );
    }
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
    init_logging_with(config_level, cli_level, file_path, None)
}

/// Install the global tracing subscriber and optionally mirror log lines into
/// an in-memory [`LogHub`] for the native server UI.
///
/// # Errors
///
/// Returns [`LoggingError`] when a global subscriber is already installed.
pub fn init_logging_with(
    config_level: LogLevel,
    cli_level: Option<LogLevel>,
    file_path: Option<&PathBuf>,
    ui_logs: Option<Arc<LogHub>>,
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

    let ui_layer = ui_logs.map(|hub| UiLogLayer { hub });
    tracing_subscriber::registry()
        .with(filter)
        .with(console_layer)
        .with(file_layer)
        .with(ui_layer)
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

    #[test]
    fn log_hub_is_bounded_and_incremental() {
        let hub = LogHub::new(2);
        hub.push("info", "test", "one");
        hub.push("warn", "test", "two");
        let first = hub.latest_seq();
        assert_eq!(first, 2);
        hub.push("error", "test", "three");
        assert_eq!(hub.len(), 2);
        let after = hub.since(first);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].message, "three");
        assert_eq!(after[0].level, "error");
        assert_eq!(hub.since(0).len(), 2);
    }

    #[test]
    fn ui_layer_captures_message_and_fields() {
        let hub = Arc::new(LogHub::new(16));
        let subscriber = tracing_subscriber::registry().with(UiLogLayer {
            hub: Arc::clone(&hub),
        });
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(answer = 42, client = "phone", "hello");
        });
        let entries = hub.since(0);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, "info");
        assert!(entries[0].message.contains("hello"));
        assert!(entries[0].message.contains("answer=42"));
        assert!(entries[0].message.contains("client=phone"));
    }

    #[test]
    fn ui_layer_keeps_a_structured_engine_failure_message() {
        let hub = Arc::new(LogHub::new(16));
        let subscriber = tracing_subscriber::registry().with(UiLogLayer {
            hub: Arc::clone(&hub),
        });
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(
                duration_ms = 102,
                message = %"macOS Accessibility permission is required",
                "run failed"
            );
        });
        let entries = hub.since(0);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, "warn");
        assert!(
            entries[0]
                .message
                .contains("macOS Accessibility permission is required")
        );
    }
}
