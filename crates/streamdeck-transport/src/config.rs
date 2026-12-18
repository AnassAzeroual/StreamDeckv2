//! Shared transport tuning and QUIC configuration helpers.
//!
//! The values mirror the design in `docs/research/transport-and-discovery.md`:
//! a 5 s keep-alive, a 15 s idle timeout, and bounded stream counts. Interactive
//! control traffic is small and latency-sensitive; bulk transfers are expected
//! to use explicitly de-prioritized streams.

use std::{sync::Arc, time::Duration};

use quinn::{IdleTimeout, TransportConfig};
use rustls::crypto::CryptoProvider;

use crate::TransportError;

/// Interval between QUIC keep-alive probes on an idle connection.
///
/// Keeps NAT mappings alive and lets the peer distinguish a quiet link from a
/// dead one well before [`MAX_IDLE_TIMEOUT`].
pub const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(5);

/// Maximum time without any packet before a connection is considered dead.
pub const MAX_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

/// Maximum number of concurrent bidirectional streams per connection.
///
/// The control stream uses one; the bound leaves headroom for future request
/// streams while capping server-side allocation.
pub const MAX_CONCURRENT_BIDI_STREAMS: u32 = 16;

/// Maximum number of concurrent unidirectional streams per connection.
///
/// The event stream uses one; the rest are reserved for future bulk transfers.
pub const MAX_CONCURRENT_UNI_STREAMS: u32 = 16;

/// Timeout for the initial QUIC/TLS handshake.
///
/// A LAN handshake takes a single round trip; 5 s is generous enough for a
/// busy Wi-Fi network and short enough to fail over to another resolved
/// address promptly.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Stream priority for the bidirectional control stream (higher is sent first).
pub const PRIORITY_CONTROL: i32 = 1;

/// Stream priority for the server-initiated event stream.
pub const PRIORITY_EVENT: i32 = 0;

/// Stream priority suggested for bulk (profile/asset) transfers.
///
/// Bulk streams are sent after interactive control and event traffic.
pub const PRIORITY_BULK: i32 = -1;

/// Process-wide `ring` crypto provider.
///
/// `ring` is chosen deliberately over `aws-lc-rs`: it cross-compiles to Android
/// with the NDK's clang toolchain and needs no CMake/NASM build step. rustls
/// deprecates this constructor only because `ring` has no post-quantum KEM; for
/// a LAN remote-control channel protected by a pinned certificate and a
/// pairing token, that trade-off is acceptable.
#[allow(deprecated)]
pub(crate) fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Build the QUIC transport configuration shared by both endpoints.
///
/// `keep_alive` and `idle_timeout` are exposed so the server can honor
/// `[network] keepalive_secs` / `idle_timeout_secs` from its configuration
/// file; [`KEEP_ALIVE_INTERVAL`] and [`MAX_IDLE_TIMEOUT`] are the defaults.
pub(crate) fn transport_config(
    keep_alive: Duration,
    idle_timeout: Duration,
) -> Result<TransportConfig, TransportError> {
    if keep_alive.is_zero() {
        return Err(TransportError::Config(
            "keep-alive interval must be greater than zero".into(),
        ));
    }
    if idle_timeout.is_zero() {
        return Err(TransportError::Config(
            "idle timeout must be greater than zero".into(),
        ));
    }
    let idle = IdleTimeout::try_from(idle_timeout)
        .map_err(|err| TransportError::Config(err.to_string()))?;
    let mut config = TransportConfig::default();
    config.max_concurrent_bidi_streams(MAX_CONCURRENT_BIDI_STREAMS.into());
    config.max_concurrent_uni_streams(MAX_CONCURRENT_UNI_STREAMS.into());
    config.keep_alive_interval(Some(keep_alive));
    config.max_idle_timeout(Some(idle));
    // QUIC datagrams are not used by the application protocol; release the
    // per-connection receive buffer instead of reserving it.
    config.datagram_receive_buffer_size(None);
    Ok(config)
}
