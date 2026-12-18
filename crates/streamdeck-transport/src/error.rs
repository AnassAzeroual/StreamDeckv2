//! Error taxonomy for the QUIC/TLS transport crate.
//!
//! Errors are intentionally explicit so callers can distinguish a failed
//! handshake (retry another address or server) from a protocol violation
//! (close the connection) and from local configuration/identity problems.

use std::time::Duration;

use streamdeck_protocol::{FrameError, ServerId};
use thiserror::Error;

/// Anything that can go wrong while creating, connecting, or framing traffic
/// on the StreamDeck v2 QUIC transport.
#[derive(Debug, Error)]
pub enum TransportError {
    /// Operating-system I/O error (socket bind, identity file access, ...).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Error reported by rustls while building a TLS configuration.
    #[error("TLS error: {0}")]
    Tls(#[from] rustls::Error),
    /// A rustls configuration could not be converted into a QUIC-compatible one.
    #[error("TLS configuration error: {0}")]
    TlsConfig(String),
    /// Invalid transport tuning or a QUIC configuration error.
    #[error("QUIC configuration error: {0}")]
    Config(String),
    /// The endpoint refused to start a new connection.
    #[error("QUIC connect error: {0}")]
    Connect(#[from] quinn::ConnectError),
    /// The connection failed or was closed.
    #[error("QUIC connection error: {0}")]
    Connection(#[from] quinn::ConnectionError),
    /// Writing to a stream failed.
    #[error("QUIC write error: {0}")]
    Write(#[from] quinn::WriteError),
    /// Reading from a stream failed.
    #[error("QUIC read error: {0}")]
    Read(#[from] quinn::ReadError),
    /// The stream was already finished or reset.
    #[error("QUIC stream closed: {0}")]
    ClosedStream(#[from] quinn::ClosedStream),
    /// A frame violated the protocol framing rules or could not be serialized.
    #[error("frame error: {0}")]
    Frame(#[from] FrameError),
    /// The peer finished a stream in the middle of a frame.
    #[error("truncated frame: expected {expected} bytes, got {actual}")]
    TruncatedFrame {
        /// Number of bytes the frame required.
        expected: usize,
        /// Number of bytes actually received before EOF.
        actual: usize,
    },
    /// The listener endpoint has been closed; no further connections can be
    /// accepted.
    #[error("server endpoint is closed")]
    EndpointClosed,
    /// The TLS handshake completed without the StreamDeck ALPN. The server
    /// closes such connections instead of speaking the application protocol.
    #[error("negotiated ALPN does not match the StreamDeck protocol")]
    AlpnMismatch,
    /// The QUIC/TLS handshake did not complete within [`crate::CONNECT_TIMEOUT`].
    #[error("connection handshake timed out after {0:?}")]
    ConnectTimeout(Duration),
    /// A Tokio runtime was required but none is active on the current thread.
    ///
    /// `quinn::Endpoint::server` and `quinn::Endpoint::client` use the ambient
    /// Tokio runtime; create endpoints inside `#[tokio::main]`, a Tokio test,
    /// `tauri::async_runtime::spawn`, or another Tokio execution context.
    #[error("no Tokio runtime is active; create endpoints from within a Tokio context")]
    NoTokioRuntime,
    /// The server identity could not be loaded, persisted, or validated.
    #[error("identity error: {0}")]
    Identity(String),
    /// rcgen failed to generate a self-signed certificate.
    #[error("certificate generation error: {0}")]
    Certificate(String),
    /// The identity directory belongs to a different server ID.
    ///
    /// Identity files are deliberately not overwritten: doing so would rotate
    /// the pinned certificate and silently break every paired client. The
    /// caller must explicitly remove the identity directory to reset.
    #[error("identity directory holds an identity for {stored}, but {requested} was requested")]
    IdentityMismatch {
        /// Server ID recorded in the identity metadata.
        stored: ServerId,
        /// Server ID that was requested.
        requested: ServerId,
    },
}
