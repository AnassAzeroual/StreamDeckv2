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
    {
        if std::env::args()
            .skip(1)
            .any(|arg| arg.eq_ignore_ascii_case("--uninstall"))
        {
            uninstall_windows_client();
            return;
        }
        maybe_self_install_windows();
        ensure_windows_uninstall_entry();
    }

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
/// shortcuts, registers an Apps & Features uninstall entry (`--uninstall`)
/// and starts the installed client.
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
__REGISTER_UNINSTALL__
Start-Process -FilePath $dest
"#
    .replace(
        "__SRC__",
        &streamdeck_update::ps_quote(&current.display().to_string()),
    )
    .replace("__REGISTER_UNINSTALL__", WINDOWS_UNINSTALL_REGISTRATION)
    .replace(
        "__VERSION__",
        &streamdeck_update::ps_quote(env!("CARGO_PKG_VERSION")),
    );
    match streamdeck_update::run_powershell(&script, &[]) {
        Ok(_) => std::process::exit(0),
        Err(error) => eprintln!("StreamDeck self-install failed: {error}"),
    }
}

/// Shared PowerShell snippet that registers (or refreshes) the per-user
/// Apps & Features entry for a self-installed client. Expects `$dest` (the
/// installed exe) and `$dir` (its directory), and is called after self-install
/// or after an auto-update. `__VERSION__` is substituted by the caller.
#[cfg(windows)]
pub(crate) const WINDOWS_UNINSTALL_REGISTRATION: &str = r#"
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckClient'
New-Item -Path $uninstallKey -Force | Out-Null
$uninstallCmd = '"' + $dest + '" --uninstall'
New-ItemProperty -Path $uninstallKey -Name DisplayName -Value 'StreamDeck' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name DisplayVersion -Value __VERSION__ -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name Publisher -Value 'StreamDeck' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name InstallLocation -Value $dir -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name DisplayIcon -Value ($dest + ',0') -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name UninstallString -Value $uninstallCmd -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name QuietUninstallString -Value $uninstallCmd -PropertyType String -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name NoModify -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $uninstallKey -Name NoRepair -Value 1 -PropertyType DWord -Force | Out-Null
"#;

/// Keep the Apps & Features entry present and its DisplayVersion current for
/// the installed client. This also backfills the entry after an auto-update
/// performed by an older build that did not register it yet.
#[cfg(windows)]
fn ensure_windows_uninstall_entry() {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Ok(current) = std::env::current_exe() else {
        return;
    };
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dest: std::path::PathBuf = std::path::PathBuf::from(local_app_data)
        .join("StreamDeck")
        .join("Client")
        .join("streamdeck-client.exe");
    if !current
        .to_string_lossy()
        .eq_ignore_ascii_case(&dest.to_string_lossy())
    {
        return;
    }
    let Some(dir) = dest.parent() else {
        return;
    };
    let version = env!("CARGO_PKG_VERSION");
    let already_current = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckClient",
            "/v",
            "DisplayVersion",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .is_some_and(|output| {
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains(version)
        });
    if already_current {
        return;
    }
    let script = format!(
        "$dest = {}\n$dir = {}\n{}",
        streamdeck_update::ps_quote(&dest.to_string_lossy()),
        streamdeck_update::ps_quote(&dir.to_string_lossy()),
        WINDOWS_UNINSTALL_REGISTRATION
            .replace("__VERSION__", &streamdeck_update::ps_quote(version)),
    );
    let _ = streamdeck_update::spawn_powershell(&script, &[]);
}

/// Remove the self-installed client, its shortcuts and its Apps & Features
/// entry. A detached helper waits for this process to exit, then performs the
/// deletion so the installed exe can remove itself from the Settings UI.
#[cfg(windows)]
fn uninstall_windows_client() {
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$pidToWait = __PID__
$dest = Join-Path $env:LOCALAPPDATA 'StreamDeck\Client\streamdeck-client.exe'
$dir = Split-Path -Parent $dest
try { Wait-Process -Id $pidToWait -Timeout 15 -ErrorAction SilentlyContinue } catch {}
Get-CimInstance Win32_Process -Filter "Name='streamdeck-client.exe'" | Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $dest) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 400
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'))) {
  $lnk = Join-Path $folder 'StreamDeck.lnk'
  if (Test-Path -LiteralPath $lnk) {
    try {
      $shortcut = $shell.CreateShortcut($lnk)
      if ($shortcut.TargetPath -ieq $dest) { Remove-Item -LiteralPath $lnk -Force -ErrorAction SilentlyContinue }
    } catch {}
  }
}
Remove-Item -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckClient' -Recurse -Force -ErrorAction SilentlyContinue
for ($i = 0; $i -lt 20; $i++) {
  if (-not (Test-Path -LiteralPath $dir)) { break }
  Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
  if (-not (Test-Path -LiteralPath $dir)) { break }
  Start-Sleep -Milliseconds 300
}
"#
    .replace("__PID__", &std::process::id().to_string());
    if let Err(error) = streamdeck_update::spawn_powershell(&script, &[]) {
        let log = std::env::temp_dir().join("StreamDeck-Client-Uninstall-error.log");
        let _ = std::fs::write(&log, format!("{error}\n"));
        eprintln!("StreamDeck uninstall failed: {error}");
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
