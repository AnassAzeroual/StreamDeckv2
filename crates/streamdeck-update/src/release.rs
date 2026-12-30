//! GitHub release metadata lookup and asset URL validation.
//!
//! Release data is fetched through the built-in Windows PowerShell or the
//! macOS system curl. Both paths feed the same parsing, version validation and
//! asset allowlist.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::{is_valid_version, normalize_version, ps_quote, run_powershell};

/// GitHub API endpoint for the latest public release.
const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest";
/// Public redirect page for the latest release.
const LATEST_RELEASE_PAGE: &str = "https://github.com/AnassAzeroual/StreamDeckv2/releases/latest";
/// Base URL for release downloads (checksums and assets).
pub const RELEASES_DOWNLOAD_BASE: &str =
    "https://github.com/AnassAzeroual/StreamDeckv2/releases/download";
const ALLOWED_ASSET_PREFIX: &str =
    "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/";

/// One downloadable release asset advertised by GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    /// Asset file name (for example `StreamDeck-0.4.5-windows-x64-client.exe`).
    pub name: String,
    /// Download URL.
    pub url: String,
}

/// Metadata for the latest published release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestRelease {
    /// Raw release tag (for example `v0.4.5`).
    pub tag: String,
    /// Normalized version (no leading `v`).
    pub version: String,
    /// Release title, when present and non-empty.
    pub release_name: Option<String>,
    /// HTML release page URL, or empty when omitted.
    pub release_url: String,
    /// Assets attached to the release.
    pub assets: Vec<ReleaseAsset>,
}

/// Result of a conditional latest-release lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LatestReleaseCheck {
    /// GitHub returned a release body and possibly a new ETag.
    Modified {
        /// Latest release metadata.
        release: LatestRelease,
        /// ETag to send with the next check, when GitHub supplied one.
        etag: Option<String>,
    },
    /// GitHub answered `304 Not Modified` for the supplied ETag. These
    /// conditional responses do not count against the unauthenticated API quota.
    NotModified {
        /// ETag to keep using for the next conditional request.
        etag: Option<String>,
    },
}

/// Latest release found through GitHub's public `releases/latest` redirect.
///
/// This endpoint is on `github.com` rather than the rate-limited REST API, so a
/// frequently polling server app does not exhaust the IP's 60-request/hour API
/// quota needed by client checks. Asset names in this repository are
/// deterministic for a release tag, so no API response is required.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestVersionInfo {
    /// Normalized version without a leading `v` (for example `0.4.14`).
    pub version: String,
    /// Release tag as present in the redirect (for example `v0.4.14`).
    pub tag: String,
    /// Public release page URL.
    pub release_url: String,
}

impl LatestRelease {
    /// Resolve the download URL of a named asset, enforcing [`allowed_asset_url`].
    ///
    /// # Errors
    ///
    /// Returns an error when the asset is missing or its URL is outside this
    /// repository's release downloads.
    pub fn asset_url(&self, name: &str) -> Result<String, String> {
        asset_url(&self.assets, name)
    }
}

/// URL of the release checksums file (`SHA256SUMS.txt`) for `version`.
#[must_use]
pub fn checksums_url(version: &str) -> String {
    format!("{RELEASES_DOWNLOAD_BASE}/v{version}/SHA256SUMS.txt")
}

/// Look up one named asset and enforce [`allowed_asset_url`].
///
/// # Errors
///
/// Returns an error when the asset is missing or its URL is not an allowed
/// release download URL.
pub fn asset_url(assets: &[ReleaseAsset], name: &str) -> Result<String, String> {
    let url = assets
        .iter()
        .find(|asset| asset.name == name)
        .map(|asset| asset.url.as_str())
        .ok_or_else(|| format!("Release is missing asset {name}"))?;
    if !allowed_asset_url(url) {
        return Err("Release asset has an unexpected download URL".to_owned());
    }
    Ok(url.to_owned())
}

/// Only this repository's release download URLs may be installed.
#[must_use]
pub fn allowed_asset_url(url: &str) -> bool {
    url.starts_with(ALLOWED_ASSET_PREFIX)
}

/// Fetch the latest public GitHub release for this project.
///
/// `user_agent` identifies the calling product to the GitHub API (for example
/// `StreamDeck-Server-App` or `StreamDeck-Windows-Client`). A release tag that
/// is not a valid version is rejected rather than treated as up to date.
///
/// # Errors
///
/// Returns a human-readable message when PowerShell fails, the response is
/// malformed, or the tag is not a valid version.
pub fn fetch_latest_release(user_agent: &str) -> Result<LatestRelease, String> {
    match fetch_latest_release_conditional(user_agent, None)? {
        LatestReleaseCheck::Modified { release, .. } => Ok(release),
        LatestReleaseCheck::NotModified { .. } => {
            Err("GitHub returned Not Modified without a cached release".to_owned())
        }
    }
}

/// Fetch the latest release using `etag` for a conditional request.
///
/// A repeated check without a new release is answered with `304 Not Modified`;
/// GitHub does not charge those responses against the unauthenticated API
/// quota. This keeps a short polling interval (for example 20 seconds) viable.
///
/// # Errors
///
/// Returns a human-readable message when PowerShell fails, the response is
/// malformed, or the tag is not a valid version.
pub fn fetch_latest_release_conditional(
    user_agent: &str,
    etag: Option<&str>,
) -> Result<LatestReleaseCheck, String> {
    let script = CHECK_SCRIPT
        .replace("__URL__", &ps_quote(LATEST_RELEASE_URL))
        .replace("__USER_AGENT__", &ps_quote(user_agent))
        .replace("__ETAG__", &ps_quote(etag.unwrap_or("")));
    let output = run_powershell(&script, &[]).map_err(|error| error.to_string())?;
    parse_latest_release_check(&output)
}

/// Look up the latest release tag through GitHub's public redirect.
///
/// This does not use `api.github.com`, so it cannot exhaust the unauthenticated
/// REST API quota that clients need for their own release checks.
///
/// # Errors
///
/// Returns a human-readable message when PowerShell fails, the redirect is
/// missing/malformed, or the tag is not a valid version.
pub fn fetch_latest_version_public(user_agent: &str) -> Result<LatestVersionInfo, String> {
    #[cfg(windows)]
    {
        let latest_page_url = public_latest_page_url();
        let script = PUBLIC_CHECK_SCRIPT
            .replace("__URL__", &ps_quote(&latest_page_url))
            .replace("__USER_AGENT__", &ps_quote(user_agent));
        let output = run_powershell(&script, &[]).map_err(|error| error.to_string())?;
        parse_latest_version_location(&output)
    }
    #[cfg(target_os = "macos")]
    {
        let location =
            crate::macos::fetch_latest_version_location(&public_latest_page_url(), user_agent)?;
        parse_latest_version_location(&location)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (LATEST_RELEASE_PAGE, user_agent);
        Err("Automatic updates are supported on Windows and macOS only".to_owned())
    }
}

/// Public latest-release URL with a cache-busting query.
///
/// GitHub's `/releases/latest` HTML redirect can keep serving the previous tag
/// from its edge cache for several minutes after a release is published. A
/// unique query string bypasses that cached response, so update checks see a
/// new release immediately.
#[must_use]
fn public_latest_page_url() -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    format!("{LATEST_RELEASE_PAGE}?cb={stamp}")
}

fn parse_latest_version_location(location: &str) -> Result<LatestVersionInfo, String> {
    const TAG_PREFIX: &str = "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/";
    let location = location.trim();
    let tag = location
        .strip_prefix(TAG_PREFIX)
        .ok_or_else(|| "GitHub latest-release redirect has an unexpected destination".to_owned())?
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .trim();
    let version = normalize_version(tag);
    if tag.is_empty() || !is_valid_version(&version) {
        return Err("GitHub latest-release redirect has no valid version tag".to_owned());
    }
    Ok(LatestVersionInfo {
        version,
        tag: tag.to_owned(),
        release_url: format!("{TAG_PREFIX}{tag}"),
    })
}

/// Parse the conditional-check JSON (`status`, `etag`, `release`).
fn parse_latest_release_check(output: &str) -> Result<LatestReleaseCheck, String> {
    let value: serde_json::Value = serde_json::from_str(output.trim())
        .map_err(|error| format!("Invalid update response: {error}"))?;
    let status = value
        .get("status")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| "Invalid update response: missing status".to_owned())?;
    let etag = value
        .get("etag")
        .and_then(serde_json::Value::as_str)
        .filter(|etag| !etag.is_empty())
        .map(str::to_owned);
    match status {
        304 => Ok(LatestReleaseCheck::NotModified { etag }),
        200 => {
            let release_value = value
                .get("release")
                .ok_or_else(|| "Invalid update response: missing release".to_owned())?;
            let release = parse_latest_release(&release_value.to_string())?;
            Ok(LatestReleaseCheck::Modified { release, etag })
        }
        other => Err(format!("Unexpected GitHub release status {other}")),
    }
}

/// Parse the compact JSON emitted by [`CHECK_SCRIPT`].
fn parse_latest_release(output: &str) -> Result<LatestRelease, String> {
    let value: serde_json::Value = serde_json::from_str(output.trim())
        .map_err(|error| format!("Invalid update response: {error}"))?;
    let tag = value
        .get("tag")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "Update response has no release tag".to_owned())?
        .to_owned();
    let version = normalize_version(&tag);
    if !is_valid_version(&version) {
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
    let assets = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Update response has no assets".to_owned())?
        .iter()
        .filter_map(|asset| {
            Some(ReleaseAsset {
                name: asset.get("name")?.as_str()?.to_owned(),
                url: asset.get("url")?.as_str()?.to_owned(),
            })
        })
        .collect();
    Ok(LatestRelease {
        tag,
        version,
        release_name,
        release_url,
        assets,
    })
}

const CHECK_SCRIPT: &str = r"
$ErrorActionPreference = 'Stop';
$ProgressPreference = 'SilentlyContinue';
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; } catch { };
$headers = @{ 'User-Agent' = __USER_AGENT__; 'Accept' = 'application/vnd.github+json' };
$etag = __ETAG__;
if ($etag) { $headers['If-None-Match'] = $etag };
$payload = $null;
try {
  $resp = Invoke-WebRequest -Uri __URL__ -Headers $headers -UseBasicParsing;
  $etag = ($resp.Headers['ETag'] | Select-Object -First 1);
  $r = $resp.Content | ConvertFrom-Json;
  $assets = @($r.assets | ForEach-Object { @{ name = $_.name; url = $_.browser_download_url } });
  $payload = @{ status = 200; etag = $etag; release = @{ tag = $r.tag_name; html = $r.html_url; name = $r.name; assets = $assets } };
} catch {
  $response = $_.Exception.Response;
  if ($response -and [int]$response.StatusCode -eq 304) {
    $etag = ($response.Headers['ETag'] | Select-Object -First 1);
    $payload = @{ status = 304; etag = $etag };
  } else { throw }
}
$payload | ConvertTo-Json -Depth 7 -Compress
";

#[cfg(windows)]
const PUBLIC_CHECK_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop';
$ProgressPreference = 'SilentlyContinue';
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12;
$request = [System.Net.HttpWebRequest]::Create(__URL__);
$request.Method = 'GET';
$request.UserAgent = __USER_AGENT__;
$request.Accept = 'text/html,application/xhtml+xml';
$request.AllowAutoRedirect = $false;
$request.Timeout = 15000;
$response = $request.GetResponse();
$status = [int]$response.StatusCode;
$location = $response.Headers['Location'];
$response.Close();
if ($status -lt 300 -or $status -ge 400) {
  throw "Expected a GitHub latest-release redirect, got HTTP $status";
}
if ([string]::IsNullOrWhiteSpace($location)) {
  throw 'GitHub latest-release redirect has no Location header';
}
if (-not $location.StartsWith('http')) { $location = 'https://github.com' + $location }
$location
"#;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn asset_urls_must_be_release_downloads() {
        assert!(allowed_asset_url(
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.2/StreamDeck-Server-0.4.2-windows-x64.exe"
        ));
        assert!(allowed_asset_url(
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.2/StreamDeck-0.4.2-windows-x64-client.exe"
        ));
        assert!(!allowed_asset_url("https://example.com/file.exe"));
        assert!(!allowed_asset_url(
            "https://github.com/other/StreamDeckv2/releases/download/v0.4.2/file.exe"
        ));
        assert!(!allowed_asset_url(
            "https://github.com/other/repo/releases/download/v0.4.2/evil.exe"
        ));
    }

    #[test]
    fn asset_lookup_requires_name_and_allowed_url() {
        let assets = vec![
            ReleaseAsset {
                name: "good.exe".to_owned(),
                url: "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.2/good.exe".to_owned(),
            },
            ReleaseAsset {
                name: "bad.exe".to_owned(),
                url: "https://example.com/bad.exe".to_owned(),
            },
        ];
        assert!(asset_url(&assets, "good.exe").is_ok());
        assert_eq!(
            asset_url(&assets, "missing.exe"),
            Err("Release is missing asset missing.exe".to_owned())
        );
        assert_eq!(
            asset_url(&assets, "bad.exe"),
            Err("Release asset has an unexpected download URL".to_owned())
        );
    }

    #[test]
    fn checksums_url_targets_the_release_version() {
        assert_eq!(
            checksums_url("0.4.5"),
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.4.5/SHA256SUMS.txt"
        );
    }

    #[test]
    fn parse_latest_release_extracts_fields_and_assets() {
        let output = r#"{
            "tag": "v0.5.0",
            "html": "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.5.0",
            "name": "StreamDeck 0.5.0",
            "assets": [
                {"name": "StreamDeck-0.5.0-windows-x64-client.exe", "url": "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.5.0/StreamDeck-0.5.0-windows-x64-client.exe"}
            ]
        }"#;
        let release = parse_latest_release(output).expect("valid release");
        assert_eq!(release.tag, "v0.5.0");
        assert_eq!(release.version, "0.5.0");
        assert_eq!(release.release_name.as_deref(), Some("StreamDeck 0.5.0"));
        assert_eq!(
            release.release_url,
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.5.0"
        );
        assert_eq!(
            release.asset_url("StreamDeck-0.5.0-windows-x64-client.exe"),
            Ok("https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v0.5.0/StreamDeck-0.5.0-windows-x64-client.exe".to_owned())
        );
    }

    #[test]
    fn parse_latest_release_check_accepts_modified_and_not_modified() {
        let modified = r#"{
            "status": 200,
            "etag": "W/\"abc\"",
            "release": {
                "tag": "v0.4.12",
                "html": "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.12",
                "name": "StreamDeck v0.4.12",
                "assets": []
            }
        }"#;
        match parse_latest_release_check(modified).expect("modified") {
            LatestReleaseCheck::Modified { release, etag } => {
                assert_eq!(release.version, "0.4.12");
                assert_eq!(etag.as_deref(), Some("W/\"abc\""));
            }
            other => panic!("expected modified, got {other:?}"),
        }
        let not_modified = r#"{"status":304,"etag":"W/\"abc\""}"#;
        assert_eq!(
            parse_latest_release_check(not_modified).expect("not modified"),
            LatestReleaseCheck::NotModified {
                etag: Some("W/\"abc\"".to_owned())
            }
        );
        assert!(parse_latest_release_check(r#"{"status":500}"#).is_err());
        assert!(parse_latest_release_check(r#"{"status":200}"#).is_err());
        assert!(parse_latest_release_check(r#"{"etag":"x"}"#).is_err());
    }

    #[test]
    fn parse_public_redirect_accepts_only_this_projects_release_tags() {
        let parsed = parse_latest_version_location(
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.14",
        )
        .expect("valid redirect");
        assert_eq!(parsed.version, "0.4.14");
        assert_eq!(parsed.tag, "v0.4.14");
        assert_eq!(
            parsed.release_url,
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.14"
        );
        assert!(
            parse_latest_version_location("https://example.test/releases/tag/v0.4.14").is_err()
        );
        assert!(
            parse_latest_version_location(
                "https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/nope"
            )
            .is_err()
        );
    }

    #[test]
    fn public_latest_page_url_bypasses_the_redirect_cache() {
        let url = public_latest_page_url();
        assert!(
            url.starts_with("https://github.com/AnassAzeroual/StreamDeckv2/releases/latest?cb=")
        );
        assert!(
            url.split_once("?cb=")
                .is_some_and(|(_, stamp)| !stamp.is_empty())
        );
    }

    #[test]
    fn parse_latest_release_rejects_invalid_payloads() {
        let invalid_json = parse_latest_release("not json").expect_err("invalid JSON");
        assert!(
            invalid_json.starts_with("Invalid update response: "),
            "unexpected error: {invalid_json}"
        );
        assert_eq!(
            parse_latest_release("{}"),
            Err("Update response has no release tag".to_owned())
        );
        assert_eq!(
            parse_latest_release(r#"{"tag":"not-a-version","assets":[]}"#),
            Err("Release tag is not a valid version".to_owned())
        );
        assert_eq!(
            parse_latest_release(r#"{"tag":"v0.4.5"}"#),
            Err("Update response has no assets".to_owned())
        );
    }
}
