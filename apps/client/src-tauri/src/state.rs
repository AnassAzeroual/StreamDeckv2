//! Shared Tauri application state.

use std::sync::Arc;

use streamdeck_client_core::ClientCore;

/// Managed state holding the UI-agnostic client core.
#[derive(Debug)]
pub struct AppState {
    /// Client core (discovery, supervisor, profiles, pairing store).
    pub core: Arc<ClientCore>,
}

impl AppState {
    /// Wrap a client core for Tauri state management.
    #[must_use]
    pub fn new(core: Arc<ClientCore>) -> Self {
        Self { core }
    }
}
