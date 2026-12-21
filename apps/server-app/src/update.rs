//! In-app GitHub release update check / installer for the Windows server app.
//!
//! The native GUI runs on Windows. Check and install use the built-in Windows
//! PowerShell for HTTPS + SHA-256 verification (no extra runtime dependencies):
//! download the release's headless installer and server-app sibling, verify both
//! against the release SHA256SUMS.txt, then run the installer which replaces the
//! installed executables and relaunches the GUI.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest";
const SUM_BASE_URL: &str = "https://github.com/AnassAzeroual/StreamDeckv2/releases/download";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateCandidate),
    Downloading,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCandidate {
    pub version: String,
    pub release_url: String,
    pub installer_url: String,
    pub app_url: String,
    pub installer_name: String,
    pub app_name: String,
}

#[derive(Clone)]
pub struct UpdateHandle {
    state: Arc<Mutex<UpdateState>>,
    config_path: PathBuf,
    data_dir: PathBuf,
    enabled: bool,
}

impl UpdateHandle {
    /// Start a background check when the real GUI starts. Screenshot captures
    /// use a disabled handle so they never touch the network.
    #[must_use]
    pub fn new(config_path: PathBuf, data_dir: PathBuf) -> Self {
        let handle = Self {
            state: Arc::new(Mutex::new(UpdateState::Checking)),
            config_path,
            data_dir,
            enabled: true,
        };
        let worker = handle.clone();
        thread::spawn(move || worker.check());
        handle
    }

    #[must_use]
    pub fn disabled() -> Self {
        Self {
            state: Arc::new(Mutex::new(UpdateState::Idle)),
            config_path: PathBuf::new(),
            data_dir: PathBuf::new(),
            enabled: false,
        }
    }

    #[must_use]
    pub fn state(&self) -> UpdateState {
        self.state
            .lock()
            .map(|state| state.clone())
            .unwrap_or_else(|_| UpdateState::Error("Update state lock failed".to_owned()))
    }

    fn set(&self, state: UpdateState) {
        if let Ok(mut current) = self.state.lock() {
            *current = state;
        }
    }

    fn check(&self) {
        match fetch_latest_release() {
            Ok(release) => {
                if release.newer {
                    self.set(UpdateState::Available(release.candidate));
                } else {
                    self.set(UpdateState::UpToDate);
                }
            }
            Err(error) => {
                tracing::warn!(%error, "server app update check failed");
                self.set(UpdateState::Error(error));
            }
        }
    }

    /// Start downloading + installing the available update in the background.
    pub fn start_install(&self) {
        let UpdateState::Available(candidate) = self.state() else {
            return;
        };
        if !self.enabled {
            return;
        }
        self.set(UpdateState::Downloading);
        let worker = self.clone();
        thread::spawn(move || match worker.install(&candidate) {
            Ok(()) => {
                tracing::info!(
                    version = %candidate.version,
                    "server app update installer started"
                );
            }
            Err(error) => {
                tracing::warn!(%error, "server app update failed");
                worker.set(UpdateState::Error(error));
            }
        });
    }

    fn install(&self, candidate: &UpdateCandidate) -> Result<(), String> {
        let sums_url = format!("{SUM_BASE_URL}/v{}/SHA256SUMS.txt", candidate.version);
        let script = INSTALL_SCRIPT
            .replace("__SUMS_URL__", &ps_quote(&sums_url))
            .replace("__INSTALLER_NAME__", &ps_quote(&candidate.installer_name))
            .replace("__INSTALLER_URL__", &ps_quote(&candidate.installer_url))
            .replace("__APP_NAME__", &ps_quote(&candidate.app_name))
            .replace("__APP_URL__", &ps_quote(&candidate.app_url))
            .replace(
                "__CONFIG__",
                &ps_quote(&self.config_path.display().to_string()),
            )
            .replace("__DATA__", &ps_quote(&self.data_dir.display().to_string()));
        run_powershell(&script).map(|_| ())
    }
}

struct LatestRelease {
    newer: bool,
    candidate: UpdateCandidate,
}

fn fetch_latest_release() -> Result<LatestRelease, String> {
    let script = CHECK_SCRIPT.replace("__URL__", LATEST_RELEASE_URL);
    let output = run_powershell(&script)?;
    let value: serde_json::Value = serde_json::from_str(output.trim())
        .map_err(|error| format!("Invalid update response: {error}"))?;
    let tag = value
        .get("tag")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "Update response has no release tag".to_owned())?;
    let version = normalize_version(tag);
    let newer = is_newer(&version, env!("CARGO_PKG_VERSION"));
    let release_url = value
        .get("html")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let installer_name = format!("StreamDeck-Server-{version}-windows-x64.exe");
    let app_name = format!("StreamDeck-Server-App-{version}-windows-x64.exe");
    let assets = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Update response has no assets".to_owned())?;
    let installer_url = asset_url(assets, &installer_name)?;
    let app_url = asset_url(assets, &app_name)?;
    if !newer {
        // Return a syntactically complete candidate; callers only use it when
        // `newer` is true.
        return Ok(LatestRelease {
            newer: false,
            candidate: UpdateCandidate {
                version,
                release_url,
                installer_url,
                app_url,
                installer_name,
                app_name,
            },
        });
    }
    Ok(LatestRelease {
        newer: true,
        candidate: UpdateCandidate {
            version,
            release_url,
            installer_url,
            app_url,
            installer_name,
            app_name,
        },
    })
}

fn asset_url(assets: &[serde_json::Value], name: &str) -> Result<String, String> {
    let url = assets
        .iter()
        .find(|asset| asset.get("name").and_then(serde_json::Value::as_str) == Some(name))
        .and_then(|asset| asset.get("url"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("Release is missing asset {name}"))?;
    if !allowed_asset_url(url) {
        return Err("Release asset has an unexpected download URL".to_owned());
    }
    Ok(url.to_owned())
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

pub(crate) fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |value: &str| -> Option<Vec<i64>> {
        let core = normalize_version(value);
        let core = core.split(['-', '+']).next().unwrap_or(&core);
        let numbers = core
            .split('.')
            .map(|part| part.parse::<i64>().ok())
            .collect::<Option<Vec<_>>>()?;
        (!numbers.is_empty()).then_some(numbers)
    };
    let Some(newer) = parse(candidate) else {
        return false;
    };
    let Some(current) = parse(current) else {
        return false;
    };
    let length = newer.len().max(current.len());
    for index in 0..length {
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

#[cfg(not(windows))]
fn run_powershell(_script: &str) -> Result<String, String> {
    Err("Automatic server-app updates are supported on Windows only".to_owned())
}

const CHECK_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop';
$ProgressPreference = 'SilentlyContinue';
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; } catch { };
$headers = @{ 'User-Agent' = 'StreamDeck-Server-App'; 'Accept' = 'application/vnd.github+json' };
$r = Invoke-RestMethod -Uri '__URL__' -Headers $headers;
$assets = @($r.assets | ForEach-Object { @{ name = $_.name; url = $_.browser_download_url } });
@{ tag = $r.tag_name; html = $r.html_url; assets = $assets } | ConvertTo-Json -Depth 5 -Compress
"#;

const INSTALL_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop';
$ProgressPreference = 'SilentlyContinue';
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
$errorLog = Join-Path $env:TEMP 'StreamDeck-Server-Update-error.log';
try {
  $headers = @{ 'User-Agent' = 'StreamDeck-Server-App' };
  $dir = Join-Path $env:TEMP ('StreamDeck-Server-Update-' + [guid]::NewGuid().ToString('N'));
  New-Item -ItemType Directory -Path $dir -Force | Out-Null;
  $sumsPath = Join-Path $dir 'SHA256SUMS.txt';
  Invoke-WebRequest -Uri __SUMS_URL__ -Headers $headers -OutFile $sumsPath;
  $sums = Get-Content -LiteralPath $sumsPath;
  $files = @{
    __INSTALLER_NAME__ = __INSTALLER_URL__;
    __APP_NAME__ = __APP_URL__;
  };
  foreach ($name in @(__INSTALLER_NAME__, __APP_NAME__)) {
    $target = Join-Path $dir $name;
    Invoke-WebRequest -Uri $files[$name] -Headers $headers -OutFile $target;
    $line = $sums | Where-Object { $_ -match ('  ' + [regex]::Escape($name) + '$') } | Select-Object -First 1;
    if (-not $line) { throw "SHA256SUMS.txt has no entry for $name" };
    $expected = (($line -split '\s+')[0]).ToLowerInvariant();
    $actual = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant();
    if ($actual -ne $expected) { throw "SHA-256 mismatch for $name" };
  };
  $installer = Join-Path $dir __INSTALLER_NAME__;
  # The installer replaces/kills this server process. Keep its stdout/stderr in
  # a file instead of our inherited pipe, whose read end closes when we exit.
  $installLog = Join-Path $dir 'install.log';
  & $installer --install --config __CONFIG__ --data-dir __DATA__ --no-start *> $installLog;
  if ($LASTEXITCODE -ne 0) { throw "Server installer failed with exit code $LASTEXITCODE" };
  $app = Join-Path $env:LOCALAPPDATA 'StreamDeck\Server\streamdeck-server.exe';
  Start-Process -FilePath $app -ArgumentList @('--config', __CONFIG__, '--data-dir', __DATA__) -WorkingDirectory (Split-Path -Parent $app);
} catch {
  Set-Content -LiteralPath $errorLog -Value $_.Exception.Message;
  exit 1;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_patch_releases() {
        assert!(is_newer("0.4.2", "0.4.1"));
        assert!(is_newer("v0.5.0", "0.4.9"));
        assert!(!is_newer("0.4.1", "0.4.1"));
        assert!(!is_newer("0.3.0", "0.4.1"));
        assert!(is_newer("0.4.1", "0.4"));
        assert!(!is_newer("not-a-version", "0.4.1"));
    }

    #[test]
    fn asset_urls_must_be_release_downloads() {
        assert!(allowed_asset_url(
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.2/StreamDeck-Server-0.4.2-windows-x64.exe"
        ));
        assert!(!allowed_asset_url("https://example.com/file.exe"));
        assert!(!allowed_asset_url(
            "https://github.com/other/StreamDeckv2/releases/download/v0.4.2/file.exe"
        ));
    }
}
