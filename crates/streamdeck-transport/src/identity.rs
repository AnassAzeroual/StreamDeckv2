//! Persistent server TLS identity (self-signed certificate + private key).
//!
//! The certificate is generated once on first launch with `rcgen`, using the
//! server's stable [`ServerId`] as the certificate SAN / TLS server name. The
//! certificate and PKCS#8 private key are stored as DER files in the server's
//! data directory; clients pin the SHA-256 fingerprint of the certificate
//! (advertised via mDNS TXT), so the identity must survive restarts.
//!
//! The private key is never logged and never leaves the server's private data
//! directory. On Unix the key file is created with mode `0600` and the identity
//! directory is tightened to `0700`. On Windows the directory's inherited ACLs
//! apply; the server data directory should live under the user's profile.
//!
//! If the identity files already exist for a different [`ServerId`], loading
//! fails with [`TransportError::IdentityMismatch`] instead of rotating the
//! certificate: a silent rotation would break every paired client. Deleting
//! the identity files is an explicit "reset pairings" action.

use std::{fmt, fs, io::Write as _, path::Path, str::FromStr};

use rcgen::generate_simple_self_signed;
use sha2::{Digest, Sha256};
use streamdeck_protocol::{CertificateFingerprint, ServerId, tls_server_name};

use crate::TransportError;

/// File name of the DER-encoded self-signed server certificate.
pub const IDENTITY_CERT_FILE: &str = "cert.der";
/// File name of the PKCS#8 DER-encoded server private key.
pub const IDENTITY_KEY_FILE: &str = "key.der";
/// File name of the small metadata file binding the key pair to a server ID.
///
/// This file is implementation metadata; only [`IDENTITY_CERT_FILE`] and
/// [`IDENTITY_KEY_FILE`] are mentioned in the configuration documentation. The
/// caller supplies the identity directory (for example `<data>/tls`).
pub const IDENTITY_META_FILE: &str = "identity.txt";

/// The server's self-signed TLS identity.
///
/// Holds the DER-encoded certificate and PKCS#8 private key plus the SHA-256
/// certificate fingerprint pinned by clients. The server ID is part of the
/// identity because it is embedded in the certificate SAN and TLS server name.
#[derive(Clone)]
pub struct ServerIdentity {
    server_id: ServerId,
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    fingerprint: CertificateFingerprint,
}

impl fmt::Debug for ServerIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never render the private key. The certificate and fingerprint are
        // public values (the fingerprint is advertised in mDNS TXT).
        f.debug_struct("ServerIdentity")
            .field("server_id", &self.server_id)
            .field("fingerprint", &self.fingerprint)
            .field("cert_der_len", &self.cert_der.len())
            .field("key_der_len", &self.key_der.len())
            .finish()
    }
}

impl ServerIdentity {
    /// Load the server identity from `dir`, or generate and persist a new one.
    ///
    /// The identity consists of [`IDENTITY_CERT_FILE`], [`IDENTITY_KEY_FILE`],
    /// and [`IDENTITY_META_FILE`]. All three are written on first use and the
    /// certificate serialization is returned unchanged on every later call, so
    /// clients that pinned the fingerprint stay paired across restarts.
    ///
    /// # Errors
    ///
    /// * [`TransportError::IdentityMismatch`] if `dir` already holds an
    ///   identity created for a different [`ServerId`].
    /// * [`TransportError::Identity`] if only one of the certificate/key files
    ///   exists, or if metadata is malformed or inconsistent with the
    ///   certificate. The directory must be reset manually in that case.
    /// * [`TransportError::Certificate`] if `rcgen` cannot generate a key pair.
    /// * [`TransportError::Io`] if the directory or files cannot be written.
    pub fn load_or_generate(dir: &Path, server_id: ServerId) -> Result<Self, TransportError> {
        fs::create_dir_all(dir).map_err(|err| io_error(dir, &err))?;
        tighten_dir_permissions(dir);

        let cert_path = dir.join(IDENTITY_CERT_FILE);
        let key_path = dir.join(IDENTITY_KEY_FILE);
        let meta_path = dir.join(IDENTITY_META_FILE);

        match (cert_path.exists(), key_path.exists()) {
            (true, true) => {
                let cert_der = fs::read(&cert_path).map_err(|err| io_error(&cert_path, &err))?;
                let key_der = fs::read(&key_path).map_err(|err| io_error(&key_path, &err))?;
                if cert_der.is_empty() || key_der.is_empty() {
                    return Err(TransportError::Identity(format!(
                        "identity files in {} are empty; remove {} and {} to regenerate",
                        dir.display(),
                        IDENTITY_CERT_FILE,
                        IDENTITY_KEY_FILE
                    )));
                }
                let fingerprint = fingerprint_of(&cert_der);
                match read_meta(&meta_path)? {
                    Some(meta) => {
                        if meta.server_id != server_id {
                            return Err(TransportError::IdentityMismatch {
                                stored: meta.server_id,
                                requested: server_id,
                            });
                        }
                        if meta.fingerprint != fingerprint {
                            return Err(TransportError::Identity(format!(
                                "identity metadata in {} does not match the stored certificate; \
                                 remove the identity files to regenerate (paired clients will need to re-pair)",
                                dir.display()
                            )));
                        }
                    }
                    None => {
                        // Recover metadata for an identity written before the
                        // metadata file existed or interrupted before it landed.
                        write_meta(&meta_path, server_id, fingerprint)?;
                    }
                }
                Ok(Self {
                    server_id,
                    cert_der,
                    key_der,
                    fingerprint,
                })
            }
            (false, false) => {
                let generated = generate_identity(server_id)?;
                write_file(&cert_path, &generated.cert_der, FileVisibility::Public)?;
                write_file(&key_path, &generated.key_der, FileVisibility::Secret)?;
                write_meta(&meta_path, server_id, generated.fingerprint)?;
                Ok(generated)
            }
            (cert_exists, key_exists) => Err(TransportError::Identity(format!(
                "incomplete identity in {}: {} {}, {} {}; remove both files to regenerate \
                 (paired clients will need to re-pair)",
                dir.display(),
                IDENTITY_CERT_FILE,
                if cert_exists { "exists" } else { "is missing" },
                IDENTITY_KEY_FILE,
                if key_exists { "exists" } else { "is missing" },
            ))),
        }
    }

    /// Stable server identity this certificate belongs to.
    #[must_use]
    pub const fn server_id(&self) -> ServerId {
        self.server_id
    }

    /// SHA-256 fingerprint of the DER-encoded certificate.
    ///
    /// This is the value pinned by clients and advertised in mDNS TXT.
    #[must_use]
    pub const fn fingerprint(&self) -> CertificateFingerprint {
        self.fingerprint
    }

    /// DER-encoded self-signed certificate (leaf certificate only).
    #[must_use]
    pub fn cert_der(&self) -> &[u8] {
        &self.cert_der
    }

    /// TLS server name / SAN derived from the server ID.
    #[must_use]
    pub fn tls_server_name(&self) -> String {
        tls_server_name(self.server_id)
    }

    /// PKCS#8 DER-encoded private key.
    pub(crate) fn key_der(&self) -> &[u8] {
        &self.key_der
    }
}

/// Metadata persisted alongside the certificate/key pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IdentityMeta {
    server_id: ServerId,
    fingerprint: CertificateFingerprint,
}

/// Visibility/mode for a persisted identity file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileVisibility {
    /// Certificate and metadata: readable, not secret.
    Public,
    /// Private key: owner-only on Unix.
    Secret,
}

fn generate_identity(server_id: ServerId) -> Result<ServerIdentity, TransportError> {
    let certified = generate_simple_self_signed(vec![tls_server_name(server_id)])
        .map_err(|err| TransportError::Certificate(err.to_string()))?;
    let cert_der = certified.cert.der().to_vec();
    let key_der = certified.signing_key.serialize_der();
    let fingerprint = fingerprint_of(&cert_der);
    Ok(ServerIdentity {
        server_id,
        cert_der,
        key_der,
        fingerprint,
    })
}

fn fingerprint_of(cert_der: &[u8]) -> CertificateFingerprint {
    let digest: [u8; CertificateFingerprint::LEN] = Sha256::digest(cert_der).into();
    CertificateFingerprint::from_bytes(digest)
}

fn read_meta(path: &Path) -> Result<Option<IdentityMeta>, TransportError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(io_error(path, &err)),
    };

    let mut server_id = None;
    let mut fingerprint = None;
    for (line_number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(TransportError::Identity(format!(
                "malformed identity metadata in {} at line {}",
                path.display(),
                line_number + 1
            )));
        };
        match key.trim() {
            "server_id" => {
                server_id = Some(ServerId::from_str(value.trim()).map_err(|err| {
                    TransportError::Identity(format!(
                        "invalid server_id in {}: {err}",
                        path.display()
                    ))
                })?);
            }
            "fingerprint" => {
                fingerprint = Some(CertificateFingerprint::from_hex(value.trim()).map_err(
                    |err| {
                        TransportError::Identity(format!(
                            "invalid fingerprint in {}: {err}",
                            path.display()
                        ))
                    },
                )?);
            }
            _ => {}
        }
    }

    match (server_id, fingerprint) {
        (Some(server_id), Some(fingerprint)) => Ok(Some(IdentityMeta {
            server_id,
            fingerprint,
        })),
        _ => Err(TransportError::Identity(format!(
            "identity metadata in {} is missing server_id or fingerprint",
            path.display()
        ))),
    }
}

fn write_meta(
    path: &Path,
    server_id: ServerId,
    fingerprint: CertificateFingerprint,
) -> Result<(), TransportError> {
    let contents = format!(
        "server_id={server_id}\nfingerprint={}\n",
        fingerprint.to_hex()
    );
    write_file(path, contents.as_bytes(), FileVisibility::Public)
}

fn write_file(path: &Path, bytes: &[u8], visibility: FileVisibility) -> Result<(), TransportError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mode = match visibility {
            FileVisibility::Public => 0o644,
            FileVisibility::Secret => 0o600,
        };
        options.mode(mode);
    }
    let mut file = options.open(path).map_err(|err| io_error(path, &err))?;
    file.write_all(bytes).map_err(|err| io_error(path, &err))?;
    file.sync_all().map_err(|err| io_error(path, &err))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = match visibility {
            FileVisibility::Public => 0o644,
            FileVisibility::Secret => 0o600,
        };
        // `OpenOptionsExt::mode` only applies when creating a new file; enforce
        // the mode for pre-existing files too.
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .map_err(|err| io_error(path, &err))?;
    }
    #[cfg(not(unix))]
    let _ = visibility;
    Ok(())
}

#[cfg(unix)]
fn tighten_dir_permissions(dir: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    // Best effort: the identity directory should not be traversable by other
    // local users. Failure here is not fatal (e.g. unusual filesystems).
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn tighten_dir_permissions(_dir: &Path) {}

fn io_error(path: &Path, err: &std::io::Error) -> TransportError {
    TransportError::Identity(format!("{}: {err}", path.display()))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_sha256_of_certificate() {
        let cert = b"not a real certificate";
        let fingerprint = fingerprint_of(cert);
        let expected: [u8; 32] = Sha256::digest(cert).into();
        assert_eq!(fingerprint.as_bytes(), &expected);
    }

    #[test]
    fn debug_redacts_private_key_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "streamdeck-transport-identity-unit-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let server_id = ServerId::new();
        let identity = ServerIdentity::load_or_generate(&dir, server_id).expect("identity");
        let rendered = format!("{identity:?}");
        assert!(rendered.contains("ServerIdentity"));
        assert!(rendered.contains("fingerprint"));
        assert!(!rendered.contains("key_der: ["));
        let _ = fs::remove_dir_all(&dir);
    }
}
