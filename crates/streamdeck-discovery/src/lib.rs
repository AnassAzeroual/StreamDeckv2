//! mDNS advertisement and browsing for StreamDeck v2.
//!
//! Discovery uses DNS-SD service type `_streamdeck._udp.local.` (UDP because
//! application traffic is QUIC over UDP). The protocol-level identity, naming
//! helpers, and TXT schema live in [`streamdeck_protocol::discovery`]; this
//! crate adds the runtime layer on top of `mdns-sd`:
//!
//! * [`Advertiser`] — publish a server, keep its TXT metadata up to date, and
//!   shut down gracefully. Addresses are auto-managed, so a LAN IP change is
//!   re-announced by `mdns-sd` without restarting the server.
//! * [`Browser`] — discover servers, resolve them into [`DiscoveredServer`]
//!   values, surface incompatible protocol versions as
//!   [`DiscoveryEvent::Incompatible`], and expose [`Browser::verify`] to flush
//!   a stale cached address after a failed connection.
//!
//! Both sides are deliberately small and runtime-friendly: the advertiser uses
//! its own OS thread for the `mdns-sd` monitor, while the browser's forwarding
//! task runs on the caller's Tokio runtime (Tauri's `async_runtime` is Tokio).
//!
//! # Android
//!
//! Raw multicast sockets need a Wi-Fi `MulticastLock` held by the app (see the
//! platform notes in `docs/research/transport-and-discovery.md`). Pass
//! `BrowserConfig::with_wifi_only(true)` on Android to restrict mDNS to
//! Wi-Fi/Ethernet IPv4 station interfaces and avoid cellular/VPN/p2p noise.
//!
//! # Example
//!
//! ```no_run
//! # async fn demo() -> Result<(), streamdeck_discovery::DiscoveryError> {
//! use streamdeck_discovery::{Browser, BrowserConfig, DiscoveryEvent};
//!
//! let (browser, mut events) = Browser::start(BrowserConfig::new())?;
//! while let Some(event) = events.recv().await {
//!     match event {
//!         DiscoveryEvent::Resolved(server) => {
//!             println!("{} at {:?}:{}", server.txt.name, server.addresses, server.port);
//!         }
//!         DiscoveryEvent::Removed { fullname, .. } => println!("removed {fullname}"),
//!         DiscoveryEvent::Incompatible { fullname, reason, .. } => {
//!             println!("incompatible {fullname}: {reason}");
//!         }
//!         DiscoveryEvent::Error { message } => eprintln!("discovery: {message}"),
//!     }
//! }
//! browser.shutdown().await?;
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(clippy::module_name_repetitions)]
// "StreamDeck", "Android", "Wi-Fi" etc. are product/platform names, not code.
#![allow(clippy::doc_markdown)]

mod advertise;
mod browse;
mod error;
mod util;

pub use advertise::{
    Advertiser, AdvertiserStatus, DEFAULT_HOST_TTL_SECS, DEFAULT_OTHER_TTL_SECS, DiscoveryOptions,
};
pub use browse::{
    Browser, BrowserConfig, DISCOVERY_EVENT_BUFFER, DiscoveredServer, DiscoveryEvent,
    VERIFY_TIMEOUT,
};
pub use error::DiscoveryError;
