//! Per-device pairing PINs.
//!
//! The server GUI lets the operator create a labelled "access entry" for each
//! device (for example **My phone** or **Office PC**), each with its own
//! six-digit PIN. When at least one entry exists, the legacy global server PIN
//! / no-PIN pairing mode is bypassed and a client must present one of these
//! device PINs to pair. PINs are stored only as Argon2id PHC hashes; the
//! plaintext is shown once to the operator at creation/rotation.
//!
//! A pairing claims one entry at a time (only one pairing may be pending), and
//! a successful pairing links the presented client ID to the entry. Changing a
//! PIN or deleting an entry clears that link; the caller (runtime/GUI) also
//! revokes the paired token and disconnects the device.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use streamdeck_protocol::{ClientId, ClientPlatform, PairingPin, TimestampMs};
use thiserror::Error;
use uuid::Uuid;

/// File name under the server data directory.
pub const DEVICE_ACCESS_FILE: &str = "device_access.json";

/// Maximum characters in an access-entry label.
pub const MAX_ACCESS_LABEL_CHARS: usize = 48;

#[cfg(test)]
fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

/// Which kind of client an access entry may be used by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedPlatform {
    /// Any client platform.
    #[default]
    Any,
    /// Android or iOS phone/tablet.
    Phone,
    /// Windows, macOS or Linux desktop.
    Pc,
}

impl ExpectedPlatform {
    /// Human-readable label for the UI.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any device",
            Self::Phone => "Phone",
            Self::Pc => "PC",
        }
    }

    /// Whether a client platform is accepted by this access entry.
    #[must_use]
    pub const fn matches(self, platform: ClientPlatform) -> bool {
        match self {
            Self::Any => true,
            Self::Phone => matches!(platform, ClientPlatform::Android | ClientPlatform::Ios),
            Self::Pc => matches!(
                platform,
                ClientPlatform::Windows | ClientPlatform::Macos | ClientPlatform::Linux
            ),
        }
    }
}

/// Whether a pairing using this entry needs approval in the server UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceApproval {
    /// Ask the operator in the server UI (the default).
    #[default]
    AskOnPc,
    /// Issue a token as soon as the PIN matches.
    Auto,
}

/// One persisted device-access entry. Contains only a hash of its PIN.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceAccessEntry {
    /// Stable entry ID.
    pub id: Uuid,
    /// Operator-facing label, e.g. "My phone".
    pub label: String,
    /// Expected client platform family.
    pub expected_platform: ExpectedPlatform,
    /// Pairing approval policy for this entry.
    pub approval: DeviceApproval,
    /// Argon2id PHC string; never the plaintext PIN.
    pub pin_hash: String,
    /// Disabled entries cannot be used to pair.
    pub enabled: bool,
    /// Client linked by the last successful pairing, if any.
    pub paired_client_id: Option<ClientId>,
    /// Name of the linked client at pairing time.
    pub paired_client_name: Option<String>,
    /// Platform label of the linked client.
    pub paired_platform: Option<String>,
    /// App version of the linked client.
    pub paired_app_version: Option<String>,
    /// Time of the last successful pairing.
    pub last_used_at_ms: Option<TimestampMs>,
    /// When the entry was created.
    pub created_at_ms: TimestampMs,
    /// When the entry/PIN was last changed.
    pub updated_at_ms: TimestampMs,
}

/// A successful PIN claim for one pairing attempt.
#[derive(Clone, Debug)]
pub struct DeviceClaim {
    /// Entry matched by the presented PIN.
    pub entry_id: Uuid,
    /// Label to show in the approval prompt.
    pub label: String,
    /// Approval policy of the matched entry.
    pub approval: DeviceApproval,
}

/// Why a device PIN was not accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevicePinFailure {
    /// No device entries exist (legacy pairing is in use).
    Disabled,
    /// A pairing (or approval prompt) is already pending.
    Busy,
    /// The PIN did not match any enabled entry.
    Incorrect {
        /// Attempts remaining before a temporary lockout.
        remaining_attempts: u32,
    },
    /// Too many wrong PINs: retry after this many seconds.
    Locked {
        /// Seconds until another attempt is allowed.
        retry_after_secs: u64,
    },
    /// The PIN belongs to a phone entry but a PC connected (or vice versa).
    PlatformMismatch {
        /// The human-readable expected platform.
        expected: &'static str,
    },
}

/// Error returned by access entry mutations.
#[derive(Debug, Error)]
pub enum AccessError {
    /// A label was empty, too long, or contained control characters.
    #[error("device name must be 1-{MAX_ACCESS_LABEL_CHARS} printable characters")]
    InvalidLabel,
    /// The access entry was not found.
    #[error("device access entry not found")]
    NotFound,
    /// PIN hashing failed.
    #[error("could not hash PIN: {0}")]
    Hash(String),
    /// The device-access file could not be persisted.
    #[error("could not save device access: {0}")]
    Persist(String),
}

#[derive(Debug)]
struct Inner {
    entries: Vec<DeviceAccessEntry>,
    pending: Option<Uuid>,
    failures: u32,
    locked_until_ms: u64,
}

/// In-memory + on-disk device-access store.
#[derive(Debug)]
pub struct DeviceAccessStore {
    path: PathBuf,
    max_attempts: u32,
    lockout: Duration,
    inner: Mutex<Inner>,
}

impl DeviceAccessStore {
    /// Load entries from `path` (an absent file means no device entries).
    ///
    /// `max_attempts` and `lockout` apply to wrong device PIN attempts across
    /// all entries. Entries are validated minimally: duplicate IDs and empty
    /// labels/hashes are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Persist`] if the file exists but cannot be read or
    /// parsed.
    pub fn load(path: PathBuf, max_attempts: u32, lockout: Duration) -> Result<Self, AccessError> {
        let entries: Vec<DeviceAccessEntry> = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|error| AccessError::Persist(format!("{}: {error}", path.display())))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                return Err(AccessError::Persist(format!("{}: {error}", path.display())));
            }
        };
        let mut seen = std::collections::HashSet::new();
        for entry in &entries {
            if entry.label.trim().is_empty()
                || entry.label.chars().count() > MAX_ACCESS_LABEL_CHARS
                || entry.label.chars().any(char::is_control)
            {
                return Err(AccessError::Persist(format!(
                    "{}: invalid device label",
                    path.display()
                )));
            }
            if entry.pin_hash.is_empty() || !seen.insert(entry.id) {
                return Err(AccessError::Persist(format!(
                    "{}: invalid or duplicate access entry",
                    path.display()
                )));
            }
        }
        Ok(Self {
            path,
            max_attempts: max_attempts.max(1),
            lockout,
            inner: Mutex::new(Inner {
                entries,
                pending: None,
                failures: 0,
                locked_until_ms: 0,
            }),
        })
    }

    /// Backing JSON file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether per-device PIN pairing is active (at least one entry exists,
    /// including disabled entries; this prevents falling back to the legacy
    /// global PIN/no-PIN mode once the operator has started using device PINs).
    #[must_use]
    pub fn device_mode(&self) -> bool {
        !self.lock().entries.is_empty()
    }

    /// Number of access entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().entries.len()
    }

    /// Whether there are no access entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether pairing for `platform` is governed by device PIN entries.
    ///
    /// Entries are scoped by their expected device type (or `Any`): a Phone
    /// entry requires a device PIN for Android/iOS clients but leaves PC
    /// clients on the legacy pairing setting, and a PC entry does the inverse.
    /// Disabled entries still count for scoping, so disabling a phone PIN can
    /// never silently fall phones back to the legacy/no-PIN mode.
    #[must_use]
    pub fn requires_device_pin(&self, platform: ClientPlatform) -> bool {
        self.lock()
            .entries
            .iter()
            .any(|entry| entry.expected_platform.matches(platform))
    }

    /// Whether an authenticated token belongs to a device entry that is still
    /// allowed to sign in for `platform`.
    ///
    /// When device-PIN pairing governs a platform, a legacy token that is not
    /// linked to an enabled entry of a matching type must not bypass the PIN.
    #[must_use]
    pub fn allows_device_token(&self, client_id: &ClientId, platform: ClientPlatform) -> bool {
        self.lock().entries.iter().any(|entry| {
            entry.enabled
                && entry.paired_client_id.as_ref() == Some(client_id)
                && entry.expected_platform.matches(platform)
        })
    }

    /// Whether `client_id` is linked to an entry that is currently disabled.
    ///
    /// Disabling an entry also revokes/unlinks the device in the server UI; this
    /// check is defense-in-depth for direct edits and for rejecting an existing
    /// token before any new session can be established.
    #[must_use]
    pub fn client_is_blocked(&self, client_id: &ClientId) -> bool {
        self.lock()
            .entries
            .iter()
            .any(|entry| !entry.enabled && entry.paired_client_id.as_ref() == Some(client_id))
    }

    /// Clone all access entries.
    #[must_use]
    pub fn snapshot(&self) -> Vec<DeviceAccessEntry> {
        self.lock().entries.clone()
    }

    /// Add an access entry. The PIN is hashed before persistence.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid label, hashing failure, or persist
    /// failure (in which case no entry is added).
    pub fn add(
        &self,
        label: &str,
        expected_platform: ExpectedPlatform,
        approval: DeviceApproval,
        pin: &PairingPin,
    ) -> Result<DeviceAccessEntry, AccessError> {
        let label = validate_label(label)?;
        let pin_hash = hash_pin(pin)?;
        let now = TimestampMs::now();
        let entry = DeviceAccessEntry {
            id: Uuid::new_v4(),
            label,
            expected_platform,
            approval,
            pin_hash,
            enabled: true,
            paired_client_id: None,
            paired_client_name: None,
            paired_platform: None,
            paired_app_version: None,
            last_used_at_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        let mut inner = self.lock();
        let mut updated = inner.entries.clone();
        updated.push(entry.clone());
        self.persist_locked(&updated)?;
        inner.entries = updated;
        Ok(entry)
    }

    /// Change an entry's label.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry is missing or the label is invalid.
    pub fn rename(&self, id: Uuid, label: &str) -> Result<(), AccessError> {
        self.update_entry(
            id,
            |entry| {
                label.clone_into(&mut entry.label);
            },
            Some(label),
        )
    }

    /// Change an entry's expected platform. Does not revoke an existing link.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry is missing.
    pub fn set_expected_platform(
        &self,
        id: Uuid,
        platform: ExpectedPlatform,
    ) -> Result<(), AccessError> {
        self.update_entry(
            id,
            |entry| {
                entry.expected_platform = platform;
            },
            None,
        )
    }

    /// Change whether this entry asks on the PC or auto-approves.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry is missing.
    pub fn set_approval(&self, id: Uuid, approval: DeviceApproval) -> Result<(), AccessError> {
        self.update_entry(
            id,
            |entry| {
                entry.approval = approval;
            },
            None,
        )
    }

    /// Enable or disable an entry for new pairings.
    ///
    /// Direct callers are responsible for revoking a linked token; the server
    /// UI disables an entry by calling this, then removes the linked pairing,
    /// unlinks the entry and disconnects the client. Authentication also treats
    /// a client linked to a disabled entry as blocked.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry is missing.
    pub fn set_enabled(&self, id: Uuid, enabled: bool) -> Result<(), AccessError> {
        self.update_entry(
            id,
            |entry| {
                entry.enabled = enabled;
            },
            None,
        )
    }

    /// Replace an entry's PIN hash and clear its linked client.
    ///
    /// Returns the previously linked client ID so the caller can revoke its
    /// paired token and disconnect the session.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing entry, hashing failure, or persist failure
    /// (the old PIN remains valid if persistence fails).
    pub fn rotate_pin(&self, id: Uuid, pin: &PairingPin) -> Result<Option<ClientId>, AccessError> {
        let pin_hash = hash_pin(pin)?;
        let mut inner = self.lock();
        let mut updated = inner.entries.clone();
        let entry = updated
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or(AccessError::NotFound)?;
        let previous = entry.paired_client_id.take();
        entry.pin_hash = pin_hash;
        entry.enabled = true;
        entry.paired_client_name = None;
        entry.paired_platform = None;
        entry.paired_app_version = None;
        entry.updated_at_ms = TimestampMs::now();
        self.persist_locked(&updated)?;
        inner.entries = updated;
        Ok(previous)
    }

    /// Remove an entry and return its previously linked client ID, if any.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry is missing or persistence fails.
    pub fn remove(&self, id: Uuid) -> Result<Option<ClientId>, AccessError> {
        let mut inner = self.lock();
        let mut updated = inner.entries.clone();
        let position = updated
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(AccessError::NotFound)?;
        let previous = updated.remove(position).paired_client_id;
        if inner.pending == Some(id) {
            inner.pending = None;
        }
        self.persist_locked(&updated)?;
        inner.entries = updated;
        Ok(previous)
    }

    /// Clear any entry linked to `client_id` (used when revoking a paired token).
    ///
    /// Returns the number of entries unlinked.
    pub fn unlink_client(&self, client_id: &ClientId) -> Result<usize, AccessError> {
        let mut inner = self.lock();
        let mut updated = inner.entries.clone();
        let mut changed = 0;
        for entry in &mut updated {
            if entry.paired_client_id.as_ref() == Some(client_id) {
                entry.paired_client_id = None;
                entry.paired_client_name = None;
                entry.paired_platform = None;
                entry.paired_app_version = None;
                changed += 1;
            }
        }
        if changed == 0 {
            return Ok(0);
        }
        self.persist_locked(&updated)?;
        inner.entries = updated;
        Ok(changed)
    }

    /// Check a presented PIN against enabled entries and claim one for pairing.
    ///
    /// This only changes in-memory pending/lockout state; no file persistence is
    /// required for an attempt. On success the caller must eventually call
    /// [`Self::complete_pairing`] or [`Self::abort_pairing`].
    ///
    /// # Errors
    ///
    /// Returns [`DevicePinFailure`] for wrong/disabled/locked/busy/platform
    /// mismatch attempts. The attempt counters are updated as appropriate.
    pub fn begin_pairing(
        &self,
        pin: &PairingPin,
        platform: ClientPlatform,
        now_ms: u64,
    ) -> Result<DeviceClaim, DevicePinFailure> {
        let mut inner = self.lock();
        if inner.entries.is_empty() {
            return Err(DevicePinFailure::Disabled);
        }
        if inner.pending.is_some() {
            return Err(DevicePinFailure::Busy);
        }
        if now_ms < inner.locked_until_ms {
            let wait = inner.locked_until_ms.saturating_sub(now_ms);
            return Err(DevicePinFailure::Locked {
                retry_after_secs: wait.div_ceil(1000).max(1),
            });
        }
        let matched = inner
            .entries
            .iter()
            .filter(|entry| entry.enabled)
            .find(|entry| verify_pin(pin, &entry.pin_hash));
        let Some(entry) = matched else {
            inner.failures = inner.failures.saturating_add(1);
            if inner.failures >= self.max_attempts {
                inner.failures = 0;
                inner.locked_until_ms = now_ms
                    .saturating_add(u64::try_from(self.lockout.as_millis()).unwrap_or(u64::MAX));
                return Err(DevicePinFailure::Locked {
                    retry_after_secs: self.lockout.as_secs().max(1),
                });
            }
            return Err(DevicePinFailure::Incorrect {
                remaining_attempts: self.max_attempts.saturating_sub(inner.failures),
            });
        };
        let entry_id = entry.id;
        let label = entry.label.clone();
        let approval = entry.approval;
        let expected_platform = entry.expected_platform;
        if !expected_platform.matches(platform) {
            inner.failures = inner.failures.saturating_add(1);
            return Err(DevicePinFailure::PlatformMismatch {
                expected: expected_platform.label(),
            });
        }
        let claim = DeviceClaim {
            entry_id,
            label,
            approval,
        };
        inner.pending = Some(entry_id);
        inner.failures = 0;
        inner.locked_until_ms = 0;
        Ok(claim)
    }

    /// Release a pending claim without changing the entry.
    pub fn abort_pairing(&self) {
        self.lock().pending = None;
    }

    /// Finish a claim: link the client to the entry and persist.
    ///
    /// # Errors
    ///
    /// Returns an error if the entry disappeared or persistence fails. The
    /// pending claim is cleared in either case.
    pub fn complete_pairing(
        &self,
        entry_id: Uuid,
        client_id: ClientId,
        name: &str,
        platform: &str,
        app_version: &str,
    ) -> Result<(), AccessError> {
        let mut inner = self.lock();
        if inner.pending == Some(entry_id) {
            inner.pending = None;
        }
        let mut updated = inner.entries.clone();
        let Some(entry) = updated.iter_mut().find(|entry| entry.id == entry_id) else {
            return Err(AccessError::NotFound);
        };
        let now = TimestampMs::now();
        entry.paired_client_id = Some(client_id);
        entry.paired_client_name = Some(name.to_owned());
        entry.paired_platform = Some(platform.to_owned());
        entry.paired_app_version = Some(app_version.to_owned());
        entry.last_used_at_ms = Some(now);
        entry.updated_at_ms = now;
        self.persist_locked(&updated)?;
        inner.entries = updated;
        Ok(())
    }

    fn update_entry(
        &self,
        id: Uuid,
        update: impl FnOnce(&mut DeviceAccessEntry),
        label: Option<&str>,
    ) -> Result<(), AccessError> {
        if let Some(label) = label {
            validate_label(label)?;
        }
        let mut inner = self.lock();
        let mut updated = inner.entries.clone();
        let entry = updated
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or(AccessError::NotFound)?;
        update(entry);
        if let Some(label) = label {
            label.trim().clone_into(&mut entry.label);
        }
        entry.updated_at_ms = TimestampMs::now();
        self.persist_locked(&updated)?;
        inner.entries = updated;
        Ok(())
    }

    /// Lock the in-memory state, recovering from a poisoned mutex so a panic
    /// elsewhere can never wedge pairing or hide access entries until restart.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| {
            tracing::warn!(
                path = %self.path.display(),
                "device access store lock poisoned; recovering in-memory state"
            );
            poisoned.into_inner()
        })
    }

    fn persist_locked(&self, entries: &[DeviceAccessEntry]) -> Result<(), AccessError> {
        let mut bytes = serde_json::to_vec_pretty(entries)
            .map_err(|error| AccessError::Persist(error.to_string()))?;
        bytes.push(b'\n');
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|error| AccessError::Persist(format!("{}: {error}", parent.display())))?;
        let temp = self.path.with_extension("json.tmp");
        fs::write(&temp, bytes)
            .map_err(|error| AccessError::Persist(format!("{}: {error}", temp.display())))?;
        fs::rename(&temp, &self.path)
            .map_err(|error| AccessError::Persist(format!("{}: {error}", self.path.display())))?;
        Ok(())
    }
}

fn validate_label(label: &str) -> Result<String, AccessError> {
    let trimmed = label.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_ACCESS_LABEL_CHARS
        || trimmed.chars().any(char::is_control)
    {
        return Err(AccessError::InvalidLabel);
    }
    Ok(trimmed.to_owned())
}

fn hash_pin(pin: &PairingPin) -> Result<String, AccessError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pin.expose_secret().as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| AccessError::Hash(error.to_string()))
}

fn verify_pin(pin: &PairingPin, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(pin.expose_secret().as_bytes(), &parsed)
        .is_ok()
}

/// Generate a fresh six-digit device PIN for the UI (not persisted until the
/// operator adds/rotates an entry).
#[must_use]
pub fn random_device_pin() -> String {
    format!("{:06}", rand::random_range(0..1_000_000_u32))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("streamdeck-access-{name}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        dir.join(DEVICE_ACCESS_FILE)
    }

    fn pin(value: &str) -> PairingPin {
        PairingPin::new(value).expect("valid pin")
    }

    #[test]
    fn add_persists_hash_and_matches_pin() {
        let path = temp_path("add");
        let store =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("load");
        assert!(!store.device_mode());
        let entry = store
            .add(
                "My phone",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &pin("246810"),
            )
            .expect("add");
        assert!(store.device_mode());
        assert!(!entry.pin_hash.contains("246810"));
        let raw = fs::read_to_string(&path).expect("file");
        assert!(
            !raw.contains("246810"),
            "plaintext PIN must never be stored"
        );
        let reloaded =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("reload");
        assert_eq!(reloaded.len(), 1);
        let claim = reloaded
            .begin_pairing(&pin("246810"), ClientPlatform::Android, now_ms())
            .expect("claim");
        assert_eq!(claim.label, "My phone");
        assert_eq!(claim.entry_id, entry.id);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn wrong_pin_locks_out_then_rotate_revokes_link() {
        let path = temp_path("rotate");
        let store =
            DeviceAccessStore::load(path.clone(), 2, Duration::from_secs(30)).expect("load");
        let entry = store
            .add(
                "PC",
                ExpectedPlatform::Pc,
                DeviceApproval::AskOnPc,
                &pin("111111"),
            )
            .expect("add");
        let now = now_ms();
        assert_eq!(
            store
                .begin_pairing(&pin("000000"), ClientPlatform::Windows, now)
                .expect_err("wrong pin"),
            DevicePinFailure::Incorrect {
                remaining_attempts: 1
            }
        );
        assert_eq!(
            store
                .begin_pairing(&pin("000000"), ClientPlatform::Windows, now)
                .expect_err("locked"),
            DevicePinFailure::Locked {
                retry_after_secs: 30
            }
        );
        let after = now + 30_001;
        let claim = store
            .begin_pairing(&pin("111111"), ClientPlatform::Windows, after)
            .expect("claim");
        store
            .complete_pairing(
                claim.entry_id,
                ClientId::new(),
                "Desktop",
                "windows",
                "0.3.0",
            )
            .expect("complete");
        let linked = store.snapshot()[0].paired_client_id.expect("linked");
        let old = store.rotate_pin(entry.id, &pin("222222")).expect("rotate");
        assert_eq!(old, Some(linked));
        assert!(
            store
                .begin_pairing(&pin("111111"), ClientPlatform::Windows, after + 1)
                .is_err()
        );
        let claim = store
            .begin_pairing(&pin("222222"), ClientPlatform::Windows, after + 1)
            .expect("new pin");
        assert_eq!(claim.entry_id, entry.id);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn platform_and_unlink_are_enforced() {
        let path = temp_path("platform");
        let store =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("load");
        let entry = store
            .add(
                "Phone",
                ExpectedPlatform::Phone,
                DeviceApproval::Auto,
                &pin("333333"),
            )
            .expect("add");
        assert_eq!(
            store
                .begin_pairing(&pin("333333"), ClientPlatform::Windows, now_ms())
                .expect_err("mismatch"),
            DevicePinFailure::PlatformMismatch { expected: "Phone" }
        );
        let client = ClientId::new();
        store
            .complete_pairing(entry.id, client, "Phone", "android", "0.3.0")
            .expect("complete");
        assert_eq!(store.unlink_client(&client).expect("unlink"), 1);
        assert!(store.snapshot()[0].paired_client_id.is_none());
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn disable_persists_and_blocks_new_pairing_until_enabled() {
        let path = temp_path("toggle");
        let store =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("load");
        let entry = store
            .add(
                "Phone",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &pin("445566"),
            )
            .expect("add");
        let client = ClientId::new();
        let claim = store
            .begin_pairing(&pin("445566"), ClientPlatform::Android, now_ms())
            .expect("claim");
        store
            .complete_pairing(claim.entry_id, client, "Phone", "android", "0.3.0")
            .expect("complete");
        assert!(!store.client_is_blocked(&client));

        store.set_enabled(entry.id, false).expect("disable");
        assert!(!store.snapshot()[0].enabled);
        assert!(store.client_is_blocked(&client));
        let disabled_reloaded =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("reload");
        assert!(!disabled_reloaded.snapshot()[0].enabled);
        assert!(matches!(
            disabled_reloaded
                .begin_pairing(&pin("445566"), ClientPlatform::Android, now_ms())
                .expect_err("disabled entry must not pair"),
            DevicePinFailure::Incorrect { .. } | DevicePinFailure::Locked { .. }
        ));

        store.set_enabled(entry.id, true).expect("enable");
        assert!(store.snapshot()[0].enabled);
        assert!(!store.client_is_blocked(&client));
        let claim = store
            .begin_pairing(&pin("445566"), ClientPlatform::Android, now_ms() + 31_000)
            .expect("enabled entry can pair again");
        assert_eq!(claim.entry_id, entry.id);
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn device_pin_scope_is_limited_to_matching_device_type() {
        let path = temp_path("scope");
        let store =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("load");
        let phone_entry = store
            .add(
                "phones",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &pin("112233"),
            )
            .expect("add phone");
        assert!(store.requires_device_pin(ClientPlatform::Android));
        assert!(store.requires_device_pin(ClientPlatform::Ios));
        // A phone-only entry must not switch PC clients to device-PIN pairing.
        assert!(!store.requires_device_pin(ClientPlatform::Windows));
        assert!(!store.requires_device_pin(ClientPlatform::Linux));
        assert!(!store.requires_device_pin(ClientPlatform::Macos));

        let pc_entry = store
            .add(
                "work PC",
                ExpectedPlatform::Pc,
                DeviceApproval::Auto,
                &pin("445566"),
            )
            .expect("add PC");
        assert!(store.requires_device_pin(ClientPlatform::Windows));
        assert!(store.requires_device_pin(ClientPlatform::Android));
        store
            .set_enabled(pc_entry.id, false)
            .expect("disable PC entry");
        // Disabled entries still scope their type; no silent legacy fallback.
        assert!(store.requires_device_pin(ClientPlatform::Windows));
        assert!(store.requires_device_pin(ClientPlatform::Android));
        store
            .set_enabled(phone_entry.id, false)
            .expect("disable phone");
        assert!(store.requires_device_pin(ClientPlatform::Android));
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn legacy_tokens_cannot_bypass_scoped_device_pin() {
        let path = temp_path("token-link");
        let store =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("load");
        let entry = store
            .add(
                "phones",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &pin("778899"),
            )
            .expect("add");
        let phone = ClientId::new();
        let pc = ClientId::new();
        // A legacy token not linked to an access entry must not sign in.
        assert!(!store.allows_device_token(&phone, ClientPlatform::Android));
        let claim = store
            .begin_pairing(&pin("778899"), ClientPlatform::Android, now_ms())
            .expect("claim");
        store
            .complete_pairing(claim.entry_id, phone, "Phone", "android", "0.3.0")
            .expect("complete");
        assert!(store.allows_device_token(&phone, ClientPlatform::Android));
        // A phone entry never authorizes a PC or another client.
        assert!(!store.allows_device_token(&phone, ClientPlatform::Windows));
        assert!(!store.allows_device_token(&pc, ClientPlatform::Android));
        store.set_enabled(entry.id, false).expect("disable");
        assert!(!store.allows_device_token(&phone, ClientPlatform::Android));
        store.set_enabled(entry.id, true).expect("enable");
        assert!(store.allows_device_token(&phone, ClientPlatform::Android));
        store.unlink_client(&phone).expect("unlink");
        assert!(!store.allows_device_token(&phone, ClientPlatform::Android));
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn poisoned_lock_recovers_and_clears_pending_claim() {
        let path = temp_path("poison");
        let store =
            DeviceAccessStore::load(path.clone(), 5, Duration::from_secs(30)).expect("load");
        let entry = store
            .add(
                "Phone",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &pin("123456"),
            )
            .expect("add");
        let claim = store
            .begin_pairing(&pin("123456"), ClientPlatform::Android, now_ms())
            .expect("claim");
        assert_eq!(claim.entry_id, entry.id);

        let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = store.inner.lock().expect("lock before poisoning");
            panic!("simulate a panic while holding the access store lock");
        }));
        assert!(poisoned.is_err());
        assert!(store.inner.is_poisoned());

        // abort_pairing must clear the pending claim even after poisoning, and
        // read helpers must keep reporting the real entries.
        store.abort_pairing();
        assert!(store.device_mode());
        assert_eq!(store.len(), 1);
        assert_eq!(store.snapshot().len(), 1);
        assert!(store.requires_device_pin(ClientPlatform::Android));

        let client = ClientId::new();
        let reclaim = store
            .begin_pairing(&pin("123456"), ClientPlatform::Android, now_ms())
            .expect("pending must be cleared after recovery, not Busy");
        assert_eq!(reclaim.entry_id, entry.id);
        store
            .complete_pairing(reclaim.entry_id, client, "Phone", "android", "0.3.0")
            .expect("complete after poison");
        assert!(store.allows_device_token(&client, ClientPlatform::Android));
        assert!(!store.client_is_blocked(&client));
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
