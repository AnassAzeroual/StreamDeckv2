//! Optional visible console viewer for app-authored sh/bash scripts on Windows.
//!
//! Inline shell scripts still execute through the hardened [`ScriptRunner`]
//! (captured output, timeout, tree-kill, cancellation). In addition, for managed
//! sh/bash scripts the server opens a Git Bash console window at run start. A
//! small viewer script waits for a transcript file that the executor writes when
//! the run finishes, prints it, and keeps the window open until Enter/close, so
//! the user can see what the script printed and its exit status.
//!
//! The viewer is deliberately independent from the run's process tree: closing
//! the window never affects the script, and a failed/timed-out script still gets
//! a transcript. Only Windows is supported (Git for Windows required); other
//! hosts run scripts headless as before.
//!
//! [`ScriptRunner`]: streamdeck_script::ScriptRunner

use std::path::{Path, PathBuf};

/// Viewer script written next to the transcript files.
const VIEWER_SCRIPT: &str = r#"#!/usr/bin/env bash
transcript="$1"
printf '\033]0;StreamDeck Bash Console\007'
echo "StreamDeck - bash console"
echo "Waiting for the script to finish..."
tries=0
while [ ! -f "$transcript" ] && [ "$tries" -lt 900 ]; do
  sleep 0.2
  tries=$((tries + 1))
done
echo
if [ -f "$transcript" ]; then
  cat "$transcript"
else
  echo "(No result appeared - the server may have stopped.)"
fi
echo
echo "Press Enter to close this window."
read -r _
"#;

/// A console viewer waiting for its transcript.
#[derive(Debug)]
pub struct ConsoleSession {
    transcript: PathBuf,
}

impl ConsoleSession {
    /// Publish the final transcript; the viewer poll loop then prints it and
    /// keeps the window open for reading.
    pub fn finish(&self, text: &str) {
        let temporary = self.transcript.with_extension("tmp");
        if let Err(error) = std::fs::write(&temporary, text) {
            tracing::warn!(%error, path = %self.transcript.display(), "could not write script console transcript");
            return;
        }
        if let Err(error) = std::fs::rename(&temporary, &self.transcript) {
            tracing::warn!(%error, path = %self.transcript.display(), "could not publish script console transcript");
        }
    }
}

/// Open a visible Git Bash console viewer for a script run.
///
/// Returns `None` on non-Windows hosts, when Git for Windows is unavailable, or
/// when the viewer could not be started (the script still runs normally).
#[must_use]
pub fn open_console(console_dir: &Path, run_id: &str, title: &str) -> Option<ConsoleSession> {
    let _ = (console_dir, run_id, title);
    #[cfg(not(windows))]
    {
        None
    }
    #[cfg(windows)]
    {
        open_console_windows(console_dir, run_id, title)
    }
}

#[cfg(windows)]
fn open_console_windows(console_dir: &Path, run_id: &str, title: &str) -> Option<ConsoleSession> {
    use std::process::Command;

    let bash = streamdeck_script::find_git_bash()?;
    if let Err(error) = std::fs::create_dir_all(console_dir) {
        tracing::warn!(%error, path = %console_dir.display(), "could not create script console directory");
        return None;
    }
    let viewer = console_dir.join("viewer.sh");
    if let Err(error) = std::fs::write(&viewer, VIEWER_SCRIPT) {
        tracing::warn!(%error, path = %viewer.display(), "could not write script console viewer");
        return None;
    }
    let safe_run: String = run_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let transcript = console_dir.join(format!("{safe_run}.txt"));
    if let Err(error) = std::fs::remove_file(&transcript)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(
            %error,
            path = %transcript.display(),
            "could not remove stale script console transcript"
        );
    }
    let _ = title; // Action name is included in the transcript header.

    // Git Bash needs forward-slash paths; Windows verbatim (`\\?\`) prefixes and
    // backslashes are not understood by its script loader.
    let viewer_arg = bash_friendly_path(&viewer);
    let transcript_arg = bash_friendly_path(&transcript);

    // `start` creates a real, visible console window (CREATE_NEW_CONSOLE) and
    // detaches it from the server's own (hidden) stdio. The first quoted
    // argument after `start` is the window title, so keep it empty and let the
    // viewer set its own title via OSC.
    let status = Command::new("cmd.exe")
        .arg("/C")
        .arg("start")
        .arg("")
        .arg(&bash)
        .arg("--login")
        .arg("-i")
        .arg(&viewer_arg)
        .arg(&transcript_arg)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match status {
        Ok(status) if status.success() => Some(ConsoleSession { transcript }),
        Ok(status) => {
            tracing::warn!(%status, "could not open script console viewer");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "could not spawn script console viewer");
            None
        }
    }
}

/// Path string Git Bash can open (forward slashes, no `\\?\` prefix).
#[cfg(windows)]
fn bash_friendly_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!("//{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        raw.into_owned()
    };
    stripped.replace('\\', "/")
}

/// Build the transcript shown in the script console.
#[must_use]
pub fn transcript(
    title: &str,
    script: &str,
    run: Option<&streamdeck_script::ScriptRun>,
    error: Option<&str>,
) -> String {
    use std::fmt::Write as _;

    let mut text = String::new();
    let _ = writeln!(text, "StreamDeck - {title}");
    let _ = writeln!(text, "Script: {script}");
    let _ = writeln!(text, "Language: bash / sh (Git Bash)");
    if let Some(run) = run {
        let outcome = match run.status {
            streamdeck_script::ScriptRunStatus::Exited => match run.exit_code {
                Some(0) => "success (exit code 0)".to_owned(),
                Some(code) => format!("failed (exit code {code})"),
                None => "failed (exit code unavailable)".to_owned(),
            },
            streamdeck_script::ScriptRunStatus::TimedOut => "failed (timed out)".to_owned(),
            streamdeck_script::ScriptRunStatus::Cancelled => "cancelled".to_owned(),
        };
        let _ = writeln!(text, "Result: {outcome}");
        let _ = writeln!(text, "Duration: {} ms", run.duration_ms);
        let _ = writeln!(text);
        let _ = writeln!(text, "---- output ----");
        let stdout = run.stdout_lossy();
        if stdout.trim().is_empty() {
            let _ = writeln!(text, "(no output)");
        } else {
            text.push_str(&stdout);
            if !stdout.ends_with('\n') {
                text.push('\n');
            }
            if run.stdout_truncated {
                let _ = writeln!(text, "[output truncated]");
            }
        }
        let stderr = run.stderr_lossy();
        if !stderr.trim().is_empty() {
            let _ = writeln!(text, "---- errors ----");
            text.push_str(&stderr);
            if !stderr.ends_with('\n') {
                text.push('\n');
            }
            if run.stderr_truncated {
                let _ = writeln!(text, "[errors truncated]");
            }
        }
    } else {
        let _ = writeln!(text, "Result: failed to start");
        let _ = writeln!(text);
        if let Some(error) = error {
            let _ = writeln!(text, "{error}");
        }
    }
    text
}
