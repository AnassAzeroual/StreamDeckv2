//! tauri-specta builder: typed commands + events, `Result` error mode, and
//! TypeScript binding export.
//!
//! The exported `src/app/core/api/bindings.ts` is committed so the frontend type-checks
//! without a Rust build. Regenerate with:
//!
//! ```sh
//! cargo run -p streamdeck-client --example export_bindings
//! ```

use specta_typescript::Typescript;
use tauri_specta::{Builder, ErrorHandlingMode, collect_events};

use crate::commands::collected_commands;
use crate::dto::{
    ActionFeedbackEvent, CatalogChangedEvent, ConnectionChangedEvent, DeckStateChangedEvent,
    PairingChangedEvent, ProfilesChangedEvent, ServersChangedEvent,
};

/// Build the tauri-specta builder for the client IPC surface.
///
/// * Commands use `ErrorHandlingMode::Result` so fallible commands resolve to a
///   typed `{ status: "ok", data } | { status: "error", error: IpcError }` union.
/// * Events are typed payload structs; the UI listens through the generated
///   `events` object.
#[must_use]
pub fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Result)
        // Timestamps (Unix ms), durations, and revisions fit safely in JS
        // numbers (well below Number.MAX_SAFE_INTEGER = 2^53 - 1).
        .dangerously_cast_bigints_to_number()
        .commands(collected_commands())
        .events(collect_events![
            ServersChangedEvent,
            ConnectionChangedEvent,
            CatalogChangedEvent,
            DeckStateChangedEvent,
            ActionFeedbackEvent,
            PairingChangedEvent,
            ProfilesChangedEvent,
        ])
}

/// Export the generated TypeScript bindings to `path`.
///
/// # Errors
///
/// Returns a string error when tauri-specta cannot write the bindings.
pub fn export_bindings(path: &std::path::Path) -> Result<(), String> {
    builder()
        .export(Typescript::default(), path)
        .map(|_| ())
        .map_err(|error| error.to_string())
}
