//! Small persisted preferences for the native server window.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// GUI preferences stored next to the server data.
///
/// Each field is an independent user-facing setting; the booleans map 1:1 to
/// the serialized JSON keys.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuiSettings {
    /// Close (X) hides the window to the tray and keeps serving.
    #[serde(default = "yes")]
    pub close_to_tray: bool,
    /// Minimize hides the window to the tray.
    #[serde(default = "yes")]
    pub minimize_to_tray: bool,
    /// Start hidden in the tray when launched normally (also `--minimized`).
    #[serde(default)]
    pub start_minimized: bool,
    /// Whether the per-user Startup shortcut is expected to be enabled.
    #[serde(default)]
    pub start_with_windows: bool,
}

fn yes() -> bool {
    true
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            minimize_to_tray: true,
            start_minimized: false,
            start_with_windows: false,
        }
    }
}

/// Path of the GUI preferences file inside the data directory.
#[must_use]
pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("server_app_settings.json")
}

/// Load GUI preferences, falling back to defaults when absent or invalid.
#[must_use]
pub fn load(data_dir: &Path) -> GuiSettings {
    let path = settings_path(data_dir);
    let mut settings: GuiSettings = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    #[cfg(windows)]
    {
        settings.start_with_windows =
            startup_shortcut_path().is_some_and(|shortcut| shortcut.exists());
    }
    settings
}

/// Save GUI preferences, creating the data directory if needed.
///
/// # Errors
///
/// Returns a human-readable message when the file cannot be written.
pub fn save(data_dir: &Path, settings: &GuiSettings) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|error| error.to_string())?;
    let mut text = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
    text.push('\n');
    std::fs::write(settings_path(data_dir), text).map_err(|error| error.to_string())
}

/// Full path of the Startup-folder shortcut used for start-with-Windows.
#[cfg(windows)]
#[must_use]
pub fn startup_shortcut_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("StreamDeck Server.lnk"),
    )
}

/// Create or remove the per-user Startup shortcut for the GUI app.
///
/// On Windows this writes `StreamDeck Server.lnk` pointing at the current
/// executable with `--minimized`; on other platforms it returns a clear error
/// (the UI hides the toggle outside Windows).
///
/// # Errors
///
/// Returns a human-readable message when PowerShell or the shortcut operation
/// fails.
#[cfg(windows)]
pub fn set_start_with_windows(enabled: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let Some(shortcut) = startup_shortcut_path() else {
        return Err("could not locate the Startup folder".to_owned());
    };
    if !enabled {
        if shortcut.exists() {
            std::fs::remove_file(&shortcut).map_err(|error| error.to_string())?;
        }
        return Ok(());
    }
    let exe = exe.to_string_lossy();
    let work = exe
        .rsplit_once('\\')
        .map_or_else(String::new, |(dir, _)| dir.to_owned());
    let script = format!(
        "$ErrorActionPreference='Stop'; $ws=New-Object -ComObject WScript.Shell; \
         $sc=$ws.CreateShortcut('{}'); $sc.TargetPath='{}'; $sc.Arguments='--minimized'; \
         $sc.WorkingDirectory='{}'; $sc.WindowStyle=7; \
         $sc.Description='StreamDeck Server'; $sc.IconLocation='{},0'; $sc.Save()",
        streamdeck_update::ps_quote(&shortcut.to_string_lossy()),
        streamdeck_update::ps_quote(&exe),
        streamdeck_update::ps_quote(&work),
        streamdeck_update::ps_quote(&exe),
    );
    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("PowerShell exited with {status}"))
    }
}

/// Non-Windows stub: the toggle is hidden, but keep the API available.
#[cfg(not(windows))]
pub fn set_start_with_windows(_enabled: bool) -> Result<(), String> {
    Err("Start with Windows is available on Windows builds only".to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn settings_default_and_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "streamdeck-app-settings-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let missing = load(&dir);
        assert!(missing.close_to_tray);
        assert!(missing.minimize_to_tray);
        assert!(!missing.start_minimized);
        let custom = GuiSettings {
            close_to_tray: false,
            minimize_to_tray: true,
            start_minimized: true,
            start_with_windows: false,
        };
        save(&dir, &custom).expect("save settings");
        let loaded = load(&dir);
        assert!(!loaded.close_to_tray);
        assert!(loaded.minimize_to_tray);
        assert!(loaded.start_minimized);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
