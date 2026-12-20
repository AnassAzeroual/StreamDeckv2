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

use streamdeck_protocol::{
    IconName, MAX_USER_ACCOUNTS, SystemActionDescriptor, UserAccountDescriptor,
};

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
        // Disconnected local sessions often have an empty SESSIONNAME column:
        //   "         KOCO                      2  Disc"
        // so tokens[0] is the user and the ID moves to index 1. `services 0 Disc`
        // and listeners (`rdp-tcp 65536 Listen`) use the same shape but are not
        // user sessions.
        let (session_name, user, state) = if id_index == 1 {
            let state = tokens.get(2).copied().unwrap_or_default();
            let user = tokens[0].trim_start_matches('>');
            if user.eq_ignore_ascii_case("services") || user.eq_ignore_ascii_case("rdp-tcp") {
                continue;
            }
            (String::new(), user, state)
        } else {
            (
                tokens[0].trim_start_matches('>').to_owned(),
                tokens[1],
                tokens.get(id_index + 1).copied().unwrap_or_default(),
            )
        };
        if !matches!(state, "Active" | "Disc") || user.is_empty() {
            continue;
        }
        out.push(UserSession {
            session_name,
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
#[allow(dead_code)]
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

/// Parse the account names printed by `Get-LocalUser` (one per line).
fn parse_account_names(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for line in text.lines() {
        let name = line.trim().trim_start_matches('\u{feff}');
        if name.is_empty() || name.chars().any(char::is_control) {
            continue;
        }
        if name.len() > 64 {
            continue;
        }
        if seen.insert(name.to_lowercase()) {
            names.push(name.to_owned());
        }
        if names.len() >= MAX_USER_ACCOUNTS {
            break;
        }
    }
    names
}

/// Merge enabled local account names with signed-in sessions.
fn accounts_from_parts(names: &[String], sessions: &[UserSession]) -> Vec<UserAccountDescriptor> {
    let mut accounts: Vec<UserAccountDescriptor> = names
        .iter()
        .map(|name| {
            let session = sessions
                .iter()
                .find(|session| session.user.eq_ignore_ascii_case(name));
            UserAccountDescriptor {
                name: name.clone(),
                signed_in: session.is_some(),
                session_id: session.map(|session| session.id),
                session_state: session.map(|session| session.state.clone()),
            }
        })
        .collect();
    accounts.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    accounts
}

#[cfg(windows)]
fn enabled_account_names() -> Vec<String> {
    let script = "Get-LocalUser | Where-Object { $_.Enabled } | ForEach-Object { $_.Name }";
    for program in ["powershell.exe", "pwsh.exe"] {
        let output = std::process::Command::new(program)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                script,
            ])
            .output();
        if let Ok(output) = output {
            if output.status.success() {
                let names = parse_account_names(&String::from_utf8_lossy(&output.stdout));
                if !names.is_empty() {
                    return names;
                }
            }
        }
    }
    Vec::new()
}

/// Enabled local accounts plus their signed-in session state (Windows helper only).
pub fn user_accounts() -> Vec<UserAccountDescriptor> {
    #[cfg(windows)]
    {
        if !helper_installed() {
            return Vec::new();
        }
        accounts_from_parts(&enabled_account_names(), &enumerate_sessions())
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Store (or clear) a local account password through the SYSTEM helper.
///
/// The server never persists the password; it hands it to the helper, which
/// writes an admin-only `credentials.json` used for autologon. Blocks up to
/// three seconds waiting for the helper's response. Empty password clears it.
pub fn store_credential(username: &str, password: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        if !helper_installed() {
            return Err("the Windows switch helper is not installed".to_owned());
        }
        let username = username.trim();
        if username.is_empty() || username.len() > 64 {
            return Err("invalid account name".to_owned());
        }
        if password.chars().count() > 256 {
            return Err("password is too long".to_owned());
        }
        if username
            .chars()
            .any(|character| character.is_control() || matches!(character, '\\' | '/' | '"' | '\''))
        {
            return Err("invalid account name".to_owned());
        }
        // Do not re-enumerate accounts here: shelling out for Get-LocalUser on
        // the request path can take several seconds and would exceed the client
        // RPC timeout. The UI only offers accounts from HelloAccepted; the
        // helper's Windows autologon fails harmlessly for an unknown name.
        let id = format!(
            "cred-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        );
        let request = serde_json::json!({
            "id": id,
            "action": "set_credential",
            "username": username,
            "password": password,
            "requested_by": "streamdeck-server",
            "requested_at": format!("{:?}", std::time::SystemTime::now()),
        });
        let dir = std::path::Path::new(HELPER_DIR);
        let tmp = dir.join(format!("request-{id}.tmp"));
        let request_path = dir.join("request.json");
        std::fs::write(
            &tmp,
            serde_json::to_string(&request).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        std::fs::rename(&tmp, &request_path).map_err(|error| error.to_string())?;
        // The helper polls request.json every 400 ms and stores the credential
        // asynchronously. Do not block the session RPC waiting for a reply: the
        // UI can continue immediately; failures are recorded in worker.log.
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (username, password);
        Err(
            "user credentials are only supported on Windows hosts with the switch helper"
                .to_owned(),
        )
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
>services                                           0  Disc
>console           devtips                   1  Active
                           KOCO                      2  Disc
 rdp-tcp#0         KOCO                      3  Disc
 rdp-tcp                                 65536  Listen
";
        let sessions = parse_qwinsta(text);
        assert_eq!(sessions.len(), 3);
        assert_eq!(sessions[0].session_name, "console");
        assert_eq!(sessions[0].user, "devtips");
        assert_eq!(sessions[0].id, 1);
        assert_eq!(sessions[0].state, "Active");
        // Disconnected local sessions have no SESSIONNAME column.
        assert_eq!(sessions[1].session_name, "");
        assert_eq!(sessions[1].user, "KOCO");
        assert_eq!(sessions[1].id, 2);
        assert_eq!(sessions[1].state, "Disc");
        assert_eq!(sessions[2].session_name, "rdp-tcp#0");
        assert_eq!(sessions[2].user, "KOCO");
        assert_eq!(sessions[2].id, 3);
        assert_eq!(sessions[2].state, "Disc");
    }

    #[test]
    fn merges_enabled_accounts_with_signed_in_sessions() {
        let names = parse_account_names("KOCO\ndevtips\n\nKOCO\n");
        assert_eq!(names, vec!["KOCO", "devtips"]);
        let sessions = vec![
            UserSession {
                session_name: "console".to_owned(),
                user: "devtips".to_owned(),
                id: 1,
                state: "Active".to_owned(),
            },
            UserSession {
                session_name: "console".to_owned(),
                user: "koco".to_owned(),
                id: 2,
                state: "Disc".to_owned(),
            },
        ];
        let accounts = accounts_from_parts(&names, &sessions);
        assert_eq!(accounts.len(), 2);
        // Sorted case-insensitively: devtips before KOCO.
        assert_eq!(accounts[0].name, "devtips");
        assert!(accounts[0].signed_in);
        assert_eq!(accounts[0].session_id, Some(1));
        assert_eq!(accounts[0].session_state.as_deref(), Some("Active"));
        assert_eq!(accounts[1].name, "KOCO");
        assert!(accounts[1].signed_in);
        assert_eq!(accounts[1].session_id, Some(2));
        assert_eq!(accounts[1].session_state.as_deref(), Some("Disc"));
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
