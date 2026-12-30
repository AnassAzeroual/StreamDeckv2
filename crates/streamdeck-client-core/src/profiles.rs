//! Portable profile store: local persistence of [`ProfileBundle`] plus import,
//! export, preset seeding, and atomic writes.
//!
//! The on-disk `profiles.json` is the same schema as export files, so backup,
//! import, and local state are lossless. All import validation is
//! all-or-nothing: a malformed or oversized bundle leaves the store unchanged.

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use streamdeck_protocol::{
    CustomAction, GridLayout, MAX_CUSTOM_ACTIONS, Profile, ProfileBundle, ProfileBundleError,
    ProfileError, ProfileId, ProfileName,
    profile::{MAX_PROFILE_BUNDLE_BYTES, MAX_PROFILES_PER_BUNDLE},
};
use thiserror::Error;

use crate::storage::write_atomic;

/// One-time offer created when a fresh server's default Home replaces richer
/// cached pages from an older PC. It is never uploaded automatically.
pub const IMPORT_OFFER_FILE: &str = "profiles.import-offer.json";

/// How an imported bundle is applied to the local store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Replace profiles with matching IDs, append new ones, keep the rest.
    Merge,
    /// Replace the complete local profile set (requires confirmation in the UI).
    Replace,
}

/// Outcome of a successful import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportReport {
    /// Mode that was applied.
    pub mode: ImportMode,
    /// Number of newly added profiles.
    pub added: usize,
    /// Number of profiles replaced by ID.
    pub replaced: usize,
    /// Total profiles in the store after the import.
    pub total: usize,
    /// Profile IDs in the store after the import, in store order.
    pub profile_ids: Vec<ProfileId>,
}

/// Errors from the profile store.
#[derive(Debug, Error)]
pub enum ProfileStoreError {
    /// Filesystem failure.
    #[error("profile store I/O error: {0}")]
    Io(#[from] io::Error),
    /// The stored `profiles.json` is corrupt.
    #[error("profiles.json is corrupt: {0}")]
    Corrupt(String),
    /// Bundle schema/validation failure (import or export).
    #[error(transparent)]
    Bundle(#[from] ProfileBundleError),
    /// Cross-field profile validation failure.
    #[error(transparent)]
    Validation(#[from] ProfileError),
    /// Unknown profile ID.
    #[error("profile {0} not found")]
    NotFound(ProfileId),
    /// Duplicate profile ID on save/create.
    #[error("profile {0} already exists")]
    AlreadyExists(ProfileId),
    /// A bundle would exceed the maximum profile count.
    #[error("profile limit of {max} reached")]
    LimitExceeded {
        /// Maximum profiles in one bundle.
        max: usize,
    },
    /// Replace import contained zero profiles.
    #[error("replace import must contain at least one profile")]
    EmptyReplace,
    /// Imported bundle is larger than the 2 MiB cap.
    #[error("profile bundle exceeds the {max}-byte limit")]
    TooLarge {
        /// Maximum accepted bytes.
        max: usize,
    },
    /// A field failed validation while creating/saving.
    #[error("invalid profile field: {0}")]
    InvalidField(String),
}

/// Starter profile bundle bundled with the client. This is a copy of the
/// repository-root `config/profiles/starter.json` (empty 15/32/40 layout presets,
/// no demo bindings), embedded so first launch works offline on Android. IDs
/// match the root starter so importing it merges (replaces) rather than
/// duplicates.
const STARTER_PROFILES_JSON: &str = include_str!("../starter_profiles.json");

/// Load the bundled starter profiles (15/32/40-key presets). If the embedded
/// bundle were ever invalid, fall back to a single empty 15-key profile so the
/// store still opens; a unit test guards the bundled file.
#[allow(clippy::expect_used)] // Hard-coded fallback name is a compile-time literal.
fn seed_profiles() -> Vec<Profile> {
    match ProfileBundle::from_json(STARTER_PROFILES_JSON) {
        Ok(bundle) => bundle.profiles,
        Err(error) => {
            tracing::error!(%error, "bundled starter profiles are invalid; using an empty preset");
            vec![Profile::new(
                ProfileName::new("Streaming 15").expect("hard-coded fallback name is valid"),
                GridLayout::KEYS_15,
            )]
        }
    }
}
/// Persistent store for the local shared-deck cache.
#[derive(Debug)]
pub struct ProfileStore {
    data_dir: PathBuf,
    profiles: Vec<Profile>,
    custom_actions: Vec<CustomAction>,
}

impl ProfileStore {
    /// Open the store in `data_dir`, seeding the three starter presets when
    /// `profiles.json` does not exist yet.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError`] when an existing file is corrupt or cannot
    /// be read/written.
    pub fn open(data_dir: impl Into<PathBuf>) -> Result<Self, ProfileStoreError> {
        let data_dir = data_dir.into();
        fs::create_dir_all(&data_dir)?;
        let path = data_dir.join("profiles.json");

        if path.exists() {
            let bytes = fs::read(&path)?;
            if bytes.len() > MAX_PROFILE_BUNDLE_BYTES {
                return Err(ProfileStoreError::TooLarge {
                    max: MAX_PROFILE_BUNDLE_BYTES,
                });
            }
            let json = String::from_utf8(bytes)
                .map_err(|error| ProfileStoreError::Corrupt(error.to_string()))?;
            let bundle = ProfileBundle::from_json(&json)
                .map_err(|error| ProfileStoreError::Corrupt(error.to_string()))?;
            Ok(Self {
                data_dir,
                profiles: bundle.profiles,
                custom_actions: bundle.custom_actions,
            })
        } else {
            let profiles = seed_profiles();
            let store = Self {
                data_dir,
                profiles,
                custom_actions: Vec::new(),
            };
            store.persist()?;
            Ok(store)
        }
    }

    /// All profiles in store order.
    #[must_use]
    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    /// App-authored actions/scripts in the local cache (synced from the server).
    #[must_use]
    pub fn custom_actions(&self) -> &[CustomAction] {
        &self.custom_actions
    }

    /// Look up one profile.
    #[must_use]
    pub fn get(&self, id: ProfileId) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }

    /// Path to the persisted profile bundle.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.data_dir.join("profiles.json")
    }

    /// Save older cached pages/actions as an explicit one-time import offer.
    ///
    /// The original `profiles.json` is still replaced by the new server's
    /// authoritative state afterwards; this separate bundle stays available
    /// until the user imports it or dismisses the offer.
    ///
    /// # Errors
    ///
    /// Returns a bundle validation or file write error.
    pub fn save_import_offer(
        &self,
        profiles: &[Profile],
        custom_actions: &[CustomAction],
    ) -> Result<(), ProfileStoreError> {
        if profiles.is_empty() {
            return Err(ProfileStoreError::EmptyReplace);
        }
        let bundle = Self::build_bundle(profiles, custom_actions, true)?;
        let json = serde_json::to_string_pretty(&bundle)
            .map_err(|error| ProfileStoreError::Corrupt(error.to_string()))?;
        write_atomic(&self.import_offer_path(), json.as_bytes())?;
        Ok(())
    }

    /// Location of the one-time import offer bundle.
    #[must_use]
    pub fn import_offer_path(&self) -> PathBuf {
        self.data_dir.join(IMPORT_OFFER_FILE)
    }

    /// JSON for the pending import offer, if one exists
    /// (or `None` when it was imported/dismissed or cannot be read).
    #[must_use]
    pub fn pending_import_offer_json(&self) -> Option<String> {
        fs::read_to_string(self.import_offer_path())
            .ok()
            .filter(|json| !json.trim().is_empty())
    }

    /// Delete the pending import offer. Importing or dismissing it both end
    /// the offer; a missing file is treated as already dismissed.
    ///
    /// # Errors
    ///
    /// Returns a filesystem error other than "not found".
    pub fn clear_import_offer(&self) -> Result<(), ProfileStoreError> {
        match fs::remove_file(self.import_offer_path()) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    fn build_bundle(
        profiles: &[Profile],
        custom_actions: &[CustomAction],
        exported: bool,
    ) -> Result<ProfileBundle, ProfileStoreError> {
        let mut bundle = ProfileBundle::new(
            profiles.to_vec(),
            Some(env!("CARGO_PKG_VERSION").to_owned()),
        )
        .with_custom_actions(custom_actions.to_vec());
        if !exported {
            bundle.exported_at_ms = None;
        }
        bundle.validate()?;
        Ok(bundle)
    }

    fn persist_profiles(&mut self, profiles: Vec<Profile>) -> Result<(), ProfileStoreError> {
        self.persist_state(profiles, self.custom_actions.clone())
    }

    fn persist_state(
        &mut self,
        profiles: Vec<Profile>,
        custom_actions: Vec<CustomAction>,
    ) -> Result<(), ProfileStoreError> {
        let bundle = Self::build_bundle(&profiles, &custom_actions, false)?;
        let json = serde_json::to_string_pretty(&bundle)
            .map_err(|error| ProfileStoreError::Corrupt(error.to_string()))?;
        write_atomic(&self.path(), json.as_bytes())?;
        self.profiles = profiles;
        self.custom_actions = custom_actions;
        Ok(())
    }

    fn persist(&self) -> Result<(), ProfileStoreError> {
        let bundle = Self::build_bundle(&self.profiles, &self.custom_actions, false)?;
        let json = serde_json::to_string_pretty(&bundle)
            .map_err(|error| ProfileStoreError::Corrupt(error.to_string()))?;
        write_atomic(&self.path(), json.as_bytes())?;
        Ok(())
    }

    /// Create a new empty profile and persist it.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError`] for an invalid name/layout, the 100-profile
    /// limit, or a write failure.
    pub fn create(
        &mut self,
        name: ProfileName,
        layout: GridLayout,
    ) -> Result<Profile, ProfileStoreError> {
        if self.profiles.len() >= MAX_PROFILES_PER_BUNDLE {
            return Err(ProfileStoreError::LimitExceeded {
                max: MAX_PROFILES_PER_BUNDLE,
            });
        }
        let profile = Profile::new(name, layout);
        profile.validate()?;
        let mut next = self.profiles.clone();
        next.push(profile.clone());
        self.persist_profiles(next)?;
        Ok(profile)
    }

    /// Validate and save an edited profile (must already exist).
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError::NotFound`] for an unknown ID, validation
    /// errors, or a write failure.
    pub fn save(&mut self, profile: Profile) -> Result<Profile, ProfileStoreError> {
        profile.validate()?;
        let index = self
            .profiles
            .iter()
            .position(|existing| existing.id == profile.id)
            .ok_or(ProfileStoreError::NotFound(profile.id))?;
        let mut next = self.profiles.clone();
        next[index] = profile.sorted();
        self.persist_profiles(next)?;
        Ok(self.profiles[index].clone())
    }

    /// Delete a profile. The final remaining profile cannot be deleted.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError::NotFound`], [`ProfileStoreError::LastProfile`]
    /// (via [`ProfileStoreError::InvalidField`]), or a write failure.
    pub fn delete(&mut self, id: ProfileId) -> Result<Profile, ProfileStoreError> {
        let index = self
            .profiles
            .iter()
            .position(|profile| profile.id == id)
            .ok_or(ProfileStoreError::NotFound(id))?;
        if self.profiles.len() <= 1 {
            return Err(ProfileStoreError::InvalidField(
                "the last profile cannot be deleted".to_owned(),
            ));
        }
        let mut next = self.profiles.clone();
        let removed = next.remove(index);
        self.persist_profiles(next)?;
        Ok(removed)
    }

    /// Import a bundle from JSON. Validation is all-or-nothing; a failure never
    /// mutates the store.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError`] for size/schema/validation errors, an empty
    /// replace import, the profile limit, or a write failure.
    pub fn import_json(
        &mut self,
        json: &str,
        mode: ImportMode,
    ) -> Result<ImportReport, ProfileStoreError> {
        if json.len() > MAX_PROFILE_BUNDLE_BYTES {
            return Err(ProfileStoreError::TooLarge {
                max: MAX_PROFILE_BUNDLE_BYTES,
            });
        }
        let bundle = ProfileBundle::from_json(json)?;

        let (next, added, replaced) = match mode {
            ImportMode::Replace => {
                if bundle.profiles.is_empty() {
                    return Err(ProfileStoreError::EmptyReplace);
                }
                let replaced = self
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
                (bundle.profiles.clone(), added, replaced)
            }
            ImportMode::Merge => {
                let mut next = self.profiles.clone();
                let mut added = 0usize;
                let mut replaced = 0usize;
                let mut index: BTreeMap<ProfileId, usize> = next
                    .iter()
                    .enumerate()
                    .map(|(position, profile)| (profile.id, position))
                    .collect();
                for imported in &bundle.profiles {
                    if let Some(&position) = index.get(&imported.id) {
                        next[position] = imported.clone().sorted();
                        replaced += 1;
                    } else {
                        if next.len() >= MAX_PROFILES_PER_BUNDLE {
                            return Err(ProfileStoreError::LimitExceeded {
                                max: MAX_PROFILES_PER_BUNDLE,
                            });
                        }
                        index.insert(imported.id, next.len());
                        next.push(imported.clone().sorted());
                        added += 1;
                    }
                }
                (next, added, replaced)
            }
        };

        // Merge/replace custom actions with the same mode. Replace removes
        // cached actions not in the bundle; merge upserts by ID.
        let next_custom = match mode {
            ImportMode::Replace => bundle.custom_actions.clone(),
            ImportMode::Merge => {
                let mut merged = self.custom_actions.clone();
                for imported in &bundle.custom_actions {
                    if let Some(existing) = merged.iter_mut().find(|a| a.id == imported.id) {
                        *existing = imported.clone();
                    } else {
                        if merged.len() >= MAX_CUSTOM_ACTIONS {
                            return Err(ProfileStoreError::InvalidField(format!(
                                "custom action limit of {MAX_CUSTOM_ACTIONS} reached"
                            )));
                        }
                        merged.push(imported.clone());
                    }
                }
                merged
            }
        };

        // Validate the complete resulting set before touching disk/memory.
        if next.len() > MAX_PROFILES_PER_BUNDLE {
            return Err(ProfileStoreError::LimitExceeded {
                max: MAX_PROFILES_PER_BUNDLE,
            });
        }
        let check = Self::build_bundle(&next, &next_custom, false)?;
        check.validate()?;

        self.persist_state(next, next_custom)?;
        Ok(ImportReport {
            mode,
            added,
            replaced,
            total: self.profiles.len(),
            profile_ids: self.profiles.iter().map(|profile| profile.id).collect(),
        })
    }

    /// Replace the complete local profile set with an authoritative server set.
    ///
    /// Used when shared profiles arrive from the server (initial sync, live
    /// updates, bootstrap reply, RPC reply). Validation is all-or-nothing; the
    /// local file is updated atomically and only then is memory replaced.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError`] for an empty set, schema/validation errors,
    /// the profile limit, or a write failure.
    pub fn replace_all(
        &mut self,
        profiles: Vec<Profile>,
        custom_actions: Vec<CustomAction>,
    ) -> Result<(), ProfileStoreError> {
        if profiles.is_empty() {
            return Err(ProfileStoreError::EmptyReplace);
        }
        let normalized: Vec<Profile> = profiles.into_iter().map(Profile::sorted).collect();
        let check = Self::build_bundle(&normalized, &custom_actions, false)?;
        check.validate()?;
        self.persist_state(normalized, custom_actions)?;
        Ok(())
    }

    /// Export profiles and custom actions as one deterministic, pretty JSON
    /// bundle. The exported file contains inline script source, so an import on
    /// another server restores runnable actions without external script files.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileStoreError`] if serialization/validation fails.
    pub fn export_json(&self) -> Result<String, ProfileStoreError> {
        let bundle = Self::build_bundle(&self.profiles, &self.custom_actions, true)?;
        Ok(bundle.to_json_pretty()?)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use streamdeck_protocol::{
        ActionId, ColorHex, GridLayout, IconName, KeyBinding, KeyLabel, PROFILE_SCHEMA_VERSION,
        ProfileBundle, ProfileName, SlotIndex,
    };
    use uuid::Uuid;

    fn temp_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("streamdeck-profiles-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sample_bundle_json() -> String {
        let mut profile = Profile::new(
            ProfileName::new("Imported Profile").expect("name"),
            GridLayout::KEYS_15,
        );
        profile.keys.push(KeyBinding {
            slot: SlotIndex::new(0),
            action_id: Some(ActionId::new("mic.toggle").expect("action")),
            label: Some(KeyLabel::new("Imported Mic").expect("label")),
            icon: Some(IconName::Mic),
            color: Some(ColorHex::new("#38bdf8").expect("color")),

            appearance: None,
            placement: None,
            role: Default::default(),
            swiper: None,
        });
        ProfileBundle::new(vec![profile.sorted()], Some("test".to_owned()))
            .to_json_pretty()
            .expect("bundle json")
    }

    #[test]
    fn first_open_seeds_three_presets_and_persists() {
        let dir = temp_dir("seed");
        let store = ProfileStore::open(&dir).expect("open store");
        let names: Vec<&str> = store.profiles().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Streaming 15", "Studio 32", "Control 40"]);
        let layouts: Vec<(u8, u8)> = store
            .profiles()
            .iter()
            .map(|p| (p.layout.columns(), p.layout.rows()))
            .collect();
        assert_eq!(layouts, vec![(3, 5), (4, 8), (5, 8)]);
        for profile in store.profiles() {
            profile.validate().expect("seed profile is valid");
        }
        assert!(store.path().exists());

        let reopened = ProfileStore::open(&dir).expect("reopen store");
        assert_eq!(reopened.profiles(), store.profiles());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn create_save_delete_round_trip() {
        let dir = temp_dir("crud");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let profile = store
            .create(
                ProfileName::new("Custom 3x3").expect("name"),
                GridLayout::new(3, 3).expect("layout"),
            )
            .expect("create");
        assert_eq!(store.profiles().len(), 4);

        let mut edited = profile.clone();
        edited.keys.push(KeyBinding {
            slot: SlotIndex::new(4),
            action_id: Some(ActionId::new("volume.mute").expect("action")),
            label: None,
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: Default::default(),
            swiper: None,
        });
        let saved = store.save(edited).expect("save");
        assert_eq!(saved.keys.len(), 1);

        let removed = store.delete(profile.id).expect("delete");
        assert_eq!(removed.id, profile.id);
        assert_eq!(store.profiles().len(), 3);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cannot_delete_last_profile() {
        let dir = temp_dir("last");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let removed: Vec<ProfileId> = store.profiles().iter().map(|p| p.id).collect();
        store.delete(removed[0]).expect("delete 1");
        store.delete(removed[1]).expect("delete 2");
        let error = store
            .delete(removed[2])
            .expect_err("last profile protected");
        assert!(matches!(error, ProfileStoreError::InvalidField(_)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replace_all_swaps_the_set_and_persists() {
        let dir = temp_dir("replace-all");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let mut profile = store.profiles()[0].clone();
        profile.name = ProfileName::new("Synced").expect("name");
        store
            .replace_all(vec![profile.clone()], Vec::new())
            .expect("replace all");
        assert_eq!(store.profiles().len(), 1);
        assert_eq!(store.profiles()[0].id, profile.id);
        let reopened = ProfileStore::open(&dir).expect("reopen");
        assert_eq!(reopened.profiles().len(), 1);
        assert_eq!(reopened.profiles()[0].name.as_str(), "Synced");

        let empty: Vec<Profile> = Vec::new();
        assert!(matches!(
            store.replace_all(empty, Vec::new()),
            Err(ProfileStoreError::EmptyReplace)
        ));
        assert_eq!(
            store.profiles().len(),
            1,
            "failed replace leaves store intact"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn merge_import_adds_and_replaces_without_touching_others() {
        let dir = temp_dir("merge");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let before = store.profiles().len();
        let json = sample_bundle_json();
        let report = store.import_json(&json, ImportMode::Merge).expect("merge");
        assert_eq!(report.added, 1);
        assert_eq!(report.replaced, 0);
        assert_eq!(report.total, before + 1);
        assert!(
            store
                .profiles()
                .iter()
                .any(|p| p.name.as_str() == "Imported Profile")
        );

        // Importing the same bundle again replaces by ID rather than duplicating.
        let report = store
            .import_json(&json, ImportMode::Merge)
            .expect("merge again");
        assert_eq!(report.added, 0);
        assert_eq!(report.replaced, 1);
        assert_eq!(report.total, before + 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replace_import_swaps_whole_set_but_rejects_empty() {
        let dir = temp_dir("replace");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let json = sample_bundle_json();
        let report = store
            .import_json(&json, ImportMode::Replace)
            .expect("replace");
        assert_eq!(report.total, 1);
        assert_eq!(store.profiles()[0].name.as_str(), "Imported Profile");

        let empty = ProfileBundle::new(Vec::new(), None)
            .to_json_pretty()
            .expect("empty bundle");
        let error = store
            .import_json(&empty, ImportMode::Replace)
            .expect_err("empty replace");
        assert!(matches!(error, ProfileStoreError::EmptyReplace));
        assert_eq!(store.profiles().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_import_leaves_store_unchanged() {
        let dir = temp_dir("atomic");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let before = store.profiles().to_vec();
        let bad_json = r#"{"format":"streamdeck.profiles","schema_version":1,"profiles":[{"id":"not-a-uuid"}]}"#;
        assert!(store.import_json(bad_json, ImportMode::Replace).is_err());
        assert_eq!(store.profiles(), before);
        let wrong_version = r#"{"format":"streamdeck.profiles","schema_version":99,"profiles":[]}"#;
        assert!(store.import_json(wrong_version, ImportMode::Merge).is_err());
        assert_eq!(store.profiles(), before);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn oversize_import_is_rejected_before_parsing() {
        let dir = temp_dir("oversize");
        let mut store = ProfileStore::open(&dir).expect("open store");
        let huge = "x".repeat(MAX_PROFILE_BUNDLE_BYTES + 1);
        let error = store
            .import_json(&huge, ImportMode::Merge)
            .expect_err("too large");
        assert!(matches!(error, ProfileStoreError::TooLarge { .. }));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn export_round_trips_through_import() {
        let dir = temp_dir("export");
        let store = ProfileStore::open(&dir).expect("open store");
        let exported = store.export_json().expect("export");
        assert!(exported.contains("\"schema_version\": 1"));
        let parsed = ProfileBundle::from_json(&exported).expect("export validates");
        assert_eq!(parsed.profiles.len(), 3);
        assert_eq!(parsed.schema_version, PROFILE_SCHEMA_VERSION);

        let other_dir = temp_dir("export-target");
        let mut other = ProfileStore::open(&other_dir).expect("open other");
        other
            .import_json(&exported, ImportMode::Merge)
            .expect("import");
        assert_eq!(other.profiles(), store.profiles());
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(other_dir);
    }

    #[test]
    fn legacy_import_offer_round_trips_and_clears() {
        let dir = temp_dir("import-offer");
        let store = ProfileStore::open(&dir).expect("open store");
        assert!(store.pending_import_offer_json().is_none());

        store
            .save_import_offer(store.profiles(), &[])
            .expect("save offer");
        let json = store.pending_import_offer_json().expect("offer JSON");
        let bundle = ProfileBundle::from_json(&json).expect("offer is a valid bundle");
        assert_eq!(bundle.profiles.len(), store.profiles().len());
        assert!(store.import_offer_path().exists());

        store.clear_import_offer().expect("clear offer");
        assert!(store.pending_import_offer_json().is_none());
        // Clearing a second time is a harmless no-op.
        store.clear_import_offer().expect("clear missing offer");
        let _ = fs::remove_dir_all(dir);
    }
}
