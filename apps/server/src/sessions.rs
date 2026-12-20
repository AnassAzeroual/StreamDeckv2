//! Signed-in user sessions offered as fast-switch keys.
//!
//! Only used on Windows. When the privileged switch helper is installed
//! (`apps/server/windows/install-switch-helper.ps1`), the server advertises the
//! local accounts that currently have a signed-in Windows session (console or
//! disconnected local session). Switching runs `tscon` between those sessions;
//! both stay signed in and keep their apps. No password, credential, or
//! auto-login flow exists: an account without a signed-in session is not
//! offered and cannot be switched to.

use std::collections::HashSet;

use streamdeck_protocol::{MAX_USER_ACCOUNTS, UserAccountDescriptor};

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

/// Convert signed-in sessions to advertised accounts (deduplicated by name,
/// sorted case-insensitively). Only signed-in accounts are returned.
fn accounts_from_sessions(sessions: &[UserSession]) -> Vec<UserAccountDescriptor> {
    let mut seen = HashSet::new();
    let mut accounts = Vec::new();
    for session in sessions {
        let user = session.user.trim();
        if user.is_empty()
            || session.id == 0
            || user.eq_ignore_ascii_case("services")
            || user.eq_ignore_ascii_case("rdp-tcp")
            || !seen.insert(user.to_lowercase())
        {
            continue;
        }
        accounts.push(UserAccountDescriptor {
            name: user.to_owned(),
            session_id: session.id,
            session_state: session.state.clone(),
        });
        if accounts.len() >= MAX_USER_ACCOUNTS {
            break;
        }
    }
    accounts.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    accounts
}

/// Accounts with a signed-in Windows session (Windows + helper only).
pub fn user_accounts() -> Vec<UserAccountDescriptor> {
    #[cfg(windows)]
    {
        if !helper_installed() {
            return Vec::new();
        }
        accounts_from_sessions(&enumerate_sessions())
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
    fn accounts_lists_only_signed_in_users_deduped_and_sorted() {
        let sessions = vec![
            UserSession {
                session_name: "console".to_owned(),
                user: "devtips".to_owned(),
                id: 1,
                state: "Active".to_owned(),
            },
            UserSession {
                session_name: String::new(),
                user: "KOCO".to_owned(),
                id: 2,
                state: "Disc".to_owned(),
            },
            UserSession {
                session_name: "rdp-tcp#0".to_owned(),
                user: "koco".to_owned(),
                id: 3,
                state: "Disc".to_owned(),
            },
            UserSession {
                session_name: "services".to_owned(),
                user: "services".to_owned(),
                id: 0,
                state: "Disc".to_owned(),
            },
        ];
        let accounts = accounts_from_sessions(&sessions);
        assert_eq!(accounts.len(), 2);
        // Sorted case-insensitively: devtips before KOCO; duplicate KOCO dropped.
        assert_eq!(accounts[0].name, "devtips");
        assert_eq!(accounts[0].session_id, 1);
        assert_eq!(accounts[0].session_state, "Active");
        assert_eq!(accounts[1].name, "KOCO");
        assert_eq!(accounts[1].session_id, 2);
        assert_eq!(accounts[1].session_state, "Disc");
    }
}
