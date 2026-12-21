//! GitHub release metadata lookup and asset URL validation.
//!
//! Release data is fetched through the built-in Windows PowerShell (see
//! [`crate::run_powershell`]) so neither client nor server app needs an
//! HTTP/TLS stack; every updater uses the same release endpoint, parsing,
//! version validation, and asset allowlist.

use crate::{is_valid_version, normalize_version, ps_quote, run_powershell};

/// GitHub API endpoint for the latest public release.
const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest";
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
    let script = CHECK_SCRIPT
        .replace("__URL__", &ps_quote(LATEST_RELEASE_URL))
        .replace("__USER_AGENT__", &ps_quote(user_agent));
    let output = run_powershell(&script, &[]).map_err(|error| error.to_string())?;
    parse_latest_release(&output)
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
$r = Invoke-RestMethod -Uri __URL__ -Headers $headers;
$assets = @($r.assets | ForEach-Object { @{ name = $_.name; url = $_.browser_download_url } });
@{ tag = $r.tag_name; html = $r.html_url; name = $r.name; assets = $assets } | ConvertTo-Json -Depth 5 -Compress
";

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
