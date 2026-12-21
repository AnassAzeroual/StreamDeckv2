//! Tauri v2 shell for the StreamDeck v2 Android/desktop client.
//!
//! The shell is deliberately thin: discovery, connection supervision, profile
//! persistence, and state projection live in `streamdeck-client-core`. This
//! crate adds:
//!
//! * typed IPC DTOs and commands (`dto`, `commands`, `ipc`);
//! * the tauri-specta builder and committed TypeScript bindings;
//! * an event forwarder that maps domain events to typed UI events;
//! * platform glue (dialog/fs plugins, app data directory).
//!
//! Secrets (bearer tokens, pairing PINs after validation) never cross IPC:
//! DTOs contain IDs, status, profiles, and public fingerprints only.
//!
//! See `docs/research/tauri-android-client.md` and `docs/android-setup.md`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod commands;
pub mod dto;
pub mod ipc;
pub mod state;
pub mod update;

use std::sync::Arc;

use streamdeck_client_core::{ClientCore, ClientEvent};
use tauri::Manager;
use tauri_specta::Event;

use crate::dto::{
    ActionFeedbackEvent, CatalogChangedEvent, ConnectionChangedEvent, DeckStateChangedEvent,
    PairingChangedEvent, ProfilesChangedEvent, ServersChangedEvent, action_feedback_event,
    app_snapshot_dto,
};
use crate::state::AppState;

/// Build and run the Tauri application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = ipc::builder();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app)?;

            let data_dir = app.path().app_data_dir()?;
            let core = Arc::new(ClientCore::new(
                data_dir,
                env!("CARGO_PKG_VERSION"),
                cfg!(target_os = "android"),
            )?);
            app.manage(AppState::new(Arc::clone(&core)));
            spawn_event_forwarder(app.handle().clone(), core);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run StreamDeck client");
}

/// Forward client-core domain events as typed Tauri events. Every event carries
/// a freshly computed DTO snapshot so the UI can update deterministically; the
/// snapshot contains no secrets.
fn spawn_event_forwarder(app: tauri::AppHandle, core: Arc<ClientCore>) {
    tauri::async_runtime::spawn(async move {
        let mut receiver = core.subscribe();
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    let feedback = match &event {
                        ClientEvent::ActionFeedback(feedback) => {
                            Some(action_feedback_event(feedback))
                        }
                        _ => None,
                    };
                    match core.snapshot().await {
                        Ok(snapshot) => {
                            let mut dto = app_snapshot_dto(&snapshot);
                            // Ensure the UI sees the state change even if the snapshot
                            // was computed just before the projection update lands.
                            if let Some(feedback) = feedback {
                                let _ = ActionFeedbackEvent {
                                    action_id: feedback.action_id.clone(),
                                    request_id: feedback.request_id.clone(),
                                    run_id: feedback.run_id.clone(),
                                    outcome: feedback.outcome.clone(),
                                    duration_ms: feedback.duration_ms,
                                }
                                .emit(&app);
                            }
                            emit_snapshot(&app, &mut dto);
                        }
                        Err(error) => {
                            tracing::warn!(%error, "failed to build snapshot for event forwarding");
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "event forwarder lagged; refreshing snapshot");
                    if let Ok(snapshot) = core.snapshot().await {
                        let mut dto = app_snapshot_dto(&snapshot);
                        emit_snapshot(&app, &mut dto);
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

fn emit_snapshot(app: &tauri::AppHandle, dto: &mut dto::AppSnapshotDto) {
    let _ = ServersChangedEvent {
        servers: std::mem::take(&mut dto.servers),
        incompatible_servers: std::mem::take(&mut dto.incompatible_servers),
    }
    .emit(app);
    let _ = ConnectionChangedEvent {
        connection: dto.connection.clone(),
        pairing: dto.pairing.clone(),
    }
    .emit(app);
    let _ = CatalogChangedEvent {
        catalog: dto.catalog.clone(),
        server_id: dto.selected_server_id.clone(),
    }
    .emit(app);
    let _ = DeckStateChangedEvent {
        deck: dto.deck.clone(),
    }
    .emit(app);
    let _ = PairingChangedEvent {
        pairing: dto.pairing.clone(),
    }
    .emit(app);
    let _ = ProfilesChangedEvent {
        profiles: dto.profiles.clone(),
        active_profile_id: dto.active_profile_id.clone(),
    }
    .emit(app);
}
