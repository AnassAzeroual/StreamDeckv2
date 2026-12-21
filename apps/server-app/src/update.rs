//! In-app GitHub release update check / installer for the Windows server app.
//!
//! The native GUI runs on Windows. Release lookup, version comparison, asset
//! URL validation, and PowerShell execution live in the shared
//! `streamdeck-update` crate. Installation uses the built-in Windows
//! PowerShell for HTTPS + SHA-256 verification: download the release's
//! headless installer and server-app sibling, verify both against the release
//! SHA256SUMS.txt, then run the installer which replaces the installed
//! executables and relaunches the GUI.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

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
        self.state.lock().map_or_else(
            |_| UpdateState::Error("Update state lock failed".to_owned()),
            |state| state.clone(),
        )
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
        let sums_url = streamdeck_update::checksums_url(&candidate.version);
        let script = INSTALL_SCRIPT
            .replace("__SUMS_URL__", &streamdeck_update::ps_quote(&sums_url))
            .replace(
                "__INSTALLER_NAME__",
                &streamdeck_update::ps_quote(&candidate.installer_name),
            )
            .replace(
                "__INSTALLER_URL__",
                &streamdeck_update::ps_quote(&candidate.installer_url),
            )
            .replace(
                "__APP_NAME__",
                &streamdeck_update::ps_quote(&candidate.app_name),
            )
            .replace(
                "__APP_URL__",
                &streamdeck_update::ps_quote(&candidate.app_url),
            )
            .replace(
                "__CONFIG__",
                &streamdeck_update::ps_quote(&self.config_path.display().to_string()),
            )
            .replace(
                "__DATA__",
                &streamdeck_update::ps_quote(&self.data_dir.display().to_string()),
            );
        run_powershell(&script).map(|_| ())
    }
}

struct LatestRelease {
    newer: bool,
    candidate: UpdateCandidate,
}

fn fetch_latest_release() -> Result<LatestRelease, String> {
    let release = streamdeck_update::fetch_latest_release("StreamDeck-Server-App")?;
    let version = release.version.clone();
    let installer_name = format!("StreamDeck-Server-{version}-windows-x64.exe");
    let app_name = format!("StreamDeck-Server-App-{version}-windows-x64.exe");
    let installer_url = release.asset_url(&installer_name)?;
    let app_url = release.asset_url(&app_name)?;
    let newer = streamdeck_update::is_newer(&version, env!("CARGO_PKG_VERSION"));
    Ok(LatestRelease {
        newer,
        candidate: UpdateCandidate {
            version,
            release_url: release.release_url,
            installer_url,
            app_url,
            installer_name,
            app_name,
        },
    })
}

fn run_powershell(script: &str) -> Result<String, String> {
    streamdeck_update::run_powershell(script, &[]).map_err(|error| match error {
        streamdeck_update::PowerShellError::Unsupported => {
            "Automatic server-app updates are supported on Windows only".to_owned()
        }
        other => other.to_string(),
    })
}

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
