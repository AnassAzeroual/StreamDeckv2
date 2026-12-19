//! Installed-application discovery for the editor's app picker.
//!
//! The list is a best-effort snapshot of GUI applications visible on the PC:
//! Start-menu shortcuts (resolved to their executable) plus packaged/UWP apps on
//! Windows, `.desktop` launchers on Linux, and `.app` bundles on macOS. It is
//! cached for the server process lifetime; restart the server to refresh after
//! installing apps. Failures are non-fatal: an empty list is returned and the
//! editor still allows typing a path manually.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use streamdeck_protocol::InstalledApplication;

type AppCache = Mutex<Option<(Instant, Vec<InstalledApplication>)>>;

/// Maximum entries sent to clients.
const MAX_APPLICATIONS: usize = 400;
const MAX_NAME_CHARS: usize = 80;
const MAX_PATH_CHARS: usize = 512;
const MAX_ARGS: usize = 16;
const MAX_ARG_CHARS: usize = 512;

/// How long an application-list snapshot is reused before re-enumerating.
const CACHE_TTL: Duration = Duration::from_secs(60);

fn cache() -> &'static AppCache {
    static CACHE: OnceLock<AppCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Clone a still-fresh cached snapshot without holding the lock during
/// enumeration. Never blocks on OS work.
fn cached_applications() -> Option<Vec<InstalledApplication>> {
    let guard = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (at, apps) = guard.as_ref()?;
    (at.elapsed() < CACHE_TTL).then(|| apps.clone())
}

fn store_applications(apps: &[InstalledApplication]) {
    *cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((Instant::now(), apps.to_vec()));
}

/// Enumerate and sanitize the OS application list (blocking; call from a
/// blocking context or [`installed_applications_async`]).
fn enumerate_clean_applications() -> Vec<InstalledApplication> {
    #[cfg(windows)]
    let apps = windows_applications();
    #[cfg(target_os = "macos")]
    let apps = macos_applications();
    #[cfg(all(unix, not(target_os = "macos")))]
    let apps = linux_applications();
    #[cfg(not(any(windows, unix)))]
    let apps: Vec<InstalledApplication> = Vec::new();
    clean(apps)
}

/// Installed applications for the PC, cached briefly so repeated Hello/connect
/// traffic does not re-run OS enumeration. Reconnecting after the TTL (or
/// restarting the server) refreshes the list.
///
/// This is the synchronous variant for non-async callers (tests/tools). The
/// server's async session path uses [`installed_applications_async`] so a slow
/// PowerShell/OS enumeration never stalls a Tokio worker thread.
#[must_use]
pub fn installed_applications() -> Vec<InstalledApplication> {
    if let Some(apps) = cached_applications() {
        return apps;
    }
    let apps = enumerate_clean_applications();
    store_applications(&apps);
    apps
}

/// Async, single-flight application list. The OS enumeration runs on Tokio's
/// blocking pool; concurrent first callers wait on one refresh instead of each
/// starting their own process, and the cache mutex is never held while the OS
/// command runs.
pub async fn installed_applications_async() -> Vec<InstalledApplication> {
    if let Some(apps) = cached_applications() {
        return apps;
    }
    static REFRESH: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    let _refresh = REFRESH
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;
    // Another session may have refreshed while we waited for the lock.
    if let Some(apps) = cached_applications() {
        return apps;
    }
    match tokio::task::spawn_blocking(enumerate_clean_applications).await {
        Ok(apps) => {
            store_applications(&apps);
            apps
        }
        Err(error) => {
            tracing::warn!(%error, "installed-application enumeration task failed");
            Vec::new()
        }
    }
}

fn clean(apps: Vec<InstalledApplication>) -> Vec<InstalledApplication> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for app in apps {
        let name = sanitize(&app.name, MAX_NAME_CHARS);
        let path = sanitize(&app.path, MAX_PATH_CHARS);
        if name.is_empty() || path.is_empty() || path.chars().any(char::is_control) {
            continue;
        }
        let args: Vec<String> = app
            .args
            .iter()
            .take(MAX_ARGS)
            .map(|arg| sanitize(arg, MAX_ARG_CHARS))
            .collect();
        if args.iter().any(|arg| arg.contains('\0')) {
            continue;
        }
        let key = format!("{}\u{1f}{}", name.to_lowercase(), path.to_lowercase());
        if seen.insert(key) {
            out.push(InstalledApplication { name, path, args });
        }
        if out.len() >= MAX_APPLICATIONS {
            break;
        }
    }
    out.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    out
}

fn sanitize(value: &str, max_chars: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_owned()
}

// ---------------------------------------------------------------------------
// Windows: Start-menu shortcuts + packaged (UWP) apps via PowerShell.
// ---------------------------------------------------------------------------

#[cfg(windows)]
const WINDOWS_SCRIPT: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'SilentlyContinue'
$seen = @{}
$seenNames = @{}
$items = New-Object System.Collections.Generic.List[object]
$shell = New-Object -ComObject WScript.Shell
$skipTargets = @('msiexec.exe','rundll32.exe','uninstall.exe','unins000.exe','cmd.exe','powershell.exe','pwsh.exe')
$skipName = '^(uninstall|remove |repair |modify |help|readme|release notes|documentation|website|license|manual)'
foreach ($root in @("$env:ProgramData\Microsoft\Windows\Start Menu\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs")) {
  if (Test-Path -LiteralPath $root) {
    Get-ChildItem -LiteralPath $root -Recurse -Filter *.lnk -ErrorAction SilentlyContinue | ForEach-Object {
      try {
        $sc = $shell.CreateShortcut($_.FullName)
        $target = [string]$sc.TargetPath
        if (-not $target) { return }
        $leaf = [IO.Path]::GetFileName($target).ToLowerInvariant()
        $ext = [IO.Path]::GetExtension($target).ToLowerInvariant()
        if (($ext -ne '.exe') -and ($ext -ne '.com')) { return }
        if ($skipTargets -contains $leaf) { return }
        $name = [IO.Path]::GetFileNameWithoutExtension($_.Name)
        if ($name -match $skipName) { return }
        $key = ($target + '|' + $name).ToLowerInvariant()
        $nkey = $name.ToLowerInvariant()
        if ((-not $seen.ContainsKey($key)) -and (-not $seenNames.ContainsKey($nkey))) {
          $seen[$key] = $true
          $seenNames[$nkey] = $true
          $items.Add([pscustomobject]@{ name=$name; path=$target; args='' })
        }
      } catch {}
    }
  }
}
Get-StartApps -ErrorAction SilentlyContinue | ForEach-Object {
  $appId = [string]$_.AppID
  $name = [string]$_.Name
  if (-not $appId -or -not $name) { return }
  if ($appId -match '[{}\\]') { return }
  $nkey = $name.ToLowerInvariant()
  if ($seenNames.ContainsKey($nkey)) { return }
  $seenNames[$nkey] = $true
  $items.Add([pscustomobject]@{ name=$name; path='explorer.exe'; args=('shell:AppsFolder\' + $appId) })
}
$items | Sort-Object name | ForEach-Object { "$($_.name)`t$($_.path)`t$($_.args)" }
"#;

#[cfg(windows)]
fn windows_applications() -> Vec<InstalledApplication> {
    use std::process::Command;

    for program in ["powershell.exe", "pwsh.exe"] {
        let output = match Command::new(program)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                WINDOWS_SCRIPT,
            ])
            .output()
        {
            Ok(output) if output.status.success() => output,
            _ => continue,
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let apps = parse_tab_lines(&text);
        if !apps.is_empty() {
            return apps;
        }
    }
    Vec::new()
}

#[cfg(windows)]
fn parse_tab_lines(text: &str) -> Vec<InstalledApplication> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let Some(name) = parts.next() else { continue };
        let Some(path) = parts.next() else { continue };
        let args = parts
            .next()
            .map(|value| {
                value
                    .split('\t')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let name = name.trim();
        let path = path.trim();
        if name.is_empty() || path.is_empty() {
            continue;
        }
        out.push(InstalledApplication {
            name: name.to_owned(),
            path: path.to_owned(),
            args,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Linux: .desktop launchers.
// ---------------------------------------------------------------------------

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_applications() -> Vec<InstalledApplication> {
    let mut dirs = vec![
        std::path::PathBuf::from("/usr/share/applications"),
        std::path::PathBuf::from("/usr/local/share/applications"),
    ];
    if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(std::path::PathBuf::from(data).join("applications"));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(std::path::PathBuf::from(home).join(".local/share/applications"));
    }
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_desktop_entry(&text) {
                apps.push(app);
            }
        }
    }
    apps
}

#[cfg(all(unix, not(target_os = "macos")))]
fn parse_desktop_entry(text: &str) -> Option<InstalledApplication> {
    let mut name = None;
    let mut exec = None;
    let mut hidden = false;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| value.trim().to_owned());
        } else if let Some(value) = line.strip_prefix("Exec=") {
            exec = Some(value.trim().to_owned());
        } else if line.trim() == "NoDisplay=true" || line.trim() == "Hidden=true" {
            hidden = true;
        }
    }
    if hidden {
        return None;
    }
    let name = name?;
    let exec = exec?;
    let mut parts = split_command(&exec);
    let target = parts.first()?.clone();
    // Strip desktop-entry field codes (%f, %U, ...) from arguments.
    parts.remove(0);
    let args: Vec<String> = parts
        .into_iter()
        .filter(|arg| !(arg.starts_with('%') && arg.len() == 2))
        .collect();
    Some(InstalledApplication {
        name,
        path: target,
        args,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn split_command(command: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in command.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '"') | (None, '\'') => quote = Some(ch),
            (None, c) if c.is_whitespace() => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            (None, c) => current.push(c),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

// ---------------------------------------------------------------------------
// macOS: .app bundles opened via `/usr/bin/open -a`.
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
fn macos_applications() -> Vec<InstalledApplication> {
    let mut dirs = vec![
        std::path::PathBuf::from("/Applications"),
        std::path::PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(std::path::PathBuf::from(home).join("Applications"));
    }
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("app") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            apps.push(InstalledApplication {
                name: name.to_owned(),
                path: "/usr/bin/open".to_owned(),
                args: vec!["-a".to_owned(), path.to_string_lossy().into_owned()],
            });
        }
    }
    apps
}

/// Add a single known application path (used to seed tests without touching
/// the OS enumeration).
#[cfg(test)]
fn entry(name: &str, path: &str, args: &[&str]) -> InstalledApplication {
    InstalledApplication {
        name: name.to_owned(),
        path: path.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn clean_sorts_dedupes_and_caps() {
        let apps = clean(vec![
            entry("Zed", "C:\\Zed\\zed.exe", &[]),
            entry("alpha", "C:\\Alpha\\alpha.exe", &[]),
            entry("alpha", "C:\\Alpha\\alpha.exe", &[]),
            entry("", "C:\\Empty\\empty.exe", &[]),
        ]);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "alpha");
        assert_eq!(apps[1].name, "Zed");
    }

    #[cfg(windows)]
    #[test]
    fn parses_tab_separated_apps() {
        let apps = parse_tab_lines(
            "Notepad\tC:\\Windows\\notepad.exe\t\nCalculator\texplorer.exe\tshell:AppsFolder\\calc!App\n",
        );
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].path, "C:\\Windows\\notepad.exe");
        assert_eq!(apps[1].args, vec!["shell:AppsFolder\\calc!App"]);
    }
}
