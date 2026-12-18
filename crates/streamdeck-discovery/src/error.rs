//! Error taxonomy for mDNS discovery.

use thiserror::Error;

/// Anything that can go wrong while advertising or browsing StreamDeck servers.
#[derive(Debug, Error)]
pub enum DiscoveryError {
    /// The underlying `mdns-sd` daemon rejected a command or failed to start.
    #[error("mDNS error: {0}")]
    Mdns(#[from] mdns_sd::Error),
    /// The QUIC/mDNS port must be non-zero; the SRV record carries the real
    /// listener port.
    #[error("invalid discovery port {0}: port 0 cannot be advertised")]
    InvalidPort(u16),
    /// A TTL was outside the range accepted by `mdns-sd` (10 s ..= 2^31-1 s).
    #[error("{field} TTL {value} s is outside the allowed range {min}..={max} s")]
    InvalidTtl {
        /// Name of the offending option field.
        field: &'static str,
        /// The rejected value.
        value: u32,
        /// Minimum accepted TTL in seconds.
        min: u32,
        /// Maximum accepted TTL in seconds.
        max: u32,
    },
    /// [`crate::Advertiser::update`] was called with a different server ID.
    /// Changing identity requires a new advertisement so clients cannot
    /// accidentally pair across identities.
    #[error("cannot republish an advertisement with a different server id")]
    ServerIdMismatch,
    /// The handle has been shut down and can no longer issue commands.
    #[error("discovery handle has been shut down")]
    Shutdown,
    /// A browser was created outside a Tokio runtime.
    ///
    /// `Browser::start` spawns a Tokio task that forwards mDNS events; create
    /// and keep the browser inside the application's Tokio context (Tauri's
    /// `async_runtime` is Tokio).
    #[error("no Tokio runtime is active; create the browser from within a Tokio context")]
    NoTokioRuntime,
}
