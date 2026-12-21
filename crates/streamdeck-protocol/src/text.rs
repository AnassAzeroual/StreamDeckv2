//! Validated text, color, slot, time, and revision newtypes.
//!
//! Keeping validation at the newtype boundary means a `DisplayName` in a
//! struct is always safe to show, a `ColorHex` is always a valid CSS hex color,
//! and profile labels cannot contain control characters or terminal escapes.

use std::{
    fmt,
    str::FromStr,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum characters in a server, action, profile, or client display name.
pub const MAX_DISPLAY_NAME_CHARS: usize = 48;
/// Maximum characters in a profile key label.
pub const MAX_KEY_LABEL_CHARS: usize = 32;

/// Error returned when a user-visible text value fails validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TextError {
    /// The value was empty.
    #[error("{kind} must not be empty")]
    Empty {
        /// Human-readable kind of value.
        kind: &'static str,
    },
    /// The value was too long.
    #[error("{kind} must be at most {max} characters long")]
    TooLong {
        /// Human-readable kind of value.
        kind: &'static str,
        /// Maximum accepted character count.
        max: usize,
    },
    /// The value contained a control character (including newline/tab).
    #[error("{kind} must not contain control characters")]
    ControlCharacter {
        /// Human-readable kind of value.
        kind: &'static str,
    },
    /// The value had leading or trailing whitespace.
    #[error("{kind} must not start or end with whitespace")]
    SurroundingWhitespace {
        /// Human-readable kind of value.
        kind: &'static str,
    },
}

fn validate_text(value: &str, kind: &'static str, max: usize) -> Result<(), TextError> {
    if value.is_empty() {
        return Err(TextError::Empty { kind });
    }
    if value.chars().count() > max {
        return Err(TextError::TooLong { kind, max });
    }
    if value.chars().any(char::is_control) {
        return Err(TextError::ControlCharacter { kind });
    }
    if value.trim() != value {
        return Err(TextError::SurroundingWhitespace { kind });
    }
    Ok(())
}

macro_rules! validated_text {
    ($(#[$meta:meta])* $name:ident, $kind:literal, $max:expr) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Maximum accepted character count.
            pub const MAX_LEN: usize = $max;

            /// Validate and construct the value.
            ///
            /// # Errors
            ///
            /// Returns [`TextError`] when the value is empty, exceeds
            /// [`Self::MAX_LEN`] characters, contains control characters, or has
            /// surrounding whitespace.
            pub fn new(value: impl Into<String>) -> Result<Self, TextError> {
                let value = value.into();
                validate_text(&value, $kind, $max)?;
                Ok(Self(value))
            }

            /// View the validated text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = TextError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = TextError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

validated_text!(
    /// Human-readable, user-configurable name of a server, action, or client.
    /// Newlines and control characters are rejected, so the value is safe for
    /// logs, UI labels, and mDNS TXT records.
    DisplayName,
    "display name",
    MAX_DISPLAY_NAME_CHARS
);
validated_text!(
    /// Name of a portable profile.
    ProfileName,
    "profile name",
    MAX_DISPLAY_NAME_CHARS
);
validated_text!(
    /// Text shown on one deck key.
    KeyLabel,
    "key label",
    MAX_KEY_LABEL_CHARS
);

/// Error returned when a color is not a `#rrggbb` hex value.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("color must be a #rrggbb hex value")]
pub struct ColorError;

/// A validated `#rrggbb` color, normalized to lowercase.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ColorHex(String);

impl ColorHex {
    /// Parse and normalize a `#rrggbb` color.
    ///
    /// # Errors
    ///
    /// Returns [`ColorError`] when the value is not exactly `#` followed by six
    /// hex digits.
    pub fn new(value: impl Into<String>) -> Result<Self, ColorError> {
        let value = value.into();
        let bytes = value.as_bytes();
        if bytes.len() != 7 || bytes[0] != b'#' || !bytes[1..].iter().all(u8::is_ascii_hexdigit) {
            return Err(ColorError);
        }
        Ok(Self(value.to_ascii_lowercase()))
    }

    /// View the normalized `#rrggbb` string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ColorHex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ColorHex {
    type Err = ColorError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl TryFrom<String> for ColorHex {
    type Error = ColorError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<ColorHex> for String {
    fn from(value: ColorHex) -> Self {
        value.0
    }
}

/// A slot (row-major cell index) inside a profile grid.
///
/// The range is checked against the owning [`crate::profile::GridLayout`]; the
/// newtype keeps raw slot numbers from being confused with counts or coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SlotIndex(u16);

impl SlotIndex {
    /// Wrap a raw slot index.
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    /// Raw zero-based index.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Convert to `usize` for indexing.
    #[must_use]
    pub fn as_usize(self) -> usize {
        usize::from(self.0)
    }
}

impl fmt::Display for SlotIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Milliseconds since the Unix epoch (UTC).
///
/// A plain integer avoids a serialization/clock dependency in the protocol and
/// is unambiguous across Rust, TypeScript, and Android.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TimestampMs(u64);

impl TimestampMs {
    /// Construct from epoch milliseconds.
    #[must_use]
    pub const fn from_unix_ms(value: u64) -> Self {
        Self(value)
    }

    /// Current wall-clock time, saturating to the epoch if the system clock is
    /// before 1970.
    #[must_use]
    pub fn now() -> Self {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self(u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
    }

    /// Raw epoch milliseconds.
    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }
}

impl fmt::Display for TimestampMs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Monotonically increasing revision of the server's action-state store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StateRevision(u64);

impl StateRevision {
    /// Initial revision.
    pub const INITIAL: Self = Self(0);

    /// Construct from a raw revision.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Raw revision value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Return the next revision, saturating at `u64::MAX`.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

impl fmt::Display for StateRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn display_names_are_trimmed_and_control_free() {
        assert!(DisplayName::new("Streaming Rig").is_ok());
        assert!(matches!(DisplayName::new(""), Err(TextError::Empty { .. })));
        assert!(matches!(
            DisplayName::new(" bad"),
            Err(TextError::SurroundingWhitespace { .. })
        ));
        assert!(matches!(
            DisplayName::new("bad\nname"),
            Err(TextError::ControlCharacter { .. })
        ));
        assert!(DisplayName::new("x".repeat(MAX_DISPLAY_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn color_hex_normalizes_and_validates() {
        assert_eq!(ColorHex::new("#AABBCC").expect("valid").as_str(), "#aabbcc");
        assert!(ColorHex::new("aabbcc").is_err());
        assert!(ColorHex::new("#abcd").is_err());
        assert!(ColorHex::new("#gggggg").is_err());
        assert!(serde_json::from_str::<ColorHex>("\"#112233\"").is_ok());
        assert!(serde_json::from_str::<ColorHex>("\"red\"").is_err());
    }

    #[test]
    fn timestamps_and_revisions_are_transparent_ints() {
        let ts = TimestampMs::from_unix_ms(1_700_000_000_000);
        assert_eq!(serde_json::to_string(&ts).unwrap(), "1700000000000");
        assert_eq!(StateRevision::new(7).next(), StateRevision::new(8));
        assert_eq!(StateRevision::new(u64::MAX).next().get(), u64::MAX);
    }

    #[test]
    fn slot_index_is_transparent() {
        let slot = SlotIndex::new(12);
        assert_eq!(serde_json::to_string(&slot).unwrap(), "12");
        assert_eq!(slot.as_usize(), 12);
    }
}
