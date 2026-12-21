//! Windows per-user installation and auto-start for the PC server.
//!
//! `streamdeck-server --install` makes the server discoverable and persistent
//! for the current Windows user without an installer framework:
//!
//! * copies the server executable, configuration, scripts and data to
//!   `%LOCALAPPDATA%\\StreamDeck\\` (a stable location independent of Downloads);
//! * creates **StreamDeck Server** shortcuts in the Start Menu, on the Desktop,
//!   and in the Startup folder (so it runs minimized at every sign-in);
//! * registers an **Installed apps** entry whose Uninstall runs
//!   `streamdeck-server.exe --uninstall`;
//! * starts the installed server now (unless `--no-start`).
//!
//! `--uninstall` removes shortcuts, the Installed-apps entry and program files
//! while keeping data (identities, pairings, profiles, logs) unless
//! `--purge-data` is passed. The server needs the interactive desktop session
//! for input injection, so a per-user Startup shortcut is used rather than a
//! Windows service.
//!
//! The Windows implementation lives in the `windows` submodule; other targets
//! return clear "Windows only" errors with the same public API.

use std::path::Path;

use crate::AppError;

/// Name of the Start Menu / Desktop / Startup shortcut.
pub const SHORTCUT_NAME: &str = "StreamDeck Server";

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{install_impl, uninstall_impl};

/// Install the server for the current Windows user and optionally start it.
///
/// # Errors
///
/// Returns an [`AppError`] when the config is invalid, files cannot be copied,
/// or shortcuts/registry entries cannot be created.
pub fn install_cli(config: &Path, data_dir: Option<&Path>, start: bool) -> Result<(), AppError> {
    install_impl(config, data_dir, start, false)
        .map_err(|message| AppError::runtime(anyhow::anyhow!(message)))
}

/// Install from the native server app executable. The headless CLI is copied
/// from a sibling if available; the GUI becomes the Start Menu/Desktop/Startup
/// target.
///
/// # Errors
///
/// Returns an [`AppError`] when the configuration is invalid or installation
/// fails.
pub fn install_from_app(
    config: &Path,
    data_dir: Option<&Path>,
    start: bool,
) -> Result<(), AppError> {
    install_impl(config, data_dir, start, true)
        .map_err(|message| AppError::runtime(anyhow::anyhow!(message)))
}

/// Remove the installed server shortcuts and program files.
///
/// # Errors
///
/// Returns an [`AppError`] when files or shortcuts cannot be removed.
pub fn uninstall_cli(purge_data: bool) -> Result<(), AppError> {
    uninstall_impl(purge_data).map_err(|message| AppError::runtime(anyhow::anyhow!(message)))
}

#[cfg(not(windows))]
fn install_impl(
    _config: &Path,
    _data_dir: Option<&Path>,
    _start: bool,
    _current_is_app: bool,
) -> Result<(), String> {
    Err("--install is currently supported on Windows only; on Linux/macOS run the server directly or install a user service".to_owned())
}

#[cfg(not(windows))]
fn uninstall_impl(_purge_data: bool) -> Result<(), String> {
    Err("--uninstall is currently supported on Windows only".to_owned())
}
