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
    #[cfg(windows)]
    maybe_self_install_windows();

    let ipc_builder = ipc::builder();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .invoke_handler(ipc_builder.invoke_handler())
        .setup(move |app| {
            ipc_builder.mount_events(app)?;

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

/// A downloaded release asset (`streamDeckv2-client-windows-64-<version>.exe`)
/// double-clicked from Downloads/Desktop should install the UI instead of
/// running an uninstalled copy from Downloads. Copies itself to
/// `%LOCALAPPDATA%\StreamDeck\Client`, recreates the Desktop/Start Menu
/// shortcuts and starts the installed client.
///
/// The installed executable is named `streamdeck-client.exe`, and dev builds
/// have that same simple name, so neither triggers this path. Portable builds
/// use a distinct `...-portable-...` filename and never auto-install.
#[cfg(windows)]
fn maybe_self_install_windows() {
    let Ok(current) = std::env::current_exe() else {
        return;
    };
    let Some(name) = current.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let lower = name.to_ascii_lowercase();
    if !(lower.starts_with("streamdeckv2-client-windows-64-") && lower.ends_with(".exe")) {
        return;
    }
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let destination = std::path::PathBuf::from(local_app_data)
        .join("StreamDeck")
        .join("Client")
        .join("streamdeck-client.exe");
    if current
        .to_string_lossy()
        .eq_ignore_ascii_case(&destination.to_string_lossy())
    {
        return;
    }

    let script = r#"
$ErrorActionPreference = 'Stop'
$src = __SRC__
$dest = Join-Path $env:LOCALAPPDATA 'StreamDeck\Client\streamdeck-client.exe'
$dir = Split-Path -Parent $dest
New-Item -ItemType Directory -Path $dir -Force | Out-Null
Get-CimInstance Win32_Process -Filter "Name='streamdeck-client.exe'" | Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $dest) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 600
Copy-Item -LiteralPath $src -Destination $dest -Force
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'))) {
  $shortcut = $shell.CreateShortcut((Join-Path $folder 'StreamDeck.lnk'))
  $shortcut.TargetPath = $dest
  $shortcut.WorkingDirectory = $dir
  $shortcut.IconLocation = "$dest,0"
  $shortcut.Description = 'StreamDeck deck UI'
  $shortcut.Save()
}
Start-Process -FilePath $dest
"#
    .replace(
        "__SRC__",
        &streamdeck_update::ps_quote(&current.display().to_string()),
    );
    match streamdeck_update::run_powershell(&script, &[]) {
        Ok(_) => std::process::exit(0),
        Err(error) => eprintln!("StreamDeck self-install failed: {error}"),
    }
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
