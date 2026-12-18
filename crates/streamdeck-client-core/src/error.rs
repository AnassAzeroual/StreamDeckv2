//! Client-core error taxonomy. Messages are user-presentable (bounded) and the
//! Tauri shell maps them to typed IPC errors; secrets never appear here.

use streamdeck_discovery::DiscoveryError;
use streamdeck_transport::TransportError;
use thiserror::Error;

use crate::{profiles::ProfileStoreError, storage::StoreError};

/// Errors returned by client-core operations.
#[derive(Debug, Error)]
pub enum CoreError {
    /// App-private storage failure.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Profile store failure.
    #[error(transparent)]
    Profile(#[from] ProfileStoreError),
    /// QUIC/TLS transport failure.
    #[error("transport error: {0}")]
    Transport(String),
    /// mDNS discovery failure.
    #[error("discovery error: {0}")]
    Discovery(String),
    /// No server is connected.
    #[error("no server is connected")]
    NotConnected,
    /// The action is not in the connected server's catalog.
    #[error("action is not available on the connected PC")]
    UnknownAction,
    /// The action exists but is disabled on the server.
    #[error("action is disabled on the connected PC")]
    ActionDisabled,
    /// The action already has an in-flight execution from this client.
    #[error("action is already running")]
    ActionBusy,
    /// A pairing PIN was submitted when pairing is not active.
    #[error("pairing is not active")]
    PairingNotActive,
    /// The submitted PIN was not six digits.
    #[error("invalid pairing PIN: {0}")]
    InvalidPin(String),
    /// A requested entity (profile, server, ...) does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// A requested server cannot be connected for a policy/trust reason.
    #[error("{0}")]
    Rejected(String),
    /// Invalid caller input.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// Unexpected internal failure.
    #[error("internal error: {0}")]
    Internal(String),
}

impl From<TransportError> for CoreError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error.to_string())
    }
}

impl From<DiscoveryError> for CoreError {
    fn from(error: DiscoveryError) -> Self {
        Self::Discovery(error.to_string())
    }
}
