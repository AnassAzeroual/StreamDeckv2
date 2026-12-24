//! OS-level actions offered to clients for the server's own operating system.
//!
//! The list is platform-specific: Windows, macOS and Linux each get the
//! actions that make sense there (lock, sleep, brightness, sign out/log out,
//! restart, shut down). Clients show the list as a chooser category and copy
//! `target`/`args` into a Launch custom action, so nothing runs until the user
//! binds the action to a key and presses it. Commands are best-effort and may
//! prompt or require the OS permissions the server already needs for input.

use streamdeck_protocol::{
    IconName, MAX_SYSTEM_ACTION_DESCRIPTION_CHARS, MAX_SYSTEM_ACTION_NAME_CHARS,
    MAX_SYSTEM_ACTIONS, SystemActionDescriptor,
};

fn action(
    id: &str,
    name: &str,
    description: &str,
    icon: IconName,
    target: &str,
    args: &[&str],
) -> SystemActionDescriptor {
    SystemActionDescriptor {
        id: id.to_owned(),
        name: name.to_owned(),
        description: Some(description.to_owned()),
        icon,
        target: target.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    }
}

/// OS actions appropriate for the running server platform.
#[must_use]
pub fn system_actions() -> Vec<SystemActionDescriptor> {
    clean(platform_actions())
}

fn clean(actions: Vec<SystemActionDescriptor>) -> Vec<SystemActionDescriptor> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut item in actions {
        let id = item.id.trim().to_owned();
        item.id = id;
        item.name = item
            .name
            .trim()
            .chars()
            .take(MAX_SYSTEM_ACTION_NAME_CHARS)
            .collect();
        let target = item.target.trim().to_owned();
        item.target = target;
        item.description = item
            .description
            .map(|value| {
                value
                    .trim()
                    .chars()
                    .take(MAX_SYSTEM_ACTION_DESCRIPTION_CHARS)
                    .collect::<String>()
            })
            .filter(|value| !value.is_empty());
        item.args = item.args.into_iter().take(16).collect();
        if item.id.is_empty() || item.name.is_empty() || item.target.is_empty() {
            continue;
        }
        if item.target.chars().any(char::is_control)
            || item
                .args
                .iter()
                .any(|arg| arg.chars().any(char::is_control))
        {
            continue;
        }
        if seen.insert(item.id.to_lowercase()) {
            out.push(item);
        }
        if out.len() >= MAX_SYSTEM_ACTIONS {
            break;
        }
    }
    out
}

#[cfg(windows)]
fn platform_actions() -> Vec<SystemActionDescriptor> {
    let brightness_up = format!(
        "$b=(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness; if($null -eq $b){{exit 0}}; $n=[Math]::Max(0,[Math]::Min(100,[int]$b+10)); Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue | ForEach-Object {{ $null=$_.WmiSetBrightness(1,$n) }}"
    );
    let brightness_down = brightness_up.replace("[int]$b+10", "[int]$b-10");
    let up_args = [
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        brightness_up.as_str(),
    ];
    let down_args = [
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        brightness_down.as_str(),
    ];
    let actions = vec![
        action(
            "os.lock",
            "Lock",
            "Lock this PC",
            IconName::Lock,
            "rundll32.exe",
            &["user32.dll,LockWorkStation"],
        ),
        action(
            "os.sleep",
            "Sleep",
            "Put this PC to sleep",
            IconName::Pause,
            "rundll32.exe",
            &["powrprof.dll,SetSuspendState", "0,1,0"],
        ),
        action(
            "os.brightness_up",
            "Brightness up",
            "Increase display brightness by 10% (built-in displays with WMI brightness)",
            IconName::Lightbulb,
            "powershell.exe",
            &up_args,
        ),
        action(
            "os.brightness_down",
            "Brightness down",
            "Decrease display brightness by 10% (built-in displays with WMI brightness)",
            IconName::Lightbulb,
            "powershell.exe",
            &down_args,
        ),
        action(
            "os.sign_out",
            "Sign out",
            "Sign out of Windows",
            IconName::Power,
            "shutdown.exe",
            &["/l"],
        ),
        action(
            "os.restart",
            "Restart",
            "Restart this PC",
            IconName::Refresh,
            "shutdown.exe",
            &["/r", "/t", "0"],
        ),
        action(
            "os.shutdown",
            "Shut down",
            "Shut down this PC",
            IconName::Power,
            "shutdown.exe",
            &["/s", "/t", "0"],
        ),
    ];
    actions
}

#[cfg(target_os = "macos")]
fn platform_actions() -> Vec<SystemActionDescriptor> {
    // Absolute system binary paths: Finder-launched apps get a minimal PATH and
    // saved profiles may still carry the bare names (resolved in system.rs).
    vec![
        action(
            "os.lock",
            "Lock",
            "Lock this Mac",
            IconName::Lock,
            "/usr/bin/osascript",
            &[
                "-e",
                "tell application \"System Events\" to keystroke \"q\" using {command down, control down}",
            ],
        ),
        action(
            "os.sleep",
            "Sleep",
            "Put this Mac to sleep",
            IconName::Pause,
            "/usr/bin/osascript",
            &["-e", "tell application \"System Events\" to sleep"],
        ),
        action(
            "os.brightness_up",
            "Brightness up",
            "Increase display brightness with the macOS brightness key",
            IconName::Lightbulb,
            "/usr/bin/osascript",
            &["-e", "tell application \"System Events\" to key code 144"],
        ),
        action(
            "os.brightness_down",
            "Brightness down",
            "Decrease display brightness with the macOS brightness key",
            IconName::Lightbulb,
            "/usr/bin/osascript",
            &["-e", "tell application \"System Events\" to key code 145"],
        ),
        action(
            "os.log_out",
            "Log out",
            "Log out of macOS",
            IconName::Power,
            "/usr/bin/osascript",
            &["-e", "tell application \"System Events\" to log out"],
        ),
        action(
            "os.restart",
            "Restart",
            "Restart this Mac",
            IconName::Refresh,
            "/usr/bin/osascript",
            &["-e", "tell application \"System Events\" to restart"],
        ),
        action(
            "os.shutdown",
            "Shut down",
            "Shut down this Mac",
            IconName::Power,
            "/usr/bin/osascript",
            &["-e", "tell application \"System Events\" to shut down"],
        ),
    ]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_actions() -> Vec<SystemActionDescriptor> {
    vec![
        action(
            "os.lock",
            "Lock",
            "Lock the current session",
            IconName::Lock,
            "loginctl",
            &["lock-session"],
        ),
        action(
            "os.sleep",
            "Sleep",
            "Suspend this PC",
            IconName::Pause,
            "systemctl",
            &["suspend"],
        ),
        action(
            "os.brightness_up",
            "Brightness up",
            "Increase display brightness with brightnessctl, xbacklight, or light",
            IconName::Lightbulb,
            "sh",
            &[
                "-c",
                "if command -v brightnessctl >/dev/null 2>&1; then brightnessctl set 10%+; elif command -v xbacklight >/dev/null 2>&1; then xbacklight -inc 10; elif command -v light >/dev/null 2>&1; then light -A 10; fi",
            ],
        ),
        action(
            "os.brightness_down",
            "Brightness down",
            "Decrease display brightness with brightnessctl, xbacklight, or light",
            IconName::Lightbulb,
            "sh",
            &[
                "-c",
                "if command -v brightnessctl >/dev/null 2>&1; then brightnessctl set 10%-; elif command -v xbacklight >/dev/null 2>&1; then xbacklight -dec 10; elif command -v light >/dev/null 2>&1; then light -U 10; fi",
            ],
        ),
        action(
            "os.restart",
            "Restart",
            "Restart this PC",
            IconName::Refresh,
            "systemctl",
            &["reboot"],
        ),
        action(
            "os.shutdown",
            "Shut down",
            "Shut down this PC",
            IconName::Power,
            "systemctl",
            &["poweroff"],
        ),
    ]
}

#[cfg(not(any(windows, unix)))]
fn platform_actions() -> Vec<SystemActionDescriptor> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn clean_dedupes_caps_and_skips_invalid_entries() {
        let mut actions = vec![
            action("os.a", "Alpha", "First", IconName::Power, "cmd", &[]),
            action("os.a", "Duplicate", "Dup", IconName::Power, "cmd", &[]),
            action("", "No id", "x", IconName::Power, "cmd", &[]),
            action("os.b", "No target", "x", IconName::Power, "", &[]),
            action(
                "os.c",
                &"N".repeat(80),
                &"D".repeat(200),
                IconName::Power,
                "cmd",
                &[],
            ),
        ];
        for index in 0..30 {
            actions.push(action(
                &format!("os.x{index}"),
                "Extra",
                "Extra",
                IconName::Power,
                "cmd",
                &[],
            ));
        }
        let cleaned = clean(actions);
        assert_eq!(cleaned.len(), MAX_SYSTEM_ACTIONS);
        assert_eq!(cleaned[0].id, "os.a");
        assert_eq!(cleaned[0].name, "Alpha");
        assert_eq!(
            cleaned[1].name.chars().count(),
            MAX_SYSTEM_ACTION_NAME_CHARS
        );
        assert_eq!(
            cleaned[1].description.as_deref().unwrap().chars().count(),
            MAX_SYSTEM_ACTION_DESCRIPTION_CHARS
        );
        assert!(
            cleaned
                .iter()
                .all(|item| !item.id.is_empty() && !item.target.is_empty())
        );
        let ids: std::collections::HashSet<&str> =
            cleaned.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids.len(), cleaned.len());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_exposes_lock_and_system_commands_with_absolute_paths() {
        let actions = system_actions();
        let lock = actions.iter().find(|item| item.id == "os.lock").unwrap();
        assert_eq!(lock.target, "/usr/bin/osascript");
        assert!(
            lock.args
                .iter()
                .any(|arg| arg.contains("command down, control down"))
        );
        let sleep = actions.iter().find(|item| item.id == "os.sleep").unwrap();
        assert_eq!(sleep.target, "/usr/bin/osascript");
        assert!(
            sleep
                .args
                .iter()
                .any(|arg| arg == "tell application \"System Events\" to sleep")
        );
        let brightness_up = actions
            .iter()
            .find(|item| item.id == "os.brightness_up")
            .unwrap();
        assert!(
            brightness_up
                .args
                .iter()
                .any(|arg| arg.contains("key code 144"))
        );
        let brightness_down = actions
            .iter()
            .find(|item| item.id == "os.brightness_down")
            .unwrap();
        assert!(
            brightness_down
                .args
                .iter()
                .any(|arg| arg.contains("key code 145"))
        );
        assert!(
            actions
                .iter()
                .all(|item| item.target == "/usr/bin/osascript")
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_exposes_power_actions() {
        let actions = system_actions();
        let names: Vec<&str> = actions.iter().map(|item| item.name.as_str()).collect();
        assert!(names.contains(&"Lock"));
        assert!(names.contains(&"Sleep"));
        assert!(names.contains(&"Brightness up"));
        assert!(names.contains(&"Brightness down"));
        assert!(names.contains(&"Sign out"));
        assert!(names.contains(&"Restart"));
        assert!(names.contains(&"Shut down"));
        // Generic tsdiscon "Switch user" was removed: it only reaches the
        // sign-in screen and confused users; signed-in session switching lives
        // in the User accounts category instead.
        assert!(!names.contains(&"Switch user"));
        let shutdown = actions
            .iter()
            .find(|item| item.id == "os.shutdown")
            .unwrap();
        assert_eq!(shutdown.target, "shutdown.exe");
        assert_eq!(shutdown.args, vec!["/s", "/t", "0"]);
        let sleep = actions.iter().find(|item| item.id == "os.sleep").unwrap();
        assert_eq!(sleep.target, "rundll32.exe");
        assert_eq!(sleep.args, vec!["powrprof.dll,SetSuspendState", "0,1,0"]);
        let brightness_up = actions
            .iter()
            .find(|item| item.id == "os.brightness_up")
            .unwrap();
        let brightness_down = actions
            .iter()
            .find(|item| item.id == "os.brightness_down")
            .unwrap();
        assert_eq!(brightness_up.target, "powershell.exe");
        assert!(brightness_up.args.iter().any(|arg| arg.contains("+10")));
        assert!(brightness_down.args.iter().any(|arg| arg.contains("-10")));
        let ids: std::collections::HashSet<&str> =
            actions.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids.len(), actions.len());
    }
}
