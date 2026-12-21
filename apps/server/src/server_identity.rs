//! Live PC identity: current public [`ServerInfo`], persistent display name,
//! and mDNS advertisement updates.
//!
//! The display name lives in the server config (`[identity] name`). A rename
//! rewrites only that value (preserving the rest of the TOML and its comments),
//! updates the in-memory [`ServerInfo`], re-registers the mDNS instance under
//! the new name, and lets the session layer broadcast
//! [`streamdeck_protocol::ServerEvent::ServerRenamed`] to every connected
//! client. Pairings, server ID, certificate fingerprint and protocol version
//! are unaffected.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};

use streamdeck_discovery::Advertiser;
use streamdeck_protocol::{DisplayName, ServerInfo};

use crate::data::write_atomic;

/// Shared, live server identity.
#[derive(Debug)]
pub struct ServerIdentity {
    info: RwLock<ServerInfo>,
    config_path: PathBuf,
    advertiser: Option<Arc<Advertiser>>,
    rename_lock: Mutex<()>,
}

impl ServerIdentity {
    /// Create the identity for a running server.
    #[must_use]
    pub fn new(
        info: ServerInfo,
        config_path: PathBuf,
        advertiser: Option<Arc<Advertiser>>,
    ) -> Self {
        Self {
            info: RwLock::new(info),
            config_path,
            advertiser,
            rename_lock: Mutex::new(()),
        }
    }

    /// Current public server info (including the latest display name).
    #[must_use]
    pub fn info(&self) -> ServerInfo {
        self.info
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Async wrapper around [`rename`](Self::rename) that runs the blocking
    /// config write + mDNS re-registration on Tokio's blocking pool, so a
    /// rename RPC never stalls a session/Tokio worker thread.
    ///
    /// # Errors
    ///
    /// Returns the same bounded, user-presentable messages as `rename`, or a
    /// generic failure if the blocking task cannot be joined.
    pub async fn rename_async(self: &Arc<Self>, name: DisplayName) -> Result<ServerInfo, String> {
        let identity = Arc::clone(self);
        match tokio::task::spawn_blocking(move || identity.rename(&name)).await {
            Ok(result) => result,
            Err(error) => {
                tracing::error!(%error, "PC rename task failed");
                Err("could not rename the PC; name unchanged".to_owned())
            }
        }
    }

    /// Rename the PC. Returns the updated server info.
    ///
    /// Persists `[identity] name` in the config file first; if that fails the
    /// in-memory name is left unchanged. The mDNS advertisement is updated on a
    /// best-effort basis (a discovery failure is logged and does not fail the
    /// rename, since connected clients still sync via the server event).
    ///
    /// # Errors
    ///
    /// Returns a bounded, user-presentable message when the config cannot be
    /// read or written. Details are logged server-side.
    pub fn rename(&self, name: &DisplayName) -> Result<ServerInfo, String> {
        let _guard = self
            .rename_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let current = self.info();
        if &current.name == name {
            return Ok(current);
        }

        let text = std::fs::read_to_string(&self.config_path).map_err(|error| {
            tracing::error!(
                %error,
                path = %self.config_path.display(),
                "could not read server config for rename"
            );
            "could not read the server configuration; PC name unchanged".to_owned()
        })?;
        let updated = config_with_identity_name(&text, name.as_str()).map_err(|error| {
            tracing::error!(
                %error,
                path = %self.config_path.display(),
                "could not update identity name in server config"
            );
            "could not update the server configuration; PC name unchanged".to_owned()
        })?;
        write_atomic(&self.config_path, updated.as_bytes(), false).map_err(|error| {
            tracing::error!(
                %error,
                path = %self.config_path.display(),
                "could not save renamed server config"
            );
            "could not save the new PC name; PC name unchanged".to_owned()
        })?;

        if let Some(advertiser) = &self.advertiser {
            let mut properties = advertiser.txt();
            properties.name = name.clone();
            match advertiser.update(properties) {
                Ok(()) => {
                    tracing::info!(
                        fullname = %advertiser.fullname(),
                        "mDNS display name updated"
                    );
                }
                Err(error) => {
                    tracing::warn!(
                        %error,
                        "could not update mDNS display name; discovery may show the old name until restart"
                    );
                }
            }
        }

        let next = ServerInfo {
            name: name.clone(),
            ..current
        };
        *self
            .info
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = next.clone();
        tracing::info!(name = %name, "server display name changed");
        Ok(next)
    }
}

/// Rewrite `[identity] name` in a TOML document while preserving comments and
/// all other fields. Returns the original text unchanged on parse errors only
/// via `Err`.
pub(crate) fn config_with_identity_name(text: &str, name: &str) -> Result<String, String> {
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|error| format!("config is not valid TOML: {error}"))?;
    let identity = document
        .get_mut("identity")
        .and_then(toml_edit::Item::as_table_mut)
        .ok_or_else(|| "config has no [identity] table".to_owned())?;
    if let Some(existing) = identity.get_mut("name") {
        // Replace only the value so the key's leading/trailing comments and
        // whitespace are preserved.
        *existing = toml_edit::value(name);
    } else {
        identity.insert("name", toml_edit::value(name));
    }
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::config_with_identity_name;

    #[test]
    fn rename_updates_only_identity_name_and_keeps_comments() {
        let text =
            "# header\n[identity]\n# keep me\nname = \"Old Name\"\n\n[network]\nport = 41920\n";
        let updated = config_with_identity_name(text, "New Name").expect("update");
        assert!(updated.contains("# keep me"));
        assert!(updated.contains("name = \"New Name\""));
        assert!(updated.contains("port = 41920"));
        assert!(!updated.contains("Old Name"));
        assert!(updated.contains("# header"));
    }

    #[test]
    fn rename_rejects_missing_identity_table() {
        let error = config_with_identity_name("[network]\nport = 1\n", "New Name").unwrap_err();
        assert!(error.contains("[identity]"));
    }
}
