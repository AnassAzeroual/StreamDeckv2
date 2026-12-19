//! Signed-in user sessions offered as fast-switch keys.
//!
//! Only used on Windows. When the privileged switch helper is installed
//! (`apps/server/windows/install-switch-helper.ps1`), the server appends one
//! "Switch to <user>" OS action per signed-in user session. Executing such an
//! action runs the unprivileged request script; the SYSTEM worker switches the
//! console with `tscon` between sessions that are already signed in, so no
//! password is needed and the other session keeps its apps running.
//!
//! If a user is not signed in, no action is offered for them; auto-login with a
//! saved password is a separate flow and is not handled here.

use std::collections::HashSet;

use streamdeck_protocol::{IconName, SystemActionDescriptor};

#[cfg(windows)]
const HELPER_DIR: &str = r"C:\ProgramData\StreamDeckSwitch";

/// One signed-in Windows user session (console or disconnected local session).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserSession {
    /// Session name reported by `qwinsta` (e.g. `console`).
    pub session_name: String,
    /// Account name (e.g. `devtips`, `KOCO`).
    pub user: String,
    /// Session ID used by `tscon`.
    pub id: u32,
    /// `Active`, `Disc`, ...
    pub state: String,
}

/// Parse `qwinsta` output into user sessions (`Active` / `Disc` rows only).
///
/// The output format is whitespace-aligned; session names may carry a leading
/// `>` for the current console and RDP listeners have no user (skipped).
pub fn parse_qwinsta(text: &str) -> Vec<UserSession> {
    let mut out = Vec::new();
    for line in text.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let Some((id_index, id)) = tokens
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(index, token)| token.parse::<u32>().ok().map(|value| (index, value)))
        else {
            continue;
        };
        if id_index < 2 {
            // `services 0 Disc` has no user.
            continue;
        }
        let state = tokens.get(id_index + 1).copied().unwrap_or_default();
        if !matches!(state, "Active" | "Disc") {
            continue;
        }
        let user = tokens[1];
        if user.is_empty() {
            continue;
        }
        out.push(UserSession {
            session_name: tokens[0].trim_start_matches('>').to_owned(),
            user: user.to_owned(),
            id,
            state: state.to_owned(),
        });
    }
    out
}

/// Build one switch action per signed-in user (deduplicated by account name).
pub fn actions_for_sessions(sessions: &[UserSession]) -> Vec<SystemActionDescriptor> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for session in sessions {
        let user = session.user.trim();
        if user.is_empty() || !seen.insert(user.to_lowercase()) {
            continue;
        }
        let mut args = vec![
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-WindowStyle".to_owned(),
            "Hidden".to_owned(),
            "-ExecutionPolicy".to_owned(),
            "Bypass".to_owned(),
            "-File".to_owned(),
            r"C:\ProgramData\StreamDeckSwitch\request.ps1".to_owned(),
        ];
        args.extend([
            "-Action".to_owned(),
            "switch_session".to_owned(),
            "-User".to_owned(),
            user.to_owned(),
        ]);
        out.push(SystemActionDescriptor {
            id: format!("os.session.{}", user.to_lowercase()),
            name: format!("Switch to {user}"),
            description: Some(format!(
                "Switch to the session signed in as {user} without signing out"
            )),
            icon: IconName::Unlock,
            target: "powershell.exe".to_owned(),
            args,
        });
    }
    out
}

/// True when the privileged switch helper has been installed on this PC.
#[cfg(windows)]
fn helper_installed() -> bool {
    std::path::Path::new(HELPER_DIR)
        .join("request.ps1")
        .is_file()
        && std::path::Path::new(HELPER_DIR)
            .join("installed.txt")
            .is_file()
}

/// Enumerate signed-in sessions via `qwinsta` (Windows only).
#[cfg(windows)]
fn enumerate_sessions() -> Vec<UserSession> {
    let output = std::process::Command::new("qwinsta").output();
    match output {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            parse_qwinsta(&text)
        }
        _ => Vec::new(),
    }
}

/// Session switch actions for the current PC (Windows only, helper required).
pub fn session_switch_actions() -> Vec<SystemActionDescriptor> {
    #[cfg(windows)]
    {
        if !helper_installed() {
            return Vec::new();
        }
        actions_for_sessions(&enumerate_sessions())
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn parses_qwinsta_user_rows_and_skips_services_and_listeners() {
        let text = "\
 SESSIONNAME       USERNAME                 ID  STATE   TYPE        DEVICE
 services                                            0  Disc
>console           devtips                   1  Active
 rdp-tcp#0         KOCO                      2  Disc
 rdp-tcp                                 65536  Listen
";
        let sessions = parse_qwinsta(text);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].session_name, "console");
        assert_eq!(sessions[0].user, "devtips");
        assert_eq!(sessions[0].id, 1);
        assert_eq!(sessions[0].state, "Active");
        assert_eq!(sessions[1].session_name, "rdp-tcp#0");
        assert_eq!(sessions[1].user, "KOCO");
        assert_eq!(sessions[1].id, 2);
        assert_eq!(sessions[1].state, "Disc");
    }

    #[test]
    fn builds_unique_switch_actions_by_account() {
        let sessions = vec![
            UserSession {
                session_name: "console".to_owned(),
                user: "devtips".to_owned(),
                id: 1,
                state: "Active".to_owned(),
            },
            UserSession {
                session_name: "console".to_owned(),
                user: "KOCO".to_owned(),
                id: 2,
                state: "Disc".to_owned(),
            },
            UserSession {
                session_name: "rdp-tcp#0".to_owned(),
                user: "KOCO".to_owned(),
                id: 3,
                state: "Disc".to_owned(),
            },
        ];
        let actions = actions_for_sessions(&sessions);
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].id, "os.session.devtips");
        assert_eq!(actions[0].name, "Switch to devtips");
        assert_eq!(actions[1].id, "os.session.koco");
        assert_eq!(actions[1].name, "Switch to KOCO");
        assert!(
            actions[0]
                .args
                .iter()
                .any(|arg| arg.contains("request.ps1"))
        );
        assert_eq!(actions[1].args.last().map(String::as_str), Some("KOCO"));
        assert_eq!(actions[1].target, "powershell.exe");
    }
}
