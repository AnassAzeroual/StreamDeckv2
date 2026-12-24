//! System-step executor for app-authored actions: open URL, launch an
//! application/file, and switch the shared active profile.
//!
//! All three are server-side capabilities. Launches are direct (no shell
//! interpolation of the target or arguments); URLs are validated by the
//! protocol/action layer and passed as a single argument to the OS opener.

#[cfg(target_os = "macos")]
use std::time::Duration;
use std::{
    process::Stdio,
    sync::{Arc, OnceLock},
};

use async_trait::async_trait;
use streamdeck_engine::{StepFailure, SystemExecutor};
use streamdeck_protocol::{ProfileId, ServerEvent};
use tokio::process::Command;
#[cfg(target_os = "macos")]
use tokio::{io::AsyncReadExt as _, time::timeout};
use tokio_util::sync::CancellationToken;

use crate::profiles::SharedProfiles;

/// Executes `open_url`, `launch`, and `switch_profile` steps.
pub struct SystemStepExecutor {
    profiles: Arc<SharedProfiles>,
    engine: Arc<OnceLock<streamdeck_engine::EngineHandle>>,
}

impl std::fmt::Debug for SystemStepExecutor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemStepExecutor").finish_non_exhaustive()
    }
}

impl SystemStepExecutor {
    /// Create an executor backed by the shared profile store and a late-bound
    /// engine handle (needed to broadcast shared-profile changes).
    #[must_use]
    pub fn new(
        profiles: Arc<SharedProfiles>,
        engine: Arc<OnceLock<streamdeck_engine::EngineHandle>>,
    ) -> Self {
        Self { profiles, engine }
    }
}

#[async_trait]
impl SystemExecutor for SystemStepExecutor {
    async fn open_url(&self, url: &str, cancel: &CancellationToken) -> Result<(), StepFailure> {
        if cancel.is_cancelled() {
            return Err(StepFailure::new("run cancelled"));
        }
        let mut command = url_command(url);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        spawn_and_reap(command, "open the website").map_err(StepFailure::new)
    }

    async fn launch(
        &self,
        target: &str,
        args: &[String],
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        if cancel.is_cancelled() {
            return Err(StepFailure::new("run cancelled"));
        }
        #[cfg(target_os = "macos")]
        {
            if let Some((program, system_args)) = macos_system_invocation(target, args) {
                return launch_macos_system_command(program, &system_args, cancel).await;
            }
            if let Some((program, launch_args)) = macos_launch_command(target, args) {
                let mut command = Command::new(program);
                command
                    .args(&launch_args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                return spawn_and_reap(command, "launch the application").map_err(StepFailure::new);
            }
        }
        let mut command = Command::new(target);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        spawn_and_reap(command, "launch the application").map_err(StepFailure::new)
    }

    async fn switch_profile(
        &self,
        profile_id: &ProfileId,
        cancel: &CancellationToken,
    ) -> Result<(), StepFailure> {
        if cancel.is_cancelled() {
            return Err(StepFailure::new("run cancelled"));
        }
        match self.profiles.activate(*profile_id) {
            Ok(change) => {
                if change.changed
                    && let Some(engine) = self.engine.get()
                {
                    engine.publish_event(ServerEvent::ProfilesChanged {
                        state: change.state,
                    });
                }
                Ok(())
            }
            Err(_) => Err(StepFailure::new(
                "the target profile could not be activated",
            )),
        }
    }
}

/// Build the OS opener command for a URL.
fn url_command(url: &str) -> Command {
    #[cfg(target_os = "windows")]
    {
        // `start` is a cmd builtin; the empty title argument protects URLs that
        // contain `&`. The URL is already validated (http/https, no quotes or
        // whitespace) by the action layer.
        let mut command = Command::new("cmd");
        command.args(["/C", "start", "", url]);
        command
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("/usr/bin/open");
        command.arg(url);
        command
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(url);
        command
    }
}

/// Resolve macOS launch targets that need `/usr/bin/open`: bare `open` (PATH
/// may be minimal in Finder-launched apps) and `.app` bundles (directories
/// cannot be executed directly). Other targets keep direct argv launching.
#[cfg(target_os = "macos")]
fn macos_launch_command(target: &str, args: &[String]) -> Option<(&'static str, Vec<String>)> {
    let trimmed = target.trim();
    let path = std::path::Path::new(trimmed);
    if trimmed == "open" || path == std::path::Path::new("/usr/bin/open") {
        return Some(("/usr/bin/open", args.to_vec()));
    }
    let bundle = std::path::Path::new(trimmed.trim_end_matches('/'));
    let is_app_bundle = bundle
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
    if !is_app_bundle {
        return None;
    }
    let mut launch_args = vec!["-a".to_owned(), bundle.to_string_lossy().into_owned()];
    if !args.is_empty() {
        launch_args.push("--args".to_owned());
        launch_args.extend(args.iter().cloned());
    }
    Some(("/usr/bin/open", launch_args))
}

/// Spawn a detached helper and reap it in the background. A successful spawn
/// is success for the step; the launched app/browser keeps running.
fn spawn_and_reap(mut command: Command, what: &str) -> Result<(), String> {
    match command.spawn() {
        Ok(mut child) => {
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            Ok(())
        }
        Err(error) => {
            tracing::warn!(%error, action = what, "system step could not spawn");
            Err(format!("could not {what}"))
        }
    }
}

/// How long a macOS system command may take before the step fails. The first
/// Automation/Accessibility prompt can wait for a person, so this is much
/// longer than the time needed for an already-authorized command.
#[cfg(target_os = "macos")]
const MACOS_SYSTEM_COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
/// Maximum stderr bytes captured for diagnostics from a macOS system command.
#[cfg(target_os = "macos")]
const MAX_DIAGNOSTIC_BYTES: u64 = 4_096;

/// Resolve the short-lived macOS system commands (bare or absolute) to their
/// system binary so saved profiles that still carry `osascript`/`pmset` keep
/// working and PATH lookup is not required.
#[cfg(target_os = "macos")]
fn macos_system_program(target: &str) -> Option<&'static str> {
    let trimmed = target.trim();
    let path = std::path::Path::new(trimmed);
    let file_name = path.file_name()?.to_str()?;
    let in_usr_bin = path.parent() == Some(std::path::Path::new("/usr/bin"));
    match file_name {
        "osascript" if trimmed == "osascript" || in_usr_bin => Some("/usr/bin/osascript"),
        "pmset" if trimmed == "pmset" || in_usr_bin => Some("/usr/bin/pmset"),
        _ => None,
    }
}

/// Resolve macOS system invocations. Saved profiles may still target bare
/// `osascript`/`pmset`; map `pmset sleepnow` to the same System Events sleep
/// used by new actions (so it works as the desktop user instead of requiring
/// root).
#[cfg(target_os = "macos")]
fn macos_system_invocation(target: &str, args: &[String]) -> Option<(&'static str, Vec<String>)> {
    let program = macos_system_program(target)?;
    if program == "/usr/bin/pmset" && args == ["sleepnow"] {
        return Some((
            "/usr/bin/osascript",
            vec![
                "-e".to_owned(),
                "tell application \"System Events\" to sleep".to_owned(),
            ],
        ));
    }
    Some((program, args.to_vec()))
}

/// Map an `osascript`/System Events failure to an actionable, bounded message
/// for the deck feedback. Raw stderr stays in the server log.
#[cfg(target_os = "macos")]
fn macos_system_failure_message(stderr: &str) -> String {
    if stderr.contains("-1743")
        || stderr.contains("Not authorized to send Apple events")
        || stderr.contains("pas autorisé à envoyer des événements Apple")
    {
        "macOS Automation permission is required: allow StreamDeck Server to control System Events in System Settings > Privacy & Security > Automation, then retry".to_owned()
    } else if stderr.contains("-1719")
        || stderr.contains("(1002)")
        || stderr.contains("assistive access")
        || stderr.contains("not allowed to send keystrokes")
        || stderr.contains("pas autorisé à envoyer de saisies")
    {
        "macOS Accessibility permission is required (called Device Control and Data Access on macOS 27+): allow StreamDeck Server in System Settings > Privacy & Security, then retry".to_owned()
    } else {
        "the macOS system action failed; check the server log for details".to_owned()
    }
}

/// Run a macOS system command to completion and report its actual result.
/// A first-run TCC prompt may wait for a person; if that takes too long, fail
/// instead of reporting success for a command whose result is still unknown.
#[cfg(target_os = "macos")]
async fn launch_macos_system_command(
    program: &str,
    args: &[String],
    cancel: &CancellationToken,
) -> Result<(), StepFailure> {
    launch_macos_system_command_with_timeout(program, args, cancel, MACOS_SYSTEM_COMMAND_TIMEOUT)
        .await
}

#[cfg(target_os = "macos")]
async fn launch_macos_system_command_with_timeout(
    program: &str,
    args: &[String],
    cancel: &CancellationToken,
    wait_limit: Duration,
) -> Result<(), StepFailure> {
    if cancel.is_cancelled() {
        return Err(StepFailure::new("run cancelled"));
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            tracing::warn!(%error, program, "macOS system command could not spawn");
            return Err(StepFailure::new("could not launch the macOS system action"));
        }
    };
    let status = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            let _ = child.kill().await;
            return Err(StepFailure::new("run cancelled"));
        }
        result = timeout(wait_limit, child.wait()) => match result {
            Ok(Ok(status)) => status,
            Ok(Err(error)) => {
                tracing::warn!(%error, program, "macOS system command wait failed");
                return Err(StepFailure::new("the macOS system action failed"));
            }
            Err(_) => {
                let _ = child.kill().await;
                return Err(StepFailure::new(
                    "the macOS system action did not finish in time; if a permission prompt is open, respond to it and retry",
                ));
            }
        }
    };
    let stderr = read_child_stderr(&mut child).await;
    if status.success() {
        Ok(())
    } else {
        tracing::warn!(
            %status,
            program,
            stderr = %stderr.trim(),
            "macOS system command failed"
        );
        Err(StepFailure::new(macos_system_failure_message(&stderr)))
    }
}

#[cfg(target_os = "macos")]
async fn read_child_stderr(child: &mut tokio::process::Child) -> String {
    let Some(stderr) = child.stderr.take() else {
        return String::new();
    };
    let mut bytes = Vec::new();
    let _ = timeout(
        Duration::from_millis(200),
        stderr.take(MAX_DIAGNOSTIC_BYTES).read_to_end(&mut bytes),
    )
    .await;
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A URL opener used by tests without spawning a browser is not exposed; the
/// engine tests inject a fake [`SystemExecutor`].
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_commands_hold_the_url_as_one_argument() {
        let command = url_command("https://example.com/a?b=1&c=2");
        let args: Vec<String> = command
            .as_std()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.iter()
                .any(|arg| arg == "https://example.com/a?b=1&c=2")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_url_and_launch_commands_use_absolute_open() {
        let url = url_command("https://example.com/a?b=1&c=2");
        assert_eq!(
            url.as_std().get_program().to_string_lossy(),
            "/usr/bin/open"
        );
        assert_eq!(
            url.as_std()
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["https://example.com/a?b=1&c=2"]
        );

        let args = ["--profile".to_owned(), "gaming".to_owned()];
        assert_eq!(
            macos_launch_command("open", &args),
            Some((
                "/usr/bin/open",
                vec!["--profile".to_owned(), "gaming".to_owned()]
            ))
        );
        assert_eq!(
            macos_launch_command("/usr/bin/open", &[]),
            Some(("/usr/bin/open", Vec::new()))
        );
        assert_eq!(
            macos_launch_command("/Applications/Safari.app", &[]),
            Some((
                "/usr/bin/open",
                vec!["-a".to_owned(), "/Applications/Safari.app".to_owned()]
            ))
        );
        assert_eq!(
            macos_launch_command("/System/Applications/Calculator.app/", &args),
            Some((
                "/usr/bin/open",
                vec![
                    "-a".to_owned(),
                    "/System/Applications/Calculator.app".to_owned(),
                    "--args".to_owned(),
                    "--profile".to_owned(),
                    "gaming".to_owned(),
                ]
            ))
        );
        assert_eq!(macos_launch_command("/usr/bin/osascript", &[]), None);
        assert_eq!(macos_launch_command("Safari", &[]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_system_program_resolves_only_system_commands() {
        assert_eq!(
            macos_system_program("osascript"),
            Some("/usr/bin/osascript")
        );
        assert_eq!(
            macos_system_program("/usr/bin/osascript"),
            Some("/usr/bin/osascript")
        );
        assert_eq!(macos_system_program("pmset"), Some("/usr/bin/pmset"));
        assert_eq!(
            macos_system_program("/usr/bin/pmset"),
            Some("/usr/bin/pmset")
        );
        assert_eq!(macos_system_program("/tmp/osascript"), None);
        assert_eq!(macos_system_program("open"), None);

        assert_eq!(
            macos_system_invocation("pmset", &["sleepnow".to_owned()]),
            Some((
                "/usr/bin/osascript",
                vec![
                    "-e".to_owned(),
                    "tell application \"System Events\" to sleep".to_owned(),
                ],
            ))
        );
        assert_eq!(
            macos_system_invocation("/usr/bin/pmset", &["sleepnow".to_owned()]),
            Some((
                "/usr/bin/osascript",
                vec![
                    "-e".to_owned(),
                    "tell application \"System Events\" to sleep".to_owned(),
                ],
            ))
        );
        assert_eq!(
            macos_system_invocation("osascript", &["-e".to_owned(), "return 0".to_owned()]),
            Some((
                "/usr/bin/osascript",
                vec!["-e".to_owned(), "return 0".to_owned()],
            ))
        );
        assert_eq!(macos_system_invocation("/tmp/osascript", &[]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_system_failure_message_names_missing_permission() {
        let automation = macos_system_failure_message(
            "execution error: Not authorized to send Apple events to System Events. (-1743)",
        );
        assert!(automation.contains("Automation permission"));
        let accessibility = macos_system_failure_message(
            "execution error: System Events got an error: osascript is not allowed assistive access. (-1719)",
        );
        assert!(accessibility.contains("Accessibility permission"));
        let localized_accessibility = macos_system_failure_message(
            "Erreur dans System Events : osascript n’est pas autorisé à envoyer de saisies. (1002)",
        );
        assert!(localized_accessibility.contains("Accessibility permission"));
        let localized_automation = macos_system_failure_message(
            "Erreur : osascript n’est pas autorisé à envoyer des événements Apple.",
        );
        assert!(localized_automation.contains("Automation permission"));
        let generic = macos_system_failure_message("execution error: boom (-2700)");
        assert!(generic.contains("server log"));
        assert!(!generic.contains("grant Accessibility"));
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn macos_system_command_reports_success_and_early_failure() {
        let cancel = CancellationToken::new();
        let ok_args = ["-e".to_owned(), "return 0".to_owned()];
        let ok = launch_macos_system_command("/usr/bin/osascript", &ok_args, &cancel).await;
        assert!(ok.is_ok(), "plain osascript should succeed");

        // A plain AppleScript runtime error exits non-zero without touching
        // System Events or triggering a permission prompt.
        let fail_args = [
            "-e".to_owned(),
            "error \"streamdeck test failure\"".to_owned(),
        ];
        let failure = launch_macos_system_command("/usr/bin/osascript", &fail_args, &cancel).await;
        assert!(failure.is_err(), "non-zero osascript must fail the step");
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn macos_system_command_timeout_is_a_failure_not_a_false_success() {
        let cancel = CancellationToken::new();
        let args = ["-c".to_owned(), "sleep 2".to_owned()];
        let result = launch_macos_system_command_with_timeout(
            "/bin/sh",
            &args,
            &cancel,
            Duration::from_millis(50),
        )
        .await;
        let message = result
            .err()
            .map(|failure| failure.message().to_owned())
            .unwrap_or_default();
        assert!(message.contains("did not finish in time"));
        assert!(message.contains("permission prompt"));
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn macos_system_command_honours_cancellation() {
        let cancel = CancellationToken::new();
        let cancellation = cancel.clone();
        let task = tokio::spawn(async move {
            let args = ["-c".to_owned(), "sleep 2".to_owned()];
            launch_macos_system_command("/bin/sh", &args, &cancellation).await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
        let message = task
            .await
            .ok()
            .and_then(std::result::Result::err)
            .map(|failure| failure.message().to_owned())
            .unwrap_or_default();
        assert_eq!(message, "run cancelled");
    }
}
