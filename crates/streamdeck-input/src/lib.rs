//! Typed keyboard/mouse macros and a serialized cross-platform input worker.
//!
//! Execution uses [`enigo`] 0.6.1 from a single dedicated OS thread so macros
//! never interleave and blocking OS calls never stall Tokio worker threads.
//!
//! # Macro DSL
//!
//! A macro is a `Vec<`[`MacroOp`]`>`. Operations serialize with an internally
//! tagged `type` field (`snake_case`); every operation accepts an optional
//! `delay_ms` (default `0`) applied *after* the operation completes:
//!
//! ```
//! use streamdeck_input::{KeyChord, KeyTarget, MacroOp, MouseButton};
//!
//! let ops = vec![
//!     MacroOp::KeyDown {
//!         key: "ctrl".parse::<KeyTarget>()?,
//!         delay_ms: 0,
//!     },
//!     MacroOp::KeyTap {
//!         key: "shift+s".parse::<KeyChord>()?,
//!         delay_ms: 0,
//!     },
//!     MacroOp::KeyUp {
//!         key: "ctrl".parse::<KeyTarget>()?,
//!         delay_ms: 0,
//!     },
//!     MacroOp::Text {
//!         text: "hello".to_owned(),
//!         delay_ms: 50,
//!     },
//!     MacroOp::MouseClick {
//!         button: MouseButton::Left,
//!         delay_ms: 0,
//!     },
//!     MacroOp::Scroll {
//!         dx: 0,
//!         dy: -3,
//!         delay_ms: 0,
//!     },
//! ];
//! streamdeck_input::validate_macro(&ops)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! JSON form:
//!
//! ```json
//! {"type":"key_tap","key":"ctrl+shift+s","delay_ms":0}
//! {"type":"key_down","key":"ctrl"}
//! {"type":"key_up","key":"ctrl"}
//! {"type":"text","text":"hello","delay_ms":50}
//! {"type":"mouse_move_abs","x":500,"y":200}
//! {"type":"mouse_move_rel","dx":10,"dy":-5}
//! {"type":"mouse_click","button":"left"}
//! {"type":"mouse_down","button":"left"}
//! {"type":"mouse_up","button":"left"}
//! {"type":"scroll","dx":0,"dy":-3}
//! ```
//!
//! `scroll` applies `dy` on the vertical axis (positive scrolls down, negative
//! up) and then `dx` on the horizontal axis (positive scrolls right, negative
//! left), matching `enigo`'s sign conventions.
//!
//! Key names are case-insensitive and ignore `_`, `-` and whitespace:
//! `A`-`Z` and `0`-`9` name the physical key (letters are lowered; use
//! [`KeyChord`] modifiers for shifted characters), `F1`-`F20`, `enter`/`return`,
//! `escape`/`esc`, `tab`, `space`, `backspace`, `delete`/`del`, `home`, `end`,
//! `pageup`/`pgup`, `pagedown`/`pgdn`, `up`/`down`/`left`/`right` (also
//! `uparrow`/`arrowup` etc.), `capslock`/`caps`, `volumeup`/`volup`,
//! `volumedown`/`voldown`,
//! `volumemute`/`mute`, `medianext`/`nexttrack`, `mediaprev`/`prevtrack`,
//! `mediaplaypause`/`playpause`, `mediastop`, `numpad0`-`numpad9` (also
//! `num0`-`num9`), `numpadadd`/`numpadplus`, `numpadsubtract`/
//! `numpadminus`, `numpadmultiply`/`numpadstar`, `numpaddivide`/`numpadslash`,
//! `numpaddecimal`/`numpadperiod`, and punctuation names `plus`, `minus`,
//! `equals`, `comma`, `period`/`dot`, `slash`, `backslash`, `semicolon`,
//! `apostrophe`/`quote`, `backtick`/`grave`, `bracketleft`, `bracketright`.
//! Modifiers are `ctrl`/`control`, `shift`, `alt`/`option`, and
//! `meta`/`super`/`win`/`windows`/`cmd`/`command`, written before the final key
//! in a chord (`ctrl+shift+s`); they are stored and pressed in canonical
//! `ctrl`, `shift`, `alt`, `meta` order.
//!
//! # Validation
//!
//! [`validate_macro`] (also called by [`InputWorker::execute`]) enforces a
//! non-empty macro of at most [`MAX_MACRO_OPS`] operations, per-operation and
//! total [`MAX_DELAY_MS`] / [`MAX_TOTAL_DELAY_MS`], 1–[`MAX_TEXT_CHARS`]
//! characters of NUL-free text, [`MAX_MOUSE_COORDINATE`] /
//! [`MAX_SCROLL_AMOUNT`], and balanced key/button state: every `key_down`/
//! `mouse_down` must be matched by a `key_up`/`mouse_up`, taps/clicks may not
//! target something already held, and no operation may leave a key or button
//! pressed.
//!
//! # Worker and platform caveats
//!
//! [`InputWorker`] owns one [`enigo::Enigo`] created with
//! `open_prompt_to_get_permissions: false`; on macOS a missing Accessibility
//! grant therefore surfaces as [`InputError::PermissionDenied`] and in
//! [`InputHealth`] rather than hanging on a prompt. Construct `Enigo` once;
//! X11 keyboard-map scans, Wayland/libei connections and macOS event sources
//! are expensive. On Linux the default `x11rb` backend is used (`XTest`; X11 and
//! `XWayland` clients only). Wayland and libei backends are compile-time feature
//! choices in enigo 0.6.1 and are intentionally not enabled here; do not enable
//! several Linux backends together because enigo sends each event to every
//! connected backend. X11 `text()` is per-character with a default 12 ms
//! `linux_delay`; X11 and libei text can be slow, while Windows/macOS text is
//! bulk. Absolute coordinates target the primary display; Windows UIPI blocks
//! input to elevated windows unless the server runs elevated, and enigo 0.6.1
//! does not adjust DPI awareness automatically (call
//! `enigo::set_dpi_awareness()` early or use an application manifest on
//! Windows). See `docs/research/input-and-scripts.md` for sources.
//!
//! # Cancellation and atomicity
//!
//! [`InputWorker::execute`] sends the whole macro as one job; the worker
//! applies it serially, checks the [`CancellationToken`] before every
//! operation and in <=10 ms slices during delays, and best-effort releases any
//! keys/buttons still held when a macro is cancelled or fails. Cancellation
//! cannot interrupt an in-progress enigo OS call; it takes effect at the next
//! check. Dropping an [`InputWorker`] closes its inbox; use
//! [`InputWorker::shutdown`] to wait for the thread to finish.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod keys;
mod ops;
mod worker;

pub use keys::{KeyChord, KeyParseError, KeyTarget, Modifier, NamedKey};
pub use ops::{
    MAX_DELAY_MS, MAX_MACRO_OPS, MAX_MOUSE_COORDINATE, MAX_SCROLL_AMOUNT, MAX_TEXT_CHARS,
    MAX_TOTAL_DELAY_MS, MacroOp, MacroValidationError, MouseButton, validate_macro,
};
pub use worker::{DEFAULT_QUEUE_CAPACITY, InputError, InputHealth, InputStatus, InputWorker};
