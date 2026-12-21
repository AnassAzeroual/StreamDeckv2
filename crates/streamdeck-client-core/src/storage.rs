//! App-private client storage: identity, pairing records (pinned fingerprints
//! and bearer tokens), and profile/active-server preferences.
//!
//! Files live under the app data directory (Android app-private storage):
//!
//! * `client.json` — persisted [`ClientId`] and display name.
//! * `servers.json` — paired servers: pinned certificate fingerprint, bearer
//!   token, display name, last connection time. Tokens never leave this file
//!   except on the pinned TLS control stream and are never exposed to the UI.
//! * `preferences.json` — last selected server and active profile mapping.
//!
//! Writes are atomic (temp file + fsync + rename). On Unix the files are created
//! with mode `0600`; Android's app sandbox is the primary protection.

use std::{
    collections::BTreeMap,
    fmt, fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use streamdeck_protocol::{
    CertificateFingerprint, ClientId, ClientPlatform, ClientToken, DisplayName, ProfileId, ServerId,
};
use thiserror::Error;
use uuid::Uuid;

/// Current time as Unix milliseconds.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Errors from app-private storage.
#[derive(Debug, Error)]
pub enum StoreError {
    /// Filesystem failure.
    #[error("client storage I/O error: {0}")]
    Io(#[from] io::Error),
    /// A stored file was not valid JSON or failed validation.
    #[error("client storage file {file} is corrupt: {reason}")]
    Corrupt {
        /// File name.
        file: &'static str,
        /// Description of the parse/validation failure.
        reason: String,
    },
    /// A display name failed validation.
    #[error("invalid display name: {0}")]
    InvalidName(#[from] streamdeck_protocol::TextError),
}

/// Persisted client identity (`client.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientIdentity {
    /// Stable random client identifier.
    pub client_id: ClientId,
    /// User-visible device name.
    pub client_name: DisplayName,
}

/// One paired server record (`servers.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerPairing {
    /// Server identity.
    pub server_id: ServerId,
    /// Pinned SHA-256 fingerprint of the server certificate.
    pub fingerprint: CertificateFingerprint,
    /// Bearer token issued by pairing. `None` for pairing-disabled servers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<ClientToken>,
    /// Last known display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<DisplayName>,
    /// Last successful connection time (Unix ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_connected_ms: Option<u64>,
}

/// Server-specific active profile preference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerProfilePreference {
    /// Server the profile applies to.
    pub server_id: ServerId,
    /// Selected profile.
    pub profile_id: ProfileId,
}

/// UI/state preferences (`preferences.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    /// Last explicitly selected server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_server_id: Option<ServerId>,
    /// Global fallback active profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<ProfileId>,
    /// Per-server active profiles.
    #[serde(default)]
    pub server_profiles: Vec<ServerProfilePreference>,
}

impl Preferences {
    /// Resolve the active profile for a server, falling back to the global one.
    #[must_use]
    pub fn active_profile_for(&self, server_id: Option<ServerId>) -> Option<ProfileId> {
        if let Some(server_id) = server_id
            && let Some(pref) = self
                .server_profiles
                .iter()
                .find(|pref| pref.server_id == server_id)
        {
            return Some(pref.profile_id);
        }
        self.active_profile_id
    }

    /// Set the active profile globally or for one server.
    pub fn set_active_profile(&mut self, server_id: Option<ServerId>, profile_id: ProfileId) {
        match server_id {
            Some(server_id) => {
                if let Some(pref) = self
                    .server_profiles
                    .iter_mut()
                    .find(|pref| pref.server_id == server_id)
                {
                    pref.profile_id = profile_id;
                } else {
                    self.server_profiles.push(ServerProfilePreference {
                        server_id,
                        profile_id,
                    });
                }
                if self.active_profile_id.is_none() {
                    self.active_profile_id = Some(profile_id);
                }
            }
            None => self.active_profile_id = Some(profile_id),
        }
    }

    /// Drop a server's profile preference (when forgetting a server).
    pub fn remove_server(&mut self, server_id: ServerId) {
        self.server_profiles
            .retain(|pref| pref.server_id != server_id);
        if self.last_server_id == Some(server_id) {
            self.last_server_id = None;
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ServersFile {
    #[serde(default)]
    servers: Vec<ServerPairing>,
}

#[derive(Clone, Debug)]
struct StoreData {
    identity: ClientIdentity,
    servers: Vec<ServerPairing>,
    preferences: Preferences,
}

/// Shared, cloneable handle to app-private client storage.
#[derive(Clone)]
pub struct ClientStore {
    inner: Arc<Mutex<StoreData>>,
    data_dir: PathBuf,
}

impl fmt::Debug for ClientStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientStore")
            .field("data_dir", &self.data_dir)
            .finish_non_exhaustive()
    }
}

impl ClientStore {
    /// Open (or initialize) the store in `data_dir`.
    ///
    /// Missing files are created with defaults: a fresh [`ClientId`], the default
    /// display name, no pairings, and no preferences.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] when an existing file cannot be parsed, so
    /// a damaged pairing store is never silently replaced.
    pub fn open(
        data_dir: impl Into<PathBuf>,
        default_client_name: &str,
    ) -> Result<Self, StoreError> {
        let data_dir = data_dir.into();
        fs::create_dir_all(&data_dir)?;

        let client_path = data_dir.join("client.json");
        let identity: ClientIdentity = if client_path.exists() {
            read_json(&client_path, "client.json")?
        } else {
            let name = DisplayName::new(default_client_name.to_owned())
                .map_err(StoreError::InvalidName)?;
            let identity = ClientIdentity {
                client_id: ClientId::new(),
                client_name: name,
            };
            write_json(&client_path, &identity)?;
            identity
        };

        let servers_path = data_dir.join("servers.json");
        let servers: Vec<ServerPairing> = if servers_path.exists() {
            read_json::<ServersFile>(&servers_path, "servers.json")?.servers
        } else {
            Vec::new()
        };

        let preferences_path = data_dir.join("preferences.json");
        let preferences: Preferences = if preferences_path.exists() {
            read_json(&preferences_path, "preferences.json")?
        } else {
            Preferences::default()
        };

        Ok(Self {
            inner: Arc::new(Mutex::new(StoreData {
                identity,
                servers,
                preferences,
            })),
            data_dir,
        })
    }

    fn lock(&self) -> MutexGuard<'_, StoreData> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// App data directory backing this store.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Current client identity.
    #[must_use]
    pub fn identity(&self) -> ClientIdentity {
        self.lock().identity.clone()
    }

    /// Platform family for the wire `ClientInfo`.
    #[must_use]
    pub fn platform() -> ClientPlatform {
        ClientPlatform::current()
    }

    /// Rename this client. Empty/invalid names are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the name is invalid or the file cannot be written.
    pub fn set_client_name(&self, name: DisplayName) -> Result<(), StoreError> {
        let mut data = self.lock();
        data.identity.client_name = name;
        self.persist_locked(&data)
    }

    fn persist_locked(&self, data: &StoreData) -> Result<(), StoreError> {
        write_json(&self.data_dir.join("client.json"), &data.identity)?;
        write_json(
            &self.data_dir.join("servers.json"),
            &ServersFile {
                servers: data.servers.clone(),
            },
        )?;
        write_json(&self.data_dir.join("preferences.json"), &data.preferences)?;
        Ok(())
    }

    fn persist_servers(&self, data: &StoreData) -> Result<(), StoreError> {
        write_json(
            &self.data_dir.join("servers.json"),
            &ServersFile {
                servers: data.servers.clone(),
            },
        )
    }

    fn persist_preferences(&self, data: &StoreData) -> Result<(), StoreError> {
        write_json(&self.data_dir.join("preferences.json"), &data.preferences)
    }

    /// All pairing records, sorted by server ID.
    #[must_use]
    pub fn pairings(&self) -> Vec<ServerPairing> {
        let data = self.lock();
        let mut servers = data.servers.clone();
        servers.sort_by_key(|pairing| pairing.server_id);
        servers
    }

    /// One pairing record.
    #[must_use]
    pub fn pairing(&self, server_id: ServerId) -> Option<ServerPairing> {
        self.lock()
            .servers
            .iter()
            .find(|pairing| pairing.server_id == server_id)
            .cloned()
    }

    /// Pinned fingerprints by server ID (used to detect identity changes).
    #[must_use]
    pub fn pinned_fingerprints(&self) -> BTreeMap<ServerId, CertificateFingerprint> {
        self.lock()
            .servers
            .iter()
            .map(|pairing| (pairing.server_id, pairing.fingerprint))
            .collect()
    }

    /// Store or update a pairing. A `None` token leaves an existing token
    /// untouched; use [`ClientStore::clear_token`] to revoke it.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be written.
    pub fn save_pairing(
        &self,
        server_id: ServerId,
        fingerprint: CertificateFingerprint,
        token: Option<ClientToken>,
        name: Option<DisplayName>,
    ) -> Result<(), StoreError> {
        let mut data = self.lock();
        if let Some(existing) = data.servers.iter_mut().find(|p| p.server_id == server_id) {
            existing.fingerprint = fingerprint;
            if token.is_some() {
                existing.token = token;
            }
            if name.is_some() {
                existing.name = name;
            }
        } else {
            data.servers.push(ServerPairing {
                server_id,
                fingerprint,
                token,
                name,
                last_connected_ms: None,
            });
        }
        self.persist_servers(&data)
    }

    /// Forget a stored token (server asked for re-pairing / revoked it).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be written.
    pub fn clear_token(&self, server_id: ServerId) -> Result<(), StoreError> {
        let mut data = self.lock();
        if let Some(existing) = data.servers.iter_mut().find(|p| p.server_id == server_id) {
            existing.token = None;
        }
        self.persist_servers(&data)
    }

    /// Record the last successful connection time.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be written.
    pub fn mark_connected(&self, server_id: ServerId) -> Result<(), StoreError> {
        let mut data = self.lock();
        if let Some(existing) = data.servers.iter_mut().find(|p| p.server_id == server_id) {
            existing.last_connected_ms = Some(now_ms());
            self.persist_servers(&data)?;
        }
        Ok(())
    }

    /// Forget a server's pinned fingerprint, token, and active-profile mapping.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the files cannot be written.
    pub fn forget_server(&self, server_id: ServerId) -> Result<(), StoreError> {
        let mut data = self.lock();
        data.servers.retain(|p| p.server_id != server_id);
        data.preferences.remove_server(server_id);
        self.persist_locked(&data)
    }

    /// Server-specific profiles and the global fallback.
    #[must_use]
    pub fn preferences(&self) -> Preferences {
        self.lock().preferences.clone()
    }

    /// Resolve the active profile for `server_id` (or the global fallback).
    #[must_use]
    pub fn active_profile_for(&self, server_id: Option<ServerId>) -> Option<ProfileId> {
        self.lock().preferences.active_profile_for(server_id)
    }

    /// Set the active profile globally or for a server.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be written.
    pub fn set_active_profile(
        &self,
        server_id: Option<ServerId>,
        profile_id: ProfileId,
    ) -> Result<(), StoreError> {
        let mut data = self.lock();
        data.preferences.set_active_profile(server_id, profile_id);
        self.persist_preferences(&data)
    }

    /// Last selected server.
    #[must_use]
    pub fn last_server(&self) -> Option<ServerId> {
        self.lock().preferences.last_server_id
    }

    /// Persist the last selected server.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be written.
    pub fn set_last_server(&self, server_id: Option<ServerId>) -> Result<(), StoreError> {
        let mut data = self.lock();
        data.preferences.last_server_id = server_id;
        self.persist_preferences(&data)
    }
}

fn read_json<T: serde::de::DeserializeOwned>(
    path: &Path,
    file: &'static str,
) -> Result<T, StoreError> {
    let bytes = fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(|error| StoreError::Corrupt {
        file,
        reason: error.to_string(),
    })
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| StoreError::Corrupt {
        file: "client storage",
        reason: error.to_string(),
    })?;
    write_atomic(path, &bytes)?;
    Ok(())
}

/// Write `bytes` to `path` atomically: temp file in the same directory, fsync,
/// rename over the destination. On Unix new files are mode `0600`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("state");
    let temp = path.with_file_name(format!(".{file_name}.{}.tmp", Uuid::new_v4()));
    {
        use std::io::Write;
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))?;
    }
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            // Windows cannot rename over an existing file. Replace with a
            // remove+rename fallback; the window is tiny and the file is app-private.
            if path.exists() {
                fs::remove_file(path)?;
                fs::rename(&temp, path)?;
                Ok(())
            } else {
                let _ = fs::remove_file(&temp);
                Err(first_error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use streamdeck_protocol::ClientToken;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("streamdeck-store-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn identity_is_created_and_persisted() {
        let dir = temp_dir("identity");
        let store = ClientStore::open(&dir, "StreamDeck Test").expect("open store");
        let identity = store.identity();
        assert_eq!(identity.client_name.as_str(), "StreamDeck Test");

        let reopened = ClientStore::open(&dir, "Other").expect("reopen store");
        assert_eq!(reopened.identity(), identity);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn pairing_token_survives_restart_and_stays_out_of_debug() {
        let dir = temp_dir("pairing");
        let store = ClientStore::open(&dir, "StreamDeck Test").expect("open store");
        let server_id = ServerId::new();
        let fingerprint = CertificateFingerprint::from_bytes([7u8; 32]);
        let token = ClientToken::new("t".repeat(40)).expect("token");

        store
            .save_pairing(server_id, fingerprint, Some(token.clone()), None)
            .expect("save pairing");
        let reopened = ClientStore::open(&dir, "StreamDeck Test").expect("reopen store");
        let pairing = reopened.pairing(server_id).expect("pairing");
        assert_eq!(pairing.fingerprint, fingerprint);
        assert_eq!(pairing.token.as_ref(), Some(&token));
        let debug = format!("{:?}", reopened.pairing(server_id));
        assert!(
            !debug.contains(&"t".repeat(40)),
            "token leaked in Debug output: {debug}"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn active_profile_is_per_server_with_global_fallback() {
        let dir = temp_dir("prefs");
        let store = ClientStore::open(&dir, "StreamDeck Test").expect("open store");
        let server = ServerId::new();
        let global = ProfileId::new();
        let specific = ProfileId::new();

        store.set_active_profile(None, global).expect("set global");
        assert_eq!(store.active_profile_for(Some(server)), Some(global));
        store
            .set_active_profile(Some(server), specific)
            .expect("set server");
        assert_eq!(store.active_profile_for(Some(server)), Some(specific));
        assert_eq!(store.active_profile_for(None), Some(global));

        let reopened = ClientStore::open(&dir, "StreamDeck Test").expect("reopen");
        assert_eq!(reopened.active_profile_for(Some(server)), Some(specific));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn forget_server_clears_tokens_and_preferences() {
        let dir = temp_dir("forget");
        let store = ClientStore::open(&dir, "StreamDeck Test").expect("open store");
        let server = ServerId::new();
        let global = ProfileId::new();
        let profile = ProfileId::new();
        store
            .save_pairing(
                server,
                CertificateFingerprint::from_bytes([1u8; 32]),
                None,
                None,
            )
            .expect("save");
        store.set_active_profile(None, global).expect("global");
        store
            .set_active_profile(Some(server), profile)
            .expect("pref");
        store.set_last_server(Some(server)).expect("last");
        store.forget_server(server).expect("forget");
        assert!(store.pairing(server).is_none());
        assert!(store.preferences().server_profiles.is_empty());
        assert_eq!(store.active_profile_for(Some(server)), Some(global));
        assert_eq!(store.last_server(), None);
        let _ = fs::remove_dir_all(dir);
    }
}
