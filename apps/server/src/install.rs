//! Windows per-user installation and auto-start for the PC server.
//!
//! `streamdeck-server --install` makes the server discoverable and persistent
//! for the current Windows user without an installer framework:
//!
//! * copies the server executable, configuration, scripts and data to
//!   `%LOCALAPPDATA%\\StreamDeck\\` (a stable location independent of Downloads);
//! * creates **StreamDeck Server** shortcuts in the Start Menu, on the Desktop,
//!   and in the Startup folder (so it runs minimized at every sign-in);
//! * registers an **Installed apps** entry whose Uninstall runs
//!   `streamdeck-server.exe --uninstall`;
//! * starts the installed server now (unless `--no-start`).
//!
//! `--uninstall` removes shortcuts, the Installed-apps entry and program files
//! while keeping data (identities, pairings, profiles, logs) unless
//! `--purge-data` is passed. The server needs the interactive desktop session
//! for input injection, so a per-user Startup shortcut is used rather than a
//! Windows service.

use std::{
    path::{Component, Path, PathBuf},
    process::Command,
};

use crate::AppError;

/// Name of the Start Menu / Desktop / Startup shortcut.
pub const SHORTCUT_NAME: &str = "StreamDeck Server";
/// Clean example configuration embedded as the installer default.
const EMBEDDED_CONFIG: &str = include_str!("../../../config/server.example.toml");
/// StreamDeck Server icon (server-rack artwork), written next to the installed
/// exe and used by shortcuts / Installed apps. A standalone `.ico` path avoids
/// Explorer's stale icon cache for a replaced executable.
const SERVER_ICON: &[u8] = include_bytes!("../assets/server-icon.ico");

const CREATE_SHORTCUTS_PS: &str = r#"
$ErrorActionPreference = 'Stop'
$ws = New-Object -ComObject WScript.Shell
$target = $env:SD_TARGET
$arguments = $env:SD_ARGS
$work = $env:SD_WORK
$description = $env:SD_DESC
$icon = $env:SD_ICON
function New-Sc([string]$path, [int]$style) {
  $sc = $ws.CreateShortcut($path)
  $sc.TargetPath = $target
  $sc.Arguments = $arguments
  $sc.WorkingDirectory = $work
  $sc.Description = $description
  $sc.WindowStyle = $style
  $sc.IconLocation = "$icon,0"
  $sc.Save()
}
$programs = [Environment]::GetFolderPath('Programs')
$startup = [Environment]::GetFolderPath('Startup')
$desktop = [Environment]::GetFolderPath('Desktop')
New-Sc (Join-Path $programs 'StreamDeck Server.lnk') 1
New-Sc (Join-Path $startup 'StreamDeck Server.lnk') 7
New-Sc (Join-Path $desktop 'StreamDeck Server.lnk') 1
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckServer'
New-Item -Path $key -Force | Out-Null
Set-ItemProperty -Path $key -Name DisplayName -Value 'StreamDeck Server'
Set-ItemProperty -Path $key -Name DisplayVersion -Value $env:SD_VERSION
Set-ItemProperty -Path $key -Name Publisher -Value 'StreamDeck v2'
Set-ItemProperty -Path $key -Name InstallLocation -Value $env:SD_APP_DIR
Set-ItemProperty -Path $key -Name DisplayIcon -Value $env:SD_ICON
Set-ItemProperty -Path $key -Name UninstallString -Value ('"' + $env:SD_TARGET + '" --uninstall')
Set-ItemProperty -Path $key -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -Path $key -Name NoRepair -Value 1 -Type DWord
"#;

const REMOVE_SHORTCUTS_AND_STOP_PS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$selfPid = 0
[void][int]::TryParse($env:SD_SELF_PID, [ref]$selfPid)
Get-CimInstance Win32_Process -Filter "Name='streamdeck-server.exe'" | Where-Object { $_.ExecutablePath -eq $env:SD_TARGET -and $_.ProcessId -ne $selfPid } | ForEach-Object {
  Stop-Process -Id $_.ProcessId -Force
  Wait-Process -Id $_.ProcessId -Timeout 5 -ErrorAction SilentlyContinue
}
$programs = [Environment]::GetFolderPath('Programs')
$startup = [Environment]::GetFolderPath('Startup')
$desktop = [Environment]::GetFolderPath('Desktop')
foreach ($p in @(
  (Join-Path $programs 'StreamDeck Server.lnk'),
  (Join-Path $startup 'StreamDeck Server.lnk'),
  (Join-Path $desktop 'StreamDeck Server.lnk')
)) {
  if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
}
Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckServer' -Recurse -Force
"#;

const STOP_INSTALLED_SERVER_PS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$selfPid = 0
[void][int]::TryParse($env:SD_SELF_PID, [ref]$selfPid)
Get-CimInstance Win32_Process -Filter "Name='streamdeck-server.exe'" | Where-Object { $_.ExecutablePath -eq $env:SD_TARGET -and $_.ProcessId -ne $selfPid } | ForEach-Object {
  Stop-Process -Id $_.ProcessId -Force
  Wait-Process -Id $_.ProcessId -Timeout 5 -ErrorAction SilentlyContinue
}
"#;

const START_SERVER_PS: &str = r#"
$ErrorActionPreference = 'Stop'
Start-Process -FilePath $env:SD_TARGET -ArgumentList @('--config', $env:SD_CONFIG, '--data-dir', $env:SD_DATA) -WorkingDirectory $env:SD_WORK -WindowStyle Minimized
"#;

const DELAYED_REMOVE_PS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$selfPid = 0
[void][int]::TryParse($env:SD_SELF_PID, [ref]$selfPid)
if ($selfPid -gt 0) { Wait-Process -Id $selfPid -Timeout 30 -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 400
Remove-Item -LiteralPath $env:SD_APP_DIR -Recurse -Force
if ($env:SD_PURGE -eq '1') {
  Remove-Item -LiteralPath $env:SD_DATA_DIR -Recurse -Force
  Remove-Item -LiteralPath $env:SD_SCRIPTS_DIR -Recurse -Force
}
"#;

#[derive(Clone, Debug)]
struct InstallPaths {
    base: PathBuf,
    app_dir: PathBuf,
    exe: PathBuf,
    icon: PathBuf,
    config: PathBuf,
    data_dir: PathBuf,
    scripts_dir: PathBuf,
}

impl InstallPaths {
    fn resolve() -> Result<Self, String> {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| "LOCALAPPDATA is not set; cannot choose an install folder".to_owned())?;
        let base = local.join("StreamDeck");
        let app_dir = base.join("Server");
        let exe = app_dir.join("streamdeck-server.exe");
        let icon = app_dir.join("server.ico");
        let config = app_dir.join("server.toml");
        let data_dir = base.join("data");
        let scripts_dir = base.join("scripts");
        Ok(Self {
            base,
            app_dir,
            exe,
            icon,
            config,
            data_dir,
            scripts_dir,
        })
    }

    fn shortcut_args(&self) -> String {
        format!(
            "--config \"{}\" --data-dir \"{}\"",
            self.config.display(),
            self.data_dir.display()
        )
    }
}

/// Install the server for the current Windows user and optionally start it.
///
/// # Errors
///
/// Returns an [`AppError`] when the config is invalid, files cannot be copied,
/// or shortcuts/registry entries cannot be created.
pub fn install_cli(config: &Path, data_dir: Option<&Path>, start: bool) -> Result<(), AppError> {
    install_impl(config, data_dir, start)
        .map_err(|message| AppError::runtime(anyhow::anyhow!(message)))
}

/// Remove the installed server shortcuts and program files.
///
/// # Errors
///
/// Returns an [`AppError`] when files or shortcuts cannot be removed.
pub fn uninstall_cli(purge_data: bool) -> Result<(), AppError> {
    uninstall_impl(purge_data).map_err(|message| AppError::runtime(anyhow::anyhow!(message)))
}

#[cfg(not(windows))]
fn install_impl(_config: &Path, _data_dir: Option<&Path>, _start: bool) -> Result<(), String> {
    Err("--install is currently supported on Windows only; on Linux/macOS run the server directly or install a user service".to_owned())
}

#[cfg(not(windows))]
fn uninstall_impl(_purge_data: bool) -> Result<(), String> {
    Err("--uninstall is currently supported on Windows only".to_owned())
}

#[cfg(windows)]
fn install_impl(config: &Path, data_dir: Option<&Path>, start: bool) -> Result<(), String> {
    use std::fs;

    let paths = InstallPaths::resolve()?;
    let current_exe = std::env::current_exe()
        .map_err(|error| format!("could not determine the running executable: {error}"))?;
    let current_exe = normalize(&current_exe);
    let installed_self = same_path(&current_exe, &paths.exe);

    fs::create_dir_all(&paths.base)
        .map_err(|error| format!("could not create {}: {error}", paths.base.display()))?;
    fs::create_dir_all(&paths.app_dir)
        .map_err(|error| format!("could not create {}: {error}", paths.app_dir.display()))?;

    // --- configuration -----------------------------------------------------
    let source_config = if installed_self {
        paths.config.clone()
    } else {
        config.to_path_buf()
    };
    let existing_install = paths.config.exists();
    let mut config_for_scripts: Option<crate::config::LoadedConfig> = None;
    if existing_install {
        println!(
            "Keeping existing installed config: {}",
            paths.config.display()
        );
    } else if source_config.is_file() {
        let loaded = crate::config::load_config(&source_config)
            .map_err(|error| format!("config {} is not valid: {error}", source_config.display()))?;
        fs::copy(&source_config, &paths.config).map_err(|error| {
            format!(
                "could not copy config {} to {}: {error}",
                source_config.display(),
                paths.config.display()
            )
        })?;
        println!(
            "Copied config: {} -> {}",
            source_config.display(),
            paths.config.display()
        );
        config_for_scripts = Some(loaded);
    } else {
        let name = default_pc_name();
        let generated =
            EMBEDDED_CONFIG.replace("name = \"Streaming Rig\"", &format!("name = \"{name}\""));
        fs::write(&paths.config, generated)
            .map_err(|error| format!("could not write {}: {error}", paths.config.display()))?;
        // Validate what we just wrote so installation never creates a broken install.
        crate::config::load_config(&paths.config)
            .map_err(|error| format!("generated default config is invalid: {error}"))?;
        println!("Generated default config: {}", paths.config.display());
        config_for_scripts = None;
    }

    // For a freshly installed config, copy the configured script root next to
    // the install (the shipped config uses `../scripts`).
    if !existing_install {
        if let Some(loaded) = &config_for_scripts {
            let script_root = loaded.config.runner.script_root.clone();
            if script_root.is_relative() {
                let src_root = normalize(&loaded.config_dir.join(&script_root));
                let dest_root = normalize(&paths.app_dir.join(&script_root));
                if dest_root.starts_with(normalize(&paths.base))
                    && src_root.is_dir()
                    && !same_path(&src_root, &dest_root)
                    && !dest_root.exists()
                {
                    copy_dir(&src_root, &dest_root)?;
                    println!(
                        "Copied scripts: {} -> {}",
                        src_root.display(),
                        dest_root.display()
                    );
                }
            }
        }
    }
    fs::create_dir_all(&paths.scripts_dir)
        .map_err(|error| format!("could not create {}: {error}", paths.scripts_dir.display()))?;

    // --- data --------------------------------------------------------------
    let source_data = if installed_self {
        Some(paths.data_dir.clone())
    } else if let Some(explicit) = data_dir {
        let absolute = if explicit.is_absolute() {
            explicit.to_path_buf()
        } else {
            std::env::current_dir()
                .map_err(|error| format!("could not read the current directory: {error}"))?
                .join(explicit)
        };
        Some(absolute)
    } else {
        crate::data::resolve_data_dir(None).ok()
    };
    let mut copied_data = false;
    if let Some(source) = &source_data {
        let source = normalize(source);
        if source.is_dir()
            && !same_path(&source, &paths.data_dir)
            && !dir_has_files(&paths.data_dir)
        {
            copy_dir(&source, &paths.data_dir)?;
            println!(
                "Copied data: {} -> {}",
                source.display(),
                paths.data_dir.display()
            );
            copied_data = true;
        }
    }
    fs::create_dir_all(&paths.data_dir)
        .map_err(|error| format!("could not create {}: {error}", paths.data_dir.display()))?;
    if !copied_data && dir_has_files(&paths.data_dir) {
        println!(
            "Keeping existing installed data: {}",
            paths.data_dir.display()
        );
    }

    // --- executable --------------------------------------------------------
    if !installed_self {
        // An installed server may still be running from the destination exe
        // (e.g. re-running the installer from a fresh download while the app is
        // open). Stop that instance so the exe can be replaced; it is started
        // again below.
        if paths.exe.exists() {
            let _ = run_powershell(
                STOP_INSTALLED_SERVER_PS,
                &[
                    ("SD_TARGET", paths.exe.display().to_string()),
                    ("SD_SELF_PID", std::process::id().to_string()),
                ],
            );
        }
        match fs::copy(&current_exe, &paths.exe) {
            Ok(_) => println!("Installed server: {}", paths.exe.display()),
            Err(error) => {
                return Err(format!(
                    "could not copy the server executable to {} ({error}). If the installed server is running, stop it first (Start Menu -> StreamDeck Server -> stop, or `Stop-Process -Name streamdeck-server`), then run --install again",
                    paths.exe.display()
                ));
            }
        }
    }

    // --- icon --------------------------------------------------------------
    // Shortcuts and Installed apps point at this standalone file (not at the
    // exe) so Explorer refreshes the icon even after an upgrade replaces the
    // executable at the same path.
    fs::write(&paths.icon, SERVER_ICON)
        .map_err(|error| format!("could not write {} ({error})", paths.icon.display()))?;

    // --- shortcuts + Installed-apps entry ----------------------------------
    run_powershell(
        CREATE_SHORTCUTS_PS,
        &[
            ("SD_TARGET", paths.exe.display().to_string()),
            ("SD_ARGS", paths.shortcut_args()),
            ("SD_WORK", paths.app_dir.display().to_string()),
            ("SD_DESC", "StreamDeck PC server".to_owned()),
            ("SD_VERSION", env!("CARGO_PKG_VERSION").to_owned()),
            ("SD_APP_DIR", paths.app_dir.display().to_string()),
            ("SD_ICON", paths.icon.display().to_string()),
        ],
    )?;

    println!();
    println!("StreamDeck Server installed for this Windows user:");
    println!("  program:   {}", paths.exe.display());
    println!("  icon:      {}", paths.icon.display());
    println!("  config:    {}", paths.config.display());
    println!("  data:      {}", paths.data_dir.display());
    println!("  shortcuts: Start Menu, Desktop, and Startup (minimized at sign-in)");
    println!("  search:    type \"StreamDeck Server\" in the Start Menu");
    println!(
        "  uninstall: {} --uninstall  (or Installed apps -> StreamDeck Server)",
        paths.exe.display()
    );

    if start && !installed_self {
        // Launch through Start-Process so the server gets its own minimized
        // console and does NOT inherit this process's stdout/stderr pipes (an
        // inherited pipe would keep `--install | ...` callers hanging).
        match run_powershell(
            START_SERVER_PS,
            &[
                ("SD_TARGET", paths.exe.display().to_string()),
                ("SD_CONFIG", paths.config.display().to_string()),
                ("SD_DATA", paths.data_dir.display().to_string()),
                ("SD_WORK", paths.app_dir.display().to_string()),
            ],
        ) {
            Ok(()) => {
                println!(
                    "Started StreamDeck Server (minimized). It will also start automatically when you sign in to Windows."
                );
            }
            Err(error) => {
                println!(
                    "Installed, but could not start automatically ({error}). Open \"StreamDeck Server\" from the Start Menu."
                );
            }
        }
    } else if installed_self {
        println!("The installed server is already running.");
    } else {
        println!(
            "Open \"StreamDeck Server\" from the Start Menu to start it now; it will start automatically at sign-in."
        );
    }
    Ok(())
}

#[cfg(windows)]
fn uninstall_impl(purge_data: bool) -> Result<(), String> {
    use std::fs;

    let paths = InstallPaths::resolve()?;
    let current_exe = std::env::current_exe()
        .map_err(|error| format!("could not determine the running executable: {error}"))?;
    let current_exe = normalize(&current_exe);
    let self_running_from_install = same_path(&current_exe, &paths.exe);

    run_powershell(
        REMOVE_SHORTCUTS_AND_STOP_PS,
        &[
            ("SD_TARGET", paths.exe.display().to_string()),
            ("SD_SELF_PID", std::process::id().to_string()),
        ],
    )?;

    if self_running_from_install {
        // The running executable cannot delete itself on Windows; schedule a
        // hidden cleanup after this process exits.
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut helper = Command::new("powershell.exe");
        helper
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                DELAYED_REMOVE_PS,
            ])
            .env("SD_APP_DIR", paths.app_dir.display().to_string())
            .env("SD_DATA_DIR", paths.data_dir.display().to_string())
            .env("SD_SCRIPTS_DIR", paths.scripts_dir.display().to_string())
            .env("SD_PURGE", if purge_data { "1" } else { "0" })
            .env("SD_SELF_PID", std::process::id().to_string())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        helper
            .spawn()
            .map_err(|error| format!("could not start the cleanup helper: {error}"))?;
        println!(
            "StreamDeck Server uninstalled. Program files will be removed as this process exits."
        );
    } else {
        if paths.app_dir.exists() {
            fs::remove_dir_all(&paths.app_dir).map_err(|error| {
                format!(
                    "could not remove {}: {error}. Stop the installed server first, then run --uninstall again.",
                    paths.app_dir.display()
                )
            })?;
        }
        if purge_data {
            let _ = fs::remove_dir_all(&paths.data_dir);
            let _ = fs::remove_dir_all(&paths.scripts_dir);
        }
        println!("StreamDeck Server uninstalled.");
    }

    if purge_data {
        println!("Data and scripts were also removed.");
    } else {
        println!(
            "Data was kept at {} (pass --purge-data to remove identities, pairings, profiles, logs and scripts).",
            paths.data_dir.display()
        );
    }
    Ok(())
}

fn default_pc_name() -> String {
    let raw = std::env::var("COMPUTERNAME").unwrap_or_default();
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).take(48).collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "StreamDeck PC".to_owned()
    } else {
        cleaned.to_owned()
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = normalize(left);
    let right = normalize(right);
    if cfg!(windows) {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left == right
    }
}

fn dir_has_files(path: &Path) -> bool {
    std::fs::read_dir(path)
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false)
}

fn copy_dir(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination)
        .map_err(|error| format!("could not create {}: {error}", destination.display()))?;
    let entries = std::fs::read_dir(source)
        .map_err(|error| format!("could not read {}: {error}", source.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("could not read {}: {error}", source.display()))?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|error| {
                format!(
                    "could not copy {} to {}: {error}",
                    from.display(),
                    to.display()
                )
            })?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn run_powershell(script: &str, envs: &[(&str, String)]) -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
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
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command
        .output()
        .map_err(|error| format!("could not run PowerShell for shortcuts/registry: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "shortcut/registry setup failed ({}): {}{}",
            output.status,
            stderr.trim(),
            if stdout.trim().is_empty() {
                String::new()
            } else {
                format!(" / {}", stdout.trim())
            }
        ));
    }
    Ok(())
}
