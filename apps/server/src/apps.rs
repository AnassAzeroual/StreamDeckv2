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

use streamdeck_protocol::{InstalledApplication, MAX_APP_ICON_CHARS, MAX_APP_ICON_TOTAL_CHARS};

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
    static REFRESH: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    if let Some(apps) = cached_applications() {
        return apps;
    }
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
    let mut icon_chars = 0usize;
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
        let icon = sanitize_icon(app.icon.as_deref(), &mut icon_chars);
        let key = format!("{}\u{1f}{}", name.to_lowercase(), path.to_lowercase());
        if seen.insert(key) {
            out.push(InstalledApplication {
                name,
                path,
                args,
                icon,
            });
        }
        if out.len() >= MAX_APPLICATIONS {
            break;
        }
    }
    out.sort_by_key(|app| app.name.to_lowercase());
    out
}

/// Keep only bounded PNG data URLs; drop malformed, oversized or over-budget
/// icons (clients fall back to a monogram, so an icon is never required).
fn sanitize_icon(raw: Option<&str>, total_chars: &mut usize) -> Option<String> {
    let value = raw?.trim();
    if !value.starts_with("data:image/png;base64,") {
        return None;
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_graphic() || byte == b'=' || byte == b' ')
    {
        return None;
    }
    let chars = value.chars().count();
    if chars <= "data:image/png;base64,".len()
        || chars > MAX_APP_ICON_CHARS
        || total_chars.saturating_add(chars) > MAX_APP_ICON_TOTAL_CHARS
    {
        return None;
    }
    *total_chars += chars;
    Some(value.to_owned())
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
Add-Type -AssemblyName System.Drawing
$iconSource = @"
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;

public static class AppIconExtractor {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  private struct SHFILEINFO {
    public IntPtr hIcon;
    public int iIcon;
    public uint dwAttributes;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string szDisplayName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string szTypeName;
  }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  private static extern IntPtr SHGetFileInfo(string pszPath, uint dwFileAttributes, ref SHFILEINFO psfi, uint cbFileInfo, uint uFlags);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  private static extern IntPtr SHGetFileInfo(IntPtr pidl, uint dwFileAttributes, ref SHFILEINFO psfi, uint cbFileInfo, uint uFlags);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  private static extern int SHParseDisplayName(string pszName, IntPtr pbc, out IntPtr ppidl, uint sfgaoIn, out uint psfgaoOut);
  [DllImport("shell32.dll")]
  private static extern int SHGetImageList(int iImageList, ref Guid riid, out IImageList ppv);
  [DllImport("user32.dll")]
  private static extern bool DestroyIcon(IntPtr hIcon);
  [DllImport("ole32.dll")]
  private static extern void CoTaskMemFree(IntPtr pv);

  [ComImport, Guid("46EB5926-582E-4017-9FDF-E8998DAA0950"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  private interface IImageList {
    [PreserveSig] int Add(IntPtr hbmImage, IntPtr hbmMask, ref int pi);
    [PreserveSig] int ReplaceIcon(int i, IntPtr hicon, ref int pi);
    [PreserveSig] int SetOverlayImage(int iImage, int iOverlay);
    [PreserveSig] int Replace(int i, IntPtr hbmImage, IntPtr hbmMask);
    [PreserveSig] int AddMasked(IntPtr hbmImage, int crMask, ref int pi);
    [PreserveSig] int Draw(IntPtr pimldp);
    [PreserveSig] int Remove(int i);
    [PreserveSig] int GetIcon(int i, int flags, out IntPtr picon);
  }

  private const uint SHGFI_SYSICONINDEX = 0x4000;
  private const uint SHGFI_PIDL = 0x8;
  private const int ILD_TRANSPARENT = 1;

  private static Icon ExtractByIndex(string path, string shellPath) {
    SHFILEINFO info = new SHFILEINFO();
    int index = -1;
    if (!String.IsNullOrEmpty(shellPath)) {
      IntPtr pidl;
      uint attrs;
      if (SHParseDisplayName(shellPath, IntPtr.Zero, out pidl, 0, out attrs) == 0 && pidl != IntPtr.Zero) {
        SHGetFileInfo(pidl, 0, ref info, (uint)Marshal.SizeOf(typeof(SHFILEINFO)), SHGFI_PIDL | SHGFI_SYSICONINDEX);
        CoTaskMemFree(pidl);
        index = info.iIcon;
      }
    } else {
      SHGetFileInfo(path, 0, ref info, (uint)Marshal.SizeOf(typeof(SHFILEINFO)), SHGFI_SYSICONINDEX);
      index = info.iIcon;
    }
    if (index < 0) return null;
    Guid iid = new Guid("46EB5926-582E-4017-9FDF-E8998DAA0950");
    int[] sizes = new int[] { 4, 2 };
    foreach (int size in sizes) {
      IImageList list;
      if (SHGetImageList(size, ref iid, out list) == 0 && list != null) {
        IntPtr hIcon;
        if (list.GetIcon(index, ILD_TRANSPARENT, out hIcon) == 0 && hIcon != IntPtr.Zero) {
          try { return (Icon)Icon.FromHandle(hIcon).Clone(); } finally { DestroyIcon(hIcon); }
        }
      }
    }
    return null;
  }

  public static string Extract(string path, string shellPath) {
    try {
      Icon icon = ExtractByIndex(path, shellPath);
      if (icon == null && !String.IsNullOrEmpty(path) && File.Exists(path)) {
        icon = Icon.ExtractAssociatedIcon(path);
      }
      if (icon == null) return "";
      using (icon) {
        using (Bitmap bmp = new Bitmap(64, 64, PixelFormat.Format32bppArgb)) {
          using (Graphics g = Graphics.FromImage(bmp)) {
            g.Clear(Color.Transparent);
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.SmoothingMode = SmoothingMode.HighQuality;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.DrawIcon(icon, new Rectangle(0, 0, 64, 64));
          }
          using (MemoryStream ms = new MemoryStream()) {
            bmp.Save(ms, ImageFormat.Png);
            return "data:image/png;base64," + Convert.ToBase64String(ms.ToArray());
          }
        }
      }
    } catch { return ""; }
  }
}
"@
Add-Type -TypeDefinition $iconSource -ReferencedAssemblies System.Drawing
function Get-AppIcon([string]$target, [string]$shellPath) {
  try { return [AppIconExtractor]::Extract($target, $shellPath) } catch { return '' }
}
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
          $items.Add([pscustomobject]@{ name=$name; path=$target; args=''; icon=(Get-AppIcon $target '') })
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
  $appArgs = 'shell:AppsFolder\' + $appId
  $items.Add([pscustomobject]@{ name=$name; path='explorer.exe'; args=$appArgs; icon=(Get-AppIcon '' $appArgs) })
}
$items | Sort-Object name | ForEach-Object { "$($_.name)`t$($_.path)`t$($_.args)`t$($_.icon)" }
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
        // name \t path \t args \t icon (icon optional; base64 contains no tabs)
        let mut parts = line.splitn(4, '\t');
        let Some(name) = parts.next() else { continue };
        let Some(path) = parts.next() else { continue };
        let args_field = parts.next().unwrap_or_default();
        let icon_field = parts.next();
        let args = args_field
            .split('\t')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let name = name.trim();
        let path = path.trim();
        if name.is_empty() || path.is_empty() {
            continue;
        }
        let icon = icon_field
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        out.push(InstalledApplication {
            name: name.to_owned(),
            path: path.to_owned(),
            args,
            icon,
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
        icon: None,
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
// macOS: .app bundles (launched via `/usr/bin/open -a` by the system executor).
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
const MACOS_ICON_SCRIPT: &str = r#"
ObjC.import('AppKit');
function run(argv) {
  var out = [];
  var size = 64;
  for (var i = 0; i < argv.length; i++) {
    try {
      var src = $.NSWorkspace.sharedWorkspace.iconForFile(argv[i]);
      if (!src) { out.push(''); continue; }
      var img = $.NSImage.alloc.initWithSize($.NSMakeSize(size, size));
      if (typeof img.lockFocus === 'function') { img.lockFocus(); } else { img.lockFocus; }
      src.drawInRectFromRectOperationFraction($.NSMakeRect(0, 0, size, size), $.NSMakeRect(0, 0, 0, 0), $.NSCompositingOperationCopy, 1.0);
      if (typeof img.unlockFocus === 'function') { img.unlockFocus(); } else { img.unlockFocus; }
      var tiff = img.TIFFRepresentation;
      var rep = $.NSBitmapImageRep.imageRepWithData(tiff);
      var png = rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $({}));
      out.push('data:image/png;base64,' + ObjC.unwrap(png.base64EncodedStringWithOptions(0)));
    } catch (e) { out.push(''); }
  }
  return JSON.stringify(out);
}
"#;

/// Best-effort batch icon extraction for `.app` bundles (64×64 PNG data URLs).
/// Returns an empty/None entry per input when AppKit/osascript is unavailable.
#[cfg(target_os = "macos")]
fn macos_icon_data_urls(paths: &[String]) -> Vec<Option<String>> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut command = std::process::Command::new("/usr/bin/osascript");
    command.args(["-l", "JavaScript", "-e", MACOS_ICON_SCRIPT, "--"]);
    command.args(paths);
    let Ok(output) = command.output() else {
        return vec![None; paths.len()];
    };
    if !output.status.success() {
        return vec![None; paths.len()];
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let Ok(values) = serde_json::from_str::<Vec<String>>(text.trim()) else {
        return vec![None; paths.len()];
    };
    if values.len() != paths.len() {
        return vec![None; paths.len()];
    }
    values
        .into_iter()
        .map(|value| (!value.is_empty()).then_some(value))
        .collect()
}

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
        macos_scan_applications(&dir, 3, &mut apps);
    }
    let paths: Vec<String> = apps.iter().map(|app| app.path.clone()).collect();
    let icons = macos_icon_data_urls(&paths);
    if icons.len() == apps.len() {
        for (app, icon) in apps.iter_mut().zip(icons) {
            app.icon = icon;
        }
    }
    apps
}

/// Find `.app` bundles in the standard application roots, including nested
/// folders such as `/System/Applications/Utilities`. Bundle internals and
/// hidden/symlinked folders are deliberately not traversed.
#[cfg(target_os = "macos")]
fn macos_scan_applications(
    dir: &std::path::Path,
    remaining_depth: u8,
    apps: &mut Vec<InstalledApplication>,
) {
    if remaining_depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let path = entry.path();
        let is_bundle = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
        if is_bundle {
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            apps.push(InstalledApplication {
                name: name.to_owned(),
                path: path.to_string_lossy().into_owned(),
                args: Vec::new(),
                icon: None,
            });
        } else if !entry.file_name().to_string_lossy().starts_with('.') {
            macos_scan_applications(&path, remaining_depth - 1, apps);
        }
    }
}

/// Add a single known application path (used to seed tests without touching
/// the OS enumeration).
#[cfg(test)]
fn entry(name: &str, path: &str, args: &[&str]) -> InstalledApplication {
    InstalledApplication {
        name: name.to_owned(),
        path: path.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        icon: None,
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
        // Legacy 3-column output stays readable (icon defaults to None).
        let legacy = parse_tab_lines(
            "Notepad\tC:\\Windows\\notepad.exe\t\nCalculator\texplorer.exe\tshell:AppsFolder\\calc!App\n",
        );
        assert_eq!(legacy.len(), 2);
        assert_eq!(legacy[0].path, "C:\\Windows\\notepad.exe");
        assert_eq!(legacy[1].args, vec!["shell:AppsFolder\\calc!App"]);
        assert_eq!(legacy[0].icon, None);

        let icon = "data:image/png;base64,AAAA";
        let with_icons = parse_tab_lines(&format!(
            "Notepad\tC:\\Windows\\notepad.exe\t\t{icon}\nCalculator\texplorer.exe\tshell:AppsFolder\\calc!App\t{icon}\n"
        ));
        assert_eq!(with_icons.len(), 2);
        assert_eq!(with_icons[0].icon.as_deref(), Some(icon));
        assert_eq!(with_icons[1].icon.as_deref(), Some(icon));
        assert_eq!(with_icons[1].args, vec!["shell:AppsFolder\\calc!App"]);
    }

    #[test]
    fn clean_keeps_only_bounded_png_icons() {
        let mut valid = entry("Valid", "C:\\Apps\\valid.exe", &[]);
        valid.icon = Some("data:image/png;base64,AAAA".to_owned());
        let mut bad_prefix = entry("Bad Prefix", "C:\\Apps\\bad.exe", &[]);
        bad_prefix.icon = Some("javascript:alert(1)".to_owned());
        let mut empty_icon = entry("Empty", "C:\\Apps\\empty.exe", &[]);
        empty_icon.icon = Some("data:image/png;base64,".to_owned());
        let mut too_large = entry("Huge", "C:\\Apps\\huge.exe", &[]);
        too_large.icon = Some(format!(
            "data:image/png;base64,{}",
            "A".repeat(MAX_APP_ICON_CHARS)
        ));

        let apps = clean(vec![valid, bad_prefix, empty_icon, too_large]);
        let by_name = |name: &str| apps.iter().find(|app| app.name == name).unwrap();
        assert_eq!(
            by_name("Valid").icon.as_deref(),
            Some("data:image/png;base64,AAAA")
        );
        assert_eq!(by_name("Bad Prefix").icon, None);
        assert_eq!(by_name("Empty").icon, None);
        assert_eq!(by_name("Huge").icon, None);
    }

    #[test]
    fn icon_budget_drops_icons_beyond_the_total_cap() {
        let mut total = 0usize;
        let per_icon = MAX_APP_ICON_CHARS;
        let icon = format!("data:image/png;base64,{}", "A".repeat(per_icon - 22));
        assert_eq!(icon.chars().count(), per_icon);
        let accepted = MAX_APP_ICON_TOTAL_CHARS / per_icon;
        for _ in 0..accepted {
            assert_eq!(
                sanitize_icon(Some(&icon), &mut total).as_deref(),
                Some(icon.as_str())
            );
        }
        assert_eq!(sanitize_icon(Some(&icon), &mut total), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_scan_finds_nested_and_uppercase_apps_without_entering_bundles() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("streamdeck-apps-{}-{stamp}", std::process::id()));
        let fixtures = [
            "Calculator.app",
            "Calculator.app/Contents/Nested.app",
            "Utilities/Terminal.app",
            "Vendor/Product/Editor.APP",
            ".Hidden/Secret.app",
        ];
        for fixture in fixtures {
            std::fs::create_dir_all(root.join(fixture)).expect("create app fixture");
        }
        std::fs::write(root.join("NotAnApp.txt"), b"").expect("create non-app file");

        let mut scanned = Vec::new();
        macos_scan_applications(&root, 3, &mut scanned);
        let mut names: Vec<&str> = scanned.iter().map(|app| app.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Calculator", "Editor", "Terminal"]);
        assert!(scanned.iter().all(|app| {
            app.args.is_empty()
                && std::path::Path::new(&app.path)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        }));

        std::fs::remove_dir_all(root).expect("clean app fixtures");
    }
}
