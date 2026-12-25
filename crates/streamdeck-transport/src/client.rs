//! Client-side QUIC endpoint with certificate pinning.
//!
//! The client never relies on a public CA: the server certificate is
//! self-signed and authenticated by comparing the SHA-256 fingerprint of its
//! DER encoding with the value pinned from mDNS TXT (or local storage). The
//! custom rustls verifier performs the TLS 1.3 handshake-signature checks with
//! the server certificate's public key, so the pin is the sole trust anchor.
//!
//! Endpoints bind IPv4 `0.0.0.0:0` by default. Pass an IPv6 local address to
//! [`ClientEndpoint::bind`] when connecting to IPv6 peers.

use std::{
    fmt,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::Arc,
};

use quinn::crypto::rustls::QuicClientConfig;
use rustls::{
    DigitallySignedStruct, Error as TlsError, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::CryptoProvider,
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use sha2::{Digest, Sha256};
use streamdeck_protocol::{
    CertificateFingerprint, SUPPORTED_ALPNS, ServerId, alpn_for_protocol_version, tls_server_name,
};

use crate::TransportError;
use crate::config::{
    CONNECT_TIMEOUT, KEEP_ALIVE_INTERVAL, MAX_IDLE_TIMEOUT, ring_provider, transport_config,
};

/// Verifies that the server presents exactly the pinned certificate.
///
/// The certificate chain is deliberately not evaluated: StreamDeck servers use
/// self-signed certificates and authenticate by fingerprint pinning. The TLS
/// handshake signature is still verified with the certificate's public key so
/// that possession of the private key is required.
struct PinnedServerCert {
    expected: CertificateFingerprint,
    provider: Arc<CryptoProvider>,
}

impl fmt::Debug for PinnedServerCert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The crypto provider is shared machinery; only the pin is meaningful.
        f.debug_struct("PinnedServerCert")
            .field("expected", &self.expected)
            .finish_non_exhaustive()
    }
}

impl ServerCertVerifier for PinnedServerCert {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let digest: [u8; CertificateFingerprint::LEN] = Sha256::digest(end_entity.as_ref()).into();
        let actual = CertificateFingerprint::from_bytes(digest);
        if actual == self.expected {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(TlsError::General(
                "server certificate fingerprint does not match the pinned fingerprint".into(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// A client QUIC endpoint that pins server certificates by fingerprint.
///
/// Create one endpoint per client process and open many connections with
/// [`ClientEndpoint::connect`]. The endpoint carries no default client
/// configuration because every connection builds a verifier for the expected
/// server fingerprint.
///
/// # Example
///
/// ```no_run
/// # async fn demo() -> Result<(), streamdeck_transport::TransportError> {
/// use std::net::SocketAddr;
/// use streamdeck_protocol::{CertificateFingerprint, ServerId};
/// use streamdeck_transport::ClientEndpoint;
///
/// let endpoint = ClientEndpoint::new()?;
/// let server_id = ServerId::new();
/// let fingerprint = CertificateFingerprint::from_bytes([0u8; 32]);
/// let addr = SocketAddr::from(([192, 168, 1, 20], 41920));
/// let conn = endpoint.connect(addr, server_id, fingerprint).await?;
/// let (mut send, mut recv) = streamdeck_transport::open_control_stream(&conn).await?;
/// // write_frame(&mut send, &request).await?;
/// // let _reply: Option<ReplyFrame> = read_frame(&mut recv).await?;
/// # let _ = (&mut send, &mut recv);
/// # Ok(())
/// # }
/// ```
pub struct ClientEndpoint {
    endpoint: quinn::Endpoint,
}

impl fmt::Debug for ClientEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientEndpoint")
            .field("local_addr", &self.endpoint.local_addr().ok())
            .finish_non_exhaustive()
    }
}

impl ClientEndpoint {
    /// Bind an IPv4 wildcard endpoint (`0.0.0.0:0`).
    ///
    /// This is the right choice for the primary IPv4 LAN use case: the OS
    /// chooses an ephemeral port and the endpoint can reach any IPv4 server.
    ///
    /// # Errors
    ///
    /// * [`TransportError::NoTokioRuntime`] if called outside a Tokio context.
    /// * [`TransportError::Io`] if the UDP socket cannot be created.
    pub fn new() -> Result<Self, TransportError> {
        Self::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)))
    }

    /// Bind a client endpoint to a specific local address.
    ///
    /// Use `0.0.0.0:0` for IPv4, or `[::]:0` for a dual-stack socket that can
    /// also reach IPv6 peers. The endpoint's address family determines which
    /// server addresses are reachable: an IPv4-only endpoint rejects IPv6
    /// destinations with [`quinn::ConnectError::InvalidRemoteAddress`].
    ///
    /// # Errors
    ///
    /// * [`TransportError::NoTokioRuntime`] if called outside a Tokio context.
    /// * [`TransportError::Io`] if the UDP socket cannot be bound.
    pub fn bind(local_addr: SocketAddr) -> Result<Self, TransportError> {
        if tokio::runtime::Handle::try_current().is_err() {
            return Err(TransportError::NoTokioRuntime);
        }
        let endpoint = quinn::Endpoint::client(local_addr)?;
        Ok(Self { endpoint })
    }

    /// Connect to `addr` and authenticate the server by its pinned certificate.
    ///
    /// The TLS SNI is derived from `server_id` (`<uuid>.streamdeck.local`), the
    /// ALPN offers every supported version, and the server certificate is accepted only if its
    /// SHA-256 fingerprint equals `expected_fingerprint`. Store the fingerprint
    /// from the first pairing and require the same value on every later
    /// connection; a mismatch is treated as an identity change.
    ///
    /// # Errors
    ///
    /// * [`TransportError::Connect`] if the endpoint refuses the destination
    ///   (for example an IPv6 address on an IPv4-only endpoint).
    /// * [`TransportError::ConnectTimeout`] if the handshake exceeds
    ///   [`CONNECT_TIMEOUT`] (an unreachable address, or a peer that never
    ///   answers).
    /// * [`TransportError::Connection`] if the handshake fails, including a
    ///   certificate fingerprint mismatch. Treat this as "try the next resolved
    ///   address or server" rather than a fatal error.
    pub async fn connect(
        &self,
        addr: SocketAddr,
        server_id: ServerId,
        expected_fingerprint: CertificateFingerprint,
    ) -> Result<quinn::Connection, TransportError> {
        self.connect_with_alpn_offers(addr, server_id, expected_fingerprint, &SUPPORTED_ALPNS)
            .await
    }

    /// Connect while offering only one supported protocol's ALPN.
    ///
    /// Useful for compatibility tests and a controlled fallback to an older
    /// peer. Production callers should normally use [`Self::connect`], which
    /// offers the full negotiated window.
    ///
    /// # Errors
    ///
    /// Same as [`Self::connect`], plus [`TransportError::Config`] when
    /// `protocol_version` is outside [`streamdeck_protocol::SUPPORTED_PROTOCOL_VERSIONS`].
    pub async fn connect_with_protocol(
        &self,
        addr: SocketAddr,
        server_id: ServerId,
        expected_fingerprint: CertificateFingerprint,
        protocol_version: u16,
    ) -> Result<quinn::Connection, TransportError> {
        let Some(alpn) = alpn_for_protocol_version(protocol_version) else {
            return Err(TransportError::Config(format!(
                "protocol version {protocol_version} is not supported"
            )));
        };
        self.connect_with_alpn_offers(addr, server_id, expected_fingerprint, &[alpn])
            .await
    }

    async fn connect_with_alpn_offers(
        &self,
        addr: SocketAddr,
        server_id: ServerId,
        expected_fingerprint: CertificateFingerprint,
        alpns: &[&[u8]],
    ) -> Result<quinn::Connection, TransportError> {
        let provider = ring_provider();
        let verifier = Arc::new(PinnedServerCert {
            expected: expected_fingerprint,
            provider: provider.clone(),
        });
        let mut tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        tls.alpn_protocols = alpns.iter().map(|alpn| alpn.to_vec()).collect();

        let crypto = QuicClientConfig::try_from(tls)
            .map_err(|err| TransportError::TlsConfig(err.to_string()))?;
        let mut config = quinn::ClientConfig::new(Arc::new(crypto));
        config.transport_config(Arc::new(transport_config(
            KEEP_ALIVE_INTERVAL,
            MAX_IDLE_TIMEOUT,
        )?));

        let sni = tls_server_name(server_id);
        let connecting = self.endpoint.connect_with(config, addr, &sni)?;
        match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
            Ok(Ok(connection)) => Ok(connection),
            Ok(Err(err)) => Err(TransportError::Connection(err)),
            Err(_) => Err(TransportError::ConnectTimeout(CONNECT_TIMEOUT)),
        }
    }

    /// Local address the client socket is bound to.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::Io`] if the local address cannot be read.
    pub fn local_addr(&self) -> Result<SocketAddr, TransportError> {
        Ok(self.endpoint.local_addr()?)
    }

    /// Replace the underlying UDP socket after a network change.
    ///
    /// Intended for Android: when the phone switches Wi-Fi networks or moves
    /// between Wi-Fi and cellular, bind a fresh `std::net::UdpSocket` to
    /// `0.0.0.0:0` and pass it here before reconnecting. QUIC may migrate
    /// existing connections to the new path; when the old path is gone it is
    /// usually simpler to close the connection and reconnect.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::Io`] if the endpoint rejects the socket
    /// (for example a socket of the wrong address family).
    pub fn rebind(&self, socket: UdpSocket) -> Result<(), TransportError> {
        self.endpoint.rebind(socket)?;
        Ok(())
    }

    /// Close the endpoint, sending `CONNECTION_CLOSE` to all open connections.
    pub fn close(&self, error_code: u32, reason: &[u8]) {
        self.endpoint.close(error_code.into(), reason);
    }

    /// Wait until all connections have finished closing.
    pub async fn wait_idle(&self) {
        self.endpoint.wait_idle().await;
    }
}
