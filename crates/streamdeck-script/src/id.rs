//! Validated script identifiers.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum length of a [`ScriptId`].
pub const MAX_SCRIPT_ID_LEN: usize = 64;

/// Error returned when a script identifier is malformed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScriptIdError {
    /// The value was empty.
    #[error("script id must not be empty")]
    Empty,
    /// The value exceeded [`MAX_SCRIPT_ID_LEN`].
    #[error("script id must be at most {max} characters long")]
    TooLong {
        /// Maximum permitted length.
        max: usize,
    },
    /// The first or last character was not an alphanumeric.
    #[error("script id must start and end with a lowercase ASCII letter or digit")]
    InvalidBoundary,
    /// A character outside `[a-z0-9._-]` was found.
    #[error("script id contains invalid character {ch:?} (allowed: a-z, 0-9, '.', '_', '-')")]
    InvalidCharacter {
        /// Rejected character.
        ch: char,
    },
}

/// Stable identifier of a configured script.
///
/// Rules match the protocol's action IDs: 1–64 characters from
/// `[a-z0-9._-]`, starting and ending with a lowercase ASCII letter or digit.
/// Clients never send script IDs directly; actions reference them server-side.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ScriptId(String);

impl ScriptId {
    /// Validate and construct a script identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ScriptIdError`] when the value is empty, too long, or contains
    /// characters or boundaries outside the permitted set.
    pub fn new(value: impl Into<String>) -> Result<Self, ScriptIdError> {
        let value = value.into();
        validate_script_id(&value)?;
        Ok(Self(value))
    }

    /// View the identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn validate_script_id(value: &str) -> Result<(), ScriptIdError> {
    if value.is_empty() {
        return Err(ScriptIdError::Empty);
    }
    if value.len() > MAX_SCRIPT_ID_LEN {
        return Err(ScriptIdError::TooLong {
            max: MAX_SCRIPT_ID_LEN,
        });
    }
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return Err(ScriptIdError::Empty);
    };
    let last = value.chars().last().unwrap_or(first);
    if !first.is_ascii_alphanumeric() || !last.is_ascii_alphanumeric() {
        return Err(ScriptIdError::InvalidBoundary);
    }
    for ch in value.chars() {
        if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '-')) {
            return Err(ScriptIdError::InvalidCharacter { ch });
        }
    }
    Ok(())
}

impl fmt::Display for ScriptId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ScriptId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for ScriptId {
    type Err = ScriptIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<String> for ScriptId {
    type Error = ScriptIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<ScriptId> for String {
    fn from(value: ScriptId) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn accepts_valid_ids() {
        for raw in ["a", "obs_record", "obs.record-toggle", "x1", "hello_python"] {
            let id = ScriptId::new(raw).unwrap();
            assert_eq!(id.as_str(), raw);
            assert_eq!(id.to_string(), raw);
            assert_eq!(raw.parse::<ScriptId>().unwrap(), id);
        }
    }

    #[test]
    fn rejects_invalid_ids() {
        assert_eq!(ScriptId::new(""), Err(ScriptIdError::Empty));
        assert_eq!(
            ScriptId::new(".hidden"),
            Err(ScriptIdError::InvalidBoundary)
        );
        assert_eq!(
            ScriptId::new("trailing-"),
            Err(ScriptIdError::InvalidBoundary)
        );
        assert_eq!(
            ScriptId::new("Upper.Case"),
            Err(ScriptIdError::InvalidCharacter { ch: 'U' })
        );
        assert_eq!(
            ScriptId::new("has space"),
            Err(ScriptIdError::InvalidCharacter { ch: ' ' })
        );
        assert!(matches!(
            ScriptId::new("a".repeat(MAX_SCRIPT_ID_LEN + 1)),
            Err(ScriptIdError::TooLong { .. })
        ));
    }

    #[test]
    fn serde_round_trip_validates() {
        let id = ScriptId::new("obs_scene").unwrap();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"obs_scene\"");
        assert_eq!(serde_json::from_str::<ScriptId>(&json).unwrap(), id);
        assert!(serde_json::from_str::<ScriptId>("\"Bad Id\"").is_err());
    }
}
