# Transport & Discovery Research — StreamDeck v2

> **Lead note — how the final design applied this research (2026-12-17).**
> The QUIC-over-UDP recommendation, certificate pinning, mDNS naming/address
> strategy, TTLs, `verify()`, Android MulticastLock and Kotlin-in-`gen/android`
> approach were adopted. The final frozen schema in
> [protocol.md](../protocol.md) differs in a few naming details: server IDs are
> UUIDs (host `sd-<uuid-simple>.local.`, TLS SAN `<uuid-simple>.streamdeck.local`),
> TXT is `id/name/proto/pv/fp/pair/os` with `pair=pin|disabled`, ALPN was
> `streamdeck/1` in v1 (v2 used `streamdeck/2`/`pv=2`; current v3 uses `streamdeck/3`/`pv=3`), and the
> default port is 41920. The final Android decision keeps
> Tauri 2.13.1's targetSdk **37** and implements `ACCESS_LOCAL_NETWORK` at runtime
> (with targetSdk 36 as a documented fallback) instead of the target-36 assumption
> below; see [architecture.md §5.6](../architecture.md) and
> [android-setup.md](../android-setup.md).

Status: 2026-12-17. Target: Rust 1.98.1 host (Windows), PC server, Tauri v2 + Rust Android client.
Scope: mDNS zero-config discovery, app transport over UDP, Android/Tauri constraints, pairing and security.
Everything below was checked against the actual crate sources and a Windows loopback build unless marked **unverified**.

## 0. Verification status

- **Verified:** mdns-sd 0.23.0 API read from source; advertise + browse compiled and run on this Windows host (own service resolved with TXT and port). quinn 0.11.12 + rustls 0.23.49 + rcgen 0.14.12 compiled; loopback QUIC handshake with pinned self-signed cert, framed JSON exchange, and wrong-pin rejection. Dependency tree: no `aws-lc-rs`, no `rustls-platform-verifier`, `ring` only (`quinn-udp 0.5.16`, `quinn-proto 0.11.19`, `tokio 1.54.2`).
- **Not verified:** Android build/run (no SDK/NDK on this host; only `x86_64-pc-windows-msvc` installed) and cross-device LAN mDNS (loopback only) — Android findings come from crate source, Android docs and real Tauri+mdns-sd projects.

## 1. Decisions (TL;DR)

- **Discovery: `mdns-sd 0.23.0`**, service type `_streamdeck._udp.local.` (`_udp` is required because the app transport is QUIC/UDP).
- **Identity:** 128-bit random `server_id` (32 lowercase hex) generated once and persisted; instance name `<Display Name> [<id8>]`; mDNS host `<server_id>.local.`; TXT `id`, `name`, `fp`, `v`, `pair`.
- **Transport: QUIC over UDP (option A)** — `quinn 0.11.12` + `rustls 0.23.49` (ring provider) + `rcgen 0.14.12`; ALPN `streamdeck/1`; UDP port `41920`; self-signed ECDSA cert whose SHA-256 is pinned via mDNS TXT; first-time pairing issues a 256-bit device token.
- **This satisfies “Tokio + UDP”**: quinn runs on Tokio `UdpSocket`s and the wire protocol is UDP; the only non-Tokio piece is mdns-sd's own daemon thread, bridged by `flume` channels (`recv_async`).
- **Custom reliable UDP (option B): rejected** (see §3.1).
- **Android v1:** target SDK 36 (Play requires 36 from 2026-08-31); local-network access is then implicit with `INTERNET`; only requirement is a Wi-Fi `MulticastLock` held from Kotlin. Target SDK 37 (Android 17) later requires the `ACCESS_LOCAL_NETWORK` runtime permission.

## 2. Discovery — mdns-sd 0.23.0

### 2.1 Verified API facts

- Daemon: background thread + cloneable handle + flume channels; `new()` binds UDP 5353 and errors only if **both** v4 and v6 sockets fail (0.22+); `status()` → `DaemonStatus::Running(RunningState)` (socket binds, per-interface joins) for diagnostics.
- `register()` probes 3×250 ms (done at T+750 ms), then announces at once and again ~1.1 s later: first discovery ≈1 s is normal. `browse()` auto-resolves instances and emits `ServiceFound` → `ServiceResolved(Box<ResolvedService>)` → `ServiceRemoved`; channel capacity is 1000 and **the subscription closes if it fills** — drain promptly and re-browse if `recv_async` ends; re-browsing the same type replaces the receiver.
- `ResolvedService`: `fullname`, `host`, `port`, `addresses: HashSet<ScopedIp>`, `txt_properties`; helpers `get_addresses_v4()`, `get_property_val_str(key)` (`Option<&str>`), `get_hostname()`, `get_fullname()`, `get_port()`.
- TTL/refresh: defaults 120 s (SRV/A/AAAA) and 4500 s (PTR/TXT); setters accept 10..=2^31-1; refresh queries at **80 %** of TTL, expiry at 100 %. `verify(fullname, timeout)` re-queries SRV+address and flushes (emitting `ServiceRemoved`) if unanswered — call it after a failed connect to kill a stale cached IP.
- Interfaces: default **all** (loopback included); `enable_interface`/`disable_interface` are applied in order (later wins); `IfKind` = `All`, `IPv4`, `IPv6`, `Name`, `Addr`, `LoopbackV4/V6`, `IndexV4/V6`, `Predicate(IfPredicate::new(|intf| ...))`; per-service `set_interfaces(...)` also exists.
- Conflicts: instance `foo` → `foo (2)`, hostname `foo.local.` → `foo-2.local.`, delivered as `DaemonEvent::NameChange(DnsNameChange { original, new_name, rr_type, intf_name })`; `register()` again re-announces; `unregister(fullname)` sends goodbyes (use the renamed name).
- Limits/errors: service label `streamdeck` fits `SERVICE_NAME_LEN_MAX_DEFAULT = 15`; instance label ≤63 wire bytes; TXT key ASCII without `=`, entry ≤255 bytes; default packet 1452 B (`set_max_packet_size` can raise it). Errors: `Msg` (bad names/TTL), `Again` (queue full), `DaemonShutdown`. `browse`/`register` require `._udp.local.`/`._tcp.local.` and a host ending `.local.`. 0.23.0 removed subtype reporting from `browse` (use `browse_with(..., BrowseOptions::new().with_live_subtypes(true))` if ever needed; not used here).

### 2.2 Naming scheme for multiple distinguishable PCs

```
service type : _streamdeck._udp.local.
instance     : "<Display Name> [<id8>]"      e.g.  "Studio PC [3f9a1c02]"
host         : "<server_id>.local."          e.g.  "3f9a1c02...e7.local."   (32 hex)
TXT          : id=<32 hex>  name=<display name>  fp=<64 hex SHA-256 cert DER>  v=1  pair=0|1
port         : SRV (41920 by default)
```

- `server_id` is a 128-bit random value generated on first launch and stored with the config; it is the stable key clients store pairings against. `id8` in the instance name is only human disambiguation. Multiple PCs never collide because the suffix differs; mDNS conflict resolution is the last resort and only changes the display label.
- **Pitfall (verified in source):** do not end the instance name with ` (<digits>)`. `name_change()` parses a trailing `" (N)"` as its own conflict counter and increments it, so `"PC (12345678)"` would be renamed by conflict resolution to `"PC (12345679)"`. Brackets (`[id8]`) avoid this. Clients must key on TXT `id`, not on the instance label.
- Host name is deliberately not the OS hostname (`DESKTOP-ABC.local.` may be claimed by the OS responder): `<server_id>.local.` is unique and never parses as a `-N` conflict suffix. Keep display name ASCII and truncate to ≤ 40 bytes before appending ` [id8]` (≤ 63-byte label); `name` in TXT lets the readable name survive any instance rename — normalize/escape before UI display.
- Client dedupes by `id`, merges alternative addresses, and treats the same `id` with a different `fp` as a security event, not a second server. TXT holds no secrets: `fp` is public, `pair` only says whether the pairing window is open; never put codes or tokens in TXT.

### 2.3 Dynamic IP / rebinding behavior

- **Server:** bind QUIC to wildcard `0.0.0.0:41920` so the listening socket survives IP changes (no rebind). `enable_addr_auto()` + 5 s IP check + cache-flush announcements update A/AAAA within roughly 5–10 s. Use `set_host_ttl(60)` (or 30) so clients that missed the announcement flush stale addresses without waiting the default 120 s; `set_other_ttl(300)` shortens PTR/TXT staleness. Clients refresh at 80 % of TTL while browsing.
- **Client:** on connect failure, retry other addresses, then call `verify(fullname, 3 s)` to force a fresh SRV/address lookup; if the peer really moved, the new announcement/resolution updates the cache and `ServiceResolved` fires again. If `ServiceRemoved` fires, show offline and keep the last address for manual retry.
- **Existing QUIC connections / topology:** a server IP change breaks the client's path (re-resolve + reconnect); a client IP change can migrate (QUIC path migration) or simply reconnect — call `Endpoint::rebind(std::net::UdpSocket)` after an Android network change before reconnecting. Keepalive 5 s + idle timeout 15 s detects dead paths; wildcard server bind accepts reconnects from a new client IP. mDNS is link-local and does not cross VLANs/subnets: keep a manual “add PC by IP:port” + QR fallback and let saved servers connect directly.

### 2.4 Android viability and constraints

- Pure Rust is viable: mdns-sd 0.23.0 depends on `if-addrs 0.15` (explicit `target_os = "android"` code), `mio`, `socket2`, `socket-pktinfo` (Unix `IP_PKTINFO`/`IPV6_RECVPKTINFO`; no Android exclusion) and no JNI; all are Android-capable by cfg, though compilation on Android is **unverified here**. Upstream README names macOS/Linux/Windows and CI covers Linux/Windows/macOS only, so treat Android as community-tested; pin the version.
- **Mandatory runtime step: a Wi-Fi `MulticastLock`.** Android's Wi-Fi stack drops multicast not addressed to the device; without the lock the daemon starts, sends queries and never resolves anything (exactly what Tauri projects using mdns-sd report). `WifiManager.MulticastLock` docs: “Normally the Wifi stack filters out packets not explicitly addressed to this device. Acquiring a MulticastLock will cause the stack to receive packets addressed to multicast addresses.” Permission: `android.permission.CHANGE_WIFI_MULTICAST_STATE` (“Allows applications to enter Wi-Fi Multicast mode”); also declare `ACCESS_WIFI_STATE`, `INTERNET`, `ACCESS_NETWORK_STATE`. Hold the lock only while foreground discovery/connection is active (documented battery drain); release in `onPause`, re-acquire in `onResume` (same pattern as Outl and agaric).
- **Android 17 (API 37) local-network permission:** enforced for apps targeting 37+; raw mDNS sockets *and* `NsdManager` are covered. `ACCESS_LOCAL_NETWORK` is a runtime permission in the `NEARBY_DEVICES` group; for target-37 apps LAN is blocked by default, and the earlier Android 16 opt-in surfaced `EPERM`/`ECONNABORTED` when denied. **If targeting SDK 36 or lower, local network access is implicitly granted via `INTERNET`; Android docs explicitly say not to declare or request `ACCESS_LOCAL_NETWORK` in that case.** Plan for API 37 later: either request `ACCESS_LOCAL_NETWORK` at runtime, or use the system `NsdManager` picker path (which would replace mdns-sd on Android). Target 36 is compliant with Play from 2026-08-31, so v1 should stay on 36.
- **Interface selection on Android:** disable cellular/VPN/p2p noise and restrict to Wi-Fi station interfaces. Verified-compiling snippet:
  ```rust
  daemon.disable_interface(mdns_sd::IfKind::All)?;
  daemon.enable_interface(mdns_sd::IfKind::Predicate(mdns_sd::IfPredicate::new(|intf| {
      (intf.name.starts_with("wlan") || intf.name.starts_with("eth"))
          && !intf.name.starts_with("p2p")
          && intf.ip().is_ipv4()
  })))?;
  ```
  Disabling `All` also drops loopback; that is fine for an Android client. Interface names vary by OEM (`wlan0`, `swlan0`, …), hence the predicate rather than a fixed name.
- Known Android issues: Android 13's `MdnsDiscoveryManager` sent known answers with an impossible TTL, suppressing all answers and dropping the service every 2 min — fixed in **0.22.0** (#537/#539); the publish/unpublish “flip-flop” was fixed earlier (#350/#352). No open Android-only blocker found in 0.23.0. `verify()` and cache-flush behavior are the tools for the remaining stale-IP cases.
- Tauri Android wiring: `tauri::async_runtime` is the Tokio runtime (Tauri docs). Create the mdns daemon and QUIC endpoint inside `setup`/async commands/`tauri::async_runtime::spawn`, never in a static initializer. Edit the generated Android project (`src-tauri/gen/android/app/src/main/AndroidManifest.xml`, `.../java/<pkg>/MainActivity.kt`); **re-running `tauri android init` can overwrite those edits** (community reports; Tauri docs say init recreates the projects), so commit them and script the patch. Kotlin `MainActivity : TauriActivity()` override pattern (from Outl, slightly trimmed):
  ```kotlin
  class MainActivity : TauriActivity() {
    private var lock: WifiManager.MulticastLock? = null
    override fun onResume() {
      super.onResume()
      val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager ?: return
      lock = wifi.createMulticastLock("streamdeck-mdns").apply { setReferenceCounted(false); acquire() }
    }
    override fun onPause() {
      lock?.takeIf { it.isHeld }?.release(); lock = null
      super.onPause()
    }
  }
  ```
  Wrap lock calls in try/catch (OEMs may refuse); discovery degrades, manual connect still works. A Kotlin-side lock needs no JNI; acquiring it from Rust instead requires `JNI_OnLoad`/Android context and has known Tauri/tao `ndk_context` abort pitfalls (agaric) — avoid for v1.
- Tauri Android prerequisites: Android Studio SDK (platform, platform-tools, build-tools, command-line tools), NDK side-by-side, `ANDROID_HOME`/`NDK_HOME`/`JAVA_HOME`, and `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`. `ring 0.17` builds via `cc` with the NDK clang toolchain (no CMake; expected, **unverified here**); Tauri 2.13.1 requires Rust 1.92+, rcgen 1.88+, quinn 1.85+, so Rust 1.98.1 is fine.

### 2.5 Minimal verified snippets (Windows compile + loopback run)

Dependencies are in §4. Advertise:

```rust
use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::collections::HashMap;

const SERVICE_TYPE: &str = "_streamdeck._udp.local.";

fn advertise(
    mdns: &ServiceDaemon,
    server_id: &str,        // 32 lowercase hex, persisted
    display_name: &str,     // ASCII, <= 40 bytes
    fingerprint_hex: &str,  // 64 hex chars: SHA-256 of cert DER
    port: u16,
) -> mdns_sd::Result<ServiceInfo> {
    let mut props = HashMap::<String, String>::new();
    props.insert("id".into(), server_id.into());
    props.insert("name".into(), display_name.into());
    props.insert("fp".into(), fingerprint_hex.into());
    props.insert("v".into(), "1".into());
    props.insert("pair".into(), "0".into()); // "1" only while the pairing window is open

    let instance = format!("{display_name} [{}]", &server_id[..8]); // no trailing " (N)"!
    let host = format!("{server_id}.local.");
    let mut info = ServiceInfo::new(SERVICE_TYPE, &instance, &host, (), port, props)?
        .enable_addr_auto();
    info.set_host_ttl(60)?;   // SRV + A/AAAA; default 120 s
    info.set_other_ttl(300)?; // PTR + TXT; default 4500 s
    mdns.register(info.clone())?; // call again to re-announce updated TXT
    Ok(info)
}
```

Browse (keyed by TXT `id`; on failed connect call `mdns.verify(fullname, Duration::from_secs(3))?`):

```rust
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::net::Ipv4Addr;

async fn browse(mdns: &ServiceDaemon) -> mdns_sd::Result<()> {
    let rx = mdns.browse(SERVICE_TYPE)?; // drain promptly: channel holds 1000, then closes
    while let Ok(event) = rx.recv_async().await {
        match event {
            ServiceEvent::ServiceResolved(resolved) => {
                let Some(id) = resolved.get_property_val_str("id") else { continue };
                let Some(fp) = resolved.get_property_val_str("fp") else { continue };
                let mut addrs: Vec<Ipv4Addr> = resolved.get_addresses_v4().into_iter().collect();
                addrs.sort_unstable();
                // Key app state by (id, fp); store port, addrs, fullname and readable name.
                let _peer = (id.to_owned(), fp.to_owned(), resolved.get_port(), addrs,
                    resolved.get_fullname().to_owned(),
                    resolved.get_property_val_str("name").unwrap_or("").to_owned());
            }
            ServiceEvent::ServiceRemoved(_ty, fullname) => { let _ = fullname; }
            _ => {}
        }
    }
    Ok(())
}
```

Pitfalls: `recv_async` needs mdns-sd's `async` feature; TXT keys are case-insensitive; `get_property_val_str` returns `None` for an absent key; `ServiceResolved` arrives on the boxed `ResolvedService` (auto-deref); `register` errors on malformed names/TTL/overlong TXT; `ServiceDaemon::new()` failing means no usable multicast socket (check `status()`).

## 3. Transport — QUIC over UDP via quinn + rustls + rcgen

### 3.1 A (QUIC) vs B (custom reliable UDP)

| Concern | A: QUIC (`quinn`) | B: custom reliable UDP |
|---|---|---|
| Requirement “Tokio + UDP” | Yes — quinn uses Tokio UDP sockets, wire is UDP/41920 | Yes |
| Reliability/ordering/retransmit/congestion | RFC 9000/9002, mature, fuzzed, Cubic default | Must build and validate yourself |
| Encryption/auth/replay | TLS 1.3 built in; cert pinning + pairing + token on top | Must add Noise/TLS or custom crypto and auth — high risk |
| Multiplexing (control vs profile transfer) | Native streams, no head-of-line blocking across streams | Must design framing/multiplexing |
| NAT rebinding / IP change | Path migration, keepalive, MTUD (1200→1452) | Reimplement |
| Android | quinn-udp has explicit Android support (GSO, `dst_ip` API>25); ring cross-compiles | Same crypto/build burden for less gain |
| Effort / fit | Integration only; excellent for small ordered events + bulk assets | Weeks of protocol work/review; no advantage |

**Recommendation: A.** QUIC's UDP datagrams satisfy “Tokio + UDP” literally; if the requirement was meant to forbid TLS/TCP-style complexity, note that QUIC is *more* lightweight to operate than a hand-rolled reliable protocol. If truly unreliable, fire-and-forget transport is later wanted (slider drag/telemetry), QUIC datagrams provide it without replacing the stack.

### 3.2 Transport security model (no unauthenticated RCE on LAN)

- **Server identity:** generated once with rcgen: self-signed ECDSA cert (rcgen 0.14's default key is P-384), SAN `{server_id}.streamdeck.local`, PKCS#8 key. The PC persists `cert.der` + `key.der` in app data; the phone stores only its pin and token. SHA-256(cert DER) → TXT `fp`; rotating the cert means re-pairing, so keep it stable.
- **Client verification:** custom rustls `ServerCertVerifier` that accepts only the pinned SHA-256 (from TXT on first pair, from local storage afterwards) and verifies the TLS 1.3 handshake signature with the cert's key via rustls helpers. No CA/webpki chain, no `platform-verifier` (avoids `rustls-platform-verifier`/JNI on Android). SNI is `{server_id}.streamdeck.local` (valid DNS name). **Pinning rule:** use TXT `fp` only when no pin is stored; otherwise require the stored `(server_id, fp)`; a changed `fp` for a known `id`, or one `id` with two fingerprints, is refused for auto-connect and surfaced to the user.
- **Client authentication:** every connection starts with `Hello`. Unpaired clients may only send `Pair` while the PC pairing window is open; no state, command or input frame is processed before auth. Tokens are 256-bit random, stored hashed on the server, compared in constant time; pairing is rate-limited (e.g. 5 attempts per code, code TTL 120 s, one-time) and an unauthenticated connection is closed after ~5 s.
- **Pairing UX (recommended):** PC opens “Pair a device” (TXT `pair=1`), shows a QR containing `server_id`, fingerprint and a one-time code, plus the same 8-digit code for manual entry; the phone scans it (optional `tauri-plugin-barcode-scanner 2.5.3`) or types the code; **the PC also shows an Allow prompt with device name + code that the user must confirm**. On approval the client sends its random token (`PairComplete`), and the server stores hash + device name. This blocks the rogue-server code relay: a fake server that harvested a typed code still cannot complete pairing against the real PC without the user approving that request. Without QR, use 8 digits + PC confirmation; PAKE (e.g. SPAKE2) is optional hardening, not evaluated.
- **Blast radius:** the protocol never exposes a shell. Commands are declarative Stream Deck actions validated against the user's configured profile; treat the phone as a remote control, not a remote shell. mDNS itself is unauthenticated and spoofable — it is only a hint; it can be DoS'd but not used to bypass TLS/pairing. Restrict the Windows firewall rule to the Private profile.

### 3.3 Verified crypto/transport snippet (compiled + loopback-tested)

```rust
use std::{sync::Arc, time::Duration};
use quinn::crypto::rustls::QuicClientConfig;
use rcgen::generate_simple_self_signed;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as TlsError, SignatureScheme};
use sha2::{Digest, Sha256};

const ALPN: &[u8] = b"streamdeck/1";

struct Identity { cert_der: Vec<u8>, key_der: Vec<u8>, fingerprint: [u8; 32] }

fn generate_identity(server_id: &str) -> anyhow::Result<Identity> {
    let ck = generate_simple_self_signed(vec![format!("{server_id}.streamdeck.local")])?;
    let cert_der = ck.cert.der().to_vec();          // CertificateDer<'static>
    let key_der = ck.signing_key.serialize_der();   // PKCS#8 DER (P-384 by default)
    let fingerprint: [u8; 32] = Sha256::digest(&cert_der).into();
    Ok(Identity { cert_der, key_der, fingerprint })
}

#[derive(Debug)]
struct PinnedServerCert { expected: [u8; 32], provider: Arc<rustls::crypto::CryptoProvider> }

impl ServerCertVerifier for PinnedServerCert {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, _: &[CertificateDer<'_>],
        _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, TlsError> {
        let actual: [u8; 32] = Sha256::digest(end_entity.as_ref()).into();
        if actual == self.expected { Ok(ServerCertVerified::assertion()) }
        else { Err(TlsError::General("certificate does not match mDNS pin".into())) }
    }
    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[allow(deprecated)] // ring has no post-quantum KEM; chosen deliberately to avoid aws-lc-rs/CMake on Android
fn ring_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn transport_config() -> quinn::TransportConfig {
    let mut t = quinn::TransportConfig::default();
    t.max_concurrent_bidi_streams(16u32.into());
    t.max_concurrent_uni_streams(16u32.into());
    t.keep_alive_interval(Some(Duration::from_secs(5)));
    t.max_idle_timeout(Some(quinn::IdleTimeout::try_from(Duration::from_secs(15)).unwrap()));
    t.datagram_receive_buffer_size(None); // off in v1; no QUIC datagrams
    t
}

fn client_endpoint(fingerprint: [u8; 32]) -> anyhow::Result<quinn::Endpoint> {
    let provider = ring_provider();
    let mut tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedServerCert { expected: fingerprint, provider }))
        .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let mut cfg = quinn::ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
    cfg.transport_config(Arc::new(transport_config()));
    let mut ep = quinn::Endpoint::client("0.0.0.0:0".parse()?)?;
    ep.set_default_client_config(cfg);
    Ok(ep)
}
```

Server side mirrors this: `rustls::ServerConfig::builder_with_provider(ring_provider()).with_protocol_versions(&[&TLS13])?.with_no_client_auth().with_single_cert(vec![CertificateDer::from(cert_der)], PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key_der)))?`, set `alpn_protocols`, wrap in `QuicServerConfig::try_from` (from `quinn::crypto::rustls`), build `quinn::ServerConfig::with_crypto(Arc::new(..))`, assign `cfg.transport = Arc::new(transport_config())`, then `quinn::Endpoint::server(cfg, "0.0.0.0:41920".parse()?)`. The equivalent server function was compiled and loopback-tested in this session (bound to `127.0.0.1:0`).

Client connect: `ep.connect(addr, &format!("{server_id}.streamdeck.local"))?.await?` (wrap in `tokio::time::timeout(3 s, …)` and try the next resolved address). In the loopback test a correct pin completed the handshake and exchanged a length-prefixed JSON `Hello`/`ServerHello`; a wrong pin failed the handshake (surfaced as a timeout, so treat handshake errors as retryable and move to the next address).

API pitfalls:
- **rustls 0.23.49:** default features pull `aws-lc-rs`; disable them and enable `ring`. `ring::default_provider()` is `#[deprecated]` since 0.23.48 only because ring lacks PQ; suppress locally as above. There is no process default provider with defaults disabled, so use `builder_with_provider`. 0.24 is dev-only — stay on 0.23.49.
- **quinn 0.11.12:** disable default features to drop `platform-verifier` (it pulls `rustls-platform-verifier`, which needs JNI/Android context); use `["runtime-tokio","rustls-ring","log"]`. `Endpoint::server/client` require a Tokio runtime context (`default_runtime()` returns `"no async runtime found"` otherwise). `rebind` takes a `std::net::UdpSocket`. `SendStream::finish()` returns `Result`, `RecvStream::read_to_end(limit)` caps memory. Defaults: idle 30 s, keepalive off, 100 bidi/uni streams, initial MTU 1200, MTUD upper bound 1452, Cubic. Use `IdleTimeout::try_from`.
- **rcgen 0.14.12:** default key algorithm is ECDSA **P-384** (`KeyPair::generate()`), not P-256; perfectly fine for rustls/ring. `cert.der()` is DER; `signing_key.serialize_der()` is PKCS#8; wrap as `PrivatePkcs8KeyDer` → `PrivateKeyDer`. Save DER files (no PEM parser dependency). `generate_simple_self_signed` adds SAN DNS names, so the SNI is valid for standard tooling too.

### 3.4 Protocol wiring and behavior

- **Port/ALPN/addressing:** UDP `41920` on the PC (fixed for firewall); ALPN `streamdeck/1`; TLS 1.3 only; 1-RTT handshake; no 0-RTT for commands (quinn exposes `Connecting::into_0rtt`, but state-changing input must not be replayable; the handshake is already ~1 RTT on LAN). Set ALPN on both sides and have the server check the negotiated `quinn::crypto::rustls::HandshakeData.protocol`, closing on mismatch/absence (TLS alone may accept a client that offers no ALPN). v1 is **IPv4-only**: server binds `0.0.0.0:41920`, client binds `0.0.0.0:0`, client ignores advertised AAAA; add dual-stack later with a second endpoint or `[::]`.
- **Framing & streams:** control stream uses 4-byte big-endian length + UTF-8 JSON, max frame 64 KiB (`serde`/`serde_json`, compiled in the loopback test). `Hello { proto: 1, device_id, auth: Pair{code, device_name} | Resume{token} }` → `Welcome { server_id, session, revision }` or `Denied`; tokens never go in TXT. Client opens one bi stream = control (all ordered state/input events); server opens uni streams for bulk assets and the client opens a bi request stream for asset-by-hash. QUIC gives per-stream ordering with no cross-stream head-of-line blocking; optional `SendStream::set_priority` (control high, bulk low); datagrams off in v1.
- **State sync:** `revision` is monotonic. On connect: `Welcome` → `StateSnapshot { revision, profile_manifest }` (inline if < 64 KiB, else on a uni stream); then `StatePatch { base_rev, rev, ops }`. Client sends `InputEvent { seq, button_id, kind: down|up, ts_ms }`; server dedupes on `seq` and replies with the resulting patch. Any base mismatch → client requests a fresh snapshot. Reconnect = new handshake + snapshot; no cross-connection state.
- **Profile transfer:** manifest maps asset SHA-256 → kind/size. Client requests missing hashes; server sends a uni stream: `TransferHeader { id, kind, size, sha256, chunk_size: 32 KiB }` + raw chunks (or a small JSON frame per asset list), stream FIN = complete. Client streams to a temp file, verifies SHA-256, atomically renames into a cache keyed by hash; caps: 8 MiB/asset, 64 MiB/bundle, reject path traversal. Large transfers don't block control. Resumable offset fetch is v2.
- **Keepalive/reconnect:** keepalive 5 s, idle timeout 15 s; on `conn.closed()` mark offline, reconnect with backoff 250 ms → 5 s + jitter, reset on new mDNS `ServiceResolved`/network change; try cached address first, then all mDNS addresses, then `verify()` for a refresh; on Android resume, re-acquire the multicast lock and `rebind` if the network changed. One active session per `device_id` (new token-authenticated session replaces the old).
- **Expected latency:** established-stream input event → server ≈ one LAN RTT + frame handling (single-digit ms typical; not benchmarked on a real LAN here); mDNS first discovery ≈ 1–2 s after the PC registers (probe 750 ms + announcements; browse query delay 10–50 ms, resolve retries 200/400/800/1600 ms); reconnect with a cached address ≈ 1 RTT. Loss on Wi-Fi is handled inside QUIC; control events never block on asset transfers.

## 4. Cargo.toml and Android manifest

```toml
[dependencies]
mdns-sd = { version = "0.23.0", default-features = false, features = ["async", "logging"] }
quinn = { version = "0.11.12", default-features = false, features = ["runtime-tokio", "rustls-ring", "log"] }
rustls = { version = "0.23.49", default-features = false, features = ["ring", "std", "logging"] }
rcgen = { version = "0.14.12", default-features = false, features = ["crypto", "ring"] }
tokio = { version = "1.54.2", features = ["rt-multi-thread", "macros", "net", "time", "sync", "io-util", "fs"] }
sha2 = "0.11.3"
serde = { version = "1.0.230", features = ["derive"] }
serde_json = "1.0.157"
anyhow = "1.0.105"
tauri = { version = "2.13.1", features = [] }
tauri-plugin-barcode-scanner = "2.5.3"   # optional, Android QR pairing

[build-dependencies]
tauri-build = { version = "2.8.1", features = [] }
```

All chosen crates are open source (mdns-sd Apache-2.0/MIT; quinn MIT/Apache-2.0; rustls Apache-2.0/ISC/MIT; rcgen MIT/Apache-2.0; tokio MIT; ring ISC-style; sha2/serde/anyhow MIT/Apache-2.0; Tauri MIT/Apache-2.0).

**Windows deployment:** the installer must allow inbound UDP 41920 (QUIC) and 5353 (mDNS) on the Private profile; otherwise first-run discovery/connection is blocked. Android is client-only (no inbound listener).

`src-tauri/gen/android/app/src/main/AndroidManifest.xml` (v1, target SDK 36):

```xml
<uses-permission android:name="android.permission.INTERNET" />
<uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
<uses-permission android:name="android.permission.ACCESS_WIFI_STATE" />
<uses-permission android:name="android.permission.CHANGE_WIFI_MULTICAST_STATE" />
<!-- Do NOT add ACCESS_LOCAL_NETWORK while targetSdk <= 36 (Android docs). -->
```

If/when the app targets SDK 37: declare `android.permission.ACCESS_LOCAL_NETWORK`, request it at runtime before discovery/connect (it is in the `NEARBY_DEVICES` group; already-granted nearby permissions skip the prompt), handle denial by falling back to manual IP/QR, or switch Android discovery to the `NsdManager` picker. Check the generated `gen/android/app/build.gradle.kts` `targetSdk` (not verified here) and pin it deliberately. Store the device token and pinned fingerprints in app-private storage (Android Keystore/EncryptedSharedPreferences for hardening; not evaluated); on Windows protect `key.der` with user-only ACL/DPAPI (optional hardening).

## 5. Open risks / items to verify on device

1. **Android on-device build**: no NDK here. First milestone: `tauri android dev` with ring + quinn + mdns-sd; confirm NDK clang builds ring, `Endpoint` runs on Tauri's Tokio runtime, and `if-addrs` sees `wlan0`. Check generated `targetSdk` (36 = implicit LAN access; 37 = request `ACCESS_LOCAL_NETWORK`, see §2.4).
2. **Multicast lock + OEM behavior**: verify discovery with app foreground on at least two OEMs; battery/Doze may need a foreground service if the connection must survive backgrounding (adds `connectedDevice` service type/notification — out of scope for v1; reconnect on resume is the v1 behavior).
3. **Cross-device LAN test**: Windows server ↔ Android over real Wi-Fi, AP isolation off; test DHCP lease changes on both sides, Wi-Fi→cellular→Wi-Fi on the phone, PC VPN adapters, two PCs on one LAN (duplicate-id/conflict-rename), and Windows mDNS coexistence with the OS responder/Bonjour. Exercise `verify()` + cached-address fallback.
4. **Target SDK 37 migration + pairing UX**: decide timing with Play policy; pick QR vs 8-digit code for MVP (PC-side Allow confirmation strongly recommended); request `ACCESS_LOCAL_NETWORK` and handle denial, or adopt the `NsdManager` picker.
5. **Windows firewall**: script the private-profile UDP 41920 + 5353 rules in the installer (not verified).
6. **mdns-sd maturity**: beta; pin 0.23.0, watch upstream issues, keep manual-add fallback first-class. `rustls 0.24` is dev-only; keep 0.23.49.

## 6. Sources

- mdns-sd 0.23.0: https://docs.rs/mdns-sd/0.23.0/mdns_sd/ · https://github.com/keepsimple1/mdns-sd · Android issues #537 https://github.com/keepsimple1/mdns-sd/issues/537 · PR #539 https://github.com/keepsimple1/mdns-sd/pull/539 · #350 https://github.com/keepsimple1/mdns-sd/pull/350 · #352 https://github.com/keepsimple1/mdns-sd/issues/352
- quinn 0.11.12 https://docs.rs/quinn/0.11.12/quinn/ · quinn-udp https://docs.rs/quinn-udp/0.5.16/quinn_udp/ · quinn-proto https://docs.rs/quinn-proto/0.11.19/quinn_proto/ · rustls 0.23.49 https://docs.rs/rustls/0.23.49/rustls/ · rcgen 0.14.12 https://docs.rs/rcgen/0.14.12/rcgen/ · ring https://github.com/briansmith/ring
- Android local network permission: https://developer.android.com/privacy-and-security/local-network-permission · Android 17 changes: https://developer.android.com/about/versions/17/behavior-changes-17 · Android 16 opt-in: https://developer.android.com/about/versions/16/behavior-changes-16 · NsdManager: https://developer.android.com/reference/android/net/nsd/NsdManager · Android 17 release: https://android-developers.googleblog.com/2026/06/Android-17.html
- WifiManager.MulticastLock: https://developer.android.com/reference/android/net/wifi/WifiManager.MulticastLock · permissions: https://developer.android.com/reference/android/Manifest.permission · Play target API: https://developer.android.com/google/play/requirements/target-sdk
- Tauri: prerequisites https://v2.tauri.app/start/prerequisites/ · async runtime https://docs.rs/tauri/2.13.1/tauri/async_runtime/ · mobile plugins https://v2.tauri.app/develop/plugins/develop-mobile/ · barcode scanner https://v2.tauri.app/plugin/barcode-scanner/
- Real Tauri v2 + mdns-sd + MulticastLock: Outl `MainActivity.kt`/`OutlMulticast.kt` https://github.com/outlmd/outl/tree/main/crates/outl-mobile/src-tauri/gen/android/app/src/main/java/app/outl/mobile_app · agaric `android_multicast.rs` https://github.com/jfolcini/agaric/blob/a7beeefd60dc2acd91417b7c2759b09c93be6001/src-tauri/agaric-sync/src/sync_daemon/android_multicast.rs
- RFC 6762 (mDNS) https://datatracker.ietf.org/doc/html/rfc6762 · RFC 6763 (DNS-SD) https://datatracker.ietf.org/doc/html/rfc6763 · RFC 9000 (QUIC) https://datatracker.ietf.org/doc/html/rfc9000 · RFC 9001 (QUIC-TLS) https://datatracker.ietf.org/doc/html/rfc9001
