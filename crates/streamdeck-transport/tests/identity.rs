//! Identity persistence, validation, and file-permission tests (server feature).

#![cfg(feature = "server")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use streamdeck_protocol::{CertificateFingerprint, ServerId};
use streamdeck_transport::{
    IDENTITY_CERT_FILE, IDENTITY_KEY_FILE, IDENTITY_META_FILE, ServerIdentity, TransportError,
};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "streamdeck-transport-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn identity_is_generated_persisted_and_stable() {
    let dir = temp_dir("stable");
    let server_id = ServerId::new();

    let first = ServerIdentity::load_or_generate(&dir, server_id).expect("generate identity");
    assert_eq!(first.server_id(), server_id);
    assert!(!first.cert_der().is_empty());
    assert_eq!(
        first.tls_server_name(),
        streamdeck_protocol::tls_server_name(server_id)
    );
    assert!(dir.join(IDENTITY_CERT_FILE).is_file());
    assert!(dir.join(IDENTITY_KEY_FILE).is_file());
    assert!(dir.join(IDENTITY_META_FILE).is_file());

    // Fingerprint is the SHA-256 of the DER certificate and round-trips as hex.
    let fingerprint = first.fingerprint();
    assert_eq!(
        CertificateFingerprint::from_hex(&fingerprint.to_hex()).unwrap(),
        fingerprint
    );
    let cert = first.cert_der().to_vec();

    let reloaded = ServerIdentity::load_or_generate(&dir, server_id).expect("reload identity");
    assert_eq!(reloaded.server_id(), server_id);
    assert_eq!(reloaded.fingerprint(), fingerprint);
    assert_eq!(reloaded.cert_der(), cert.as_slice());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let key_mode = fs::metadata(dir.join(IDENTITY_KEY_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(key_mode, 0o600, "private key must be owner-only");
        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700, "identity directory must be owner-only");
    }

    cleanup(&dir);
}

#[test]
fn identity_for_another_server_id_is_rejected_without_rotating() {
    let dir = temp_dir("mismatch");
    let server_id = ServerId::new();
    let original = ServerIdentity::load_or_generate(&dir, server_id).expect("generate identity");
    let fingerprint = original.fingerprint();
    let cert = original.cert_der().to_vec();

    let requested = ServerId::new();
    match ServerIdentity::load_or_generate(&dir, requested) {
        Err(TransportError::IdentityMismatch {
            stored,
            requested: got,
        }) => {
            assert_eq!(stored, server_id);
            assert_eq!(got, requested);
        }
        other => panic!("expected IdentityMismatch, got {other:?}"),
    }

    // The stored identity must be untouched and still load for its owner.
    let reloaded = ServerIdentity::load_or_generate(&dir, server_id).expect("identity preserved");
    assert_eq!(reloaded.fingerprint(), fingerprint);
    assert_eq!(reloaded.cert_der(), cert.as_slice());

    cleanup(&dir);
}

#[test]
fn incomplete_identity_is_rejected_and_not_overwritten() {
    let dir = temp_dir("incomplete");
    let server_id = ServerId::new();
    let identity = ServerIdentity::load_or_generate(&dir, server_id).expect("generate identity");
    let cert = identity.cert_der().to_vec();

    fs::remove_file(dir.join(IDENTITY_KEY_FILE)).unwrap();
    match ServerIdentity::load_or_generate(&dir, server_id) {
        Err(TransportError::Identity(message)) => {
            assert!(
                message.contains("incomplete identity"),
                "unexpected message: {message}"
            );
        }
        other => panic!("expected Identity error, got {other:?}"),
    }
    // The orphaned certificate must not have been silently replaced.
    assert_eq!(fs::read(dir.join(IDENTITY_CERT_FILE)).unwrap(), cert);

    cleanup(&dir);
}

#[test]
fn metadata_fingerprint_mismatch_is_rejected() {
    let dir = temp_dir("tampered-meta");
    let server_id = ServerId::new();
    let identity = ServerIdentity::load_or_generate(&dir, server_id).expect("generate identity");
    let real = identity.fingerprint().to_hex();
    let meta_path = dir.join(IDENTITY_META_FILE);
    let meta = fs::read_to_string(&meta_path).unwrap();
    let tampered = meta.replace(&real, &"00".repeat(32));
    assert_ne!(meta, tampered);
    fs::write(&meta_path, tampered).unwrap();

    match ServerIdentity::load_or_generate(&dir, server_id) {
        Err(TransportError::Identity(message)) => {
            assert!(
                message.contains("does not match the stored certificate"),
                "unexpected message: {message}"
            );
        }
        other => panic!("expected Identity error, got {other:?}"),
    }

    cleanup(&dir);
}

#[test]
fn metadata_is_recovered_when_missing() {
    let dir = temp_dir("missing-meta");
    let server_id = ServerId::new();
    let identity = ServerIdentity::load_or_generate(&dir, server_id).expect("generate identity");
    fs::remove_file(dir.join(IDENTITY_META_FILE)).unwrap();

    let reloaded = ServerIdentity::load_or_generate(&dir, server_id).expect("recover metadata");
    assert_eq!(reloaded.fingerprint(), identity.fingerprint());
    assert!(dir.join(IDENTITY_META_FILE).is_file());

    cleanup(&dir);
}
