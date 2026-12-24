//! Shared GitHub release lookup, version comparison, and PowerShell helpers
//! for the `StreamDeck` updaters and installer.
//!
//! Both the Windows client shell and the native server app check the same
//! GitHub releases, enforce the same asset URL allowlist, compare versions
//! identically, and run PowerShell the same way. Keeping these rules in one
//! crate prevents drift between the two updaters.

mod powershell;
mod release;
mod version;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
pub use macos::install_macos_dmg_update;
pub use powershell::{PowerShellError, ps_quote, run_powershell, spawn_powershell};
pub use release::{
    LatestRelease, LatestReleaseCheck, LatestVersionInfo, RELEASES_DOWNLOAD_BASE, ReleaseAsset,
    allowed_asset_url, asset_url, checksums_url, fetch_latest_release,
    fetch_latest_release_conditional, fetch_latest_version_public,
};
pub use version::{at_least, is_newer, is_valid_version, normalize_version};
