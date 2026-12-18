//! Client endpoint binding/rebinding tests (client feature).

#![cfg(feature = "client")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

use streamdeck_transport::{ClientEndpoint, TransportError};

#[test]
fn endpoint_requires_a_tokio_runtime() {
    // This is a synchronous test thread: no Tokio runtime is active.
    match ClientEndpoint::new() {
        Err(TransportError::NoTokioRuntime) => {}
        other => panic!("expected NoTokioRuntime, got {other:?}"),
    }
}

#[tokio::test]
async fn new_binds_ipv4_wildcard_ephemeral() {
    let endpoint = ClientEndpoint::new().expect("bind client endpoint");
    let addr = endpoint.local_addr().expect("local addr");
    assert!(addr.is_ipv4(), "default endpoint should be IPv4");
    assert_eq!(addr.ip(), Ipv4Addr::UNSPECIFIED);
    assert_ne!(addr.port(), 0, "an ephemeral port should be assigned");
    endpoint.close(0, b"done");
    endpoint.wait_idle().await;
}

#[tokio::test]
async fn bind_loopback_and_rebind_after_network_change() {
    let endpoint = ClientEndpoint::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .expect("bind loopback endpoint");
    let first = endpoint.local_addr().expect("local addr");
    assert_eq!(first.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(first.port(), 0);

    // Simulate an Android network change: a fresh UDP socket is handed to the
    // endpoint so QUIC can migrate to the new local address.
    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("new socket");
    let expected = socket.local_addr().expect("socket addr");
    endpoint.rebind(socket).expect("rebind endpoint");
    assert_eq!(endpoint.local_addr().expect("rebound addr"), expected);
    assert_ne!(first.port(), expected.port());

    endpoint.close(0, b"done");
    endpoint.wait_idle().await;
}
