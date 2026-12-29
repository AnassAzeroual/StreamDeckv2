//! Windows and macOS desktop client update check + installer.
//!
//! Android uses its own native Kotlin bridge (`StreamDeckNative`); this module
//! backs the Tauri commands for desktop clients. Windows uses the portable
//! exe + PowerShell installer; macOS uses the universal DMG through native
//! `curl`/`hdiutil`/`ditto` helpers in the shared `streamdeck-update` crate.

use serde::{Deserialize, Serialize};
use specta::Type;
#[cfg(target_os = "windows")]
use streamdeck_update::PowerShellError;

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
pub fn install_update(version_hint: Option<&str>) -> Result<(), String> {
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    return Err(
        "Automatic desktop client updates are supported on Windows and macOS only".to_owned(),
    );
    let current = env!("CARGO_PKG_VERSION");
    let latest = match version_hint.map(str::trim).filter(|hint| !hint.is_empty()) {
        Some(hint) => {
            let version = streamdeck_update::normalize_version(hint);
            if !streamdeck_update::is_valid_version(&version) {
                return Err("The server sent an invalid client version.".to_owned());
            }
            if !streamdeck_update::is_newer(&version, current) {
                return Err("StreamDeck is already up to date.".to_owned());
            }
            latest_client_from_version(version)?
        }
        None => fetch_latest_client()?,
    };
    if !latest.newer {
        return Err("StreamDeck is already up to date.".to_owned());
    }
    start_platform_install(&latest)?;
    // Give the webview a moment to receive the successful command response,
    // then release the executable lock so the helper can replace it.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(900));
        std::process::exit(0);
    });
    Ok(())
}

#[cfg(target_os = "windows")]
fn start_platform_install(latest: &LatestClient) -> Result<(), String> {
    let current_exe = std::env::current_exe()
        .map_err(|error| format!("Could not locate the installed app: {error}"))?;
    let pid = std::process::id();
    let sums_url = streamdeck_update::checksums_url(&latest.version);
    let script = INSTALL_SCRIPT
        .replace("__SUMS_URL__", &streamdeck_update::ps_quote(&sums_url))
        .replace(
            "__ASSET_NAME__",
            &streamdeck_update::ps_quote(&latest.asset_name),
        )
        .replace(
            "__ASSET_URL__",
            &streamdeck_update::ps_quote(&latest.asset_url),
        )
        .replace(
            "__DEST__",
            &streamdeck_update::ps_quote(&current_exe.display().to_string()),
        )
        .replace("__PID__", &pid.to_string())
        .replace(
            "__REGISTER_UNINSTALL__",
            crate::WINDOWS_UNINSTALL_REGISTRATION,
        )
        .replace("__VERSION__", &streamdeck_update::ps_quote(&latest.version));
    spawn_powershell(&script)
}

#[cfg(target_os = "macos")]
fn start_platform_install(latest: &LatestClient) -> Result<(), String> {
    let checksum_url = format!(
        "{}/v{}/{}.sha256",
        streamdeck_update::RELEASES_DOWNLOAD_BASE,
        latest.version,
        latest.asset_name
    );
    streamdeck_update::install_macos_dmg_update(
        "com.streamdeck.client",
        &latest.version,
        "StreamDeck.app",
        &latest.asset_name,
        &latest.asset_url,
        &checksum_url,
        "StreamDeck-Client",
        &[],
        &[],
    )
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn start_platform_install(_latest: &LatestClient) -> Result<(), String> {
    Err("Automatic desktop client updates are supported on Windows and macOS only".to_owned())
}

#[cfg(target_os = "windows")]
fn fetch_latest_client() -> Result<LatestClient, String> {
    let release = streamdeck_update::fetch_latest_release("StreamDeck-Windows-Client")?;
    let version = release.version.clone();
    let asset_name = format!("streamDeckv2-client-windows-64-{version}.exe");
    let asset_url = release.asset_url(&asset_name)?;
    Ok(LatestClient {
        newer: streamdeck_update::is_newer(&version, env!("CARGO_PKG_VERSION")),
        version,
        release_name: release.release_name,
        release_url: release.release_url,
        asset_name,
        asset_url,
    })
}

#[cfg(target_os = "macos")]
fn fetch_latest_client() -> Result<LatestClient, String> {
    let latest = streamdeck_update::fetch_latest_version_public("StreamDeck-Client")?;
    let asset_name = format!("streamDeckv2-client-macos-64-{}.dmg", latest.version);
    let asset_url = format!(
        "{}/v{}/{asset_name}",
        streamdeck_update::RELEASES_DOWNLOAD_BASE,
        latest.version
    );
    if !streamdeck_update::allowed_asset_url(&asset_url) {
        return Err("The update asset URL is not an allowed release URL.".to_owned());
    }
    Ok(LatestClient {
        newer: streamdeck_update::is_newer(&latest.version, env!("CARGO_PKG_VERSION")),
        version: latest.version,
        release_name: None,
        release_url: latest.release_url,
        asset_name,
        asset_url,
    })
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn fetch_latest_client() -> Result<LatestClient, String> {
    Err("Automatic desktop client updates are supported on Windows and macOS only".to_owned())
}

/// Build the client update from a server-provided version hint without another
/// GitHub API call. Release asset names are deterministic for a version tag.
fn latest_client_from_version(version: String) -> Result<LatestClient, String> {
    #[cfg(target_os = "macos")]
    let asset_name = format!("streamDeckv2-client-macos-64-{version}.dmg");
    #[cfg(target_os = "windows")]
    let asset_name = format!("streamDeckv2-client-windows-64-{version}.exe");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let asset_name = format!("streamDeckv2-client-{version}");
    let asset_url = format!(
        "{}/v{version}/{asset_name}",
        streamdeck_update::RELEASES_DOWNLOAD_BASE
    );
    if !streamdeck_update::allowed_asset_url(&asset_url) {
        return Err("The update asset URL is not an allowed release URL.".to_owned());
    }
    Ok(LatestClient {
        newer: streamdeck_update::is_newer(&version, env!("CARGO_PKG_VERSION")),
        release_name: None,
        release_url: format!(
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v{version}"
        ),
        asset_name,
        asset_url,
        version,
    })
}

#[cfg(target_os = "windows")]
fn spawn_powershell(script: &str) -> Result<(), String> {
    streamdeck_update::spawn_powershell(script, &[]).map_err(|error| match error {
        PowerShellError::Unsupported => {
            "Automatic client updates are supported on Windows only".to_owned()
        }
        PowerShellError::Spawn(error) => format!("Could not start the update helper: {error}"),
        other => other.to_string(),
    })
}

#[cfg(target_os = "windows")]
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
  $dest = __DEST__;
  $dir = Split-Path -Parent $dest;
  Copy-Item -LiteralPath $target -Destination __DEST__ -Force;
  __REGISTER_UNINSTALL__
  Start-Process -FilePath __DEST__ -WorkingDirectory (Split-Path -Parent __DEST__);
} catch {
  Set-Content -LiteralPath $errorLog -Value $_.Exception.Message;
  exit 1;
}
"#;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn server_version_hint_builds_an_allowlisted_release_asset_url() {
        let latest = latest_client_from_version("0.4.99".to_owned()).expect("hint");
        assert_eq!(latest.version, "0.4.99");
        #[cfg(target_os = "macos")]
        {
            assert_eq!(latest.asset_name, "streamDeckv2-client-macos-64-0.4.99.dmg");
            assert_eq!(
                latest.asset_url,
                "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.99/streamDeckv2-client-macos-64-0.4.99.dmg"
            );
        }
        #[cfg(target_os = "windows")]
        {
            assert_eq!(
                latest.asset_name,
                "streamDeckv2-client-windows-64-0.4.99.exe"
            );
            assert_eq!(
                latest.asset_url,
                "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.99/streamDeckv2-client-windows-64-0.4.99.exe"
            );
        }
        assert!(streamdeck_update::allowed_asset_url(&latest.asset_url));
        assert!(latest.newer);
    }
}
