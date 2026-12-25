//! Interpreter resolution and preflight evaluation helpers.

use std::path::{Path, PathBuf};

use crate::config::{
    InterpreterOverride, Platform, PreflightCheck, RunnerConfig, ScriptDef, ScriptRunnerKind,
};
use crate::error::ScriptPreflightError;
use crate::id::ScriptId;

/// A resolved interpreter executable plus all arguments that precede the
/// script path (override/default arguments and runner flags such as `-u`,
/// `-NoProfile`, and `-File`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedInterpreter {
    /// Executable path resolved via `which_global` or an absolute path.
    pub program: PathBuf,
    /// Arguments inserted before the script path and configured script args.
    pub args: Vec<String>,
}

impl ResolvedInterpreter {
    /// Human-readable command prefix for diagnostics (does not include script
    /// path or script arguments).
    #[must_use]
    pub fn display_command(&self) -> String {
        let mut parts = vec![self.program.display().to_string()];
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}

/// Result of a successful preflight pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptPreflightReport {
    /// Script that was checked.
    pub script_id: ScriptId,
    /// Canonical script path under the script root.
    pub resolved_path: PathBuf,
    /// Interpreter that would be launched.
    pub interpreter: ResolvedInterpreter,
    /// Effective timeout in milliseconds.
    pub timeout_ms: u64,
    /// Number of user-declared preflight checks evaluated (all passed).
    pub checks_evaluated: usize,
}

/// One entry returned by [`crate::ScriptRunner::preflight_all`] for `--check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptPreflightOutcome {
    /// Script that was checked.
    pub script_id: ScriptId,
    /// Preflight report or the failure that would reject the run.
    pub result: Result<ScriptPreflightReport, crate::error::ScriptRunError>,
}

/// Resolve an interpreter for `kind`, using an explicit override or the OS
/// default candidate chain.
///
/// Chains:
/// - `python`: Windows `py -3`, `python`, `python3`; Unix `python3`, `python`.
/// - `sh`: `sh`; `bash`: `bash`.
/// - `pwsh`: `pwsh` (all platforms).
/// - `powershell`: Windows `powershell.exe`, then `pwsh`; non-Windows `pwsh`.
///
/// # Errors
///
/// Returns [`ScriptPreflightError::InterpreterUnavailable`] when no candidate
/// resolves.
pub(crate) fn resolve_interpreter(
    kind: ScriptRunnerKind,
    overrides: &std::collections::BTreeMap<ScriptRunnerKind, InterpreterOverride>,
) -> Result<ResolvedInterpreter, ScriptPreflightError> {
    let mut candidates: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(override_spec) = overrides.get(&kind) {
        candidates.push((override_spec.program.clone(), override_spec.args.clone()));
    } else {
        match kind {
            ScriptRunnerKind::Python => {
                if cfg!(windows) {
                    candidates.push(("py".to_owned(), vec!["-3".to_owned()]));
                    candidates.push(("python".to_owned(), Vec::new()));
                    candidates.push(("python3".to_owned(), Vec::new()));
                } else {
                    candidates.push(("python3".to_owned(), Vec::new()));
                    candidates.push(("python".to_owned(), Vec::new()));
                }
            }
            ScriptRunnerKind::Sh => {
                // On Windows `sh`/`bash` on PATH are often the WSL launcher, which
                // fails when no WSL distribution is installed. Prefer Git for
                // Windows' bundled shells when they exist.
                if cfg!(windows) {
                    for program in git_shell_candidates() {
                        candidates.push((program, Vec::new()));
                    }
                }
                candidates.push(("sh".to_owned(), Vec::new()));
            }
            ScriptRunnerKind::Bash => {
                if cfg!(windows) {
                    for program in git_shell_candidates() {
                        candidates.push((program, Vec::new()));
                    }
                }
                candidates.push(("bash".to_owned(), Vec::new()));
            }
            ScriptRunnerKind::Pwsh => candidates.push(("pwsh".to_owned(), Vec::new())),
            ScriptRunnerKind::Powershell => {
                if cfg!(windows) {
                    candidates.push(("powershell.exe".to_owned(), Vec::new()));
                    candidates.push(("pwsh".to_owned(), Vec::new()));
                } else {
                    candidates.push(("pwsh".to_owned(), Vec::new()));
                }
            }
        }
    }

    let tried = candidates
        .iter()
        .map(|(program, args)| {
            if args.is_empty() {
                program.clone()
            } else {
                format!("{program} {}", args.join(" "))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    for (program, mut args) in candidates {
        let Some(resolved) = resolve_program(&program) else {
            continue;
        };
        match kind {
            ScriptRunnerKind::Python => {
                args.push("-u".to_owned());
            }
            ScriptRunnerKind::Sh | ScriptRunnerKind::Bash => {}
            ScriptRunnerKind::Pwsh | ScriptRunnerKind::Powershell => {
                args.extend([
                    "-NoLogo".to_owned(),
                    "-NoProfile".to_owned(),
                    "-NonInteractive".to_owned(),
                ]);
                if cfg!(windows) {
                    args.extend(["-ExecutionPolicy".to_owned(), "Bypass".to_owned()]);
                }
                args.push("-File".to_owned());
            }
        }
        return Ok(ResolvedInterpreter {
            program: resolved,
            args,
        });
    }

    Err(ScriptPreflightError::InterpreterUnavailable {
        runner: kind,
        tried,
    })
}

impl RunnerConfig {
    /// Interpreter families that currently resolve on this host.
    ///
    /// A configured override replaces the platform default candidate chain, so
    /// this matches the resolution used by a real run. The returned order is
    /// stable: Python, sh, Bash, PowerShell 7, Windows PowerShell.
    #[must_use]
    pub fn available_runners(&self) -> Vec<ScriptRunnerKind> {
        [
            ScriptRunnerKind::Python,
            ScriptRunnerKind::Sh,
            ScriptRunnerKind::Bash,
            ScriptRunnerKind::Pwsh,
            ScriptRunnerKind::Powershell,
        ]
        .into_iter()
        .filter(|runner| resolve_interpreter(*runner, &self.interpreters).is_ok())
        .collect()
    }
}

/// Locate Git for Windows' bundled `bash.exe` (used for bash/sh scripts and the
/// optional visible console viewer). Returns `None` on non-Windows hosts or
/// when Git for Windows is not installed.
///
/// The plain `bash`/`sh` names on Windows PATH frequently resolve to the WSL
/// launcher (`%LOCALAPPDATA%\Microsoft\WindowsApps\bash.exe`), which fails with
/// "Windows Subsystem for Linux has no installed distributions" unless a WSL
/// distribution is present. Preferring Git Bash makes bash scripts work on a
/// normal Windows install.
#[must_use]
pub fn find_git_bash() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(git) = which::which_global("git") {
        // ...\Git\cmd\git.exe -> ...\Git
        if let Some(root) = git.parent().and_then(Path::parent) {
            roots.push(root.to_path_buf());
        }
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(variable) {
            let base = PathBuf::from(base);
            roots.push(base.join("Programs").join("Git"));
            roots.push(base.join("Git"));
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files\Git"));
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Git"));
    for root in roots {
        for relative in ["bin/bash.exe", "usr/bin/bash.exe"] {
            let candidate = root.join(relative);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Git for Windows shell candidates, bash first and sh second.
fn git_shell_candidates() -> Vec<String> {
    let Some(bash) = find_git_bash() else {
        return Vec::new();
    };
    let mut candidates = vec![bash.to_string_lossy().into_owned()];
    if let Some(directory) = bash.parent() {
        for sibling in ["sh.exe", "../usr/bin/sh.exe"] {
            let candidate = directory.join(sibling);
            if candidate.is_file() {
                candidates.push(candidate.to_string_lossy().into_owned());
            }
        }
    }
    candidates
}

/// Resolve an executable name on `PATH` (ignoring the current directory) or an
/// absolute existing file path.
pub(crate) fn resolve_program(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let path = Path::new(name);
    if name.contains(['/', '\\']) && !path.is_absolute() {
        return None;
    }
    if let Ok(resolved) = which::which_global(name) {
        return Some(resolved);
    }
    if path.is_absolute() && path.is_file() {
        return Some(path.to_path_buf());
    }
    None
}

/// Current hostname for `hostname` preflight checks.
///
/// Best effort: `COMPUTERNAME` (Windows), `HOSTNAME` (Unix shells),
/// `/etc/hostname`, and `/proc/sys/kernel/hostname`. Returns `None` when no
/// source yields a non-empty name.
#[must_use]
pub fn current_hostname() -> Option<String> {
    for variable in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(value) = std::env::var(variable) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    for file in ["/etc/hostname", "/proc/sys/kernel/hostname"] {
        if let Ok(value) = std::fs::read_to_string(file) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

/// Evaluate one user-declared preflight check.
///
/// `config_dir` is the canonical directory containing the server config, used
/// for relative `file_exists` paths. `env_set` considers the effective
/// environment (configured `env` overrides take precedence over the process
/// environment, matching what the script will actually see).
pub(crate) fn evaluate_user_check(
    check: &PreflightCheck,
    config_dir: &Path,
    def: &ScriptDef,
) -> Result<(), String> {
    match check {
        PreflightCheck::FileExists { path } => {
            let raw = Path::new(path);
            let candidate = if raw.is_absolute() {
                raw.to_path_buf()
            } else {
                config_dir.join(raw)
            };
            let resolved = candidate
                .canonicalize()
                .map_err(|error| format!("file {path:?} cannot be resolved: {error}"))?;
            let metadata = std::fs::metadata(&resolved)
                .map_err(|error| format!("file {path:?} cannot be inspected: {error}"))?;
            if !metadata.is_file() {
                return Err(format!("path {path:?} is not a regular file"));
            }
            Ok(())
        }
        PreflightCheck::EnvSet { name } => {
            let effective = match def.env.get(name) {
                Some(value) => !value.is_empty(),
                None => std::env::var_os(name).is_some_and(|value| !value.is_empty()),
            };
            if effective {
                Ok(())
            } else {
                Err(format!(
                    "environment variable {name} is not set or is empty"
                ))
            }
        }
        PreflightCheck::CommandAvailable { command } => {
            if resolve_program(command).is_some() {
                Ok(())
            } else {
                Err(format!(
                    "command {command:?} was not found on PATH or as an executable path"
                ))
            }
        }
        PreflightCheck::Platform { one_of } => {
            let current = Platform::current();
            if one_of.contains(&current) {
                Ok(())
            } else {
                let accepted = one_of
                    .iter()
                    .map(|platform| platform.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(format!(
                    "current platform {current} is not one of [{accepted}]"
                ))
            }
        }
        PreflightCheck::Hostname { one_of } => {
            let Some(hostname) = current_hostname() else {
                return Err("current hostname could not be determined".to_owned());
            };
            if one_of
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(&hostname))
            {
                Ok(())
            } else {
                Err(format!(
                    "current hostname {hostname:?} is not one of {one_of:?}"
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn resolves_override_and_reports_attempts() {
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert(
            ScriptRunnerKind::Python,
            InterpreterOverride {
                program: "definitely-not-a-real-interpreter-xyz".to_owned(),
                args: vec![],
            },
        );
        let error = resolve_interpreter(ScriptRunnerKind::Python, &overrides).unwrap_err();
        match error {
            ScriptPreflightError::InterpreterUnavailable { runner, tried } => {
                assert_eq!(runner, ScriptRunnerKind::Python);
                assert!(tried.contains("definitely-not-a-real-interpreter-xyz"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn available_runners_use_configured_overrides() {
        let mut config = RunnerConfig::default();
        config.interpreters.insert(
            ScriptRunnerKind::Python,
            InterpreterOverride {
                program: "definitely-not-a-real-interpreter-xyz".to_owned(),
                args: vec![],
            },
        );
        assert!(
            !config
                .available_runners()
                .contains(&ScriptRunnerKind::Python)
        );

        config.interpreters.insert(
            ScriptRunnerKind::Python,
            InterpreterOverride {
                program: std::env::current_exe()
                    .expect("current test executable")
                    .to_string_lossy()
                    .into_owned(),
                args: vec![],
            },
        );
        assert!(
            config
                .available_runners()
                .contains(&ScriptRunnerKind::Python)
        );
    }

    #[test]
    fn current_hostname_is_nonempty_when_available() {
        if let Some(hostname) = current_hostname() {
            assert!(!hostname.is_empty());
        }
    }
}
