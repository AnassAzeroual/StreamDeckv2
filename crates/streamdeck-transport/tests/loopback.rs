//! End-to-end loopback tests over real QUIC on 127.0.0.1.
//!
//! These tests exercise the pinned TLS handshake, control/event stream helpers,
//! framed request/reply exchange, clean EOF, and malformed/oversized frames.
//! They need both the `client` and `server` features:
//! `cargo test -p streamdeck-transport --features client,server`.

#![cfg(all(feature = "client", feature = "server"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    future::Future,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use streamdeck_protocol::{
    ClientRequest, ErrorCode, FrameError, MAX_FRAME_BYTES, PROTOCOL_VERSION, ReplyFrame,
    RequestFrame, RequestId, RpcError, ServerEvent, ServerId, ServerReply, ShutdownReason,
};
use streamdeck_transport::quinn::Connection;
use streamdeck_transport::{
    ClientEndpoint, ServerEndpoint, ServerIdentity, TransportError, accept_control_stream,
    accept_event_stream, negotiated_protocol_version, open_control_stream, open_event_stream,
    read_frame, write_frame,
};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "streamdeck-transport-loopback-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

struct TestServer {
    addr: SocketAddr,
    server_id: ServerId,
    fingerprint: streamdeck_protocol::CertificateFingerprint,
    task: tokio::task::JoinHandle<()>,
    dir: PathBuf,
}

impl TestServer {
    fn shutdown(self) {
        self.task.abort();
        cleanup(&self.dir);
    }
}

/// Start a server on an ephemeral loopback port and run `handler` for each
/// accepted connection. Handshake failures (for example a bad client pin) are
/// ignored so the accept loop keeps running.
fn spawn_server<F, Fut>(tag: &str, handler: F) -> TestServer
where
    F: Fn(Connection) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let dir = temp_dir(tag);
    let server_id = ServerId::new();
    let identity = ServerIdentity::load_or_generate(&dir, server_id).expect("server identity");
    let fingerprint = identity.fingerprint();
    let endpoint = ServerEndpoint::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), &identity)
        .expect("bind server endpoint");
    let addr = endpoint.local_addr().expect("server local addr");
    let handler = Arc::new(handler);

    let task = tokio::spawn(async move {
        loop {
            match endpoint.accept().await {
                Ok(conn) => {
                    let handler = Arc::clone(&handler);
                    tokio::spawn(async move { handler(conn).await });
                }
                Err(TransportError::EndpointClosed) => break,
                Err(err) => {
                    // A rejected handshake (wrong pin, wrong ALPN, aborted
                    // client) must not stop the listener.
                    eprintln!("loopback accept error (ignored): {err}");
                }
            }
        }
    });

    TestServer {
        addr,
        server_id,
        fingerprint,
        task,
        dir,
    }
}

fn flipped(
    fingerprint: streamdeck_protocol::CertificateFingerprint,
) -> streamdeck_protocol::CertificateFingerprint {
    let mut bytes = *fingerprint.as_bytes();
    bytes[0] ^= 0xff;
    streamdeck_protocol::CertificateFingerprint::from_bytes(bytes)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pinned_handshake_rejects_wrong_pin_and_echoes_frames() {
    let handler = |conn: Connection| async move {
        let Ok((mut send, mut recv)) = accept_control_stream(&conn).await else {
            return;
        };
        while let Ok(Some(request)) = read_frame::<RequestFrame>(&mut recv).await {
            let reply = ReplyFrame {
                id: request.id,
                reply: ServerReply::Error {
                    error: RpcError::new(ErrorCode::InvalidRequest, "loopback echo"),
                },
            };
            if write_frame(&mut send, &reply).await.is_err() {
                break;
            }
        }
        let _ = send.finish();
        let _ = conn.closed().await;
    };
    let server = spawn_server("echo", handler);
    let client = ClientEndpoint::new().expect("client endpoint");

    // A wrong pin must fail the handshake.
    let wrong = client
        .connect(server.addr, server.server_id, flipped(server.fingerprint))
        .await;
    assert!(wrong.is_err(), "a wrong certificate pin must be rejected");

    // The same endpoint (and the server's accept loop) must still work with the
    // pinned fingerprint.
    let conn = tokio::time::timeout(
        Duration::from_secs(5),
        client.connect(server.addr, server.server_id, server.fingerprint),
    )
    .await
    .expect("connect timeout")
    .expect("pinned handshake");

    let (mut send, mut recv) = open_control_stream(&conn).await.expect("control stream");
    let request = RequestFrame {
        id: RequestId::new(),
        request: ClientRequest::Ping { nonce: 7 },
    };
    write_frame(&mut send, &request)
        .await
        .expect("write request");
    let reply: ReplyFrame = read_frame(&mut recv)
        .await
        .expect("read reply")
        .expect("a reply frame");
    assert_eq!(reply.id, request.id);
    assert_eq!(
        reply.reply,
        ServerReply::Error {
            error: RpcError::new(ErrorCode::InvalidRequest, "loopback echo")
        }
    );

    send.finish().expect("finish control stream");
    conn.close(0u32.into(), b"done");
    client.wait_idle().await;
    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn server_accepts_both_legacy_and_current_alpn() {
    let server = spawn_server("both-alpn", |conn: Connection| async move {
        let _ = conn.closed().await;
    });
    let client = ClientEndpoint::new().expect("client endpoint");

    let legacy = client
        .connect_with_protocol(server.addr, server.server_id, server.fingerprint, 6)
        .await
        .expect("legacy ALPN handshake");
    assert_eq!(negotiated_protocol_version(&legacy), Some(6));
    legacy.close(0u32.into(), b"done");

    let current = client
        .connect(server.addr, server.server_id, server.fingerprint)
        .await
        .expect("current ALPN handshake");
    assert_eq!(
        negotiated_protocol_version(&current),
        Some(PROTOCOL_VERSION)
    );
    current.close(0u32.into(), b"done");

    client.wait_idle().await;
    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn event_stream_delivers_ordered_frames_and_clean_eof() {
    let handler = |conn: Connection| async move {
        let Ok(mut events) = open_event_stream(&conn).await else {
            return;
        };
        let event = ServerEvent::ServerShutdown {
            reason: ShutdownReason::ShuttingDown,
            retry_after_ms: Some(250),
        };
        if write_frame(&mut events, &event).await.is_ok() {
            let _ = events.finish();
        }
        let _ = conn.closed().await;
    };
    let server = spawn_server("events", handler);
    let client = ClientEndpoint::new().expect("client endpoint");
    let conn = tokio::time::timeout(
        Duration::from_secs(5),
        client.connect(server.addr, server.server_id, server.fingerprint),
    )
    .await
    .expect("connect timeout")
    .expect("pinned handshake");

    let mut events = accept_event_stream(&conn).await.expect("event stream");
    let event: ServerEvent = read_frame(&mut events)
        .await
        .expect("read event")
        .expect("an event frame");
    assert_eq!(
        event,
        ServerEvent::ServerShutdown {
            reason: ShutdownReason::ShuttingDown,
            retry_after_ms: Some(250),
        }
    );
    // The server finished the stream: the next read is a clean EOF.
    assert!(
        read_frame::<ServerEvent>(&mut events)
            .await
            .expect("clean eof")
            .is_none()
    );

    conn.close(0u32.into(), b"done");
    client.wait_idle().await;
    server.shutdown();
}

/// Write raw bytes (possibly an invalid frame) and return what the server's
/// `read_frame::<RequestFrame>` observed.
async fn raw_roundtrip(
    client: &ClientEndpoint,
    server: &TestServer,
    receiver: &mut tokio::sync::mpsc::UnboundedReceiver<
        Result<Option<RequestFrame>, TransportError>,
    >,
    bytes: &[u8],
) -> Result<Option<RequestFrame>, TransportError> {
    let conn = client
        .connect(server.addr, server.server_id, server.fingerprint)
        .await
        .expect("connect");
    let (mut send, _recv) = conn.open_bi().await.expect("open bi");
    if !bytes.is_empty() {
        send.write_all(bytes).await.expect("write raw bytes");
    }
    send.finish().expect("finish");
    let outcome = tokio::time::timeout(Duration::from_secs(5), receiver.recv())
        .await
        .expect("raw roundtrip timed out")
        .expect("server dropped the outcome channel");
    conn.close(0u32.into(), b"done");
    outcome
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn framing_handles_clean_eof_truncation_and_malformed_input() {
    let (tx, mut rx) =
        tokio::sync::mpsc::unbounded_channel::<Result<Option<RequestFrame>, TransportError>>();
    let tx = Arc::new(tx);
    let handler = move |conn: Connection| {
        let tx = Arc::clone(&tx);
        async move {
            let Ok((_send, mut recv)) = accept_control_stream(&conn).await else {
                return;
            };
            let outcome = read_frame::<RequestFrame>(&mut recv).await;
            let _ = tx.send(outcome);
        }
    };
    let server = spawn_server("framing", handler);
    let client = ClientEndpoint::new().expect("client endpoint");

    // 1. Clean EOF at a frame boundary -> Ok(None).
    let outcome = raw_roundtrip(&client, &server, &mut rx, &[]).await;
    assert!(matches!(outcome, Ok(None)), "clean EOF: {outcome:?}");

    // 2. EOF in the middle of the 4-byte prefix -> TruncatedFrame.
    let outcome = raw_roundtrip(&client, &server, &mut rx, &[0x00, 0x01]).await;
    assert!(
        matches!(
            outcome,
            Err(TransportError::TruncatedFrame {
                expected: 4,
                actual: 2
            })
        ),
        "truncated prefix: {outcome:?}"
    );

    // 3. Zero declared length -> protocol EmptyPayload error.
    let outcome = raw_roundtrip(&client, &server, &mut rx, &[0, 0, 0, 0]).await;
    assert!(
        matches!(
            outcome,
            Err(TransportError::Frame(FrameError::EmptyPayload))
        ),
        "empty payload: {outcome:?}"
    );

    // 4. Declared length above MAX_FRAME_BYTES -> rejected before allocation.
    let oversized = u32::try_from(MAX_FRAME_BYTES + 1).expect("fits u32");
    let outcome = raw_roundtrip(&client, &server, &mut rx, &oversized.to_be_bytes()).await;
    assert!(
        matches!(
            outcome,
            Err(TransportError::Frame(FrameError::TooLarge { len, max }))
                if len == MAX_FRAME_BYTES + 1 && max == MAX_FRAME_BYTES
        ),
        "oversized frame: {outcome:?}"
    );

    // 5. Well-sized but invalid JSON payload -> Json error.
    let mut malformed = 4u32.to_be_bytes().to_vec();
    malformed.extend_from_slice(b"{bad");
    let outcome = raw_roundtrip(&client, &server, &mut rx, &malformed).await;
    assert!(
        matches!(outcome, Err(TransportError::Frame(FrameError::Json(_)))),
        "malformed json: {outcome:?}"
    );

    // 6. A valid frame still round-trips through the same framing path.
    let frame = RequestFrame {
        id: RequestId::new(),
        request: ClientRequest::Ping { nonce: 42 },
    };
    let encoded = streamdeck_protocol::wire::encode_frame(&frame).expect("encode frame");
    let outcome = raw_roundtrip(&client, &server, &mut rx, &encoded).await;
    match outcome {
        Ok(Some(got)) => assert_eq!(got, frame),
        other => panic!("valid frame: {other:?}"),
    }

    server.shutdown();
}
