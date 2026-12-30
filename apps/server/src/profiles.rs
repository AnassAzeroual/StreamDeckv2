//! Server-authoritative shared deck state for real-time multi-client sync.
//!
//! The server owns one shared state per server instance:
//!
//! * Profiles (layout + `ActionId` bindings + presentation), the shared active
//!   profile, and app-authored custom actions (inline scripts and typed steps).
//! * The state is persisted in `<data>/shared_profiles.json` with a monotonic
//!   revision. `HelloAccepted` carries the initial [`ProfilesState`]; every
//!   accepted mutation is broadcast to all authenticated sessions as
//!   `ServerEvent::ProfilesChanged`, and catalog/revision changes additionally
//!   produce `ServerEvent::CatalogChanged`, so clients converge in real time.
//! * App-authored custom actions are compiled into the action registry by the
//!   server runtime; this store validates their structure and persistence. A
//!   runtime-installed validator additionally rejects states whose custom
//!   actions cannot compile or reference missing profiles.
//! * A fresh data directory is seeded with one empty `Home` 5 x 3 profile
//!   (see [`SharedProfiles::ensure_default_profile`]). Clients never seed a
//!   server from their local cache automatically; importing an old deck is an
//!   explicit user choice. [`SharedProfiles::bootstrap`] remains for that
//!   explicit migration path and is a no-op once a server is initialized.
//!
//! All mutations validate the complete resulting set before persisting and only
//! update the in-memory state after the atomic write succeeds.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use serde::{Deserialize, Serialize};
use streamdeck_protocol::{
    ActionId, CustomAction, GridLayout, MAX_CUSTOM_ACTIONS, MAX_PROFILE_BUNDLE_BYTES,
    MAX_PROFILES_PER_BUNDLE, Profile, ProfileBundle, ProfileId, ProfileImportMode, ProfileName,
    ProfilesState,
};
use thiserror::Error;

use crate::data::{DataError, write_atomic};

/// Runtime hook that validates a complete next state before it is persisted.
///
/// The server installs a compiler-backed validator so invalid custom actions
/// (bad keys, collisions with config actions, missing switch-profile targets)
/// are rejected atomically for every mutation (save/import/bootstrap/delete).
pub type StateValidator = Arc<dyn Fn(&ProfilesState) -> Result<(), String> + Send + Sync>;

/// File holding the shared profile set inside the server data directory.
pub const SHARED_PROFILES_FILE: &str = "shared_profiles.json";

/// Result of one shared-profile operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileChange {
    /// Authoritative state after the operation (or the current state for an
    /// idempotent no-op such as bootstrap on an initialized server).
    pub state: ProfilesState,
    /// Whether the state changed and must be broadcast.
    pub changed: bool,
    /// Profiles added by this operation (imports/bootstrap).
    pub added: u32,
    /// Profiles replaced by ID (imports).
    pub replaced: u32,
}

/// Why a shared-profile operation was rejected or could not be persisted.
#[derive(Debug, Error)]
pub enum ProfileOpError {
    /// Client-supplied profile data failed validation or a state rule.
    #[error("{0}")]
    Invalid(String),
    /// The shared profile file could not be written.
    #[error("could not save shared profiles: {0}")]
    Persist(#[from] DataError),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedProfiles {
    revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_profile_id: Option<ProfileId>,
    profiles: Vec<Profile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    custom_actions: Vec<CustomAction>,
}

/// Persistent, revisioned shared deck state.
pub struct SharedProfiles {
    path: PathBuf,
    state: Mutex<ProfilesState>,
    validator: Mutex<Option<StateValidator>>,
}

impl std::fmt::Debug for SharedProfiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Lock order matches `commit`: state first, then validator.
        let state = self.lock();
        let validator = self
            .validator
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some();
        f.debug_struct("SharedProfiles")
            .field("path", &self.path)
            .field("state", &StateSummary(&state))
            .field("validator", &validator)
            .finish()
    }
}

/// Compact debug view of the locked shared state.
struct StateSummary<'a>(&'a ProfilesState);

impl std::fmt::Debug for StateSummary<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfilesState")
            .field("revision", &self.0.revision)
            .field("profiles", &self.0.profiles.len())
            .field("custom_actions", &self.0.custom_actions.len())
            .finish()
    }
}

impl SharedProfiles {
    /// Load `<data>/shared_profiles.json`; a missing file is the uninitialized
    /// empty state (`revision = 0`). A corrupt file is an error, never silently
    /// discarded.
    pub fn load(path: PathBuf) -> Result<Self, DataError> {
        let state = match fs::read_to_string(&path) {
            Ok(text) => {
                let persisted: PersistedProfiles =
                    serde_json::from_str(&text).map_err(|error| invalid(&path, &error))?;
                let state = ProfilesState {
                    revision: persisted.revision,
                    active_profile_id: persisted.active_profile_id,
                    profiles: persisted.profiles,
                    custom_actions: persisted.custom_actions,
                };
                validate_state(&state).map_err(|message| invalid(&path, &message))?;
                state
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => ProfilesState::default(),
            Err(error) => {
                return Err(DataError::Io {
                    action: "read shared profiles",
                    path: path.display().to_string(),
                    source: error,
                });
            }
        };
        Ok(Self {
            path,
            state: Mutex::new(state),
            validator: Mutex::new(None),
        })
    }

    /// Install the runtime compiler-backed validator. It runs for every commit
    /// against the complete next state before persistence.
    pub fn set_validator(&self, validator: StateValidator) {
        *self
            .validator
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(validator);
    }

    /// Path of the backing JSON file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Snapshot of the current shared state.
    #[must_use]
    pub fn state(&self) -> ProfilesState {
        self.lock().clone()
    }

    /// Snapshot of just the app-authored custom actions. Cheaper than
    /// [`state`](Self::state) when only the action set is needed (catalog
    /// reconciliation on profile mutations).
    #[must_use]
    pub fn custom_actions(&self) -> Vec<streamdeck_protocol::CustomAction> {
        self.lock().custom_actions.clone()
    }

    /// Whether the server has shared profiles (revision > 0, non-empty).
    #[must_use]
    pub fn is_initialized(&self) -> bool {
        self.state().is_initialized()
    }

    /// Seed a brand-new data directory with one empty `Home` profile.
    ///
    /// This makes a fresh server self-contained and prevents the first client
    /// from silently uploading its cached pages/actions. Existing initialized
    /// servers (including upgraded installations) are left untouched.
    ///
    /// # Errors
    ///
    /// Returns a validation or persistence error if the default profile cannot
    /// be written. A corrupt existing file is reported by [`Self::load`], not
    /// overwritten here.
    pub fn ensure_default_profile(&self) -> Result<ProfileChange, ProfileOpError> {
        let mut guard = self.lock();
        if guard.is_initialized() {
            return Ok(unchanged(guard.clone()));
        }
        let name = ProfileName::new("Home").map_err(|error| {
            ProfileOpError::Invalid(format!("invalid default profile name: {error}"))
        })?;
        let layout = GridLayout::new(5, 3).map_err(|error| {
            ProfileOpError::Invalid(format!("invalid default profile layout: {error}"))
        })?;
        let profile = Profile::new(name, layout);
        let next = ProfilesState {
            revision: 1,
            active_profile_id: Some(profile.id),
            profiles: vec![profile],
            custom_actions: Vec::new(),
        };
        self.commit(&mut guard, next, 1, 0, true)
    }

    fn lock(&self) -> MutexGuard<'_, ProfilesState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Create or replace one profile (upsert).
    ///
    /// The first profile also becomes active when no active profile is set.
    pub fn save(&self, profile: Profile) -> Result<ProfileChange, ProfileOpError> {
        let profile = profile.sorted();
        profile
            .validate()
            .map_err(|error| ProfileOpError::Invalid(format!("invalid profile: {error}")))?;
        let mut guard = self.lock();
        let mut next = guard.clone();
        if let Some(existing) = next
            .profiles
            .iter_mut()
            .find(|existing| existing.id == profile.id)
        {
            *existing = profile.clone();
        } else {
            if next.profiles.len() >= MAX_PROFILES_PER_BUNDLE {
                return Err(ProfileOpError::Invalid(format!(
                    "cannot add profile: the limit of {MAX_PROFILES_PER_BUNDLE} profiles has been reached"
                )));
            }
            next.profiles.push(profile.clone());
        }
        if next.active_profile_id.is_none() {
            next.active_profile_id = Some(profile.id);
        }
        next.revision = next.revision.saturating_add(1);
        self.commit(&mut guard, next, 0, 0, true)
    }

    /// Delete one profile. The final remaining profile cannot be deleted.
    pub fn delete(&self, profile_id: ProfileId) -> Result<ProfileChange, ProfileOpError> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        let Some(index) = next
            .profiles
            .iter()
            .position(|profile| profile.id == profile_id)
        else {
            return Err(ProfileOpError::Invalid(format!(
                "profile {profile_id} was not found"
            )));
        };
        if next.profiles.len() <= 1 {
            return Err(ProfileOpError::Invalid(
                "the last profile cannot be deleted".to_owned(),
            ));
        }
        next.profiles.remove(index);
        if next.active_profile_id == Some(profile_id) {
            next.active_profile_id = next.profiles.first().map(|profile| profile.id);
        }
        next.revision = next.revision.saturating_add(1);
        self.commit(&mut guard, next, 0, 0, true)
    }

    /// Select the shared active profile. Re-selecting the current active
    /// profile is an idempotent no-op (no revision bump, no broadcast).
    pub fn activate(&self, profile_id: ProfileId) -> Result<ProfileChange, ProfileOpError> {
        let mut guard = self.lock();
        if guard.active_profile_id == Some(profile_id) {
            return Ok(unchanged(guard.clone()));
        }
        if !guard
            .profiles
            .iter()
            .any(|profile| profile.id == profile_id)
        {
            return Err(ProfileOpError::Invalid(format!(
                "profile {profile_id} was not found"
            )));
        }
        let mut next = guard.clone();
        next.active_profile_id = Some(profile_id);
        next.revision = next.revision.saturating_add(1);
        self.commit(&mut guard, next, 0, 0, true)
    }

    /// Merge or replace the shared set from a portable bundle.
    ///
    /// The current active profile is kept when it still exists, otherwise the
    /// first profile becomes active.
    pub fn import(
        &self,
        bundle: &ProfileBundle,
        mode: ProfileImportMode,
    ) -> Result<ProfileChange, ProfileOpError> {
        let encoded = serde_json::to_vec(bundle)
            .map_err(|error| ProfileOpError::Invalid(format!("invalid bundle: {error}")))?;
        if encoded.len() > MAX_PROFILE_BUNDLE_BYTES {
            return Err(ProfileOpError::Invalid(format!(
                "profile bundle is too large ({} bytes; maximum {MAX_PROFILE_BUNDLE_BYTES})",
                encoded.len()
            )));
        }
        bundle
            .validate()
            .map_err(|error| ProfileOpError::Invalid(format!("invalid bundle: {error}")))?;
        let mut guard = self.lock();
        let current = guard.clone();
        let (profiles, added, replaced) = match mode {
            ProfileImportMode::Replace => {
                if bundle.profiles.is_empty() {
                    return Err(ProfileOpError::Invalid(
                        "replace import must contain at least one profile".to_owned(),
                    ));
                }
                let replaced = current
                    .profiles
                    .iter()
                    .filter(|existing| {
                        bundle
                            .profiles
                            .iter()
                            .any(|profile| profile.id == existing.id)
                    })
                    .count();
                let added = bundle.profiles.len().saturating_sub(replaced);
                (
                    bundle
                        .profiles
                        .iter()
                        .cloned()
                        .map(Profile::sorted)
                        .collect(),
                    added,
                    replaced,
                )
            }
            ProfileImportMode::Merge => {
                let mut next = current.profiles.clone();
                let mut added = 0usize;
                let mut replaced = 0usize;
                for imported in &bundle.profiles {
                    if let Some(existing) =
                        next.iter_mut().find(|existing| existing.id == imported.id)
                    {
                        *existing = imported.clone().sorted();
                        replaced += 1;
                    } else {
                        if next.len() >= MAX_PROFILES_PER_BUNDLE {
                            return Err(ProfileOpError::Invalid(format!(
                                "cannot import profile: the limit of {MAX_PROFILES_PER_BUNDLE} profiles has been reached"
                            )));
                        }
                        next.push(imported.clone().sorted());
                        added += 1;
                    }
                }
                (next, added, replaced)
            }
        };
        let mut next = current;
        next.profiles = profiles;
        next.custom_actions = match mode {
            ProfileImportMode::Replace => bundle.custom_actions.clone(),
            ProfileImportMode::Merge => {
                let mut merged = next.custom_actions;
                for imported in &bundle.custom_actions {
                    if let Some(existing) = merged.iter_mut().find(|a| a.id == imported.id) {
                        *existing = imported.clone();
                    } else {
                        if merged.len() >= MAX_CUSTOM_ACTIONS {
                            return Err(ProfileOpError::Invalid(format!(
                                "cannot import custom action: the limit of {MAX_CUSTOM_ACTIONS} has been reached"
                            )));
                        }
                        merged.push(imported.clone());
                    }
                }
                merged
            }
        };
        let active_valid = next
            .active_profile_id
            .is_some_and(|id| next.profiles.iter().any(|profile| profile.id == id));
        if !active_valid {
            next.active_profile_id = next.profiles.first().map(|profile| profile.id);
        }
        next.revision = next.revision.saturating_add(1);
        self.commit(
            &mut guard,
            next,
            saturating_u32(added),
            saturating_u32(replaced),
            true,
        )
    }

    /// Create or replace one app-authored action in the shared state.
    pub fn save_custom_action(
        &self,
        action: CustomAction,
    ) -> Result<ProfileChange, ProfileOpError> {
        action
            .validate()
            .map_err(|error| ProfileOpError::Invalid(format!("invalid custom action: {error}")))?;
        let mut guard = self.lock();
        let mut next = guard.clone();
        if let Some(existing) = next
            .custom_actions
            .iter_mut()
            .find(|existing| existing.id == action.id)
        {
            *existing = action;
        } else {
            if next.custom_actions.len() >= MAX_CUSTOM_ACTIONS {
                return Err(ProfileOpError::Invalid(format!(
                    "cannot add custom action: the limit of {MAX_CUSTOM_ACTIONS} has been reached"
                )));
            }
            next.custom_actions.push(action);
        }
        next.revision = next.revision.saturating_add(1);
        self.commit(&mut guard, next, 0, 0, true)
    }

    /// Remove one app-authored action. Keys bound to it become unavailable.
    pub fn delete_custom_action(
        &self,
        action_id: &ActionId,
    ) -> Result<ProfileChange, ProfileOpError> {
        let mut guard = self.lock();
        let mut next = guard.clone();
        let Some(index) = next
            .custom_actions
            .iter()
            .position(|action| &action.id == action_id)
        else {
            return Err(ProfileOpError::Invalid(format!(
                "custom action {action_id} was not found"
            )));
        };
        next.custom_actions.remove(index);
        next.revision = next.revision.saturating_add(1);
        self.commit(&mut guard, next, 0, 0, true)
    }

    /// One-time seed for an uninitialized server.
    ///
    /// Returns the current state and `changed = false` when the server is
    /// already initialized, so concurrent first clients converge on whichever
    /// seed landed first.
    pub fn bootstrap(
        &self,
        profiles: Vec<Profile>,
        active_profile_id: Option<ProfileId>,
        custom_actions: Vec<CustomAction>,
    ) -> Result<ProfileChange, ProfileOpError> {
        let mut guard = self.lock();
        let current = guard.clone();
        if current.is_initialized() {
            return Ok(unchanged(current));
        }
        if profiles.is_empty() {
            return Err(ProfileOpError::Invalid(
                "bootstrap requires at least one profile".to_owned(),
            ));
        }
        let profiles: Vec<Profile> = profiles.into_iter().map(Profile::sorted).collect();
        let bundle =
            ProfileBundle::new(profiles.clone(), None).with_custom_actions(custom_actions.clone());
        bundle
            .validate()
            .map_err(|error| ProfileOpError::Invalid(format!("invalid profiles: {error}")))?;
        let active = active_profile_id
            .filter(|id| profiles.iter().any(|profile| profile.id == *id))
            .or_else(|| profiles.first().map(|profile| profile.id));
        let added = saturating_u32(profiles.len());
        let next = ProfilesState {
            revision: 1,
            active_profile_id: active,
            profiles,
            custom_actions,
        };
        self.commit(&mut guard, next, added, 0, true)
    }

    fn commit(
        &self,
        guard: &mut MutexGuard<'_, ProfilesState>,
        next: ProfilesState,
        added: u32,
        replaced: u32,
        changed: bool,
    ) -> Result<ProfileChange, ProfileOpError> {
        validate_state(&next)?;
        if let Some(validator) = self
            .validator
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
        {
            validator(&next).map_err(ProfileOpError::Invalid)?;
        }
        let persisted = PersistedProfiles {
            revision: next.revision,
            active_profile_id: next.active_profile_id,
            profiles: next.profiles.clone(),
            custom_actions: next.custom_actions.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&persisted)
            .map_err(|error| ProfileOpError::Invalid(format!("invalid profiles: {error}")))?;
        bytes.push(b'\n');
        write_atomic(&self.path, &bytes, false)?;
        **guard = next.clone();
        Ok(ProfileChange {
            state: next,
            changed,
            added,
            replaced,
        })
    }
}

fn unchanged(state: ProfilesState) -> ProfileChange {
    ProfileChange {
        state,
        changed: false,
        added: 0,
        replaced: 0,
    }
}

fn saturating_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn validate_state(state: &ProfilesState) -> Result<(), ProfileOpError> {
    if state.profiles.is_empty() {
        return Err(ProfileOpError::Invalid(
            "the shared profile set cannot be empty".to_owned(),
        ));
    }
    if state.revision == 0 {
        return Err(ProfileOpError::Invalid(
            "an initialized shared profile set must have revision >= 1".to_owned(),
        ));
    }
    let bundle = ProfileBundle::new(state.profiles.clone(), None)
        .with_custom_actions(state.custom_actions.clone());
    bundle
        .validate()
        .map_err(|error| ProfileOpError::Invalid(format!("invalid shared profiles: {error}")))?;
    let encoded = serde_json::to_vec(&bundle)
        .map_err(|error| ProfileOpError::Invalid(format!("invalid shared profiles: {error}")))?;
    if encoded.len() > MAX_PROFILE_BUNDLE_BYTES {
        return Err(ProfileOpError::Invalid(format!(
            "shared profile set is too large ({} bytes; maximum {MAX_PROFILE_BUNDLE_BYTES})",
            encoded.len()
        )));
    }
    if let Some(active) = state.active_profile_id
        && !state.profiles.iter().any(|profile| profile.id == active)
    {
        return Err(ProfileOpError::Invalid(format!(
            "active profile {active} is not in the shared profile set"
        )));
    }
    Ok(())
}

fn invalid(path: &Path, message: &impl ToString) -> DataError {
    DataError::InvalidFile {
        kind: "shared profiles",
        path: path.display().to_string(),
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use streamdeck_protocol::{GridLayout, KeyBinding, ProfileName, SlotIndex};

    fn temp_path(label: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "streamdeck-shared-profiles-{label}-{}",
                uuid::Uuid::new_v4()
            ))
            .join(SHARED_PROFILES_FILE)
    }

    fn profile(name: &str) -> Profile {
        Profile::new(ProfileName::new(name).expect("name"), GridLayout::KEYS_15)
    }

    fn profile_with_key(name: &str) -> Profile {
        let mut profile = profile(name);
        profile.keys.push(KeyBinding {
            slot: SlotIndex::new(0),
            action_id: Some("mic.toggle".parse().expect("action")),
            label: Some("Mic".parse().expect("label")),
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: Default::default(),
            swiper: None,
        });
        profile
    }

    #[test]
    fn fresh_store_gets_one_empty_home_and_existing_profiles_stay_untouched() {
        let path = temp_path("home-default");
        let store = SharedProfiles::load(path.clone()).expect("load");
        assert!(!store.is_initialized());

        let seeded = store.ensure_default_profile().expect("seed Home");
        assert!(seeded.changed);
        assert_eq!(seeded.added, 1);
        assert_eq!(seeded.state.revision, 1);
        assert_eq!(seeded.state.profiles.len(), 1);
        let home = &seeded.state.profiles[0];
        assert_eq!(home.name.as_str(), "Home");
        assert_eq!((home.layout.columns(), home.layout.rows()), (5, 3));
        assert!(home.keys.is_empty());
        assert!(seeded.state.custom_actions.is_empty());
        assert_eq!(seeded.state.active_profile_id, Some(home.id));

        let reloaded = SharedProfiles::load(path.clone()).expect("reload");
        assert_eq!(reloaded.state(), seeded.state);
        let again = reloaded.ensure_default_profile().expect("idempotent");
        assert!(!again.changed);
        assert_eq!(again.state, seeded.state);

        // An initialized server with its own content is never replaced.
        let other_path = temp_path("existing-custom");
        let other = SharedProfiles::load(other_path).expect("load other");
        let custom = profile_with_key("My deck");
        let before = other
            .bootstrap(vec![custom.clone()], Some(custom.id), Vec::new())
            .expect("seed custom");
        let untouched = other.ensure_default_profile().expect("no-op");
        assert!(!untouched.changed);
        assert_eq!(untouched.state, before.state);
        assert_eq!(untouched.state.profiles[0].name.as_str(), "My deck");
    }

    #[test]
    fn bootstrap_seeds_once_then_is_a_noop() {
        let path = temp_path("bootstrap");
        let store = SharedProfiles::load(path.clone()).expect("load");
        assert!(!store.is_initialized());
        let first = profile("Streaming 15");
        let second = profile("Studio 32");
        let seeded = store
            .bootstrap(
                vec![first.clone(), second.clone()],
                Some(second.id),
                Vec::new(),
            )
            .expect("bootstrap");
        assert!(seeded.changed);
        assert_eq!(seeded.added, 2);
        assert_eq!(seeded.state.revision, 1);
        assert_eq!(seeded.state.active_profile_id, Some(second.id));
        assert!(store.is_initialized());

        // A second bootstrap is a read-only no-op and returns the current state.
        let other = profile("Control 40");
        let again = store
            .bootstrap(vec![other], None, Vec::new())
            .expect("bootstrap again");
        assert!(!again.changed);
        assert_eq!(again.state, seeded.state);
        assert_eq!(again.added, 0);
        assert_eq!(store.state().profiles.len(), 2);

        // Seed survives reload.
        let reloaded = SharedProfiles::load(path).expect("reload");
        assert_eq!(reloaded.state(), seeded.state);
    }

    #[test]
    fn save_upserts_validates_and_sets_first_active() {
        let path = temp_path("save");
        let store = SharedProfiles::load(path.clone()).expect("load");
        let seeded = store
            .bootstrap(vec![profile("Streaming 15")], None, Vec::new())
            .expect("bootstrap");
        let active = seeded.state.active_profile_id.expect("active");

        let mut edited = seeded.state.profiles[0].clone();
        // Grow to 5x8 (like the device profile) and add a placeholder key.
        edited.layout = GridLayout::new(5, 8).expect("5x8");
        edited.keys.push(KeyBinding {
            slot: SlotIndex::new(15),
            action_id: None,
            label: Some("Added".parse().expect("label")),
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: Default::default(),
            swiper: None,
        });
        let saved = store.save(edited.clone()).expect("save");
        assert!(saved.changed);
        assert_eq!(saved.state.revision, 2);
        assert_eq!(saved.state.active_profile_id, Some(active));
        assert_eq!(saved.state.profiles[0].keys.len(), 1);

        // A new profile is appended and does not steal the active selection.
        let added = store.save(profile("Studio 32")).expect("add");
        assert_eq!(added.state.profiles.len(), 2);
        assert_eq!(added.state.active_profile_id, Some(active));
        let reloaded = SharedProfiles::load(path).expect("reload");
        assert_eq!(reloaded.state(), added.state);

        // Invalid key layout is rejected before any state change.
        let mut bad = profile("Bad");
        bad.keys.push(KeyBinding {
            slot: SlotIndex::new(14),
            action_id: Some("mic.toggle".parse().expect("action")),
            label: None,
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: Default::default(),
            swiper: None,
        });
        bad.layout = GridLayout::new(3, 3).expect("3x3");
        assert!(matches!(
            store.save(bad),
            Err(ProfileOpError::Invalid(message)) if message.contains("outside")
        ));
        assert_eq!(store.state().revision, added.state.revision);
    }

    #[test]
    fn activate_delete_and_last_profile_rules() {
        let path = temp_path("activate-delete");
        let store = SharedProfiles::load(path).expect("load");
        let first = profile("Streaming 15");
        let second = profile("Studio 32");
        store
            .bootstrap(vec![first.clone(), second.clone()], None, Vec::new())
            .expect("seed");

        let activated = store.activate(second.id).expect("activate");
        assert!(activated.changed);
        assert_eq!(activated.state.active_profile_id, Some(second.id));
        let noop = store.activate(second.id).expect("activate no-op");
        assert!(!noop.changed);
        assert_eq!(noop.state.revision, activated.state.revision);

        let deleted = store.delete(second.id).expect("delete active");
        assert_eq!(deleted.state.profiles.len(), 1);
        assert_eq!(deleted.state.active_profile_id, Some(first.id));
        assert!(matches!(
            store.delete(first.id),
            Err(ProfileOpError::Invalid(message)) if message.contains("last profile")
        ));
        assert!(matches!(
            store.delete(ProfileId::new()),
            Err(ProfileOpError::Invalid(message)) if message.contains("not found")
        ));
        assert!(matches!(
            store.activate(ProfileId::new()),
            Err(ProfileOpError::Invalid(message)) if message.contains("not found")
        ));
    }

    #[test]
    fn import_merge_and_replace_report_counts_and_preserve_active() {
        let path = temp_path("import");
        let store = SharedProfiles::load(path).expect("load");
        let base = profile_with_key("Streaming 15");
        let other = profile("Studio 32");
        store
            .bootstrap(vec![base.clone(), other.clone()], Some(base.id), Vec::new())
            .expect("seed");

        // Merge replaces by ID and appends new IDs.
        let mut replacement = base.clone();
        replacement.keys[0].label = Some("Mic 2".parse().expect("label"));
        let new = profile("Control 40");
        let bundle = ProfileBundle::new(vec![replacement.clone(), new.clone()], None);
        let merged = store
            .import(&bundle, ProfileImportMode::Merge)
            .expect("merge");
        assert_eq!(merged.added, 1);
        assert_eq!(merged.replaced, 1);
        assert_eq!(merged.state.profiles.len(), 3);
        assert_eq!(merged.state.active_profile_id, Some(base.id));
        assert_eq!(
            merged
                .state
                .profiles
                .iter()
                .find(|profile| profile.id == replacement.id)
                .map(|profile| &profile.keys[0].label),
            Some(&replacement.keys[0].label)
        );

        // Replace swaps the set; active falls back to the first imported profile.
        let fresh = profile("Fresh");
        let replaced = store
            .import(
                &ProfileBundle::new(vec![fresh.clone()], None),
                ProfileImportMode::Replace,
            )
            .expect("replace");
        assert_eq!(replaced.state.profiles.len(), 1);
        assert_eq!(replaced.state.active_profile_id, Some(fresh.id));
        assert!(matches!(
            store.import(
                &ProfileBundle::new(Vec::new(), None),
                ProfileImportMode::Replace
            ),
            Err(ProfileOpError::Invalid(message)) if message.contains("at least one")
        ));
        assert_eq!(store.state(), replaced.state);
    }

    #[test]
    fn corrupt_or_inconsistent_files_are_reported() {
        let dir = std::env::temp_dir().join(format!(
            "streamdeck-shared-profiles-corrupt-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(SHARED_PROFILES_FILE);

        fs::write(&path, "{not json").expect("write");
        assert!(matches!(
            SharedProfiles::load(path.clone()),
            Err(DataError::InvalidFile { .. })
        ));

        // Active profile that is not in the set is rejected.
        let profile = profile("Streaming 15");
        let persisted = PersistedProfiles {
            revision: 1,
            active_profile_id: Some(ProfileId::new()),
            profiles: vec![profile],
            custom_actions: Vec::new(),
        };
        fs::write(&path, serde_json::to_vec(&persisted).expect("json")).expect("write");
        assert!(matches!(
            SharedProfiles::load(path),
            Err(DataError::InvalidFile { .. })
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_shared_set_file_is_rejected() {
        let dir = std::env::temp_dir().join(format!(
            "streamdeck-shared-profiles-empty-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(SHARED_PROFILES_FILE);
        fs::write(&path, "{\"revision\":0,\"profiles\":[]}").expect("write");
        assert!(matches!(
            SharedProfiles::load(path),
            Err(DataError::InvalidFile { .. })
        ));
        let _ = fs::remove_dir_all(dir);
    }
}
