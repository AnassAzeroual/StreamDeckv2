# StreamDeck v2 — System Architecture

> A cross-platform virtual Stream Deck: a native Rust PC server (Windows, Linux,
> macOS) and an Android client (Samsung S25 Ultra first, Tauri v2 + Rust core),
> discovering each other with mDNS and exchanging actions over QUIC/UDP.

This document is the architectural source of truth. The wire format is specified
in [protocol.md](./protocol.md), server configuration and action/script schemas
in [configuration.md](./configuration.md), crate/dependency decisions in
[workspace.md](./workspace.md), and implementation sequencing in
[roadmap.md](./roadmap.md). Research evidence and crate-level API pitfalls are
collected under [research/](./research/).

---

## 1. Goals, constraints, and non-goals

### Goals

| # | Requirement | Architectural response |
|---|---|---|
| G1 | Zero-config discovery of multiple PCs | mDNS/DNS-SD (`_streamdeck._udp.local.`) with a stable server ID + configurable name; client keys on the ID, never on IP or instance label |
| G2 | Resilient to DHCP/IP changes | Server binds wildcard UDP and republishes A/AAAA records via `addr_auto`; client verifies/refreshes discovery on failure and reconnects by server ID |
| G3 | Low latency and reliability over LAN | QUIC over UDP (1-RTT handshake, TLS 1.3, loss recovery, ordered streams, keepalive, migration) driven by Tokio |
| G4 | Native keyboard/mouse macros | `enigo` behind a single dedicated input worker thread; typed, config-owned macro DSL |
| G5 | External scripts (Python/Shell/PowerShell) | Server-owned script registry with preflight checks, process-tree-safe timeout/cancellation, bounded stdout/stderr capture and logging |
| G6 | Multi-action chaining | A flat, validated `steps` sequence per action (script / macro / wait) with per-step `delay_ms`, sequential execution, cancellation |
| G7 | Live state feedback | Revisioned server state keyed by action + `ExecutionFinished` events; client renders active/running/success/error states |
| G8 | Android UI with dynamic grid | Tauri v2 + Angular 22/TypeScript; CSS grid driven by validated profile geometry (15/32/40/custom up to 8×8) |
| G9 | Portable JSON profiles | Versioned `ProfileBundle` JSON for local persistence, export, import and sync; strict validation on import |
| G10 | Strong typing and modularity | Workspace crates with one-way dependencies; validated newtypes/enums; protocol types shared by server and client; typed IPC bindings |
| G11 | No paid plugins | 100% open-source Rust crates and open-source frontend libraries |

### Non-goals for v1

- Internet relay / cloud sync. StreamDeck v2 is LAN-only by design; Tailscale or a
  VPN can carry it, but mDNS is not routed across VLANs/subnets. Manual address
  entry is a planned resilience fallback.
- Arbitrary remote shell execution. The client can only invoke *configured*
  actions by ID. Script paths, arguments, macros, and environment live in the PC
  configuration; profiles cannot install or define them.
- Multi-user role management. Pairing is per-client; every paired device has the
  same authority over the configured action catalog. Revocation and roles are
  roadmap items.
- Streaming audio/video or binary asset sync in v1. Profiles are bounded JSON and
  sync per server instance; a server account syncing profiles across unrelated
  PCs is out of scope.
- Background control while Android is force-stopped. Reconnect-on-resume is the
  v1 behavior; a foreground service is a later option.

### Assumptions

- PC and phone share a trusted home/office Wi-Fi or Ethernet LAN; AP isolation is
  disabled. mDNS is link-local; guest networks commonly block it.
- The server runs in the user's interactive desktop session. Keyboard/mouse
  injection and many automation scripts require desktop access. Do **not** run it
  as a Windows service in Session 0.
- The server configuration file and script tree are trusted local inputs. A user
  who can edit them can already run code as that user.
- The Android build targets SDK 37 (Tauri 2.13's template default) and therefore
  implements the Android 17 local-network runtime permission
  (`ACCESS_LOCAL_NETWORK`) for mDNS and QUIC. On Android 15/16 the permission is
  ignored and no prompt appears. Verified on a Galaxy S25 Ultra running Android
  17: the runtime prompt is shown, grant enables mDNS/QUIC, and denial leaves the
  app running with guidance. Pinning `targetSdk = 36` remains a documented
  fallback; see §5.6, [android-setup.md](./android-setup.md), and
  [device-validation.md](./device-validation.md).

---

## 2. Key decisions at a glance

| Area | Decision | Why | ADR |
|---|---|---|---|
| Client framework | **Tauri v2 + Angular 22/TypeScript + Rust core** | Official Android packaging; signals + zoneless change detection for a dynamic grid; networking/mDNS/TLS stay in Rust; Iced has no first-class Android story. UI migrated from React to Angular on 2026-12-19 | [0001](./adr/0001-tauri-v2-client.md), [Angular audit](./angular-migration-audit.md) |
| Transport | **QUIC v1 over UDP** via `quinn` + `rustls` (ring) + `rcgen` | Raw UDP would require reinventing reliability, ordering, congestion, MTU, and TLS. QUIC is UDP, has built-in TLS 1.3, streams, loss recovery, keepalive and migration, and runs on Tokio | [0002](./adr/0002-quic-over-udp.md) |
| Discovery | **`mdns-sd` 0.23**, `_streamdeck._udp.local.` | Pure Rust, no OS daemon dependency, works with Android + MulticastLock; supports address auto-update and active verify | [0002](./adr/0002-quic-over-udp.md) |
| Server identity | Persisted random UUID `ServerId` + configurable `DisplayName` | Renaming a PC does not break pairings; multiple PCs are distinguishable even with equal names; clients key on ID | §4.2 |
| Pairing | Self-signed TLS cert pinned by SHA-256 from mDNS + six-digit PIN + server-token; optional PC-side approval | Prevents unauthenticated LAN control; no CA or paid service; mDNS alone is not trusted | [0004](./adr/0004-pairing-and-security.md) |
| Action & profile ownership | Server executes **all** actions and owns the shared deck state: profiles (layout + bindings), active profile, and (v3) app-authored custom actions/inline scripts; clients keep a cache and portable JSON export/import | Real-time sync between Windows and Android; one-file export/import restores runnable actions. Custom actions are executable content, so paired clients and imported bundles are trusted inputs; execution stays server-side | [0003](./adr/0003-profile-action-split.md), [0006](./adr/0006-realtime-shared-profiles.md), [0007](./adr/0007-in-app-actions-and-inline-scripts.md) |
| Action authoring | Typed `CustomAction` steps (inline script, hotkey, text, open URL, launch, wait, switch profile) compiled into the engine registry at runtime; `CatalogChanged` broadcast | Stream Deck–style per-key actions and in-app script editing without editing TOML/external files, while reusing state/toggle/concurrency/timeout hardening | [0007](./adr/0007-in-app-actions-and-inline-scripts.md) |
| State model | Authoritative server state keyed by `ActionId`, monotonic `StateRevision`, snapshot on connect + deltas; idempotent `RequestId` | Multiple clients converge; reconnect repairs missed events; retries never double-run actions | §5.6, §7 |
| Input | One dedicated OS thread owning `enigo`; whole macro executes atomically | `enigo` is blocking and `!Sync`; serialization prevents chord interleaving and protects Tokio workers | §5.4 |
| Scripts | Server-owned registry; process group/Job Object; bounded capture; timeout/cancel kills tree | Shell/Python/PowerShell scripts frequently spawn children; a naive `kill_on_drop` only kills the direct child | §5.5 |
| Typing | Validated Rust newtypes/enums in `streamdeck-protocol`; typed Tauri IPC via `tauri-specta` v2 RC over a narrow DTO layer; strict TypeScript | Compile-time safety at domain boundaries; one source of truth for IPC; secrets never reach the WebView | [0005](./adr/0005-strong-typing.md) |
| Profiles & bundles | One `ProfileBundle` JSON format for local cache, export/import, bootstrap, and the server's shared deck (profiles + custom actions + inline code); live `ProfilesChanged`/`CatalogChanged` broadcasts | Same layout/actions on every client, one-file portable backup that restores runnable actions, strict validation/size caps, all-or-nothing import | §5.5, §6.5, [protocol.md](./protocol.md), [ADR-0006](./adr/0006-realtime-shared-profiles.md), [ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md) |

### Rejected alternatives (summary)

- **Raw reliable UDP layer**: weeks of protocol work (acks, ordering, fragmentation,
  crypto, congestion) for zero gain over QUIC; rejected.
- **TCP/WebSocket for control + UDP for commands**: two transports, firewall and
  reconnect complexity, no latency benefit on LAN; rejected.
- **Iced for Android**: attractive pure-Rust UI, but Android support is not
  first-class and would make packaging, WebView-free text input, and file dialogs a
  research project; Tauri v2 is the pragmatic choice. `streamdeck-client-core` is
  UI-independent, so an Iced/desktop client can reuse it later.
- **Client-only profiles (original v1 design)**: kept export/import and offline
  editing simple, but meant a key added on the Windows client never appeared on
  Android; each client diverged silently. Superseded in protocol v2 by shared
  server profiles with live broadcast, a local cache, bootstrap-on-empty, and the
  same portable JSON for backup (see [ADR-0006](./adr/0006-realtime-shared-profiles.md)).
  Server action catalog remains authoritative.
- **Sending arbitrary commands/args ad hoc from the client**: rejected; instead
  v3 lets paired clients author **validated, saved** stateful actions/inline
  scripts that the server compiles and executes by `ActionId` (ADR-0007). This
  keeps execution, limits, state and audit on the server while enabling the
  requested in-app script editor; it does mean paired clients/bundles are
  trusted code-authoring inputs.

---

## 3. System context

```mermaid
flowchart LR
    subgraph PC["PC Server (Windows / Linux / macOS)"]
        CFG[server.toml<br/>actions + scripts] --> SRV[streamdeck-server]
        SRV --> DISC[streamdeck-discovery<br/>mDNS advertiser]
        SRV --> QS[QUIC server<br/>streamdeck-transport]
        SRV --> AUTH[Pairing + token auth]
        SRV --> ENG[Action engine<br/>state + concurrency]
        ENG --> INP[Input worker<br/>enigo]
        ENG --> SCR[Script runner<br/>Python/Shell/PowerShell]
        ENG --> STATE[Authoritative state<br/>ActionState + revision]
        SRV --> LOG[Structured logs + script logs]
    end

    subgraph NET["Local network"]
        MDNS{{"mDNS/UDP 5353<br/>_streamdeck._udp.local."}}
        QUIC{{"QUIC/UDP 41920<br/>TLS 1.3 + pinning"}}
    end

    subgraph AND["Android client — Tauri v2"]
        UI[Angular 22 UI<br/>server picker + deck grid + editor]
        TS[Tauri commands/events<br/>typed bindings]
        CORE[streamdeck-client-core<br/>discovery cache + supervisor + profiles]
        CQUIC[QUIC client + event/control streams]
        UI <--> TS <--> CORE
        CORE --> CQUIC
        CORE --> CDISC[mDNS browser + verify]
    end

    DISC --> MDNS
    CDISC --> MDNS
    QS <--> QUIC
    CQUIC <--> QUIC
```

Only two network protocols are involved: mDNS for discovery and QUIC (UDP) for all
application traffic. No TCP listener exists. The phone never exposes an inbound
listener.

### Component responsibility map

| Component | Owns | Never does |
|---|---|---|
| `apps/server` (`streamdeck-server`) | CLI, config load/validation, identity/state files, wiring, QUIC accept loop, RPC dispatch, pairing, logging, graceful shutdown | Keyboard injection, script process management (delegated) |
| `apps/server-app` (`streamdeck-server-app`) | Native egui control center: dashboard pages, tray/background, pairing-approval prompts, per-device PIN UI, self-update UI | Wire/protocol logic, script/input execution (delegated to `streamdeck-server`) |
| `streamdeck-protocol` | Wire messages, profile schema, IDs, discovery TXT schema, validation, framing, error taxonomy | I/O, threads, sockets, platform APIs |
| `streamdeck-discovery` | mDNS advertise/browse/resolve/verify, interface selection, event channel | QUIC, auth, profiles |
| `streamdeck-transport` | TLS identity, pinned QUIC endpoints, framing helpers, connection config | Action semantics, pairing tokens, RPC dispatch |
| `streamdeck-engine` | Action validation/catalog, step execution, concurrency/dedupe, state store, event emission | Network I/O, OS input, spawning scripts |
| `streamdeck-input` | Typed macro DSL + enigo mapping, serialized OS input worker, input health | Deciding which action to run, scripts, networking |
| `streamdeck-script` | Script registry, preflight checks, interpreter resolution, process-tree-safe execution, bounded capture | Action sequencing/state, remote input |
| `streamdeck-update` | Version parsing/comparison, GitHub release metadata, allowlisted asset URLs, PowerShell quoting/runner, macOS curl/DMG update helpers | App UI, action semantics, networking beyond the update check |
| `streamdeck-client-core` | Discovery cache, connection supervisor/pairing, profile store, state projection | WebView/UI, Android Activity integration |
| `apps/client/src-tauri` | Tauri commands/events, IPC DTOs, platform glue (Android MulticastLock, file dialogs), app lifecycle | Business logic, mDNS/QUIC internals |
| `apps/client/src` | Presentation: server list, deck grid, editor, feedback animation, import/export UX | Direct network sockets, filesystem beyond granted capabilities |

Dependencies point inward: `protocol` has no dependencies on other workspace
crates; server and client crates depend on libraries, never the reverse; the Tauri
shell depends on `client-core`; `client-core` never depends on server/input/script
crates. `streamdeck-update` is a leaf shared by the server installer, the server
app and the Tauri shell; `apps/server-app` embeds the `streamdeck-server`
library. See [workspace.md](./workspace.md) for the full graph.

---

## 4. Server architecture

### 4.1 Process lifecycle

1. Parse CLI (`--config`, `--data-dir`, `--check`, `--log-level`).
2. Load and validate `server.toml`; resolve the script root and interpreter
   overrides; validate actions against scripts and macro DSL. Structural errors are
   fatal; runtime preconditions (files, env vars, interpreters) are evaluated per
   run and surfaced as action failures.
3. Resolve data directory; load or create server ID, TLS certificate/key, and
   paired-client records. Generate/rotate the pairing PIN. Initialize logging.
4. Start the input worker thread (sticky health state if enigo is unavailable).
5. Bind the QUIC UDP endpoint on `network.bind:network.port` (wildcard
   `0.0.0.0:41920` by default).
6. Register the mDNS service and print identity, LAN addresses, port, certificate
   fingerprint prefix, pairing PIN and expiry.
7. Run the accept loop, spawning one session task per connection, bounded by
   `max_connections`.
8. On Ctrl-C/SIGTERM: broadcast `ServerShutdown`, cancel the root token (stops
   runs/scripts), close QUIC connections, unregister mDNS, flush logs, and exit.
9. Run maintenance tasks for PIN rotation and dedupe-cache expiry. Log rotation
   is external in v1 (single append-only `server.log`; per-run script logs).

The server is a user-session application (not a system service), because input
injection and automation target the interactive desktop. Autostart via a login
item/tray wrapper is a packaging task, not a separate daemon design.

### 4.2 Identity, naming, and files

| Item | Rule |
|---|---|
| `ServerId` | Random UUID v4 generated once, persisted at `<data>/identity.json`; stable across restarts and IP changes. Drives pairing records, TLS identity, and discovery dedupe. |
| Display name | User-configurable in `[identity] name`; validated `DisplayName` (1–48 chars, no control chars, trimmed). Can be changed without invalidating pairings. |
| mDNS instance | `<name> [<id8>]`, e.g. `Streaming Rig [3f9a1c02]`. The bracketed suffix disambiguates equal names. A trailing ` (N)` is avoided because `mdns-sd` interprets it as its own conflict counter. Truncated to the 63-byte DNS-SD label limit at a UTF-8 boundary. |
| mDNS host | `sd-<uuid-simple>.local.` — deliberately not the OS hostname, which can collide with the OS responder or another server instance. |
| TLS identity | Self-signed ECDSA certificate with SAN `<uuid-simple>.streamdeck.local`; cert/key DER persisted under `<data>/tls/`, SHA-256 fingerprint advertised in TXT. Rotation requires re-pairing. |
| Pairings | `<data>/paired_clients.json`: client ID, display name, token SHA-256 (not plaintext), paired timestamp. Restrictive file permissions where supported. |
| State | Action toggle state is in memory for v1, initialized from config. It resets on server restart; scripts remain the source of truth for real device state. Persisting inferred state is a roadmap consideration. |
| Logs | Structured server log via tracing; per-run script logs under `<data>/logs/scripts/`; bounded tails also in structured events. |

Exact paths and CLI behavior are in [configuration.md](./configuration.md).

### 4.3 Discovery

`streamdeck-discovery` wraps `mdns-sd`:

- Advertise `_streamdeck._udp.local.` with TXT `id`, `name`, `proto=quic`,
  `pv=7`, `fp`, `pair=pin|disabled`, `os`; port is carried by SRV. During the
  v0.4.32 rolling window, also publish a legacy alias for `pv=6` (same server ID,
  certificate and port; distinct DNS-SD instance/host name) so v0.4.30 clients
  that compare `pv` exactly can still discover and update.
- `enable_addr_auto()` so interface address changes are republished automatically;
  host TTL 60 s, PTR/TXT TTL 300 s (shorter staleness, modest traffic).
- `register()` re-announces updated TXT (for example if pairing mode changes).
- Server startup requires a working UDP bind; discovery failure is logged and
  surfaced as degraded health, while direct-IP connections remain possible.
- A stale server IP is removed by TTL or flushed by mDNS conflict/verify logic; the
  client never relies on mDNS as a security primitive.

Client discovery details are in §6.3. Naming and TXT semantics are specified in
[protocol.md](./protocol.md).

### 4.4 Transport and sessions

- QUIC v1 over UDP, ALPN offers `streamdeck/8` + `streamdeck/7` + `streamdeck/6` and negotiates
  the highest common version, TLS 1.3 only, port 41920.
- Server certificate is self-signed and pinned; client custom verifier checks the
  SHA-256 of the presented DER certificate. No platform trust store, CA, or
  `rustls-platform-verifier` is involved (important for Android).
- Keepalive 5 s, idle timeout 15 s, bounded stream counts. An established session
  runs:
  - **Control stream** (client-initiated bidirectional): framed request/response
    JSON, correlated by `RequestId`.
  - **Event stream** (server-initiated unidirectional): snapshot then state/feedback
    events, ordered by QUIC.
- Connections begin unauthenticated. Only `Hello`, `Pair`, and protocol error
  handling are accepted until authentication succeeds; unauthenticated
  connections are bounded by an initial 10 s Hello timeout, then an interactive
  pairing window (default 210 s) so the user can enter the PIN and approve the
  prompt, plus pair-attempt rate limits.
- One active authenticated session per `ClientId`: a new token-authenticated
  session supersedes the old one (prevents two phones with cloned state fighting
  over one session). Multiple distinct clients may connect concurrently.
- All per-connection loops are cancellation-aware and drop cleanly on QUIC close.

### 4.5 Authentication and pairing

The full message flow is in [protocol.md](./protocol.md). Behavior:

1. Client connects with TLS pinned to the fingerprint advertised in mDNS. It sends
   `Hello { protocol_version, client, token? }`.
2. If a valid stored token exists, the server accepts and opens the session.
3. Otherwise, if pairing is enabled, the server replies `AuthRequired`. The user
   enters the current six-digit PIN shown on the PC:
   - The client sends `Pair { client, pin }`.
   - The server validates PIN format/TTL/attempts, then (by default) prompts the
     operator in the server console with the client name/platform/version and asks
     for approval. `pairing_approval = "auto"` skips the prompt for unattended
     setups; `pairing = "disabled"` disables pairing entirely on a trusted LAN
     (explicit opt-in; no PIN and no token).
   - By default the PIN is random and rotates. An operator-chosen fixed PIN
     (`[security].pairing_pin` or `--pairing-pin`) is reused across pairings and
     never rotates; its wrong-attempt lockout uses `pairing_pin_ttl_secs`.
   - On approval the server generates a 256-bit random token, returns it once in
     `PairAccepted`, and stores only its SHA-256 keyed by `ClientId`.
4. The client stores the token (or, for open-access servers, only the pinned
   fingerprint) in app-private storage and sends `Hello` with the token when
   present; the server opens the event stream and sends the initial snapshot.
5. Removing a pairing: the client clears its fingerprint/token locally; the
   server can revoke tokens offline via `--list-paired` / `--unpair <uuid|all>`
   with a restart (the running store is in memory). A removed token gets
   `AuthRequired` on the next `Hello`, and the client prompts for the PIN again.
   Re-pairing the same client ID replaces the old token hash.

Rate limits: five PIN attempts per code (one per-connection cap plus a fixed-PIN
lockout for `pairing_pin_ttl_secs`), 120 s random-PIN TTL, one pending approval at
a time, atomic PIN rotation after success/exhaustion for random PINs, bounded
pairing requests per IP. Pairing codes and tokens never appear in mDNS TXT, logs,
or error messages. Removal/re-pair behavior and fixed/open-access modes were
validated on the S25 Ultra (see [device-validation.md](./device-validation.md)).

Threat model and residual risks are in §8.

### 4.6 Action engine

The engine is the single writer of action state and execution. It is independent of
QUIC and is testable with fake input/script executors.

**Model.**

- The action catalog is built at startup from `[[actions]]`. Each action has a
  validated ID, presentation metadata (name, description, icon, color, feedback
  mode), an optional initial toggle state, a concurrency policy, and a non-empty
  ordered list of steps.
- Step kinds: `script`, `macro`, `wait`, and (v3) `open_url`, `launch`,
  `switch_profile` for system/app-authored actions. Every non-wait step may carry `delay_ms` after
  completion. Multi-action chaining is just a sequence; there is no nested
  action-reference recursion in v1 (keeps validation and cancellation bounded and
  prevents lock/cycle bugs).
- A script step references a `ScriptId` from the server's script registry. A macro
  step carries a validated list of typed `MacroOp`s.
- Actions whose script preflight or input capability is currently unavailable stay
  in the catalog but fail fast with an actionable, bounded message. Config
  validation rejects unknown script references, duplicate IDs, empty step lists,
  invalid macro ops, delays past limits, and toggle+parallel combinations.

**Concurrency policy (per action).**

| Policy | Behavior | Typical use |
|---|---|---|
| `drop` (default) | If a run is active, reject a *new* request with `ActionBusy`; the running run is unaffected | Toggles and macros where double-fire is harmful |
| `queue` | Accept one waiting request behind the active run; further requests get `QueueFull` | Sequential scene changes |
| `cancel_previous` | Cancel the active run (it emits `ExecutionFinished::Cancelled`), wait for cleanup, then start the new one | "Latest wins" controls |
| `parallel` | Allow concurrent runs; `running` stays true until the last completes. Disallowed with toggle feedback | Momentary macros that are safe concurrently |

Deduplication happens **before** the concurrency check: a retry of the same
`(client_id, request_id)` returns the cached admission/outcome and never counts as
a newer request. The dedupe cache is bounded and TTL-based (default 5 min); it is
in-memory, so crash recovery relies on script-side idempotency via the
`STREAMDECK_REQUEST_ID` environment variable.

**Execution.**

- `Execute` admission returns immediately (`Started`, `Queued`, or `Duplicate`).
- Steps run sequentially. Cancellation races delays with `CancellationToken`;
  scripts get a child token; macro execution checks the token between operations.
- On failure, remaining steps are skipped (fail-fast) and the run ends `Failed` with
  a bounded summary. Ctrl-C/server shutdown cancels all runs.
- Toggle feedback flips `active` exactly once after a fully successful run; failed
  or cancelled runs never toggle. Momentary actions keep `active = false`.
- State transitions: mark `running` on start, clear on finish (or when the last
  parallel run ends), bump `StateRevision`, update `updated_at_ms`, and emit
  `ActionStateChanged`. Completion emits `ExecutionFinished` carrying
  `request_id`, `run_id`, `action_id`, outcome, duration. Snapshot-before-delta
  ordering is guaranteed because all events flow through one ordered channel per
  session.

Actions never receive raw client arguments. The only client inputs are `ActionId`
and the request ID; everything else is server config.

### 4.7 Input execution

- `streamdeck-input` defines a platform-independent, serde-validated macro DSL
  (`key_tap`, `key_down`, `key_up`, `text`, mouse move/click/down/up, scroll) with
  per-operation `delay_ms`. Key chords (`ctrl+shift+s`) and key tokens are parsed
  into typed enums and mapped to `enigo::Key`.
- One long-lived OS thread owns `Enigo`; all macros are executed as atomic batches
  through a bounded queue. This prevents interleaved chords (e.g. Ctrl from action A
  pairing with V from action B) and keeps blocking X11/macOS calls off Tokio
  workers.
- Cancellation checks occur between operations and during delays; keys/buttons
  pressed by the current macro are released on cancellation or error where the
  platform allows.
- Health is tracked: startup permission failures (notably macOS Accessibility) are
  sticky and reported in logs/health; the engine fails macro steps fast rather than
  hanging.
- Platform caveats (documented for operators): macOS Accessibility is required;
  Windows UIPI prevents injection into elevated windows unless the server runs
  elevated; Linux uses X11/XWayland via x11rb by default (Wayland-native injection
  needs a separate build with an experimental backend and must not be combined with
  x11rb); multi-monitor absolute coordinates are limited by enigo; scripts and
  macros never run on the input worker thread.

### 4.8 Script execution

- Definitions are server-owned (`[[scripts]]`), validated and indexed at startup.
  Each has a runner (`python`, `sh`, `bash`, `pwsh`, `powershell`), a path relative
  to `script_root`, fixed args, timeout, optional env overrides, and preflight
  checks. The client never sees or supplies these.
- Path containment is enforced lexically at load and by canonicalization plus
  `is_file()` immediately before spawn. Absolute paths, traversal components, and
  paths resolving outside the canonical root are rejected. The script root should
  be writable only by trusted users (TOCTOU caveat documented).
- Interpreters resolve from explicit config overrides or OS defaults:
  - Python: Windows `py -3` → `python` → `python3`; Unix `python3` → `python`;
    invoked with `-u`.
  - Shell: `sh` / `bash` (on Windows only if provided by Git Bash/WSL).
  - PowerShell: `pwsh` (any OS) or Windows PowerShell 5.1
    (`powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass`).
  `-File` is last; arguments are passed as argv, never via a shell string.
- Preflight runs immediately before launch: implicit containment/file/interpreter/
  extension checks plus user checks (`file_exists`, `env_set`, `command_available`,
  `platform`, `hostname`) in order. Failure produces a bounded, user-visible reason
  and launches nothing.
- Process trees are managed with `process-wrap`: Windows Job Object +
  `CREATE_NO_WINDOW`; Unix process group; both with kill-on-drop. Timeout/cancel
  calls tree-kill and waits with a bounded grace period. Scripts should be
  foreground; intentionally long-lived daemons belong outside this runner.
- stdin is null; stdout/stderr are drained concurrently and captured up to
  `max_output_bytes` per stream (truncation flagged), so chatty scripts cannot
  deadlock on full pipes or exhaust memory. Captures are written to per-run logs
  and bounded tails are logged with tracing; full stdout/stderr never travels over
  the control channel.
- Run context environment: `STREAMDECK_RUN_ID`, `STREAMDECK_ACTION_ID`,
  `STREAMDECK_REQUEST_ID`, plus configured env overrides. A global script
  concurrency semaphore bounds interpreter-heavy actions.

See [research/input-and-scripts.md](./research/input-and-scripts.md) for verified
API details and probe results.

### 4.9 State and synchronization

- State is authoritative on the server, keyed by `ActionId`, and independent of
  which profile or client is active. A button bound to the same action on two
  phones reflects the same `active`/`running` state.
- `StateRevision` increments on every state mutation. Each authenticated session
  receives exactly one `Snapshot` first, then `ActionStateChanged` deltas and
  `ExecutionFinished` feedback in order.
- Reconnect always begins with a fresh snapshot; clients discard pre-reconnect
  optimistic pending requests. The client applies state deltas only when their
  revision is greater than its snapshot/last revision.
- Success/error flashes are driven by `ExecutionFinished`; they are transient UI
  effects and are not replayed from a snapshot. `running` and `active` are durable
  state and are restored on reconnect.
- Server shutdown sends `ServerShutdown`; QUIC close codes and mDNS removal provide
  secondary signals.

### 4.10 Observability and diagnostics

- Structured logs via `tracing` with spans for connection/session/run/script;
  filter via `[logging] level` or `RUST_LOG`.
- Per-run log file with metadata (action, request, run, script, exit status,
  duration, stdout/stderr tails) for support and auditing. Secrets from env are
  never logged; script args are logged at debug level only.
- Health/status summary at startup and via logs: bound address, mDNS status,
  input worker availability, script interpreter resolution, certificate
  fingerprint, pairing mode/PIN. A future `--status`/local admin endpoint can
  expose the same data.
- Client diagnostics: connection state, server name/ID/fingerprint prefix, last
  error, discovery count, and RTT via `Ping` (roadmap UI).

---

## 5. Android client architecture

### 5.1 Why Tauri v2

Tauri v2 ships first-class Android build tooling, permissions/capabilities, file
dialogs and WebView packaging; UI iteration for a responsive grid, themes, and
profile editing is fast in Angular/CSS. All security-sensitive and real-time
logic (mDNS, QUIC, certificate pinning, token storage, profile validation, state
machine) remains Rust in `streamdeck-client-core`. The UI is a typed view over that
core, not the source of truth. This also leaves a clean path to a future desktop
Iced client or CLI that reuses the core.

### 5.2 Layers

1. **Angular 22 UI (`apps/client/src`)**
   - Server picker, pairing, deck + folder pages, settings, profiles,
     import/export, profile/key editor, ActionBuilder, app picker and hotkey
     recorder — routed full-page views (standalone components, signals, lazy
     router, typed reactive forms).
   - Presents optimistic "pressed/running" feedback; clears it on
     `ExecutionFinished` or snapshot/reconnect.
   - Pure presentation: no sockets, no direct file paths except through granted
     Tauri capabilities.
2. **Tauri shell (`apps/client/src-tauri`)**
   - Commands and events typed with `tauri-specta`; narrow DTOs at the IPC boundary
     (IDs/strings/JSON values, not protocol secrets). `ClientToken` never crosses
     into JavaScript.
   - Platform glue: Android `MainActivity` MulticastLock, app lifecycle
     pause/resume hooks, file open/save dialogs, app data directory, foreground
     handling.
   - Thin: validates input and forwards to `client-core`.
3. **Client core (`crates/streamdeck-client-core`)**
   - `DiscoveryManager`: consumes `streamdeck-discovery` events, merges by
     `ServerId`, tracks addresses/`last_seen`/online state, triggers verify.
   - `ConnectionSupervisor`: connects to a selected server, pins fingerprint,
     performs Hello/Pair, opens control/event streams, runs RPCs with timeouts,
     emits domain events, auto-reconnects with backoff when the selected server is
     discovered again or its address changes, and switches servers on demand.
   - `ProfileStore`: local cache of the shared set (`ProfileBundle`), presets,
     active-profile-per-server preferences, import/export serialization. The
     supervisor applies server state to it; mutations go through server RPCs and
     the server's `profiles_changed` broadcast.
   - `StateProjection`: reduces snapshots/deltas/feedback into UI-ready deck state
     (per-key active/running/flash/offline/missing-action).
   - `PairingStore`: client identity/name, pinned fingerprints and tokens in
     app-private files.

### 5.3 Discovery, Android multicast, and connection supervision

- Client starts a `Browser` at app foreground; resolves servers via TXT and
  verifies protocol compatibility and fingerprint consistency.
- **Android multicast:** the Wi-Fi stack filters multicast unless a
  `WifiManager.MulticastLock` is held. The `MainActivity` (extending
  `TauriActivity` in `gen/android`) acquires a non-reference-counted lock named
  `streamdeck-mdns` in `onResume` and releases it in `onPause`; failures are caught
  and degrade gracefully. Permissions:
  `INTERNET`, `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE`,
  `CHANGE_WIFI_MULTICAST_STATE`, and `ACCESS_LOCAL_NETWORK`.
- **Android 17 local-network permission:** with `targetSdk = 37`, local network
  traffic (mDNS **and** QUIC/UDP, including unicast) is blocked until
  `ACCESS_LOCAL_NETWORK` is granted. The app requests it at launch on API 37+ only
  (`Build.VERSION.SDK_INT >= 37`); Android 15/16 ignore it and work via
  `INTERNET`. Tauri `android dev` auto-grants it in debug; release builds need
  the manifest declaration plus a runtime request. Denial blocks discovery and
  connection, so the UI must explain it and offer a retry; a manual-IP fallback
  cannot bypass the permission. This is why target 36 is only a fallback option.
  **Verified on the S25 Ultra / Android 17** (`SM-S938B`, API 37): the prompt,
  grant, denial Toast/guidance, and re-grant recovery all behaved as designed.
- **Interface policy:** on Android, restrict mdns-sd to Wi-Fi/Ethernet station
  interfaces (exclude cellular, VPN, p2p) via an `IfPredicate`; on desktop, use
  defaults. Wi-Fi interface names vary (`wlan0`, `swlan0`); match broadly.
- **Discovery cache semantics:** a server is keyed by `ServerId`; duplicate IDs with
  different fingerprints are a security event (block auto-connect, surface a
  warning). Same ID with changed addresses updates the candidate list without
  dropping pairing. `ServiceRemoved` marks offline; a grace period prevents UI
  flicker.
- **Connect sequence:** choose cached address first, then all resolved addresses;
  timeout per attempt; on failure call `verify()` to flush stale cache and retry
  with backoff. If the selected server was paired, token auth is automatic.
- **IP change:** server republishes addresses; client re-resolves and reconnects.
  A client Wi-Fi change triggers `Endpoint::rebind`/reconnect on Android resume.
  The client shows "Reconnecting…" rather than dropping user context.
- **Server switching:** tapping another server cancels/awaits teardown of the
  current supervisor, clears transient deck state, starts a new session, and maps
  the server to its last active profile. Pairings are per server.
- **Manual fallback (roadmap):** add by `IP:port` + fingerprint confirmation for
  networks that block mDNS; saved servers reconnect directly before discovery
  resolves.

### 5.4 Deck UI and dynamic grid

- The grid is driven by the active profile's validated `GridLayout`
  (`columns` × `rows`), with presets 3×5 (15), 4×8 (32), 5×8 (40) and custom up to
  8×8 (64). Keys are sorted by `slot`; missing slots are empty.
- CSS grid fills the safe-area-aware viewport: `grid-template-columns:
  repeat(var(--cols), minmax(0, 1fr))`, equal rows, container-relative font/icon
  sizing, and `100dvh`; no scrolling for supported presets on a Galaxy S25 Ultra.
  Portrait is primary; landscape reflow is a layout option, not a separate schema.
- Key visual state precedence:
  1. **Offline/missing action** — dimmed, disabled, badge ("Offline", "Not on this PC").
  2. **Running/queued** — animated ring/pulse; optimistic immediately on tap, cleared
     by `ExecutionFinished` or snapshot.
  3. **Active** — illuminated accent/glow for toggle actions.
  4. **Success flash** — brief green glow/border after `Succeeded`; **error flash** —
     red shake/glow with a short message toast; auto-reset after ~1 s.
  5. **Idle** — base tile with label/icon/color.
- Labels/icons fall back to the action catalog; profile overrides win. Actions
  unknown to the connected server render as unavailable; they are never silently
  rebound. Placeholder tiles (label without action) are non-executable.
- Tap handling: send `Execute` with a fresh `RequestId`; rapid double taps are
  constrained by server concurrency policy and client-side in-flight guard. Haptic
  feedback, long-press edit, and accessibility labels are planned.
- Touch targets meet >= 48 dp on the presets; disabled/unavailable tiles remain
  visually distinguishable (not color-only; icon/text included).

### 5.5 Shared deck state (profiles + custom actions), persistence, and import/export

**Server-authoritative shared state (protocol v2 profiles + v3 custom actions).**
Each server instance owns one revisioned state in `<data>/shared_profiles.json`:
`{revision, active_profile_id, profiles, custom_actions}`. The same
`ProfileBundle` JSON format is used for the local cache (`profiles.json` in
client data), export files, and bootstrap, so backup/restore remains lossless.

- Profile fields: ID, name, layout, sparse key bindings (slot, optional action ID,
  label/icon/color overrides), appearance (theme + accent).
- **Custom actions (v3):** app-authored actions with typed steps (`script` inline
  source, hotkey, text, open URL, launch, wait, switch profile); multi-action is
  multiple steps. Per-step `delay_ms`/UI **Start delay** delays run before the
  step (config actions keep after-step delays). Stored in the shared state with
  profiles and exported in the same JSON. The server validates, compiles them into the action registry
  (combined with config actions), materializes inline source under
  `<data>/custom_scripts/`, and swaps the managed script runner + engine registry
  at runtime. The engine emits `CatalogChanged { catalog, state }`; all clients
  refresh bind pickers and action state without reconnecting. See
  [ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md).
- **Trust:** profiles alone remain layout/labels/IDs, but custom actions are
  executable code. Any paired client can author them, and imported bundles can
  install them; pair only trusted devices, import only trusted bundles. Tokens
  and PC config never enter the state or exports; all execution remains on the
  server with existing timeouts/tree-kill/output caps/process limits.
- **Connect/sync:** `HelloAccepted.profiles` carries the initial state. On an
  uninitialized server (`revision == 0`) the first client sends
  `profiles_bootstrap` with its local set/active selection; concurrent first
  clients converge because the server accepts exactly one seed and returns the
  current state to the rest. On an initialized server the client replaces its
  local cache and server-specific active profile preference.
- **Live editing:** every accepted `profile_save`, `profile_delete`,
  `profile_activate`, or `profiles_import` increments the revision, persists
  atomically, broadcast `profiles_changed` to all authenticated sessions, and
  returns the authoritative state to the caller. The server validates the complete
  resulting set before writing; clients replace their cache and emit
  `ProfilesChanged`/`ActiveProfileChanged`, so the deck and profile manager update
  without reconnect. Uploads and state/feedback are unaffected.
- **Active profile is shared per server:** whichever client switches active profile
  moves all clients connected to that server; switching to a different server
  loads that server's shared active/profile set.
- **Validation:** parse with unknown-field rejection, size cap 2 MiB, schema
  version 1, profile count (≤100), custom action count (≤64), unique IDs, grid
  bounds, unique/in-range slots, non-empty bindings, step limits, active profile
  must exist, switch-profile targets must exist, and action IDs must not collide
  with config actions. A compiler-backed pre-commit validator rejects invalid
  custom actions before persistence. Merge upserts profiles/custom actions by ID;
  replace swaps both sets after UI confirmation. All-or-nothing.
- **Import/export UI:** while connected, import is applied atomically by the
  server, custom actions compiled, and broadcasts sent; export reads the local
  cache (equal to server state) and works offline. The exported file contains
  profiles + custom actions + inline script source. `streamdeck-server
  --import-profiles <bundle.json>` migrates/restores offline (server stopped,
  then restart; custom actions compile at startup). The UI warns that bundles can
  contain executable code and never auto-runs scripts on import.
- **Presets/editor:** 15/32/40/custom creation in the editor. The key inspector
  lists saved custom actions, config actions, and Create options (inline script,
  multi-action, hotkey, text, open website, open application/file, wait, close
  window, multimedia, switch profile), plus name/feedback/concurrency/steps/code
  editing and label/icon/color overrides. `Save profile` saves dirty custom
  actions first, then the profile. Config actions still load at startup (restart
  required to change `[actions]`/`[[scripts]]`); custom actions and keys sync
  live.
- **Offline behavior:** profile mutations from the UI are refused with
  `not connected` (the local store is a cache), preventing silent divergence.
  Profiles are portable between PCs exposing the same action IDs; a per-server set
  does not automatically sync between two different PC servers.
- **Upgrade migration:** servers with no `shared_profiles.json` start at revision
  0 and adopt the first connecting client's local set, preserving existing edits
  (validated on device with the Windows-added key migrated to Android).

### 5.6 Android platform constraints

- Tauri Android prerequisites: Android Studio (SDK platform 37, platform-tools
  37, build-tools 36, command-line tools), NDK 28.2+ (r28c or Tauri CLI's 29),
  JDK 17+ (JBR), `ANDROID_HOME`/`NDK_HOME`/`JAVA_HOME`, and Rust Android targets
  (`aarch64-linux-android` for the S25 Ultra; `tauri android init` installs the
  four targets). Use Node 22.12+ / 24 LTS or 26 LTS and npm. Tauri 2.13.1's
  Android template uses compileSdk/targetSdk 37, AGP 9.5.2, Gradle 9.9.2 and
  Kotlin 2.2.10; minSdk is 24.
- `ring` (rustls, quinn, rcgen) cross-compiles with the NDK clang toolchain; no
  `aws-lc-rs`/CMake, no `rustls-platform-verifier`/JNI dependency. Tauri 2.13
  requires Rust 1.92; the workspace sets MSRV 1.95 (specta/tauri-specta) and pins
  Rust 1.98.1 for development.
- Build: `npm run tauri android init` once (generates and commits `gen/android`),
  apply the committed Android overlay (manifest permissions +
  `ACCESS_LOCAL_NETWORK` runtime request + MulticastLock `MainActivity`), then
  `npm run tauri android dev` on a USB-debugged S25 Ultra (or `android build` for
  an APK/AAB). `tauri android init` only writes missing files in 2.13.1, but
  deleting `gen/android` or changing the identifier loses edits; the overlay
  files and setup doc are the source of truth. Choose the identifier
  (`com.streamdeck.client`) before `init` because it determines the Android
  package path.
- **Target SDK decision:** v1 keeps Tauri's targetSdk 37 and implements
  `ACCESS_LOCAL_NETWORK` (runtime, API 37+). This matches Tauri defaults and Play's
  direction. The alternative is to pin `targetSdk = 36` in
  `gen/android/app/build.gradle.kts` and omit the permission; that is Play-compliant
  today but needs migration later. Either way, never ship targetSdk 37 without the
  permission.
- Backgrounding: the WebView and discovery pause; on resume the client
  re-acquires the multicast lock and reconnects. A foreground service is a later
  option if background control is required. A 16 KB page-size-aligned native
  library is required for newer Android devices; build with NDK 28+ and verify
  `.so` alignment for the S25 Ultra.
- No cleartext HTTP is involved in app transport (QUIC/TLS); Android network
  security config is not needed for raw sockets. CSP is set for the WebView; only
  local assets and Tauri IPC are allowed.

---

## 6. Data flows

### 6.1 First-time discovery and pairing

```mermaid
sequenceDiagram
    autonumber
    participant UI as Phone UI
    participant CC as client-core
    participant MDNS as mDNS
    participant SRV as PC server
    participant OP as PC operator

    SRV->>MDNS: register "Streaming Rig [3f9a1c02]" + TXT(id, name, pv, fp, pair, os)
    CC->>MDNS: browse _streamdeck._udp.local.
    MDNS-->>CC: ServiceResolved (addresses, port, TXT)
    CC->>UI: server card (name, host, pv)
    UI->>CC: tap server → connect
    CC->>SRV: QUIC TLS, pin SHA-256 = TXT.fp, ALPN streamdeck/7 (+ /6)
    CC->>SRV: Hello(protocol_version=6, client, token=null)
    SRV-->>CC: AuthRequired(pairing=pin)
    UI->>CC: enter 6-digit PIN
    CC->>SRV: Pair(client, pin)
    SRV->>OP: "Allow Galaxy S25 Ultra? [y/N]" (console approval)
    OP-->>SRV: y
    SRV-->>CC: PairAccepted(client_id, token)
    CC->>CC: persist token + pinned fingerprint
    CC->>SRV: Hello(protocol_version=6, client, token)
    SRV-->>CC: HelloAccepted(session, server, catalog, profiles/custom actions)
    SRV-->>CC: event stream: Snapshot(revision, states)
    alt profiles.revision == 0 (uninitialized server)
        CC->>SRV: ProfilesBootstrap(local profiles, custom actions, active)
        SRV-->>CC: ProfilesAccepted(state, added)
    end
    CC->>CC: replace local cache + active preference
    CC->>UI: connected + synced deck
    Note over CC,SRV: later edits: Profile*/Import, CustomActionSave/Delete
    SRV-->>CC: CatalogChanged(catalog, state) when actions compile
    SRV-->>CC: ProfilesChanged(state) broadcast to every client
```

### 6.2 Button press, execution, and feedback

```mermaid
sequenceDiagram
    autonumber
    participant UI as Phone UI
    participant CC as client-core
    participant SRV as Server session
    participant ENG as Action engine
    participant RUN as Script / Input

    UI->>CC: tap key(profile, slot, action_id)
    CC->>UI: optimistic running
    CC->>SRV: Execute(id=RequestId, action_id)
    SRV->>ENG: admit(client_id, request_id, action_id)
    ENG-->>SRV: Started(run_id) | Queued | Duplicate | Error
    SRV-->>CC: ExecuteAccepted(action_id, run_id, disposition)
    ENG->>ENG: state.running=true; revision+1
    ENG-->>SRV: ActionStateChanged
    SRV-->>CC: ActionStateChanged
    loop steps in order
        ENG->>RUN: macro batch / script run (with delay)
        RUN-->>ENG: ok or failed(reason)
    end
    ENG->>ENG: running=false; toggle active if success; revision+1
    ENG-->>SRV: ActionStateChanged + ExecutionFinished(outcome)
    SRV-->>CC: events (ordered)
    CC->>UI: active state + success/error flash; clear pending
```

### 6.3 Multi-PC switch

1. Phone is connected to `Streaming Rig`; discovery also lists `Editing Station`.
2. User opens the server sheet and taps `Editing Station`.
3. Supervisor cancels/awaits teardown of the current session, clears transient
   deck/pending feedback, resets the catalog, and connects to `Editing Station`
   (token auth if previously paired; pairing otherwise).
4. The new server's catalog and snapshot replace the old ones; the profile mapped
   to that server becomes active; bindings whose action IDs are missing show as
   unavailable.
5. Discovery keeps all servers cached so switching back is one tap with no
   rediscovery wait when the address is still current.

### 6.4 Reconnect after an IP change or network switch

```mermaid
sequenceDiagram
    autonumber
    participant CC as client-core
    participant MDNS as mDNS
    participant SRV as Server (new IP)
    participant UI as UI

    CC->>SRV: existing QUIC path (old IP) fails / idle timeout
    CC->>UI: Reconnecting…
    CC->>MDNS: verify(fullname) / fresh browse
    SRV->>MDNS: addr_auto sees new IP → announce A/AAAA
    MDNS-->>CC: ServiceResolved(new addresses, same id/fp)
    CC->>CC: merge addresses; validate fingerprint unchanged
    CC->>SRV: reconnect on new address (token auth)
    SRV-->>CC: Welcome + Snapshot
    CC->>UI: deck restored; pending requests cleared; active/running re-synced
```

If the server is truly offline, the client keeps the server card with an offline
badge, retries with exponential backoff + jitter (250 ms → 5 s) while the server
remains discovered, and stops hammering on explicit removal.

### 6.5 Profile export and import

1. **Export:** UI → Tauri command `export_profiles` → local cache validates and
   serializes `ProfileBundle` JSON → UI writes via file dialog/fs capability.
   Export works offline; while connected the cache equals the shared server set.
2. **Import:** UI picks file → reads text (size cap) → Tauri command
   `import_profiles(json, mode)` → client parses/validates → server
   `profiles_import` applies merge/replace atomically, increments revision,
   persists, broadcasts `profiles_changed`, and returns `profiles_accepted` with
   `added`/`replaced`. A malformed or newer-schema file changes nothing and
   returns a typed error; a disconnected client is refused. Offline migration uses
   `streamdeck-server --import-profiles <bundle.json>` with the server stopped.
3. **Bootstrap:** a client connecting to an empty shared store publishes its local
   profiles and active selection; the server persists and broadcasts them, and
   every other client adopts them.

---

## 7. Reliability, latency, and failure behavior

### Latency budget (LAN, established session)

| Leg | Expected | Notes |
|---|---|---|
| Touch → UI optimistic state | < 16 ms | Local Angular signal update |
| Execute frame → server admission | ~1 LAN RTT + < 1 ms frame handling | QUIC stream, no app-level ack |
| Macro step | OS call + per-op `delay_ms` + queue wait | enigo; Windows SendInput fast; X11 default 12 ms per raw event |
| Script step | Interpreter startup + script runtime | PowerShell startup ~100–200 ms; Python lower; unavoidable |
| State delta/feedback → UI | ~1 LAN RTT | Event stream, ordered |
| First mDNS discovery | ~1–2 s | mdns-sd probe (~750 ms) + announcements + resolve |
| Reconnect with cached address | ~1 RTT + auth + snapshot | Keepalive 5 s, idle 15 s detect dead paths |
| Profile import/export | Local file + parse; import RPC to server | Bounded 2 MiB; one LAN RTT; broadcast to all clients |
| Shared deck broadcast | Server → all sessions after mutation | One event frame (≤4 MiB, typically a few KiB); UI updates without reconnect |
| Custom action compile + catalog swap | Validate/compile + materialize inline script files + engine registry swap | Milliseconds for typical decks; inline script start then follows normal interpreter cost |
| Inline script execution | Same runner as config scripts | Python/PowerShell startup cost; timeout/output caps apply |

### Failure modes and responses

| Failure | Server behavior | Client behavior |
|---|---|---|
| Action already running (`drop`) | `ActionBusy`; running unaffected | Brief "busy" feedback; optimistic state rolled back |
| Script fails / times out / preflight fails | `ExecutionFinished::Failed` with bounded message; no toggle; logs contain detail | Error flash + toast; server logs for detail |
| Input permission unavailable | Macro step fails fast with bounded message; health visible in logs | Error flash; actionable toast if surfaced |
| QUIC loss | QUIC retransmits; keepalive/idle detects dead path | Reconnect/re-resolve; snapshot resync |
| Server crash/restart | Pairing + cert persist; action state resets; scripts may have been interrupted | Offline → reconnect when advertised; pending cleared |
| IP change | Wildcard bind + `addr_auto` announce | `verify()` + reconnect |
| mDNS blocked/AP isolation | Server logs degraded discovery | Manual connect fallback + saved server direct reconnect |
| Pairing PIN expired/attempts exceeded | Random PIN rotated; fixed PIN locks for `pairing_pin_ttl_secs`; rate-limited | Prompt for current PIN; error clearly stated |
| Pairing removed / token revoked | Client clears token/fingerprint; server `--unpair` (restart) rejects old token | Client prompts for PIN on reconnect (or reconnects without PIN in open-access mode) |
| Android background/foreground | Session may idle out | Re-acquire multicast lock, reconnect on resume |
| Malformed/oversized frame | Bounded frame read rejects; close connection | Protocol error surfaced in diagnostics |
| Slow/stuck script | Timeout kills process tree; 5 s grace | Error feedback; server remains responsive |
| Flood of execute requests | Per-action concurrency + queue bounds + rate limits; bounded tasks | Errors `ActionBusy`/`RateLimited`; no unbounded queues |

### Reliability mechanisms

- QUIC loss recovery/ordered streams; no application-level retransmission.
- Idempotency key per request; engine dedupe cache; at-most-once by default.
- State snapshots + revision; reconnect repairs divergence; stale UI cleared.
- Bounded frames, catalog size, action count, steps, delays, text, output capture,
  connections, queues, and script concurrency.
- Cancellation hierarchy (server → session → run → child script) and process-tree
  kill.
- No `unwrap`/`expect` in production paths; `unsafe_code = "forbid"`; typed errors
  mapped at boundaries; configuration validated before use.
- Graceful shutdown and mDNS goodbye; startup identity/TLS atomic persistence.

---

## 8. Security and threat model

### Assets and trust boundaries

- **PC control** (keyboard/mouse injection, scripts): highest value. Only
  authenticated, paired clients can invoke configured actions.
- **Server config/scripts**: trusted local files. Anyone who can edit them has
  code execution anyway; the protocol never accepts them from the network.
- **Pairing tokens / PINs**: secrets. Tokens stored hashed on the server and in
  app-private storage on the phone; never in mDNS, logs, or JS.
- **Profiles**: low sensitivity, untrusted input on import; strictly validated,
  never executable.
- **mDNS**: unauthenticated and spoofable. Used only as an address/identity hint;
  TLS pinning, pairing, and tokens enforce access.

### Controls

| Threat | Control |
|---|---|
| Rogue client on LAN tries to trigger macros | Pairing required by default; token auth; unauthenticated requests limited to Hello/Pair; rate limits; optional PC-side approval |
| Passive sniffing | TLS 1.3 via QUIC; tokens/PINs never sent in clear; script output stays on server |
| Fake server / mDNS spoofing | Certificate fingerprint in TXT + pinned on first pair and remembered; changed fingerprint for a known server ID is blocked and surfaced; PC approval on pairing; QR/PAKE planned to eliminate first-pair relay risk |
| Malicious/imported bundle or custom action | Size/step/code caps, unknown-field rejection, schema+step validation, action-ID/script-ID collision checks, switch-target checks, all-or-nothing import, UI trust warning. Bundles can contain executable code by design (v3) — only import trusted files |
| Paired client authoring code | Same pairing/token gate as control; custom actions run only on the server with timeouts/tree-kill/output caps; paired devices are trusted. Roles/per-action approval are planned hardening |
| Malicious config script | Server-owned trusted config; root containment, no remote paths/args, preflight, tree kill, timeouts, bounded output |
| Path traversal into arbitrary scripts | Server-owned script registry; root containment + canonicalization; no remote path/args |
| Script escape / lingering children | Process group/Job Object, tree kill, bounded wait, timeouts, output caps |
| Resource exhaustion | Connection/session limits, frame caps, queue bounds, dedupe cache bounds, script semaphore, timeouts, PIN rate limits |
| Elevated execution | Server runs as the logged-in user; do not run elevated unless required (UIPI tradeoff documented); script files should be user-only writable |
| Secret leakage via logs | Redacted `Debug` for tokens/PINs, no config secrets in logs, sanitized wire errors |
| Android WebView injection | Strict CSP, no remote content, only local assets + Tauri IPC, capabilities least-privilege |
| Windows firewall exposure | UDP 41920 and 5353 allowed on Private profile only; installer/README guidance |

### Residual risks (honest)

1. **First-pair MITM/code relay.** mDNS and TXT are unauthenticated; TLS pinning is
   trust-on-first-use. A sophisticated active attacker could spoof mDNS, present
   their own cert, and relay a typed PIN to the real PC. PC-side approval plus
   user-visible server name/fingerprint reduces this; QR-code pairing with an
   out-of-band fingerprint (or SPAKE2) is the recommended hardening before
   untrusted-network use. The action set is still limited to configured actions
   (no shell), and the PC prompt is the last gate.
2. **No transport-level client identity beyond bearer token.** A stolen token
   grants the same access; token storage relies on app sandbox (Android Keystore
   hardening planned). Revocation is an offline `--unpair` plus server restart
   (no hot-revoke API yet); a running server keeps its in-memory pairing store.
3. **mDNS is link-local and spoofable**; DoS or false presence is possible. It
   cannot bypass TLS/pairing. AP isolation blocks discovery entirely.
4. **Toggle state is inferred** from configured feedback, not read back from OBS
   or the OS. Actions that fail to reflect reality can display a stale indicator.
   Script-controlled state hooks are a roadmap extension.
5. **Windows UIPI / macOS TCC / Linux Wayland** are OS-enforced boundaries; the
   server surfaces permission failures but cannot bypass them.
6. **No encryption at rest** for tokens/pairing files beyond OS account
   permissions/app sandbox; platform keystores are a hardening step.
7. **Script TOCTOU**: a user who can write the script tree could swap a file
   between preflight and spawn; restrict script root permissions.

---

## 9. Data layout

### Server data directory (`--data-dir`, default OS app-data dir)

```
<data>/
  identity.json          # { server_id } — stable UUID
  tls/cert.der           # self-signed certificate (DER)
  tls/key.der            # PKCS#8 private key (DER), restricted permissions
  tls/identity.txt       # server ID + cert fingerprint metadata (consistency check)
  paired_clients.json    # [{ client_id, name, token_sha256, paired_at_ms }]
  shared_profiles.json   # { revision, active_profile_id, profiles, custom_actions } — synced live
  custom_scripts/        # managed inline script files materialized from custom actions
  logs/server.log        # append-only structured log (rotate externally; no built-in rotation in v1)
  logs/scripts/<run>.log # per-run captured stdout/stderr + metadata
```

Config (`server.toml`), `scripts/`, and `config/profiles/*.json` live in the
project/config directory and are not mutated by the server except logs if
configured. Identity, cert, pairings, and shared profiles survive restarts;
action state is in-memory in v1.

### Client app data directory

```
<app-data>/
  client.json            # { client_id, client_name }
  profiles.json          # ProfileBundle (same schema as export)
  servers.json           # pinned fingerprints, tokens, last active profile per server
  preferences.json       # UI preferences (last selected server, etc.)
```

Export files are written wherever the user chooses via the file dialog. Tokens
and profiles are never included in profile exports.

---

## 10. Deployment and operations

- **Server install:** copy `streamdeck-server` + `server.toml` + `scripts/`; run
  from a terminal or login item in the user session. First run prints identity,
  fingerprint, pairing PIN, and LAN URL; allow UDP 41920 + 5353 on Private
  networks (Windows Defender prompt or installer rule).
- **Multiple servers:** each instance needs a distinct name and UDP port; mDNS
  advertises the configured port. Server IDs are unique per data dir. Clients key
  on ID and show name + host.
- **Android build:** see [android-setup.md](./android-setup.md) and
  [roadmap.md](./roadmap.md). Release build needs a signing keystore; never commit
  it.
- **Updates:** protocol version and profile schema are independent. v0.4.32 uses
  a rolling three-version window: v6+v7 now, and v8 would require v8+v7+v6.
  Server and client negotiate ALPN from the window; per-session version views
  prevent newer fields/replies reaching older peers. The client also checks for
  app updates at startup, independently of any server session, so a protocol
  mismatch no longer blocks its update path. Pairings and TLS identity survive
  app/server upgrades; schema migrations run before validation.
- **Backup:** use JSON export, or copy `<server-data>/shared_profiles.json` with
  the server stopped; server pairings and TLS identity are in the data dir (back up
  to avoid re-pairing). Profile export never includes tokens/fingerprints.
- **First connect after upgrade:** a server without `shared_profiles.json` starts
  at revision 0 and adopts the first connecting client's local profiles; the rest
  adopt that shared state. For a deterministic migration, seed with
  `--import-profiles` before starting the server.

---

## 11. Testing strategy

| Layer | Tests |
|---|---|
| Protocol | Unit tests (47 + empty-starter-bundle validation): newtype validation, TXT roundtrip/naming, framing/length/JSON errors, catalog validation, profile validation/import/export, v2 shared-profile/v3 custom-action/v4 countdown/v5 folder-step round-trips, error sanitization |
| Input/script | Key/chord parsing and validation; preflight/path containment; interpreter resolution; timeout/cancel/tree-kill/output-cap integration tests (skip if interpreter absent); Windows probe verified PowerShell + Python |
| Discovery/transport | TXT/name unit tests; loopback mDNS advertise/browse (bounded, may skip on CI); QUIC pinned handshake success, wrong-pin rejection, frame echo, malformed/oversize handling |
| Engine | Fake input/script executors: step ordering/delays, fail-fast, toggle-only-on-success, cancellation, concurrency policies, dedupe, state revision/event ordering, reconnect snapshot, countdown start/end and snapshot remaining (47 tests) |
| Server | Config validation fixtures (`--check`), pairing PIN/token tests with clock injection, shared-deck store/import/delete/activate tests, two-client bootstrap/broadcast loopback test, custom-action inline-script/launch/import/switch-profile/restart loopback tests, malformed frame/rate-limit tests, graceful shutdown (48 unit + 9 loopback + 1 console e2e; mDNS ignored), plus live-rename config/broadcast/Hello coverage. Loopback and console-e2e tests use the dedicated demo fixture under apps/server/tests/fixtures/demo/; the shipped config and starter profiles contain no demo actions/keys. |
| Client core | Discovery merge/removal/duplicate-ID/fingerprint-change, supervisor reconnect/backoff/switch, shared-deck cache/apply/bootstrap logic, offline mutation refusal, state projection precedence (44 tests) |
| Frontend | Angular 22 strict build + **75 Vitest tests** (17 files): store coalescing/stale-response, navigation/routing, app shell, deck view/interactions/folders, server picker, pairing, native bridge, profiles/import-export, app picker, hotkey capture/recorder, action model/ActionBuilder, profile editor save/dirty guard/key editor. Windows + Android cutover validation in [angular-migration-audit.md](./angular-migration-audit.md) |
| End-to-end | **Validated on S25 Ultra (Android 17) + Windows client + two servers**: discover/pair, script + macro execution, toggle state/feedback, profile export/import, multi-server switch, reconnect after server loss, background/resume, permission denial, fixed PIN, no-PIN open access, Remove pairing/re-pair, server-side unpair/token rejection; **real-time profile sync** both ways + restart persistence; **v3 action builder**: inline Python script created in Windows editor, run from Windows and Android, exported with source, imported into another server and run immediately, multi-action (script+wait+script) built and executed, live catalog sync; **v4 on-key countdown** (5,4,3,2,1 in place of the icon during waits on Windows and Android); **v5 folders** (folder key opens an empty folder page with only Back; click empty key adds keys; delete cleans up); **v6 live PC rename** (Switch PC → Rename PC persists config, updates mDNS and syncs all clients); still pending: two physical PCs, DHCP change, Wi-Fi drop/roam, AP isolation fallback, macOS/Linux runtime, **config** action hot reload |
| Android | `aarch64` debug APK built and **run on S25 Ultra / Android 17**: ring/quinn/mdns-sd NDK compile, 16 KB (`0x4000`) LOAD alignment (device page size is 4 KB), API 37 `ACCESS_LOCAL_NETWORK` prompt/grant/denial, MulticastLock lifecycle, visual UX verified; long soak/Doze and release signing pending |

CI should run workspace checks/tests (excluding Tauri), frontend typecheck/build,
and clippy/rustfmt; Android builds require an SDK runner or manual device testing.

---

## 12. Limitations and open decisions

- **Android 17 / SDK 37 local network permission**: v1 keeps Tauri's targetSdk 37
  and declares/runtime-requests `ACCESS_LOCAL_NETWORK`; denial blocks mDNS and
  QUIC, so the UI explains and allows retry. The prompt/grant/denial path was
  validated on the S25 Ultra running Android 17; other OEMs/OS versions remain to
  be checked. Pinning targetSdk 36 is no longer needed but remains documented.
- **Wayland input**: enigo's Wayland/libei backends are experimental and mutually
  exclusive with x11rb; v1 ships X11/XWayland builds. A separate Wayland build
  variant or external helper (ydotool) is a Linux-specific decision.
- **Multi-monitor coordinates**: enigo 0.6.1 absolute coordinates are relative to
  the main display; multi-monitor targeting needs verification or a different
  approach.
- **Shared deck is per server instance**, not per user account: two separate PCs
  each keep their own set. A server without `shared_profiles.json` adopts the
  first connecting client's local state; offline UI edits are refused rather than
  merged, to prevent silent divergence. Remote manual-server fallback, conflict
  resolution beyond last-writer-wins, and **config** action hot reload (adding
  `[actions]`/`[[scripts]]` requires restart; app-authored actions compile live)
  remain roadmap items.
- **Action-builder scope:** implemented options are inline script, multi-action,
  hotkey, text, open website, open application/file, wait, close window,
  multimedia, switch profile, and delete custom action. Not yet: multi-action
  switch/random action/key logic, soundboard, hardware/system controls
  (timer/brightness/sleep/show-hide), custom image icons,
  press/hold/release triggers, per-key parameters, plugin/marketplace actions,
  and an in-app test/log viewer.
- **Authoring security:** any paired client can author code that runs on the PC,
  and imported bundles can install code. Paired clients/bundles are therefore
  trusted inputs; role separation, per-action PC approval, and signing/scanning
  are future hardening.
- **Profile editing UX**: the editor, custom grid/save path, live sync, action
  builder, inline script editor, action deletion, and export/import were
  validated on Windows + Android; manual-server fallback still needs work.
- **State truth**: toggle illumination is inferred; integrating real OBS/OS state
  is a future action-state hook.
- **QR/PAKE pairing** and token encryption (Keystore/DPAPI) are recommended before
  using the system on untrusted networks.
- **Background operation** on Android is reconnect-on-resume only in v1;
  foreground/background lock release/reacquire and session persistence were
  validated, but long soak/Doze and a foreground service are not implemented.
- **macOS notarization/signing**, Windows installer/firewall automation, Linux
  packaging (`.deb`/AppImage/systemd user unit) are distribution tasks.
- **Observability**: a local status endpoint/diagnostics screen is planned; logs
  suffice for v1 development.

---

## 13. Roadmap and status

Implementation order, acceptance criteria and current status are tracked in
[roadmap.md](./roadmap.md). As of this deliverable, the workspace, protocol,
input/script/discovery/transport libraries, engine, PC server (config/`--check`,
mDNS, QUIC, pairing/token auth, execute/state, logs, shutdown), client core, and
Tauri/Angular client are implemented with tests/builds green on the Windows dev
host. Android `gen/android` (targetSdk 37), the permission/MulticastLock overlay,
and an `aarch64` debug APK were validated on a Galaxy S25 Ultra running Android
17: discovery, pairing/token, scripts, live state/feedback, 15/32/40 grids,
profile export/import, multi-server switch, reconnect, background/resume, and the
API 37 permission flow passed. A follow-up pass added and validated configurable
fixed PINs, no-PIN open access, **Remove pairing**/re-pair, and server-side
`--list-paired`/`--unpair` token revocation (see
[device-validation.md](./device-validation.md#follow-up-pairing-controls-2026-12-17)).
Protocol v2 then added **real-time shared profiles** (`HelloAccepted.profiles`,
`ProfilesChanged`, profile RPCs, server persistence, `--import-profiles`); the
Windows-added key was migrated to Android, and key/profile changes were validated
live in both directions (see
[profile-sync validation](./device-validation.md#follow-up-profile-sync-2026-12-17)).
Protocol v3 added **app-authored actions and inline scripts** with a
Stream Deck–style action list/editor, live catalog recompilation, and one-file
export/import restoring runnable actions (see
[action-builder validation](./device-validation.md#follow-up-action-builder-and-inline-scripts-2026-12-17)).
Remaining Phase 4–6 work: two physical PCs/DHCP/Wi-Fi roam, long soak/Doze,
press modes/plugin actions, authoring roles, release signing/AAB, QR/PAKE and
token-at-rest hardening, packaging/CI.

## 14. Further reading

- [protocol.md](./protocol.md) — wire format, handshake, state, profiles, mDNS.
- [configuration.md](./configuration.md) — server TOML, actions, macros, scripts, preflight, CLI.
- [workspace.md](./workspace.md) — folders, crates, dependency graph, Cargo dependencies and rationale.
- [roadmap.md](./roadmap.md) — step-by-step build plan and acceptance tests.
- [android-setup.md](./android-setup.md) — Android toolchain, permissions, MulticastLock, build/run.
- [device-validation.md](./device-validation.md) — S25 Ultra / Android 17 on-device results, screenshots, observations, and remaining checks.
- [adr/](./adr/) — architecture decision records.
- [research/](./research/) — verified crate research and API pitfalls.
