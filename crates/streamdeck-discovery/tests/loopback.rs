//! Loopback mDNS integration test: advertise, browse, republish, verify, remove.
//!
//! These tests use real multicast on the local host and are therefore marked
//! `#[ignore]`; run them explicitly where multicast loopback is available:
//! `cargo test -p streamdeck-discovery -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use streamdeck_discovery::{
    Advertiser, Browser, BrowserConfig, DISCOVERY_EVENT_BUFFER, DiscoveryEvent, DiscoveryOptions,
};
use streamdeck_protocol::{
    CertificateFingerprint, DiscoveryTxt, DisplayName, PROTOCOL_VERSION, PairingMode, ServerId,
    ServerPlatform, TransportProtocol, mdns_instance_name,
};
use tokio::sync::mpsc;

fn sample_txt(pairing: PairingMode) -> DiscoveryTxt {
    DiscoveryTxt {
        server_id: ServerId::new(),
        name: DisplayName::new("Studio PC").expect("display name"),
        protocol_version: PROTOCOL_VERSION,
        protocol: TransportProtocol::Quic,
        fingerprint: CertificateFingerprint::from_bytes([0x5a; 32]),
        pairing,
        platform: ServerPlatform::Windows,
    }
}

/// Wait until `predicate` matches an event, panicking on timeout or channel
/// closure. Events that do not match are discarded.
async fn wait_for<F>(
    events: &mut mpsc::Receiver<DiscoveryEvent>,
    timeout: Duration,
    mut predicate: F,
) -> DiscoveryEvent
where
    F: FnMut(&DiscoveryEvent) -> bool,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(
            !remaining.is_zero(),
            "timed out waiting for a matching discovery event"
        );
        match tokio::time::timeout(remaining, events.recv()).await {
            Ok(Some(event)) => {
                if predicate(&event) {
                    return event;
                }
            }
            Ok(None) => panic!("discovery event channel closed unexpectedly"),
            Err(elapsed) => panic!("timed out waiting for a matching discovery event: {elapsed}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires multicast loopback; run with --ignored"]
async fn advertise_browse_update_verify_and_remove_roundtrip() {
    let txt = sample_txt(PairingMode::Pin);
    let server_id = txt.server_id;
    let expected_instance = mdns_instance_name(&txt.name, server_id);
    let expected_fullname = format!("{expected_instance}._streamdeck._udp.local.");

    let advertiser =
        Advertiser::start(txt.clone(), 41920, DiscoveryOptions::default()).expect("advertise");
    assert_eq!(advertiser.fullname(), expected_fullname);
    assert_eq!(advertiser.server_id(), server_id);
    assert_eq!(advertiser.port(), 41920);
    assert!(!advertiser.status().name_conflict);

    let (browser, mut events) = Browser::start(BrowserConfig::default()).expect("browser");
    assert_eq!(DISCOVERY_EVENT_BUFFER, 256);

    // 1. The browser resolves our own advertisement with matching TXT/port.
    let event = wait_for(&mut events, Duration::from_secs(10), |event| {
        matches!(event, DiscoveryEvent::Resolved(server) if server.txt.server_id == server_id)
    })
    .await;
    let DiscoveryEvent::Resolved(resolved) = event else {
        panic!("expected Resolved");
    };
    assert_eq!(resolved.txt, txt);
    assert_eq!(resolved.port, 41920);
    assert_eq!(resolved.fullname, expected_fullname);
    assert_eq!(resolved.instance_label, expected_instance);
    assert!(resolved.hostname.starts_with("sd-"));
    assert!(resolved.hostname.ends_with(".local."));
    assert!(
        !resolved.addresses.is_empty(),
        "expected a resolved address"
    );
    assert_eq!(
        resolved.primary_address(),
        resolved.addresses.first().copied()
    );

    // 2. Republishing changed TXT metadata updates the same service.
    let mut updated = txt.clone();
    updated.pairing = PairingMode::Disabled;
    advertiser.update(updated.clone()).expect("republish");
    let event = wait_for(&mut events, Duration::from_secs(10), |event| {
        matches!(
            event,
            DiscoveryEvent::Resolved(server)
                if server.txt.server_id == server_id
                    && server.txt.pairing == PairingMode::Disabled
        )
    })
    .await;
    let DiscoveryEvent::Resolved(updated_server) = event else {
        panic!("expected Resolved after update");
    };
    assert_eq!(updated_server.txt, updated);
    assert_eq!(updated_server.fullname, expected_fullname);

    // 3. Verify while the server is alive asks for a refresh and must not
    //    remove the service. (The refresh itself is allowed to re-resolve.)
    browser
        .verify(&updated_server.fullname)
        .await
        .expect("verify");
    tokio::time::sleep(Duration::from_millis(500)).await;

    // 4. Graceful shutdown sends a goodbye; the browser removes the instance and
    //    recovers the server ID from the stored fullname.
    advertiser.shutdown().await.expect("shutdown advertiser");
    let event = wait_for(&mut events, Duration::from_secs(10), |event| {
        matches!(event, DiscoveryEvent::Removed { fullname, .. } if fullname == &updated_server.fullname)
    })
    .await;
    match event {
        DiscoveryEvent::Removed { server_id: got, .. } => {
            assert_eq!(
                got,
                Some(server_id),
                "server id recovered from stored fullname"
            );
        }
        other => panic!("expected Removed, got {other:?}"),
    }

    browser.shutdown().await.expect("shutdown browser");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires multicast loopback; run with --ignored"]
async fn incompatible_protocol_version_is_reported_not_resolved() {
    let mut txt = sample_txt(PairingMode::Pin);
    txt.protocol_version = PROTOCOL_VERSION + 1;
    let server_id = txt.server_id;

    let advertiser = Advertiser::start(txt, 41920, DiscoveryOptions::default()).expect("advertise");
    let (browser, mut events) = Browser::start(BrowserConfig::default()).expect("browser");

    let event = wait_for(&mut events, Duration::from_secs(10), |event| {
        matches!(event, DiscoveryEvent::Resolved(server) if server.txt.server_id == server_id)
            || matches!(
                event,
                DiscoveryEvent::Incompatible {
                    server_id: Some(id),
                    ..
                } if *id == server_id
            )
    })
    .await;

    match event {
        DiscoveryEvent::Incompatible {
            reason,
            server_id: reported,
            ..
        } => {
            assert_eq!(reported, Some(server_id));
            assert!(
                reason.contains("protocol version"),
                "unexpected reason: {reason}"
            );
        }
        other => panic!("incompatible server must not be reported as connectable: {other:?}"),
    }

    advertiser.shutdown().await.expect("shutdown advertiser");
    browser.shutdown().await.expect("shutdown browser");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires multicast loopback; run with --ignored"]
async fn advertises_supported_protocols_as_separate_compatible_aliases() {
    let txt = sample_txt(PairingMode::Pin);
    let server_id = txt.server_id;
    let advertiser = Advertiser::start_with_supported_protocols(
        txt.clone(),
        41920,
        DiscoveryOptions::default(),
        &[7, 8, 9],
    )
    .expect("advertise both protocols");
    let (browser, mut events) = Browser::start(BrowserConfig::default()).expect("browser");

    let mut seen = Vec::new();
    while seen.len() < 3 {
        let event = wait_for(&mut events, Duration::from_secs(10), |event| {
            matches!(event, DiscoveryEvent::Resolved(server) if server.txt.server_id == server_id)
        })
        .await;
        if let DiscoveryEvent::Resolved(server) = event
            && !seen.contains(&server.txt.protocol_version)
        {
            seen.push(server.txt.protocol_version);
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, [7, 8, 9]);

    let mut updated = txt.clone();
    updated.pairing = PairingMode::Disabled;
    advertiser.update(updated.clone()).expect("update aliases");
    let mut updated_seen = Vec::new();
    while updated_seen.len() < 3 {
        let event = wait_for(&mut events, Duration::from_secs(10), |event| {
            matches!(
                event,
                DiscoveryEvent::Resolved(server)
                    if server.txt.server_id == server_id
                        && server.txt.pairing == PairingMode::Disabled
            )
        })
        .await;
        if let DiscoveryEvent::Resolved(server) = event
            && !updated_seen.contains(&server.txt.protocol_version)
        {
            updated_seen.push(server.txt.protocol_version);
        }
    }
    updated_seen.sort_unstable();
    assert_eq!(updated_seen, [7, 8, 9]);

    advertiser.shutdown().await.expect("shutdown advertiser");
    browser.shutdown().await.expect("shutdown browser");
}
