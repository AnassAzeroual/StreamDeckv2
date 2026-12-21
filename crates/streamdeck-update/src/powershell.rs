//! Windows PowerShell invocation helpers shared by updaters and the installer.

use std::fmt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Error from invoking PowerShell.
#[derive(Debug)]
pub enum PowerShellError {
    /// The PowerShell process could not be started.
    Spawn(std::io::Error),
    /// PowerShell exited with a non-zero status.
    Failed {
        /// Process exit status.
        status: std::process::ExitStatus,
        /// Captured stdout text.
        stdout: String,
        /// Captured stderr text.
        stderr: String,
    },
    /// PowerShell is not available on this target (Android, Linux, macOS).
    Unsupported,
}

impl fmt::Display for PowerShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn(error) => write!(f, "Could not run PowerShell: {error}"),
            Self::Failed { stderr, .. } => write!(
                f,
                "PowerShell failed: {}",
                stderr.lines().next().unwrap_or("unknown error")
            ),
            Self::Unsupported => {
                f.write_str("PowerShell automation is supported on Windows only")
            }
        }
    }
}

impl std::error::Error for PowerShellError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn(error) => Some(error),
            Self::Failed { .. } | Self::Unsupported => None,
        }
    }
}

/// Quote a value as a PowerShell single-quoted string literal.
#[must_use]
pub fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Run a PowerShell script non-interactively with a hidden window and captured
/// stdout. Extra `envs` are set on the child process.
///
/// # Errors
///
/// Returns [`PowerShellError`] when the process cannot start, exits non-zero,
/// or PowerShell is unavailable on this platform.
#[cfg(windows)]
pub fn run_powershell(
    script: &str,
    envs: &[(&str, String)],
) -> Result<String, PowerShellError> {
    use std::os::windows::process::CommandExt as _;
    use std::process::{Command, Stdio};

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().map_err(PowerShellError::Spawn)?;
    if !output.status.success() {
        return Err(PowerShellError::Failed {
            status: output.status,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Non-Windows stub: PowerShell automation is Windows-only.
///
/// # Errors
///
/// Always returns [`PowerShellError::Unsupported`].
#[cfg(not(windows))]
pub fn run_powershell(
    _script: &str,
    _envs: &[(&str, String)],
) -> Result<String, PowerShellError> {
    Err(PowerShellError::Unsupported)
}

/// Start a PowerShell script detached (does not wait for exit) with a hidden
/// window, optionally setting `envs`. Used for helpers that must outlive the
/// current process.
///
/// # Errors
///
/// Returns [`PowerShellError`] when the process cannot start or PowerShell is
/// unavailable on this platform.
#[cfg(windows)]
pub fn spawn_powershell(
    script: &str,
    envs: &[(&str, String)],
) -> Result<(), PowerShellError> {
    use std::os::windows::process::CommandExt as _;
    use std::process::Command;

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW);
    for (key, value) in envs {
        command.env(key, value);
    }
    command.spawn().map(|_| ()).map_err(PowerShellError::Spawn)
}

/// Non-Windows stub: PowerShell automation is Windows-only.
///
/// # Errors
///
/// Always returns [`PowerShellError::Unsupported`].
#[cfg(not(windows))]
pub fn spawn_powershell(
    _script: &str,
    _envs: &[(&str, String)],
) -> Result<(), PowerShellError> {
    Err(PowerShellError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_quote_doubles_single_quotes() {
        assert_eq!(ps_quote("plain"), "'plain'");
        assert_eq!(ps_quote("it's"), "'it''s'");
    }
}
