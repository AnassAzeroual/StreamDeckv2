# ADR-0002: QUIC over UDP with mDNS discovery

- Status: Accepted
- Date: 2026-12-17

## Context

The brief requires Tokio + UDP for low-latency, asynchronous LAN communication,
high reliability, and resilience to DHCP/IP changes. Actions must not be lost or
double-executed; state must stay consistent; a client must never be able to
trigger unauthenticated macros. The phone and PC may be on lossy Wi-Fi. A custom
UDP protocol would have to provide reliability, ordering, retransmission,
congestion control, MTU handling, replay protection, and encryption.

## Decision

Use **mDNS/DNS-SD (`mdns-sd` 0.23)** for discovery and **QUIC v1 over UDP
(`quinn` 0.11 + `rustls` 0.23 + `rcgen` 0.14)** for all application traffic.

- Service type `_streamdeck._udp.local.`; UDP port 41920 (configurable; mDNS SRV).
- ALPN `streamdeck/1` (protocol v2 used `streamdeck/2`; protocol v3 used `streamdeck/3`; protocol v4 used `streamdeck/4`; current protocol v5 uses `streamdeck/5`), TLS 1.3 only, self-signed server certificate pinned by
  SHA-256 advertised in mDNS TXT; custom verifier, no CA/platform trust store.
- Control: client-initiated bidirectional stream of length-prefixed JSON frames.
  Events: server-initiated unidirectional stream (snapshot first, then deltas and
  feedback).
- Reliability/ordering/retransmission/congestion/MTU are QUIC's responsibility.
  Idempotency is still enforced at the application layer with `RequestId`.
- mDNS naming: stable server UUID + configurable display name; instance
  `<name> [<id8>]`; host `sd-<uuid>.local.`; TXT carries identity, protocol
  version, cert fingerprint, pairing mode, platform. Address auto-update and
  active `verify()` handle IP changes.

QUIC datagrams, 0-RTT, and >1 RTT handshake optimizations are deliberately not
used in v1 (state-changing commands must not be replayable; control messages are
tiny).

## Consequences

Positive:

- Meets "Tokio + UDP" literally: quinn uses Tokio UDP sockets; no TCP listener.
- Production-grade security and reliability without inventing a protocol; TLS 1.3
  encryption, AEAD, replay protection, key update, and congestion control come
  for free.
- Ordered streams avoid application-level sequence/ack/fragment logic; large future
  payloads can use separate streams without blocking control.
- Path migration/keepalive and mDNS `addr_auto` address the dynamic-IP
  requirement; reconnect + snapshot repairs state.
- Android feasibility: quinn-udp has Android support, ring cross-compiles with the
  NDK; no platform verifier/JNI.

Negative / risks:

- First connection pays a 1-RTT TLS/QUIC handshake; discovery itself takes ~1–2 s
  (mDNS probing/announcements). Acceptable for a controller; reconnect with a
  cached address is ~1 RTT.
- Cert rotation invalidates pinned clients; identity persistence and explicit
  re-pairing are required.
- Android GSO/large-payload quirks have upstream reports; v1 keeps messages small
  and tests on device.
- mDNS is link-local and spoofable; it is only a hint, not a trust anchor.
- Windows firewall must allow UDP 41920 + 5353 on Private networks.

## Alternatives considered

- **Raw UDP + custom reliable layer:** rejected; weeks of protocol design and
  crypto risk for no benefit.
- **TCP/WebSocket control + UDP commands:** two transports, firewall/reconnect
  complexity, no LAN latency win.
- **HTTP/REST or WebSocket only:** violates UDP requirement, adds server/port/TLS
  certificate/CA burden, and head-of-line issues for events; no.
- **QUIC datagrams for commands:** unreliable input would need app ACKs anyway;
  reliable streams are simpler and small.

## Follow-ups

- Keepalive 5 s, idle 15 s; reconnect backoff 250 ms → 5 s jitter.
- Loopback and real-device tests for pinning, address change, DMZ/firewall.
- Pairing hardening (QR/PAKE) to reduce first-pair TOFU risk; see ADR-0004.
