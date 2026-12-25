//! QUIC-over-UDP transport for StreamDeck v2.
//!
//! All application traffic travels over QUIC (UDP), with TLS 1.3, certificate
//! pinning, ordered streams, and built-in loss recovery. This crate wraps
//! `quinn`/`rustls` and the protocol's length-prefixed JSON frames; session
//! authentication and RPC dispatch live in the server and client-core crates.
//!
//! # Layers
//!
//! * [`ClientEndpoint`] (feature `client`) — pinned client connections.
//! * [`ServerIdentity`] (feature `server`) — persistent self-signed TLS
//!   identity (certificate, PKCS#8 key, SHA-256 fingerprint).
//! * [`ServerEndpoint`] (feature `server`) — ALPN-enforcing QUIC listener.
//! * [`write_frame`] / [`read_frame`] — bounded length-prefixed JSON framing on
//!   any QUIC stream.
//! * [`open_control_stream`] / [`accept_control_stream`] and
//!   [`open_event_stream`] / [`accept_event_stream`] — the two stream roles of
//!   the protocol, with priority helpers.
//!
//! The `streamdeck-protocol` crate owns the wire schema, the 256 KiB frame
//! bound ([`streamdeck_protocol::MAX_FRAME_BYTES`]), and the ALPN string
//! ([`streamdeck_protocol::ALPN`]). The `quinn` crate is re-exported so
//! consumers can name `Connection`/`SendStream`/`RecvStream` without adding a
//! second direct dependency.
//!
//! # Trust model
//!
//! Servers use self-signed ECDSA certificates generated once by `rcgen`. The
//! client does not consult a CA; it accepts a server only when the SHA-256
//! fingerprint of the presented certificate equals the fingerprint pinned from
//! mDNS TXT (or stored after pairing). The TLS 1.3 handshake signature is
//! still verified with the certificate's public key. Pairing and bearer-token
//! authentication are application-layer concerns handled by the server and
//! client-core crates.
//!
//! # Runtime
//!
//! Endpoint construction requires an active Tokio runtime, because `quinn`
//! uses the ambient Tokio reactor (`tauri::async_runtime` is Tokio in the
//! Tauri shell). Framing helpers are runtime-agnostic beyond the QUIC types.
//!
//! The `client` feature exposes [`ClientEndpoint`], whose documentation
//! contains a complete connect-and-frame example. The `server` feature exposes
//! [`ServerIdentity`] and [`ServerEndpoint`]. With neither feature the crate
//! still provides framing and transport tuning for tests and tooling.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(clippy::module_name_repetitions)]
// "StreamDeck", "QUIC", "TLS" etc. are product/protocol names, not code items.
#![allow(clippy::doc_markdown)]

#[cfg(feature = "client")]
mod client;
mod config;
mod error;
mod framing;
#[cfg(feature = "server")]
mod identity;
#[cfg(feature = "server")]
mod server;

pub use config::{
    CONNECT_TIMEOUT, KEEP_ALIVE_INTERVAL, MAX_CONCURRENT_BIDI_STREAMS, MAX_CONCURRENT_UNI_STREAMS,
    MAX_IDLE_TIMEOUT, PRIORITY_BULK, PRIORITY_CONTROL, PRIORITY_EVENT,
};
pub use error::TransportError;
pub use framing::{
    accept_control_stream, accept_event_stream, open_control_stream, open_event_stream, read_frame,
    set_stream_priority, write_frame,
};
pub use quinn;

/// Protocol version negotiated during the QUIC/TLS handshake, if supported.
///
/// The ALPN is the authoritative choice for the connection session. Callers
/// must use this value for the `Hello.protocol_version` exchange and for
/// version-specific serialization; mDNS may list both legacy and current
/// protocol advertisements for the same server.
#[must_use]
pub fn negotiated_protocol_version(connection: &quinn::Connection) -> Option<u16> {
    let protocol = connection
        .handshake_data()?
        .downcast::<quinn::crypto::rustls::HandshakeData>()
        .ok()?
        .protocol?;
    streamdeck_protocol::protocol_version_for_alpn(&protocol)
}

#[cfg(feature = "client")]
pub use client::ClientEndpoint;
#[cfg(feature = "server")]
pub use identity::{IDENTITY_CERT_FILE, IDENTITY_KEY_FILE, IDENTITY_META_FILE, ServerIdentity};
#[cfg(feature = "server")]
pub use server::{ServerEndpoint, ServerOptions};
