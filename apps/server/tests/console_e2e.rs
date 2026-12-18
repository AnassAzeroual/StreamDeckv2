//! End-to-end test of the real `streamdeck-server` binary with
//! `pairing_approval = "console"`:
//!
//! spawn the binary → read the startup banner + PIN from its stdout → connect
//! with a real pinned QUIC client → `Pair` with the PIN → wait for the console
//! approval prompt → type `y` on the child's stdin → `pair_accepted` →
//! `Hello` → snapshot → `Execute` a real Python script → `execution_finished`.
//!
//! Also checks that the console PIN is printed to stdout, never written to the
//! server log file, and that logging/script logs land under the data dir.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::manual_assert,
    clippy::match_wildcard_for_single_variants
)]

use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use sha2::{Digest as _, Sha256};
use streamdeck_protocol::{
    CertificateFingerprint, ClientId, ClientInfo, ClientPlatform, ClientRequest, DisplayName,
    ExecutionOutcome, PROTOCOL_VERSION, PairingPin, RequestFrame, RequestId, ServerEvent, ServerId,
    ServerReply,
};
use streamdeck_transport::{
    ClientEndpoint, accept_event_stream, open_control_stream, read_frame, write_frame,
};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    process::Command,
    sync::mpsc,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repo root")
}

fn free_loopback_udp_port() -> u16 {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind udp");
    let port = socket.local_addr().expect("local addr").port();
    drop(socket);
    port
}

/// Extract the six PIN digits that immediately follow `Pairing PIN:`.
///
/// The announcement line also contains numbers (`valid for 120 s`), so taking
/// all digits from the line is wrong.
fn extract_pin(line: &str) -> Option<String> {
    let rest = line.split_once("Pairing PIN:")?.1.trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (digits.len() == 6).then_some(digits)
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "streamdeck-server-console-{tag}-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

struct LineReader {
    rx: mpsc::UnboundedReceiver<String>,
    seen: Vec<String>,
}

impl LineReader {
    fn spawn<R: tokio::io::AsyncRead + Unpin + Send + 'static>(
        reader: R,
        label: &'static str,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(reader).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx.send(line).is_err() {
                    break;
                }
            }
            let _ = label;
        });
        Self {
            rx,
            seen: Vec::new(),
        }
    }

    /// Wait for the next line matching `predicate`, remembering everything seen
    /// (for diagnostics on failure).
    async fn wait_for(&mut self, what: &str, predicate: impl Fn(&str) -> bool) -> String {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                panic!(
                    "timed out waiting for {what}; seen so far:\n{}",
                    self.seen.join("\n")
                );
            }
            let Ok(next) = tokio::time::timeout(remaining, self.rx.recv()).await else {
                panic!(
                    "timed out waiting for {what}; seen so far:\n{}",
                    self.seen.join("\n")
                );
            };
            let Some(line) = next else {
                panic!(
                    "stream closed while waiting for {what}; seen so far:\n{}",
                    self.seen.join("\n")
                );
            };
            self.seen.push(line.clone());
            if predicate(&line) {
                return line;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn binary_console_approval_pair_execute_and_logs() {
    let repo = repo_root();
    let scripts = repo
        .join("apps")
        .join("server")
        .join("tests")
        .join("fixtures")
        .join("demo")
        .join("scripts")
        .to_string_lossy()
        .replace('\\', "/");
    let data_dir = temp_dir("data");
    let config_dir = temp_dir("config");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    let port = free_loopback_udp_port();
    let config_path = config_dir.join("server.toml");
    let config = format!(
        r#"
[identity]
name = "Console Test Rig"

[network]
bind = "127.0.0.1"
port = {port}
max_connections = 8
keepalive_secs = 5
idle_timeout_secs = 15

[discovery]
enabled = false
host_ttl_secs = 60
other_ttl_secs = 300

[security]
pairing = "pin"
pairing_approval = "console"
pairing_pin_ttl_secs = 120
max_pairing_attempts = 5
pairing_approval_timeout_secs = 20
dedupe_ttl_secs = 300

[runner]
script_root = "{scripts}"
max_output_bytes = 8192
default_timeout_ms = 30000
max_timeout_ms = 120000
max_parallel_scripts = 4

[logging]
level = "info"
file = true
script_logs = true

[[scripts]]
id = "hello_python"
runner = "python"
path = "examples/hello_python.py"
args = ["--from-streamdeck"]
timeout_ms = 10000
env = {{ STREAMDECK_DEMO = "1" }}

[[actions]]
id = "demo.python"
name = "Python"
description = "Run the demo Python script"
icon = "terminal"
feedback = "momentary"
concurrency = "drop"
enabled = true

[[actions.steps]]
type = "script"
script = "hello_python"
"#
    );
    std::fs::write(&config_path, config).expect("write config");

    let mut child = Command::new(env!("CARGO_BIN_EXE_streamdeck-server"))
        .arg("--config")
        .arg(&config_path)
        .arg("--data-dir")
        .arg(&data_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn streamdeck-server binary");
    let child_stdin = child.stdin.take().expect("child stdin");
    let mut stdout = LineReader::spawn(child.stdout.take().expect("child stdout"), "stdout");
    // Keep stderr drained so a chatty child can never block on a full pipe; the
    // collected lines are available for debugging via `_stderr.seen`.
    let _stderr = LineReader::spawn(child.stderr.take().expect("child stderr"), "stderr");

    // --- Startup banner + PIN from stdout -------------------------------
    let banner = stdout
        .wait_for("banner", |line| line.contains("is running"))
        .await;
    assert!(banner.contains("Console Test Rig"), "banner: {banner}");
    let listening = stdout
        .wait_for("listening line", |line| line.contains("listening:"))
        .await;
    assert!(
        listening.contains(&format!("127.0.0.1:{port}")),
        "listening line: {listening}"
    );
    let pairing_line = stdout
        .wait_for("pairing mode", |line| {
            line.contains("pairing:") && line.contains("PIN required")
        })
        .await;
    assert!(
        pairing_line.contains("console approval"),
        "pairing line: {pairing_line}"
    );
    let pin_line = stdout
        .wait_for("pairing PIN", |line| line.contains("Pairing PIN:"))
        .await;
    let pin = extract_pin(&pin_line).unwrap_or_else(|| panic!("six-digit PIN in {pin_line:?}"));

    // --- Server identity/TLS files are created under the data dir --------
    let identity_text =
        std::fs::read_to_string(data_dir.join("identity.json")).expect("identity.json");
    let identity_json: serde_json::Value =
        serde_json::from_str(&identity_text).expect("identity json");
    let server_id: ServerId = identity_json["server_id"]
        .as_str()
        .expect("server_id string")
        .parse()
        .expect("server id");
    let cert_der = std::fs::read(data_dir.join("tls").join("cert.der")).expect("cert.der");
    let digest: [u8; 32] = Sha256::digest(&cert_der).into();
    let fingerprint = CertificateFingerprint::from_bytes(digest);
    assert!(
        data_dir.join("tls").join("key.der").is_file(),
        "key.der created"
    );

    // --- Pair with console approval --------------------------------------
    let endpoint = ClientEndpoint::new().expect("client endpoint");
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let conn = tokio::time::timeout(
        Duration::from_secs(5),
        endpoint.connect(addr, server_id, fingerprint),
    )
    .await
    .expect("connect timeout")
    .expect("connect with pinned fingerprint");

    let client_id = ClientId::new();
    let client = ClientInfo {
        client_id,
        name: DisplayName::new("Galaxy S25 Ultra").expect("name"),
        platform: ClientPlatform::Android,
        app_version: "0.1.0".to_owned(),
    };

    let (mut send, mut recv) = open_control_stream(&conn).await.expect("control stream");
    let hello_id = RequestId::new();
    write_frame(
        &mut send,
        &RequestFrame {
            id: hello_id,
            request: ClientRequest::Hello {
                protocol_version: PROTOCOL_VERSION,
                client: client.clone(),
                token: None,
            },
        },
    )
    .await
    .expect("write hello");
    let hello_reply: streamdeck_protocol::ReplyFrame =
        tokio::time::timeout(Duration::from_secs(10), read_frame(&mut recv))
            .await
            .expect("reply timeout")
            .expect("reply read")
            .expect("reply frame");
    assert_eq!(hello_reply.id, hello_id);
    assert!(
        matches!(hello_reply.reply, ServerReply::AuthRequired { .. }),
        "expected auth_required, got {:?}",
        hello_reply.reply
    );

    let pair_id = RequestId::new();
    write_frame(
        &mut send,
        &RequestFrame {
            id: pair_id,
            request: ClientRequest::Pair {
                client: client.clone(),
                pin: PairingPin::new(pin.clone()).expect("valid pin"),
            },
        },
    )
    .await
    .expect("write pair");

    // The server prints the approval prompt (PIN never appears in the prompt).
    let prompt_line = stdout
        .wait_for("console approval prompt", |line| {
            line.contains("Approve this pairing?")
        })
        .await;
    assert!(
        !prompt_line.contains(&pin),
        "the prompt must not echo the PIN: {prompt_line}"
    );
    assert!(
        stdout
            .seen
            .iter()
            .any(|line| line.contains("Client \"Galaxy S25 Ultra\"") && line.contains("android")),
        "prompt should describe the client: {:?}",
        stdout.seen
    );

    // Approve on the child's stdin.
    let mut stdin = child_stdin;
    stdin.write_all(b"y\n").await.expect("write approval");
    stdin.flush().await.expect("flush approval");

    let pair_reply: streamdeck_protocol::ReplyFrame =
        tokio::time::timeout(Duration::from_secs(20), read_frame(&mut recv))
            .await
            .expect("pair reply timeout")
            .expect("pair reply read")
            .expect("pair reply frame");
    assert_eq!(pair_reply.id, pair_id);
    let token = match pair_reply.reply {
        ServerReply::PairAccepted {
            client_id: got,
            token,
        } => {
            assert_eq!(got, client_id);
            assert!(token.expose_secret().len() >= 43);
            token
        }
        other => panic!("expected pair_accepted after console approval, got {other:?}"),
    };

    // New PIN is printed after pairing (rotation).
    let rotated_line = stdout
        .wait_for("rotated PIN", |line| line.contains("Pairing PIN:"))
        .await;
    let rotated_pin = extract_pin(&rotated_line)
        .unwrap_or_else(|| panic!("six-digit rotated PIN in {rotated_line:?}"));
    assert_ne!(
        rotated_pin, pin,
        "PIN must rotate after a successful pairing"
    );

    // --- Hello with the new token, snapshot, execute real script ----------
    let auth_id = RequestId::new();
    write_frame(
        &mut send,
        &RequestFrame {
            id: auth_id,
            request: ClientRequest::Hello {
                protocol_version: PROTOCOL_VERSION,
                client: client.clone(),
                token: Some(token.clone()),
            },
        },
    )
    .await
    .expect("write auth hello");
    let auth_reply: streamdeck_protocol::ReplyFrame =
        tokio::time::timeout(Duration::from_secs(10), read_frame(&mut recv))
            .await
            .expect("auth reply timeout")
            .expect("auth reply read")
            .expect("auth reply frame");
    assert_eq!(auth_reply.id, auth_id);
    match auth_reply.reply {
        ServerReply::HelloAccepted { catalog, .. } => assert_eq!(catalog.actions.len(), 1),
        other => panic!("expected hello_accepted, got {other:?}"),
    }
    let mut events = accept_event_stream(&conn).await.expect("event stream");
    let first: ServerEvent = tokio::time::timeout(Duration::from_secs(10), read_frame(&mut events))
        .await
        .expect("snapshot timeout")
        .expect("snapshot read")
        .expect("snapshot frame");
    assert!(
        matches!(first, ServerEvent::Snapshot { .. }),
        "first event: {first:?}"
    );

    let exec_id = RequestId::new();
    write_frame(
        &mut send,
        &RequestFrame {
            id: exec_id,
            request: ClientRequest::Execute {
                action_id: "demo.python".parse().expect("action id"),
            },
        },
    )
    .await
    .expect("write execute");
    let exec_reply: streamdeck_protocol::ReplyFrame =
        tokio::time::timeout(Duration::from_secs(10), read_frame(&mut recv))
            .await
            .expect("exec reply timeout")
            .expect("exec reply read")
            .expect("exec reply frame");
    assert_eq!(exec_reply.id, exec_id);
    let run_id = match exec_reply.reply {
        ServerReply::ExecuteAccepted { run_id, .. } => run_id,
        other => panic!("expected execute_accepted, got {other:?}"),
    };
    let mut outcome = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while outcome.is_none() {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let event: ServerEvent = tokio::time::timeout(remaining, read_frame(&mut events))
            .await
            .expect("event timeout")
            .expect("event read")
            .expect("event frame");
        if let ServerEvent::ExecutionFinished {
            run_id: finished_run,
            outcome: finished_outcome,
            ..
        } = event
        {
            assert_eq!(finished_run, run_id);
            outcome = Some(finished_outcome);
        }
    }
    assert_eq!(outcome, Some(ExecutionOutcome::Succeeded));

    // --- Logs: per-run capture exists; server.log exists; PIN not logged ---
    let run_log = data_dir
        .join("logs")
        .join("scripts")
        .join(format!("{run_id}.log"));
    let run_log_text = std::fs::read_to_string(&run_log).expect("per-run script log");
    assert!(run_log_text.contains("hello from Python"));
    assert!(run_log_text.contains("--from-streamdeck"));

    let server_log_path = data_dir.join("logs").join("server.log");
    // The non-blocking file appender flushes on a short interval; poll briefly.
    let mut server_log = String::new();
    for _ in 0..30 {
        if let Ok(text) = std::fs::read_to_string(&server_log_path) {
            server_log = text;
            if server_log.contains("session authenticated") {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        server_log.contains("session authenticated"),
        "server.log should capture structured events; got: {server_log}"
    );
    assert!(
        !server_log.contains(&pin),
        "the pairing PIN must never be written to the log file"
    );
    assert!(
        !server_log.contains(token.expose_secret()),
        "the client token must never be written to the log file"
    );

    // --- Cleanup: closing the connection ends the session; kill the child --
    endpoint.close(0, b"done");
    let _ = child.kill().await;
    let _ = child.wait().await;
    let _ = tokio::fs::remove_dir_all(&data_dir).await;
    let _ = tokio::fs::remove_dir_all(&config_dir).await;
}
