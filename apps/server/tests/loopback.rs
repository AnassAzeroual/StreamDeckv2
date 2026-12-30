//! Loopback end-to-end tests: a real QUIC server (real TLS identity, engine,
//! real script runner) with a real `streamdeck-transport` client.
//!
//! These tests load `config/server.example.toml` (all 16 demo actions and 9 demo
//! scripts), then override only the loopback/pairing settings so no fixed port
//! or mDNS multicast is required. `demo.python`, `obs.replay.save`,
//! `obs.record.toggle`, `demo.fail`, and `multi.demo` steps that do not inject
//! OS input are exercised; macro actions are covered by engine unit tests and
//! are not pressed here (they would type into the developer's desktop).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines
)]

use std::{
    net::Ipv4Addr,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use streamdeck_protocol::IconName;
use streamdeck_protocol::{
    ActionId, ClientId, ClientInfo, ClientPlatform, ClientRequest, ConcurrencyPolicy, CustomAction,
    CustomActionStep, DisplayName, ErrorCode, ExecutionOutcome, FeedbackMode, GridLayout,
    KeyAnimation, KeyBinding, PROTOCOL_VERSION, PairingMode, PairingPin, Profile, ProfileBundle,
    ProfileId, ProfileImportMode, ProfileName, ReplyFrame, RequestFrame, RequestId, RunId,
    ScriptLanguage, ServerEvent, ServerReply, SlotIndex, StateRevision, TimestampMs, WaitStyle,
};
use streamdeck_server::access::{
    DEVICE_ACCESS_FILE, DeviceAccessStore, DeviceApproval, ExpectedPlatform,
};
use streamdeck_server::config::{LoadedConfig, PairingApproval, load_config};
use streamdeck_server::runtime::{
    Presentation, RunningServer, ServeOptions, serve, serve_with_options,
};
use streamdeck_transport::{
    ClientEndpoint, accept_event_stream, open_control_stream, quinn, read_frame, write_frame,
};
use tokio_util::sync::CancellationToken;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn repo_config_path() -> PathBuf {
    // Dedicated server test fixture (kept out of the shipped config and scripts):
    // 16 fixture actions + 9 fixture scripts under tests/fixtures/demo/.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("demo")
        .join("server.toml")
}

/// Load the checked-in demo test fixture and override only what a loopback test
/// must change: bind on an ephemeral loopback port, disable mDNS, use auto
/// pairing approval, and keep logs in the per-test data dir.
fn loopback_loaded(tag: &str, pairing: PairingMode) -> LoadedConfig {
    let _ = tag;
    let mut loaded = load_config(&repo_config_path()).expect("example config must validate");
    loaded.config.network.bind = String::from("127.0.0.1");
    loaded.config.network.port = 0;
    loaded.config.discovery.enabled = false;
    loaded.config.security.pairing = pairing;
    loaded.config.security.pairing_approval = PairingApproval::Auto;
    loaded.config.security.pairing_pin_ttl_secs = 120;
    loaded.config.security.max_pairing_attempts = 5;
    loaded.config.logging.file = false;
    loaded.config.logging.script_logs = true;
    loaded.bind_addr = std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    loaded
}

fn temp_data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "streamdeck-server-loopback-{tag}-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn cleanup(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

fn android_client(client_id: ClientId) -> ClientInfo {
    ClientInfo {
        client_id,
        name: DisplayName::new("Galaxy S25 Ultra").expect("valid name"),
        platform: ClientPlatform::Android,
        app_version: "0.1.0".to_owned(),
    }
}

async fn connect(endpoint: &ClientEndpoint, server: &RunningServer) -> quinn::Connection {
    tokio::time::timeout(
        Duration::from_secs(5),
        endpoint.connect(
            server.local_addr(),
            server.server_id(),
            server.fingerprint(),
        ),
    )
    .await
    .expect("connect timed out")
    .expect("connect failed")
}

async fn send(send: &mut quinn::SendStream, request: ClientRequest) -> RequestId {
    let id = RequestId::new();
    write_frame(send, &RequestFrame { id, request })
        .await
        .expect("write request");
    id
}

async fn read_reply(recv: &mut quinn::RecvStream) -> ReplyFrame {
    tokio::time::timeout(Duration::from_secs(10), read_frame::<ReplyFrame>(recv))
        .await
        .expect("reply timed out")
        .expect("reply read failed")
        .expect("stream closed before reply")
}

async fn read_event_raw(events: &mut quinn::RecvStream) -> ServerEvent {
    tokio::time::timeout(Duration::from_secs(10), read_frame::<ServerEvent>(events))
        .await
        .expect("event timed out")
        .expect("event read failed")
        .expect("event stream closed unexpectedly")
}

/// Read the next state/deck/feedback event, skipping transient countdown events
/// (covered by dedicated countdown tests).
async fn read_event(events: &mut quinn::RecvStream) -> ServerEvent {
    loop {
        let event = read_event_raw(events).await;
        if !matches!(event, ServerEvent::ActionCountdown { .. }) {
            return event;
        }
    }
}

fn expect_state(
    event: &ServerEvent,
    action_id: &str,
    active: bool,
    running: bool,
) -> StateRevision {
    match event {
        ServerEvent::ActionStateChanged { revision, state } => {
            assert_eq!(state.action_id.as_str(), action_id, "state action id");
            assert_eq!(state.active, active, "active for {action_id}");
            assert_eq!(state.running, running, "running for {action_id}");
            *revision
        }
        other => panic!("expected action_state_changed, got {other:?}"),
    }
}

fn expect_finished(
    event: &ServerEvent,
    request_id: RequestId,
    run_id: RunId,
    action_id: &str,
) -> ExecutionOutcome {
    match event {
        ServerEvent::ExecutionFinished {
            request_id: got_request,
            run_id: got_run,
            action_id: got_action,
            outcome,
            duration_ms,
            finished_at_ms,
        } => {
            assert_eq!(*got_request, request_id, "finished request id");
            assert_eq!(*got_run, run_id, "finished run id");
            assert_eq!(got_action.as_str(), action_id, "finished action id");
            assert!(
                *finished_at_ms >= TimestampMs::from_unix_ms(1),
                "finished_at_ms set"
            );
            let _ = duration_ms;
            outcome.clone()
        }
        other => panic!("expected execution_finished, got {other:?}"),
    }
}

/// Send `Execute` and read the reply; returns the admission run id.
async fn execute(
    send_stream: &mut quinn::SendStream,
    recv_stream: &mut quinn::RecvStream,
    action: &str,
) -> (RequestId, RunId, streamdeck_protocol::ExecuteDisposition) {
    let request_id = send(
        send_stream,
        ClientRequest::Execute {
            action_id: ActionId::new(action).expect("valid action id"),
        },
    )
    .await;
    let reply = read_reply(recv_stream).await;
    assert_eq!(reply.id, request_id, "reply correlates with request");
    match reply.reply {
        ServerReply::ExecuteAccepted {
            action_id,
            run_id,
            disposition,
        } => {
            assert_eq!(action_id.as_str(), action, "accepted action id");
            (request_id, run_id, disposition)
        }
        other => panic!("expected execute_accepted for {action}, got {other:?}"),
    }
}

/// Read a plain (momentary, drop) run's events and assert the full sequence:
/// running=true delta, running=false delta, then `execution_finished`.
async fn expect_simple_run(
    events: &mut quinn::RecvStream,
    action: &str,
    request_id: RequestId,
    run_id: RunId,
    expected_running_rev: u64,
    expected_final_rev: u64,
) -> ExecutionOutcome {
    let first = read_event(events).await;
    assert_eq!(
        expect_state(&first, action, false, true),
        StateRevision::new(expected_running_rev),
        "running=true revision for {action}"
    );
    let second = read_event(events).await;
    assert_eq!(
        expect_state(&second, action, false, false),
        StateRevision::new(expected_final_rev),
        "running=false revision for {action}"
    );
    let third = read_event(events).await;
    expect_finished(&third, request_id, run_id, action)
}

/// Perform the unauthenticated Hello/Pair/Hello handshake and return the token
/// plus the shared profiles state carried by `HelloAccepted`.
async fn pair_and_authenticate(
    server: &RunningServer,
    send_stream: &mut quinn::SendStream,
    recv_stream: &mut quinn::RecvStream,
    client: &ClientInfo,
) -> (
    streamdeck_protocol::ClientToken,
    streamdeck_protocol::ProfilesState,
) {
    let hello_id = send(
        send_stream,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: None,
        },
    )
    .await;
    let reply = read_reply(recv_stream).await;
    assert_eq!(reply.id, hello_id);
    match &reply.reply {
        ServerReply::AuthRequired {
            pairing,
            server: info,
        } => {
            assert_eq!(*pairing, PairingMode::Pin);
            assert_eq!(info.server_id, server.server_id());
            assert_eq!(info.name.as_str(), "Streaming Rig");
            assert_eq!(info.protocol_version, PROTOCOL_VERSION);
        }
        other => panic!("expected auth_required, got {other:?}"),
    }

    // A wrong PIN is rejected but keeps the connection usable (attempt-limited).
    let pin = server
        .pairing()
        .current_pin(Instant::now())
        .await
        .expect("server has a PIN");
    let wrong = if pin.pin == "000000" {
        "111111"
    } else {
        "000000"
    };
    let wrong_id = send(
        send_stream,
        ClientRequest::Pair {
            client: client.clone(),
            pin: PairingPin::new(wrong).expect("valid pin"),
        },
    )
    .await;
    let wrong_reply = read_reply(recv_stream).await;
    assert_eq!(wrong_reply.id, wrong_id);
    match wrong_reply.reply {
        ServerReply::Error { error } => {
            assert_eq!(error.code, ErrorCode::PairingFailed);
            assert!(!error.retryable);
        }
        other => panic!("expected pairing_failed for a wrong PIN, got {other:?}"),
    }

    // Correct PIN (a wrong guess does not rotate the PIN before max attempts).
    let pair_id = send(
        send_stream,
        ClientRequest::Pair {
            client: client.clone(),
            pin: PairingPin::new(pin.pin.clone()).expect("valid pin"),
        },
    )
    .await;
    let pair_reply = read_reply(recv_stream).await;
    assert_eq!(pair_reply.id, pair_id);
    let token = match pair_reply.reply {
        ServerReply::PairAccepted { client_id, token } => {
            assert_eq!(client_id, client.client_id);
            assert!(token.expose_secret().len() >= 43, "256-bit base64url token");
            token
        }
        other => panic!("expected pair_accepted, got {other:?}"),
    };

    let auth_id = send(
        send_stream,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: Some(token.clone()),
        },
    )
    .await;
    let auth_reply = read_reply(recv_stream).await;
    assert_eq!(auth_reply.id, auth_id);
    let profiles_state = match auth_reply.reply {
        ServerReply::HelloAccepted {
            server: info,
            catalog,
            session_id,
            profiles: profiles_state,
            applications: _,
            system_actions: _,
            user_accounts: _,
        } => {
            assert_eq!(info.server_id, server.server_id());
            assert_eq!(
                catalog.actions.len(),
                16,
                "all example actions are advertised"
            );
            assert_ne!(session_id.to_string(), "");
            let toggles: Vec<&str> = catalog
                .actions
                .iter()
                .filter(|action| action.feedback == FeedbackMode::Toggle)
                .map(|action| action.id.as_str())
                .collect();
            assert_eq!(toggles, ["mic.toggle", "obs.record.toggle", "brb.toggle"]);
            profiles_state
        }
        other => panic!("expected hello_accepted, got {other:?}"),
    };
    (token, profiles_state)
}

// ---------------------------------------------------------------------------
// Full end-to-end: pair, execute, state, dedupe, reconnect, replacement,
// shutdown, persistence across restart.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pair_hello_execute_state_dedupe_reconnect_shutdown() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_test_writer()
        .try_init();
    let data_dir = temp_data_dir("e2e");
    let loaded = loopback_loaded("e2e", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let server_id = server.server_id();
    let fingerprint = server.fingerprint();

    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let client_id = ClientId::new();
    let client = android_client(client_id);

    // --- Connection 1: pair + first session ---------------------------------
    let conn1 = connect(&endpoint, &server).await;
    let (mut send1, mut recv1) = open_control_stream(&conn1).await.expect("control stream");
    let (token, _initial_profiles) =
        pair_and_authenticate(&server, &mut send1, &mut recv1, &client).await;

    let mut events1 = accept_event_stream(&conn1).await.expect("event stream");
    let first_event = read_event(&mut events1).await;
    let snapshot = match first_event {
        ServerEvent::Snapshot { snapshot } => snapshot,
        other => panic!("first event must be snapshot, got {other:?}"),
    };
    assert_eq!(snapshot.revision.get(), 0);
    assert_eq!(snapshot.actions.len(), 16);
    assert!(
        snapshot
            .actions
            .iter()
            .all(|state| !state.running && !state.active)
    );

    // Ping/pong echoes the nonce and returns wall-clock ms.
    let ping_id = send(&mut send1, ClientRequest::Ping { nonce: 42 }).await;
    let pong = read_reply(&mut recv1).await;
    assert_eq!(pong.id, ping_id);
    match pong.reply {
        ServerReply::Pong {
            nonce,
            server_time_ms,
        } => {
            assert_eq!(nonce, 42);
            assert!(server_time_ms.as_u64() > 1_700_000_000_000, "wall-clock ms");
        }
        other => panic!("expected pong, got {other:?}"),
    }

    // --- Script success: demo.python (real Python process, real preflight) ---
    let (req_python, run_python, disposition) =
        execute(&mut send1, &mut recv1, "demo.python").await;
    assert_eq!(
        disposition,
        streamdeck_protocol::ExecuteDisposition::Started
    );
    let outcome =
        expect_simple_run(&mut events1, "demo.python", req_python, run_python, 1, 2).await;
    assert_eq!(outcome, ExecutionOutcome::Succeeded);
    let run_log = data_dir
        .join("logs")
        .join("scripts")
        .join(format!("{run_python}.log"));
    let run_log_text = std::fs::read_to_string(&run_log).expect("per-run script log written");
    assert!(
        run_log_text.contains("hello from Python"),
        "log: {run_log_text}"
    );
    assert!(run_log_text.contains("args: --from-streamdeck"));
    assert!(run_log_text.contains("STREAMDECK_DEMO=1"));
    assert!(run_log_text.contains(&format!("STREAMDECK_RUN_ID={run_python}")));
    assert!(run_log_text.contains(&format!("STREAMDECK_REQUEST_ID={req_python}")));
    assert!(run_log_text.contains("STREAMDECK_ACTION_ID=demo.python"));

    // --- Script failure: demo.fail (exit 1) -> bounded failed outcome --------
    let (req_fail, run_fail, _) = execute(&mut send1, &mut recv1, "demo.fail").await;
    let outcome = expect_simple_run(&mut events1, "demo.fail", req_fail, run_fail, 3, 4).await;
    match outcome {
        ExecutionOutcome::Failed { message } => {
            assert_eq!(message, "script 'fail_demo' exited with code 1");
            assert!(
                !message.contains("fail_demo.py"),
                "no script path on the wire"
            );
            assert!(!message.contains("stderr"), "no script output on the wire");
        }
        other => panic!("expected failed outcome, got {other:?}"),
    }

    // --- Script preflight + file_exists: obs.replay.save ---------------------
    let (req_replay, run_replay, _) = execute(&mut send1, &mut recv1, "obs.replay.save").await;
    let outcome = expect_simple_run(
        &mut events1,
        "obs.replay.save",
        req_replay,
        run_replay,
        5,
        6,
    )
    .await;
    assert_eq!(outcome, ExecutionOutcome::Succeeded);
    let replay_log = std::fs::read_to_string(
        data_dir
            .join("logs")
            .join("scripts")
            .join(format!("{run_replay}.log")),
    )
    .expect("replay run log");
    assert!(replay_log.contains("prerequisite present"));

    // --- Dedupe: same (client_id, request_id) is never re-run ----------------
    // Resend the exact original request ID: the cached admission is returned
    // and nothing is executed or emitted.
    let (dup_id, dup_run, dup_disposition) =
        execute_with_id(&mut send1, &mut recv1, req_python, "demo.python").await;
    assert_eq!(dup_id, req_python);
    assert_eq!(
        dup_disposition,
        streamdeck_protocol::ExecuteDisposition::Duplicate
    );
    assert_eq!(dup_run, run_python, "duplicate returns the original run id");
    assert!(
        tokio::time::timeout(
            Duration::from_millis(400),
            read_frame::<ServerEvent>(&mut events1)
        )
        .await
        .is_err(),
        "a duplicate must not emit events"
    );

    // --- Toggle: active flips only after success; final state precedes finish
    let (req_toggle, run_toggle, _) = execute(&mut send1, &mut recv1, "obs.record.toggle").await;
    let start = read_event(&mut events1).await;
    assert_eq!(
        expect_state(&start, "obs.record.toggle", false, true),
        StateRevision::new(7)
    );
    let final_state = read_event(&mut events1).await;
    assert_eq!(
        expect_state(&final_state, "obs.record.toggle", true, false),
        StateRevision::new(8)
    );
    let finished = read_event(&mut events1).await;
    assert_eq!(
        expect_finished(&finished, req_toggle, run_toggle, "obs.record.toggle"),
        ExecutionOutcome::Succeeded
    );

    // Second press flips it back, again with final-state-first ordering.
    let (req_toggle2, run_toggle2, _) = execute(&mut send1, &mut recv1, "obs.record.toggle").await;
    let start = read_event(&mut events1).await;
    assert_eq!(
        expect_state(&start, "obs.record.toggle", true, true),
        StateRevision::new(9)
    );
    let final_state = read_event(&mut events1).await;
    assert_eq!(
        expect_state(&final_state, "obs.record.toggle", false, false),
        StateRevision::new(10)
    );
    let finished = read_event(&mut events1).await;
    assert_eq!(
        expect_finished(&finished, req_toggle2, run_toggle2, "obs.record.toggle"),
        ExecutionOutcome::Succeeded
    );

    // --- Unknown action -> structured error, no admission --------------------
    let unknown_id = send(
        &mut send1,
        ClientRequest::Execute {
            action_id: ActionId::new("does.not.exist").expect("action id"),
        },
    )
    .await;
    let unknown_reply = read_reply(&mut recv1).await;
    assert_eq!(unknown_reply.id, unknown_id);
    match unknown_reply.reply {
        ServerReply::Error { error } => {
            assert_eq!(error.code, ErrorCode::UnknownAction);
            assert!(!error.retryable);
        }
        other => panic!("expected unknown_action error, got {other:?}"),
    }
    assert!(
        tokio::time::timeout(
            Duration::from_millis(200),
            read_frame::<ServerEvent>(&mut events1)
        )
        .await
        .is_err(),
        "unknown action must not emit events"
    );

    // Pairing state: one record, hash only.
    assert_eq!(server.paired().len(), 1);
    let pairing_text =
        std::fs::read_to_string(data_dir.join("paired_clients.json")).expect("pairings");
    assert!(pairing_text.contains(&client_id.to_string()));
    assert!(
        !pairing_text.contains(token.expose_secret()),
        "plaintext token must never be persisted"
    );
    assert!(pairing_text.contains("token_sha256"));

    // --- Reconnect: token auth, fresh snapshot, dedupe survives reconnect ----
    let conn2 = connect(&endpoint, &server).await;
    let (mut send2, mut recv2) = open_control_stream(&conn2).await.expect("control stream 2");
    let hello_id = send(
        &mut send2,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: Some(token.clone()),
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv2).await;
    assert_eq!(hello_reply.id, hello_id);
    match hello_reply.reply {
        ServerReply::HelloAccepted { catalog, .. } => {
            assert_eq!(catalog.actions.len(), 16);
        }
        other => panic!("expected hello_accepted on reconnect, got {other:?}"),
    }
    let mut events2 = accept_event_stream(&conn2).await.expect("event stream 2");
    let snapshot = match read_event(&mut events2).await {
        ServerEvent::Snapshot { snapshot } => snapshot,
        other => panic!("expected snapshot, got {other:?}"),
    };
    assert_eq!(
        snapshot.revision.get(),
        10,
        "snapshot reflects prior mutations"
    );
    let toggle_state = snapshot
        .actions
        .iter()
        .find(|state| state.action_id.as_str() == "obs.record.toggle")
        .expect("toggle action in snapshot");
    assert!(!toggle_state.active && !toggle_state.running);

    // Original request ID after reconnect -> duplicate, never re-run.
    let (dup_req, dup_run, dup_disposition) =
        execute_with_id(&mut send2, &mut recv2, req_python, "demo.python").await;
    assert_eq!(dup_req, req_python);
    assert_eq!(
        dup_disposition,
        streamdeck_protocol::ExecuteDisposition::Duplicate
    );
    assert_eq!(
        dup_run, run_python,
        "dedupe is scoped by client id, not connection"
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(300),
            read_frame::<ServerEvent>(&mut events2)
        )
        .await
        .is_err(),
        "duplicate after reconnect must not emit events"
    );

    // New request after reconnect runs normally (revisions continue: 11, 12).
    let (req_after, run_after, _) = execute(&mut send2, &mut recv2, "demo.python").await;
    let outcome =
        expect_simple_run(&mut events2, "demo.python", req_after, run_after, 11, 12).await;
    assert_eq!(outcome, ExecutionOutcome::Succeeded);

    // --- Session replacement: a new session for the same client supersedes ---
    let conn3 = connect(&endpoint, &server).await;
    let (mut send3, mut recv3) = open_control_stream(&conn3).await.expect("control stream 3");
    let hello_id = send(
        &mut send3,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: Some(token.clone()),
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv3).await;
    assert_eq!(hello_reply.id, hello_id);
    assert!(matches!(
        hello_reply.reply,
        ServerReply::HelloAccepted { .. }
    ));
    let mut events3 = accept_event_stream(&conn3).await.expect("event stream 3");
    let _snapshot = read_event(&mut events3).await;

    // The superseded connection is closed by the server.
    let closed = tokio::time::timeout(Duration::from_secs(5), conn2.closed()).await;
    assert!(
        closed.is_ok(),
        "superseded connection must be closed promptly"
    );
    match closed.expect("closed result") {
        quinn::ConnectionError::ApplicationClosed(close) => {
            assert_eq!(
                close.error_code,
                quinn::VarInt::from_u32(3),
                "session-replaced close code"
            );
        }
        other => panic!("expected application close for session replacement, got {other:?}"),
    }

    // --- Graceful shutdown: ServerShutdown event, then close -----------------
    shutdown.cancel();
    let shutdown_event = read_event(&mut events3).await;
    match shutdown_event {
        ServerEvent::ServerShutdown {
            reason,
            retry_after_ms,
        } => {
            assert_eq!(reason, streamdeck_protocol::ShutdownReason::ShuttingDown);
            assert!(retry_after_ms.is_none());
        }
        other => panic!("expected server_shutdown, got {other:?}"),
    }
    tokio::time::timeout(Duration::from_secs(10), server.shutdown())
        .await
        .expect("server shutdown timed out")
        .expect("server shutdown succeeded");
    assert!(
        tokio::time::timeout(Duration::from_secs(5), conn3.closed())
            .await
            .is_ok(),
        "connection closes after shutdown"
    );

    // --- Identity, TLS, and pairings persist across a restart ---------------
    let loaded2 = loopback_loaded("e2e-restart", PairingMode::Pin);
    let shutdown2 = CancellationToken::new();
    let server2 = serve(loaded2, data_dir.clone(), shutdown2.clone())
        .await
        .expect("server restarts from the same data dir");
    assert_eq!(server2.server_id(), server_id, "server id persists");
    assert_eq!(
        server2.fingerprint(),
        fingerprint,
        "TLS identity (and pinned fingerprint) persists across restarts"
    );
    let endpoint2 = ClientEndpoint::new().expect("client endpoint 2");
    let conn4 = connect(&endpoint2, &server2).await;
    let (mut send4, mut recv4) = open_control_stream(&conn4).await.expect("control stream 4");
    let hello_id = send(
        &mut send4,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: Some(token.clone()),
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv4).await;
    assert_eq!(hello_reply.id, hello_id);
    assert!(
        matches!(hello_reply.reply, ServerReply::HelloAccepted { .. }),
        "stored token still authenticates after restart"
    );
    let mut events4 = accept_event_stream(&conn4).await.expect("event stream 4");
    let snapshot = match read_event(&mut events4).await {
        ServerEvent::Snapshot { snapshot } => snapshot,
        other => panic!("expected snapshot, got {other:?}"),
    };
    assert_eq!(
        snapshot.revision.get(),
        0,
        "state is in-memory and resets on restart"
    );
    shutdown2.cancel();
    let _ = read_event(&mut events4).await;
    server2.shutdown().await.expect("second shutdown");
    endpoint.close(0, b"done");
    endpoint2.close(0, b"done");
    cleanup(&data_dir);
}

/// Send `Execute` with an explicit request ID (for cross-connection dedupe).
async fn execute_with_id(
    send_stream: &mut quinn::SendStream,
    recv_stream: &mut quinn::RecvStream,
    request_id: RequestId,
    action: &str,
) -> (RequestId, RunId, streamdeck_protocol::ExecuteDisposition) {
    write_frame(
        send_stream,
        &RequestFrame {
            id: request_id,
            request: ClientRequest::Execute {
                action_id: ActionId::new(action).expect("valid action id"),
            },
        },
    )
    .await
    .expect("write execute");
    let reply = read_reply(recv_stream).await;
    assert_eq!(reply.id, request_id);
    match reply.reply {
        ServerReply::ExecuteAccepted {
            action_id,
            run_id,
            disposition,
        } => {
            assert_eq!(action_id.as_str(), action);
            (request_id, run_id, disposition)
        }
        other => panic!("expected execute_accepted, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// pairing = "disabled": anonymous session, Pair rejected, Execute works.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pairing_disabled_accepts_anonymous_hello_and_runs_scripts() {
    let data_dir = temp_data_dir("disabled");
    let loaded = loopback_loaded("disabled", PairingMode::Disabled);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");

    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = connect(&endpoint, &server).await;
    let (mut send_stream, mut recv_stream) =
        open_control_stream(&conn).await.expect("control stream");
    let client = android_client(ClientId::new());

    // Pair before any Hello: pairing is disabled -> pairing_disabled error.
    let pair_id = send(
        &mut send_stream,
        ClientRequest::Pair {
            client: client.clone(),
            pin: PairingPin::new("123456").expect("pin"),
        },
    )
    .await;
    let pair_reply = read_reply(&mut recv_stream).await;
    assert_eq!(pair_reply.id, pair_id);
    match pair_reply.reply {
        ServerReply::Error { error } => assert_eq!(error.code, ErrorCode::PairingDisabled),
        other => panic!("expected pairing_disabled, got {other:?}"),
    }

    // Hello without a token is accepted in pairing-disabled mode.
    let hello_id = send(
        &mut send_stream,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: None,
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv_stream).await;
    assert_eq!(hello_reply.id, hello_id);
    assert!(matches!(
        hello_reply.reply,
        ServerReply::HelloAccepted { .. }
    ));
    let mut events = accept_event_stream(&conn).await.expect("event stream");
    let _snapshot = read_event(&mut events).await;

    // Script execution works without any pairing record.
    let (req, run, _) = execute(&mut send_stream, &mut recv_stream, "demo.python").await;
    let outcome = expect_simple_run(&mut events, "demo.python", req, run, 1, 2).await;
    assert_eq!(outcome, ExecutionOutcome::Succeeded);
    assert!(
        server.paired().is_empty(),
        "pairing disabled never writes paired_clients.json records"
    );

    // Executing before Hello is rejected as unauthorized on a second connection.
    let conn2 = connect(&endpoint, &server).await;
    let (mut send_b, mut recv_b) = open_control_stream(&conn2).await.expect("control stream b");
    let early_id = send(
        &mut send_b,
        ClientRequest::Execute {
            action_id: ActionId::new("demo.python").expect("action id"),
        },
    )
    .await;
    let early_reply = read_reply(&mut recv_b).await;
    assert_eq!(early_reply.id, early_id);
    match early_reply.reply {
        ServerReply::Error { error } => {
            assert_eq!(error.code, ErrorCode::Unauthorized);
            assert!(!error.retryable);
        }
        other => panic!("expected unauthorized, got {other:?}"),
    }

    shutdown.cancel();
    let _ = read_event(&mut events).await;
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

// ---------------------------------------------------------------------------
// Rolling protocol compatibility: a legacy ALPN/Hello session is served too.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn legacy_v8_hello_receives_snapshot_and_executes_an_action() {
    let data_dir = temp_data_dir("legacy-protocol");
    let loaded = loopback_loaded("legacy-protocol", PairingMode::Disabled);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");

    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = tokio::time::timeout(
        Duration::from_secs(5),
        endpoint.connect_with_protocol(
            server.local_addr(),
            server.server_id(),
            server.fingerprint(),
            8,
        ),
    )
    .await
    .expect("connect timed out")
    .expect("legacy connect failed");
    assert_eq!(
        streamdeck_transport::negotiated_protocol_version(&conn),
        Some(8)
    );
    let (mut send_stream, mut recv_stream) =
        open_control_stream(&conn).await.expect("control stream");
    let client = android_client(ClientId::new());
    let hello_id = send(
        &mut send_stream,
        ClientRequest::Hello {
            protocol_version: 8,
            client: client.clone(),
            token: None,
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv_stream).await;
    assert_eq!(hello_reply.id, hello_id);
    assert!(matches!(
        hello_reply.reply,
        ServerReply::HelloAccepted { .. }
    ));
    let mut events = accept_event_stream(&conn).await.expect("event stream");
    assert!(matches!(
        read_event(&mut events).await,
        ServerEvent::Snapshot { .. }
    ));

    let (request_id, run_id, _) = execute(&mut send_stream, &mut recv_stream, "demo.python").await;
    let outcome = expect_simple_run(&mut events, "demo.python", request_id, run_id, 1, 2).await;
    assert_eq!(outcome, ExecutionOutcome::Succeeded);

    shutdown.cancel();
    let _ = read_event(&mut events).await;
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

// ---------------------------------------------------------------------------
// Live PC rename: persisted, broadcast to all sessions, visible to new Hello.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rename_server_broadcasts_persists_and_new_hello_uses_new_name() {
    let data_dir = temp_data_dir("rename");
    let mut loaded = loopback_loaded("rename", PairingMode::Disabled);
    // Keep the test's config writes out of the shared fixture.
    let config_dir = data_dir.join("config");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    let config_path = config_dir.join("server.toml");
    std::fs::copy(repo_config_path(), &config_path).expect("copy config");
    loaded.config_path = config_path.clone();

    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");

    // Two authenticated clients (pairing disabled) with snapshots consumed.
    let conn_a = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn_a).await.expect("control a");
    let hello_a = send(
        &mut send_a,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: android_client(ClientId::new()),
            token: None,
        },
    )
    .await;
    assert_eq!(read_reply(&mut recv_a).await.id, hello_a);
    let mut events_a = accept_event_stream(&conn_a).await.expect("events a");
    let _ = read_event(&mut events_a).await;

    let conn_b = connect(&endpoint, &server).await;
    let (mut send_b, mut recv_b) = open_control_stream(&conn_b).await.expect("control b");
    let hello_b = send(
        &mut send_b,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: android_client(ClientId::new()),
            token: None,
        },
    )
    .await;
    assert_eq!(read_reply(&mut recv_b).await.id, hello_b);
    let mut events_b = accept_event_stream(&conn_b).await.expect("events b");
    let _ = read_event(&mut events_b).await;

    // A client can no longer rename the server. The old request variant is
    // rejected with an actionable message and no state changes.
    let old_server_id = server.server_id();
    let rename_id = send(
        &mut send_a,
        ClientRequest::RenameServer {
            name: DisplayName::new("Editing Studio").expect("name"),
        },
    )
    .await;
    let reply = read_reply(&mut recv_a).await;
    assert_eq!(reply.id, rename_id);
    match reply.reply {
        ServerReply::Error { error } => {
            assert_eq!(error.code, ErrorCode::InvalidRequest);
            assert!(error.message.contains("Server app"));
        }
        other => panic!("expected rejected rename, got {other:?}"),
    }
    assert_ne!(server.identity().info().name.as_str(), "Editing Studio");

    // The server app owns rename: identity.rename persists + updates mDNS, and
    // publishing ServerRenamed on the engine's ordered event stream pushes the
    // new name to every connected client.
    let renamed = server
        .identity()
        .rename(&DisplayName::new("Editing Studio").expect("name"))
        .expect("server-side rename");
    assert_eq!(renamed.server_id, old_server_id);
    assert_eq!(renamed.protocol_version, PROTOCOL_VERSION);
    server
        .engine_handle()
        .publish_event(ServerEvent::ServerRenamed {
            server: renamed.clone(),
        });

    // Both connected sessions receive the broadcast with the same identity.
    for (label, events) in [("a", &mut events_a), ("b", &mut events_b)] {
        match read_event_raw(events).await {
            ServerEvent::ServerRenamed { server: renamed } => {
                assert_eq!(renamed.name.as_str(), "Editing Studio", "client {label}");
                assert_eq!(renamed.server_id, old_server_id, "client {label}");
            }
            other => panic!("client {label}: expected server_renamed, got {other:?}"),
        }
    }

    // The config file was rewritten in place (other fields/comments preserved).
    let text = std::fs::read_to_string(&config_path).expect("config text");
    let value: toml::Value = toml::from_str(&text).expect("config remains valid TOML");
    assert_eq!(
        value["identity"]["name"].as_str(),
        Some("Editing Studio"),
        "config identity.name persisted"
    );
    assert_eq!(value["network"]["port"].as_integer(), Some(41920));

    // A new Hello (after reconnecting) sees the new name.
    let conn_c = connect(&endpoint, &server).await;
    let (mut send_c, mut recv_c) = open_control_stream(&conn_c).await.expect("control c");
    let hello_c = send(
        &mut send_c,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: android_client(ClientId::new()),
            token: None,
        },
    )
    .await;
    let reply = read_reply(&mut recv_c).await;
    assert_eq!(reply.id, hello_c);
    match reply.reply {
        ServerReply::HelloAccepted { server: info, .. } => {
            assert_eq!(info.name.as_str(), "Editing Studio");
            assert_eq!(info.server_id, old_server_id);
        }
        other => panic!("expected hello_accepted after rename, got {other:?}"),
    }

    // Rename before authentication is rejected.
    let conn_d = connect(&endpoint, &server).await;
    let (mut send_d, mut recv_d) = open_control_stream(&conn_d).await.expect("control d");
    let early_id = send(
        &mut send_d,
        ClientRequest::RenameServer {
            name: DisplayName::new("Nope").expect("name"),
        },
    )
    .await;
    match read_reply(&mut recv_d).await.reply {
        ServerReply::Error { error } => assert_eq!(error.code, ErrorCode::Unauthorized),
        other => panic!("expected unauthorized rename, got {other:?}"),
    }
    let _ = early_id;

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

// ---------------------------------------------------------------------------
// Shared profiles: bootstrap, live broadcast, save/activate/import, reconnect.
// ---------------------------------------------------------------------------

fn key(slot: u16, action: Option<&str>, label: &str) -> KeyBinding {
    KeyBinding {
        slot: SlotIndex::new(slot),
        action_id: action.map(|id| ActionId::new(id).expect("valid action")),
        label: Some(label.parse().expect("valid label")),
        icon: None,
        color: None,
        appearance: None,
        placement: None,
        role: Default::default(),
        swiper: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shared_profiles_bootstrap_broadcast_save_activate_import_and_reconnect() {
    let data_dir = temp_data_dir("profiles-sync");
    let loaded = loopback_loaded("profiles-sync", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");

    // --- Client A connects; the shared set is still uninitialized. ---------
    let conn_a = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn_a).await.expect("control A");
    let client_a = android_client(ClientId::new());
    let (_, initial_a) = pair_and_authenticate(&server, &mut send_a, &mut recv_a, &client_a).await;
    assert!(!initial_a.is_initialized());
    let mut events_a = accept_event_stream(&conn_a).await.expect("events A");
    assert!(matches!(
        read_event(&mut events_a).await,
        ServerEvent::Snapshot { .. }
    ));

    // --- Client B connects; still uninitialized. ---------------------------
    let conn_b = connect(&endpoint, &server).await;
    let (mut send_b, mut recv_b) = open_control_stream(&conn_b).await.expect("control B");
    let client_b = android_client(ClientId::new());
    let (_, initial_b) = pair_and_authenticate(&server, &mut send_b, &mut recv_b, &client_b).await;
    assert!(!initial_b.is_initialized());
    let mut events_b = accept_event_stream(&conn_b).await.expect("events B");
    assert!(matches!(
        read_event(&mut events_b).await,
        ServerEvent::Snapshot { .. }
    ));

    // Build two profiles; Streaming 15 includes a placeholder key, like the
    // profile the user added on the Windows client.
    let mut streaming = Profile::new(
        ProfileName::new("Streaming 15").expect("name"),
        GridLayout::KEYS_15,
    );
    streaming.keys.push(key(14, None, "Added"));
    let studio = Profile::new(
        ProfileName::new("Studio 32").expect("name"),
        GridLayout::KEYS_32,
    );

    // --- A seeds the empty server; both clients receive the broadcast. -----
    let boot_id = send(
        &mut send_a,
        ClientRequest::ProfilesBootstrap {
            profiles: vec![streaming.clone(), studio.clone()],
            active_profile_id: Some(streaming.id),
            custom_actions: Vec::new(),
        },
    )
    .await;
    let boot_reply = read_reply(&mut recv_a).await;
    assert_eq!(boot_reply.id, boot_id);
    let booted = match boot_reply.reply {
        ServerReply::ProfilesAccepted {
            state,
            added,
            replaced,
        } => {
            assert_eq!(added, 2);
            assert_eq!(replaced, 0);
            state
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    };
    assert_eq!(booted.revision, 1);
    assert_eq!(booted.profiles.len(), 2);
    assert_eq!(booted.active_profile_id, Some(streaming.id));
    for events in [&mut events_a, &mut events_b] {
        match read_event(events).await {
            ServerEvent::ProfilesChanged { state } => assert_eq!(state, booted),
            other => panic!("expected profiles_changed, got {other:?}"),
        }
    }

    // --- B edits Streaming 15; A and B both see the new revision. ----------
    let mut edited = booted.profiles[0].clone();
    edited.keys.push(key(0, Some("mic.toggle"), "Mic"));
    let save_id = send(
        &mut send_b,
        ClientRequest::ProfileSave {
            profile: edited.clone(),
        },
    )
    .await;
    let save_reply = read_reply(&mut recv_b).await;
    assert_eq!(save_reply.id, save_id);
    let saved = match save_reply.reply {
        ServerReply::ProfilesAccepted { state, added, .. } => {
            assert_eq!(added, 0);
            state
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    };
    assert_eq!(saved.revision, 2);
    assert_eq!(saved.profiles[0].keys.len(), 2);
    assert_eq!(
        saved.profiles[0].keys[0]
            .label
            .as_ref()
            .map(streamdeck_protocol::KeyLabel::as_str),
        Some("Mic")
    );
    for events in [&mut events_a, &mut events_b] {
        match read_event(events).await {
            ServerEvent::ProfilesChanged { state } => assert_eq!(state, saved),
            other => panic!("expected profiles_changed, got {other:?}"),
        }
    }

    // --- A switches the active profile; B follows. -------------------------
    let activate_id = send(
        &mut send_a,
        ClientRequest::ProfileActivate {
            profile_id: studio.id,
        },
    )
    .await;
    let activate_reply = read_reply(&mut recv_a).await;
    assert_eq!(activate_reply.id, activate_id);
    let activated = match activate_reply.reply {
        ServerReply::ProfilesAccepted { state, .. } => state,
        other => panic!("expected profiles_accepted, got {other:?}"),
    };
    assert_eq!(activated.revision, 3);
    assert_eq!(activated.active_profile_id, Some(studio.id));
    for events in [&mut events_a, &mut events_b] {
        match read_event(events).await {
            ServerEvent::ProfilesChanged { state } => assert_eq!(state, activated),
            other => panic!("expected profiles_changed, got {other:?}"),
        }
    }

    // --- B imports a new profile (merge); A sees it. -----------------------
    let control = Profile::new(
        ProfileName::new("Control 40").expect("name"),
        GridLayout::KEYS_40,
    );
    let import_id = send(
        &mut send_b,
        ClientRequest::ProfilesImport {
            bundle: ProfileBundle::new(vec![control.clone()], None),
            mode: ProfileImportMode::Merge,
        },
    )
    .await;
    let import_reply = read_reply(&mut recv_b).await;
    assert_eq!(import_reply.id, import_id);
    let imported = match import_reply.reply {
        ServerReply::ProfilesAccepted {
            state,
            added,
            replaced,
        } => {
            assert_eq!(added, 1);
            assert_eq!(replaced, 0);
            state
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    };
    assert_eq!(imported.revision, 4);
    assert_eq!(imported.profiles.len(), 3);
    assert_eq!(imported.active_profile_id, Some(studio.id));
    for events in [&mut events_a, &mut events_b] {
        match read_event(events).await {
            ServerEvent::ProfilesChanged { state } => assert_eq!(state, imported),
            other => panic!("expected profiles_changed, got {other:?}"),
        }
    }

    // --- A new client receives the current shared state in HelloAccepted. --
    let conn_c = connect(&endpoint, &server).await;
    let (mut send_c, mut recv_c) = open_control_stream(&conn_c).await.expect("control C");
    let client_c = android_client(ClientId::new());
    let (_, initial_c) = pair_and_authenticate(&server, &mut send_c, &mut recv_c, &client_c).await;
    assert!(initial_c.is_initialized());
    assert_eq!(initial_c, imported);
    let mut events_c = accept_event_stream(&conn_c).await.expect("events C");
    assert!(matches!(
        read_event(&mut events_c).await,
        ServerEvent::Snapshot { .. }
    ));

    // Persisted state matches the live state.
    assert_eq!(server.profiles().state(), imported);

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

// ---------------------------------------------------------------------------
// App-authored custom actions: inline scripts, multi-action steps, import,
// switch-profile, live catalog, delete, and persistence across restart.
// ---------------------------------------------------------------------------

fn inline_script_action(id: &str, name: &str, code: &str) -> CustomAction {
    CustomAction {
        id: ActionId::new(id).expect("valid action id"),
        name: DisplayName::new(name).expect("valid name"),
        description: Some("Created from an inline script".to_owned()),
        icon: IconName::Terminal,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![CustomActionStep::Script {
            language: ScriptLanguage::Python,
            code: code.to_owned(),
            timeout_ms: Some(15_000),
            delay_ms: 0,
        }],
    }
}

fn write_file_script(path: &Path, marker: &str) -> String {
    format!(
        "from pathlib import Path\nPath({:?}).write_text({marker:?}, encoding='utf-8')\nprint('inline script ran')\n",
        path.to_string_lossy()
    )
}

async fn read_custom_action_events(
    events: &mut quinn::RecvStream,
    expected_catalog_len: usize,
    expected_custom_actions: usize,
) -> streamdeck_protocol::ProfilesState {
    let catalog_event = read_event(events).await;
    match &catalog_event {
        ServerEvent::CatalogChanged { catalog, state } => {
            assert_eq!(catalog.actions.len(), expected_catalog_len);
            assert_eq!(state.actions.len(), expected_catalog_len);
        }
        other => panic!("expected catalog_changed, got {other:?}"),
    }
    match read_event(events).await {
        ServerEvent::ProfilesChanged { state } => {
            assert_eq!(state.custom_actions.len(), expected_custom_actions);
            state
        }
        other => panic!("expected profiles_changed, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn custom_actions_inline_script_import_switch_and_restart() {
    let data_dir = temp_data_dir("custom-actions");
    let inline_output = data_dir.join("inline-output.txt");
    let imported_output = data_dir.join("imported-output.txt");
    let saved_output = data_dir.join("saved-output.txt");

    let loaded = loopback_loaded("custom-actions", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");

    let conn_a = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn_a).await.expect("control A");
    let client_a = android_client(ClientId::new());
    let (token_a, initial_a) =
        pair_and_authenticate(&server, &mut send_a, &mut recv_a, &client_a).await;
    assert!(!initial_a.is_initialized());
    let mut events_a = accept_event_stream(&conn_a).await.expect("events A");
    assert!(matches!(
        read_event(&mut events_a).await,
        ServerEvent::Snapshot { .. }
    ));

    let conn_b = connect(&endpoint, &server).await;
    let (mut send_b, mut recv_b) = open_control_stream(&conn_b).await.expect("control B");
    let client_b = android_client(ClientId::new());
    let (_, initial_b) = pair_and_authenticate(&server, &mut send_b, &mut recv_b, &client_b).await;
    assert!(!initial_b.is_initialized());
    let mut events_b = accept_event_stream(&conn_b).await.expect("events B");
    assert!(matches!(
        read_event(&mut events_b).await,
        ServerEvent::Snapshot { .. }
    ));

    let mut streaming = Profile::new(
        ProfileName::new("Streaming 15").expect("name"),
        GridLayout::KEYS_15,
    );
    streaming
        .keys
        .push(key(0, Some("custom.inline_script"), "Inline"));
    streaming
        .keys
        .push(key(1, Some("custom.switch_studio"), "Studio"));
    let studio = Profile::new(
        ProfileName::new("Studio 32").expect("name"),
        GridLayout::KEYS_32,
    );

    let inline_action = inline_script_action(
        "custom.inline_script",
        "Inline Python",
        &write_file_script(&inline_output, "inline-ok"),
    );
    let switch_action = CustomAction {
        id: ActionId::new("custom.switch_studio").expect("id"),
        name: DisplayName::new("Switch to Studio").expect("name"),
        description: None,
        icon: IconName::LayoutGrid,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![CustomActionStep::SwitchProfile {
            profile_id: studio.id,
            delay_ms: 0,
        }],
    };

    // --- Bootstrap carries custom actions; both clients get catalog + state. --
    let boot_id = send(
        &mut send_a,
        ClientRequest::ProfilesBootstrap {
            profiles: vec![streaming.clone(), studio.clone()],
            active_profile_id: Some(streaming.id),
            custom_actions: vec![inline_action.clone(), switch_action.clone()],
        },
    )
    .await;
    let boot_reply = read_reply(&mut recv_a).await;
    assert_eq!(boot_reply.id, boot_id);
    let booted = match boot_reply.reply {
        ServerReply::ProfilesAccepted { state, added, .. } => {
            assert_eq!(added, 2);
            state
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    };
    assert_eq!(booted.custom_actions.len(), 2);
    for events in [&mut events_a, &mut events_b] {
        let state = read_custom_action_events(events, 18, 2).await;
        assert_eq!(state, booted);
    }

    // --- Inline Python script executes from managed source. -------------------
    let (request_id, run_id, _) = execute(&mut send_b, &mut recv_b, "custom.inline_script").await;
    let outcome = expect_simple_run(
        &mut events_a,
        "custom.inline_script",
        request_id,
        run_id,
        1,
        2,
    )
    .await;
    assert!(outcome.is_success(), "inline script outcome: {outcome:?}");
    let outcome = expect_simple_run(
        &mut events_b,
        "custom.inline_script",
        request_id,
        run_id,
        1,
        2,
    )
    .await;
    assert!(outcome.is_success());
    assert_eq!(
        std::fs::read_to_string(&inline_output).expect("inline output"),
        "inline-ok"
    );

    // --- Switch-profile step flips the shared active profile for both. --------
    let (request_id, run_id, _) = execute(&mut send_a, &mut recv_a, "custom.switch_studio").await;
    for events in [&mut events_a, &mut events_b] {
        let first = read_event(events).await;
        assert_eq!(
            expect_state(&first, "custom.switch_studio", false, true),
            StateRevision::new(3)
        );
        match read_event(events).await {
            ServerEvent::ProfilesChanged { state } => {
                assert_eq!(state.active_profile_id, Some(studio.id));
            }
            other => panic!("expected profiles_changed from switch step, got {other:?}"),
        }
        let second = read_event(events).await;
        assert_eq!(
            expect_state(&second, "custom.switch_studio", false, false),
            StateRevision::new(4)
        );
        let finished = read_event(events).await;
        assert!(
            expect_finished(&finished, request_id, run_id, "custom.switch_studio").is_success()
        );
    }
    assert_eq!(server.profiles().state().active_profile_id, Some(studio.id));

    // --- Import bundle with code; execute immediately on both clients. --------
    let imported_output_path = imported_output.clone();
    let imported_action = inline_script_action(
        "custom.imported",
        "Imported Script",
        &write_file_script(&imported_output_path, "imported-ok"),
    );
    let mut control = Profile::new(
        ProfileName::new("Control 40").expect("name"),
        GridLayout::KEYS_40,
    );
    control
        .keys
        .push(key(0, Some("custom.imported"), "Imported"));
    let import_id = send(
        &mut send_b,
        ClientRequest::ProfilesImport {
            bundle: ProfileBundle::new(vec![control.clone()], None)
                .with_custom_actions(vec![imported_action.clone()]),
            mode: ProfileImportMode::Merge,
        },
    )
    .await;
    let import_reply = read_reply(&mut recv_b).await;
    assert_eq!(import_reply.id, import_id);
    match import_reply.reply {
        ServerReply::ProfilesAccepted { state, added, .. } => {
            assert_eq!(added, 1);
            assert_eq!(state.custom_actions.len(), 3);
            assert!(
                state
                    .profiles
                    .iter()
                    .any(|profile| profile.id == control.id)
            );
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    }
    for events in [&mut events_a, &mut events_b] {
        let state = read_custom_action_events(events, 19, 3).await;
        assert_eq!(state.active_profile_id, Some(studio.id));
    }
    let (request_id, run_id, _) = execute(&mut send_a, &mut recv_a, "custom.imported").await;
    for events in [&mut events_a, &mut events_b] {
        let outcome = expect_simple_run(events, "custom.imported", request_id, run_id, 5, 6).await;
        assert!(outcome.is_success(), "imported script outcome: {outcome:?}");
    }
    assert_eq!(
        std::fs::read_to_string(&imported_output).expect("imported output"),
        "imported-ok"
    );

    // --- CustomActionSave creates a runnable action live for both clients. ----
    let saved_output_path = saved_output.clone();
    let saved_action = inline_script_action(
        "custom.saved",
        "Saved Inline",
        &write_file_script(&saved_output_path, "saved-ok"),
    );
    let save_id = send(
        &mut send_a,
        ClientRequest::CustomActionSave {
            action: saved_action.clone(),
        },
    )
    .await;
    let save_reply = read_reply(&mut recv_a).await;
    assert_eq!(save_reply.id, save_id);
    match save_reply.reply {
        ServerReply::ProfilesAccepted { state, .. } => {
            assert_eq!(state.custom_actions.len(), 4);
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    }
    for events in [&mut events_a, &mut events_b] {
        let state = read_custom_action_events(events, 20, 4).await;
        assert_eq!(state.active_profile_id, Some(studio.id));
    }
    let (request_id, run_id, _) = execute(&mut send_b, &mut recv_b, "custom.saved").await;
    for events in [&mut events_a, &mut events_b] {
        let outcome = expect_simple_run(events, "custom.saved", request_id, run_id, 7, 8).await;
        assert!(outcome.is_success());
    }
    assert_eq!(
        std::fs::read_to_string(&saved_output).expect("saved output"),
        "saved-ok"
    );

    // --- CustomActionDelete removes it live; execute then reports unknown. ----
    let delete_id = send(
        &mut send_a,
        ClientRequest::CustomActionDelete {
            action_id: saved_action.id.clone(),
        },
    )
    .await;
    let delete_reply = read_reply(&mut recv_a).await;
    assert_eq!(delete_reply.id, delete_id);
    for events in [&mut events_a, &mut events_b] {
        let _ = read_custom_action_events(events, 19, 3).await;
    }
    let execute_id = send(
        &mut send_b,
        ClientRequest::Execute {
            action_id: saved_action.id.clone(),
        },
    )
    .await;
    let execute_reply = read_reply(&mut recv_b).await;
    assert_eq!(execute_reply.id, execute_id);
    match execute_reply.reply {
        ServerReply::Error { error } => assert_eq!(error.code, ErrorCode::UnknownAction),
        other => panic!("expected unknown_action after delete, got {other:?}"),
    }

    let persisted_state = server.profiles().state();
    assert_eq!(persisted_state.custom_actions.len(), 3);

    // --- Restart: custom actions reload from disk and still run. -------------
    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");

    let shutdown = CancellationToken::new();
    let server = serve(
        loopback_loaded("custom-actions-restart", PairingMode::Pin),
        data_dir.clone(),
        shutdown.clone(),
    )
    .await
    .expect("server restarts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = connect(&endpoint, &server).await;
    let (mut send_r, mut recv_r) = open_control_stream(&conn).await.expect("control");
    let hello_id = send(
        &mut send_r,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client_a,
            token: Some(token_a),
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv_r).await;
    assert_eq!(hello_reply.id, hello_id);
    match hello_reply.reply {
        ServerReply::HelloAccepted {
            catalog, profiles, ..
        } => {
            assert_eq!(catalog.actions.len(), 19);
            assert_eq!(profiles, persisted_state);
            assert!(catalog.get(&imported_action.id).is_some());
            assert!(catalog.get(&saved_action.id).is_none());
        }
        other => panic!("expected hello_accepted after restart, got {other:?}"),
    }
    let mut events = accept_event_stream(&conn).await.expect("events");
    assert!(matches!(
        read_event(&mut events).await,
        ServerEvent::Snapshot { .. }
    ));

    std::fs::remove_file(&imported_output).expect("remove prior output");
    let (request_id, run_id, _) = execute(&mut send_r, &mut recv_r, "custom.imported").await;
    let outcome = expect_simple_run(&mut events, "custom.imported", request_id, run_id, 1, 2).await;
    assert!(outcome.is_success());
    assert_eq!(
        std::fs::read_to_string(&imported_output).expect("imported output after restart"),
        "imported-ok"
    );

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn folder_action_requires_existing_target_and_is_a_noop() {
    let data_dir = temp_data_dir("folder-action");
    let loaded = loopback_loaded("folder-action", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn).await.expect("control");
    let client = android_client(ClientId::new());
    let (_, initial) = pair_and_authenticate(&server, &mut send_a, &mut recv_a, &client).await;
    assert!(!initial.is_initialized());
    let mut events = accept_event_stream(&conn).await.expect("events");
    assert!(matches!(
        read_event(&mut events).await,
        ServerEvent::Snapshot { .. }
    ));

    let streaming = Profile::new(
        ProfileName::new("Streaming 15").expect("name"),
        GridLayout::KEYS_15,
    );
    let folder = Profile::new(
        ProfileName::new("Folder page").expect("name"),
        GridLayout::KEYS_15,
    );
    let folder_id = folder.id;
    let action = CustomAction {
        id: ActionId::new("custom.folder").expect("id"),
        name: DisplayName::new("Folder").expect("name"),
        description: None,
        icon: IconName::Folder,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![CustomActionStep::Folder {
            profile_id: folder_id,
        }],
    };
    let boot_id = send(
        &mut send_a,
        ClientRequest::ProfilesBootstrap {
            profiles: vec![streaming.clone(), folder],
            active_profile_id: Some(streaming.id),
            custom_actions: vec![action],
        },
    )
    .await;
    let boot_reply = read_reply(&mut recv_a).await;
    assert_eq!(boot_reply.id, boot_id);
    match boot_reply.reply {
        ServerReply::ProfilesAccepted { state, .. } => {
            assert_eq!(state.custom_actions.len(), 1);
            assert_eq!(state.profiles.len(), 2);
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    }
    let _ = read_custom_action_events(&mut events, 17, 1).await;

    // Navigation is client-side; a direct Execute is a harmless no-op so old or
    // scripted callers cannot open anything on the PC.
    let (request_id, run_id, _) = execute(&mut send_a, &mut recv_a, "custom.folder").await;
    let outcome = expect_simple_run(&mut events, "custom.folder", request_id, run_id, 1, 2).await;
    assert!(outcome.is_success(), "folder outcome: {outcome:?}");

    // A folder action whose target profile does not exist is rejected before
    // the state is persisted.
    let missing = CustomAction {
        id: ActionId::new("custom.folder.missing").expect("id"),
        name: DisplayName::new("Missing folder").expect("name"),
        description: None,
        icon: IconName::Folder,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![CustomActionStep::Folder {
            profile_id: ProfileId::new(),
        }],
    };
    let request_id = send(
        &mut send_a,
        ClientRequest::CustomActionSave { action: missing },
    )
    .await;
    let reply = read_reply(&mut recv_a).await;
    assert_eq!(reply.id, request_id);
    match reply.reply {
        ServerReply::Error { error } => {
            assert_eq!(error.code, ErrorCode::InvalidRequest);
            assert!(
                error.message.contains("folder target profile"),
                "unexpected error: {}",
                error.message
            );
        }
        other => panic!("expected folder target rejection, got {other:?}"),
    }

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_action_launch_step_executes_without_shell() {
    let data_dir = temp_data_dir("custom-launch");
    let loaded = loopback_loaded("custom-launch", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn).await.expect("control");
    let client = android_client(ClientId::new());
    let (_, initial) = pair_and_authenticate(&server, &mut send_a, &mut recv_a, &client).await;
    assert!(!initial.is_initialized());
    let mut events = accept_event_stream(&conn).await.expect("events");
    assert!(matches!(
        read_event(&mut events).await,
        ServerEvent::Snapshot { .. }
    ));

    let streaming = Profile::new(
        ProfileName::new("Streaming 15").expect("name"),
        GridLayout::KEYS_15,
    );
    let (launch_target, launch_args) = if cfg!(windows) {
        (
            "cmd".to_owned(),
            vec!["/C".to_owned(), "exit".to_owned(), "0".to_owned()],
        )
    } else {
        (
            "/bin/sh".to_owned(),
            vec!["-c".to_owned(), "exit 0".to_owned()],
        )
    };
    let action = CustomAction {
        id: ActionId::new("custom.launch").expect("id"),
        name: DisplayName::new("Launch no-op").expect("name"),
        description: None,
        icon: IconName::Command,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![CustomActionStep::Launch {
            target: launch_target,
            args: launch_args,
            delay_ms: 50,
        }],
    };
    let boot_id = send(
        &mut send_a,
        ClientRequest::ProfilesBootstrap {
            profiles: vec![streaming.clone()],
            active_profile_id: Some(streaming.id),
            custom_actions: vec![action],
        },
    )
    .await;
    let boot_reply = read_reply(&mut recv_a).await;
    assert_eq!(boot_reply.id, boot_id);
    match boot_reply.reply {
        ServerReply::ProfilesAccepted { state, .. } => {
            assert_eq!(state.custom_actions.len(), 1);
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    }
    let _ = read_custom_action_events(&mut events, 17, 1).await;

    let (request_id, run_id, _) = execute(&mut send_a, &mut recv_a, "custom.launch").await;
    let outcome = expect_simple_run(&mut events, "custom.launch", request_id, run_id, 1, 2).await;
    assert!(outcome.is_success(), "launch outcome: {outcome:?}");

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_action_wait_before_delay_runs_before_its_step() {
    let data_dir = temp_data_dir("custom-wait-before");
    let first = data_dir.join("wait-before-first.txt");
    let second = data_dir.join("wait-before-second.txt");
    let epoch_script = |path: &Path| {
        format!(
            "import time\nfrom pathlib import Path\nPath({:?}).write_text(str(int(time.time()*1000)), encoding='utf-8')\n",
            path.to_string_lossy()
        )
    };
    let loaded = loopback_loaded("custom-wait-before", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn).await.expect("control");
    let client = android_client(ClientId::new());
    let (_, initial) = pair_and_authenticate(&server, &mut send_a, &mut recv_a, &client).await;
    assert!(!initial.is_initialized());
    let mut events = accept_event_stream(&conn).await.expect("events");
    assert!(matches!(
        read_event(&mut events).await,
        ServerEvent::Snapshot { .. }
    ));

    let streaming = Profile::new(
        ProfileName::new("Streaming 15").expect("name"),
        GridLayout::KEYS_15,
    );
    // Step 1 runs immediately; step 2 has `delay_ms: 600`, which must wait
    // BEFORE step 2. If the delay were applied after step 2, both timestamps
    // would be almost identical despite the run still lasting ~600 ms longer.
    let action = CustomAction {
        id: ActionId::new("custom.wait_before").expect("id"),
        name: DisplayName::new("Wait before test").expect("name"),
        description: None,
        icon: IconName::Command,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![
            CustomActionStep::Script {
                language: ScriptLanguage::Python,
                code: epoch_script(&first),
                timeout_ms: Some(15_000),
                delay_ms: 0,
            },
            CustomActionStep::Script {
                language: ScriptLanguage::Python,
                code: epoch_script(&second),
                timeout_ms: Some(15_000),
                delay_ms: 600,
            },
        ],
    };
    let boot_id = send(
        &mut send_a,
        ClientRequest::ProfilesBootstrap {
            profiles: vec![streaming.clone()],
            active_profile_id: Some(streaming.id),
            custom_actions: vec![action],
        },
    )
    .await;
    let boot_reply = read_reply(&mut recv_a).await;
    assert_eq!(boot_reply.id, boot_id);
    match boot_reply.reply {
        ServerReply::ProfilesAccepted { state, .. } => {
            assert_eq!(state.custom_actions.len(), 1);
        }
        other => panic!("expected profiles_accepted, got {other:?}"),
    }
    let _ = read_custom_action_events(&mut events, 17, 1).await;

    let (request_id, run_id, _) = execute(&mut send_a, &mut recv_a, "custom.wait_before").await;
    let outcome =
        expect_simple_run(&mut events, "custom.wait_before", request_id, run_id, 1, 2).await;
    assert!(outcome.is_success(), "wait-before outcome: {outcome:?}");
    let first_ms: i64 = std::fs::read_to_string(&first)
        .expect("first timestamp")
        .trim()
        .parse()
        .expect("first ms");
    let second_ms: i64 = std::fs::read_to_string(&second)
        .expect("second timestamp")
        .trim()
        .parse()
        .expect("second ms");
    assert!(
        second_ms - first_ms >= 500,
        "step 2 must wait 600 ms before running; delta was {} ms",
        second_ms - first_ms
    );

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn action_delay_emits_countdown_events_in_order() {
    let data_dir = temp_data_dir("custom-countdown");
    let loaded = loopback_loaded("custom-countdown", PairingMode::Pin);
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts");
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let conn = connect(&endpoint, &server).await;
    let (mut send_a, mut recv_a) = open_control_stream(&conn).await.expect("control");
    let client = android_client(ClientId::new());
    let (_, initial) = pair_and_authenticate(&server, &mut send_a, &mut recv_a, &client).await;
    assert!(!initial.is_initialized());
    let mut events = accept_event_stream(&conn).await.expect("events");
    assert!(matches!(
        read_event(&mut events).await,
        ServerEvent::Snapshot { .. }
    ));

    let streaming = Profile::new(
        ProfileName::new("Streaming 15").expect("name"),
        GridLayout::KEYS_15,
    );
    let action = CustomAction {
        id: ActionId::new("custom.countdown").expect("id"),
        name: DisplayName::new("Countdown test").expect("name"),
        description: None,
        icon: IconName::Command,
        color: None,
        feedback: FeedbackMode::Momentary,
        animation: KeyAnimation::Classic,
        initial_active: false,
        concurrency: ConcurrencyPolicy::Drop,
        repeat_after_ms: None,
        steps: vec![CustomActionStep::Wait {
            ms: 600,
            style: WaitStyle::Ring,
        }],
    };
    let boot_id = send(
        &mut send_a,
        ClientRequest::ProfilesBootstrap {
            profiles: vec![streaming.clone()],
            active_profile_id: Some(streaming.id),
            custom_actions: vec![action],
        },
    )
    .await;
    let boot_reply = read_reply(&mut recv_a).await;
    assert_eq!(boot_reply.id, boot_id);
    let _ = read_custom_action_events(&mut events, 17, 1).await;

    let (request_id, run_id, _) = execute(&mut send_a, &mut recv_a, "custom.countdown").await;
    // Raw event order: running=true -> countdown(start) -> countdown(0) ->
    // running=false -> execution_finished. Countdown events are independent of
    // StateRevision.
    let first = read_event_raw(&mut events).await;
    assert_eq!(
        expect_state(&first, "custom.countdown", false, true),
        StateRevision::new(1)
    );
    match read_event_raw(&mut events).await {
        ServerEvent::ActionCountdown {
            action_id,
            remaining_ms,
            total_ms,
            style,
        } => {
            assert_eq!(action_id.as_str(), "custom.countdown");
            assert_eq!(remaining_ms, 600);
            assert_eq!(total_ms, Some(600));
            assert_eq!(style, WaitStyle::Ring);
        }
        other => panic!("expected countdown start, got {other:?}"),
    }
    match read_event_raw(&mut events).await {
        ServerEvent::ActionCountdown {
            action_id,
            remaining_ms,
            total_ms,
            style,
        } => {
            assert_eq!(action_id.as_str(), "custom.countdown");
            assert_eq!(remaining_ms, 0);
            assert_eq!(total_ms, None);
            assert_eq!(style, WaitStyle::Number);
        }
        other => panic!("expected countdown clear, got {other:?}"),
    }
    let second = read_event_raw(&mut events).await;
    assert_eq!(
        expect_state(&second, "custom.countdown", false, false),
        StateRevision::new(2)
    );
    let finished = read_event_raw(&mut events).await;
    assert!(expect_finished(&finished, request_id, run_id, "custom.countdown").is_success());

    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    endpoint.close(0, b"done");
    cleanup(&data_dir);
}

// ---------------------------------------------------------------------------
// mDNS advertisement (ignored by default: multicast loopback can be blocked).
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "multicast loopback may be unavailable on CI; run with --ignored"]
async fn mdns_advertises_server_identity_and_txt() {
    use streamdeck_discovery::{Browser, BrowserConfig, DiscoveryEvent};

    let data_dir = temp_data_dir("mdns");
    let mut loaded = loopback_loaded("mdns", PairingMode::Pin);
    loaded.config.discovery.enabled = true;
    loaded.config.discovery.host_ttl_secs = 10;
    loaded.config.discovery.other_ttl_secs = 10;
    let shutdown = CancellationToken::new();
    let server = serve(loaded, data_dir.clone(), shutdown.clone())
        .await
        .expect("server starts with mDNS");
    let expected_id = server.server_id();
    let expected_fp = server.fingerprint();
    let expected_port = server.local_addr().port();

    let (browser, mut events) = Browser::start(BrowserConfig::new()).expect("browser starts");
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut found = None;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(remaining.min(Duration::from_secs(2)), events.recv()).await {
            Ok(Some(DiscoveryEvent::Resolved(discovered))) => {
                if discovered.txt.server_id == expected_id {
                    found = Some(discovered);
                    break;
                }
            }
            Ok(Some(_)) | Err(_) => {}
            Ok(None) => break,
        }
    }
    let discovered = found.expect("server advertised over mDNS");
    assert_eq!(discovered.txt.name.as_str(), "Streaming Rig");
    assert_eq!(discovered.txt.fingerprint, expected_fp);
    assert_eq!(discovered.port, expected_port);
    assert_eq!(discovered.txt.pairing, PairingMode::Pin);
    assert_eq!(discovered.txt.server_id.to_string().len(), 36);
    assert!(
        discovered
            .instance_label
            .contains(&expected_id.as_uuid().simple().to_string()[..8]),
        "instance label: {}",
        discovered.instance_label
    );

    let _ = browser.shutdown().await;
    shutdown.cancel();
    server.shutdown().await.expect("shutdown");
    cleanup(&data_dir);
}

// ---------------------------------------------------------------------------
// GUI per-device PIN pairing (v0.4.0): entry takes precedence over legacy
// pairing mode, wrong PIN fails, "Ask on PC" uses the GUI approval channel.
// ---------------------------------------------------------------------------
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn device_pin_pairing_overrides_legacy_and_uses_gui_approval() {
    let data_dir = temp_data_dir("device-pin");
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let access_path = data_dir.join(DEVICE_ACCESS_FILE);
    {
        let store = DeviceAccessStore::load(access_path, 5, Duration::from_secs(30)).expect("load");
        store
            .add(
                "My phone",
                ExpectedPlatform::Phone,
                DeviceApproval::AskOnPc,
                &PairingPin::new("246810").expect("pin"),
            )
            .expect("add access entry");
    }
    // Legacy pairing is disabled and approval is auto in config; the device
    // entry must still force PIN mode and ask interactively via the GUI channel.
    let loaded = loopback_loaded("device-pin", PairingMode::Disabled);
    let mut server = serve_with_options(
        loaded,
        data_dir.clone(),
        CancellationToken::new(),
        ServeOptions {
            presentation: Presentation::Gui,
            seed_default_profile: false,
        },
    )
    .await
    .expect("GUI server starts");
    assert!(server.access().device_mode());
    assert_eq!(server.presence().len(), 0);
    let mut prompts = server
        .take_approval_prompts()
        .expect("GUI approval channel");
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let client_id = ClientId::new();
    let client = android_client(client_id);
    let conn = connect(&endpoint, &server).await;
    let (mut send_stream, mut recv_stream) =
        open_control_stream(&conn).await.expect("control stream");

    let hello_id = send(
        &mut send_stream,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: None,
        },
    )
    .await;
    let hello_reply = read_reply(&mut recv_stream).await;
    assert_eq!(hello_reply.id, hello_id);
    match hello_reply.reply {
        ServerReply::AuthRequired { pairing, .. } => assert_eq!(pairing, PairingMode::Pin),
        other => panic!("expected auth_required (Pin), got {other:?}"),
    }

    let wrong_id = send(
        &mut send_stream,
        ClientRequest::Pair {
            client: client.clone(),
            pin: PairingPin::new("000000").expect("pin"),
        },
    )
    .await;
    let wrong_reply = read_reply(&mut recv_stream).await;
    assert_eq!(wrong_reply.id, wrong_id);
    match wrong_reply.reply {
        ServerReply::Error { error } => assert_eq!(error.code, ErrorCode::PairingFailed),
        other => panic!("expected pairing_failed, got {other:?}"),
    }

    let pair_id = send(
        &mut send_stream,
        ClientRequest::Pair {
            client: client.clone(),
            pin: PairingPin::new("246810").expect("pin"),
        },
    )
    .await;
    let prompt = tokio::time::timeout(Duration::from_secs(5), prompts.recv())
        .await
        .expect("prompt timeout")
        .expect("prompt");
    assert!(
        prompt.summary.contains("My phone"),
        "prompt: {}",
        prompt.summary
    );
    assert!(
        prompt.summary.contains("Galaxy S25 Ultra"),
        "prompt: {}",
        prompt.summary
    );
    assert!(prompt.approve(), "approval reaches waiting pair handler");
    let pair_reply = read_reply(&mut recv_stream).await;
    assert_eq!(pair_reply.id, pair_id);
    let token = match pair_reply.reply {
        ServerReply::PairAccepted {
            client_id: got,
            token,
        } => {
            assert_eq!(got, client_id);
            token
        }
        other => panic!("expected pair_accepted, got {other:?}"),
    };
    let auth_id = send(
        &mut send_stream,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: client.clone(),
            token: Some(token),
        },
    )
    .await;
    let auth_reply = read_reply(&mut recv_stream).await;
    assert_eq!(auth_reply.id, auth_id);
    assert!(matches!(
        auth_reply.reply,
        ServerReply::HelloAccepted { .. }
    ));
    let mut events = accept_event_stream(&conn).await.expect("event stream");
    let first = tokio::time::timeout(
        Duration::from_secs(5),
        read_frame::<ServerEvent>(&mut events),
    )
    .await
    .expect("snapshot timeout")
    .expect("snapshot read")
    .expect("snapshot frame");
    assert!(matches!(first, ServerEvent::Snapshot { .. }));

    // Presence lists the phone with its app version/platform, and the access
    // entry is linked to the authenticated client.
    let clients = server.presence().snapshot();
    assert_eq!(clients.len(), 1);
    assert_eq!(clients[0].name, "Galaxy S25 Ultra");
    assert_eq!(clients[0].platform, "android");
    assert_eq!(clients[0].app_version, "0.1.0");
    assert_eq!(clients[0].client_id, client_id);
    let entry = &server.access().snapshot()[0];
    assert_eq!(entry.paired_client_id, Some(client_id));
    assert_eq!(
        entry.paired_client_name.as_deref(),
        Some("Galaxy S25 Ultra")
    );

    // A Phone entry must not switch PC clients to device-PIN pairing: with
    // legacy pairing disabled, a Windows client is still accepted without a
    // PIN while the Phone entry exists.
    let pc_id = ClientId::new();
    let pc_client = ClientInfo {
        client_id: pc_id,
        name: DisplayName::new("Test PC").expect("valid PC name"),
        platform: ClientPlatform::Windows,
        app_version: "0.3.0".to_owned(),
    };
    let pc_conn = connect(&endpoint, &server).await;
    let (mut pc_send, mut pc_recv) = open_control_stream(&pc_conn)
        .await
        .expect("PC control stream");
    let pc_hello_id = send(
        &mut pc_send,
        ClientRequest::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: pc_client,
            token: None,
        },
    )
    .await;
    let pc_reply = read_reply(&mut pc_recv).await;
    assert_eq!(pc_reply.id, pc_hello_id);
    assert!(
        matches!(pc_reply.reply, ServerReply::HelloAccepted { .. }),
        "Phone-only PIN entry must not require a PIN for a PC: {:?}",
        pc_reply.reply
    );
    let mut pc_events = accept_event_stream(&pc_conn)
        .await
        .expect("PC event stream");
    let _ = tokio::time::timeout(
        Duration::from_secs(5),
        read_frame::<ServerEvent>(&mut pc_events),
    )
    .await
    .expect("PC snapshot timeout")
    .expect("PC snapshot read")
    .expect("PC snapshot frame");
    assert_eq!(server.presence().len(), 2);

    assert!(server.presence().disconnect(&client_id));
    tokio::time::sleep(Duration::from_millis(100)).await;
    server.shutdown().await.expect("shutdown");
    cleanup(&data_dir);
}
