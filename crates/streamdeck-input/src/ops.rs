//! Typed macro operations, serde schema, and validation.

use std::fmt;

use crate::keys::{KeyChord, KeyTarget, NamedKey};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum number of operations in one macro (matches the server config limit).
pub const MAX_MACRO_OPS: usize = 128;
/// Maximum `delay_ms` on a single operation (60 seconds).
pub const MAX_DELAY_MS: u64 = 60_000;
/// Maximum total delay across a macro (10 minutes, matching the action-level
/// declared-delay cap).
pub const MAX_TOTAL_DELAY_MS: u64 = 600_000;
/// Maximum number of characters in a [`MacroOp::Text`] payload (1–4096).
pub const MAX_TEXT_CHARS: usize = 4096;
/// Maximum absolute value for mouse coordinates and relative deltas.
pub const MAX_MOUSE_COORDINATE: i32 = 1_000_000;
/// Maximum absolute value for each scroll delta component.
pub const MAX_SCROLL_AMOUNT: i32 = 1_000;

/// A mouse button usable with click/down/up operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    /// Left button.
    Left,
    /// Middle button.
    Middle,
    /// Right button.
    Right,
    /// Fourth button (browser back).
    Back,
    /// Fifth button (browser forward).
    Forward,
}

impl MouseButton {
    /// Canonical lowercase name used in serialized macros.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Middle => "middle",
            Self::Right => "right",
            Self::Back => "back",
            Self::Forward => "forward",
        }
    }

    pub(crate) const fn enigo_button(self) -> enigo::Button {
        match self {
            Self::Left => enigo::Button::Left,
            Self::Middle => enigo::Button::Middle,
            Self::Right => enigo::Button::Right,
            Self::Back => enigo::Button::Back,
            Self::Forward => enigo::Button::Forward,
        }
    }
}

impl fmt::Display for MouseButton {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One operation in a macro.
///
/// The enum is internally tagged with `type` (`snake_case`) and every variant
/// accepts an optional `delay_ms` (default `0`) applied after the operation
/// completes. The field names are part of the server config contract:
/// `key_tap { key }`, `key_down { key }`, `key_up { key }`, `text { text }`,
/// `mouse_move_abs { x, y }`, `mouse_move_rel { dx, dy }`,
/// `mouse_click|mouse_down|mouse_up { button }`, and `scroll { dx, dy }`.
///
/// Validation is intentionally separate from deserialization: call
/// [`validate_macro`] (or let [`crate::InputWorker::execute`] call it) before
/// running a macro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum MacroOp {
    /// Tap a chord (modifiers pressed, key clicked, modifiers released).
    KeyTap {
        /// Chord to tap, for example `ctrl+shift+s`.
        key: KeyChord,
        /// Delay applied after the tap.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Press and hold a modifier or key until a matching `key_up`.
    KeyDown {
        /// Modifier or key to press.
        key: KeyTarget,
        /// Delay applied after the press.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Release a modifier or key previously pressed by `key_down`.
    KeyUp {
        /// Modifier or key to release.
        key: KeyTarget,
        /// Delay applied after the release.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Enter bulk text (layout-independent; not for shortcuts).
    Text {
        /// Text to enter; 1–[`MAX_TEXT_CHARS`] characters, no NUL. A non-empty
        /// `text` is required by the config contract; an empty macro is
        /// rejected (use a `wait` step for pure delays).
        text: String,
        /// Delay applied after the text entry.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Move the mouse to absolute main-display coordinates.
    MouseMoveAbs {
        /// X coordinate in pixels from the main display's left edge.
        x: i32,
        /// Y coordinate in pixels from the main display's top edge.
        y: i32,
        /// Delay applied after the move.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Move the mouse relative to its current position.
    MouseMoveRel {
        /// Horizontal delta in pixels (positive moves right).
        dx: i32,
        /// Vertical delta in pixels (positive moves down).
        dy: i32,
        /// Delay applied after the move.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Click a mouse button once.
    MouseClick {
        /// Button to click.
        button: MouseButton,
        /// Delay applied after the click.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Press and hold a mouse button until a matching `mouse_up`.
    MouseDown {
        /// Button to press.
        button: MouseButton,
        /// Delay applied after the press.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Release a mouse button previously pressed by `mouse_down`.
    MouseUp {
        /// Button to release.
        button: MouseButton,
        /// Delay applied after the release.
        #[serde(default)]
        delay_ms: u64,
    },
    /// Scroll vertically and/or horizontally.
    ///
    /// `dy` is applied on the vertical axis first (positive scrolls down,
    /// negative up), then `dx` on the horizontal axis (positive scrolls right,
    /// negative left). Zero components are skipped.
    Scroll {
        /// Horizontal scroll delta.
        dx: i32,
        /// Vertical scroll delta.
        dy: i32,
        /// Delay applied after the scroll.
        #[serde(default)]
        delay_ms: u64,
    },
}

impl MacroOp {
    /// Delay applied after this operation completes, in milliseconds.
    #[must_use]
    pub const fn delay_ms(&self) -> u64 {
        match self {
            Self::KeyTap { delay_ms, .. }
            | Self::KeyDown { delay_ms, .. }
            | Self::KeyUp { delay_ms, .. }
            | Self::Text { delay_ms, .. }
            | Self::MouseMoveAbs { delay_ms, .. }
            | Self::MouseMoveRel { delay_ms, .. }
            | Self::MouseClick { delay_ms, .. }
            | Self::MouseDown { delay_ms, .. }
            | Self::MouseUp { delay_ms, .. }
            | Self::Scroll { delay_ms, .. } => *delay_ms,
        }
    }
}

/// Errors from [`validate_macro`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MacroValidationError {
    /// The macro contains no operations.
    #[error("macro must contain at least one operation")]
    EmptyMacro,
    /// The macro contains too many operations.
    #[error("macro contains {count} operations; the maximum is {max}")]
    TooManyOps {
        /// Number of operations supplied.
        count: usize,
        /// Maximum permitted operations.
        max: usize,
    },
    /// An operation's delay exceeds the per-operation limit.
    #[error("operation {index} delays {delay_ms} ms; the maximum per operation is {max} ms")]
    DelayTooLarge {
        /// Zero-based operation index.
        index: usize,
        /// Requested delay.
        delay_ms: u64,
        /// Maximum permitted delay.
        max: u64,
    },
    /// The sum of delays exceeds the total limit.
    #[error("macro delays total {total_ms} ms; the maximum is {max} ms")]
    TotalDelayTooLarge {
        /// Total delay at the point the limit was crossed.
        total_ms: u64,
        /// Maximum permitted total delay.
        max: u64,
    },
    /// Text is empty.
    #[error("operation {index} text must not be empty")]
    TextEmpty {
        /// Zero-based operation index.
        index: usize,
    },
    /// Text exceeds the character limit.
    #[error("operation {index} text is {chars} characters; the maximum is {max}")]
    TextTooLong {
        /// Zero-based operation index.
        index: usize,
        /// Character count supplied.
        chars: usize,
        /// Maximum permitted characters.
        max: usize,
    },
    /// Text contains a NUL byte.
    #[error("operation {index} text contains a NUL byte")]
    TextContainsNul {
        /// Zero-based operation index.
        index: usize,
    },
    /// A mouse coordinate or relative delta is out of range.
    #[error("operation {index} mouse coordinate {value} is outside +/-{max}")]
    CoordinateOutOfRange {
        /// Zero-based operation index.
        index: usize,
        /// Offending value.
        value: i32,
        /// Maximum absolute value.
        max: i32,
    },
    /// A scroll delta is out of range.
    #[error("operation {index} scroll delta {value} is outside +/-{max}")]
    ScrollOutOfRange {
        /// Zero-based operation index.
        index: usize,
        /// Offending value.
        value: i32,
        /// Maximum absolute value.
        max: i32,
    },
    /// A key target or chord key uses a control character.
    #[error("operation {index} uses unsupported key {key:?}")]
    InvalidKey {
        /// Zero-based operation index.
        index: usize,
        /// Rendered key name.
        key: String,
    },
    /// A `key_down` targets a key that is already held.
    #[error("operation {index} presses {key}, which is already held")]
    KeyAlreadyHeld {
        /// Zero-based operation index.
        index: usize,
        /// Rendered key name.
        key: String,
    },
    /// A `key_up` targets a key that is not held.
    #[error("operation {index} releases {key}, which is not held")]
    KeyNotHeld {
        /// Zero-based operation index.
        index: usize,
        /// Rendered key name.
        key: String,
    },
    /// A `key_tap` targets the key of an active `key_down`.
    #[error("operation {index} taps {key}, which is held by an earlier key_down")]
    KeyTapWhileHeld {
        /// Zero-based operation index.
        index: usize,
        /// Rendered key name.
        key: String,
    },
    /// A `mouse_down` targets a button that is already held.
    #[error("operation {index} presses {button}, which is already held")]
    ButtonAlreadyHeld {
        /// Zero-based operation index.
        index: usize,
        /// Button name.
        button: MouseButton,
    },
    /// A `mouse_up` targets a button that is not held.
    #[error("operation {index} releases {button}, which is not held")]
    ButtonNotHeld {
        /// Zero-based operation index.
        index: usize,
        /// Button name.
        button: MouseButton,
    },
    /// A `mouse_click` targets a button held by `mouse_down`.
    #[error("operation {index} clicks {button}, which is held by an earlier mouse_down")]
    ButtonClickWhileHeld {
        /// Zero-based operation index.
        index: usize,
        /// Button name.
        button: MouseButton,
    },
    /// A key remains pressed at the end of the macro.
    #[error("macro leaves {key} pressed (missing key_up)")]
    UnclosedKey {
        /// Rendered key name.
        key: String,
    },
    /// A button remains pressed at the end of the macro.
    #[error("macro leaves {button} pressed (missing mouse_up)")]
    UnclosedButton {
        /// Button name.
        button: MouseButton,
    },
}

fn check_key(index: usize, target: KeyTarget) -> Result<(), MacroValidationError> {
    if let KeyTarget::Key(NamedKey::Char(c)) = target
        && (c == '\0' || c.is_control())
    {
        return Err(MacroValidationError::InvalidKey {
            index,
            key: target.to_string(),
        });
    }
    Ok(())
}

fn check_coordinate(index: usize, value: i32) -> Result<(), MacroValidationError> {
    if i64::from(value).abs() > i64::from(MAX_MOUSE_COORDINATE) {
        return Err(MacroValidationError::CoordinateOutOfRange {
            index,
            value,
            max: MAX_MOUSE_COORDINATE,
        });
    }
    Ok(())
}

fn check_scroll(index: usize, value: i32) -> Result<(), MacroValidationError> {
    if i64::from(value).abs() > i64::from(MAX_SCROLL_AMOUNT) {
        return Err(MacroValidationError::ScrollOutOfRange {
            index,
            value,
            max: MAX_SCROLL_AMOUNT,
        });
    }
    Ok(())
}

/// Validate a macro operation list against all DSL limits and state rules.
///
/// Checks, in order: operation count, per-operation delay, running total
/// delay, then per-operation text/coordinate/scroll/key rules and key/button
/// balance (every `key_down`/`mouse_down` must be matched by a `key_up`/
/// `mouse_up`, and nothing may remain held at the end).
///
/// # Errors
///
/// Returns the first [`MacroValidationError`] encountered.
#[allow(clippy::too_many_lines)]
pub fn validate_macro(ops: &[MacroOp]) -> Result<(), MacroValidationError> {
    if ops.is_empty() {
        return Err(MacroValidationError::EmptyMacro);
    }
    if ops.len() > MAX_MACRO_OPS {
        return Err(MacroValidationError::TooManyOps {
            count: ops.len(),
            max: MAX_MACRO_OPS,
        });
    }

    let mut total_delay = 0_u64;
    let mut held_keys: Vec<KeyTarget> = Vec::new();
    let mut held_buttons: Vec<MouseButton> = Vec::new();

    for (index, op) in ops.iter().enumerate() {
        let delay = op.delay_ms();
        if delay > MAX_DELAY_MS {
            return Err(MacroValidationError::DelayTooLarge {
                index,
                delay_ms: delay,
                max: MAX_DELAY_MS,
            });
        }
        total_delay = total_delay.saturating_add(delay);
        if total_delay > MAX_TOTAL_DELAY_MS {
            return Err(MacroValidationError::TotalDelayTooLarge {
                total_ms: total_delay,
                max: MAX_TOTAL_DELAY_MS,
            });
        }

        match op {
            MacroOp::KeyTap { key, .. } => {
                let target = KeyTarget::Key(key.key());
                check_key(index, target)?;
                if held_keys.contains(&target) {
                    return Err(MacroValidationError::KeyTapWhileHeld {
                        index,
                        key: target.to_string(),
                    });
                }
            }
            MacroOp::KeyDown { key, .. } => {
                check_key(index, *key)?;
                if held_keys.contains(key) {
                    return Err(MacroValidationError::KeyAlreadyHeld {
                        index,
                        key: key.to_string(),
                    });
                }
                held_keys.push(*key);
            }
            MacroOp::KeyUp { key, .. } => {
                check_key(index, *key)?;
                if let Some(position) = held_keys.iter().position(|held| held == key) {
                    held_keys.remove(position);
                } else {
                    return Err(MacroValidationError::KeyNotHeld {
                        index,
                        key: key.to_string(),
                    });
                }
            }
            MacroOp::Text { text, .. } => {
                if text.contains('\0') {
                    return Err(MacroValidationError::TextContainsNul { index });
                }
                let chars = text.chars().count();
                if chars == 0 {
                    return Err(MacroValidationError::TextEmpty { index });
                }
                if chars > MAX_TEXT_CHARS {
                    return Err(MacroValidationError::TextTooLong {
                        index,
                        chars,
                        max: MAX_TEXT_CHARS,
                    });
                }
            }
            MacroOp::MouseMoveAbs { x, y, .. } => {
                check_coordinate(index, *x)?;
                check_coordinate(index, *y)?;
            }
            MacroOp::MouseMoveRel { dx, dy, .. } => {
                check_coordinate(index, *dx)?;
                check_coordinate(index, *dy)?;
            }
            MacroOp::MouseClick { button, .. } => {
                if held_buttons.contains(button) {
                    return Err(MacroValidationError::ButtonClickWhileHeld {
                        index,
                        button: *button,
                    });
                }
            }
            MacroOp::MouseDown { button, .. } => {
                if held_buttons.contains(button) {
                    return Err(MacroValidationError::ButtonAlreadyHeld {
                        index,
                        button: *button,
                    });
                }
                held_buttons.push(*button);
            }
            MacroOp::MouseUp { button, .. } => {
                if let Some(position) = held_buttons.iter().position(|held| held == button) {
                    held_buttons.remove(position);
                } else {
                    return Err(MacroValidationError::ButtonNotHeld {
                        index,
                        button: *button,
                    });
                }
            }
            MacroOp::Scroll { dx, dy, .. } => {
                check_scroll(index, *dx)?;
                check_scroll(index, *dy)?;
            }
        }
    }

    if let Some(key) = held_keys.first() {
        return Err(MacroValidationError::UnclosedKey {
            key: key.to_string(),
        });
    }
    if let Some(button) = held_buttons.first() {
        return Err(MacroValidationError::UnclosedButton { button: *button });
    }
    Ok(())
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

    fn key_target(raw: &str) -> KeyTarget {
        raw.parse().unwrap()
    }

    fn chord(raw: &str) -> KeyChord {
        raw.parse().unwrap()
    }

    fn text(text: &str, delay_ms: u64) -> MacroOp {
        MacroOp::Text {
            text: text.to_owned(),
            delay_ms,
        }
    }

    #[test]
    fn deserializes_contract_json_shapes() {
        let tap: MacroOp =
            serde_json::from_str(r#"{"type":"key_tap","key":"ctrl+shift+s"}"#).unwrap();
        assert_eq!(
            tap,
            MacroOp::KeyTap {
                key: chord("ctrl+shift+s"),
                delay_ms: 0
            }
        );
        let down: MacroOp = serde_json::from_str(r#"{"type":"key_down","key":"ctrl"}"#).unwrap();
        assert_eq!(
            down,
            MacroOp::KeyDown {
                key: key_target("ctrl"),
                delay_ms: 0
            }
        );
        let up: MacroOp =
            serde_json::from_str(r#"{"type":"key_up","key":"ctrl","delay_ms":12}"#).unwrap();
        assert_eq!(
            up,
            MacroOp::KeyUp {
                key: key_target("ctrl"),
                delay_ms: 12
            }
        );
        let text_op: MacroOp =
            serde_json::from_str(r#"{"type":"text","text":"hello","delay_ms":50}"#).unwrap();
        assert_eq!(text_op, text("hello", 50));
        let abs: MacroOp =
            serde_json::from_str(r#"{"type":"mouse_move_abs","x":500,"y":200}"#).unwrap();
        assert_eq!(
            abs,
            MacroOp::MouseMoveAbs {
                x: 500,
                y: 200,
                delay_ms: 0
            }
        );
        let rel: MacroOp =
            serde_json::from_str(r#"{"type":"mouse_move_rel","dx":10,"dy":-5}"#).unwrap();
        assert_eq!(
            rel,
            MacroOp::MouseMoveRel {
                dx: 10,
                dy: -5,
                delay_ms: 0
            }
        );
        let click: MacroOp =
            serde_json::from_str(r#"{"type":"mouse_click","button":"left"}"#).unwrap();
        assert_eq!(
            click,
            MacroOp::MouseClick {
                button: MouseButton::Left,
                delay_ms: 0
            }
        );
        let down: MacroOp =
            serde_json::from_str(r#"{"type":"mouse_down","button":"right"}"#).unwrap();
        assert_eq!(
            down,
            MacroOp::MouseDown {
                button: MouseButton::Right,
                delay_ms: 0
            }
        );
        let up: MacroOp =
            serde_json::from_str(r#"{"type":"mouse_up","button":"forward"}"#).unwrap();
        assert_eq!(
            up,
            MacroOp::MouseUp {
                button: MouseButton::Forward,
                delay_ms: 0
            }
        );
        let scroll: MacroOp = serde_json::from_str(r#"{"type":"scroll","dx":0,"dy":-3}"#).unwrap();
        assert_eq!(
            scroll,
            MacroOp::Scroll {
                dx: 0,
                dy: -3,
                delay_ms: 0
            }
        );
    }

    #[test]
    fn serde_round_trips_and_rejects_unknown_shapes() {
        let ops = vec![
            MacroOp::KeyTap {
                key: chord("ctrl+alt+delete"),
                delay_ms: 5,
            },
            text("hi", 0),
            MacroOp::Scroll {
                dx: 2,
                dy: -4,
                delay_ms: 0,
            },
        ];
        let json = serde_json::to_string(&ops).unwrap();
        let parsed: Vec<MacroOp> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ops);

        assert!(serde_json::from_str::<MacroOp>(r#"{"type":"key_tap","chord":"ctrl+s"}"#).is_err());
        assert!(
            serde_json::from_str::<MacroOp>(r#"{"type":"scroll","axis":"vertical","amount":1}"#)
                .is_err()
        );
        assert!(
            serde_json::from_str::<MacroOp>(r#"{"type":"key_tap","key":"ctrl+s","extra":1}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<MacroOp>(r#"{"type":"key_tap","key":"ctrl"}"#).is_err());
        assert!(serde_json::from_str::<MacroOp>(r#"{"type":"bogus"}"#).is_err());
        assert!(
            serde_json::from_str::<MacroOp>(r#"{"type":"mouse_click","button":"side"}"#).is_err()
        );
    }

    #[test]
    fn accepts_a_complete_balanced_macro() {
        let ops = vec![
            MacroOp::KeyDown {
                key: key_target("ctrl"),
                delay_ms: 0,
            },
            MacroOp::KeyTap {
                key: chord("shift+s"),
                delay_ms: 0,
            },
            MacroOp::KeyUp {
                key: key_target("ctrl"),
                delay_ms: 0,
            },
            MacroOp::MouseMoveAbs {
                x: 500,
                y: 200,
                delay_ms: 10,
            },
            MacroOp::MouseMoveRel {
                dx: -10,
                dy: 5,
                delay_ms: 0,
            },
            MacroOp::MouseDown {
                button: MouseButton::Left,
                delay_ms: 0,
            },
            MacroOp::MouseUp {
                button: MouseButton::Left,
                delay_ms: 0,
            },
            MacroOp::MouseClick {
                button: MouseButton::Left,
                delay_ms: 0,
            },
            MacroOp::Scroll {
                dx: 1,
                dy: -3,
                delay_ms: 0,
            },
            text("hello", 25),
        ];
        validate_macro(&ops).unwrap();
        assert_eq!(validate_macro(&[]), Err(MacroValidationError::EmptyMacro));
    }

    #[test]
    fn enforces_operation_and_delay_bounds() {
        let too_many = vec![text("x", 0); MAX_MACRO_OPS + 1];
        assert_eq!(
            validate_macro(&too_many),
            Err(MacroValidationError::TooManyOps {
                count: MAX_MACRO_OPS + 1,
                max: MAX_MACRO_OPS
            })
        );
        let max_ops = vec![text("x", 0); MAX_MACRO_OPS];
        validate_macro(&max_ops).unwrap();

        let delay = vec![text("x", MAX_DELAY_MS + 1)];
        assert_eq!(
            validate_macro(&delay),
            Err(MacroValidationError::DelayTooLarge {
                index: 0,
                delay_ms: MAX_DELAY_MS + 1,
                max: MAX_DELAY_MS
            })
        );

        let mut total = vec![text("x", MAX_DELAY_MS); 10];
        validate_macro(&total).unwrap();
        total.push(text("x", 1));
        assert_eq!(
            validate_macro(&total),
            Err(MacroValidationError::TotalDelayTooLarge {
                total_ms: MAX_TOTAL_DELAY_MS + 1,
                max: MAX_TOTAL_DELAY_MS
            })
        );
    }

    #[test]
    fn enforces_text_bounds() {
        let max_text = "x".repeat(MAX_TEXT_CHARS);
        validate_macro(&[text(&max_text, 0)]).unwrap();
        let too_long = "x".repeat(MAX_TEXT_CHARS + 1);
        assert_eq!(
            validate_macro(&[text(&too_long, 0)]),
            Err(MacroValidationError::TextTooLong {
                index: 0,
                chars: MAX_TEXT_CHARS + 1,
                max: MAX_TEXT_CHARS
            })
        );
        assert_eq!(
            validate_macro(&[text("a\0b", 0)]),
            Err(MacroValidationError::TextContainsNul { index: 0 })
        );
        assert_eq!(
            validate_macro(&[text("", 0)]),
            Err(MacroValidationError::TextEmpty { index: 0 })
        );
        // Character count, not byte length, is limited.
        let multibyte = "é".repeat(MAX_TEXT_CHARS);
        validate_macro(&[text(&multibyte, 0)]).unwrap();
        let multibyte_too_long = "é".repeat(MAX_TEXT_CHARS + 1);
        assert!(matches!(
            validate_macro(&[text(&multibyte_too_long, 0)]),
            Err(MacroValidationError::TextTooLong { .. })
        ));
    }

    #[test]
    fn enforces_mouse_and_scroll_bounds() {
        validate_macro(&[MacroOp::MouseMoveAbs {
            x: MAX_MOUSE_COORDINATE,
            y: -MAX_MOUSE_COORDINATE,
            delay_ms: 0,
        }])
        .unwrap();
        assert_eq!(
            validate_macro(&[MacroOp::MouseMoveAbs {
                x: MAX_MOUSE_COORDINATE + 1,
                y: 0,
                delay_ms: 0
            }]),
            Err(MacroValidationError::CoordinateOutOfRange {
                index: 0,
                value: MAX_MOUSE_COORDINATE + 1,
                max: MAX_MOUSE_COORDINATE
            })
        );
        assert!(matches!(
            validate_macro(&[MacroOp::MouseMoveRel {
                dx: 0,
                dy: i32::MIN,
                delay_ms: 0
            }]),
            Err(MacroValidationError::CoordinateOutOfRange { .. })
        ));
        validate_macro(&[MacroOp::Scroll {
            dx: MAX_SCROLL_AMOUNT,
            dy: -MAX_SCROLL_AMOUNT,
            delay_ms: 0,
        }])
        .unwrap();
        assert_eq!(
            validate_macro(&[MacroOp::Scroll {
                dx: MAX_SCROLL_AMOUNT + 1,
                dy: 0,
                delay_ms: 0
            }]),
            Err(MacroValidationError::ScrollOutOfRange {
                index: 0,
                value: MAX_SCROLL_AMOUNT + 1,
                max: MAX_SCROLL_AMOUNT
            })
        );
    }

    #[test]
    fn enforces_key_and_button_balance() {
        assert_eq!(
            validate_macro(&[MacroOp::KeyDown {
                key: key_target("ctrl"),
                delay_ms: 0
            }]),
            Err(MacroValidationError::UnclosedKey {
                key: "ctrl".to_owned()
            })
        );
        assert_eq!(
            validate_macro(&[MacroOp::KeyUp {
                key: key_target("ctrl"),
                delay_ms: 0
            }]),
            Err(MacroValidationError::KeyNotHeld {
                index: 0,
                key: "ctrl".to_owned()
            })
        );
        assert_eq!(
            validate_macro(&[
                MacroOp::KeyDown {
                    key: key_target("s"),
                    delay_ms: 0
                },
                MacroOp::KeyDown {
                    key: key_target("s"),
                    delay_ms: 0
                }
            ]),
            Err(MacroValidationError::KeyAlreadyHeld {
                index: 1,
                key: "s".to_owned()
            })
        );
        assert_eq!(
            validate_macro(&[
                MacroOp::KeyDown {
                    key: key_target("s"),
                    delay_ms: 0
                },
                MacroOp::KeyTap {
                    key: chord("ctrl+s"),
                    delay_ms: 0
                }
            ]),
            Err(MacroValidationError::KeyTapWhileHeld {
                index: 1,
                key: "s".to_owned()
            })
        );
        // Tapping a chord whose modifier is already held is allowed; the tap
        // does not release the held modifier.
        validate_macro(&[
            MacroOp::KeyDown {
                key: key_target("ctrl"),
                delay_ms: 0,
            },
            MacroOp::KeyTap {
                key: chord("ctrl+s"),
                delay_ms: 0,
            },
            MacroOp::KeyUp {
                key: key_target("ctrl"),
                delay_ms: 0,
            },
        ])
        .unwrap();

        assert_eq!(
            validate_macro(&[MacroOp::MouseDown {
                button: MouseButton::Left,
                delay_ms: 0
            }]),
            Err(MacroValidationError::UnclosedButton {
                button: MouseButton::Left
            })
        );
        assert_eq!(
            validate_macro(&[MacroOp::MouseUp {
                button: MouseButton::Left,
                delay_ms: 0
            }]),
            Err(MacroValidationError::ButtonNotHeld {
                index: 0,
                button: MouseButton::Left
            })
        );
        assert_eq!(
            validate_macro(&[
                MacroOp::MouseDown {
                    button: MouseButton::Left,
                    delay_ms: 0
                },
                MacroOp::MouseDown {
                    button: MouseButton::Left,
                    delay_ms: 0
                }
            ]),
            Err(MacroValidationError::ButtonAlreadyHeld {
                index: 1,
                button: MouseButton::Left
            })
        );
        assert_eq!(
            validate_macro(&[
                MacroOp::MouseDown {
                    button: MouseButton::Left,
                    delay_ms: 0
                },
                MacroOp::MouseClick {
                    button: MouseButton::Left,
                    delay_ms: 0
                }
            ]),
            Err(MacroValidationError::ButtonClickWhileHeld {
                index: 1,
                button: MouseButton::Left
            })
        );
    }

    #[test]
    fn rejects_programmatic_control_character_keys() {
        let op = MacroOp::KeyDown {
            key: KeyTarget::Key(NamedKey::Char('\u{7}')),
            delay_ms: 0,
        };
        assert!(matches!(
            validate_macro(&[op]),
            Err(MacroValidationError::InvalidKey { index: 0, .. })
        ));
    }

    #[test]
    fn mouse_button_names_and_enigo_mapping() {
        assert_eq!(MouseButton::Left.as_str(), "left");
        assert_eq!(MouseButton::Middle.to_string(), "middle");
        assert_eq!(MouseButton::Right.enigo_button(), enigo::Button::Right);
        assert_eq!(MouseButton::Back.enigo_button(), enigo::Button::Back);
        assert_eq!(MouseButton::Forward.enigo_button(), enigo::Button::Forward);
        assert_eq!(MouseButton::Left.enigo_button(), enigo::Button::Left);
        assert_eq!(MouseButton::Middle.enigo_button(), enigo::Button::Middle);
    }
}
