//! Windows implementation of per-user install/uninstall and startup shortcuts.

use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

/// The installer can be started by an always-on server app that is killed during
/// the install; that closes our inherited stdout pipe. Rust's `println!` panics on
/// a broken pipe, which used to stop the installer after copying only the GUI
/// exe. Best-effort output lets the copy/shortcut/start steps finish regardless.
macro_rules! outln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

/// Clean example configuration embedded as the installer default.
const EMBEDDED_CONFIG: &str = include_str!("../../../../config/server.example.toml");
/// StreamDeck Server icon (server-rack artwork), written next to the installed
/// exe and used by shortcuts / Installed apps. A standalone `.ico` path avoids
/// Explorer's stale icon cache for a replaced executable.
const SERVER_ICON: &[u8] = include_bytes!("../../assets/server-icon.ico");

const CREATE_SHORTCUTS_PS: &str = r#"
$ErrorActionPreference = 'Stop'
$ws = New-Object -ComObject WScript.Shell
$target = $env:SD_TARGET
$arguments = $env:SD_ARGS
$startupArgs = $env:SD_STARTUP_ARGS
$work = $env:SD_WORK
$description = $env:SD_DESC
$icon = $env:SD_ICON
function New-Sc([string]$path, [int]$style, [string]$scArgs) {
  $sc = $ws.CreateShortcut($path)
  $sc.TargetPath = $target
  $sc.Arguments = $scArgs
  $sc.WorkingDirectory = $work
  $sc.Description = $description
  $sc.WindowStyle = $style
  $sc.IconLocation = "$icon,0"
  $sc.Save()
}
$programs = [Environment]::GetFolderPath('Programs')
$startup = [Environment]::GetFolderPath('Startup')
$desktop = [Environment]::GetFolderPath('Desktop')
New-Sc (Join-Path $programs 'StreamDeck Server.lnk') 1 $arguments
New-Sc (Join-Path $startup 'StreamDeck Server.lnk') 7 $startupArgs
New-Sc (Join-Path $desktop 'StreamDeck Server.lnk') 1 $arguments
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
Get-CimInstance Win32_Process -Filter "Name='streamdeck-server.exe' OR Name='streamdeck-server-app.exe' OR Name='streamdeck-server-cli.exe'" | Where-Object { $_.ExecutablePath -like ($env:SD_APP_DIR + '\*') -and $_.ProcessId -ne $selfPid } | ForEach-Object {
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
Get-CimInstance Win32_Process -Filter "Name='streamdeck-server.exe' OR Name='streamdeck-server-app.exe' OR Name='streamdeck-server-cli.exe'" | Where-Object { $_.ExecutablePath -like ($env:SD_APP_DIR + '\*') -and $_.ProcessId -ne $selfPid } | ForEach-Object {
  Stop-Process -Id $_.ProcessId -Force
  Wait-Process -Id $_.ProcessId -Timeout 5 -ErrorAction SilentlyContinue
}
# TerminateProcess is asynchronous: the executable file lock can outlive
# Stop-Process. Give Windows time to release the image handles before the
# installer starts copying; the Rust copy also retries sharing violations.
Start-Sleep -Milliseconds 800
"#;

const START_SERVER_PS: &str = r"
$ErrorActionPreference = 'Stop'
Start-Process -FilePath $env:SD_TARGET -ArgumentList @('--config', $env:SD_CONFIG, '--data-dir', $env:SD_DATA) -WorkingDirectory $env:SD_WORK
";

const DELAYED_REMOVE_PS: &str = r"
$ErrorActionPreference = 'SilentlyContinue'
$selfPid = 0
[void][int]::TryParse($env:SD_SELF_PID, [ref]$selfPid)
if ($selfPid -gt 0) { Wait-Process -Id $selfPid -Timeout 30 -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 400
Remove-Item -LiteralPath $env:SD_APP_DIR -Recurse -Force
";

#[derive(Clone, Debug)]
struct InstallPaths {
    base: PathBuf,
    app_dir: PathBuf,
    /// Installed GUI app. It deliberately keeps the historical
    /// `streamdeck-server.exe` name so existing Windows Firewall allowances for
    /// that path keep working after the native app replaces the console server.
    exe: PathBuf,
    app_exe: PathBuf,
    /// Headless CLI / maintenance binary under a distinct name.
    cli_exe: PathBuf,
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
        let app_exe = exe.clone();
        let cli_exe = app_dir.join("streamdeck-server-cli.exe");
        let icon = app_dir.join("server.ico");
        let config = app_dir.join("server.toml");
        let data_dir = base.join("data");
        let scripts_dir = base.join("scripts");
        Ok(Self {
            base,
            app_dir,
            exe,
            app_exe,
            cli_exe,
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

    fn startup_args(&self) -> String {
        format!("{} --minimized", self.shortcut_args())
    }
}

/// Prepared configuration state for a fresh or existing installation.
struct ConfigPrep {
    existing_install: bool,
    loaded_from_source: Option<crate::config::LoadedConfig>,
}

pub(super) fn install_impl(
    config: &Path,
    data_dir: Option<&Path>,
    start: bool,
    current_is_app: bool,
) -> Result<(), String> {
    use std::fs;

    let paths = InstallPaths::resolve()?;
    let current_exe = normalize(
        &std::env::current_exe()
            .map_err(|error| format!("could not determine the running executable: {error}"))?,
    );
    let installed_self =
        same_path(&current_exe, &paths.app_exe) || same_path(&current_exe, &paths.cli_exe);

    create_install_dirs(&paths)?;

    let config_prep = prepare_config(&paths, config, installed_self)?;
    copy_configured_scripts(&paths, &config_prep)?;

    prepare_data(&paths, data_dir, installed_self)?;
    if !installed_self {
        install_executables(&paths, &current_exe, current_is_app)?;
    }

    // --- icon --------------------------------------------------------------
    // Shortcuts and Installed apps point at this standalone file (not at the
    // exe) so Explorer refreshes the icon even after an upgrade replaces the
    // executable at the same path.
    fs::write(&paths.icon, SERVER_ICON)
        .map_err(|error| format!("could not write {} ({error})", paths.icon.display()))?;

    create_shortcuts(&paths)?;
    print_install_summary(&paths);
    start_installed(&paths, start, installed_self);
    Ok(())
}

/// Create the install layout before validating/generating the config.
///
/// The embedded default config points at `../scripts`. Config validation
/// canonicalizes that directory, so it must already exist on a fresh per-user
/// install (an existing install happened to have it from an earlier version).
fn create_install_dirs(paths: &InstallPaths) -> Result<(), String> {
    for (label, directory) in [
        ("install base", &paths.base),
        ("app directory", &paths.app_dir),
        ("scripts directory", &paths.scripts_dir),
    ] {
        fs::create_dir_all(directory).map_err(|error| {
            format!("could not create {label} {}: {error}", directory.display())
        })?;
    }
    Ok(())
}

/// Prepare the installed config: keep an existing one, copy and validate the
/// source config, or generate the embedded default.
fn prepare_config(
    paths: &InstallPaths,
    config: &Path,
    installed_self: bool,
) -> Result<ConfigPrep, String> {
    use std::fs;

    let source_config = if installed_self {
        paths.config.clone()
    } else {
        config.to_path_buf()
    };
    let existing_install = paths.config.exists();
    if existing_install {
        outln!(
            "Keeping existing installed config: {}",
            paths.config.display()
        );
        return Ok(ConfigPrep {
            existing_install,
            loaded_from_source: None,
        });
    }
    if source_config.is_file() {
        let loaded = crate::config::load_config(&source_config)
            .map_err(|error| format!("config {} is not valid: {error}", source_config.display()))?;
        fs::copy(&source_config, &paths.config).map_err(|error| {
            format!(
                "could not copy config {} to {}: {error}",
                source_config.display(),
                paths.config.display()
            )
        })?;
        outln!(
            "Copied config: {} -> {}",
            source_config.display(),
            paths.config.display()
        );
        return Ok(ConfigPrep {
            existing_install,
            loaded_from_source: Some(loaded),
        });
    }
    let name = default_pc_name();
    let generated =
        EMBEDDED_CONFIG.replace("name = \"Streaming Rig\"", &format!("name = \"{name}\""));
    fs::write(&paths.config, generated)
        .map_err(|error| format!("could not write {}: {error}", paths.config.display()))?;
    // Validate what we just wrote so installation never creates a broken install.
    crate::config::load_config(&paths.config)
        .map_err(|error| format!("generated default config is invalid: {error}"))?;
    outln!("Generated default config: {}", paths.config.display());
    Ok(ConfigPrep {
        existing_install,
        loaded_from_source: None,
    })
}

/// For a freshly installed config, copy the configured script root next to the
/// install (the shipped config uses `../scripts`).
fn copy_configured_scripts(paths: &InstallPaths, prep: &ConfigPrep) -> Result<(), String> {
    if prep.existing_install {
        return Ok(());
    }
    let Some(loaded) = &prep.loaded_from_source else {
        return Ok(());
    };
    let script_root = loaded.config.runner.script_root.clone();
    if !script_root.is_relative() {
        return Ok(());
    }
    let src_root = normalize(&loaded.config_dir.join(&script_root));
    let dest_root = normalize(&paths.app_dir.join(&script_root));
    if dest_root.starts_with(normalize(&paths.base))
        && src_root.is_dir()
        && !same_path(&src_root, &dest_root)
        && (!dest_root.exists() || !dir_has_files(&dest_root))
    {
        copy_dir(&src_root, &dest_root)?;
        outln!(
            "Copied scripts: {} -> {}",
            src_root.display(),
            dest_root.display()
        );
    }
    Ok(())
}

/// Prepare the data directory, copying an existing data set when the
/// destination is empty.
fn prepare_data(
    paths: &InstallPaths,
    data_dir: Option<&Path>,
    installed_self: bool,
) -> Result<(), String> {
    use std::fs;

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
            outln!(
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
        outln!(
            "Keeping existing installed data: {}",
            paths.data_dir.display()
        );
    }
    Ok(())
}

/// Copy the app/CLI executables into the install directory, stopping any
/// running installed processes first so both executables can be replaced.
fn install_executables(
    paths: &InstallPaths,
    current_exe: &Path,
    current_is_app: bool,
) -> Result<(), String> {
    use std::fs;

    if paths.exe.exists() || paths.app_exe.exists() || paths.cli_exe.exists() {
        let _ = run_powershell(
            STOP_INSTALLED_SERVER_PS,
            &[
                ("SD_TARGET", paths.exe.display().to_string()),
                ("SD_APP_DIR", paths.app_dir.display().to_string()),
                ("SD_SELF_PID", std::process::id().to_string()),
            ],
        );
    }
    let app_source = if current_is_app {
        Some(current_exe.to_path_buf())
    } else {
        find_sibling_exe(current_exe, SiblingKind::App)
    };
    let cli_source = if current_is_app {
        find_sibling_exe(current_exe, SiblingKind::Cli)
    } else {
        Some(current_exe.to_path_buf())
    };
    let app_source = app_source
        .or_else(|| paths.app_exe.is_file().then(|| paths.app_exe.clone()))
        .ok_or_else(|| {
            format!(
                "could not find the native server app (streamdeck-server-app.exe) next to {}. Put both executables in the same folder and run --install again.",
                current_exe.display()
            )
        })?;
    if !same_path(&app_source, &paths.app_exe) {
        copy_with_retry(&app_source, &paths.app_exe).map_err(|error| {
            format!(
                "could not copy the native server app to {} ({error}). If the installed app is running, quit it from the tray and run --install again",
                paths.app_exe.display()
            )
        })?;
        outln!("Installed app: {}", paths.app_exe.display());
    }
    if let Some(cli_source) = cli_source {
        if !same_path(&cli_source, &paths.cli_exe) {
            copy_with_retry(&cli_source, &paths.cli_exe).map_err(|error| {
                format!(
                    "could not copy the headless CLI to {} ({error}); stop the installed server first if it is running",
                    paths.cli_exe.display()
                )
            })?;
            outln!("Installed CLI: {}", paths.cli_exe.display());
        }
    } else if !paths.cli_exe.exists() {
        outln!(
            "Note: streamdeck-server.exe was not found next to this installer; the GUI app was installed without the optional headless CLI."
        );
    }
    // Retire the old GUI filename from the first 0.4.0 layout; the GUI now
    // lives at streamdeck-server.exe so existing firewall allowances apply.
    let retired_app = paths.app_dir.join("streamdeck-server-app.exe");
    if retired_app.exists() && !same_path(current_exe, &retired_app) {
        let _ = fs::remove_file(&retired_app);
    }
    Ok(())
}

/// Create Start Menu, Desktop, and Startup shortcuts plus the Installed-apps
/// registry entry.
fn create_shortcuts(paths: &InstallPaths) -> Result<(), String> {
    run_powershell(
        CREATE_SHORTCUTS_PS,
        &[
            ("SD_TARGET", paths.app_exe.display().to_string()),
            ("SD_ARGS", paths.shortcut_args()),
            ("SD_STARTUP_ARGS", paths.startup_args()),
            ("SD_WORK", paths.app_dir.display().to_string()),
            ("SD_DESC", "StreamDeck PC server app".to_owned()),
            ("SD_VERSION", env!("CARGO_PKG_VERSION").to_owned()),
            ("SD_APP_DIR", paths.app_dir.display().to_string()),
            ("SD_ICON", paths.icon.display().to_string()),
        ],
    )
}

fn print_install_summary(paths: &InstallPaths) {
    outln!();
    outln!("StreamDeck Server installed for this Windows user:");
    outln!("  app:       {}", paths.app_exe.display());
    if paths.cli_exe.exists() {
        outln!("  cli:       {}", paths.cli_exe.display());
    }
    outln!("  icon:      {}", paths.icon.display());
    outln!("  config:    {}", paths.config.display());
    outln!("  data:      {}", paths.data_dir.display());
    outln!("  shortcuts: Start Menu, Desktop, and Startup (minimized at sign-in)");
    outln!("  search:    type \"StreamDeck Server\" in the Start Menu");
    outln!(
        "  uninstall: {} --uninstall  (or Installed apps -> StreamDeck Server)",
        paths.app_exe.display()
    );
}

fn start_installed(paths: &InstallPaths, start: bool, installed_self: bool) {
    if start && !installed_self {
        // Launch the GUI hidden in the tray; Start-Process avoids inheriting
        // this process's stdout/stderr pipes (which would keep `--install | ...`
        // callers hanging).
        match run_powershell(
            START_SERVER_PS,
            &[
                ("SD_TARGET", paths.app_exe.display().to_string()),
                ("SD_CONFIG", paths.config.display().to_string()),
                ("SD_DATA", paths.data_dir.display().to_string()),
                ("SD_WORK", paths.app_dir.display().to_string()),
            ],
        ) {
            Ok(()) => {
                outln!(
                    "Started StreamDeck Server app in the tray. It will also start automatically when you sign in to Windows."
                );
            }
            Err(error) => {
                outln!(
                    "Installed, but could not start automatically ({error}). Open \"StreamDeck Server\" from the Start Menu."
                );
            }
        }
    } else if installed_self {
        outln!("The installed server is already running.");
    } else {
        outln!(
            "Open \"StreamDeck Server\" from the Start Menu to start it now; it will start automatically at sign-in."
        );
    }
}

/// Schedule a hidden cleanup helper that removes installed files after this
/// process exits (the running executable cannot delete itself on Windows).
fn spawn_delayed_remove(paths: &InstallPaths) -> Result<(), String> {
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
        .env("SD_SELF_PID", std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    helper
        .spawn()
        .map_err(|error| format!("could not start the cleanup helper: {error}"))?;
    Ok(())
}

/// Remove data and scripts during `--uninstall --purge-data`, reporting every
/// directory that could not be removed instead of silently ignoring failures.
fn purge_data_dirs(data_dir: &Path, scripts_dir: &Path) -> Result<(), String> {
    let mut failures = Vec::new();
    for (label, path) in [("data", data_dir), ("scripts", scripts_dir)] {
        match fs::remove_dir_all(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => failures.push(format!("{label} {}: {error}", path.display())),
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "could not purge StreamDeck data: {}",
            failures.join("; ")
        ))
    }
}

pub(super) fn uninstall_impl(purge_data: bool) -> Result<(), String> {
    let paths = InstallPaths::resolve()?;
    let current_exe = normalize(
        &std::env::current_exe()
            .map_err(|error| format!("could not determine the running executable: {error}"))?,
    );
    let self_running_from_install =
        same_path(&current_exe, &paths.app_exe) || same_path(&current_exe, &paths.cli_exe);

    run_powershell(
        REMOVE_SHORTCUTS_AND_STOP_PS,
        &[
            ("SD_TARGET", paths.app_exe.display().to_string()),
            ("SD_APP_DIR", paths.app_dir.display().to_string()),
            ("SD_SELF_PID", std::process::id().to_string()),
        ],
    )?;

    if self_running_from_install {
        if purge_data {
            purge_data_dirs(&paths.data_dir, &paths.scripts_dir)?;
        }
        spawn_delayed_remove(&paths)?;
        outln!(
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
            purge_data_dirs(&paths.data_dir, &paths.scripts_dir)?;
        }
        outln!("StreamDeck Server uninstalled.");
    }

    if purge_data {
        outln!("Data and scripts were also removed.");
    } else {
        outln!(
            "Data was kept at {} (pass --purge-data to remove identities, pairings, profiles, logs and scripts).",
            paths.data_dir.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn temp_base(name: &str) -> PathBuf {
        let base =
            std::env::temp_dir().join(format!("streamdeck-purge-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("temp base");
        base
    }

    #[test]
    fn purge_removes_data_and_scripts_and_ignores_missing_dirs() {
        let base = temp_base("ok");
        let data_dir = base.join("data");
        let scripts_dir = base.join("scripts");
        fs::create_dir_all(&data_dir).unwrap();
        fs::create_dir_all(&scripts_dir).unwrap();
        fs::write(data_dir.join("pairings.json"), b"{}").unwrap();
        fs::write(scripts_dir.join("action.sh"), b"echo hi").unwrap();

        purge_data_dirs(&data_dir, &scripts_dir).expect("purge existing dirs");
        assert!(!data_dir.exists());
        assert!(!scripts_dir.exists());
        purge_data_dirs(&data_dir, &scripts_dir).expect("missing dirs are not an error");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn purge_reports_directory_that_cannot_be_removed() {
        let base = temp_base("fail");
        let data_path = base.join("data-not-a-dir");
        let scripts_dir = base.join("scripts");
        fs::write(&data_path, b"not a directory").unwrap();

        let error = purge_data_dirs(&data_path, &scripts_dir).expect_err("purge must fail");
        assert!(error.contains("data"));
        assert!(error.contains(&data_path.display().to_string()));
        fs::remove_dir_all(&base).ok();
    }

    fn fresh_paths(name: &str) -> InstallPaths {
        let base = temp_base(name);
        let app_dir = base.join("Server");
        let app_exe = app_dir.join("streamdeck-server.exe");
        InstallPaths {
            exe: app_exe.clone(),
            app_exe,
            cli_exe: app_dir.join("streamdeck-server-cli.exe"),
            icon: app_dir.join("server.ico"),
            config: app_dir.join("server.toml"),
            data_dir: base.join("data"),
            scripts_dir: base.join("scripts"),
            app_dir,
            base,
        }
    }

    #[test]
    fn fresh_install_creates_script_root_before_validating_default_config() {
        let paths = fresh_paths("fresh-root");
        create_install_dirs(&paths).expect("create fresh install dirs");
        assert!(paths.scripts_dir.is_dir());

        let prep = prepare_config(&paths, &paths.app_dir.join("missing-source.toml"), false)
            .expect("fresh default config must validate");
        assert!(!prep.existing_install);
        assert!(paths.config.is_file());
        crate::config::load_config(&paths.config).expect("generated installed config is valid");
        fs::remove_dir_all(&paths.base).ok();
    }

    #[test]
    fn fresh_install_copies_configured_scripts_into_precreated_empty_root() {
        let paths = fresh_paths("fresh-scripts");
        create_install_dirs(&paths).expect("create fresh install dirs");
        assert!(paths.scripts_dir.is_dir());

        let source = temp_base("source-scripts");
        let source_config_dir = source.join("config");
        let source_scripts = source.join("scripts");
        fs::create_dir_all(&source_config_dir).unwrap();
        fs::create_dir_all(&source_scripts).unwrap();
        fs::write(&source_scripts.join("hello.ps1"), b"Write-Output hi").unwrap();
        let source_config = source_config_dir.join("server.toml");
        fs::write(&source_config, EMBEDDED_CONFIG).unwrap();
        crate::config::load_config(&source_config).expect("source config valid");

        let prep = prepare_config(&paths, &source_config, false).expect("copy source config");
        assert!(prep.loaded_from_source.is_some());
        copy_configured_scripts(&paths, &prep).expect("copy source scripts");
        assert!(
            paths.scripts_dir.join("hello.ps1").is_file(),
            "scripts must copy into the pre-created empty destination"
        );
        fs::remove_dir_all(&paths.base).ok();
        fs::remove_dir_all(&source).ok();
    }
}

/// Default display name for a freshly generated config.
///
/// Windows-only by construction: this module is compiled only on Windows (see
/// `install/mod.rs`), where `COMPUTERNAME` is always provided by the OS. If the
/// installer ever expands to other platforms, swap in a platform hostname
/// lookup here; an unset or control-only value already falls back below.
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

#[derive(Clone, Copy)]
enum SiblingKind {
    App,
    Cli,
}

/// Find the other executable shipped next to the installer/current app.
///
/// Supports both fixed names (`streamdeck-server-app.exe` /
/// `streamdeck-server.exe`) and the versioned release-asset names.
fn find_sibling_exe(current: &Path, kind: SiblingKind) -> Option<PathBuf> {
    let dir = current.parent()?;
    let version = env!("CARGO_PKG_VERSION");
    let simple = match kind {
        SiblingKind::App => dir.join("streamdeck-server-app.exe"),
        SiblingKind::Cli => dir.join("streamdeck-server.exe"),
    };
    let versioned = match kind {
        SiblingKind::App => dir.join(format!("streamDeckv2-server-windows-64-{version}.exe")),
        SiblingKind::Cli => dir.join(format!("streamDeckv2-server-cli-windows-64-{version}.exe")),
    };
    for candidate in [simple, versioned] {
        if candidate.is_file() && !same_path(&candidate, current) {
            return Some(candidate);
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let is_exe = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
        let matches = match kind {
            SiblingKind::App => {
                (lower.starts_with("streamdeckv2-server-windows-64-")
                    || lower.starts_with("streamdeckv2-server-app-"))
                    && is_exe
            }
            SiblingKind::Cli => {
                lower.starts_with("streamdeckv2-server-")
                    && !lower.starts_with("streamdeckv2-server-app-")
                    && !lower.starts_with("streamdeckv2-server-windows-64-")
                    && !lower.contains("setup")
                    && !lower.contains("installer")
                    && is_exe
            }
        };
        if matches && path.is_file() && !same_path(&path, current) {
            return Some(path);
        }
    }
    None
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

/// Copy an executable while Windows is still releasing the old image handle.
///
/// `TerminateProcess` is asynchronous, so an installer that stops a running app
/// and copies immediately can transiently see a sharing violation. Retry only
/// lock-related errors for a short bounded window.
fn copy_with_retry(source: &Path, destination: &Path) -> std::io::Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        match std::fs::copy(source, destination) {
            Ok(_) => return Ok(()),
            Err(error)
                if std::time::Instant::now() < deadline
                    && matches!(error.raw_os_error(), Some(5 | 32 | 33)) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(error) => return Err(error),
        }
    }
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
    std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some())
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

fn run_powershell(script: &str, envs: &[(&str, String)]) -> Result<(), String> {
    match streamdeck_update::run_powershell(script, envs) {
        Ok(_) => Ok(()),
        Err(streamdeck_update::PowerShellError::Spawn(error)) => Err(format!(
            "could not run PowerShell for shortcuts/registry: {error}"
        )),
        Err(streamdeck_update::PowerShellError::Failed {
            status,
            stdout,
            stderr,
        }) => Err(format!(
            "shortcut/registry setup failed ({status}): {}{}",
            stderr.trim(),
            if stdout.trim().is_empty() {
                String::new()
            } else {
                format!(" / {}", stdout.trim())
            }
        )),
        Err(streamdeck_update::PowerShellError::Unsupported) => {
            Err("PowerShell is only available on Windows".to_owned())
        }
    }
}
