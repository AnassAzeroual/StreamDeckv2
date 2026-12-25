//! Server-side QUIC listener.
//!
//! [`ServerEndpoint::bind`] wraps a [`ServerIdentity`] in a TLS 1.3
//! configuration with ALPN [`streamdeck_protocol::ALPN`] and binds a QUIC
//! listener. [`ServerEndpoint::accept`] yields fully handshaken connections and
//! rejects peers that did not negotiate the StreamDeck ALPN.
//!
//! The listener binds a concrete socket address; for predictable firewall rules
//! the server should bind `0.0.0.0:<port>` (IPv4 wildcard) so the socket
//! survives LAN IP changes. The mDNS advertiser publishes the actual port.

use std::{fmt, net::SocketAddr, sync::Arc, time::Duration};

use quinn::crypto::rustls::QuicServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use streamdeck_protocol::{SUPPORTED_ALPNS, protocol_version_for_alpn};

use crate::TransportError;
use crate::config::{KEEP_ALIVE_INTERVAL, MAX_IDLE_TIMEOUT, ring_provider, transport_config};
use crate::identity::ServerIdentity;

/// Per-endpoint transport tuning for [`ServerEndpoint::bind_with`].
///
/// The defaults mirror [`KEEP_ALIVE_INTERVAL`] (5 s) and [`MAX_IDLE_TIMEOUT`]
/// (15 s). The server crate maps its `[network] keepalive_secs` and
/// `idle_timeout_secs` settings onto this struct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerOptions {
    /// Interval between QUIC keep-alive probes on an idle connection.
    pub keepalive: Duration,
    /// Maximum idle time before a connection is considered dead.
    pub idle_timeout: Duration,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            keepalive: KEEP_ALIVE_INTERVAL,
            idle_timeout: MAX_IDLE_TIMEOUT,
        }
    }
}

impl ServerOptions {
    /// Construct explicit keep-alive and idle-timeout settings.
    #[must_use]
    pub const fn new(keepalive: Duration, idle_timeout: Duration) -> Self {
        Self {
            keepalive,
            idle_timeout,
        }
    }
}

/// A listening QUIC endpoint for the StreamDeck server.
///
/// The endpoint is cheap to share behind an `Arc`: `accept` takes `&self` and
/// can be called from a single accept loop task while accepted connections are
/// handled on separate tasks.
pub struct ServerEndpoint {
    endpoint: quinn::Endpoint,
}

impl fmt::Debug for ServerEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerEndpoint")
            .field("local_addr", &self.endpoint.local_addr().ok())
            .finish_non_exhaustive()
    }
}

impl ServerEndpoint {
    /// Bind a TLS 1.3 / QUIC listener using `identity`.
    ///
    /// The ALPN list contains every version in
    /// [`streamdeck_protocol::SUPPORTED_ALPNS`]. The transport uses the default
    /// keep-alive/idle settings ([`KEEP_ALIVE_INTERVAL`], [`MAX_IDLE_TIMEOUT`]);
    /// use [`Self::bind_with`] to override them.
    ///
    /// # Errors
    ///
    /// * [`TransportError::NoTokioRuntime`] if called outside a Tokio context.
    /// * [`TransportError::Tls`] / [`TransportError::TlsConfig`] if the stored
    ///   certificate and key cannot form a QUIC-compatible TLS configuration.
    /// * [`TransportError::Io`] if the socket cannot be bound (for example the
    ///   port is already in use).
    pub fn bind(bind_addr: SocketAddr, identity: &ServerIdentity) -> Result<Self, TransportError> {
        Self::bind_with(bind_addr, identity, ServerOptions::default())
    }

    /// Bind a listener with explicit keep-alive and idle-timeout settings.
    ///
    /// This is [`Self::bind`] with the transport tuning taken from `options`
    /// (for example the server's `[network]` configuration). Both durations
    /// must be greater than zero; the idle timeout must fit a QUIC `VarInt`.
    ///
    /// # Errors
    ///
    /// Same as [`Self::bind`], plus [`TransportError::Config`] for a zero or
    /// out-of-range duration.
    pub fn bind_with(
        bind_addr: SocketAddr,
        identity: &ServerIdentity,
        options: ServerOptions,
    ) -> Result<Self, TransportError> {
        if tokio::runtime::Handle::try_current().is_err() {
            return Err(TransportError::NoTokioRuntime);
        }

        let mut tls = rustls::ServerConfig::builder_with_provider(ring_provider())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(identity.cert_der().to_vec())],
                PrivateKeyDer::from(PrivatePkcs8KeyDer::from(identity.key_der().to_vec())),
            )?;
        tls.alpn_protocols = SUPPORTED_ALPNS.iter().map(|alpn| alpn.to_vec()).collect();

        let crypto = QuicServerConfig::try_from(tls)
            .map_err(|err| TransportError::TlsConfig(err.to_string()))?;
        let mut config = quinn::ServerConfig::with_crypto(Arc::new(crypto));
        config.transport = Arc::new(transport_config(options.keepalive, options.idle_timeout)?);

        let endpoint = quinn::Endpoint::server(config, bind_addr)?;
        Ok(Self { endpoint })
    }

    /// Wait for the next client connection and complete its handshake.
    ///
    /// Failed handshakes (for example a client that rejects the server
    /// certificate, or an aborted TLS handshake) are returned as
    /// [`TransportError::Connection`]; a server accept loop should log and
    /// continue on those errors. A peer that completes TLS without negotiating
    /// a supported StreamDeck ALPN is absent is closed and reported as
    /// [`TransportError::AlpnMismatch`].
    ///
    /// # Errors
    ///
    /// * [`TransportError::EndpointClosed`] once the endpoint is closed.
    /// * [`TransportError::Connection`] for per-connection handshake failures.
    /// * [`TransportError::AlpnMismatch`] if the peer did not negotiate the
    ///   StreamDeck ALPN (the connection is closed before returning).
    pub async fn accept(&self) -> Result<quinn::Connection, TransportError> {
        let incoming = self
            .endpoint
            .accept()
            .await
            .ok_or(TransportError::EndpointClosed)?;
        let connection = incoming.await?;

        let negotiated = connection
            .handshake_data()
            .and_then(|data| data.downcast::<quinn::crypto::rustls::HandshakeData>().ok())
            .and_then(|data| data.protocol);
        if negotiated
            .as_deref()
            .and_then(protocol_version_for_alpn)
            .is_none()
        {
            connection.close(0u32.into(), b"alpn mismatch");
            return Err(TransportError::AlpnMismatch);
        }

        Ok(connection)
    }

    /// Address the listener is actually bound to.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::Io`] if the local address cannot be read.
    pub fn local_addr(&self) -> Result<SocketAddr, TransportError> {
        Ok(self.endpoint.local_addr()?)
    }

    /// Close the endpoint, sending `CONNECTION_CLOSE` to all open connections.
    ///
    /// `error_code` is the application error code carried on the wire; `reason`
    /// is a short human-readable byte string. Currently accepted connections
    /// are closed, and [`Self::accept`] starts returning
    /// [`TransportError::EndpointClosed`].
    pub fn close(&self, error_code: u32, reason: &[u8]) {
        self.endpoint.close(error_code.into(), reason);
    }

    /// Wait until all connections have finished closing.
    pub async fn wait_idle(&self) {
        self.endpoint.wait_idle().await;
    }
}
