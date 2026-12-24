//! macOS-native release transport and DMG self-update helpers.
//!
//! GitHub is queried and assets are downloaded with `/usr/bin/curl`. DMGs are
//! verified with `/usr/bin/shasum` and `/usr/bin/hdiutil`, staged with
//! `/usr/bin/ditto`, and replaced by a small detached shell helper after the
//! running app exits. Windows continues to use the PowerShell installer.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::allowed_asset_url;

const CURL: &str = "/usr/bin/curl";
const HDIUTIL: &str = "/usr/bin/hdiutil";
const DITTO: &str = "/usr/bin/ditto";
const SHASUM: &str = "/usr/bin/shasum";
const PLIST_BUDDY: &str = "/usr/libexec/PlistBuddy";

/// Query the effective URL of GitHub's `/releases/latest` redirect with curl.
pub(crate) fn fetch_latest_version_location(url: &str, user_agent: &str) -> Result<String, String> {
    let output = Command::new(CURL)
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "25",
            "--user-agent",
            user_agent,
            "--output",
            "/dev/null",
            "--write-out",
            "%{url_effective}",
        ])
        .arg(url)
        .output()
        .map_err(|error| format!("Could not run curl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "curl could not fetch the latest release: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let location = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if location.is_empty() {
        return Err("curl returned no latest-release URL".to_owned());
    }
    Ok(location)
}

/// Download a release checksum file into memory.
fn curl_text(url: &str, user_agent: &str) -> Result<String, String> {
    let output = Command::new(CURL)
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--max-time",
            "25",
            "--user-agent",
            user_agent,
        ])
        .arg(url)
        .output()
        .map_err(|error| format!("Could not run curl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "curl could not fetch the update checksum: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn curl_download(url: &str, destination: &Path, user_agent: &str) -> Result<(), String> {
    let output = Command::new(CURL)
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--max-time",
            "900",
            "--user-agent",
            user_agent,
        ])
        .arg("--output")
        .arg(destination)
        .arg(url)
        .output()
        .map_err(|error| format!("Could not run curl: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Could not download the macOS update: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn parse_sha256_checksum(text: &str, filename: &str) -> Result<String, String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if parts.next() != Some(filename) {
            continue;
        }
        if hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Ok(hash.to_ascii_lowercase());
        }
    }
    Err(format!(
        "The release checksum file has no valid SHA-256 entry for {filename}"
    ))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let output = Command::new(SHASUM)
        .args(["-a", "256"])
        .arg(path)
        .output()
        .map_err(|error| format!("Could not run shasum: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "Could not hash the downloaded update: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .map(|hash| hash.to_ascii_lowercase())
        .filter(|hash| hash.len() == 64)
        .ok_or_else(|| "shasum returned an unexpected digest".to_owned())
}

fn run_checked(program: &str, args: &[&str], what: &str) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("Could not {what}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Could not {what}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn plist_value(plist: &Path, key: &str) -> Result<String, String> {
    let output = Command::new(PLIST_BUDDY)
        .arg("-c")
        .arg(format!("Print :{key}"))
        .arg(plist)
        .output()
        .map_err(|error| format!("Could not read the app metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!("Could not read {key} from the app bundle"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn validate_app(app: &Path, bundle_id: &str, version: &str) -> Result<(), String> {
    let info = app.join("Contents/Info.plist");
    let actual_id = plist_value(&info, "CFBundleIdentifier")?;
    if actual_id != bundle_id {
        return Err(format!(
            "Downloaded app has unexpected bundle identifier {actual_id}"
        ));
    }
    let actual_version = plist_value(&info, "CFBundleShortVersionString")?;
    if actual_version != version {
        return Err(format!(
            "Downloaded app has version {actual_version}, expected {version}"
        ));
    }
    Ok(())
}

fn current_app_bundle() -> Result<PathBuf, String> {
    let executable =
        env::current_exe().map_err(|error| format!("Could not locate the running app: {error}"))?;
    executable
        .ancestors()
        .find(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        })
        .map(Path::to_path_buf)
        .ok_or_else(|| "The updater only works when launched from a .app bundle".to_owned())
}

struct Mount {
    path: PathBuf,
}

impl Drop for Mount {
    fn drop(&mut self) {
        let _ = Command::new(HDIUTIL)
            .args(["detach", "-quiet"])
            .arg(&self.path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Download, verify, stage, replace and relaunch this app from a macOS DMG.
///
/// `preserve_paths` are relative paths inside the currently installed app
/// bundle that must be copied into the replacement (for example the server's
/// bundled `Contents/MacOS/server.toml` and `Contents/scripts`).
///
/// # Errors
///
/// Returns an error when the download or checksum is invalid, the DMG cannot
/// be mounted, the app metadata does not match, or the replacement helper
/// cannot be started.
#[allow(clippy::too_many_arguments)]
pub fn install_macos_dmg_update(
    bundle_id: &str,
    version: &str,
    app_name: &str,
    dmg_name: &str,
    dmg_url: &str,
    checksum_url: &str,
    user_agent: &str,
    preserve_paths: &[&str],
    relaunch_args: &[String],
) -> Result<(), String> {
    if !allowed_asset_url(dmg_url) || !allowed_asset_url(checksum_url) {
        return Err("The macOS update asset URL is not an allowed release URL".to_owned());
    }
    let current_app = current_app_bundle()?;
    if current_app.file_name().and_then(|name| name.to_str()) != Some(app_name) {
        return Err("The installed app name does not match the macOS update".to_owned());
    }
    validate_app(&current_app, bundle_id, env!("CARGO_PKG_VERSION"))?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Could not read the clock: {error}"))?
        .as_nanos();
    let temp = env::temp_dir().join(format!(
        "streamdeck-macos-update-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir(&temp).map_err(|error| {
        format!(
            "Could not create the update directory {}: {error}",
            temp.display()
        )
    })?;
    let mut cleanup = TempDir {
        path: temp,
        keep: false,
    };
    let temp = cleanup.path.clone();

    let checksum_text = curl_text(checksum_url, user_agent)?;
    let expected_hash = parse_sha256_checksum(&checksum_text, dmg_name)?;
    let dmg_path = temp.join(dmg_name);
    curl_download(dmg_url, &dmg_path, user_agent)?;
    let actual_hash = sha256_file(&dmg_path)?;
    if actual_hash != expected_hash {
        return Err("The downloaded macOS update failed SHA-256 verification".to_owned());
    }
    let dmg_text = dmg_path.to_string_lossy().into_owned();
    run_checked(HDIUTIL, &["verify", &dmg_text], "verify the update DMG")?;

    let mount_path = temp.join("mount");
    fs::create_dir(&mount_path)
        .map_err(|error| format!("Could not create the update mount point: {error}"))?;
    let mount_text = mount_path.to_string_lossy().into_owned();
    run_checked(
        HDIUTIL,
        &[
            "attach",
            "-nobrowse",
            "-readonly",
            "-mountpoint",
            &mount_text,
            &dmg_text,
        ],
        "mount the macOS update DMG",
    )?;
    let mount = Mount {
        path: mount_path.clone(),
    };

    let mounted_app = mount_path.join(app_name);
    validate_app(&mounted_app, bundle_id, version)?;
    let staged_app = temp.join(app_name);
    let mounted_text = mounted_app.to_string_lossy().into_owned();
    let staged_text = staged_app.to_string_lossy().into_owned();
    run_checked(DITTO, &[&mounted_text, &staged_text], "copy the new app")?;
    for relative in preserve_paths {
        let source = current_app.join(relative);
        if !source.exists() {
            continue;
        }
        let destination = staged_app.join(relative);
        if destination.is_dir() {
            fs::remove_dir_all(&destination)
                .map_err(|error| format!("Could not replace preserved directory: {error}"))?;
        } else if destination.exists() {
            fs::remove_file(&destination)
                .map_err(|error| format!("Could not replace preserved file: {error}"))?;
        }
        let source_text = source.to_string_lossy().into_owned();
        let destination_text = destination.to_string_lossy().into_owned();
        run_checked(
            DITTO,
            &[&source_text, &destination_text],
            "preserve app data",
        )?;
    }
    drop(mount);

    let install_parent = current_app
        .parent()
        .ok_or_else(|| "The installed app has no parent directory".to_owned())?;
    let probe = install_parent.join(format!(".streamdeck-update-probe-{}", std::process::id()));
    fs::write(&probe, b"")
        .map_err(|error| format!("The app cannot update its installation directory: {error}"))?;
    let _ = fs::remove_file(&probe);

    let backup = install_parent.join(format!("{}.update-old-{}", app_name, std::process::id()));
    let mut open_command = String::from("/usr/bin/open -a ");
    open_command.push_str(&shell_quote(&current_app.to_string_lossy()));
    if !relaunch_args.is_empty() {
        open_command.push_str(" --args");
        for argument in relaunch_args {
            open_command.push(' ');
            open_command.push_str(&shell_quote(argument));
        }
    }
    let script = format!(
        "#!/bin/sh\n\
         set -u\n\
         i=0\n\
         while kill -0 {pid} 2>/dev/null; do\n\
           i=$((i+1))\n\
           [ \"$i\" -lt 300 ] || exit 1\n\
           sleep 0.2\n\
         done\n\
         /bin/rm -rf {backup}\n\
         if ! /bin/mv {install} {backup}; then exit 1; fi\n\
         if ! /bin/mv {staged} {install}; then\n\
           /bin/mv {backup} {install}\n\
           exit 1\n\
         fi\n\
         if ! {open_command}; then\n\
           /bin/mv {install} {staged}\n\
           /bin/mv {backup} {install}\n\
           exit 1\n\
         fi\n\
         /bin/rm -rf {backup} {temp}\n",
        pid = std::process::id(),
        backup = shell_quote(&backup.to_string_lossy()),
        install = shell_quote(&current_app.to_string_lossy()),
        staged = shell_quote(&staged_app.to_string_lossy()),
        open_command = open_command,
        temp = shell_quote(&temp.to_string_lossy()),
    );
    let script_path = temp.join("apply-update.sh");
    fs::write(&script_path, script)
        .map_err(|error| format!("Could not write the macOS update helper: {error}"))?;
    let mut permissions = fs::metadata(&script_path)
        .map_err(|error| format!("Could not inspect the macOS update helper: {error}"))?
        .permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o700);
    fs::set_permissions(&script_path, permissions)
        .map_err(|error| format!("Could not mark the macOS update helper executable: {error}"))?;

    let mut helper = Command::new("/bin/sh");
    helper
        .arg(&script_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    helper
        .spawn()
        .map_err(|error| format!("Could not start the macOS update helper: {error}"))?;
    cleanup.keep = true;
    Ok(())
}

struct TempDir {
    path: PathBuf,
    keep: bool,
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_dmg_checksum_sidecar() {
        let hash = "a".repeat(64);
        let text = format!("{hash}  StreamDeck-0.4.29-macos-universal.dmg\n");
        assert_eq!(
            parse_sha256_checksum(&text, "StreamDeck-0.4.29-macos-universal.dmg"),
            Ok(hash)
        );
        assert!(parse_sha256_checksum(&text, "different.dmg").is_err());
        assert!(parse_sha256_checksum("not-a-checksum", "different.dmg").is_err());
    }

    #[test]
    fn quotes_paths_for_the_update_helper() {
        assert_eq!(
            shell_quote("/Applications/StreamDeck Server.app"),
            "'/Applications/StreamDeck Server.app'"
        );
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }
}
