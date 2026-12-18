# ADR-0004: Pinned TLS, PIN pairing, and bearer tokens

- Status: Accepted (with known first-pair TOFU limitation)
- Date: 2026-12-17

## Context

A PC server that injects keystrokes and runs scripts is high-value. The LAN is
not automatically trusted: other devices, guests, IoT, or a compromised laptop
could try to connect; mDNS is spoofable; passive sniffing on open Wi-Fi is common.
The brief does not specify authentication, but shipping unauthenticated remote
control would be irresponsible. At the same time, no cloud account, CA, or paid
service may be required, and Android must not depend on JNI/platform trust stores
for TLS.

## Decision

- **Transport security:** QUIC/TLS 1.3 with a persisted self-signed server
  certificate; fingerprint (SHA-256 DER) advertised in mDNS TXT and pinned by a
  custom rustls verifier. No CA/platform verifier. Changed fingerprint for a known
  server ID is blocked and requires explicit re-pairing/reset.
- **Client authentication:** six-digit one-time PIN shown on the PC, rotating every
  120 s and after 5 failures, plus (default) an operator approval prompt naming the
  client. On approval, the server issues a 256-bit random bearer token, stores only
  its SHA-256 keyed by client ID, and returns it once over pinned TLS. The client
  stores it in app-private storage and presents it in `Hello`.
- **Unauthenticated surface:** only `Hello`, `Pair`, and protocol errors; auth
  timeout bounds the connection; pairing is rate-limited; one pending approval at a
  time. No state/execute/ping/input before authentication. Pairing disabled is an
  explicit server opt-in for isolated labs/trusted LANs and is advertised in TXT.
- **Least authority:** the protocol exposes only configured actions by ID; no file
  paths, shell, or arbitrary args. Scripts run as the logged-in user with the
  server's privileges and a restricted root.
- **No secrets in mDNS/logs/TXT/IPC:** pairing PINs and tokens are redacted in
  `Debug`, never logged, never in profile exports or WebView DTOs; server stores
  only token hashes. TLS private key stays in the server data dir with restrictive
  permissions.
- **Browser/WebView:** strict CSP, local assets + IPC only; capabilities limit
  dialog/fs; tokens never reach JavaScript.

## Consequences

Positive:

- Blocks casual rogue devices and passive sniffing; no cloud/CA/paid dependency;
  works offline and on Android with pure Rust TLS.
- Tokens allow seamless reconnect and single-tap server switching; re-pairing is
  explicit.
- PIN + server approval + mDNS identity gives the operator visibility of new
  clients.
- No unauthenticated RCE path beyond pairing.

Negative / residual risks:

- **First pairing is TOFU:** mDNS and the initial fingerprint are unauthenticated.
  An active on-path attacker could spoof mDNS, present their own cert, and relay a
  typed PIN to the real server. PC approval and user-visible identity reduce this
  but do not eliminate a convincing relay. QR pairing (fingerprint out-of-band) or
  a PAKE (SPAKE2) is the recommended hardening. The action-only surface limits
  blast radius; still, treat first pairing on hostile networks with care.
- **Bearer tokens** grant full control of configured actions; token storage is
  app-sandbox/file-based in v1 (Keystore/DPAPI hardening planned); revocation is
  manual (delete paired record/rotate identity).
- **No per-client authorization roles** in v1; all paired clients can invoke all
  enabled actions.
- **Pairing approval mode `auto`** trades the operator gate for convenience; use
  only with a trusted PIN channel.
- **Certificate rotation** requires re-pairing; identity persistence is critical.
- **mDNS spoofing/DoS** can hide or impersonate advertised presence, but cannot
  forge TLS or bypass token auth. A denial of service is possible.

## Alternatives considered

- **No authentication ("open LAN"):** rejected; any device could inject input/run
  scripts.
- **Public CA + DNS names:** requires internet/domain/ACME; LAN-only mDNS servers
  have no stable public names; rejected.
- **PAKE (SPAKE2) from day one:** stronger first-pair security; adds protocol and
  crypto integration complexity. Kept as the preferred hardening path rather than
  v1 baseline. PC approval is the interim gate.
- **Client certificates/mTLS:** strong, but certificate provisioning/UX on Android
  is more complex than a token; token over pinned TLS is adequate for v1.
- **Cloud account/OAuth:** violates local-first, no-paid-service, offline
  requirements.
- **mDNS TXT as trust anchor only:** insufficient; spoofable. TLS + pairing
  required.

## Follow-ups

- Add QR-code pairing with `server_id` + fingerprint + one-time code and/or SPAKE2.
- Encrypt tokens at rest (Android Keystore / Windows DPAPI / macOS Keychain).
- Add client revocation, pairing audit log, optional per-client action scopes.
- Restrict Windows firewall rule to Private profiles in installer.
