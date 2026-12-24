//! macOS Accessibility permission guidance.

use std::{io, path::Path, process::Command};

use streamdeck_server::logging::UiLogEntry;

const ACCESSIBILITY_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
const SYSTEM_SETTINGS_APP: &str = "/System/Applications/System Settings.app";

fn accessibility_settings_command(explicit_settings_app: bool) -> Command {
    let mut command = Command::new("/usr/bin/open");
    if explicit_settings_app {
        // macOS 13+ may not foreground the existing Settings window for a URL
        // alone. Supplying the app makes LaunchServices activate that window.
        command.arg("-a").arg(SYSTEM_SETTINGS_APP);
    }
    command.arg(ACCESSIBILITY_SETTINGS_URL);
    command
}

/// Open System Settings directly on Privacy & Security > Accessibility.
pub(crate) fn open_accessibility_settings() -> io::Result<()> {
    let mut command = accessibility_settings_command(Path::new(SYSTEM_SETTINGS_APP).is_dir());
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "opening Accessibility settings exited with {status}"
        )))
    }
}

/// True when a fresh engine log shows that an action failed because macOS
/// denied the Accessibility permission needed for input injection.
pub(crate) fn is_permission_failure_log(entry: &UiLogEntry) -> bool {
    entry.target == "streamdeck_engine::engine"
        && entry.level == "warn"
        && (entry.message.contains("Accessibility permission")
            || entry.message.contains("input permission denied"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_the_accessibility_privacy_pane() {
        let command = accessibility_settings_command(false);
        assert_eq!(command.get_program(), "/usr/bin/open");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [ACCESSIBILITY_SETTINGS_URL]
        );
        assert!(ACCESSIBILITY_SETTINGS_URL.ends_with("Privacy_Accessibility"));

        let command = accessibility_settings_command(true);
        assert_eq!(command.get_program(), "/usr/bin/open");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["-a", SYSTEM_SETTINGS_APP, ACCESSIBILITY_SETTINGS_URL]
        );
    }

    #[test]
    fn recognises_accessibility_failure_logs() {
        let mut entry = UiLogEntry {
            seq: 1,
            timestamp_ms: 0,
            level: "warn".to_owned(),
            target: "streamdeck_engine::engine".to_owned(),
            message: "duration_ms=102 macOS Accessibility permission is required".to_owned(),
        };
        assert!(is_permission_failure_log(&entry));

        entry.message = "duration_ms=102 input permission denied".to_owned();
        assert!(is_permission_failure_log(&entry));

        entry.message = "duration_ms=102 script exited with code 1".to_owned();
        assert!(!is_permission_failure_log(&entry));

        entry.message = "duration_ms=102 macOS Accessibility permission is required".to_owned();
        entry.target = "streamdeck_server::system".to_owned();
        assert!(!is_permission_failure_log(&entry));
    }
}
