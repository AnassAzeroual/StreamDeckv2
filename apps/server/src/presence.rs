//! Live connected-client presence for the server GUI.
//!
//! [`PresenceRegistry`] is updated by authenticated sessions and read by the
//! UI. It is intentionally in-memory only: a restart clears the list and every
//! client reconnects with its token. Disconnecting from the UI cancels the
//! session's token; the caller is responsible for revoking the paired token if
//! the device should not immediately reconnect.

use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use streamdeck_protocol::{ClientId, PROTOCOL_VERSION, SessionId, TimestampMs};
use tokio_util::sync::CancellationToken;

fn now_ms() -> TimestampMs {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    TimestampMs::from_unix_ms(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
}

/// One authenticated client connected to this server.
#[derive(Clone, Debug)]
pub struct ConnectedClient {
    /// Stable client ID from the pairing/token.
    pub client_id: ClientId,
    /// Session ID (changes on every reconnect).
    pub session_id: SessionId,
    /// Client-provided name.
    pub name: String,
    /// Platform label, e.g. `android`, `windows`, `macos`.
    pub platform: String,
    /// Client app version from `Hello`.
    pub app_version: String,
    /// Remote socket address.
    pub peer: String,
    /// Server protocol version (validated at hello).
    pub protocol_version: u16,
    /// Wall-clock time the session became authenticated.
    pub connected_at: TimestampMs,
    /// Last request received on this session.
    pub last_seen: TimestampMs,
    /// Cancelling this token disconnects the session.
    pub cancel: CancellationToken,
}

/// Thread-safe registry of currently authenticated clients.
#[derive(Debug, Default)]
pub struct PresenceRegistry {
    clients: Mutex<Vec<ConnectedClient>>,
}

impl PresenceRegistry {
    /// Create an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace the presence entry for a client.
    pub fn register(&self, client: ConnectedClient) {
        if let Ok(mut clients) = self.clients.lock() {
            clients.retain(|existing| existing.client_id != client.client_id);
            clients.push(client);
        }
    }

    /// Remove `client_id` only if its active session still equals `session_id`.
    ///
    /// This avoids a closing old session removing the entry of its replacement.
    pub fn remove_if(&self, client_id: &ClientId, session_id: SessionId) {
        if let Ok(mut clients) = self.clients.lock() {
            clients.retain(|existing| {
                &existing.client_id != client_id || existing.session_id != session_id
            });
        }
    }

    /// Update `last_seen` for an active client.
    pub fn touch(&self, client_id: &ClientId) {
        if let Ok(mut clients) = self.clients.lock()
            && let Some(client) = clients
                .iter_mut()
                .find(|entry| &entry.client_id == client_id)
        {
            client.last_seen = now_ms();
        }
    }

    /// Snapshot of connected clients, newest connection first.
    #[must_use]
    pub fn snapshot(&self) -> Vec<ConnectedClient> {
        let mut clients = self
            .clients
            .lock()
            .map_or_else(|_| Vec::new(), |guard| guard.clone());
        clients.sort_by_key(|client| std::cmp::Reverse(client.connected_at));
        clients
    }

    /// Number of connected clients.
    #[must_use]
    pub fn len(&self) -> usize {
        self.clients.lock().map_or(0, |clients| clients.len())
    }

    /// Whether nobody is connected.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Disconnect one client by cancelling its active session token.
    ///
    /// Returns `true` when a live session was found.
    pub fn disconnect(&self, client_id: &ClientId) -> bool {
        let Some(client) = self.find(client_id) else {
            return false;
        };
        client.cancel.cancel();
        true
    }

    /// Disconnect every connected client.
    ///
    /// Returns the number of sessions signalled.
    pub fn disconnect_all(&self) -> usize {
        let clients = self.snapshot();
        let count = clients.len();
        for client in clients {
            client.cancel.cancel();
        }
        count
    }

    /// Find one connected client.
    #[must_use]
    pub fn find(&self, client_id: &ClientId) -> Option<ConnectedClient> {
        self.clients.lock().ok().and_then(|clients| {
            clients
                .iter()
                .find(|entry| &entry.client_id == client_id)
                .cloned()
        })
    }
}

/// Protocol version currently spoken by this server/client generation.
#[must_use]
pub const fn protocol_version() -> u16 {
    PROTOCOL_VERSION
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn client(session: SessionId) -> ConnectedClient {
        ConnectedClient {
            client_id: ClientId::new(),
            session_id: session,
            name: "Phone".to_owned(),
            platform: "android".to_owned(),
            app_version: "0.3.0".to_owned(),
            peer: "127.0.0.1:1".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            connected_at: TimestampMs::now(),
            last_seen: TimestampMs::now(),
            cancel: CancellationToken::new(),
        }
    }

    #[test]
    fn register_replace_remove_and_disconnect() {
        let registry = PresenceRegistry::new();
        let first = client(SessionId::new());
        let id = first.client_id;
        let token = first.cancel.clone();
        registry.register(first);
        assert_eq!(registry.len(), 1);
        assert!(registry.disconnect(&id));
        assert!(token.is_cancelled());

        let replacement = client(SessionId::new());
        let replacement_id = replacement.client_id;
        registry.register(replacement);
        let second = client(SessionId::new());
        let second_id = second.client_id;
        registry.register(second);
        registry.remove_if(&replacement_id, SessionId::new());
        assert!(registry.find(&replacement_id).is_some());
        registry.remove_if(&second_id, registry.find(&second_id).unwrap().session_id);
        assert!(registry.find(&second_id).is_none());
        // The first client was cancelled by `disconnect` but remains listed
        // until its session task cleans up; the replacement and second remain.
        assert_eq!(registry.disconnect_all(), 2);
    }
}
