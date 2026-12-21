//! Windows desktop client update check + installer.
//!
//! Android uses its own native Kotlin bridge (`StreamDeckNative`); this module
//! backs the Tauri commands for the Windows client. It uses the built-in
//! PowerShell for HTTPS + SHA-256 verification, downloads the latest public
//! release's portable client exe, then a detached helper waits for this process
//! to exit, replaces the installed exe and launches the new version.

use serde::{Deserialize, Serialize};
use specta::Type;

const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest";

#[derive(Clone, Debug, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ClientUpdateDto {
    pub phase: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_name: Option<String>,
    pub release_url: Option<String>,
    pub asset_name: Option<String>,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
    pub message: Option<String>,
}

impl ClientUpdateDto {
    fn new(phase: &str, current: &str) -> Self {
        Self {
            phase: phase.to_owned(),
            current_version: current.to_owned(),
            latest_version: None,
            release_name: None,
            release_url: None,
            asset_name: None,
            bytes_downloaded: 0,
            total_bytes: 0,
            error: None,
            message: None,
        }
    }
}

struct LatestClient {
    version: String,
    release_name: Option<String>,
    release_url: String,
    asset_name: String,
    asset_url: String,
    newer: bool,
}

/// Return the current desktop update state for the Angular UI.
#[must_use]
pub fn check_for_update() -> ClientUpdateDto {
    let current = env!("CARGO_PKG_VERSION");
    match fetch_latest_client() {
        Ok(latest) => {
            let mut dto = ClientUpdateDto::new(
                if latest.newer {
                    "available"
                } else {
                    "up_to_date"
                },
                current,
            );
            dto.latest_version = Some(latest.version);
            dto.release_name = latest.release_name;
            dto.release_url = Some(latest.release_url);
            dto.asset_name = Some(latest.asset_name);
            dto
        }
        Err(error) => {
            let mut dto = ClientUpdateDto::new("error", current);
            dto.error = Some(format!("Update check failed: {error}"));
            dto
        }
    }
}

/// Start the detached download/replace/relaunch helper. The current process
/// exits shortly afterwards so the helper can replace its executable.
pub fn install_update() -> Result<(), String> {
    let latest = fetch_latest_client()?;
    if !latest.newer {
        return Err("StreamDeck is already up to date.".to_owned());
    }
    let current_exe = std::env::current_exe()
        .map_err(|error| format!("Could not locate the installed app: {error}"))?;
    let pid = std::process::id();
    let sums_url = format!(
        "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v{}/SHA256SUMS.txt",
        latest.version
    );
    let script = INSTALL_SCRIPT
        .replace("__SUMS_URL__", &ps_quote(&sums_url))
        .replace("__ASSET_NAME__", &ps_quote(&latest.asset_name))
        .replace("__ASSET_URL__", &ps_quote(&latest.asset_url))
        .replace("__DEST__", &ps_quote(&current_exe.display().to_string()))
        .replace("__PID__", &pid.to_string());
    spawn_powershell(&script)?;
    // Give the webview a moment to receive the successful command response,
    // then release the executable lock so the helper can replace it.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(900));
        std::process::exit(0);
    });
    Ok(())
}

fn fetch_latest_client() -> Result<LatestClient, String> {
    let script = CHECK_SCRIPT.replace("__URL__", LATEST_RELEASE_URL);
    let output = run_powershell(&script)?;
    let value: serde_json::Value = serde_json::from_str(output.trim())
        .map_err(|error| format!("Invalid update response: {error}"))?;
    let tag = value
        .get("tag")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "Update response has no release tag".to_owned())?;
    let version = normalize_version(tag);
    if parse_version(&version).is_none() {
        return Err("Release tag is not a valid version".to_owned());
    }
    let release_url = value
        .get("html")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let release_name = value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let asset_name = format!("StreamDeck-{version}-windows-x64-client.exe");
    let assets = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Update response has no assets".to_owned())?;
    let asset_url = assets
        .iter()
        .find(|asset| asset.get("name").and_then(serde_json::Value::as_str) == Some(&asset_name))
        .and_then(|asset| asset.get("url"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("Release is missing asset {asset_name}"))?
        .to_owned();
    if !allowed_asset_url(&asset_url) {
        return Err("Release asset has an unexpected download URL".to_owned());
    }
    Ok(LatestClient {
        newer: is_newer(&version, env!("CARGO_PKG_VERSION")),
        version,
        release_name,
        release_url,
        asset_name,
        asset_url,
    })
}

fn allowed_asset_url(url: &str) -> bool {
    url.starts_with("https://github.com/AnassAzeroual/StreamDeckv2/releases/download/")
}

fn normalize_version(tag: &str) -> String {
    tag.trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_owned()
}

fn parse_version(value: &str) -> Option<Vec<i64>> {
    let normalized = normalize_version(value);
    let core = normalized.split(['-', '+']).next().unwrap_or(&normalized);
    let parts: Option<Vec<i64>> = core.split('.').map(|part| part.parse().ok()).collect();
    parts.filter(|numbers| !numbers.is_empty())
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let Some(newer) = parse_version(candidate) else {
        return false;
    };
    let Some(current) = parse_version(current) else {
        return false;
    };
    for index in 0..newer.len().max(current.len()) {
        let left = newer.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(windows)]
fn run_powershell(script: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;

    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| format!("Could not run PowerShell: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "PowerShell failed: {}",
            stderr.lines().next().unwrap_or("unknown error")
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(windows)]
fn spawn_powershell(script: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    std::process::Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(0x0800_0000)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not start the update helper: {error}"))
}

#[cfg(not(windows))]
fn run_powershell(_script: &str) -> Result<String, String> {
    Err("Automatic client updates are supported on Windows only".to_owned())
}

#[cfg(not(windows))]
fn spawn_powershell(_script: &str) -> Result<(), String> {
    Err("Automatic client updates are supported on Windows only".to_owned())
}

const CHECK_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop';
$ProgressPreference = 'SilentlyContinue';
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; } catch { };
$headers = @{ 'User-Agent' = 'StreamDeck-Windows-Client'; 'Accept' = 'application/vnd.github+json' };
$r = Invoke-RestMethod -Uri '__URL__' -Headers $headers;
$assets = @($r.assets | ForEach-Object { @{ name = $_.name; url = $_.browser_download_url } });
@{ tag = $r.tag_name; html = $r.html_url; name = $r.name; assets = $assets } | ConvertTo-Json -Depth 5 -Compress
"#;

const INSTALL_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop';
$ProgressPreference = 'SilentlyContinue';
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
$errorLog = Join-Path $env:TEMP 'StreamDeck-Client-Update-error.log';
try {
  $headers = @{ 'User-Agent' = 'StreamDeck-Windows-Client' };
  $dir = Join-Path $env:TEMP ('StreamDeck-Client-Update-' + [guid]::NewGuid().ToString('N'));
  New-Item -ItemType Directory -Path $dir -Force | Out-Null;
  $sumsPath = Join-Path $dir 'SHA256SUMS.txt';
  Invoke-WebRequest -Uri __SUMS_URL__ -Headers $headers -OutFile $sumsPath;
  $sums = Get-Content -LiteralPath $sumsPath;
  $target = Join-Path $dir __ASSET_NAME__;
  Invoke-WebRequest -Uri __ASSET_URL__ -Headers $headers -OutFile $target;
  $line = $sums | Where-Object { $_ -match ('  ' + [regex]::Escape(__ASSET_NAME__) + '$') } | Select-Object -First 1;
  if (-not $line) { throw 'SHA256SUMS.txt has no entry for the client asset' };
  $expected = (($line -split '\s+')[0]).ToLowerInvariant();
  $actual = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant();
  if ($actual -ne $expected) { throw 'SHA-256 mismatch for the downloaded client' };
  Wait-Process -Id __PID__ -Timeout 60 -ErrorAction SilentlyContinue;
  Copy-Item -LiteralPath $target -Destination __DEST__ -Force;
  Start-Process -FilePath __DEST__ -WorkingDirectory (Split-Path -Parent __DEST__);
} catch {
  Set-Content -LiteralPath $errorLog -Value $_.Exception.Message;
  exit 1;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_patches() {
        assert!(is_newer("0.4.2", "0.4.1"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.4.1", "0.4.1"));
        assert!(!is_newer("0.3.0", "0.4.1"));
        assert!(is_newer("0.4.1", "0.4"));
        assert!(!is_newer("nope", "0.4.1"));
    }

    #[test]
    fn only_project_release_urls_are_allowed() {
        assert!(allowed_asset_url(
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.2/StreamDeck-0.4.2-windows-x64-client.exe"
        ));
        assert!(!allowed_asset_url("https://example.com/evil.exe"));
        assert!(!allowed_asset_url(
            "https://github.com/other/repo/releases/download/v0.4.2/evil.exe"
        ));
    }
}
