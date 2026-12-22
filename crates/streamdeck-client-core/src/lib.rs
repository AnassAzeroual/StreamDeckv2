//! UI-agnostic client core: mDNS server cache, connection supervisor, profile
//! persistence/import/export, pairing storage, and state projection.
//!
//! Keeping this logic in a pure Rust crate makes it testable without a `WebView`
//! and keeps the Tauri shell thin. The Android client, a future desktop client,
//! and a CLI can all reuse the same [`ClientCore`].
//!
//! # Secret boundary
//!
//! Bearer tokens are stored only in app-private `servers.json` and transmitted
//! only on the pinned TLS control stream. [`ClientEvent`]s and [`CoreSnapshot`]
//! never contain tokens or pairing PINs. The Tauri shell maps [`CoreSnapshot`]
//! and events to its own DTOs at the IPC boundary.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod discovery;
pub mod error;
pub mod events;
pub mod profiles;
pub mod state;
pub mod storage;
pub mod supervisor;

use std::{
    collections::BTreeMap,
    fmt,
    path::PathBuf,
    sync::{Arc, Mutex as StdMutex, MutexGuard},
};

use streamdeck_protocol::{
    ActionId, CustomAction, DisplayName, GridLayout, PairingPin, Profile, ProfileBundle, ProfileId,
    ProfileImportMode, ProfileName, ServerId, ServerInfo,
};
use tokio::sync::{Mutex as AsyncMutex, broadcast};
use tracing::warn;

pub use discovery::{
    DiscoveryManager, IncompatibleServer, ServerCache, ServerEntry, ServerList, ServerRoute,
    TrustState,
};
pub use error::CoreError;
pub use events::{ActionFeedback, ClientEvent};
pub use profiles::{ImportMode, ImportReport, ProfileStore, ProfileStoreError};
pub use state::{FlashKind, KeyUnavailableReason, KeyView, ProjectionEffect, StateProjection};
pub use storage::{ClientIdentity, ClientStore, Preferences, ServerPairing, StoreError};
pub use supervisor::{ConnectionPhase, ConnectionSupervisor, PairingPhase, SupervisorView};

use discovery::lock_cache;
use storage::now_ms;

/// Initial broadcast capacity for domain events.
const EVENT_CHANNEL_CAPACITY: usize = 256;

/// Snapshot of everything the UI needs to render the app.
#[derive(Clone, Debug)]
pub struct CoreSnapshot {
    /// Stable client identity (never a secret).
    pub identity: ClientIdentity,
    /// Discovered servers and incompatible services, with trust computed.
    pub servers: ServerList,
    /// Connection, pairing, catalog, and action-state view.
    pub supervisor: SupervisorView,
    /// All local profiles.
    pub profiles: Vec<Profile>,
    /// App-authored actions/scripts in the local shared-deck cache.
    pub custom_actions: Vec<CustomAction>,
    /// Older cached pages/actions preserved for an explicit one-time import
    /// offer after connecting to a fresh server. Raw `ProfileBundle` JSON.
    pub pending_profile_import: Option<String>,
    /// Effective active profile for the selected server (or global fallback).
    pub active_profile_id: Option<ProfileId>,
    /// Last explicitly selected server.
    pub last_server_id: Option<ServerId>,
    /// Whether the mDNS browser started successfully.
    pub discovery_active: bool,
    /// Discovery startup error, when the browser could not start.
    pub discovery_error: Option<String>,
    /// True when discovery is restricted to Wi-Fi station interfaces (Android).
    pub wifi_only: bool,
}

struct RuntimeInner {
    discovery: Option<Arc<DiscoveryManager>>,
    supervisor: ConnectionSupervisor,
    cache: Arc<StdMutex<ServerCache>>,
    discovery_error: Option<String>,
}

impl fmt::Debug for RuntimeInner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeInner")
            .field("discovery_active", &self.discovery.is_some())
            .field("discovery_error", &self.discovery_error)
            .finish_non_exhaustive()
    }
}

/// Top-level client core used by the Tauri shell.
pub struct ClientCore {
    data_dir: PathBuf,
    store: ClientStore,
    profiles: Arc<StdMutex<ProfileStore>>,
    cache: Arc<StdMutex<ServerCache>>,
    event_tx: broadcast::Sender<ClientEvent>,
    runtime: AsyncMutex<Option<Arc<RuntimeInner>>>,
    app_version: String,
    wifi_only: bool,
}

impl fmt::Debug for ClientCore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientCore")
            .field("data_dir", &self.data_dir)
            .field("wifi_only", &self.wifi_only)
            .finish_non_exhaustive()
    }
}

impl ClientCore {
    /// Open app-private storage and the profile store. Does not start mDNS or
    /// bind a QUIC socket; call an async method (or [`ClientCore::snapshot`]) to
    /// lazily start the runtime inside a Tokio context.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] when the client store or profile store cannot be
    /// opened (for example a corrupt `profiles.json`).
    pub fn new(
        data_dir: impl Into<PathBuf>,
        app_version: impl Into<String>,
        wifi_only: bool,
    ) -> Result<Self, CoreError> {
        let data_dir = data_dir.into();
        let default_name = if cfg!(target_os = "android") {
            "Android Phone"
        } else {
            "StreamDeck Desktop"
        };
        let store = ClientStore::open(&data_dir, default_name)?;
        let profiles = ProfileStore::open(&data_dir)?;
        // Ensure there is always a resolvable active profile from first launch.
        let needs_active_profile = store.preferences().active_profile_id.is_none();
        if needs_active_profile && let Some(first) = profiles.profiles().first() {
            store.set_active_profile(None, first.id)?;
        }
        let (event_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Ok(Self {
            data_dir,
            store,
            profiles: Arc::new(StdMutex::new(profiles)),
            cache: Arc::new(StdMutex::new(ServerCache::new())),
            event_tx,
            runtime: AsyncMutex::new(None),
            app_version: app_version.into(),
            wifi_only,
        })
    }

    /// Subscribe to domain events. The shell forwards these to typed UI events.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<ClientEvent> {
        self.event_tx.subscribe()
    }

    /// App-private data directory.
    #[must_use]
    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    /// Client store (identity, pairings, preferences).
    #[must_use]
    pub fn store(&self) -> &ClientStore {
        &self.store
    }

    fn emit(&self, event: ClientEvent) {
        let _ = self.event_tx.send(event);
    }

    fn lock_profiles(&self) -> MutexGuard<'_, ProfileStore> {
        self.profiles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    async fn runtime(&self) -> Result<Arc<RuntimeInner>, CoreError> {
        let mut guard = self.runtime.lock().await;
        if let Some(runtime) = guard.as_ref() {
            return Ok(Arc::clone(runtime));
        }
        let (discovery, discovery_error) =
            match DiscoveryManager::start(self.wifi_only, self.event_tx.clone()) {
                Ok(manager) => (Some(Arc::new(manager)), None),
                Err(error) => {
                    warn!(%error, "mDNS discovery failed to start; continuing without discovery");
                    (None, Some(error.to_string()))
                }
            };
        let cache = discovery
            .as_ref()
            .map_or_else(|| Arc::clone(&self.cache), |manager| manager.cache());
        let supervisor = ConnectionSupervisor::new(
            self.store.clone(),
            Arc::clone(&self.profiles),
            Arc::clone(&cache),
            discovery.clone(),
            self.event_tx.clone(),
            self.app_version.clone(),
        )?;
        let runtime = Arc::new(RuntimeInner {
            discovery,
            supervisor,
            cache,
            discovery_error,
        });
        *guard = Some(Arc::clone(&runtime));
        Ok(runtime)
    }

    /// Build the full snapshot used by the UI.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the runtime cannot be started.
    pub async fn snapshot(&self) -> Result<CoreSnapshot, CoreError> {
        let runtime = self.runtime().await?;
        let selected = runtime.supervisor.selected_server();
        let pins = self.store.pinned_fingerprints();
        let preferences = self.store.preferences();
        let server_profiles: BTreeMap<ServerId, ProfileId> = preferences
            .server_profiles
            .iter()
            .map(|preference| (preference.server_id, preference.profile_id))
            .collect();
        let servers = {
            let cache = lock_cache(&runtime.cache);
            cache.list(&pins, &server_profiles)
        };
        let (profiles, custom_actions) = {
            let store = self.lock_profiles();
            (store.profiles().to_vec(), store.custom_actions().to_vec())
        };
        let active_profile_id = resolve_active(&profiles, &preferences, selected);
        Ok(CoreSnapshot {
            identity: self.store.identity(),
            servers,
            supervisor: runtime.supervisor.view(),
            profiles,
            custom_actions,
            pending_profile_import: self.lock_profiles().pending_import_offer_json(),
            active_profile_id,
            last_server_id: self.store.last_server(),
            discovery_active: runtime.discovery.is_some(),
            discovery_error: runtime.discovery_error.clone(),
            wifi_only: self.wifi_only,
        })
    }

    /// Alias for [`ClientCore::snapshot`] used by the IPC status command.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the runtime cannot be started.
    pub async fn status(&self) -> Result<CoreSnapshot, CoreError> {
        self.snapshot().await
    }

    /// Select and connect to a discovered server; switches away from any
    /// current server after tearing its session down.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the runtime cannot be started.
    pub async fn select_server(&self, server_id: ServerId) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.select_server(server_id)?;
        self.emit(ClientEvent::ActiveProfileChanged);
        Ok(())
    }

    /// Disconnect from the current server.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the runtime cannot be started.
    pub async fn disconnect(&self) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.disconnect();
        self.emit(ClientEvent::ActiveProfileChanged);
        Ok(())
    }

    /// Cancel an in-progress pairing and return to the server picker.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the runtime cannot be started.
    pub async fn cancel_pairing(&self) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.cancel_pairing();
        Ok(())
    }

    /// Submit a six-digit PIN for the active pairing attempt.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] when pairing is not active or the PIN is malformed.
    pub async fn submit_pin(&self, pin: &str) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.submit_pin(pin).await
    }

    /// Forget a server's stored fingerprint/token.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if storage cannot be updated.
    pub async fn forget_server(&self, server_id: ServerId) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.forget_server(server_id)?;
        self.emit(ClientEvent::ActiveProfileChanged);
        Ok(())
    }

    /// Execute an action with optimistic UI feedback.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`], [`CoreError::UnknownAction`],
    /// [`CoreError::ActionDisabled`], or [`CoreError::ActionBusy`].
    pub async fn execute_action(&self, action_id: ActionId) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.execute_action(action_id).await
    }

    /// Ping the connected server and return the measured RTT.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] when not connected or the ping fails.
    pub async fn ping(&self) -> Result<u64, CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.ping().await
    }

    /// Rename the connected PC and return its updated public server info.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server rejection (for example a
    /// read-only config file).
    pub async fn rename_server(&self, name: DisplayName) -> Result<ServerInfo, CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.rename_server(name).await
    }

    /// List all local profiles.
    #[must_use]
    pub fn list_profiles(&self) -> Vec<Profile> {
        self.lock_profiles().profiles().to_vec()
    }

    /// Get one profile by ID.
    #[must_use]
    pub fn get_profile(&self, id: ProfileId) -> Option<Profile> {
        self.lock_profiles().get(id).cloned()
    }

    /// Create an empty profile from a name and custom grid dimensions.
    ///
    /// Profiles are shared server state: the profile is created on the
    /// connected PC and broadcast to every other connected client.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] when no PC is connected, or an
    /// invalid name/layout or server rejection.
    pub async fn create_profile(
        &self,
        name: &str,
        columns: u8,
        rows: u8,
    ) -> Result<Profile, CoreError> {
        let name = ProfileName::new(name.to_owned())
            .map_err(|error| CoreError::InvalidInput(format!("profile name: {error}")))?;
        let layout = GridLayout::new(columns, rows)
            .map_err(|error| CoreError::InvalidInput(format!("grid layout: {error}")))?;
        let profile = Profile::new(name, layout);
        let runtime = self.runtime().await?;
        let state = runtime.supervisor.save_profile(profile.clone()).await?;
        self.get_profile(profile.id)
            .or_else(|| state.profiles.into_iter().find(|p| p.id == profile.id))
            .ok_or_else(|| CoreError::Internal("created profile missing after sync".to_owned()))
    }

    /// Validate and save an edited profile on the connected server.
    ///
    /// Every connected client (Windows, Android, ...) receives the change in
    /// real time through the server's `ProfilesChanged` broadcast.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`], validation errors, or server
    /// rejection (for example the profile limit).
    pub async fn save_profile(&self, profile: Profile) -> Result<Profile, CoreError> {
        profile
            .validate()
            .map_err(|error| CoreError::InvalidInput(format!("profile: {error}")))?;
        let runtime = self.runtime().await?;
        let state = runtime.supervisor.save_profile(profile.clone()).await?;
        self.get_profile(profile.id)
            .or_else(|| state.profiles.into_iter().find(|p| p.id == profile.id))
            .ok_or_else(|| CoreError::Internal("saved profile missing after sync".to_owned()))
    }

    /// Delete a shared profile. The server repairs the active selection and
    /// broadcasts the new set.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server rejection (unknown ID or
    /// deleting the final profile).
    pub async fn delete_profile(&self, id: ProfileId) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.delete_profile(id).await?;
        Ok(())
    }

    /// Select the shared active profile for the connected server.
    ///
    /// Both clients switch to the same active profile in real time. The
    /// `server_id` argument is checked against the currently selected server
    /// when provided.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] for another server or no session, or
    /// a server rejection for an unknown profile.
    pub async fn activate_profile(
        &self,
        profile_id: ProfileId,
        server_id: Option<ServerId>,
    ) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        if let Some(server_id) = server_id
            && runtime.supervisor.selected_server() != Some(server_id)
        {
            return Err(CoreError::NotConnected);
        }
        runtime.supervisor.activate_profile(profile_id).await?;
        Ok(())
    }

    /// Import a profile bundle into the connected server's shared set with
    /// all-or-nothing validation.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`], size/schema/validation errors, or a
    /// server rejection (empty replace, the profile limit).
    pub async fn import_profiles(
        &self,
        json: &str,
        mode: ImportMode,
    ) -> Result<ImportReport, CoreError> {
        let bundle = ProfileBundle::from_json(json)
            .map_err(|error| CoreError::InvalidInput(format!("profile bundle: {error}")))?;
        let protocol_mode = match mode {
            ImportMode::Merge => ProfileImportMode::Merge,
            ImportMode::Replace => ProfileImportMode::Replace,
        };
        let runtime = self.runtime().await?;
        let (state, added, replaced) = runtime
            .supervisor
            .import_profiles(bundle, protocol_mode)
            .await?;
        Ok(ImportReport {
            mode,
            added: usize::try_from(added).unwrap_or(usize::MAX),
            replaced: usize::try_from(replaced).unwrap_or(usize::MAX),
            total: state.profiles.len(),
            profile_ids: state.profiles.iter().map(|profile| profile.id).collect(),
        })
    }

    /// Create or update one app-authored action on the connected server. The
    /// server compiles it and broadcasts the new catalog and deck state to every
    /// client; this client's cache is updated from the authoritative reply.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error.
    pub async fn save_custom_action(
        &self,
        action: CustomAction,
    ) -> Result<CustomAction, CoreError> {
        let runtime = self.runtime().await?;
        let state = runtime
            .supervisor
            .save_custom_action(action.clone())
            .await?;
        Ok(state
            .custom_actions
            .into_iter()
            .find(|candidate| candidate.id == action.id)
            .unwrap_or(action))
    }

    /// Delete one app-authored action on the connected server.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NotConnected`] or a server validation error.
    pub async fn delete_custom_action(&self, action_id: ActionId) -> Result<(), CoreError> {
        let runtime = self.runtime().await?;
        runtime.supervisor.delete_custom_action(action_id).await?;
        Ok(())
    }

    /// Export all profiles and app-authored actions/scripts as one deterministic
    /// `ProfileBundle` JSON document. The file contains inline script source, so
    /// importing it on another server restores runnable actions.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if serialization/validation fails.
    pub fn export_profiles(&self) -> Result<String, CoreError> {
        self.lock_profiles().export_json().map_err(CoreError::from)
    }

    /// Import the preserved cached deck from an older PC into the connected
    /// fresh server. Replaces the server's empty default Home profile and then
    /// ends the one-time offer.
    ///
    /// # Errors
    ///
    /// Returns `NotConnected`, a validation/server rejection, or a local I/O
    /// error.
    pub async fn apply_profile_import_offer(&self) -> Result<ImportReport, CoreError> {
        let json = self
            .lock_profiles()
            .pending_import_offer_json()
            .ok_or_else(|| CoreError::InvalidInput("no pending profile import offer".to_owned()))?;
        let report = self.import_profiles(&json, ImportMode::Replace).await?;
        self.lock_profiles()
            .clear_import_offer()
            .map_err(CoreError::from)?;
        Ok(report)
    }

    /// Dismiss the one-time import offer and keep the clean default page.
    ///
    /// # Errors
    ///
    /// Returns a local profile-store I/O error.
    pub fn dismiss_profile_import_offer(&self) -> Result<(), CoreError> {
        self.lock_profiles()
            .clear_import_offer()
            .map_err(CoreError::from)
    }

    /// Rename the client; empty/invalid names are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] for an invalid name or write failure.
    pub fn set_client_name(&self, name: &str) -> Result<(), CoreError> {
        let parsed = streamdeck_protocol::DisplayName::new(name.to_owned())
            .map_err(|error| CoreError::InvalidInput(format!("client name: {error}")))?;
        self.store.set_client_name(parsed)?;
        Ok(())
    }

    /// Stop discovery and disconnect. Best-effort; intended for app shutdown.
    pub async fn shutdown(&self) {
        let runtime = {
            let mut guard = self.runtime.lock().await;
            guard.take()
        };
        if let Some(runtime) = runtime {
            runtime.supervisor.disconnect();
            if let Some(discovery) = &runtime.discovery {
                discovery.shutdown().await;
            }
        }
    }
}

/// Resolve the effective active profile: server-specific → global → first.
fn resolve_active(
    profiles: &[Profile],
    preferences: &Preferences,
    selected: Option<ServerId>,
) -> Option<ProfileId> {
    let exists = |id: ProfileId| profiles.iter().any(|profile| profile.id == id);
    if let Some(id) = preferences.active_profile_for(selected)
        && exists(id)
    {
        return Some(id);
    }
    if let Some(id) = preferences.active_profile_for(None)
        && exists(id)
    {
        return Some(id);
    }
    profiles.first().map(|profile| profile.id)
}

/// Convenience: current Unix milliseconds (re-exported for the shell).
#[must_use]
pub fn unix_ms() -> u64 {
    now_ms()
}

/// Convenience: validate a six-digit PIN before sending it to the supervisor.
///
/// # Errors
///
/// Returns [`CoreError::InvalidPin`] when the PIN is not exactly six digits.
pub fn validate_pin(pin: &str) -> Result<PairingPin, CoreError> {
    PairingPin::new(pin).map_err(|error| CoreError::InvalidPin(error.to_string()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::profiles::ImportMode;
    use streamdeck_protocol::ProfileBundle;

    fn core() -> (ClientCore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("streamdeck-core-{}", uuid::Uuid::new_v4()));
        let core = ClientCore::new(&dir, "0.1.0-test", false).expect("open core");
        (core, dir)
    }

    #[tokio::test]
    async fn profile_mutations_require_a_connected_server() {
        let (core, dir) = core();
        let profiles = core.list_profiles();
        assert_eq!(profiles.len(), 3);
        assert_eq!(profiles[0].name.as_str(), "Streaming 15");
        let active = core.store().active_profile_for(None);
        assert!(active.is_some());

        // Shared profile mutations now go through the server; offline they are
        // refused instead of silently diverging between clients.
        assert!(matches!(
            core.create_profile("My Custom", 3, 3).await,
            Err(CoreError::NotConnected)
        ));
        let mut edited = core.list_profiles()[0].clone();
        edited.name = ProfileName::new("Edited").expect("name");
        assert!(matches!(
            core.save_profile(edited).await,
            Err(CoreError::NotConnected)
        ));
        assert!(matches!(
            core.delete_profile(core.list_profiles()[1].id).await,
            Err(CoreError::NotConnected)
        ));
        assert!(matches!(
            core.activate_profile(core.list_profiles()[1].id, None)
                .await,
            Err(CoreError::NotConnected)
        ));
        let exported = core.export_profiles().expect("export");
        assert!(matches!(
            core.import_profiles(&exported, ImportMode::Merge).await,
            Err(CoreError::NotConnected)
        ));
        // Local cache is unchanged after the refused operations.
        assert_eq!(core.list_profiles().len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn export_is_available_offline_and_import_requires_connection() {
        let (core, dir) = core();
        let exported = core.export_profiles().expect("export");
        let bundle = ProfileBundle::from_json(&exported).expect("valid bundle");
        assert_eq!(bundle.profiles.len(), 3);
        let imported = core.import_profiles(&exported, ImportMode::Merge).await;
        assert!(matches!(imported, Err(CoreError::NotConnected)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn validates_pin_and_rejects_bad_input() {
        assert!(validate_pin("123456").is_ok());
        assert!(matches!(
            validate_pin("12345"),
            Err(CoreError::InvalidPin(_))
        ));
        assert!(matches!(
            validate_pin("12ab56"),
            Err(CoreError::InvalidPin(_))
        ));
    }
}
