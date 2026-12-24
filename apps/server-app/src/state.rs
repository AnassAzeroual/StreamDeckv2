//! UI state groups owned by [`crate::app::ServerApp`].

use std::time::{Duration, Instant};

use streamdeck_protocol::ClientId;
use streamdeck_server::{
    access::{DeviceApproval, ExpectedPlatform},
    logging::{LogHub, UiLogEntry},
    pairing::ApprovalPrompt,
};
use uuid::Uuid;

use crate::runtime::PinSnapshot;

const MAX_LOG_ENTRIES: usize = 4000;
const TOAST_LIFETIME: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Overview,
    Clients,
    Access,
    Logs,
    Compatibility,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToastKind {
    Success,
    Error,
    Info,
}

pub(crate) struct Toast {
    pub(crate) text: String,
    pub(crate) kind: ToastKind,
    pub(crate) born: Instant,
}

/// Time-limited toast notifications shown in the bottom-right corner.
#[derive(Default)]
pub(crate) struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    pub(crate) fn push(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.items.push(Toast {
            text: text.into(),
            kind,
            born: Instant::now(),
        });
    }

    pub(crate) fn success(&mut self, text: impl Into<String>) {
        self.push(ToastKind::Success, text);
    }

    pub(crate) fn error(&mut self, text: impl Into<String>) {
        self.push(ToastKind::Error, text);
    }

    pub(crate) fn prune(&mut self) {
        self.items
            .retain(|toast| toast.born.elapsed() < TOAST_LIFETIME);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Toast> {
        self.items.iter()
    }
}

/// Captured live-log view state (ring buffer + search and level filters).
#[allow(clippy::struct_excessive_bools)] // independent toggles mirrored by UI checkboxes
pub(crate) struct LogsState {
    pub(crate) entries: Vec<UiLogEntry>,
    pub(crate) seq: u64,
    pub(crate) query: String,
    pub(crate) show_info: bool,
    pub(crate) show_warn: bool,
    pub(crate) show_error: bool,
    pub(crate) show_debug: bool,
    pub(crate) follow: bool,
}

impl Default for LogsState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            seq: 0,
            query: String::new(),
            show_info: true,
            show_warn: true,
            show_error: true,
            show_debug: false,
            follow: true,
        }
    }
}

impl LogsState {
    /// Pull new log lines from the hub, keeping at most 4,000 in the view.
    pub(crate) fn drain(&mut self, hub: &LogHub) -> Vec<UiLogEntry> {
        let entries = hub.since(self.seq);
        if let Some(last) = entries.last() {
            self.seq = last.seq;
        }
        self.entries.extend(entries.iter().cloned());
        if self.entries.len() > MAX_LOG_ENTRIES {
            let drop = self.entries.len() - MAX_LOG_ENTRIES;
            self.entries.drain(0..drop);
        }
        entries
    }

    /// Clear the captured view without touching the on-disk log file.
    pub(crate) fn clear_view(&mut self, hub: &LogHub) {
        self.entries.clear();
        self.seq = hub.latest_seq();
    }

    pub(crate) fn error_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.level == "error")
            .count()
    }

    /// Lines matching the current search text and level toggles.
    pub(crate) fn filtered(&self) -> Vec<&UiLogEntry> {
        let query = self.query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|entry| {
                let shown = match entry.level.as_str() {
                    "error" => self.show_error,
                    "warn" => self.show_warn,
                    "info" | "notice" => self.show_info,
                    _ => self.show_debug,
                };
                shown
                    && (query.is_empty()
                        || entry.message.to_lowercase().contains(&query)
                        || entry.target.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// Recent server info/warn/error lines for the overview page.
    pub(crate) fn recent_activity(&self, limit: usize) -> Vec<UiLogEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                entry.target.starts_with("streamdeck")
                    && matches!(entry.level.as_str(), "info" | "warn" | "error")
            })
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }
}

pub(crate) struct AddForm {
    pub(crate) label: String,
    pub(crate) platform: ExpectedPlatform,
    pub(crate) approval: DeviceApproval,
    pub(crate) pin: String,
}

impl Default for AddForm {
    fn default() -> Self {
        Self {
            label: String::new(),
            platform: ExpectedPlatform::Any,
            approval: DeviceApproval::AskOnPc,
            pin: String::new(),
        }
    }
}

pub(crate) struct PinForm {
    pub(crate) entry_id: Uuid,
    pub(crate) label: String,
    pub(crate) pin: String,
    pub(crate) expected_platform: ExpectedPlatform,
}

pub(crate) enum Modal {
    None,
    AddDevice,
    ChangePin(PinForm),
}

#[derive(Clone)]
pub(crate) enum ConfirmAction {
    RevokeClient { id: ClientId, name: String },
    DeleteAccess { id: Uuid, label: String },
}

#[derive(Clone)]
pub(crate) struct RevealedPin {
    pub(crate) label: String,
    pub(crate) pin: String,
}

/// Access-page form, modal, confirmation, and revealed-PIN state.
pub(crate) struct AccessUiState {
    pub(crate) new_device: AddForm,
    pub(crate) modal: Modal,
    pub(crate) modal_error: Option<String>,
    pub(crate) confirm: Option<ConfirmAction>,
    pub(crate) revealed_pin: Option<RevealedPin>,
}

impl Default for AccessUiState {
    fn default() -> Self {
        Self {
            new_device: AddForm::default(),
            modal: Modal::None,
            modal_error: None,
            confirm: None,
            revealed_pin: None,
        }
    }
}

/// Pairing prompt, legacy PIN snapshot, and prompt timing state.
#[derive(Default)]
pub(crate) struct PairingUiState {
    pub(crate) pin: PinSnapshot,
    pub(crate) pending_prompt: Option<ApprovalPrompt>,
    pub(crate) prompt_shown_at: Option<Instant>,
}
