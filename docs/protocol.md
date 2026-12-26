# StreamDeck v2 — Wire Protocol & Profile Format

Status: current protocol version **8**, rolling compatibility window **v6–v8**
(`SUPPORTED_PROTOCOL_VERSIONS = [6, 7, 8]`, ALPN `streamdeck/8`, `streamdeck/7` and
`streamdeck/6`), profile schema version **1**. The rolling three-version
compatibility window lets server and client negotiate the highest common ALPN and
serve a version-specific view to older peers. v2 added server-authoritative shared profiles for real-time sync
(`HelloAccepted.profiles`, `ProfilesChanged`, profile RPCs). v3 added
app-authored custom actions with inline scripts and typed steps
(`ProfilesState.custom_actions`, `CustomActionSave`/`CustomActionDelete`,
`CatalogChanged`), included in the single-file profile bundle so export/import
restores runnable actions. v4 added transient action **wait countdowns**
(`StateSnapshot.countdowns`, `ServerEvent::ActionCountdown`) used by clients to
show a delay countdown in place of the key icon. v5 adds **folder actions**
(`CustomActionStep::Folder`) that open a folder page (a shared profile) in the
client UI with an always-present Back button. v6 adds **live PC renaming**
(`RenameServer`, `ServerReply::ServerRenamed`, broadcast
`ServerEvent::ServerRenamed`): the connected client can rename the PC, the
server persists `[identity] name`, updates mDNS, and syncs every client. v7 adds
**repeating actions** (`CustomAction.repeat_after_ms`) with a repeat countdown
and `ExecuteDisposition::Stopped`, returned when pressing an active repeat
action stops it. v8 adds per-action key **animation presets**
(`CustomAction.animation` and per-key appearance (`KeyBinding.appearance`). The normative Rust types live in
[`crates/streamdeck-protocol`](../crates/streamdeck-protocol/src/lib.rs); see
[ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md).

This document defines everything exchanged between server and client, plus the
portable profile JSON. Server configuration and action/script definitions are in
[configuration.md](./configuration.md).

---

## 1. Constants and limits

| Constant | Value | Notes |
|---|---|---|
| `PROTOCOL_VERSION` | `8` | Current (highest) protocol version; advertised as the primary mDNS `pv` |
| `SUPPORTED_PROTOCOL_VERSIONS` | `[6, 7, 8]` | Rolling window of at most 3 versions |
| `ALPN` / `SUPPORTED_ALPNS` | `streamdeck/8` / v8, v7 and v6 | QUIC/TLS offers and accepts the supported window; negotiates its highest common version |
| `MDNS_SERVICE_TYPE` | `_streamdeck._udp.local.` | QUIC runs over UDP; service type reflects that |
| `DEFAULT_PORT` | `41920` | UDP port for QUIC; configurable, advertised via SRV |
| `MAX_FRAME_BYTES` | `4194304` (4 MiB) | Length-prefixed JSON payload hard limit; fits a maximum 2 MiB profile bundle plus envelope overhead |
| `MAX_ACTIONS_IN_CATALOG` | `256` | Server validates; client rejects larger catalogs |
| `MAX_PROFILES_PER_BUNDLE` | `100` | Import validation |
| `MAX_KEYS_PER_PROFILE` | `64` | 8×8 max grid |
| `MAX_GRID_DIMENSION` | `8` | columns and rows each 1..=8 |
| `MAX_PROFILE_BUNDLE_BYTES` | `2 MiB` | Import/export size cap; includes custom actions and inline script source |
| `MAX_CUSTOM_ACTIONS` | `64` | App-authored actions per server/bundle |
| `MAX_CUSTOM_ACTION_STEPS` | `32` | Steps per custom action (multi-action) |
| `MAX_SCRIPT_CODE_BYTES` | `64 KiB` | Inline script source per step |
| `MAX_SCRIPT_TIMEOUT_MS` | `120000` | Inline script execution timeout cap (safety cutoff) |
| Start delay / Wait step | **unbounded** | `delay_ms` and `wait.ms` are `u64` with **no upper cap** (hour-long or longer countdowns are allowed); only script execution timeouts are bounded |
| `MAX_HOTKEY_CHARS` / `MAX_ACTION_TEXT_CHARS` | `128` / `4096` | Hotkey chord / typed-text bounds |
| `MAX_URL_CHARS` / `MAX_LAUNCH_TARGET_CHARS` / `MAX_LAUNCH_ARGS` / `MAX_LAUNCH_ARG_CHARS` | `2048` / `512` / `16` / `512` | Website / application step bounds |
| `MAX_ERROR_MESSAGE_CHARS` | `240` | Sanitized server-authored messages |
| `MAX_DISPLAY_NAME_CHARS` | `48` | server/action/profile/client names |
| `MAX_KEY_LABEL_CHARS` | `32` | key labels |
| `MAX_ACTION_ID_LEN` | `64` | `[a-z0-9._-]`, alphanumeric boundaries |

Connection/session defaults (configurable server-side): keepalive 5 s, idle
timeout 15 s, **initial auth timeout 10 s** (TLS → first `Hello`), normal RPC
timeout 5 s, `Pair` approval timeout 60 s on the PC (the client waits up to 65 s),
pairing PIN TTL 120 s, 5 PIN attempts, dedupe TTL 300 s, max connections 16.

Because the user may need time to read the PIN on the PC, type it, and approve
the pairing prompt, an unauthenticated connection that has received
`AuthRequired` is **not** cut off at 10 s: the server allows an interactive
pairing window of `max(180 s, pairing_pin_ttl_secs + pairing_approval_timeout_secs
+ 30 s)` (default 210 s) for `Pair`/`Hello`. The 10 s limit applies to the
initial TLS → `Hello` step and to connections that make no progress. Clients
should still send `Hello` immediately after TLS and may cancel locally while the
user is typing.

---

## 2. Discovery (mDNS/DNS-SD)

### 2.1 Service identity

| Field | Value |
|---|---|
| Service type | `_streamdeck._udp.local.` |
| Instance label | `<display name> [<id8>]` — e.g. `Streaming Rig [3f9a1c02]`; truncation at UTF-8 boundary to 63 wire bytes; 8 hex chars of server UUID |
| Host | `sd-<uuid-simple>.local.` — e.g. `sd-3f9a1c02....local.` |
| Port | SRV record; actual QUIC UDP port (`41920` default) |
| TXT | `id`, `name`, `proto`, `pv`, `fp`, `pair`, `os` |

Instance labels **must not end with ` (N)`** because `mdns-sd` interprets that as
its own conflict counter and would increment it. Bracket syntax avoids this.
Clients key on TXT `id`, never on the instance label or hostname.

### 2.2 TXT keys (all required)

| Key | Meaning | Example |
|---|---|---|
| `id` | Stable `ServerId` UUID | `3f9a1c02-...` |
| `name` | Human display name (full name, not truncated) | `Streaming Rig` |
| `proto` | Transport protocol; currently always `quic` | `quic` |
| `pv` | Application protocol version | `2` |
| `fp` | Lowercase hex SHA-256 of the DER server certificate | 64 hex chars |
| `pair` | Pairing mode: `pin` (new clients need a PIN) or `disabled` | `pin` |
| `os` | Server OS: `windows`, `linux`, `macos`, `other` | `windows` |

Rules:

- TXT is unauthenticated metadata; never put tokens, PINs, paths, script names,
  or arguments in it. `fp` is public; `pair` only indicates whether pairing is
  enabled, not that a pairing window is "open" (PC approval is prompted when a
  `Pair` request arrives).
- Unknown TXT keys are ignored by clients (forward compatibility). Keys are matched
  case-insensitively per DNS-SD.
- `pv` mismatch: clients should mark the server incompatible (`UnsupportedProtocol`)
  and not connect. If a connection is attempted anyway, `Hello` returns
  `unsupported_protocol`.
- Duplicate `id` with a different `fp` is a security event, not two servers.
- DNS-SD TXT strings are capped at 255 bytes per key=value; the schema fits
  (longest: `name=` + 48 chars, plus UTF-8 up to max Label; validation uses 48
  characters, and the server should keep names short/ASCII for best interoperability).

### 2.3 Dynamic addresses

- Servers advertise with `enable_addr_auto()`; host TTL 60 s, PTR/TXT TTL 300 s.
  Interface IP changes are republished (poll interval 5 s default).
- Clients merge all resolved addresses per server ID, preferring IPv4. On connect
  failure they retry remaining addresses, call `verify(fullname, 3s)` to flush stale
  records, and re-resolve. If the server is reachable only at a new IP, the new
  announcement updates the cache and reconnect succeeds.
- Removed service → offline state with grace period; the last known address is
  retained for manual retry.
- mDNS is link-local. Manual add-by-address + QR/fingerprint confirmation is the
  planned resilience fallback when multicast is blocked.

---

## 3. Transport and TLS

- QUIC v1 over UDP, TLS 1.3 only, ALPN offers `streamdeck/8`, `streamdeck/7` and `streamdeck/6`, using `quinn` and
  `rustls` with the `ring` crypto provider. No TCP, no HTTP, no CA, no
  `platform-verifier`.
- **Server certificate:** self-signed ECDSA (P-384 default from rcgen 0.14),
  SAN `<uuid-simple>.streamdeck.local`, persisted as DER cert + PKCS#8 key.
  Fingerprint = SHA-256(DER cert), advertised as mDNS `fp`.
- **Client verification:** custom `ServerCertVerifier` pins that fingerprint and
  still verifies the TLS 1.3 handshake signature with rustls helpers. SNI is
  `<uuid-simple>.streamdeck.local`.
- **Pinning policy:** first pairing uses the fingerprint from the current mDNS TXT
  record and persists it with the server ID. Later connections require the stored
  fingerprint. A changed fingerprint for a known server ID blocks auto-connect and
  requires explicit re-pairing/trust reset. Two TXT records for the same ID with
  different fingerprints are rejected.
- **Keepalive / idle:** 5 s keepalive, 15 s idle timeout. No 0-RTT for state-changing
  requests. QUIC streams and loss recovery handle retransmission; no app-level
  ACK/sequence layer.
- Keepalive/transport settings are server config; clients mirror them.

---

## 4. Streams, frames, and RPC model

After TLS, a client opens:

1. **Control stream** — client-initiated bidirectional QUIC stream. Carries
   length-prefixed JSON `RequestFrame` and `ReplyFrame` messages. Requests are
   correlated by `RequestId`; multiple requests may be in flight (bounded, e.g. 16
   per connection), replies may arrive out of order.
2. **Event stream** — server-initiated unidirectional QUIC stream (opened after
   successful authentication). Carries length-prefixed JSON `ServerEvent`s in order.
   The first event is always exactly one `Snapshot`.

The server accepts only the control stream; any other client-opened streams are
ignored/closed. Shared profiles travel as bounded JSON frames on the control/event
streams (v2); larger assets or binary transfers would need dedicated streams in a
later protocol version.

### 4.1 Framing

```
+--------------------------+-----------------------------------+
| u32 big-endian length N  | N bytes of UTF-8 JSON payload     |
+--------------------------+-----------------------------------+
```

- `N` must be `1..=MAX_FRAME_BYTES`; empty and oversized payloads are protocol
  errors. Transport reads the length prefix, validates it before allocating, and
  reads exactly `N` bytes.
- JSON uses serde defaults: object fields in `snake_case`, enum discriminators via
  tags (`type` for requests/events, `kind` for replies, `status` for outcomes).
- **Unknown object fields are ignored** on the wire for additive forward
  compatibility. Enum variants and tags are stable. New required semantics require
  a protocol version bump.
- Profile import is stricter: unknown fields are rejected and schema version must
  match exactly (§7).
- Sending invalid JSON or a payload that cannot be deserialized → `invalid_request`
  (or close on stream corruption). Oversized/truncated frame → close the
  connection with a protocol error/code; do not allocate unbounded memory.

### 4.2 Request / reply envelopes

```json
{
  "id": "0f4c9a2e-6a4d-4f36-9d0e-3f6a1b2c3d4e",
  "request": { "type": "execute", "action_id": "mic.toggle" }
}
```

```json
{
  "id": "0f4c9a2e-6a4d-4f36-9d0e-3f6a1b2c3d4e",
  "reply": {
    "kind": "execute_accepted",
    "action_id": "mic.toggle",
    "run_id": "8e2a6f34-2f5e-47a1-a5d8-4b6c7d8e9f01",
    "disposition": "started"
  }
}
```

`RequestId` is a client-generated UUID v4. It is both the correlation ID and the
**idempotency key** for `Execute`. The client MUST reuse the same ID when retrying
the same logical request (e.g. after reconnect) and MUST generate a fresh ID for
each deliberate new press.

`ReplyFrame.id` echoes the request ID. If a reply cannot be matched to an in-flight
request, the client logs and ignores it.

### 4.3 Client requests

```json
{ "type": "hello", "protocol_version": 6, "client": { ... }, "token": "..." }
{ "type": "pair", "client": { ... }, "pin": "123456" }
{ "type": "execute", "action_id": "mic.toggle" }
{ "type": "ping", "nonce": 42 }
{ "type": "profile_save", "profile": { ... } }
{ "type": "profile_delete", "profile_id": "..." }
{ "type": "profile_activate", "profile_id": "..." }
{ "type": "profiles_import", "bundle": { ... }, "mode": "merge" }
{ "type": "profiles_bootstrap", "profiles": [ ... ], "active_profile_id": "...", "custom_actions": [ ... ] }
{ "type": "custom_action_save", "action": { ... } }
{ "type": "custom_action_delete", "action_id": "custom...." }
```

| `type` | Fields | When allowed | Reply |
|---|---|---|---|
| `hello` | `protocol_version: u16`, `client: ClientInfo`, optional `token: ClientToken` | Normally the first request on the control stream; only one successful Hello per connection | `hello_accepted`, `auth_required`, or `error` |
| `pair` | `client: ClientInfo`, `pin: PairingPin` | While unauthenticated and pairing is enabled; normally after `AuthRequired` (the server also tolerates `Pair` as the first frame) | `pair_accepted` or `error` |
| `execute` | `action_id: ActionId` | Authenticated session only | `execute_accepted` or `error` |
| `ping` | `nonce: u64` | Authenticated session only | `pong` |
| `rename_server` | `name: DisplayName` (1–48 chars, trimmed, no control chars) | Authenticated session only; v6. Persists `[identity] name`, updates mDNS, broadcasts `server_renamed`, replies `server_renamed` | `server_renamed` or `error` |
| `profile_save` | `profile: Profile` | Authenticated session only; upsert by profile ID | `profiles_accepted` or `error` |
| `profile_delete` | `profile_id: ProfileId` | Authenticated; final profile cannot be deleted | `profiles_accepted` or `error` |
| `profile_activate` | `profile_id: ProfileId` | Authenticated; profile must exist | `profiles_accepted` or `error` |
| `profiles_import` | `bundle: ProfileBundle`, `mode: "merge" \| "replace"` | Authenticated; validated all-or-nothing; includes custom actions | `profiles_accepted` or `error` |
| `profiles_bootstrap` | `profiles: [Profile]`, optional `active_profile_id`, optional `custom_actions: [CustomAction]` | Authenticated; seeds an **uninitialized** server (revision 0), otherwise read-only | `profiles_accepted` or `error` |
| `custom_action_save` | `action: CustomAction` | Authenticated; upsert by action ID; server compiles it and updates the catalog live | `profiles_accepted` or `error` |
| `custom_action_delete` | `action_id: ActionId` | Authenticated; removes the action; bound keys become unavailable | `profiles_accepted` or `error` |

#### Shared deck state (v2 profiles + v3 custom actions)

The server owns one revisioned `ProfilesState` per server instance:

```json
{
  "revision": 9,
  "active_profile_id": "4a7c1e02-...",
  "profiles": [ { "id": "4a7c1e02-...", "name": "Streaming 15", "layout": { "columns": 5, "rows": 8 }, "keys": [ ... ] } ],
  "custom_actions": [
    {
      "id": "custom.1aa231c7686540fd",
      "name": "Inline Script Demo",
      "icon": "terminal",
      "feedback": "momentary",
      "initial_active": false,
      "concurrency": "drop",
      "steps": [
        { "type": "script", "language": "python", "code": "print('hi')", "timeout_ms": 15000, "delay_ms": 0 }
      ]
    }
  ]
}
```

- Profiles still contain layout, labels, icons/colors, and `ActionId` references.
  `custom_actions` are app-authored actions and may contain inline script source
  and typed steps (see §7.4).
- `HelloAccepted.profiles` carries the initial state. Every accepted profile or
  custom-action mutation increments `revision`, persists
  `<data>/shared_profiles.json` atomically, is broadcast to all authenticated
  sessions as `profiles_changed`, and is returned in the matching
  `profiles_accepted` reply.
- When custom actions change, the server also compiles a new action registry,
  materializes inline scripts under `<data>/custom_scripts/`, swaps the managed
  script runner, replaces the engine registry, and emits `catalog_changed` with
  the complete new catalog and a matching action-state snapshot before (or
  around) the `profiles_changed` event. Clients replace catalog + state and
  refresh their bind pickers without reconnecting.
- `profiles_bootstrap` makes initial migration race-safe: if the server is empty
  (`revision == 0`), it adopts the client's local profiles, custom actions, and
  optional active selection; if another client seeded first, it returns the
  current state unchanged (`added = 0`) so both clients converge.
- `profile_save` is an upsert. `profile_activate` and `profile_delete` update the
  shared active selection (delete falls back to the first remaining profile).
  `profiles_import` validates the whole bundle before changing anything; `merge`
  upserts profiles and custom actions by ID, `replace` swaps both sets.
- `custom_action_save` upserts one action; `custom_action_delete` removes it.
  Deleting a switch-profile target while a custom action references it is
  rejected by the compiler-backed pre-commit validator, as are action-ID
  collisions with config actions or malformed hotkeys.
- Validation/state errors use `invalid_request` with a bounded message (unknown
  profile/action, last profile, limit, invalid layout/binding/step); persistence
  failures use `internal`. Updates are last-writer-wins per operation; clients
  reconcile through the monotonic `revision` and broadcasts.
- **Trust:** custom actions are executable content. Any paired client can author
  them (server-side execution only), and imported bundles can install code; only
  pair trusted clients and import trusted bundles. Tokens and server config are
  never part of this state or its exported bundle.

`ClientInfo`:

```json
{
  "client_id": "7a1f2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
  "name": "Galaxy S25 Ultra",
  "platform": "android",
  "app_version": "0.1.0"
}
```

- `client_id`: random UUID persisted by the client; stable identity for pairings.
- `name`: validated display name (1–48 chars, trimmed, no control chars).
- `platform`: `android`, `ios`, `windows`, `linux`, `macos`, `other`.
- `app_version`: 1–32 printable chars (validated by the server).

`PairingPin`: exactly six ASCII digits, validated at deserialization. `ClientToken`:
32–128 chars from `[A-Za-z0-9_-]`; generated as 256-bit random base64url; redacted
in `Debug`.

`Pair` behavior: the server validates PIN format/TTL/attempts, then optionally
prompts the PC operator (default) or auto-approves. The reply may take up to the
`Pair` timeout (60 s) while approval is pending. On success the token is returned
once and never repeated; the client must store it before sending the next `Hello`.
If pairing is disabled, `Pair` returns `pairing_disabled`; clients skip the PIN UI.
A server-configured **fixed PIN** uses the same `pin` mode and wire flow; nothing
in TXT or the protocol distinguishes it from a rotating PIN. The server does not
rotate it after success and locks it for `pairing_pin_ttl_secs` after
`max_pairing_attempts` wrong guesses (subsequent attempts during the lockout get
`rate_limited`; the exhaustion error is `pairing_failed`).

### 4.4 Server replies

`ServerReply` is tagged by `kind`:

```json
{ "kind": "auth_required", "server": { ... }, "pairing": "pin" }
{ "kind": "pair_accepted", "client_id": "...", "token": "..." }
{ "kind": "hello_accepted", "session_id": "...", "server": { ... }, "catalog": { "actions": [ ... ] }, "profiles": { "revision": 8, "active_profile_id": "...", "profiles": [ ... ] }, "applications": [ { "name": "Notepad", "path": "C:\\Windows\\notepad.exe", "icon": "data:image/png;base64,iVBOR..." }, { "name": "Calculator", "path": "explorer.exe", "args": ["shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"], "icon": "data:image/png;base64,iVBOR..." } ], "system_actions": [ { "id": "os.shutdown", "name": "Shut down", "description": "Shut down this PC", "icon": "power", "target": "shutdown.exe", "args": ["/s", "/t", "0"] }, { "id": "os.sleep", "name": "Sleep", "description": "Put this PC to sleep", "icon": "pause", "target": "rundll32.exe", "args": ["powrprof.dll,SetSuspendState", "0,1,0"] } ], "user_accounts": [ { "name": "devtips", "session_id": 2, "session_state": "Active" }, { "name": "KOCO", "session_id": 3, "session_state": "Disc" } ] }
{ "kind": "profiles_accepted", "state": { "revision": 9, "active_profile_id": "...", "profiles": [ ... ] }, "added": 0, "replaced": 0 }
{ "kind": "execute_accepted", "action_id": "mic.toggle", "run_id": "...", "disposition": "started" }
{ "kind": "pong", "nonce": 42, "server_time_ms": 1766000000000 }
{ "kind": "error", "error": { "code": "unknown_action", "message": "unknown action", "retryable": false } }
```

| `kind` | Fields | Meaning |
|---|---|---|
| `auth_required` | `server: ServerInfo`, `pairing: "pin"` | Connection is not authenticated; a PIN pairing (or valid token) is required. `pairing` is `pin` when this reply is returned. |
| `pair_accepted` | `client_id`, `token` | Pairing approved; token issued. Client then sends `Hello` with the token. |
| `hello_accepted` | `session_id`, `server`, `catalog: { actions: [...] }`, `profiles: ProfilesState`, optional `applications: [InstalledApplication]`, optional `system_actions: [SystemActionDescriptor]`, optional `user_accounts: [UserAccountDescriptor]` | Authenticated. The server opens the event stream; first event is `Snapshot`. `profiles.revision == 0` with an empty list means the server has no shared profiles yet; the client should send `profiles_bootstrap`. `applications` (additive, optional) is a best-effort snapshot of GUI applications installed on the PC; entries are `{ name, path, optional args[], optional icon }`. `icon` is an optional `data:image/png;base64,...` (≤ `MAX_APP_ICON_CHARS` = 20,000 chars per app, ≤ `MAX_APP_ICON_TOTAL_CHARS` = 1,600,000 chars per list) extracted on the server's OS and intended for the key chooser/Launch picker; malformed or oversized icons are dropped and clients fall back to a generated monogram. Icons are sent only in `hello_accepted`, not in snapshots. `system_actions` (additive, optional, ≤ `MAX_SYSTEM_ACTIONS` = 16) is the server-selected OS action list for its own platform; entries are `{ id, name, optional description, icon, target, optional args[] }` (e.g. `os.lock`, `os.sleep`, `os.sign_out`, `os.restart`, `os.shutdown` on Windows; `osascript` on macOS; `systemctl poweroff` on Linux). Clients render these as the **OS actions** chooser category and turn a chosen entry into a Launch custom action; nothing executes until the user presses the bound key. `user_accounts` (additive, optional, ≤ `MAX_USER_ACCOUNTS` = 32) lists local OS accounts that **currently have a signed-in session**, each as `{ name, session_id, session_state }`; no passwords or credentials are accepted, stored, or sent, and there is no auto-login. Clients render them as the **User accounts** chooser category for password-less session-switch and one-key toggle actions (`switch_session` / `toggle_session` helper requests). Older servers omit `icon`/`applications`/`system_actions`/`user_accounts` (clients treat them as absent); older clients ignore unknown fields. No protocol bump is required. |
| `profiles_accepted` | `state: ProfilesState`, `added: u32`, `replaced: u32` | Shared-profile operation accepted; `state` is authoritative after the operation. `added`/`replaced` are non-zero only for imports/bootstrap. |
| `execute_accepted` | `action_id`, `run_id`, `disposition: "started" \| "queued" \| "duplicate" \| "stopped"` | Request admitted. Completion arrives via `execution_finished`; state via `action_state_changed`. `duplicate` means the same `(client_id, request_id)` was already admitted; the same `run_id` is returned and nothing new is executed. `stopped` means an active repeating action was cancelled by this press; no new run started and no `execution_finished` is sent for the stop request itself (the cancelled run reports its own terminal event). |
| `pong` | `nonce`, `server_time_ms` | Round-trip/diagnostic probe; timestamps are Unix ms. |
| `server_renamed` | `server: ServerInfo` | Reply to `rename_server` (and **event** type below): the PC now uses the new `server.name`. Server ID, platform, app version and protocol version are unchanged; pairings remain valid. |
| `error` | `error: { code, message, retryable }` | Request failed. Execution failures that occur *after* admission use `execution_finished` instead. |

`ServerInfo`:

```json
{
  "server_id": "3f9a1c02-...",
  "name": "Streaming Rig",
  "app_version": "0.1.0",
  "protocol_version": 6,
  "platform": "windows",
  "available_script_languages": ["python", "sh", "bash"]
}
```

`available_script_languages` is an optional additive capability. It lists the
script languages whose interpreter resolves on the server (including configured
interpreter overrides) at server startup: `python`, `powershell`, `sh`, `bash`,
and `pwsh`. Older servers omit the field; clients must treat `None` as unknown
and keep the legacy fixed language list. An explicitly empty list means the
server found no usable script interpreter and should disable script-step
creation. Older clients ignore the new field. No protocol bump is required.

`ActionCatalog` / `ActionDescriptor`:

```json
{
  "actions": [
    {
      "id": "mic.toggle",
      "name": "Microphone",
      "description": "Toggle the default microphone",
      "icon": "mic",
      "color": "#38bdf8",
      "feedback": "toggle",
      "enabled": true
    }
  ]
}
```

- `description`, `color` are optional and omitted when absent.
- `icon` is a closed enum (`streamdeck_protocol::IconName`, kebab-case); unknown
  icons fail deserialization and are a protocol error.
- `feedback`: `momentary` (flash only) or `toggle` (server flips `active` after a
  successful run).
- `enabled: false` actions remain visible in binding pickers but `execute` returns
  `action_disabled`.
- Execution details (macro operations, script paths, arguments, preflight checks)
  are **never** included.

### 4.5 Error codes

`error: { code, message, retryable }`; `message` is sanitized (control characters
replaced, trimmed, ≤240 chars + ellipsis). It never includes paths, arguments, or
script output.

| Code | Meaning | Retryable? |
|---|---|---|
| `invalid_request` | Malformed or out-of-state request (e.g. `Execute` before auth, bad Hello) | No |
| `unsupported_protocol` | `Hello.protocol_version` not supported | No |
| `unauthorized` | Missing/invalid token or not authenticated | No (re-pair) |
| `pairing_disabled` | `Pair` received while pairing is disabled | No |
| `pairing_failed` | Wrong/expired/consumed PIN, approval denied, attempts exhausted (fixed PIN: wait for the lockout) | No (new PIN / wait for lockout) |
| `rate_limited` | Too many attempts/requests from this client/connection | Yes (after delay) |
| `unknown_action` | Action ID not in catalog | No |
| `action_disabled` | Action exists but is disabled | No |
| `action_busy` | Running under `drop` policy, or `cancel` admission could not preempt | Yes |
| `queue_full` | Per-action queue has a waiting request | Yes |
| `overloaded` | Server connection/execution capacity exhausted | Yes |
| `internal` | Unexpected server error; details only in logs | Maybe |

A `pong`, `hello_accepted`, or `pair_accepted` reply whose `kind` does not match
the request is a protocol violation; the client should close and re-sync.

---

## 5. Session lifecycle and state machine

### 5.1 Handshake

```mermaid
stateDiagram-v2
    [*] --> TLS
    TLS --> Unauthenticated: ALPN ok, handshake timeout starts
    Unauthenticated --> AuthPending: Pair sent (PIN valid)
    AuthPending --> Unauthenticated: denied / timeout / error
    Unauthenticated --> Authenticated: Hello(token valid) or pairing disabled
    AuthPending --> Unauthenticated: PairAccepted (token issued; client sends Hello)
    Unauthenticated --> Closed: auth timeout / invalid Hello / protocol error
    Authenticated --> Closed: close / idle timeout / server shutdown
```

1. TLS handshake (pinned, ALPN). Any certificate/pin/ALPN failure rejects before
   application messages.
2. Client opens the control stream and sends `Hello` first. While unauthenticated,
   the server also accepts `Pair` as a first frame; `Execute`/`Ping` are rejected
   with `unauthorized`. Only one successful `Hello` is allowed per connection.
3. Server enforces protocol version, client info validation, auth:
   - valid token → `hello_accepted`; open event stream; send `Snapshot` first.
   - pairing disabled → accept unauthenticated? **No**: pairing disabled means the
     server accepts clients with `token: null` (trusted-LAN mode) and creates an
     anonymous session. It is an explicit config choice (`pairing = "disabled"`).
   - otherwise → `auth_required { server, pairing: "pin" }`.
4. With `auth_required`, client may send `Pair` (possibly after prompting for PIN).
   One pending pairing at a time; repeated `Pair` attempts rate-limited.
   - Approved → `pair_accepted { client_id, token }`; connection remains
     unauthenticated; client sends `Hello { token }`.
   - Denied/invalid → `error` (`pairing_failed`/`rate_limited`).
5. After `hello_accepted`, server opens the event stream and sends:
   - `Snapshot { snapshot: { revision, actions } }` first;
   - then `ActionStateChanged` and `ExecutionFinished` events, and
     `ServerShutdown` on shutdown.
6. Client sends `Execute` and `Ping` freely; invalid requests return `error`.
   Unauthenticated connections are closed after the initial auth timeout (10 s
   to send `Hello`) or, after `AuthRequired`, the interactive pairing window
   described in §1 (default 210 s).
7. Server keeps at most one active authenticated session per `ClientId`; a new
   authenticated session for the same ID supersedes the old (old session receives
   a close; client treats as replaced). Distinct clients coexist.

When pairing is disabled, the server still requires a valid `Hello` and applies
all action/concurrency rules; no token is issued. mDNS `pair=disabled` tells the
client to skip PIN UI. This mode is not recommended on shared/untrusted LANs.

### 5.2 Execute admission and idempotency

- Before running anything, the engine atomically checks its dedupe cache for
  `(client_id, request_id)`:
  - Hit → return the cached `execute_accepted` (same `run_id`) with
    `disposition: "duplicate"`; emit no events.
  - Miss → validate action (`unknown_action`, `action_disabled`), apply the
    action's concurrency policy, assign a `RunId`, cache the admission, and return
    `execute_accepted` (`started` or `queued`).
- Errors before admission are not cached; a retry may succeed. A retry after a
  lost reply with the same request ID finds the cached admission and never re-runs.
- Deliberate repeated presses use fresh request IDs. The dedupe cache is bounded
  and TTL-based (default 300 s); entries expire after completion. It is in-memory,
  so a server crash loses it; scripts can dedupe via `STREAMDECK_REQUEST_ID`.
- Dedupe is scoped by `ClientId` (not connection), so a retry after reconnect with
  the same client ID is deduplicated. Reconnecting does not reset it.
- The v1 Android client does **not** auto-resend an in-flight `Execute` after a
  timeout or reconnect: it clears optimistic pending state on the new snapshot and
  the user re-presses if needed (a manual re-press is a new deliberate request with
  a fresh `RequestId`). The server-side idempotency cache still protects any
  transport/client retry that reuses the same `RequestId`.

### 5.3 State synchronization

Server state is keyed by `ActionId` and shared by all clients.

`ActionState`:

```json
{
  "action_id": "obs.record.toggle",
  "active": true,
  "running": false,
  "updated_at_ms": 1766000000123
}
```

`Snapshot` (first event):

```json
{
  "type": "snapshot",
  "snapshot": {
    "revision": 7,
    "actions": [ { "action_id": "obs.record.toggle", "active": true, "running": false, "updated_at_ms": 1766000000123 } ],
    "countdowns": [ { "action_id": "custom.mute", "remaining_ms": 4200 } ]
  }
}
```

`countdowns` (v4) lists actions currently waiting on a delay, with the remaining
milliseconds measured when the snapshot/event is produced. It is omitted when
empty. Countdowns are transient and do not participate in `StateRevision`.

`ActionStateChanged`:

```json
{
  "type": "action_state_changed",
  "revision": 8,
  "state": { "action_id": "mic.toggle", "active": true, "running": false, "updated_at_ms": 1766000000456 }
}
```

`ExecutionFinished`:

```json
{
  "type": "execution_finished",
  "request_id": "0f4c9a2e-6a4d-4f36-9d0e-3f6a1b2c3d4e",
  "run_id": "8e2a6f34-2f5e-47a1-a5d8-4b6c7d8e9f01",
  "action_id": "mic.toggle",
  "outcome": { "status": "succeeded" },
  "duration_ms": 42,
  "finished_at_ms": 1766000000460
}
```

`outcome` variants:

- `{ "status": "succeeded" }`
- `{ "status": "failed", "message": "script 'fail_demo' exited with code 1" }`
  (bounded, server-authored; details in server logs)
- `{ "status": "cancelled" }`

`ActionCountdown` (v4):

```json
{ "type": "action_countdown", "action_id": "custom.mute", "remaining_ms": 5000 }
```

Emitted when an engine wait/delay begins (`remaining_ms` = full duration), and
again with `remaining_ms: 0` when it ends or is cancelled. It covers explicit
`wait` steps, app-authored wait-before delays, and config action `delay_ms`.
Clients run a local countdown from receipt (displaying
`ceil(remaining_ms / 1000)` seconds in place of the key icon) and clear it on a
`0` event, on snapshot replacement, or when it expires locally. Countdown events
are independent of `StateRevision` and may interleave with state events; they
are typically ordered after the `running = true` state change and before the
wait completes. A late subscriber receives current countdowns in
`Snapshot.countdowns`.

`ProfilesChanged` (v2; includes custom actions in v3):

```json
{
  "type": "profiles_changed",
  "state": {
    "revision": 10,
    "active_profile_id": "4a7c1e02-...",
    "profiles": [ { "id": "4a7c1e02-...", "name": "Streaming 15", "layout": { "columns": 5, "rows": 8 }, "keys": [ ... ] } ],
    "custom_actions": [ { "id": "custom.1aa2...", "name": "Inline Script Demo", "steps": [ ... ] } ]
  }
}
```

Sent to every authenticated session after any accepted deck mutation
(bootstrap, save, delete, activate, import, custom-action save/delete). It is
independent of action-state revisions; the initial deck state comes from
`HelloAccepted.profiles`.

`CatalogChanged` (v3):

```json
{
  "type": "catalog_changed",
  "catalog": { "actions": [ { "id": "custom.1aa2...", "name": "Inline Script Demo", "feedback": "momentary", "enabled": true } ] },
  "state": { "revision": 5, "actions": [ { "action_id": "custom.1aa2...", "active": false, "running": false, "updated_at_ms": 1766000000123 } ] }
}
```

Sent when app-authored actions are added, edited, removed, or imported. It
carries the complete new catalog and a full action-state snapshot; clients
replace both. Existing action states are preserved; new actions start from their
declared initial state; removed actions are dropped.

`ServerShutdown`:

```json
{ "type": "server_shutdown", "reason": "restarting", "retry_after_ms": 500 }
```

`reason`: `shutting_down` or `restarting`. The QUIC connection closes afterwards.

`ServerRenamed` (v6):

```json
{ "type": "server_renamed", "server": { "server_id": "...", "name": "Editing Studio", "app_version": "0.1.0", "protocol_version": 6, "platform": "windows" } }
```

Sent to **every** authenticated session immediately after a successful
`rename_server`. Clients update the deck header, Switch PC list, discovery cache
and stored pairing name; the mDNS instance is re-registered under the new name
(`<name> [<id8>]`). Unauthenticated `rename_server` requests fail with
`unauthorized`; a name with surrounding whitespace, control characters, empty
text or >48 characters is rejected by `DisplayName` validation (deserialization
or `invalid_request`). A config-file write failure returns `error` with code
`internal` and leaves the name unchanged.

**Rules:**

- The server sends exactly one `Snapshot` as the first event of every authenticated
  session. Events on the event stream are ordered by QUIC; the snapshot precedes
  any delta generated after subscription. Shared profile state is delivered in
  `HelloAccepted.profiles` (not as an event); subsequent changes arrive as
  `ProfilesChanged`. Catalog changes arrive as `CatalogChanged` with a new state
  snapshot.
- **Shared deck revision:** each accepted profile/custom-action mutation
  increments `ProfilesState.revision` and is broadcast. Clients apply the state
  only when the revision is newer than their current deck revision; an equal or
  older `ProfilesChanged` is ignored. Profile/custom-action changes do not alter
  `StateRevision` (except that catalog replacement carries a snapshot). A
  bootstrap on an already-initialized server is a no-op and returns the current
  state with `added = 0`.
- A client connecting to a server with `profiles.revision == 0` publishes its
  local set with `profiles_bootstrap`; other clients adopt the resulting state.
  Clients with an initialized server replace their local profile cache (and set
  the server-specific active profile) from the server state, then apply later
  broadcasts.
- **Run event order:** on admission/start the server emits `ActionStateChanged`
  (`running = true`). A wait/delay emits `ActionCountdown` start/end events
  around it (independent of revision). On completion the server first emits the
  final `ActionStateChanged` (`running = false`, and `active` already toggled on
  success) and then emits `ExecutionFinished`. A queued run emits its start
  transition when it actually begins. Clients must still tolerate other clients'
  runs and any interleaving caused by parallel actions.
- **Countdowns:** countdown events carry the remaining time at emission; clients
  anchor it to their local monotonic clock and never treat it as durable state.
  A `0` event clears that action's countdown. `Snapshot.countdowns` seeds any
  active waits on connect/reconnect; `CatalogChanged.state` likewise carries the
  current countdowns. If several parallel runs of the same action wait, the last
  started countdown wins on clients; the server only clears it when the matching
  run ends.
- `StateRevision` increments on every mutation; `Snapshot.revision` and
  `ActionStateChanged.revision` are monotonic within a server process. A reconnect
  creates a new session and a new snapshot; clients must reset their local revision
  to the snapshot's and discard older deltas.
- Client state machine:
  - `Snapshot`: replace all action states; clear transient flashes/pending requests;
    set `revision`.
  - `ActionStateChanged`: apply if `revision > current_revision`; set revision.
    (A delta with `<=` is stale and ignored.)
  - `ExecutionFinished`: if it matches a pending local request, clear pending; flash
    success/error on all keys bound to `action_id`; do not treat as durable state.
  - On reconnect or missing snapshot: ignore deltas until the snapshot arrives.
- `running` is true while any run of that action is executing (parallel counts).
  `active` is meaningful for toggle actions and changes only after a successful
  run; momentary actions keep `active = false`.
- Success/error flashes are transient UI effects driven by `ExecutionFinished`; they
  are not replayed from snapshots. Persistent indicator state uses `active`/`running`.
- Execution failures after admission are **not** RPC errors; they arrive as
  `execution_finished` with `outcome.status = "failed"` (or `cancelled`).

### 5.4 Ping and diagnostics

`ping { nonce }` → `pong { nonce, server_time_ms }`. Clients may use it to display
RTT or check liveness; QUIC keepalive handles idle connection liveness. RPC reply
timeouts are client-side policy (e.g. 5 s normal, 60 s Pair).

---

## 6. Pairing and authentication details

1. TLS establishes a channel pinned to the fingerprint advertised in TXT. The
   client stores `(ServerId, fingerprint)` after first successful pairing.
2. `Hello` with no token (or unknown token) → `auth_required` when `pair=pin`.
   Invalid tokens are treated as "not paired"; the client clears the stored token
   and asks for the PIN again.
3. Server displays a six-digit PIN (regenerated every 120 s by default) and the
   server name. Operator communicates it out-of-band to the phone user. Never put
   PINs in logs/files with broad access; console display only.
4. Client sends `Pair { client, pin }`. Server:
   - validates PIN format and matches the current PIN in constant time, TTL, and
     attempt counters (per code and per connection/IP);
   - opens an approval prompt on the PC console (default) with client name,
     platform, app version, and server identity; operator approves/denies within
     the approval timeout (60 s). `pairing_approval = "auto"` skips this.
   - On approval, generates 256-bit random token, stores SHA-256(token) with
     `client_id`/name/time, returns token once. PIN is consumed/rotated.
   - Denial, timeout, or too many attempts → `error` (`pairing_failed`/`rate_limited`);
     rotate PIN as appropriate.
5. Client persists the token in app-private storage and sends `Hello { token }`.
   Server compares hashes in constant time; success → session.
6. Revocation: stop the server, run `--unpair <client-uuid|all>` (or edit
   `paired_clients.json`), and restart; the client's next `Hello` with the old
   token gets `auth_required`. The client can also clear its own pairing in
   **Switch PC → Remove pairing**. With `pairing = "disabled"` there is no token
   and no server-side pairing to revoke; any LAN client may connect. A fixed
   `pairing_pin` is reusable until changed; a random PIN rotates. Rotating the
   server TLS identity invalidates fingerprints and forces re-pairing.
7. Tokens are bearer credentials over the pinned TLS channel; they are never sent
   in TXT, logs, profile exports, or Tauri IPC events. Tauri's frontend only sends
   the PIN and receives typed status; token handling stays in Rust.

**Residual risk:** first pairing is TOFU + PIN + approval. A determined active
on-path attacker who can spoof mDNS and relay the PIN could attempt a code relay;
the PC approval prompt is the user-visible gate. QR pairing carrying the
fingerprint out-of-band (or SPAKE2) is the recommended next hardening step, see
[architecture.md §8](./architecture.md#8-security-and-threat-model).

---

## 7. Portable profile format

Profiles remain portable JSON (`ProfileBundle`), but as of protocol v2 the
**server owns one shared set per server instance** and syncs every accepted
change to all connected clients. Protocol v3 adds **app-authored custom actions
with inline script source** to the same shared state and the same single export
file, so importing a bundle installs runnable actions (see §7.4 and
[ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md)). Clients keep
`profiles.json` as a local cache for offline rendering/export; while connected,
mutations go through the server (see §4.3). The server stores
`<data>/shared_profiles.json` (revision + active profile + profiles + custom
actions) and exposes `--import-profiles <path>` for offline migration; inline
scripts are materialized under `<data>/custom_scripts/` when compiled. The server
still resolves/executes all bindings and actions; clients never execute code.

### 7.1 Bundle envelope

```json
{
  "format": "streamdeck.profiles",
  "schema_version": 1,
  "profiles": [ { ... } ],
  "custom_actions": [ { "id": "custom.1aa2...", "name": "Inline Script Demo", "steps": [ ... ] } ],
  "exported_at_ms": 1766000000000,
  "app_version": "0.1.0"
}
```

| Field | Rules |
|---|---|
| `format` | Must be exactly `"streamdeck.profiles"` |
| `schema_version` | Must equal `1`; other versions → `UnsupportedSchemaVersion` (migrations future) |
| `profiles` | 0..=100 entries; unique `id`; each valid |
| `custom_actions` | Optional (0..=64); unique `id`; each valid; inline script source included. Exported by the app; old v2 bundles without it import with none. |
| `exported_at_ms` | Optional Unix ms timestamp |
| `app_version` | Optional string |
| Unknown fields | **Rejected** (`deny_unknown_fields`) at every level |

Import is all-or-nothing after full validation. Byte cap 2 MiB is checked before
parsing. Export sorts each profile's keys by slot and emits pretty JSON.

### 7.2 Profile

```json
{
  "id": "b3a6c1d2-...",
  "name": "Streaming 15",
  "layout": { "columns": 3, "rows": 5 },
  "keys": [
    {
      "slot": 0,
      "action_id": "mic.toggle",
      "label": "Mic",
      "icon": "mic",
      "color": "#38bdf8"
    },
    {
      "slot": 1,
      "label": "Open slot",
      "icon": "plus"
    }
  ],
  "appearance": {
    "theme": "midnight",
    "accent": "#38bdf8"
  }
}
```

| Field | Rules |
|---|---|
| `id` | UUID; stable across export/import; duplicates rejected within a bundle |
| `name` | 1–48 chars, trimmed, no control chars |
| `layout` | `{ columns, rows }`, each 1..=8; `columns*rows <= 64`; presets: 15 = 3×5, 32 = 4×8, 40 = 5×8 |
| `keys` | Sparse list; at most one per slot; `slot` in `0..columns*rows`; unique slots; each binding has an action, a label, or both |
| `appearance` | Optional; `theme`: `midnight` (default), `slate`, `daylight`; `accent`: optional `#rrggbb` |
| Unknown fields | Rejected |

`KeyBinding`:

| Field | Required | Rules |
|---|---|---|
| `slot` | yes | 0-based row-major index; `< columns*rows`; no duplicates |
| `action_id` | no | Valid action identifier; may be unknown to the currently connected server → render unavailable |
| `label` | no | 1–32 chars, trimmed, no control chars; falls back to action catalog name; required if `action_id` is absent (placeholder tile) |
| `icon` | no | Closed `IconName` vocabulary; falls back to catalog icon |
| `color` | no | `#rrggbb`; falls back to catalog color/accent |
| `appearance` | no | Optional look overrides: `background_color`, `background_image` (`aurora`, `nebula`, `sunset`, `ocean`, `forest`, `grid`, `ember`, `stars`), `background_animation` (`drift`, `breathe`, `shimmer`, `orbit`), `text_color`, `text_font` (`system`, `mono`, `serif`, `rounded`, `display`, `hand`), `text_size` (`small`, `medium`, `large`), `text_align` (`left`, `center`, `right`), `text_valign` (`top`, `middle`, `bottom`). All fields optional. Omitted from pre-v8 views. |
| `action_id` + `label` both absent | invalid | Empty binding rejected |

- Unbound slots are simply absent. A label-only binding is a non-executable
  placeholder tile.
- Bindings refer to actions by ID; the server action catalog owns execution.
  Missing/disabled actions are not silently rebound.
- Grid presets are convenience constants; the profile stores concrete dimensions,
  so future/custom layouts need no schema change.
- `IconName` vocabulary (kebab-case): `command`, `mic`, `mic-off`, `record`, `stop`,
  `play`, `pause`, `skip-forward`, `skip-back`, `volume-up`, `volume-down`,
  `volume-mute`, `camera`, `monitor`, `terminal`, `file-text`, `folder`, `settings`,
  `power`, `refresh`, `scissors`, `save`, `send`, `link`, `keyboard`, `mouse`,
  `lightbulb`, `star`, `layout-grid`, `wrench`, `eye`, `eye-off`, `bell`, `music`,
  `clipboard`, `lock`, `unlock`, `alert-triangle`, `zap`, `globe`.
- A binding whose action is missing from the connected catalog renders disabled
  with an "unavailable" indicator; importing preserves the ID so the profile works
  when reconnected to a server that provides it.
- Profile IDs/names are display-only except for storage identity; never use names
  as file paths.

### 7.3 Import policy

- `Merge`: profiles and custom actions with an existing ID are replaced by the
  imported version; new IDs are appended; existing entries not present are
  untouched.
- `Replace`: after explicit confirmation, the imported profile set **and custom
  action set** replace the shared ones. An import with zero profiles is rejected.
- While connected, imports are applied by the server atomically and broadcast to
  all clients; the UI requires a connection. Custom actions are compiled into the
  catalog and inline scripts materialized before the import is accepted, so
  imported keys run immediately. Offline migration/restore uses
  `streamdeck-server --import-profiles <bundle.json> --data-dir <dir>` with the
  server stopped (then restart it; custom actions compile at startup). Catalog
  binding validation is a UI concern and does not reject unknown action IDs
  (they may exist on another PC). Structural validity is always enforced.
- Export includes all profiles plus custom actions and inline script source;
  tokens, server fingerprints, preferences, PC config actions, and server config
  are never included. Export works offline from the local cache.
- **Trust warning:** a bundle can contain executable code. The UI warns on
  import and never auto-runs scripts on import; only import bundles you trust.
  Paired clients are trusted to author actions (see §4.3 and ADR-0007).
- First-time migration: a server with no shared profiles accepts the first
  client's local set (profiles + custom actions) via `profiles_bootstrap`; later
  clients adopt server state. Local edits made while disconnected are not merged
  automatically — connect, then edit or import.

### 7.4 Custom actions and inline scripts (v3)

`CustomAction` fields:

| Field | Rules |
|---|---|
| `id` | Valid `ActionId`; unique within custom actions; must not collide with a config action or generated script ID |
| `name` / `description` / `icon` / `color` | Same validated types/limits as catalog actions |
| `feedback` | `momentary` (default) or `toggle`; `toggle` + `parallel` rejected; `initial_active` only for toggle |
| `animation` | Optional key animation preset: `classic` (default), `bounce`, `flip`, `pulse`, `shine`, or `ripple`. Omitted when classic so pre-v8 peers see no unknown field. |
| `concurrency` | `drop` (default), `queue`, `cancel_previous`, `parallel` |
| `repeat_after_ms` | Optional; at least 100. After all steps finish successfully, wait this many milliseconds (with a countdown), then run again indefinitely. Pressing the action again while it is active stops it. Requires momentary feedback and `drop` concurrency; folder actions cannot repeat. |
| `steps` | 1..=32 typed steps (multi-action = multiple steps); fail-fast, total delay ≤600 s |

Step types (`tag = "type"`):

| `type` | Fields | Behavior |
|---|---|---|
| `script` | `language`: `python` \| `powershell` \| `sh` \| `bash` \| `pwsh`; `code` (1..=64 KiB); optional `timeout_ms` (1..=120000); optional `delay_ms` | Inline source saved in the action/bundle; server writes a managed file under `<data>/custom_scripts/` and runs it with the existing script runner (preflight/interpreter/timeout/tree-kill/log caps apply). |
| `hotkey` | `key` chord string (e.g. `ctrl+shift+s`, `mediaplaypause`, `mute`); optional `delay_ms` | Compiled to a validated macro `key_tap`. Multimedia/volume actions are hotkey steps. |
| `text` | `text` (1..=4096 chars, no NUL); optional `delay_ms` | Compiled to macro `text`. |
| `open_url` | `url` (`http://` or `https://`, ≤2048, no whitespace/quotes/controls); optional `delay_ms` | Server opens it with the OS default handler (`cmd /C start`, `open`, or `xdg-open`). |
| `launch` | `target` (≤512), optional `args` (≤16 × 512); optional `delay_ms` | Server spawns the application/file directly (no shell); the process runs independently. |
| `wait` | `ms` (`u64`, no upper cap) | Cancellation-aware delay. |
| `switch_profile` | `profile_id` (must exist in shared profiles); optional `delay_ms` | Server switches the shared active profile; all clients follow via `profiles_changed`. |
| `folder` | `profile_id` (must exist in shared profiles) | Navigation-only: clients open that profile as a folder page with a client-rendered Back button in the first grid cell (and a Home button in the second cell when the page is nested more than one level deep); the action must contain exactly this one step. The server compiles it as a no-op (a direct `execute` succeeds without OS/input effects). Folder pages are profiles in the shared set; they open from the folder key rather than appearing in the root profile picker. |

- `CustomActionSave` validates structure, compiles the action with config
  actions, checks switch-profile targets and action-ID/script-ID collisions, and
  persists `<data>/shared_profiles.json` atomically before swapping the engine
  registry. A failed compile never persists.
- **`delay_ms` on app-authored steps is a wait-before delay:** the compiler
  emits a `Wait` step before the action step. A Hotkey step with `key = "mute"`
  and `delay_ms = 5000` waits 5 seconds, then sends Mute. This is intentionally
  different from config-defined `[[actions.steps]]`, where `delay_ms` remains an
  after-step delay. `delay_ms` is capped at 60 s; total declared delay
  (`delay_ms` + `wait.ms`) is capped at 600 s.
- To pause *after* a step in an authored action, add a separate `wait` step.
- **Folder actions (v5):** a folder action must have exactly one `folder` step; its
  target profile must exist when the action is compiled (save/import/bootstrap).
  Clients intercept folder keys locally instead of sending `execute`; opening a
  folder is client-local UI navigation (the shared active profile is unchanged).
  Every folder page always renders the full grid with a Back button in its first
  cell (not stored as a key; never deletable), returns to the previous
  folder/root, and shows the folder's configured keys after the fixed navigation
  cells; all other cells remain visible as empty keys. At depth > 1 a second fixed
  Home key (cell 2) jumps to the root deck. Folder page keys are stored with the
  leading cells reserved for navigation, so at depth 1 the client displays stored
  key slot `n` at cell `n + 1`, and at depth 2+ at cell `n + 2` (legacy folders
  that used earlier cells keep their keys in later cells). Folder pages are normal
  profiles: they sync, export, import, and can be edited from inside the folder
  (click an empty key to choose an action; right-click/long-press a key to edit;
  Profiles → Edit for profile layout/drag). The profile editor reserves the same
  fixed cells (slot 1 Back; slot 2 Home when nested). Deleting the folder action
  removes its folder page when no other folder action references it.
- Inline scripts are source-only on the wire and in exports. Generated managed
  filenames and script IDs (`sdinline.aN.sM`) are server implementation details
  and are not stable/portable identifiers.
- **Not included yet:** random action, multi-action switch, key logic,
  soundboard, hardware controls, press/hold/release triggers, per-key
  parameters, plugin/marketplace actions, custom image icons.

---

## 8. Versioning and compatibility

| Version knob | Current | Incompatible change handling |
|---|---|---|
| ALPN | `streamdeck/8` + `streamdeck/7` + `streamdeck/6` | Peers offer/accept the supported window and negotiate the highest common version; mDNS `pv` has one legacy alias per older supported version |
| `Hello.protocol_version` | negotiated from ALPN (6, 7 or 8) | Server accepts the rolling window and requires Hello to match the negotiated ALPN; otherwise returns `unsupported_protocol` |
| mDNS TXT `pv` | primary `8` plus legacy aliases `7` and `6` | Server advertises one alias per older supported version so old clients that compare `pv` exactly can still discover it |
| Profile `schema_version` | `1` | Import rejects other versions; future migrations run before validation |
| mDNS `proto` | `quic` | Unknown transport rejected |

Rules for evolving within a protocol version without a bump:

- Add optional fields with serde defaults; clients/servers ignore unknown object
  fields. Never change field meaning, enum tag names, or requiredness. (Examples:
  `hello_accepted.applications` (with its optional `icon` data URL),
  `hello_accepted.system_actions` and `hello_accepted.user_accounts` were added
  without a bump; unknown to older peers and defaulted to empty/absent.
  `user_accounts` lists only signed-in accounts and carries no credentials; no
  password/auto-login RPC exists. Credentials are never carried in profiles or
  Snapshot.)
- Add enum variants only when older peers can safely ignore/reject them under a
  documented rule (for example new icon names require profile schema awareness).
  Removing/renaming variants is breaking.
- Profile schema changes always bump `schema_version` and add an explicit
  migration path; unknown profile fields are rejected rather than ignored.
- Protocol and profile schemas version independently. A server may support
  multiple profile schema versions in its importer, but this version supports
  exactly 1.
- **Rolling window:** both sides offer all versions in
  `SUPPORTED_PROTOCOL_VERSIONS`; ALPN selects the highest common one. This build
  supports v8, v7 and v6; when v9 is introduced, v6 is dropped. Earlier protocol
  steps were: v3 custom actions/catalog events; v4 countdowns; v5 folder steps;
  v6 live rename; v7 `CustomAction.repeat_after_ms` and
  `ExecuteDisposition::Stopped`; v8 `CustomAction.animation`.
- **Per-version views:** the strict `CustomAction` type means fields introduced
  after the peer's protocol must be projected away. v6 clients cannot decode
  `repeat_after_ms` or `stopped`; v7 clients cannot decode `animation` (and v6
  cannot decode either). v6 views omit repeat metadata and never receive
  `stopped`; a v6 Execute of a repeat-enabled action runs once without the loop.
  A v6/v7 save/import/import-bootstrap preserves the server-owned fields by
  action ID. Repeat interval is preserved for v6; animation is preserved for v6
  and v7.
- v0.4.30 clients (v6-only) require an exact `pv=6` mDNS record. The server
  therefore publishes distinct legacy service aliases with `pv=6` and `pv=7`,
  same server ID, certificate and port, while current clients use the normal
  `pv=8` record.
  v0.4.32+ clients count all versions as one logical server in the discovery
  cache. A v0.4.30 picker may briefly show the pv7 alias as an incompatible
  service alongside the usable pv6 card; tap that card once to connect/update.
- Adding new `CustomActionStep` variants is breaking for older peers because
  step payloads are strictly validated; bump the protocol version or document a
  safe-ignore rule before doing so.

---

## 9. State-machine summary for client-core

```
Idle
 ├─ start discovery → Discovering (servers live-updated)
 └─ select server → Connecting
Connecting
 ├─ QUIC/TLS pinned ok → Handshaking (Hello)
 ├─ auth_required → Pairing (PIN entry → Pair → approval wait)
 ├─ connection error → Reconnecting (backoff if server still discovered) / Error
 └─ stale address → Verify discovery → retry other addresses
Pairing
 ├─ pair_accepted → Handshaking (Hello with token)
 ├─ denied/expired → Pairing error (retry with new PIN) or Error
 └─ timeout/cancel → Disconnected/back to server picker
Handshaking
 ├─ hello_accepted (server, catalog, profiles+custom actions) → Syncing
 └─ error → Error / re-pair
Syncing
 ├─ Snapshot (first event) → apply action state
 ├─ profiles.revision == 0: profiles_bootstrap(local profiles + custom actions) → apply returned state
 ├─ profiles.revision > 0: apply server profiles + custom actions + active selection
 └─ both applied → Connected
Connected
 ├─ Execute → optimistic pending; ExecuteAccepted/ExecutionFinished
 ├─ ActionStateChanged → update state
 ├─ ExecutionFinished → flash + clear pending
 ├─ ProfilesChanged → replace local profile/custom-action cache + shared active; emit UI events
 ├─ CatalogChanged → replace catalog + action states; emit catalog/state events
 ├─ Profile save/delete/activate/import + custom-action save/delete RPCs → accepted + broadcasts
 ├─ disconnect/network → Reconnecting
 ├─ select other server → Switching → Connecting
 └─ server_shutdown → Offline/Reconnecting
Offline/Reconnecting
 ├─ discovery resolves again / backoff → Connecting
 └─ user selects another/forget → Idle
```

All transitions are serialized by the connection supervisor; UI events carry
generation/session identifiers so stale async results from a previous server are
discarded after switching.

---

## 10. Wire examples (end-to-end)

A complete successful exchange after pairing (control stream frames shown as JSON;
each is length-prefixed on the wire):

```
→ {"id":"1b...","request":{"type":"hello","protocol_version":3,"client":{"client_id":"7a...","name":"Galaxy S25 Ultra","platform":"android","app_version":"0.1.0"},"token":"..."}}
← {"id":"1b...","reply":{"kind":"auth_required","server":{"server_id":"3f...","name":"Streaming Rig","app_version":"0.1.0","protocol_version":3,"platform":"windows"},"pairing":"pin"}}
→ {"id":"2c...","request":{"type":"pair","client":{...},"pin":"123456"}}
← {"id":"2c...","reply":{"kind":"pair_accepted","client_id":"7a...","token":"..."}}
→ {"id":"3d...","request":{"type":"hello","protocol_version":3,"client":{...},"token":"..."}}
← {"id":"3d...","reply":{"kind":"hello_accepted","session_id":"...","server":{...},"catalog":{"actions":[...]},"profiles":{"revision":0,"profiles":[],"custom_actions":[]}}}
   event stream:
← {"type":"snapshot","snapshot":{"revision":0,"actions":[...]}}
   shared deck state (only when the server had no shared set yet):
→ {"id":"39...","request":{"type":"profiles_bootstrap","profiles":[{...}],"active_profile_id":"4a...","custom_actions":[{...}]}}
← {"id":"39...","reply":{"kind":"profiles_accepted","state":{"revision":1,"active_profile_id":"4a...","profiles":[{...}],"custom_actions":[{...}]},"added":3,"replaced":0}}
← {"type":"catalog_changed","catalog":{"actions":[...]},"state":{"revision":0,"actions":[...]}}
← {"type":"profiles_changed","state":{"revision":1,"active_profile_id":"4a...","profiles":[{...}],"custom_actions":[{...}]}}
   app-authored action saved from the editor (inline script):
→ {"id":"3f...","request":{"type":"custom_action_save","action":{"id":"custom.1aa2...","name":"Inline Script Demo","steps":[{"type":"script","language":"python","code":"print('hi')"}]}}}
← {"id":"3f...","reply":{"kind":"profiles_accepted","state":{"revision":2,...},"added":0,"replaced":0}}
← {"type":"catalog_changed","catalog":{"actions":[...]},"state":{"revision":0,"actions":[...]}}
← {"type":"profiles_changed","state":{"revision":2,...}}
   a second client receives deck state in HelloAccepted; profile edits broadcast:
→ {"id":"40...","request":{"type":"profile_save","profile":{"id":"4a...","name":"Streaming 15","layout":{"columns":5,"rows":8},"keys":[...]}}}
← {"id":"40...","reply":{"kind":"profiles_accepted","state":{"revision":3,"active_profile_id":"4a...","profiles":[...]},"added":0,"replaced":0}}
← {"type":"profiles_changed","state":{"revision":3,...}}
→ {"id":"4b...","request":{"type":"execute","action_id":"custom.1aa2..."}}
← {"id":"4b...","reply":{"kind":"execute_accepted","action_id":"custom.1aa2...","run_id":"...","disposition":"started"}}
← {"type":"action_state_changed","revision":1,"state":{"action_id":"custom.1aa2...","active":false,"running":true,"updated_at_ms":...}}
← {"type":"action_state_changed","revision":2,"state":{"action_id":"custom.1aa2...","active":false,"running":false,"updated_at_ms":...}}
← {"type":"execution_finished","request_id":"4b...","run_id":"...","action_id":"custom.1aa2...","outcome":{"status":"succeeded"},"duration_ms":70,"finished_at_ms":...}
→ {"id":"4e...","request":{"type":"execute","action_id":"obs.record.toggle"}}
← {"id":"4e...","reply":{"kind":"execute_accepted","action_id":"obs.record.toggle","run_id":"...","disposition":"started"}}
← {"type":"action_state_changed","revision":1,"state":{"action_id":"obs.record.toggle","active":false,"running":true,"updated_at_ms":...}}
← {"type":"action_state_changed","revision":2,"state":{"action_id":"obs.record.toggle","active":true,"running":false,"updated_at_ms":...}}
← {"type":"execution_finished","request_id":"4e...","run_id":"...","action_id":"obs.record.toggle","outcome":{"status":"succeeded"},"duration_ms":12,"finished_at_ms":...}
```

(Elided UUIDs/fields are for readability; actual messages include all required
fields as defined above.)
