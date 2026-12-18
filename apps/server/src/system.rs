//! System-step executor for app-authored actions: open URL, launch an
//! application/file, and switch the shared active profile.
//!
//! All three are server-side capabilities. Launches are direct (no shell
//! interpolation of the target or arguments); URLs are validated by the
//! protocol/action layer and passed as a single argument to the OS opener.

use std::{
    process::Stdio,
    sync::{Arc, OnceLock},
};

use async_trait::async_trait;
use streamdeck_engine::{StepFailure, SystemExecutor};
use streamdeck_protocol::{ProfileId, ServerEvent};
use tokio::process::Command;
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
        let mut command = Command::new("open");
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
}
