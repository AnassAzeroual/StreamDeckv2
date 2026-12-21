//! Strongly typed identifiers and secret-bearing wire newtypes.
//!
//! Identifier newtypes make it a compile error to pass a [`ClientId`] where a
//! [`RequestId`] is expected. String identifiers are validated at construction
//! and during deserialization, so an invalid value cannot cross the wire.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

macro_rules! define_uuid_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        #[allow(clippy::new_without_default)]
        impl $name {
            /// Generate a fresh random (v4) identifier.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// Wrap an existing UUID.
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Borrow the underlying UUID.
            #[must_use]
            pub const fn as_uuid(&self) -> &Uuid {
                &self.0
            }

            /// Consume the newtype and return the underlying UUID.
            #[must_use]
            pub const fn into_uuid(self) -> Uuid {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(value).map(Self)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

define_uuid_id!(
    /// Stable identity of a PC server, persisted across restarts and IP changes.
    ServerId
);
define_uuid_id!(
    /// Stable identity of a paired Android client.
    ClientId
);
define_uuid_id!(
    /// Stable identity of a portable profile.
    ProfileId
);
define_uuid_id!(
    /// Idempotency key and correlation ID for one client request.
    RequestId
);
define_uuid_id!(
    /// Identity of one action execution (one client request may be deduplicated
    /// or queued, but a run is unique).
    RunId
);
define_uuid_id!(
    /// Identity of one authenticated server connection.
    SessionId
);

/// Maximum length of a validated action identifier.
pub const MAX_ACTION_ID_LEN: usize = 64;

/// Error returned when a string is not a valid action identifier.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ActionIdError {
    /// The value was empty.
    #[error("action id must not be empty")]
    Empty,
    /// The value exceeded [`MAX_ACTION_ID_LEN`].
    #[error("action id must be at most {max} characters long")]
    TooLong {
        /// Maximum permitted length.
        max: usize,
    },
    /// The first or last character was a separator rather than an alphanumeric.
    #[error("action id must start and end with a lowercase ASCII letter or digit")]
    InvalidBoundary,
    /// A character outside `[a-z0-9._-]` was found.
    #[error("action id contains invalid character {ch:?} (allowed: a-z, 0-9, '.', '_', '-')")]
    InvalidCharacter {
        /// The rejected character.
        ch: char,
    },
}

/// Stable, human-readable identifier of a server-side action.
///
/// Valid examples: `mic.toggle`, `obs-record`, `volume_up`.
/// The identifier is the *only* action-related value a client may send to the
/// server; script paths, arguments and execution details never cross the wire.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ActionId(String);

impl ActionId {
    /// Validate and construct an action identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ActionIdError`] when the identifier is empty, too long, does
    /// not start and end with an ASCII alphanumeric, or contains characters
    /// outside lowercase ASCII letters, digits, `.`, `_`, and `-`.
    pub fn new(value: impl Into<String>) -> Result<Self, ActionIdError> {
        let value = value.into();
        validate_action_id(&value)?;
        Ok(Self(value))
    }

    /// View the identifier as a string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn validate_action_id(value: &str) -> Result<(), ActionIdError> {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return Err(ActionIdError::Empty);
    };
    if value.len() > MAX_ACTION_ID_LEN {
        return Err(ActionIdError::TooLong {
            max: MAX_ACTION_ID_LEN,
        });
    }
    let last = value.chars().next_back().unwrap_or(first);
    if !first.is_ascii_alphanumeric() || !last.is_ascii_alphanumeric() {
        return Err(ActionIdError::InvalidBoundary);
    }
    for ch in value.chars() {
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-')) {
            return Err(ActionIdError::InvalidCharacter { ch });
        }
    }
    Ok(())
}

impl fmt::Display for ActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ActionId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for ActionId {
    type Err = ActionIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<String> for ActionId {
    type Error = ActionIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<ActionId> for String {
    fn from(value: ActionId) -> Self {
        value.0
    }
}

/// Error returned when a client token is malformed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ClientTokenError {
    /// The token was shorter than the minimum accepted length.
    #[error("client token is too short (minimum {min} characters)")]
    TooShort {
        /// Minimum accepted length.
        min: usize,
    },
    /// The token exceeded the maximum accepted length.
    #[error("client token is too long (maximum {max} characters)")]
    TooLong {
        /// Maximum accepted length.
        max: usize,
    },
    /// The token contained a character outside the base64url alphabet.
    #[error("client token contains an invalid character")]
    InvalidCharacter,
}

/// Opaque bearer token issued after successful pairing.
///
/// The value is only ever sent inside the pinned TLS/QUIC channel. Its `Debug`
/// representation is redacted so it cannot leak through structured logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ClientToken(String);

impl ClientToken {
    /// Minimum accepted token length.
    pub const MIN_LEN: usize = 32;
    /// Maximum accepted token length.
    pub const MAX_LEN: usize = 128;

    /// Validate and construct a client token.
    ///
    /// # Errors
    ///
    /// Returns [`ClientTokenError`] when the token is shorter than
    /// [`Self::MIN_LEN`], longer than [`Self::MAX_LEN`], or contains characters
    /// other than ASCII alphanumerics, `-`, and `_`.
    pub fn new(value: impl Into<String>) -> Result<Self, ClientTokenError> {
        let value = value.into();
        if value.len() < Self::MIN_LEN {
            return Err(ClientTokenError::TooShort { min: Self::MIN_LEN });
        }
        if value.len() > Self::MAX_LEN {
            return Err(ClientTokenError::TooLong { max: Self::MAX_LEN });
        }
        if !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(ClientTokenError::InvalidCharacter);
        }
        Ok(Self(value))
    }

    /// Access the secret value. Callers must not log the result.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ClientToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ClientToken(<redacted>)")
    }
}

impl TryFrom<String> for ClientToken {
    type Error = ClientTokenError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<ClientToken> for String {
    fn from(value: ClientToken) -> Self {
        value.0
    }
}

/// Error returned when a pairing PIN is malformed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PairingPinError {
    /// A pairing PIN is exactly six ASCII digits.
    #[error("pairing PIN must be exactly {expected} digits")]
    InvalidFormat {
        /// Expected number of digits.
        expected: usize,
    },
}

/// One-time six-digit pairing PIN shown on the PC and entered on the phone.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PairingPin(String);

impl PairingPin {
    /// Number of digits in a pairing PIN.
    pub const DIGITS: usize = 6;

    /// Validate and construct a pairing PIN.
    ///
    /// # Errors
    ///
    /// Returns [`PairingPinError::InvalidFormat`] unless the value is exactly
    /// [`Self::DIGITS`] ASCII digits.
    pub fn new(value: impl Into<String>) -> Result<Self, PairingPinError> {
        let value = value.into();
        if value.len() != Self::DIGITS || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(PairingPinError::InvalidFormat {
                expected: Self::DIGITS,
            });
        }
        Ok(Self(value))
    }

    /// Access the PIN. Callers must not log the result.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PairingPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingPin(<redacted>)")
    }
}

impl TryFrom<String> for PairingPin {
    type Error = PairingPinError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<PairingPin> for String {
    fn from(value: PairingPin) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn action_ids_accept_expected_shapes() {
        for value in ["mic.toggle", "obs-record", "volume_up", "a1", "x"] {
            let id = ActionId::new(value).expect("valid action id");
            assert_eq!(id.as_str(), value);
        }
    }

    #[test]
    fn action_ids_reject_invalid_shapes() {
        assert_eq!(ActionId::new(""), Err(ActionIdError::Empty));
        assert_eq!(
            ActionId::new(".hidden"),
            Err(ActionIdError::InvalidBoundary)
        );
        assert_eq!(
            ActionId::new("trailing-"),
            Err(ActionIdError::InvalidBoundary)
        );
        assert_eq!(
            ActionId::new("Upper.Case"),
            Err(ActionIdError::InvalidCharacter { ch: 'U' })
        );
        assert_eq!(
            ActionId::new("a".repeat(MAX_ACTION_ID_LEN + 1)),
            Err(ActionIdError::TooLong {
                max: MAX_ACTION_ID_LEN
            })
        );
    }

    #[test]
    fn action_id_serde_round_trip_validates() {
        let id: ActionId = serde_json::from_str("\"mic.toggle\"").expect("valid id");
        assert_eq!(id.as_str(), "mic.toggle");
        assert_eq!(
            serde_json::to_string(&id).expect("serialize"),
            "\"mic.toggle\""
        );
        assert!(serde_json::from_str::<ActionId>("\"Bad Id\"").is_err());
    }

    #[test]
    fn tokens_are_redacted_in_debug_output() {
        let token = ClientToken::new("a".repeat(ClientToken::MIN_LEN)).expect("valid token");
        assert_eq!(format!("{token:?}"), "ClientToken(<redacted>)");
        assert_eq!(token.expose_secret().len(), ClientToken::MIN_LEN);
    }

    #[test]
    fn pairing_pin_requires_six_digits() {
        assert!(PairingPin::new("123456").is_ok());
        assert!(PairingPin::new("12345").is_err());
        assert!(PairingPin::new("12a456").is_err());
        assert_eq!(
            format!("{:?}", PairingPin::new("123456").unwrap()),
            "PairingPin(<redacted>)"
        );
    }

    #[test]
    fn uuid_ids_round_trip_through_json() {
        let id = ServerId::new();
        let json = serde_json::to_string(&id).expect("serialize");
        let parsed: ServerId = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(id, parsed);
    }
}
