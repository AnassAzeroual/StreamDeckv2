//! Tauri commands: validate IPC arguments, forward to `streamdeck-client-core`,
//! and return typed DTOs. All commands use `Result<_, IpcError>` so generated
//! bindings return `{ status: "ok" | "error" }` instead of rejecting.

use std::path::Path;

use streamdeck_protocol::DisplayName;
use tauri::State;

use crate::{
    dto::{
        self, AppSnapshotDto, ApplicationIconDto, CatalogStateDto, ConnectionStatusDto,
        CustomActionDto, ImportModeDto, ImportReportDto, IpcError, PingDto, ProfileDto,
        ProfileSummaryDto, ServerListDto,
    },
    state::AppState,
};

/// Maximum profile JSON read from a user-picked file (2 MiB bundle cap + slack).
const MAX_PROFILE_FILE_BYTES: u64 = 2 * 1024 * 1024 + 64 * 1024;

async fn snapshot(core: &streamdeck_client_core::ClientCore) -> Result<AppSnapshotDto, IpcError> {
    let snapshot = core.snapshot().await.map_err(IpcError::from)?;
    Ok(dto::app_snapshot_dto(&snapshot))
}

/// Return the complete UI snapshot (connection, servers, catalog, deck, profiles).
#[tauri::command]
pub async fn get_app_snapshot(state: State<'_, AppState>) -> Result<AppSnapshotDto, IpcError> {
    snapshot(&state.core).await
}

/// Return extracted icons for the connected PC's installed applications.
///
/// Icons are intentionally not part of [`AppSnapshotDto`]: snapshots refresh on
/// every state/feedback event, while icons only matter to app pickers. The UI
/// loads them once per application set and falls back to monograms when a
/// server/OS does not provide an icon.
#[tauri::command]
pub async fn get_application_icons(
    state: State<'_, AppState>,
) -> Result<Vec<ApplicationIconDto>, IpcError> {
    let snapshot = state.core.snapshot().await.map_err(IpcError::from)?;
    Ok(snapshot
        .supervisor
        .applications
        .iter()
        .filter_map(|application| {
            application.icon.as_ref().map(|icon| ApplicationIconDto {
                name: application.name.clone(),
                path: application.path.clone(),
                args: application.args.clone(),
                icon: icon.clone(),
            })
        })
        .collect())
}

/// Return the discovery server list.
#[tauri::command]
pub async fn get_servers(state: State<'_, AppState>) -> Result<ServerListDto, IpcError> {
    let snapshot = state.core.snapshot().await.map_err(IpcError::from)?;
    Ok(dto::server_list_dto(&snapshot.servers))
}

/// Return connection status and pairing state.
#[tauri::command]
pub async fn get_connection_status(
    state: State<'_, AppState>,
) -> Result<ConnectionStatusDto, IpcError> {
    Ok(snapshot(&state.core).await?.connection)
}

/// Select/connect/switch to a discovered server by ID.
#[tauri::command]
pub async fn select_server(state: State<'_, AppState>, server_id: String) -> Result<(), IpcError> {
    let server_id = dto::parse_server_id(&server_id)?;
    state
        .core
        .select_server(server_id)
        .await
        .map_err(Into::into)
}

/// Disconnect from the current server and return to the server picker.
#[tauri::command]
pub async fn disconnect(state: State<'_, AppState>) -> Result<(), IpcError> {
    state.core.disconnect().await.map_err(Into::into)
}

/// Submit a six-digit pairing PIN for the active pairing attempt.
#[tauri::command]
pub async fn submit_pairing_pin(state: State<'_, AppState>, pin: String) -> Result<(), IpcError> {
    state.core.submit_pin(pin.trim()).await.map_err(Into::into)
}

/// Cancel pairing and return to the server picker.
#[tauri::command]
pub async fn cancel_pairing(state: State<'_, AppState>) -> Result<(), IpcError> {
    state.core.cancel_pairing().await.map_err(Into::into)
}

/// Remove a server's saved pairing (pinned fingerprint and token) so the PC can
/// be paired again; re-pairing works with a PIN or open access if the PC allows it.
#[tauri::command]
pub async fn forget_server(state: State<'_, AppState>, server_id: String) -> Result<(), IpcError> {
    let server_id = dto::parse_server_id(&server_id)?;
    state
        .core
        .forget_server(server_id)
        .await
        .map_err(Into::into)
}

/// Execute an action by ID (optimistic running state; feedback arrives via events).
#[tauri::command]
pub async fn execute_action(state: State<'_, AppState>, action_id: String) -> Result<(), IpcError> {
    let action_id = dto::parse_action_id(&action_id)?;
    state
        .core
        .execute_action(action_id)
        .await
        .map_err(Into::into)
}

/// Ping the connected PC and return the measured RTT.
#[tauri::command]
pub async fn ping_server(state: State<'_, AppState>) -> Result<PingDto, IpcError> {
    let rtt_ms = state.core.ping().await.map_err(IpcError::from)?;
    Ok(PingDto { rtt_ms })
}

/// Rename the connected PC live. The server persists the name in its config,
/// updates mDNS and broadcasts the change to every connected client.
#[tauri::command]
pub async fn rename_server(state: State<'_, AppState>, name: String) -> Result<(), IpcError> {
    let trimmed = name.trim();
    let name = DisplayName::new(trimmed.to_owned())
        .map_err(|error| IpcError::invalid(format!("PC name: {error}")))?;
    state
        .core
        .rename_server(name)
        .await
        .map(|_| ())
        .map_err(IpcError::from)
}

/// Return the connected catalog and authoritative state.
#[tauri::command]
pub async fn get_catalog_and_state(
    state: State<'_, AppState>,
) -> Result<CatalogStateDto, IpcError> {
    let snapshot = state.core.snapshot().await.map_err(IpcError::from)?;
    Ok(dto::catalog_state_dto(&snapshot))
}

/// List profile summaries with the effective active flag.
#[tauri::command]
pub async fn list_profiles(state: State<'_, AppState>) -> Result<Vec<ProfileSummaryDto>, IpcError> {
    Ok(snapshot(&state.core).await?.profiles)
}

/// Get one editable profile by ID.
#[tauri::command]
pub async fn get_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<ProfileDto, IpcError> {
    let id = dto::parse_profile_id(&profile_id)?;
    let profile = state
        .core
        .get_profile(id)
        .ok_or_else(|| IpcError::new("not_found", format!("profile {profile_id} not found")))?;
    Ok(ProfileDto::from(&profile))
}

/// Validate and save an edited profile to the connected server's shared set.
#[tauri::command]
pub async fn save_profile(
    state: State<'_, AppState>,
    profile: ProfileDto,
) -> Result<ProfileDto, IpcError> {
    let domain = dto::profile_from_dto(profile)?;
    let saved = state
        .core
        .save_profile(domain)
        .await
        .map_err(IpcError::from)?;
    Ok(ProfileDto::from(&saved))
}

/// Create a new empty profile on the connected server's shared set.
#[tauri::command]
pub async fn create_profile(
    state: State<'_, AppState>,
    name: String,
    columns: u8,
    rows: u8,
) -> Result<ProfileDto, IpcError> {
    let profile = state
        .core
        .create_profile(&name, columns, rows)
        .await
        .map_err(IpcError::from)?;
    Ok(ProfileDto::from(&profile))
}

/// Delete a shared profile (the last remaining profile is protected).
#[tauri::command]
pub async fn delete_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<(), IpcError> {
    let id = dto::parse_profile_id(&profile_id)?;
    state.core.delete_profile(id).await.map_err(IpcError::from)
}

/// Activate a shared profile on the connected server.
#[tauri::command]
pub async fn activate_profile(
    state: State<'_, AppState>,
    profile_id: String,
    server_id: Option<String>,
) -> Result<(), IpcError> {
    let profile_id = dto::parse_profile_id(&profile_id)?;
    let server_id = server_id.as_deref().map(dto::parse_server_id).transpose()?;
    state
        .core
        .activate_profile(profile_id, server_id)
        .await
        .map_err(IpcError::from)
}

/// Create or update an app-authored action (inline script/typed steps) on the
/// connected server. The server compiles it and broadcasts a new catalog.
#[tauri::command]
pub async fn save_custom_action(
    state: State<'_, AppState>,
    action: CustomActionDto,
) -> Result<CustomActionDto, IpcError> {
    let domain = dto::custom_action_from_dto(action)?;
    let saved = state
        .core
        .save_custom_action(domain)
        .await
        .map_err(IpcError::from)?;
    Ok(dto::custom_action_dto(&saved))
}

/// Delete an app-authored action from the connected server.
#[tauri::command]
pub async fn delete_custom_action(
    state: State<'_, AppState>,
    action_id: String,
) -> Result<(), IpcError> {
    let id = dto::parse_action_id(&action_id)?;
    state
        .core
        .delete_custom_action(id)
        .await
        .map_err(IpcError::from)
}

/// Import a profile bundle into the connected server's shared set.
#[tauri::command]
pub async fn import_profiles(
    state: State<'_, AppState>,
    json: String,
    mode: ImportModeDto,
) -> Result<ImportReportDto, IpcError> {
    let report = state
        .core
        .import_profiles(&json, dto::import_mode(mode))
        .await
        .map_err(IpcError::from)?;
    Ok(dto::import_report(&report))
}

/// Export all profiles as a `ProfileBundle` JSON document.
#[tauri::command]
pub async fn export_profiles(state: State<'_, AppState>) -> Result<String, IpcError> {
    state.core.export_profiles().map_err(IpcError::from)
}

/// Import the preserved cached deck from an older PC into the connected fresh
/// server (replaces its empty default Home profile), then dismiss the offer.
#[tauri::command]
pub async fn apply_profile_import_offer(
    state: State<'_, AppState>,
) -> Result<ImportReportDto, IpcError> {
    let report = state
        .core
        .apply_profile_import_offer()
        .await
        .map_err(IpcError::from)?;
    Ok(dto::import_report(&report))
}

/// Keep the clean default Home page and discard the older cached import offer.
#[tauri::command]
pub async fn dismiss_profile_import_offer(state: State<'_, AppState>) -> Result<(), IpcError> {
    state
        .core
        .dismiss_profile_import_offer()
        .map_err(IpcError::from)
}

/// Fallback file import for desktop paths: read a JSON file (2 MiB cap), then
/// import it. Android content URIs are handled by the JS fs plugin path, with the
/// manual paste modal as the last fallback.
#[tauri::command]
pub async fn import_profiles_file(
    state: State<'_, AppState>,
    path: String,
    mode: ImportModeDto,
) -> Result<ImportReportDto, IpcError> {
    if path.starts_with("content://") {
        return Err(IpcError::new(
            "unsupported_uri",
            "This file is exposed as an Android content URI. Use the import dialog again or paste the JSON manually.",
        ));
    }
    let metadata = tokio::fs::metadata(&path)
        .await
        .map_err(|error| IpcError::new("io", format!("Cannot read the selected file: {error}")))?;
    if metadata.len() > MAX_PROFILE_FILE_BYTES {
        return Err(IpcError::new(
            "too_large",
            "The selected profile file is larger than 2 MiB.",
        ));
    }
    let json = tokio::fs::read_to_string(&path)
        .await
        .map_err(|error| IpcError::new("io", format!("Cannot read the selected file: {error}")))?;
    let report = state
        .core
        .import_profiles(&json, dto::import_mode(mode))
        .await
        .map_err(IpcError::from)?;
    Ok(dto::import_report(&report))
}

/// Fallback file export for desktop paths: write the exported bundle to a path
/// chosen in the save dialog.
#[tauri::command]
pub async fn export_profiles_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), IpcError> {
    if path.starts_with("content://") {
        return Err(IpcError::new(
            "unsupported_uri",
            "This location is exposed as an Android content URI. Use the save dialog again or copy the JSON manually.",
        ));
    }
    let json = state.core.export_profiles().map_err(IpcError::from)?;
    write_text_file(Path::new(&path), &json)
        .await
        .map_err(|error| IpcError::new("io", format!("Cannot write the selected file: {error}")))
}

async fn write_text_file(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await?;
        }
    }
    tokio::fs::write(path, contents.as_bytes()).await
}

/// Check the latest public GitHub release for a newer Windows desktop build.
#[tauri::command]
pub fn check_client_update() -> Result<crate::update::ClientUpdateDto, IpcError> {
    Ok(crate::update::check_for_update())
}

/// Download, verify and install the available Windows desktop update.
#[tauri::command]
pub fn install_client_update() -> Result<(), IpcError> {
    crate::update::install_update().map_err(|message| IpcError::new("update", message))
}

/// Collect all commands for tauri-specta.
///
/// This lives next to the command definitions because `#[tauri::command]`
/// generates module-local helper macros that `collect_commands!` resolves in the
/// defining module.
#[must_use]
pub fn collected_commands() -> tauri_specta::Commands<tauri::Wry> {
    tauri_specta::collect_commands![
        get_app_snapshot,
        get_application_icons,
        get_servers,
        get_connection_status,
        select_server,
        disconnect,
        submit_pairing_pin,
        cancel_pairing,
        forget_server,
        execute_action,
        ping_server,
        rename_server,
        get_catalog_and_state,
        list_profiles,
        get_profile,
        save_profile,
        create_profile,
        delete_profile,
        activate_profile,
        save_custom_action,
        delete_custom_action,
        import_profiles,
        export_profiles,
        apply_profile_import_offer,
        dismiss_profile_import_offer,
        import_profiles_file,
        export_profiles_file,
        check_client_update,
        install_client_update,
    ]
}
