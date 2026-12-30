//! mDNS discovery metadata shared by server and client.
//!
//! Server identity is a persisted [`ServerId`]; the human-configurable
//! [`DisplayName`] is advertised alongside it. That split lets a user rename
//! "Streaming Rig" without breaking pairing or forcing clients to re-learn the
//! server, and lets several PCs be distinguished even when names collide.
//!
//! Service type: `_streamdeck._udp.local.`
//! TXT keys (all required):
//! `id`, `name`, `proto`, `pv`, `fp`, `pair`, `os`.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    SUPPORTED_PROTOCOL_VERSIONS, ids::ServerId, supported_protocol_versions_label,
    text::DisplayName,
};

/// DNS-SD service type advertised by every `StreamDeck` v2 PC server.
///
/// The transport is QUIC, which runs directly over UDP; there is no TCP
/// listener. The service type intentionally uses `_udp` so network tooling
/// (and Android's multicast handling) classifies it correctly.
pub const MDNS_SERVICE_TYPE: &str = "_streamdeck._udp.local.";

/// TXT key: stable [`ServerId`] (UUID string).
pub const TXT_KEY_ID: &str = "id";
/// TXT key: configurable display name.
pub const TXT_KEY_NAME: &str = "name";
/// TXT key: transport protocol (currently always `quic`).
pub const TXT_KEY_PROTO: &str = "proto";
/// TXT key: application protocol version.
pub const TXT_KEY_PROTOCOL_VERSION: &str = "pv";
/// TXT key: SHA-256 fingerprint of the server's self-signed certificate (DER).
pub const TXT_KEY_FINGERPRINT: &str = "fp";
/// TXT key: pairing mode (`pin` or `disabled`).
pub const TXT_KEY_PAIRING: &str = "pair";
/// TXT key: server operating system (`windows`, `linux`, `macos`, `other`).
pub const TXT_KEY_PLATFORM: &str = "os";

/// Application transport carried over UDP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportProtocol {
    /// QUIC v1 over UDP, TLS 1.3 with a pinned self-signed server certificate.
    #[default]
    Quic,
}

impl TransportProtocol {
    /// Canonical TXT value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quic => "quic",
        }
    }
}

impl fmt::Display for TransportProtocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TransportProtocol {
    type Err = DiscoveryTxtError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "quic" => Ok(Self::Quic),
            other => Err(DiscoveryTxtError::UnsupportedProtocol {
                protocol: other.to_owned(),
            }),
        }
    }
}

/// Whether a new client must pair with a PIN before executing actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingMode {
    /// A six-digit PIN printed by the server is required for new pairings.
    /// Existing paired clients authenticate with their token.
    #[default]
    Pin,
    /// Pairing is disabled (trusted isolated LAN only; not the default).
    Disabled,
}

impl PairingMode {
    /// Canonical TXT value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pin => "pin",
            Self::Disabled => "disabled",
        }
    }
}

impl fmt::Display for PairingMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PairingMode {
    type Err = DiscoveryTxtError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pin" => Ok(Self::Pin),
            "disabled" => Ok(Self::Disabled),
            other => Err(DiscoveryTxtError::InvalidValue {
                key: TXT_KEY_PAIRING,
                reason: format!("unknown pairing mode {other:?}"),
            }),
        }
    }
}

/// Operating system of the PC server, used only for display/badging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerPlatform {
    /// Windows.
    Windows,
    /// Linux.
    Linux,
    /// macOS.
    Macos,
    /// Anything else / unknown.
    #[default]
    Other,
}

impl ServerPlatform {
    /// Platform of the currently compiling target.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Other
        }
    }

    /// Canonical TXT value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Macos => "macos",
            Self::Other => "other",
        }
    }
}

impl fmt::Display for ServerPlatform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ServerPlatform {
    type Err = DiscoveryTxtError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "windows" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "macos" => Ok(Self::Macos),
            "other" => Ok(Self::Other),
            other => Err(DiscoveryTxtError::InvalidValue {
                key: TXT_KEY_PLATFORM,
                reason: format!("unknown platform {other:?}"),
            }),
        }
    }
}

/// Operating system of an Android/desktop client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientPlatform {
    /// Android phone/tablet (primary client).
    #[default]
    Android,
    /// iOS (future).
    Ios,
    /// Windows desktop client.
    Windows,
    /// Linux desktop client.
    Linux,
    /// macOS desktop client.
    Macos,
    /// Anything else.
    Other,
}

impl ClientPlatform {
    /// Platform of the currently compiling target.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Other
        }
    }
}

/// Maximum DNS-SD instance label length on the wire, in bytes (RFC 6763).
pub const MAX_INSTANCE_LABEL_BYTES: usize = 63;

/// Build the mDNS instance label for a server: `"<display name> [<id8>]"`.
///
/// The 8-character suffix keeps multiple servers distinguishable even when the
/// user gives them the same display name. Brackets (rather than a trailing
/// `" (N)"`) are used deliberately: `mdns-sd` treats a trailing parenthesized
/// integer as its own conflict counter and would increment it. The display name
/// is truncated at a UTF-8 boundary to fit the 63-byte DNS-SD label limit.
#[must_use]
pub fn mdns_instance_name(name: &DisplayName, server_id: ServerId) -> String {
    let simple = server_id.as_uuid().simple().to_string();
    let suffix = format!(" [{}]", &simple[..8]);
    let budget = MAX_INSTANCE_LABEL_BYTES.saturating_sub(suffix.len());
    let mut base = String::new();
    for ch in name.as_str().chars() {
        if base.len() + ch.len_utf8() > budget {
            break;
        }
        base.push(ch);
    }
    let base = base.trim_end();
    let base = if base.is_empty() { "StreamDeck" } else { base };
    format!("{base}{suffix}")
}

/// Build the unique mDNS host name for a server: `sd-<server-id-hex>.local.`.
///
/// Deliberately not the OS hostname: the operating system's own mDNS responder
/// may own that name, and two server instances on one PC must not collide.
#[must_use]
pub fn mdns_host_name(server_id: ServerId) -> String {
    format!("sd-{}.local.", server_id.as_uuid().simple())
}

/// TLS server name / certificate SAN for a server: `<server-id-hex>.streamdeck.local`.
///
/// The client pins the certificate fingerprint; a valid DNS name is still used
/// for SNI and standard-compliant certificate generation.
#[must_use]
pub fn tls_server_name(server_id: ServerId) -> String {
    format!("{}.streamdeck.local", server_id.as_uuid().simple())
}

/// Error returned while parsing fingerprint hex.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FingerprintError {
    /// The fingerprint was not 64 hex characters.
    #[error("certificate fingerprint must be {expected} hex characters")]
    InvalidLength {
        /// Expected characters (2 * 32).
        expected: usize,
    },
    /// The fingerprint contained non-hex characters.
    #[error("certificate fingerprint contains non-hex characters")]
    InvalidHex,
}

/// SHA-256 fingerprint of the server's DER-encoded TLS certificate.
///
/// Advertised in mDNS TXT (`fp`) and pinned by the client before pairing. A
/// changed fingerprint for an already-paired [`ServerId`] is treated as an
/// identity change and blocks automatic reconnection until the user re-pairs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CertificateFingerprint([u8; 32]);

impl CertificateFingerprint {
    /// Number of bytes in a SHA-256 digest.
    pub const LEN: usize = 32;
    /// Number of hex characters in the canonical representation.
    pub const HEX_LEN: usize = 64;

    /// Construct from raw digest bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; Self::LEN]) -> Self {
        Self(bytes)
    }

    /// Borrow the raw digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; Self::LEN] {
        &self.0
    }

    /// Canonical lowercase hex representation.
    #[must_use]
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    /// Parse a 64-character hex representation.
    ///
    /// # Errors
    ///
    /// Returns [`FingerprintError`] when the string is not exactly 64 hex
    /// characters.
    pub fn from_hex(value: &str) -> Result<Self, FingerprintError> {
        if value.len() != Self::HEX_LEN {
            return Err(FingerprintError::InvalidLength {
                expected: Self::HEX_LEN,
            });
        }
        let bytes = hex::decode(value).map_err(|_| FingerprintError::InvalidHex)?;
        let digest: [u8; Self::LEN] = bytes.try_into().map_err(|_| FingerprintError::InvalidHex)?;
        Ok(Self(digest))
    }
}

impl fmt::Debug for CertificateFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CertificateFingerprint")
            .field(&self.to_hex())
            .finish()
    }
}

impl fmt::Display for CertificateFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for CertificateFingerprint {
    type Err = FingerprintError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_hex(value)
    }
}

impl TryFrom<String> for CertificateFingerprint {
    type Error = FingerprintError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::from_hex(&value)
    }
}

impl From<CertificateFingerprint> for String {
    fn from(value: CertificateFingerprint) -> Self {
        value.to_hex()
    }
}

impl Serialize for CertificateFingerprint {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for CertificateFingerprint {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::from_hex(&value).map_err(serde::de::Error::custom)
    }
}

/// Error returned while parsing mDNS TXT metadata.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DiscoveryTxtError {
    /// A required TXT key was not present.
    #[error("discovery TXT record is missing required key {key:?}")]
    MissingKey {
        /// Missing TXT key.
        key: &'static str,
    },
    /// A TXT value could not be parsed.
    #[error("invalid discovery TXT value for {key:?}: {reason}")]
    InvalidValue {
        /// TXT key whose value failed validation.
        key: &'static str,
        /// Human-readable parse error.
        reason: String,
    },
    /// The transport protocol is not supported by this build.
    #[error("unsupported discovery transport protocol {protocol:?}")]
    UnsupportedProtocol {
        /// Protocol string advertised by the server.
        protocol: String,
    },
    /// The application protocol version is incompatible.
    #[error(
        "server speaks protocol version {found}, but this build supports protocol versions {supported}"
    )]
    UnsupportedProtocolVersion {
        /// Version advertised by the server.
        found: u16,
        /// Versions supported by this build, formatted for display.
        supported: String,
    },
}

/// Structured contents of the mDNS TXT record for one server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryTxt {
    /// Stable server identity.
    pub server_id: ServerId,
    /// Configurable display name.
    pub name: DisplayName,
    /// Application protocol version.
    pub protocol_version: u16,
    /// Application transport.
    pub protocol: TransportProtocol,
    /// Pinned certificate fingerprint.
    pub fingerprint: CertificateFingerprint,
    /// Whether new clients need a pairing PIN.
    pub pairing: PairingMode,
    /// Server OS, for display.
    pub platform: ServerPlatform,
}

impl DiscoveryTxt {
    /// Convert to key/value pairs for `mdns-sd` registration.
    #[must_use]
    pub fn to_properties(&self) -> Vec<(String, String)> {
        vec![
            (TXT_KEY_ID.to_owned(), self.server_id.to_string()),
            (TXT_KEY_NAME.to_owned(), self.name.to_string()),
            (TXT_KEY_PROTO.to_owned(), self.protocol.to_string()),
            (
                TXT_KEY_PROTOCOL_VERSION.to_owned(),
                self.protocol_version.to_string(),
            ),
            (TXT_KEY_FINGERPRINT.to_owned(), self.fingerprint.to_hex()),
            (TXT_KEY_PAIRING.to_owned(), self.pairing.to_string()),
            (TXT_KEY_PLATFORM.to_owned(), self.platform.to_string()),
        ]
    }

    /// Parse TXT key/value pairs. Keys are matched case-insensitively (per
    /// DNS-SD); unknown keys are ignored for forward compatibility.
    ///
    /// # Errors
    ///
    /// Returns [`DiscoveryTxtError`] when a required key is missing, a value is
    /// malformed, or the transport protocol is unsupported.
    pub fn from_properties<I, K, V>(properties: I) -> Result<Self, DiscoveryTxtError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut map = std::collections::BTreeMap::new();
        for (key, value) in properties {
            map.insert(key.as_ref().to_ascii_lowercase(), value.as_ref().to_owned());
        }

        let get = |key: &'static str| -> Result<&str, DiscoveryTxtError> {
            map.get(key)
                .map(String::as_str)
                .ok_or(DiscoveryTxtError::MissingKey { key })
        };

        let server_id = ServerId::from_str(get(TXT_KEY_ID)?).map_err(|err| {
            DiscoveryTxtError::InvalidValue {
                key: TXT_KEY_ID,
                reason: err.to_string(),
            }
        })?;
        let name = DisplayName::new(get(TXT_KEY_NAME)?).map_err(|err| {
            DiscoveryTxtError::InvalidValue {
                key: TXT_KEY_NAME,
                reason: err.to_string(),
            }
        })?;
        let protocol = TransportProtocol::from_str(get(TXT_KEY_PROTO)?)?;
        let protocol_version = get(TXT_KEY_PROTOCOL_VERSION)?
            .parse::<u16>()
            .map_err(|err| DiscoveryTxtError::InvalidValue {
                key: TXT_KEY_PROTOCOL_VERSION,
                reason: err.to_string(),
            })?;
        let fingerprint =
            CertificateFingerprint::from_hex(get(TXT_KEY_FINGERPRINT)?).map_err(|err| {
                DiscoveryTxtError::InvalidValue {
                    key: TXT_KEY_FINGERPRINT,
                    reason: err.to_string(),
                }
            })?;
        let pairing = PairingMode::from_str(get(TXT_KEY_PAIRING)?)?;
        let platform = ServerPlatform::from_str(get(TXT_KEY_PLATFORM)?)?;

        Ok(Self {
            server_id,
            name,
            protocol_version,
            protocol,
            fingerprint,
            pairing,
            platform,
        })
    }

    /// Check that this build can speak the advertised protocol version.
    ///
    /// # Errors
    ///
    /// Returns [`DiscoveryTxtError::UnsupportedProtocolVersion`] when the
    /// advertised version is outside [`SUPPORTED_PROTOCOL_VERSIONS`].
    pub fn ensure_compatible(&self) -> Result<(), DiscoveryTxtError> {
        if SUPPORTED_PROTOCOL_VERSIONS.contains(&self.protocol_version) {
            Ok(())
        } else {
            Err(DiscoveryTxtError::UnsupportedProtocolVersion {
                found: self.protocol_version,
                supported: supported_protocol_versions_label(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::PROTOCOL_VERSION;

    fn sample() -> DiscoveryTxt {
        DiscoveryTxt {
            server_id: ServerId::new(),
            name: DisplayName::new("Streaming Rig").unwrap(),
            protocol_version: PROTOCOL_VERSION,
            protocol: TransportProtocol::Quic,
            fingerprint: CertificateFingerprint::from_bytes([0xab; 32]),
            pairing: PairingMode::Pin,
            platform: ServerPlatform::Linux,
        }
    }

    #[test]
    fn txt_round_trips() {
        let txt = sample();
        let props = txt.to_properties();
        assert_eq!(props.len(), 7);
        let parsed = DiscoveryTxt::from_properties(props).expect("parse TXT");
        assert_eq!(parsed, txt);
    }

    #[test]
    fn txt_keys_are_case_insensitive_and_unknown_keys_ignored() {
        let txt = sample();
        let props = txt
            .to_properties()
            .into_iter()
            .map(|(k, v)| (k.to_ascii_uppercase(), v))
            .chain(std::iter::once(("future".to_owned(), "value".to_owned())));
        let parsed = DiscoveryTxt::from_properties(props).expect("parse TXT");
        assert_eq!(parsed, txt);
    }

    #[test]
    fn missing_key_is_error() {
        let mut props = sample().to_properties();
        props.retain(|(key, _)| key != TXT_KEY_FINGERPRINT);
        assert_eq!(
            DiscoveryTxt::from_properties(props),
            Err(DiscoveryTxtError::MissingKey {
                key: TXT_KEY_FINGERPRINT
            })
        );
    }

    #[test]
    fn protocol_version_mismatch_is_detected() {
        let mut txt = sample();
        txt.protocol_version = PROTOCOL_VERSION + 1;
        assert_eq!(
            txt.ensure_compatible(),
            Err(DiscoveryTxtError::UnsupportedProtocolVersion {
                found: PROTOCOL_VERSION + 1,
                supported: "8, 9, 10".to_owned()
            })
        );
        txt.protocol_version = PROTOCOL_VERSION - 1;
        assert!(txt.ensure_compatible().is_ok());
    }

    #[test]
    fn fingerprint_hex_round_trips_and_rejects_bad_input() {
        let fp = CertificateFingerprint::from_bytes([0x01; 32]);
        let hex = fp.to_hex();
        assert_eq!(CertificateFingerprint::from_hex(&hex).unwrap(), fp);
        assert!(CertificateFingerprint::from_hex("abcd").is_err());
        assert!(CertificateFingerprint::from_hex(&"z".repeat(64)).is_err());
    }

    #[test]
    fn display_name_fits_txt_length_limit() {
        // DNS-SD TXT strings are capped at 255 bytes, including the key.
        let name = DisplayName::new("🚀".repeat(DisplayName::MAX_LEN)).unwrap();
        assert!(TXT_KEY_NAME.len() + name.as_str().len() <= 255);
    }

    #[test]
    fn instance_name_disambiguates_and_fits_wire_limit() {
        let id = ServerId::new();
        let simple = id.as_uuid().simple().to_string();
        let name = DisplayName::new("Streaming Rig").unwrap();
        let instance = mdns_instance_name(&name, id);
        assert!(instance.starts_with("Streaming Rig ["));
        assert!(instance.ends_with(&format!("[{}]", &simple[..8])));
        assert!(instance.len() <= MAX_INSTANCE_LABEL_BYTES);
        // Not a trailing " (N)" conflict counter.
        assert!(!instance.ends_with(')'));

        let long = DisplayName::new("🚀".repeat(DisplayName::MAX_LEN)).unwrap();
        let instance = mdns_instance_name(&long, id);
        assert!(instance.len() <= MAX_INSTANCE_LABEL_BYTES);
        assert!(instance.contains(&simple[..8]));

        let host = mdns_host_name(id);
        assert!(host.starts_with("sd-"));
        assert!(host.ends_with(".local."));
        assert!(host.len() <= 255);
        let tls = tls_server_name(id);
        assert!(tls.ends_with(".streamdeck.local"));
        assert!(tls.len() <= 253);
    }
}
