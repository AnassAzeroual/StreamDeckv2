//! Key names, chords, and single-key targets.
//!
//! The parser accepts human-friendly names (case-insensitive, ignoring `_`,
//! `-`, and whitespace) and maps them to `enigo::Key` values without exposing
//! enigo types in the public DSL. See the crate-level documentation for the
//! full alias table.

use std::{fmt, str::FromStr};

use enigo::Key;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

/// A keyboard modifier that can be held for a chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Modifier {
    /// Control (`ctrl`, `control`).
    Ctrl,
    /// Shift (`shift`).
    Shift,
    /// Alt / Option (`alt`, `option`).
    Alt,
    /// Meta / Windows / Command (`meta`, `super`, `win`, `windows`, `cmd`, `command`).
    Meta,
}

impl Modifier {
    /// All modifiers in canonical press order.
    pub const ALL: [Self; 4] = [Self::Ctrl, Self::Shift, Self::Alt, Self::Meta];

    /// Canonical lowercase token used in serialized chords.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ctrl => "ctrl",
            Self::Shift => "shift",
            Self::Alt => "alt",
            Self::Meta => "meta",
        }
    }

    pub(crate) const fn enigo_key(self) -> Key {
        match self {
            Self::Ctrl => Key::Control,
            Self::Shift => Key::Shift,
            Self::Alt => Key::Alt,
            Self::Meta => Key::Meta,
        }
    }
}

impl fmt::Display for Modifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A non-modifier key that can be tapped or held.
///
/// Letters and digits are represented as [`NamedKey::Char`] (lowercase for
/// letters; use a [`KeyChord`] with `shift` for shifted characters). Keys that
/// are not listed here can be entered as text with [`crate::MacroOp::Text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedKey {
    /// A single character key (ASCII letters are stored lowercase; digits and
    /// supported punctuation are stored as-is).
    Char(char),
    /// Function key F1.
    F1,
    /// Function key F2.
    F2,
    /// Function key F3.
    F3,
    /// Function key F4.
    F4,
    /// Function key F5.
    F5,
    /// Function key F6.
    F6,
    /// Function key F7.
    F7,
    /// Function key F8.
    F8,
    /// Function key F9.
    F9,
    /// Function key F10.
    F10,
    /// Function key F11.
    F11,
    /// Function key F12.
    F12,
    /// Function key F13.
    F13,
    /// Function key F14.
    F14,
    /// Function key F15.
    F15,
    /// Function key F16.
    F16,
    /// Function key F17.
    F17,
    /// Function key F18.
    F18,
    /// Function key F19.
    F19,
    /// Function key F20.
    F20,
    /// Enter / Return.
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Caps Lock.
    CapsLock,
    /// Space.
    Space,
    /// Backspace.
    Backspace,
    /// Delete.
    Delete,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Volume up.
    VolumeUp,
    /// Volume down.
    VolumeDown,
    /// Volume mute.
    VolumeMute,
    /// Next track / media next.
    MediaNext,
    /// Previous track / media previous.
    MediaPrev,
    /// Play/pause media.
    MediaPlayPause,
    /// Stop media.
    MediaStop,
    /// Numpad 0.
    Numpad0,
    /// Numpad 1.
    Numpad1,
    /// Numpad 2.
    Numpad2,
    /// Numpad 3.
    Numpad3,
    /// Numpad 4.
    Numpad4,
    /// Numpad 5.
    Numpad5,
    /// Numpad 6.
    Numpad6,
    /// Numpad 7.
    Numpad7,
    /// Numpad 8.
    Numpad8,
    /// Numpad 9.
    Numpad9,
    /// Numpad add.
    NumpadAdd,
    /// Numpad subtract.
    NumpadSubtract,
    /// Numpad multiply.
    NumpadMultiply,
    /// Numpad divide.
    NumpadDivide,
    /// Numpad decimal separator.
    NumpadDecimal,
}

impl NamedKey {
    /// Canonical token used in serialized key names/chords.
    #[must_use]
    pub fn token(self) -> String {
        match self {
            Self::Char(c) => punctuation_name(c).map_or_else(|| c.to_string(), str::to_owned),
            Self::F1 => "f1".to_owned(),
            Self::F2 => "f2".to_owned(),
            Self::F3 => "f3".to_owned(),
            Self::F4 => "f4".to_owned(),
            Self::F5 => "f5".to_owned(),
            Self::F6 => "f6".to_owned(),
            Self::F7 => "f7".to_owned(),
            Self::F8 => "f8".to_owned(),
            Self::F9 => "f9".to_owned(),
            Self::F10 => "f10".to_owned(),
            Self::F11 => "f11".to_owned(),
            Self::F12 => "f12".to_owned(),
            Self::F13 => "f13".to_owned(),
            Self::F14 => "f14".to_owned(),
            Self::F15 => "f15".to_owned(),
            Self::F16 => "f16".to_owned(),
            Self::F17 => "f17".to_owned(),
            Self::F18 => "f18".to_owned(),
            Self::F19 => "f19".to_owned(),
            Self::F20 => "f20".to_owned(),
            Self::Enter => "enter".to_owned(),
            Self::Escape => "escape".to_owned(),
            Self::Tab => "tab".to_owned(),
            Self::CapsLock => "capslock".to_owned(),
            Self::Space => "space".to_owned(),
            Self::Backspace => "backspace".to_owned(),
            Self::Delete => "delete".to_owned(),
            Self::Home => "home".to_owned(),
            Self::End => "end".to_owned(),
            Self::PageUp => "pageup".to_owned(),
            Self::PageDown => "pagedown".to_owned(),
            Self::Up => "up".to_owned(),
            Self::Down => "down".to_owned(),
            Self::Left => "left".to_owned(),
            Self::Right => "right".to_owned(),
            Self::VolumeUp => "volumeup".to_owned(),
            Self::VolumeDown => "volumedown".to_owned(),
            Self::VolumeMute => "volumemute".to_owned(),
            Self::MediaNext => "medianext".to_owned(),
            Self::MediaPrev => "mediaprev".to_owned(),
            Self::MediaPlayPause => "mediaplaypause".to_owned(),
            Self::MediaStop => "mediastop".to_owned(),
            Self::Numpad0 => "numpad0".to_owned(),
            Self::Numpad1 => "numpad1".to_owned(),
            Self::Numpad2 => "numpad2".to_owned(),
            Self::Numpad3 => "numpad3".to_owned(),
            Self::Numpad4 => "numpad4".to_owned(),
            Self::Numpad5 => "numpad5".to_owned(),
            Self::Numpad6 => "numpad6".to_owned(),
            Self::Numpad7 => "numpad7".to_owned(),
            Self::Numpad8 => "numpad8".to_owned(),
            Self::Numpad9 => "numpad9".to_owned(),
            Self::NumpadAdd => "numpadadd".to_owned(),
            Self::NumpadSubtract => "numpadsubtract".to_owned(),
            Self::NumpadMultiply => "numpadmultiply".to_owned(),
            Self::NumpadDivide => "numpaddivide".to_owned(),
            Self::NumpadDecimal => "numpaddecimal".to_owned(),
        }
    }

    pub(crate) const fn enigo_key(self) -> Key {
        match self {
            Self::Char(c) => Key::Unicode(c),
            Self::F1 => Key::F1,
            Self::F2 => Key::F2,
            Self::F3 => Key::F3,
            Self::F4 => Key::F4,
            Self::F5 => Key::F5,
            Self::F6 => Key::F6,
            Self::F7 => Key::F7,
            Self::F8 => Key::F8,
            Self::F9 => Key::F9,
            Self::F10 => Key::F10,
            Self::F11 => Key::F11,
            Self::F12 => Key::F12,
            Self::F13 => Key::F13,
            Self::F14 => Key::F14,
            Self::F15 => Key::F15,
            Self::F16 => Key::F16,
            Self::F17 => Key::F17,
            Self::F18 => Key::F18,
            Self::F19 => Key::F19,
            Self::F20 => Key::F20,
            Self::Enter => Key::Return,
            Self::Escape => Key::Escape,
            Self::Tab => Key::Tab,
            Self::CapsLock => Key::CapsLock,
            Self::Space => Key::Space,
            Self::Backspace => Key::Backspace,
            Self::Delete => Key::Delete,
            Self::Home => Key::Home,
            Self::End => Key::End,
            Self::PageUp => Key::PageUp,
            Self::PageDown => Key::PageDown,
            Self::Up => Key::UpArrow,
            Self::Down => Key::DownArrow,
            Self::Left => Key::LeftArrow,
            Self::Right => Key::RightArrow,
            Self::VolumeUp => Key::VolumeUp,
            Self::VolumeDown => Key::VolumeDown,
            Self::VolumeMute => Key::VolumeMute,
            Self::MediaNext => Key::MediaNextTrack,
            Self::MediaPrev => Key::MediaPrevTrack,
            Self::MediaPlayPause => Key::MediaPlayPause,
            // Enigo's macOS backend has no MediaStop key (NX_KEYTYPE has no
            // stop code); Play/Pause is the closest available media control.
            #[cfg(target_os = "macos")]
            Self::MediaStop => Key::MediaPlayPause,
            #[cfg(not(target_os = "macos"))]
            Self::MediaStop => Key::MediaStop,
            Self::Numpad0 => Key::Numpad0,
            Self::Numpad1 => Key::Numpad1,
            Self::Numpad2 => Key::Numpad2,
            Self::Numpad3 => Key::Numpad3,
            Self::Numpad4 => Key::Numpad4,
            Self::Numpad5 => Key::Numpad5,
            Self::Numpad6 => Key::Numpad6,
            Self::Numpad7 => Key::Numpad7,
            Self::Numpad8 => Key::Numpad8,
            Self::Numpad9 => Key::Numpad9,
            Self::NumpadAdd => Key::Add,
            Self::NumpadSubtract => Key::Subtract,
            Self::NumpadMultiply => Key::Multiply,
            Self::NumpadDivide => Key::Divide,
            Self::NumpadDecimal => Key::Decimal,
        }
    }
}

/// A single key for `key_down`/`key_up`: either a modifier or a named key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyTarget {
    /// A modifier key (for example `ctrl`).
    Modifier(Modifier),
    /// A non-modifier key (for example `s` or `f5`).
    Key(NamedKey),
}

impl KeyTarget {
    pub(crate) const fn enigo_key(self) -> Key {
        match self {
            Self::Modifier(m) => m.enigo_key(),
            Self::Key(k) => k.enigo_key(),
        }
    }
}

impl fmt::Display for KeyTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Modifier(m) => m.fmt(f),
            Self::Key(k) => f.write_str(&k.token()),
        }
    }
}

impl FromStr for KeyTarget {
    type Err = KeyParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse_key_target(input)
    }
}

impl Serialize for KeyTarget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for KeyTarget {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(serde::de::Error::custom)
    }
}

/// A key tap with zero or more modifiers, for example `ctrl+shift+s`.
///
/// Modifiers are always stored in canonical `ctrl`, `shift`, `alt`, `meta`
/// order and are pressed in that order, then released in reverse order after
/// the final key is clicked. Modifiers already held by an earlier `key_down`
/// are not re-pressed or released by the tap.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyChord {
    modifiers: Vec<Modifier>,
    key: NamedKey,
}

impl KeyChord {
    /// Build a chord from explicit modifiers and a final key.
    ///
    /// # Errors
    ///
    /// Returns [`KeyParseError::TooManyModifiers`] for more than four
    /// modifiers, [`KeyParseError::DuplicateModifier`] for repeated modifiers,
    /// and [`KeyParseError::InvalidCharacter`] for control characters.
    pub fn new(
        modifiers: impl IntoIterator<Item = Modifier>,
        key: NamedKey,
    ) -> Result<Self, KeyParseError> {
        validate_named_key(key)?;
        let mut parsed = Vec::new();
        for modifier in modifiers {
            if parsed.contains(&modifier) {
                return Err(KeyParseError::DuplicateModifier(modifier));
            }
            if parsed.len() == Modifier::ALL.len() {
                return Err(KeyParseError::TooManyModifiers);
            }
            parsed.push(modifier);
        }
        parsed.sort_unstable();
        Ok(Self {
            modifiers: parsed,
            key,
        })
    }

    /// Parse a chord such as `ctrl+shift+s` or `ctrl+alt+delete`.
    ///
    /// # Errors
    ///
    /// Returns a [`KeyParseError`] for empty input, empty chord parts, unknown
    /// key names, non-modifiers before the final key, modifier-only chords,
    /// duplicate modifiers, or more than four modifiers.
    pub fn parse(input: &str) -> Result<Self, KeyParseError> {
        parse_chord(input)
    }

    /// Modifiers in canonical order.
    #[must_use]
    pub fn modifiers(&self) -> &[Modifier] {
        &self.modifiers
    }

    /// The final non-modifier key.
    #[must_use]
    pub const fn key(&self) -> NamedKey {
        self.key
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for modifier in &self.modifiers {
            write!(f, "{modifier}+")?;
        }
        f.write_str(&self.key.token())
    }
}

impl FromStr for KeyChord {
    type Err = KeyParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::parse(input)
    }
}

impl Serialize for KeyChord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for KeyChord {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(serde::de::Error::custom)
    }
}

/// Errors from parsing key names, single-key targets, and chords.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KeyParseError {
    /// The input or a chord part was empty.
    #[error("key name must not be empty")]
    Empty,
    /// A chord contained an empty part (for example `ctrl++s`).
    #[error("chord contains an empty part")]
    EmptyPart,
    /// A chord contained more than four modifiers.
    #[error("chord has too many modifiers (maximum 4)")]
    TooManyModifiers,
    /// A chord repeated a modifier, possibly via an alias.
    #[error("duplicate modifier in chord: {0}")]
    DuplicateModifier(Modifier),
    /// A chord ended with a modifier instead of a key.
    #[error("chord must end with a non-modifier key")]
    MissingKey,
    /// A non-modifier key appeared before the final part of a chord.
    #[error("{0:?} is not a modifier and cannot appear before the final key")]
    NonModifierBeforeKey(String),
    /// A single-key target contained a chord separator.
    #[error("a single key target cannot contain '+': {0:?}")]
    NotSingleKey(String),
    /// The name did not match any supported key or modifier.
    #[error("unknown key name: {0:?}")]
    UnknownKey(String),
    /// The name or character cannot be used as a keyboard key.
    #[error("unsupported key character: {0:?}")]
    InvalidCharacter(char),
    /// Input contained a NUL byte.
    #[error("key name contains a NUL byte")]
    Nul,
}

fn normalize_token(token: &str) -> String {
    token
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn parse_modifier(token: &str) -> Option<Modifier> {
    match token {
        "ctrl" | "control" | "ctl" => Some(Modifier::Ctrl),
        "shift" => Some(Modifier::Shift),
        "alt" | "option" | "opt" => Some(Modifier::Alt),
        "meta" | "super" | "win" | "windows" | "cmd" | "command" => Some(Modifier::Meta),
        _ => None,
    }
}

fn parse_chord(input: &str) -> Result<KeyChord, KeyParseError> {
    if input.contains('\0') {
        return Err(KeyParseError::Nul);
    }
    if input.trim().is_empty() {
        return Err(KeyParseError::Empty);
    }
    let parts: Vec<&str> = input.split('+').collect();
    if parts.len().saturating_sub(1) > Modifier::ALL.len() {
        return Err(KeyParseError::TooManyModifiers);
    }
    let last = parts.len().saturating_sub(1);
    let mut modifiers = Vec::new();
    for (index, raw) in parts.iter().enumerate() {
        let token = normalize_token(raw);
        if token.is_empty() {
            return Err(KeyParseError::EmptyPart);
        }
        if index < last {
            let Some(modifier) = parse_modifier(&token) else {
                return Err(KeyParseError::NonModifierBeforeKey(
                    (*raw).trim().to_owned(),
                ));
            };
            if modifiers.contains(&modifier) {
                return Err(KeyParseError::DuplicateModifier(modifier));
            }
            modifiers.push(modifier);
        } else {
            if parse_modifier(&token).is_some() {
                return Err(KeyParseError::MissingKey);
            }
            let key = parse_named_key(&token)?;
            modifiers.sort_unstable();
            return Ok(KeyChord { modifiers, key });
        }
    }
    Err(KeyParseError::Empty)
}

fn parse_key_target(input: &str) -> Result<KeyTarget, KeyParseError> {
    if input.contains('\0') {
        return Err(KeyParseError::Nul);
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(KeyParseError::Empty);
    }
    if trimmed.contains('+') {
        return Err(KeyParseError::NotSingleKey(trimmed.to_owned()));
    }
    let token = normalize_token(trimmed);
    if token.is_empty() {
        return Err(KeyParseError::Empty);
    }
    if let Some(modifier) = parse_modifier(&token) {
        return Ok(KeyTarget::Modifier(modifier));
    }
    Ok(KeyTarget::Key(parse_named_key(&token)?))
}

fn validate_named_key(key: NamedKey) -> Result<(), KeyParseError> {
    if let NamedKey::Char(c) = key {
        if c == '\0' {
            return Err(KeyParseError::Nul);
        }
        if c.is_control() {
            return Err(KeyParseError::InvalidCharacter(c));
        }
    }
    Ok(())
}

fn parse_named_key(token: &str) -> Result<NamedKey, KeyParseError> {
    if token.len() == 1 {
        let byte = token.as_bytes()[0];
        if byte.is_ascii_alphanumeric() {
            return Ok(NamedKey::Char(char::from(byte).to_ascii_lowercase()));
        }
    }
    if let Some(rest) = token.strip_prefix('f')
        && let Ok(number) = rest.parse::<u8>()
        && let Some(key) = function_key(number)
    {
        return Ok(key);
    }
    if let Some(rest) = token.strip_prefix("numpad")
        && let Some(key) = numpad_key(rest)
    {
        return Ok(key);
    }
    if let Some(rest) = token.strip_prefix("num")
        && let Some(key) = numpad_key(rest)
    {
        return Ok(key);
    }
    if let Some(c) = punctuation_key(token) {
        return Ok(NamedKey::Char(c));
    }
    let key = match token {
        "enter" | "return" => NamedKey::Enter,
        "escape" | "esc" => NamedKey::Escape,
        "tab" => NamedKey::Tab,
        "capslock" | "caps" => NamedKey::CapsLock,
        "space" | "spacebar" => NamedKey::Space,
        "backspace" | "bksp" | "back" => NamedKey::Backspace,
        "delete" | "del" => NamedKey::Delete,
        "home" => NamedKey::Home,
        "end" => NamedKey::End,
        "pageup" | "pgup" => NamedKey::PageUp,
        "pagedown" | "pgdn" => NamedKey::PageDown,
        "up" | "uparrow" | "arrowup" => NamedKey::Up,
        "down" | "downarrow" | "arrowdown" => NamedKey::Down,
        "left" | "leftarrow" | "arrowleft" => NamedKey::Left,
        "right" | "rightarrow" | "arrowright" => NamedKey::Right,
        "volumeup" | "volup" => NamedKey::VolumeUp,
        "volumedown" | "voldown" => NamedKey::VolumeDown,
        "volumemute" | "mute" => NamedKey::VolumeMute,
        "medianext" | "nexttrack" | "mediatracknext" | "medianexttrack" => NamedKey::MediaNext,
        "mediaprev" | "prevtrack" | "mediaprevioustrack" => NamedKey::MediaPrev,
        "mediaplaypause" | "playpause" => NamedKey::MediaPlayPause,
        "mediastop" | "stopmedia" => NamedKey::MediaStop,
        _ => return Err(KeyParseError::UnknownKey(token.to_owned())),
    };
    Ok(key)
}

fn function_key(number: u8) -> Option<NamedKey> {
    let key = match number {
        1 => NamedKey::F1,
        2 => NamedKey::F2,
        3 => NamedKey::F3,
        4 => NamedKey::F4,
        5 => NamedKey::F5,
        6 => NamedKey::F6,
        7 => NamedKey::F7,
        8 => NamedKey::F8,
        9 => NamedKey::F9,
        10 => NamedKey::F10,
        11 => NamedKey::F11,
        12 => NamedKey::F12,
        13 => NamedKey::F13,
        14 => NamedKey::F14,
        15 => NamedKey::F15,
        16 => NamedKey::F16,
        17 => NamedKey::F17,
        18 => NamedKey::F18,
        19 => NamedKey::F19,
        20 => NamedKey::F20,
        _ => return None,
    };
    Some(key)
}

fn numpad_key(rest: &str) -> Option<NamedKey> {
    let key = match rest {
        "0" => NamedKey::Numpad0,
        "1" => NamedKey::Numpad1,
        "2" => NamedKey::Numpad2,
        "3" => NamedKey::Numpad3,
        "4" => NamedKey::Numpad4,
        "5" => NamedKey::Numpad5,
        "6" => NamedKey::Numpad6,
        "7" => NamedKey::Numpad7,
        "8" => NamedKey::Numpad8,
        "9" => NamedKey::Numpad9,
        "add" | "plus" => NamedKey::NumpadAdd,
        "subtract" | "minus" => NamedKey::NumpadSubtract,
        "multiply" | "star" => NamedKey::NumpadMultiply,
        "divide" | "slash" => NamedKey::NumpadDivide,
        "decimal" | "period" | "dot" => NamedKey::NumpadDecimal,
        _ => return None,
    };
    Some(key)
}

fn punctuation_key(token: &str) -> Option<char> {
    let c = match token {
        "plus" => '+',
        "minus" => '-',
        "equals" | "equal" => '=',
        "comma" => ',',
        "period" | "dot" => '.',
        "slash" => '/',
        "backslash" => '\\',
        "semicolon" => ';',
        "apostrophe" | "quote" => '\'',
        "backtick" | "grave" => '`',
        "bracketleft" | "leftbracket" => '[',
        "bracketright" | "rightbracket" => ']',
        _ => return None,
    };
    Some(c)
}

fn punctuation_name(c: char) -> Option<&'static str> {
    let name = match c {
        '+' => "plus",
        '-' => "minus",
        '=' => "equals",
        ',' => "comma",
        '.' => "period",
        '/' => "slash",
        '\\' => "backslash",
        ';' => "semicolon",
        '\'' => "apostrophe",
        '`' => "backtick",
        '[' => "bracketleft",
        ']' => "bracketright",
        _ => return None,
    };
    Some(name)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::too_many_lines
    )]

    use super::*;

    #[test]
    fn parses_basic_chords_and_serializes_canonically() {
        let chord: KeyChord = "ctrl+shift+s".parse().unwrap();
        assert_eq!(chord.modifiers(), &[Modifier::Ctrl, Modifier::Shift]);
        assert_eq!(chord.key(), NamedKey::Char('s'));
        assert_eq!(chord.to_string(), "ctrl+shift+s");

        let reordered: KeyChord = "SHIFT + Ctrl + S".parse().unwrap();
        assert_eq!(chord, reordered);
        assert_eq!(reordered.to_string(), "ctrl+shift+s");

        let chord: KeyChord = "ctrl+alt+delete".parse().unwrap();
        assert_eq!(chord.to_string(), "ctrl+alt+delete");
        assert_eq!(chord.key(), NamedKey::Delete);
    }

    #[test]
    fn supports_contract_aliases() {
        for raw in ["enter", "return"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Key(NamedKey::Enter)
            );
        }
        for raw in ["esc", "escape"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Key(NamedKey::Escape)
            );
        }
        for raw in ["ctrl", "control"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Modifier(Modifier::Ctrl)
            );
        }
        for raw in ["meta", "cmd", "super", "win", "windows", "command"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Modifier(Modifier::Meta)
            );
        }
        for raw in ["alt", "option"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Modifier(Modifier::Alt)
            );
        }
        for raw in ["a", "A"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Key(NamedKey::Char('a'))
            );
        }
        for raw in ["0", "9"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Key(NamedKey::Char(raw.as_bytes()[0] as char))
            );
        }
    }

    #[test]
    fn supports_required_key_families() {
        assert_eq!(
            "f1".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::F1)
        );
        assert_eq!(
            "F20".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::F20)
        );
        for raw in ["pageup", "pgup", "page_up", "Page Up"] {
            assert_eq!(
                raw.parse::<KeyTarget>().unwrap(),
                KeyTarget::Key(NamedKey::PageUp)
            );
        }
        assert_eq!(
            "pgdn".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::PageDown)
        );
        assert_eq!(
            "uparrow".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Up)
        );
        assert_eq!(
            "arrowup".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Up)
        );
        assert_eq!(
            "arrowdown".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Down)
        );
        assert_eq!(
            "arrowleft".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Left)
        );
        assert_eq!(
            "arrowright".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Right)
        );
        assert_eq!(
            "capslock".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::CapsLock)
        );
        assert_eq!(
            "Down".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Down)
        );
        assert_eq!(
            "left".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Left)
        );
        assert_eq!(
            "rightarrow".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Right)
        );
        assert_eq!(
            "vol_up".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::VolumeUp)
        );
        assert_eq!(
            "voldown".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::VolumeDown)
        );
        assert_eq!(
            "mute".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::VolumeMute)
        );
        assert_eq!(
            "nexttrack".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::MediaNext)
        );
        assert_eq!(
            "prev_track".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::MediaPrev)
        );
        assert_eq!(
            "media_play_pause".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::MediaPlayPause)
        );
        assert_eq!(
            "mediastop".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::MediaStop)
        );
        assert_eq!(
            "numpad0".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Numpad0)
        );
        assert_eq!(
            "num9".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Numpad9)
        );
        assert_eq!(
            "numpad_add".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::NumpadAdd)
        );
        assert_eq!(
            "numpadminus".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::NumpadSubtract)
        );
        assert_eq!(
            "numpadstar".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::NumpadMultiply)
        );
        assert_eq!(
            "numpad_slash".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::NumpadDivide)
        );
        assert_eq!(
            "numpadperiod".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::NumpadDecimal)
        );
        assert_eq!(
            "plus".parse::<KeyTarget>().unwrap(),
            KeyTarget::Key(NamedKey::Char('+'))
        );
        assert_eq!(
            "shift+plus".parse::<KeyChord>().unwrap().to_string(),
            "shift+plus"
        );
    }

    #[test]
    fn maps_keys_to_enigo_keys() {
        assert_eq!(NamedKey::F20.enigo_key(), Key::F20);
        assert_eq!(NamedKey::Enter.enigo_key(), Key::Return);
        assert_eq!(NamedKey::Escape.enigo_key(), Key::Escape);
        assert_eq!(NamedKey::CapsLock.enigo_key(), Key::CapsLock);
        assert_eq!(NamedKey::PageUp.enigo_key(), Key::PageUp);
        assert_eq!(NamedKey::PageDown.enigo_key(), Key::PageDown);
        assert_eq!(NamedKey::Up.enigo_key(), Key::UpArrow);
        assert_eq!(NamedKey::Down.enigo_key(), Key::DownArrow);
        assert_eq!(NamedKey::Left.enigo_key(), Key::LeftArrow);
        assert_eq!(NamedKey::Right.enigo_key(), Key::RightArrow);
        assert_eq!(NamedKey::VolumeUp.enigo_key(), Key::VolumeUp);
        assert_eq!(NamedKey::VolumeDown.enigo_key(), Key::VolumeDown);
        assert_eq!(NamedKey::VolumeMute.enigo_key(), Key::VolumeMute);
        assert_eq!(NamedKey::MediaNext.enigo_key(), Key::MediaNextTrack);
        assert_eq!(NamedKey::MediaPrev.enigo_key(), Key::MediaPrevTrack);
        assert_eq!(NamedKey::MediaPlayPause.enigo_key(), Key::MediaPlayPause);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(NamedKey::MediaStop.enigo_key(), Key::MediaStop);
        #[cfg(target_os = "macos")]
        assert_eq!(NamedKey::MediaStop.enigo_key(), Key::MediaPlayPause);
        assert_eq!(NamedKey::NumpadAdd.enigo_key(), Key::Add);
        assert_eq!(NamedKey::NumpadSubtract.enigo_key(), Key::Subtract);
        assert_eq!(NamedKey::NumpadMultiply.enigo_key(), Key::Multiply);
        assert_eq!(NamedKey::NumpadDivide.enigo_key(), Key::Divide);
        assert_eq!(NamedKey::NumpadDecimal.enigo_key(), Key::Decimal);
        assert_eq!(NamedKey::Char('a').enigo_key(), Key::Unicode('a'));
        assert_eq!(Modifier::Ctrl.enigo_key(), Key::Control);
        assert_eq!(Modifier::Shift.enigo_key(), Key::Shift);
        assert_eq!(Modifier::Alt.enigo_key(), Key::Alt);
        assert_eq!(Modifier::Meta.enigo_key(), Key::Meta);
    }

    #[test]
    fn rejects_invalid_chords() {
        assert_eq!("".parse::<KeyChord>(), Err(KeyParseError::Empty));
        assert_eq!("   ".parse::<KeyChord>(), Err(KeyParseError::Empty));
        assert_eq!("ctrl".parse::<KeyChord>(), Err(KeyParseError::MissingKey));
        assert_eq!(
            "ctrl+shift".parse::<KeyChord>(),
            Err(KeyParseError::MissingKey)
        );
        assert_eq!(
            "s+ctrl".parse::<KeyChord>(),
            Err(KeyParseError::NonModifierBeforeKey("s".to_owned()))
        );
        assert_eq!(
            "ctrl+ctrl+s".parse::<KeyChord>(),
            Err(KeyParseError::DuplicateModifier(Modifier::Ctrl))
        );
        assert_eq!(
            "ctrl+shift+alt+meta+win+s".parse::<KeyChord>(),
            Err(KeyParseError::TooManyModifiers)
        );
        assert_eq!("ctrl+".parse::<KeyChord>(), Err(KeyParseError::EmptyPart));
        assert_eq!("+s".parse::<KeyChord>(), Err(KeyParseError::EmptyPart));
        assert_eq!("ctrl++s".parse::<KeyChord>(), Err(KeyParseError::EmptyPart));
        assert!(matches!(
            "ctrl+bogus".parse::<KeyChord>(),
            Err(KeyParseError::UnknownKey(name)) if name == "bogus"
        ));
        assert!(matches!(
            "f21".parse::<KeyTarget>(),
            Err(KeyParseError::UnknownKey(_))
        ));
        assert!(matches!(
            "f0".parse::<KeyTarget>(),
            Err(KeyParseError::UnknownKey(_))
        ));
        assert!(matches!(
            "numpad10".parse::<KeyTarget>(),
            Err(KeyParseError::UnknownKey(_))
        ));
    }

    #[test]
    fn rejects_invalid_key_targets() {
        assert_eq!("".parse::<KeyTarget>(), Err(KeyParseError::Empty));
        assert_eq!(
            "ctrl+s".parse::<KeyTarget>(),
            Err(KeyParseError::NotSingleKey("ctrl+s".to_owned()))
        );
        assert!(matches!(
            "nope".parse::<KeyTarget>(),
            Err(KeyParseError::UnknownKey(_))
        ));
        assert!(matches!(
            "a\0b".parse::<KeyTarget>(),
            Err(KeyParseError::Nul)
        ));
    }

    #[test]
    fn new_validates_and_canonicalizes() {
        let chord = KeyChord::new([Modifier::Meta, Modifier::Ctrl], NamedKey::Char('s')).unwrap();
        assert_eq!(chord.to_string(), "ctrl+meta+s");
        assert_eq!(
            KeyChord::new([Modifier::Ctrl, Modifier::Ctrl], NamedKey::Char('s')),
            Err(KeyParseError::DuplicateModifier(Modifier::Ctrl))
        );
        assert!(matches!(
            KeyChord::new([], NamedKey::Char('\0')),
            Err(KeyParseError::Nul)
        ));
        assert!(matches!(
            KeyChord::new([], NamedKey::Char('\n')),
            Err(KeyParseError::InvalidCharacter('\n'))
        ));
    }

    #[test]
    fn serde_round_trips_strings() {
        let chord: KeyChord = "ctrl+shift+s".parse().unwrap();
        let json = serde_json::to_string(&chord).unwrap();
        assert_eq!(json, "\"ctrl+shift+s\"");
        let parsed: KeyChord = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, chord);

        let target: KeyTarget = "ctrl".parse().unwrap();
        assert_eq!(serde_json::to_string(&target).unwrap(), "\"ctrl\"");
        let parsed: KeyTarget = serde_json::from_str("\"f5\"").unwrap();
        assert_eq!(parsed, KeyTarget::Key(NamedKey::F5));

        assert!(serde_json::from_str::<KeyChord>("\"ctrl\"").is_err());
        assert!(serde_json::from_str::<KeyTarget>("\"ctrl+s\"").is_err());
    }
}
