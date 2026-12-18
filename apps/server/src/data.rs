//! Persistent server data: identity, TLS identity directory, and paired
//! clients.
//!
//! Layout under `<data-dir>` (see `docs/configuration.md`):
//!
//! ```text
//! identity.json          {"server_id":"<uuid>"} — created once, stable
//! tls/                   cert.der, key.der, identity.txt (streamdeck-transport)
//! paired_clients.json    [{client_id, name, token_sha256, paired_at_ms}]
//! logs/server.log        append-only structured log (when enabled)
//! logs/scripts/<run>.log per-run script captures (when enabled)
//! ```
//!
//! `identity.json` and `paired_clients.json` are written atomically (temp file
//! in the same directory, fsync, rename). Only the SHA-256 of each client token
//! is persisted; plaintext tokens exist only in memory and in the `pair_accepted`
//! reply that is sent once over the pinned TLS channel.

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use streamdeck_protocol::{ClientId, ClientToken, DisplayName, ServerId, TimestampMs};
use subtle::ConstantTimeEq;
use thiserror::Error;

/// File holding the stable server UUID.
pub const IDENTITY_FILE: &str = "identity.json";
/// Subdirectory holding the TLS certificate/key identity.
pub const TLS_DIR: &str = "tls";
/// File holding paired-client records (token hashes only).
pub const PAIRED_CLIENTS_FILE: &str = "paired_clients.json";
/// Subdirectory holding logs.
pub const LOGS_DIR: &str = "logs";
/// Subdirectory (under [`LOGS_DIR`]) holding per-run script logs.
pub const SCRIPTS_LOG_DIR: &str = "scripts";

/// Error returned while reading, writing, or validating server data.
#[derive(Debug, Error)]
pub enum DataError {
    /// A data-directory file operation failed.
    #[error("{action} failed for {path}: {source}")]
    Io {
        /// What was being attempted.
        action: &'static str,
        /// Path involved.
        path: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A data file existed but was malformed or inconsistent.
    #[error("invalid {kind} at {path}: {message}")]
    InvalidFile {
        /// Kind of data file.
        kind: &'static str,
        /// Path involved.
        path: String,
        /// What is wrong with the file.
        message: String,
    },
    /// The data directory could not be determined.
    #[error("data directory could not be resolved: {0}")]
    DataDir(String),
    /// The TLS identity could not be loaded or generated.
    #[error("TLS identity error: {0}")]
    Identity(String),
}

fn io_error(action: &'static str, path: &Path, source: std::io::Error) -> DataError {
    DataError::Io {
        action,
        path: path.display().to_string(),
        source,
    }
}

fn invalid(kind: &'static str, path: &Path, message: impl Into<String>) -> DataError {
    DataError::InvalidFile {
        kind,
        path: path.display().to_string(),
        message: message.into(),
    }
}

/// Resolve the data directory: explicit `--data-dir`, then
/// `STREAMDECK_DATA_DIR`, then the OS application-data directory.
///
/// The directory is not created here (so `--check` stays side-effect free).
pub fn resolve_data_dir(explicit: Option<&Path>) -> Result<PathBuf, DataError> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    if let Some(value) = std::env::var_os("STREAMDECK_DATA_DIR")
        && !value.is_empty()
    {
        return Ok(PathBuf::from(value));
    }
    directories::ProjectDirs::from("", "", "StreamDeck")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .ok_or_else(|| {
            DataError::DataDir(
                "no OS application-data directory is available; pass --data-dir".to_owned(),
            )
        })
}

/// Create `<data-dir>` and tighten its permissions where supported.
pub fn ensure_data_dir(data_dir: &Path) -> Result<(), DataError> {
    fs::create_dir_all(data_dir).map_err(|err| io_error("create data directory", data_dir, err))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // The directory holds the TLS private key and pairing hashes; keep it
        // traversable only by the owning user. Best effort (unusual filesystems
        // may reject chmod).
        let _ = fs::set_permissions(data_dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Path of the TLS identity directory (`<data>/tls`).
#[must_use]
pub fn tls_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(TLS_DIR)
}

/// Path of the logs directory (`<data>/logs`).
#[must_use]
pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(LOGS_DIR)
}

/// Path of the per-run script log directory (`<data>/logs/scripts`).
#[must_use]
pub fn scripts_log_dir(data_dir: &Path) -> PathBuf {
    logs_dir(data_dir).join(SCRIPTS_LOG_DIR)
}

/// Read `identity.json` without creating anything (used by `--check`).
pub fn read_server_id(data_dir: &Path) -> Result<Option<ServerId>, DataError> {
    let path = data_dir.join(IDENTITY_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => {
            let parsed: IdentityFile = serde_json::from_str(&text)
                .map_err(|err| invalid("identity", &path, err.to_string()))?;
            Ok(Some(parsed.server_id))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error("read identity", &path, err)),
    }
}

/// Load the stable server UUID from `<data>/identity.json`, generating and
/// persisting a fresh UUID v4 on first run.
pub fn load_or_create_server_id(data_dir: &Path) -> Result<ServerId, DataError> {
    ensure_data_dir(data_dir)?;
    if let Some(existing) = read_server_id(data_dir)? {
        return Ok(existing);
    }
    let server_id = ServerId::new();
    let path = data_dir.join(IDENTITY_FILE);
    let bytes = serde_json::to_vec_pretty(&IdentityFile { server_id })
        .map_err(|err| invalid("identity", &path, err.to_string()))?;
    let mut bytes = bytes;
    bytes.push(b'\n');
    write_atomic(&path, &bytes, false)?;
    Ok(server_id)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentityFile {
    server_id: ServerId,
}

/// Load the TLS identity from `<data>/tls`, creating it on first run.
///
/// File names (`cert.der`, `key.der`, `identity.txt`) and the
/// "never silently rotate on a `ServerId` mismatch" rule are owned by
/// `streamdeck-transport`.
pub fn load_or_create_tls_identity(
    data_dir: &Path,
    server_id: ServerId,
) -> Result<streamdeck_transport::ServerIdentity, DataError> {
    let dir = tls_dir(data_dir);
    streamdeck_transport::ServerIdentity::load_or_generate(&dir, server_id)
        .map_err(|err| DataError::Identity(err.to_string()))
}

/// Write `bytes` to `path` atomically: a uniquely named temp file in the same
/// directory, `sync_all`, then rename over the destination. On Unix, `secret`
/// files are created with mode `0600`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], secret: bool) -> Result<(), DataError> {
    // `secret` only changes file modes on Unix; on other platforms the user
    // profile's inherited ACLs apply.
    #[cfg(not(unix))]
    let _ = secret;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|err| io_error("create directory", parent, err))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("data");
    let temp_name = format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    );
    let temp_path = parent.join(temp_name);

    let write_result = (|| -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(if secret { 0o600 } else { 0o644 });
        }
        let mut file = options.open(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            // `OpenOptionsExt::mode` only applies when creating; enforce for
            // every write so a pre-existing temp file cannot weaken access.
            fs::set_permissions(
                &temp_path,
                fs::Permissions::from_mode(if secret { 0o600 } else { 0o644 }),
            )?;
        }
        drop(file);
        fs::rename(&temp_path, path)?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(io_error("write", path, err));
    }
    Ok(())
}

/// Compute SHA-256 of a client token (the only form persisted by the server).
#[must_use]
pub fn token_hash(token: &ClientToken) -> [u8; 32] {
    Sha256::digest(token.expose_secret().as_bytes()).into()
}

/// One paired client as persisted in `paired_clients.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PairedClient {
    /// Client this pairing belongs to.
    pub client_id: ClientId,
    /// Client name at pairing time (display/diagnostic only).
    pub name: DisplayName,
    /// Lowercase hex SHA-256 of the bearer token (never the token itself).
    pub token_sha256: String,
    /// When the pairing was accepted (Unix ms).
    pub paired_at_ms: TimestampMs,
}

/// In-memory + on-disk paired-client store with constant-time token checks.
///
/// The JSON file is a top-level array of [`PairedClient`] records. Pairing a
/// client again replaces its record with a fresh token hash.
#[derive(Debug)]
pub struct PairedClients {
    path: PathBuf,
    records: Mutex<Vec<PairedClient>>,
}

impl PairedClients {
    /// Load `<data>/paired_clients.json` (an absent file means no pairings).
    ///
    /// # Errors
    ///
    /// Returns [`DataError`] if the file exists but cannot be read, is not
    /// valid JSON, or holds a malformed record (non-hex token hash). A corrupt
    /// pairing file is not silently ignored: the operator must inspect or
    /// remove it.
    pub fn load(path: PathBuf) -> Result<Self, DataError> {
        let records = match fs::read_to_string(&path) {
            Ok(text) => {
                let parsed: Vec<PairedClient> = serde_json::from_str(&text)
                    .map_err(|err| invalid("paired clients", &path, err.to_string()))?;
                let mut seen = std::collections::HashSet::new();
                for record in &parsed {
                    let hash_len_ok = record.token_sha256.len() == 64
                        && record.token_sha256.bytes().all(|b| b.is_ascii_hexdigit());
                    if !hash_len_ok {
                        return Err(invalid(
                            "paired clients",
                            &path,
                            format!(
                                "client {} has an invalid token_sha256 (expected 64 hex characters)",
                                record.client_id
                            ),
                        ));
                    }
                    if !seen.insert(record.client_id) {
                        return Err(invalid(
                            "paired clients",
                            &path,
                            format!("duplicate client_id {}", record.client_id),
                        ));
                    }
                }
                parsed
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(io_error("read paired clients", &path, err)),
        };
        Ok(Self {
            path,
            records: Mutex::new(records),
        })
    }

    /// Path of the backing JSON file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Number of paired clients.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.lock().map_or(0, |guard| guard.len())
    }

    /// Whether no clients are paired.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Check a presented token for `client_id` in constant time.
    ///
    /// An unknown client, an empty store, and a wrong token are all reported as
    /// `false`; callers treat an invalid token as "not paired".
    #[must_use]
    pub fn verify_token(&self, client_id: &ClientId, token: &ClientToken) -> bool {
        let presented = token_hash(token);
        let Ok(records) = self.records.lock() else {
            return false;
        };
        let Some(record) = records.iter().find(|record| &record.client_id == client_id) else {
            return false;
        };
        let Ok(stored_bytes) = hex::decode(&record.token_sha256) else {
            return false;
        };
        let Ok(stored) = <[u8; 32]>::try_from(stored_bytes.as_slice()) else {
            return false;
        };
        bool::from(presented.ct_eq(&stored))
    }

    /// Snapshot of all paired clients (no token values are stored).
    #[must_use]
    pub fn snapshot(&self) -> Vec<PairedClient> {
        self.records
            .lock()
            .map_or_else(|_| Vec::new(), |records| records.clone())
    }

    /// Issue (or replace) the pairing for `client_id`, persisting only the
    /// token hash.
    ///
    /// Returns an error without changing the in-memory state if the file
    /// cannot be written.
    pub fn add_or_replace(
        &self,
        client_id: ClientId,
        name: DisplayName,
        token: &ClientToken,
    ) -> Result<(), DataError> {
        let record = PairedClient {
            client_id,
            name,
            token_sha256: hex::encode(token_hash(token)),
            paired_at_ms: TimestampMs::now(),
        };
        let mut records = self.records.lock().map_err(|_| DataError::InvalidFile {
            kind: "paired clients",
            path: self.path.display().to_string(),
            message: "paired-client store lock poisoned".to_owned(),
        })?;
        let mut updated = records.clone();
        if let Some(existing) = updated
            .iter_mut()
            .find(|existing| existing.client_id == client_id)
        {
            *existing = record;
        } else {
            updated.push(record);
        }
        self.persist_locked(&updated)?;
        *records = updated;
        Ok(())
    }

    /// Remove one pairing by client ID. Returns `true` when a record existed.
    ///
    /// If the server is running, it keeps pairings in memory; stop it before
    /// using this offline edit (or restart it afterwards) so it reloads the file.
    pub fn remove(&self, client_id: &ClientId) -> Result<bool, DataError> {
        let mut records = self.records.lock().map_err(|_| DataError::InvalidFile {
            kind: "paired clients",
            path: self.path.display().to_string(),
            message: "paired-client store lock poisoned".to_owned(),
        })?;
        let before = records.len();
        let mut updated = records.clone();
        updated.retain(|record| &record.client_id != client_id);
        if updated.len() == before {
            return Ok(false);
        }
        self.persist_locked(&updated)?;
        *records = updated;
        Ok(true)
    }

    /// Remove every pairing. Returns the number of records removed.
    ///
    /// When no pairings exist this is a no-op and does not create the data
    /// directory or file.
    pub fn remove_all(&self) -> Result<usize, DataError> {
        let mut records = self.records.lock().map_err(|_| DataError::InvalidFile {
            kind: "paired clients",
            path: self.path.display().to_string(),
            message: "paired-client store lock poisoned".to_owned(),
        })?;
        let removed = records.len();
        if removed == 0 {
            return Ok(0);
        }
        self.persist_locked(&[])?;
        *records = Vec::new();
        Ok(removed)
    }

    fn persist_locked(&self, records: &[PairedClient]) -> Result<(), DataError> {
        let mut bytes = serde_json::to_vec_pretty(records)
            .map_err(|err| invalid("paired clients", &self.path, err.to_string()))?;
        bytes.push(b'\n');
        write_atomic(&self.path, &bytes, true)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "streamdeck-server-data-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn token(seed: &str) -> ClientToken {
        // 32+ base64url-ish chars; value only matters for hashing tests.
        ClientToken::new(format!("{seed}{}", "x".repeat(40))).expect("valid token")
    }

    #[test]
    fn server_id_is_created_once_and_reloaded() {
        let dir = temp_dir("identity");
        assert_eq!(read_server_id(&dir).expect("absent identity"), None);
        let first = load_or_create_server_id(&dir).expect("create identity");
        let second = load_or_create_server_id(&dir).expect("reload identity");
        assert_eq!(first, second);
        assert_eq!(read_server_id(&dir).expect("read identity"), Some(first));
        let raw = fs::read_to_string(dir.join(IDENTITY_FILE)).expect("identity file");
        assert!(raw.contains(&first.to_string()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_identity_file_is_an_error_not_a_silent_rotation() {
        let dir = temp_dir("corrupt-identity");
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join(IDENTITY_FILE), "{not json").expect("write");
        let err = load_or_create_server_id(&dir).expect_err("corrupt identity");
        assert!(matches!(
            err,
            DataError::InvalidFile {
                kind: "identity",
                ..
            }
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paired_clients_store_only_token_hashes_and_verify_in_constant_time() {
        let dir = temp_dir("paired");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(PAIRED_CLIENTS_FILE);
        let store = PairedClients::load(path.clone()).expect("empty store");
        assert!(store.is_empty());

        let client = ClientId::new();
        let name = DisplayName::new("Galaxy S25 Ultra").expect("name");
        let good = token("good");
        store
            .add_or_replace(client, name.clone(), &good)
            .expect("pair");

        // The file contains the hash, never the plaintext token.
        let raw = fs::read_to_string(&path).expect("pairings file");
        assert!(raw.contains(&hex::encode(token_hash(&good))));
        assert!(!raw.contains(good.expose_secret()));
        assert!(raw.contains(&client.to_string()));

        assert!(store.verify_token(&client, &good));
        assert!(!store.verify_token(&client, &token("evil")));
        assert!(!store.verify_token(&ClientId::new(), &good));

        // A fresh store reloads the same record; the hash is checked in
        // constant time against the stored digest.
        let reloaded = PairedClients::load(path.clone()).expect("reload");
        assert_eq!(reloaded.len(), 1);
        assert!(reloaded.verify_token(&client, &good));

        // Re-pairing replaces the token hash rather than adding a record.
        let replacement = token("new");
        reloaded
            .add_or_replace(client, name, &replacement)
            .expect("re-pair");
        assert_eq!(reloaded.len(), 1);
        assert!(!reloaded.verify_token(&client, &good));
        assert!(reloaded.verify_token(&client, &replacement));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn paired_clients_can_be_listed_removed_and_cleared() {
        let dir = temp_dir("paired-remove");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(PAIRED_CLIENTS_FILE);
        let store = PairedClients::load(path.clone()).expect("empty store");

        let first = ClientId::new();
        let second = ClientId::new();
        let name = DisplayName::new("Phone").expect("name");
        store
            .add_or_replace(first, name.clone(), &token("one"))
            .expect("pair 1");
        store
            .add_or_replace(second, name.clone(), &token("two"))
            .expect("pair 2");
        let snapshot = store.snapshot();
        assert_eq!(snapshot.len(), 2);
        assert!(
            snapshot
                .iter()
                .all(|record| record.token_sha256.len() == 64)
        );

        // Removing an unknown client is a no-op; the file is untouched.
        assert!(!store.remove(&ClientId::new()).expect("remove unknown"));
        assert_eq!(store.len(), 2);

        assert!(store.remove(&first).expect("remove first"));
        assert_eq!(store.len(), 1);
        let reloaded = PairedClients::load(path.clone()).expect("reload after remove");
        assert_eq!(reloaded.len(), 1);
        assert!(!reloaded.verify_token(&first, &token("one")));
        assert!(reloaded.verify_token(&second, &token("two")));

        assert_eq!(store.remove_all().expect("remove all"), 1);
        assert!(store.is_empty());
        let cleared = PairedClients::load(path.clone()).expect("reload cleared");
        assert!(cleared.is_empty());
        assert_eq!(cleared.remove_all().expect("remove all empty"), 0);

        // Clearing a missing store does not create a file.
        let missing_path = dir.join("missing.json");
        let missing = PairedClients::load(missing_path.clone()).expect("missing store");
        assert_eq!(missing.remove_all().expect("remove all missing"), 0);
        assert!(!missing_path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_pairing_file_is_reported() {
        let dir = temp_dir("corrupt-paired");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(PAIRED_CLIENTS_FILE);
        fs::write(&path, "[{\"client_id\":\"nope\"}]").expect("write");
        assert!(PairedClients::load(path.clone()).is_err());

        let client = ClientId::new();
        let bad = format!(
            "[{{\"client_id\":\"{client}\",\"name\":\"Phone\",\"token_sha256\":\"abc\",\"paired_at_ms\":1}}]"
        );
        fs::write(&path, bad).expect("write");
        let err = PairedClients::load(path).expect_err("bad hash");
        assert!(matches!(err, DataError::InvalidFile { .. }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_replaces_existing_file_and_leaves_no_temp_files() {
        let dir = temp_dir("atomic");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("file.json");
        write_atomic(&path, b"first", true).expect("write 1");
        write_atomic(&path, b"second", true).expect("write 2");
        assert_eq!(fs::read(&path).expect("read"), b"second");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .expect("read dir")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files left behind: {leftovers:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_dir_override_wins() {
        let explicit = Path::new("some-explicit-dir");
        assert_eq!(
            resolve_data_dir(Some(explicit)).expect("explicit"),
            PathBuf::from("some-explicit-dir")
        );
    }
}
