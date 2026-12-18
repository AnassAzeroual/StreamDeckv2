# StreamDeck v2 Ã¢â‚¬â€ Workspace, Crate Map, and Cargo Dependencies

This document explains how the repository is organized, why each crate exists,
and why each dependency/version was chosen. The manifests are the executable
source of truth; dependency versions below were verified against crates.io and
npm on 2026-12-17 and are locked in `Cargo.lock` / `package-lock.json`.

---

## 1. Folder structure

```
StreamDeckv2/
Ã¢â€Å“Ã¢â€â‚¬ Cargo.toml                       # Workspace, shared versions/features/lints, release profile
Ã¢â€Å“Ã¢â€â‚¬ Cargo.lock                       # Committed; reproducible builds + Android builds
Ã¢â€Å“Ã¢â€â‚¬ rust-toolchain.toml              # Dev toolchain 1.98.1 (MSRV 1.95 in Cargo.toml)
Ã¢â€Å“Ã¢â€â‚¬ rustfmt.toml, .editorconfig, .gitignore
Ã¢â€Å“Ã¢â€â‚¬ LICENSE-MIT, LICENSE-APACHE       # Dual-licensed workspace
Ã¢â€Å“Ã¢â€â‚¬ README.md                        # Overview + quickstart + delivery status
Ã¢â€Å“Ã¢â€â‚¬ assets/
Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ icon.png                      # Master app icon used to generate Tauri/Android icons
Ã¢â€Å“Ã¢â€â‚¬ config/
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ server.example.toml           # Complete annotated server config (no demo actions/scripts)
Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ profiles/
Ã¢â€â€š     Ã¢â€â€Ã¢â€â‚¬ starter.json               # Importable empty 15/32/40 layout presets (no demo keys)
Ã¢â€Å“Ã¢â€â‚¬ scripts/
Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ README.md                     # Your server-owned scripts folder (starts empty)
Ã¢â€Å“Ã¢â€â‚¬ crates/
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ streamdeck-protocol/          # Pure shared domain + wire + profile + mDNS TXT types
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ streamdeck-discovery/         # mdns-sd advertiser + browser wrapper
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ streamdeck-transport/         # TLS identity, pinned QUIC endpoints, frame I/O
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ streamdeck-input/             # Typed macro DSL + enigo worker thread
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ streamdeck-script/            # Script config, preflight checks, process runner
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ streamdeck-engine/            # Actions, state, concurrency, execution
Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ streamdeck-client-core/       # Discovery cache, connection supervisor, profiles, state projection
Ã¢â€â€š     Ã¢â€â€Ã¢â€â‚¬ starter_profiles.json      # Copy of config/profiles/starter.json (seeded first-run presets)
Ã¢â€Å“Ã¢â€â‚¬ apps/
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ server/                       # Binary: streamdeck-server
Ã¢â€â€š  Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ Cargo.toml
Ã¢â€â€š  Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ src/                       # CLI, config, data, pairing, sessions, runtime, exec, logging
Ã¢â€â€š  Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ tests/                     # QUIC loopback + console e2e; fixtures/demo holds test-only demo scripts/actions
Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ client/                       # Android/desktop Tauri app
Ã¢â€â€š     Ã¢â€Å“Ã¢â€â‚¬ package.json, package-lock.json, vite.config.ts, tsconfig*.json, index.html
Ã¢â€â€š     Ã¢â€Å“Ã¢â€â‚¬ src/                       # React + TypeScript UI, generated bindings.ts
Ã¢â€â€š     Ã¢â€â€Ã¢â€â‚¬ src-tauri/                 # Tauri shell: Cargo.toml, tauri.conf.json, capabilities, icons, src/
Ã¢â€â€š        Ã¢â€Å“Ã¢â€â‚¬ android-overlay/        # Source-of-truth Manifest + MainActivity (permissions/MulticastLock)
Ã¢â€â€š        Ã¢â€â€Ã¢â€â‚¬ gen/android/            # Generated Tauri Android project (targetSdk 37); keep in version control
Ã¢â€Å“Ã¢â€â‚¬ tools/                           # generate_icon.py
Ã¢â€Å“Ã¢â€â‚¬ docs/
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ architecture.md               # System design, flows, security, testing, limitations
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ protocol.md                   # Wire protocol + profile schema
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ configuration.md              # Server TOML, actions, macros, scripts, preflight, CLI
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ workspace.md                  # This document
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ roadmap.md                    # Step-by-step build phases + acceptance criteria
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ android-setup.md              # Android toolchain, permissions, build/run, device checks
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ device-validation.md          # 2026-12-17 S25 Ultra / Android 17 validation report
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ assets/validation/            # Screenshots referenced by the validation report
Ã¢â€â€š  Ã¢â€Å“Ã¢â€â‚¬ adr/                          # Decision records (Tauri, QUIC/UDP, trust split, security, typing)
Ã¢â€â€š  Ã¢â€â€Ã¢â€â‚¬ research/                     # Verified crate research and API pitfalls
Ã¢â€â€Ã¢â€â‚¬ .github/ (roadmap)               # CI: workspace checks, frontend build, optional Android build
```

Generated/build artifacts (`target/`, `node_modules/`, `dist/`, `gen/schemas/`,
Gradle build dirs, keystores) are git-ignored. Build outputs are reproducible
from the manifests; `Cargo.lock` and `package-lock.json` are committed.

---

## 2. Crate map and dependencies

```mermaid
flowchart TD
    P[streamdeck-protocol]
    D[streamdeck-discovery]
    T[streamdeck-transport]
    I[streamdeck-input]
    S[streamdeck-script]
    E[streamdeck-engine]
    CC[streamdeck-client-core]
    SRV[apps/server<br/>streamdeck-server]
    CLI[apps/client/src-tauri<br/>streamdeck-client]
    UI[apps/client/src<br/>React + TS]

    D --> P
    T --> P
    I
    S
    E --> P
    E --> I
    E --> S
    CC --> P
    CC --> D
    CC --> T
    SRV --> P
    SRV --> D
    SRV --> T
    SRV --> I
    SRV --> S
    SRV --> E
    CLI --> CC
    CLI --> P
    CLI --> D
    UI -->|typed IPC via tauri-specta| CLI
```

Rules:

- `streamdeck-protocol` has **no workspace dependencies** and no I/O/runtime.
- `streamdeck-input` and `streamdeck-script` are independent leaf libraries; they
  do not depend on protocol or networking.
- `streamdeck-engine` depends only on protocol + input + script; it knows nothing
  about QUIC or Tauri.
- `streamdeck-client-core` depends on protocol + discovery + transport(client); it
  does **not** depend on server/engine/input/script crates.
- `apps/server` is the only binary with input/script execution; the Android app
  cannot pull enigo/process execution accidentally.
- The Tauri shell depends on `client-core`; the WebView only sees typed DTOs.
- No cycles; dependency direction is stable and enforced by Cargo.

### Crate responsibilities

| Crate | Kind | Responsibility | Key deps |
|---|---|---|---|
| `streamdeck-protocol` | lib | IDs, validated names/colors, icons, action catalog/state, request/reply/event wire types, frame codec, profile bundle, mDNS TXT schema + naming helpers | serde, serde_json, uuid, thiserror, hex |
| `streamdeck-discovery` | lib | Advertise/browse `_streamdeck._udp.local.`, TXT Ã¢â€ â€ `DiscoveryTxt`, address merge, verify, Android Wi-Fi interface filter | mdns-sd, tokio, tracing |
| `streamdeck-transport` | lib | Persisted self-signed TLS identity, pinned cert verifier, QUIC server/client endpoints, keepalive/idle config, async frame read/write; `server`/`client` features | quinn, rustls, rcgen (server), sha2, tokio |
| `streamdeck-input` | lib | Typed key/chord/mouse macro DSL, validation, enigo mapping, single-thread atomic input worker, health/cancellation | enigo, tokio, tokio-util, serde |
| `streamdeck-script` | lib | Script registry/validation, interpreter resolution, preflight checks, process-tree-safe execution, bounded capture, timeout/cancel | process-wrap, which, tokio, tokio-util, serde, windows (Win only) |
| `streamdeck-engine` | lib | Action config validation/catalog, sequential execution, delays, toggle feedback, concurrency policies, dedupe, state store/revisions, event broadcast | protocol, input, script, tokio, tokio-util, async-trait |
| `streamdeck-client-core` | lib | Discovery cache/merge, connection supervisor + pairing/token store, shared-profile cache/apply/bootstrap + export, snapshot/delta projection | protocol, discovery, transport, tokio, serde, directories |
| `apps/server` (`streamdeck-server`) | bin | CLI, server.toml, identity/data files, pairing + token auth, QUIC accept/sessions/RPC, logging, wiring, shutdown | all server-side crates, clap, toml, tracing, crypto |
| `apps/client/src-tauri` (`streamdeck-client`) | cdylib/rlib + bin | Tauri shell, typed commands/events, DTOs, Android overlay, file dialogs, app lifecycle | tauri, tauri-specta, plugins, client-core |
| `apps/client/src` | TS/React | Server picker, pairing modal, responsive deck grid, profile editor, import/export, feedback animations | React 19, Vite 8, TypeScript 7, @tauri-apps/api + dialog/fs |

---

## 3. Cargo.toml dependencies (workspace)

Root [`Cargo.toml`](../Cargo.toml) centralizes versions and features. Crates use
`workspace = true`, so a version or feature change applies consistently and there
is one lockfile.

### 3.1 Async, serialization, validation, CLI, logging

```toml
tokio = { version = "1.54.2", features = [
  "rt-multi-thread", "macros", "net", "sync", "time", "process", "signal", "io-util", "fs",
] }
tokio-util = { version = "0.7.20", features = ["rt"] }       # CancellationToken, TaskTracker
async-trait = "0.1.92"                                       # engine executor abstraction
serde = { version = "1.0.230", features = ["derive"] }
serde_json = "1.0.157"
toml = "1.2.3"
thiserror = "2.0.21"
anyhow = "1.0.105"                                           # binary startup errors only
uuid = { version = "1.29.3", features = ["serde", "v4"] }
clap = { version = "4.6.10", features = ["derive", "env"] }
tracing = "0.1.45"
tracing-subscriber = { version = "0.3.24", features = ["env-filter", "fmt", "json"] }
tracing-appender = "0.2.6"
tracing-log = "0.2.0"                                        # bridges mdns-sd's log records
directories = "6.0.0"                                        # OS app-data paths
```

Why: Tokio is the runtime required by the brief and by quinn/Tauri; serde + JSON
gives inspectable wire/profile formats; `thiserror` for typed library errors and
`anyhow` only at the binary boundary; `tracing` for spans across session/run/script;
`uuid` for domain IDs; `clap` for `--check`/`--config`; `directories` for
cross-platform identity/log locations.

### 3.2 Discovery and transport

```toml
mdns-sd = { version = "0.23.0", default-features = false, features = ["async", "logging"] }
quinn = { version = "0.11.12", default-features = false, features = [
  "runtime-tokio", "rustls-ring", "log",
] }
rustls = { version = "0.23.49", default-features = false, features = ["ring", "std", "logging"] }
rcgen = { version = "0.14.12", default-features = false, features = ["crypto", "ring"] }
sha2 = "0.11.3"
hex = "0.4.3"
```

- **`quinn`** is the mature Rust QUIC implementation; `runtime-tokio` runs on
  Tokio UDP sockets. Default features are disabled to avoid
  `rustls-platform-verifier` (JNI/Android context problem) and `aws-lc-rs`.
- **`rustls`** is pinned to 0.23.49 (0.24 is dev-only) with the `ring` provider;
  no CMake/aws-lc and predictable Android cross-compilation. TLS 1.3 + ALPN is
  driven by quinn.
- **`rcgen`** generates the self-signed ECDSA certificate (server only; optional
  through the transport `server` feature). Cert/key are stored as DER.
- **`mdns-sd`** 0.23 is pure Rust, supports address auto-update and active
  `verify()`, and works on Android once a `MulticastLock` is held. Required for
  zero-config discovery and IP-change resilience.
- **`sha2`/`hex`** compute and encode the pinned certificate fingerprint.
- Server-only token crypto: `rand = "0.10.5"`, `base64 = "0.23.1"`,
  `subtle = "2.6.1"` (PIN/token generation and constant-time comparison).
- **Not used:** `aws-lc-rs` (build/toolchain complexity on Android),
  `rustls-platform-verifier` (platform trust store/JNI), QUIC datagrams (v1
  control/events are reliable streams), 0-RTT (state-changing commands must not
  be replayable).

### 3.3 OS input and script execution

```toml
enigo = "0.6.1"                                            # default x11rb backend on Linux
process-wrap = { version = "11.1.0", features = ["tokio1"] } # process group / Job Object
which = "8.0.7"                                            # global executable resolution
windows = { version = "0.101", features = ["Win32_System_Threading"] } # Win-only CREATE_NO_WINDOW
```

- `enigo 0.6.1` provides cross-platform keyboard/mouse injection. Default Linux
  backend is `x11rb`; Wayland/libei backends are experimental, mutually exclusive,
  and would be a separate build. No extra Linux system libraries beyond
  `libxkbcommon` (and optionally `libxkbcommon-x11`) are required for the default
  build.
- `process-wrap 11.1.0` is the maintained successor to `command-group` and gives
  Windows Job Objects + Unix process groups + kill-on-drop semantics.
  `command-group` was rejected as older/superseded. Bare Tokio `kill_on_drop` only
  kills the direct child, which is insufficient for scripts spawning helpers.
- `which` resolves interpreters without consulting the script directory (avoids
  PATH hijacking); `windows` is a direct dependency only for `CREATE_NO_WINDOW`.

### 3.4 Tauri v2 and typed IPC

```toml
tauri = { version = "2.13.1", features = [] }
tauri-build = { version = "2.8.1", features = [] }
tauri-plugin-dialog = "2.9.0"
tauri-plugin-fs = "2.8.0"
tauri-specta = { version = "=2.0.0-rc.30", features = ["derive", "typescript"] }
specta = { version = "=2.0.0-rc.29", features = ["derive"] }
specta-typescript = "=0.0.16"
```

- Tauri 2.13.1 is the current stable v2 with Android support and command-metadata
  support required by tauri-specta. Tauri 3 is alpha and is not used.
- `tauri-build` 2.8.1 matches Tauri 2.13.x; the workspace previously resolved it
  transitively.
- tauri-specta **v2 is an RC**, so exact `=` pins are used across the three
  packages; they must move together. Stable tauri-specta 1.0.2 is Tauri v1 only.
  If the RC becomes a blocker, fall back to `ts-rs` + hand-written typed invoke
  wrappers; the IPC DTO module isolates that change.
- IPC uses a thin shell DTO layer rather than deriving `specta::Type` on protocol
  newtypes with custom `try_from`/`Serialize`. This keeps the protocol crate
  specta-free (and server builds lean) and gives a stable, secret-free UI contract.
- Plugins: dialog (native open/save pickers) and fs (read/write picked profile
  JSON; Android content URIs are handled by the fs plugin). Capabilities grant
  only the needed commands; no shell/http/process plugins are included.
- Android template defaults (compileSdk/targetSdk 37, AGP 9.5, Kotlin 2.2) come
  from Tauri 2.13.1. `ACCESS_LOCAL_NETWORK` is requested at runtime as required.

### 3.5 Frontend (npm, `apps/client/package.json`)

| Package | Version | Why |
|---|---|---|
| `react`, `react-dom` | 19.3.1 | Component UI; concurrent rendering; no paid UI kit |
| `vite` | 8.4.4 | Fast dev server/build; Tauri's standard frontend bundler |
| `@vitejs/plugin-react` | 6.3.1 | React JSX/Fast Refresh |
| `typescript` | ~6.0.3 | Strict typing; conservative pin matching create-tauri-app (TS 7.0.2 is npm latest and also works; 6.0.x chosen for tooling stability) |
| `@tauri-apps/api` | 2.13.0 | IPC/event runtime matching Tauri 2.13 |
| `@tauri-apps/plugin-dialog` | 2.9.0 | Native open/save dialogs |
| `@tauri-apps/plugin-fs` | 2.8.0 | Read/write picked JSON, including Android content URIs |
| `@tauri-apps/cli` | 2.13.1 | `tauri dev/build/android` commands |
| `lucide-react` | ^1.94.0 | Open-source icon set (ISC); maps the typed `IconName` enum to crisp SVG icons; no UI framework needed |
| `@types/react`, `@types/react-dom` | 19.3.x | Type definitions |

No component/UI framework is required: the deck uses CSS Grid + custom properties;
lucide-react supplies the open-source icons, keeping the APK lean and the design
fully controlled. If the icon package is unwanted, the small mapping in
`src/icons.tsx` can be replaced with inline SVGs without touching the rest of the
UI.

### 3.6 Version matrix

| Tool / target | Version | Notes |
|---|---|---|
| Rust (dev pinned) | 1.98.1 | `rust-toolchain.toml`; Cargo.lock resolves |
| Workspace MSRV | 1.95 | Tauri 2.13 MSRV 1.92; specta 2 RC 1.95; rcgen 1.88; process-wrap 1.88 |
| Node | >= 22.12 | Vite 8; local Node 25.9.0 works; prefer 24/26 LTS |
| npm | 11.x | pnpm is optional; local environment uses npm |
| Tauri CLI / API / crates | 2.13.1 / 2.13.0 / 2.13.1 | Keep 2.x minors aligned |
| tauri-specta / specta / exporter | 2.0.0-rc.30 / 2.0.0-rc.29 / 0.0.16 | Pin exact |
| Android compile/target SDK | 37 | Android 17; Tauri 2.13 default; targetSdk 36 is fallback |
| Android build-tools / AGP / Gradle / Kotlin | 36.0.0 / 9.5.2 / 9.9.2 / 2.2.10 | Template defaults |
| Android NDK | 28.2+ (r28c/29) | 16 KB page alignment requirement |
| Android minSdk | 24 | `bundle.android.minSdkVersion` |
| JDK | 17+ (JBR 25 present locally) | AGP 9.5 min 17; JDK 21 fallback if JDK 25 issues |
| QUIC/UDP port | 41920 | Configurable; advertised via mDNS SRV |
| mDNS | 5353/UDP | `_streamdeck._udp.local.` |

All dependencies are open source under MIT/Apache-2.0/ISC-style licenses. No paid
plugins or proprietary libraries are required. Review licenses before distribution
(`cargo deny`/`cargo about` are recommended CI additions).

---

## 4. Environment, build, and verification commands

```powershell
# Core checks (no WebView; fast)
cargo check --workspace --exclude streamdeck-client
cargo test -p streamdeck-protocol
cargo test -p streamdeck-discovery -p streamdeck-transport -p streamdeck-input -p streamdeck-script -p streamdeck-engine
cargo test -p streamdeck-server

# Server (once implemented)
cargo run -p streamdeck-server -- --config config/server.example.toml --check
cargo run -p streamdeck-server -- --config config/server.example.toml

# Windows release executables (built and verified on the dev host)
cargo build -p streamdeck-server --release      # target/release/streamdeck-server.exe
cd apps/client
npm install
npm run build          # tsc + vite build
npm run tauri build -- --no-bundle              # target/release/streamdeck-client.exe
npm run tauri dev      # desktop shell during development

# Android (after installing Android targets/toolchain, see android-setup.md)
npm run tauri android init     # once; commits gen/android
npm run tauri android dev      # USB-debugged S25 Ultra
npm run tauri android build -- --apk --target aarch64
```

- The Tauri shell is excluded from `default-members` so quick Rust iteration does
  not rebuild the WebView. `cargo check --workspace` includes it (heavy but valid).
- Root `Cargo.toml` sets `[profile.release]` with thin LTO, codegen-units=1 and
  strip. Tauri's own release profile can override for smaller mobile builds.
- `gen/schemas/` is generated by Tauri and ignored; `gen/android/` is present in
  the tree so permissions and `MainActivity` survive.
- Verified Android build and device pass (2026-12-17): `aarch64` debug APK built
  (Rust NDK cross-compile, Kotlin/Gradle, packaging; 16 KB page-aligned native
  library), installed on a Galaxy S25 Ultra running Android 17, and validated for
  discovery, pairing, execution, feedback, profiles, switching, reconnect, API 37
  permissions, pairing controls, real-time profile sync with the Windows client,
  and protocol-v3 app-authored actions/inline scripts (created in the Windows
  editor, executed from Android, exported/imported with source, multi-action and
  delete). See [android-setup.md Ã‚Â§ Verification](./android-setup.md#verification)
  and [device-validation.md](./device-validation.md) for the JVM-DNS env workaround
  and full results.

---

## 5. Typing, modularity, and code conventions

### 5.1 Strong typing in Rust

- **Newtypes for identity and units:** `ServerId`, `ClientId`, `ProfileId`,
  `RequestId`, `RunId`, `SessionId`, `ActionId`, `ScriptId`, `SlotIndex`,
  `StateRevision`, `TimestampMs`, `CertificateFingerprint`, `ClientToken`,
  `PairingPin`. Mixing IDs is a compile error; secrets redact `Debug`.
- **Validated construction and deserialization:** `DisplayName`, `ProfileName`,
  `KeyLabel`, `ColorHex`, `ActionId`, `GridLayout`, `ClientToken`, `PairingPin`
  validate via `TryFrom`/serde; deserialization cannot produce an invalid value.
  Cross-field invariants (`Profile::validate`, action registry validation, config
  validation) run at the loading boundary and before actions.
- **Closed enums over strings:** feedback modes, concurrency policies, icon names,
  runner kinds, preflight checks, macro operations, error codes, shutdown reasons,
  profile themes, platforms. Unknown values fail deserialization; additive changes
  are deliberate.
- **`deny_unknown_fields`** on config and profile types catches typos; wire
  messages intentionally ignore unknown fields for forward compatibility.
- **No `unsafe`** (`unsafe_code = "forbid"`), no `unwrap`/`expect` in production
  paths, no panics on network input. Errors are typed at library boundaries and
  sanitized before crossing the wire.
- **Lints:** `clippy::all`, `pedantic`, `unwrap_used`, `expect_used`, `panic`,
  `todo` warn; `missing_docs` warn in libraries. `cargo clippy --workspace` is
  recommended before merging.

### 5.2 Typed IPC (Rust Ã¢â€ â€ TypeScript)

- The Tauri shell defines narrow `Serialize + Deserialize + specta::Type` DTOs:
  IDs as strings, plain enums, view models for servers/actions/keys/profiles/
  connection/pairing. Conversion from protocol/client-core types happens in Rust.
- `tauri-specta` collects command signatures and events, and exports
  `src/bindings.ts` (committed). `tsc` runs without Rust, and CI should regenerate
  and diff the bindings to prevent drift.
- Commands return typed results (`Result<T, ClientError>`); events (servers
  changed, connection changed, state/feedback, pairing, profiles) are typed via
  `#[derive(Event)]`. Initial state is fetched via commands, deltas via events.
  Events emitted before the UI subscribes are covered by the initial snapshot.
- **Secrets boundary:** pairing tokens, PINs (after input), TLS private keys, and
  script details never appear in DTOs/events. PIN entry goes UI Ã¢â€ â€™ command Ã¢â€ â€™ core;
  token acquisition/storage is core-only.
- The WebView cannot open raw sockets; all networking is client-core. Capabilities
  grant only `core:default`, `dialog`, and the fs read/write permissions used for
  profile files.

### 5.3 Frontend typing

- TypeScript `strict`, `noUnusedLocals`, `noUnusedParameters`,
  `noFallthroughCasesInSwitch`. Generated bindings are the IPC source of truth.
- UI state is a reducer/store with explicit unions for connection/pairing/deck
  states; no `any`; validation errors mapped to user messages.
- Dynamic grid uses CSS custom properties derived from validated layout; key
  component receives typed key view models; icons use an exhaustive lookup.

### 5.4 Async and error conventions

- Tokio tasks are bounded and cancellable; no lock held across `.await`; no
  blocking OS calls on runtime threads (enigo thread, script processes use Tokio
  process, hashing/fs in commands are small but can be `spawn_blocking`).
- Use `mpsc`/`oneshot` for actor-style components (input worker, engine, session
  tasks); `broadcast` for state/feedback fan-out; `CancellationToken` hierarchy for
  shutdown/cancel.
- Map external errors to stable domain errors; sanitize before wire; log details
  with tracing spans, never secrets.
- Config and protocol reject invalid input at the boundary; runtime panics are
  bugs. `--check` is the config contract test hook.

---

## 6. Why not other crates/approaches

| Candidate | Decision | Reason |
|---|---|---|
| Iced | Not chosen for Android | No first-class Android packaging; UI iteration slower; client-core remains UI-independent for a future Iced/desktop client |
| Raw UDP + custom reliability | Rejected | Reliability, ordering, congestion, crypto, MTU and migration would be reimplemented; QUIC is UDP and solves them |
| `command-group` | Rejected | Superseded by maintained `process-wrap`; older `winapi`/`nix` stack |
| `tokio::process::kill_on_drop` alone | Rejected | Kills only the direct child, not script descendants |
| bincode/postcard wire | Not in v1 | JSON is inspectable, version-tolerant, and fast enough for tiny LAN messages; transport-level encryption/streams handle framing. Binary encoding can be added behind a version bump if profiling demands |
| `aws-lc-rs` / `rustls-platform-verifier` | Rejected | CMake/JNI/Android build complexity; custom cert pinning is required anyway |
| tauri-specta 1.0.2 | Rejected | Tauri v1 only |
| Tauri 3 alpha | Rejected | Pre-release; Tauri 2.13 stable is the target |
| Server-side profiles | Adopted in protocol v2 | Client-only profiles caused Windows/Android drift (a key added on Windows never reached Android). The server now owns a shared, revisioned set per PC and broadcasts changes; export/import + local cache are preserved ([ADR-0006](./adr/0006-realtime-shared-profiles.md)) |
| Server-compiled app-authored actions + inline scripts | Adopted in protocol v3 | Users wanted Stream Deck-style action options and in-app script editing with one-file export/import. The server stores source, compiles actions, materializes managed inline scripts, swaps the registry live, and executes with existing hardening; paired clients/bundles are trusted code inputs ([ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md)) |
| pnpm-only | Avoided | Toolchain availability; npm works and Tauri supports it. pnpm scripts/lockfile can be added later without code changes |
| Wayland enigo features in default build | Rejected | Experimental, compositor-specific, mutually exclusive with x11rb; would duplicate input if combined |

---

## 7. Crate API surface (implemented summary)

- `streamdeck_protocol`: IDs, validated text/colors, `IconName`, `ActionDescriptor`,
  `ActionCatalog`, `ActionState`, `ActionCountdown`, `StateSnapshot`,
  `ExecutionOutcome`, `ClientRequest` (profile + v3 custom-action RPCs),
  `ServerReply`, `ServerEvent` (incl. v4 `ActionCountdown`; `ProfilesChanged`,
  `CatalogChanged`), `ProfilesState`/`ProfileImportMode`,
  `CustomAction`/`CustomActionStep`/`ScriptLanguage` + validation, `RpcError`,
  frame codec, `DiscoveryTxt`, naming helpers (`mdns_instance_name`,
  `mdns_host_name`, `tls_server_name`), profile bundle validation (including
  custom actions, folder steps). 47 unit + 1 sample test.
- `streamdeck_input`: `MacroOp`, `KeyChord`, `KeyTarget`, `MouseButton`,
  `validate_macro`, `InputWorker` (`spawn`, `execute`, `health`, `shutdown`).
  23 tests.
- `streamdeck_script`: `ScriptId`, `ScriptDef`, `ScriptRunnerKind`, `RunnerConfig`,
  `PreflightCheck`, `ScriptRunContext`, `ScriptRunner` (`new`, `run`, `preflight`,
  `preflight_all`), `ScriptRun`/`ScriptRunStatus`. 5 unit + 21 integration tests.
- `streamdeck_discovery`: `Advertiser` (`start`, `update`, `shutdown`), `Browser`
  (`start`, `verify`, `shutdown`), `DiscoveryEvent`, `DiscoveredServer`,
  options/config. 12 tests + 2 ignored multicast tests.
- `streamdeck_transport`: `ServerIdentity::load_or_generate`, `ServerEndpoint`
  (`bind`/`bind_with`, `accept`), `ClientEndpoint` (`new`/`bind`, `connect`,
  `rebind`), pinned verifier, framing and stream helpers; features `client`,
  `server`. 13 tests + doctest.
- `streamdeck_engine`: `ActionDef`, `ActionStep` (script/macro/wait/open_url/
  launch/switch_profile), `ConcurrencyPolicy`, `ActionRegistry`, `StateStore`,
  `DedupeCache`, `Engine`/`EngineHandle` (`execute`, `subscribe`,
  `replace_registry`, `publish_event`, shutdown) with `MacroExecutor`/
  `ScriptExecutor`/`SystemExecutor` abstractions and `CatalogChanged` emission.
  Active waits emit `ActionCountdown` events and appear in snapshot countdowns.
  47 tests.
- `streamdeck_client_core`: `ProfileStore` (local cache/export of profiles +
  custom actions), `ClientStore`, `DiscoveryManager`/`ServerCache`,
  `ConnectionSupervisor` (shared deck bootstrap/apply/RPCs/custom actions),
  `StateProjection` (incl. `CatalogChanged` and local countdown ticking),
  `ClientCore`, `ClientEvent`/
  `CoreSnapshot`. 37 tests.
- `apps/server`: `streamdeck-server` binary; config, data, pairing, profiles,
  deck compiler, session, runtime, exec, system, logging, app-list, server-identity modules; 48 unit + 9
  loopback + 1 console e2e tests (`tests/loopback.rs`, `tests/console_e2e.rs`;
  mDNS advertise test ignored). Shared deck lives in
  `<data>/shared_profiles.json`; inline scripts materialize under
  `<data>/custom_scripts/`; offline maintenance CLI: `--import-profiles`,
  `--list-paired`, `--unpair`.
- `apps/client/src-tauri`: 23 typed commands, 7 typed events, narrow DTOs
  (including custom actions/steps), generated `src/bindings.ts`, Android overlay
  + `gen/android`.
- `apps/client/src`: React UI (server picker, pairing, deck grid, profile
  manager/editor, Stream Deck-style Action list + action builder, inline script
  editor, import/export); `npm run build` green.

The architecture and protocol documents define the invariants these APIs
implement. Counts are from the final verification run on the Windows dev host
(2026-12-17); Linux/macOS runtime behavior and Android device behavior remain to
be validated.
