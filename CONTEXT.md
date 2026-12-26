# StreamDeck v2 — Project Context

> Last updated: 2026-12-25 (v0.4.32 release). Keep this
> file in sync when releasing or changing architecture, workflows, or platform
> requirements.

## What this project is

StreamDeck v2 is a local-first virtual Stream Deck:

- a Rust PC server that advertises itself on the LAN, accepts QUIC connections,
  authenticates clients, stores shared profiles/actions, and executes actions
  (scripts, key/mouse macros, text, launching apps, OS actions, etc.);
- an Angular 22 + Tauri v2 client that runs on Windows, Android and macOS
  (the same UI code); and
- a native Rust/egui **StreamDeck Server** control center (tray, clients,
  logs, pairing approval, per-device PINs).

Repository: <https://github.com/AnassAzeroual/StreamDeckv2>  
License: MIT OR Apache-2.0  
Current version: **0.4.34**. Protocol: **v9**, supported window v7+v8+v9
(ALPN `streamdeck/9`, `streamdeck/8`, `streamdeck/7`). Latest published release:
v0.4.33.

Primary platforms:

- Windows x64: server CLI, server app, desktop client (release assets include
  NSIS setup and portable client).
- Android (arm64): client APK, currently validated on a Galaxy S25 Ultra with
  Android 17; minSdk 24, targetSdk 37.
- macOS: universal **arm64 + x86_64** client and server app DMGs. The arm64
  slice runs natively on all Apple Silicon M-series chips (M1 through M6);
  x86_64 covers Intel Macs. Minimum macOS 11.0. Releases after v0.4.30 use a
  persistent self-signed code-signing certificate; v0.4.30 and older are
  ad-hoc. Neither is notarized.
- Linux: source build/CLI supported in code; no prebuilt release artifact.

## Architecture

```
Android / Windows / macOS client
  Angular 22 UI (signals, standalone, strict TS, typed IPC)
        |
  Tauri v2 shell -> streamdeck-client-core (discovery cache, supervisor, state)
        |
 mDNS discovery                   pinned QUIC/TLS control + event streams
        |                                      |
        +---------------> Rust server <---------+
                           |- config (server.toml)
                           |- sessions/pairing/auth (device PINs, tokens cached as hashes)
                           |- shared profiles + custom actions (revisioned, live sync)
                           |- action engine (concurrency, dedupe, countdowns, state)
                           |- streamdeck-input (enigo key/mouse worker)
                           `- streamdeck-script (Python / PowerShell / sh-bash)
```

### Discovery and transport

- mDNS/DNS-SD (`mdns-sd`) advertises `_streamdeck._udp.local`.
- Instance label: `<name> [<id8>]`; TXT keys include `id`, `name`, `proto`,
  `pv`, `fp`, `pair`, `os`. Server identity is a stable UUID + self-signed TLS
  cert; clients pin the certificate fingerprint.
- QUIC v1 (`quinn` + `rustls`/`ring` + `rcgen`) on **UDP 41920** by default;
  mDNS uses UDP 5353. There is no TCP listener.
- Keepalive 5 s, idle timeout 15 s. Control and event streams are separate
  streams on one connection.
- Pairing: six-digit PIN (rotating and/or fixed/per-device) plus approval on
  the PC (or auto-approve), issuing a 256-bit client token stored hashed on the
  server. Actions are IDs sent to the PC; the PC executes them.
- QR codes on the pairing page encode the rotating pairing PIN. They are not a
  replacement for server identity/pinning; the scanned server ID is checked
  against the selected server.

### Server state/data

- Config: TOML, default `config/server.toml`; schema documented in
  [docs/configuration.md](docs/configuration.md). Example shipped config is
  `config/server.example.toml` (no demo actions/scripts).
- Data directory: `--data-dir`, `STREAMDECK_DATA_DIR`, or OS app data dir
  (`directories::ProjectDirs`). Installed Windows layout uses
  `%LOCALAPPDATA%\StreamDeck\data` (shortcut passes `--data-dir`). macOS data
  goes to `~/Library/Application Support/StreamDeck`.
- Data includes `identity.json`, `tls/`, `paired_clients.json`,
  `shared_profiles.json`, device access/PIN data, logs and script logs.
- Server log (installed Windows): `%LOCALAPPDATA%\StreamDeck\data\logs\server.log`.
- Shared profiles/custom actions are server-authoritative, revisioned and
  broadcast live to all clients. A fresh server seeds one empty **Home** profile
  with a **5 × 3** layout. If a client has older cached pages/actions, it gets a
  one-time import offer (Import old pages / Keep clean Home).
- Script source for app-authored actions is stored in shared state and
  materialized in a managed data folder by the server.

## Repository map

| Path | Purpose |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | Rust workspace, pinned Rust 1.98.1 (MSRV 1.95), root lints. Default members exclude Tauri shell. |
| `crates/streamdeck-protocol` | Shared wire/profile/discovery types, validation, protocol v7. No I/O. |
| `crates/streamdeck-discovery` | mDNS advertise/browse/verify. |
| `crates/streamdeck-transport` | TLS identity, pinned QUIC endpoints, framing. |
| `crates/streamdeck-input` | Typed macro/key DSL and serialized enigo worker. |
| `crates/streamdeck-script` | Script registry, preflight, process-tree-safe runner. |
| `crates/streamdeck-engine` | Action catalog, execution, concurrency, state. |
| `crates/streamdeck-update` | Release lookup, version compare, PowerShell helper; shared by updater/installers. |
| `crates/streamdeck-client-core` | Discovery cache, connection supervisor/backoff, profiles cache, state projection. |
| `apps/server` | `streamdeck-server` binary: config, mDNS, QUIC, auth/session, engine wiring, OS integration, installer/data. |
| `apps/server-app` | `streamdeck-server-app` native egui/eframe control center + tray; `macos/Info.plist`; assets. |
| `apps/client/src` | Angular 22 standalone UI: connection/pairing, deck, profiles, action builder, settings. |
| `apps/client/src-tauri` | Tauri shell, typed IPC commands/events/DTOs, capabilities, desktop/Android glue; `gen/android` is tracked. |
| `apps/client/src-tauri/android-overlay` | Source-of-truth Android manifest/MainActivity overlay (permissions, MulticastLock, keep-awake). |
| `apps/client/src-tauri/gen/android/app/proguard-rules.pro` | Release R8 rules. **Must keep ML Kit `ComponentRegistrar` constructors** (see gotchas). |
| `apps/server/assets` | Server icons (`.ico`, `.icns`, PNGs). |
| `config/server.example.toml` | Annotated config; default `5 × 3` Home is seeded in code, not this file. |
| `config/profiles/starter.json` | Empty 15/32/40 layout presets. |
| `scripts/` | Server script root; currently only README (demo scripts live in server test fixtures). |
| `docs/` | Architecture, protocol, configuration, workspace, server-app, macos, android setup, device validation, roadmap, release notes. |
| `.github/workflows/ci.yml` | Pull-request/push CI: rustfmt, Rust core tests on Ubuntu/Windows/macOS, Angular tests + production build. |
| `.github/workflows/release-macos.yml` | Manual macOS universal client + server release build (GitHub Actions). |
| `.github/workflows/release-windows.yml` | Manual Windows x64 client (portable + NSIS) and server (CLI + GUI) build/upload (GitHub Actions). |
| `tools/` | Icon generation, Windows client install helpers. |
| `target/` (ignored) | Build output, local release staging (`target/release-assets/vX`), logs/evidence. Not source. |

## Client/UI facts worth knowing

- Angular standalone, zoneless, signals; typed IPC via tauri-specta. Generated
  bindings live under `apps/client/src/app/core/api/bindings.ts`.
- Main routes/pages: server picker, connecting/reconnecting/error, pairing,
  deck, profiles (incl. profile editor/key chooser), settings; route selection
  is derived from connection state in `core/state/navigation.ts`.
- Deck supports folders (Back always slot 0; Home at slot 1 for depth > 1),
  drag/drop profile editor, key editor, in-app action builder, inline scripts,
  hotkey recorder, installed-app picker with icons, OS actions, per-key
  feedback/countdowns, shared profile sync.
- Editor defaults follow the connected server's platform via
  `ClientStore.serverPlatform` (script language, launch target, shortcuts and
  Cmd/Meta labels). **Both `ActionBuilder` instances in the profile editor must
  receive `[platform]="serverPlatform()"`**; the component's default `null`
  intentionally keeps Windows-compatible defaults, so a missing binding is
  silent. The page-level regression test is in `profile-editor-page.spec.ts`.
- macOS installed-app entries use the direct `.app` path with no args. The
  server scans the three standard roots to three directory levels, follows no
  symlinks, skips hidden folders and never descends into bundles. The picker
  also recognises v0.4.29's saved `/usr/bin/open -a <bundle>` form as current.
- Startup single-PC auto-connect is one-shot per app session. **Refresh on the
  PC picker only reloads discovery; it does not select/reconnect.** After an
  explicit disconnect or Back to PCs, the user must tap the PC card.
- Android update hints: native side checks GitHub; the server version can also
  trigger an update hint (`NativeBridge.applyServerUpdateHint`). Do not detach
  the injected Java bridge method from its receiver
  (`bridge.applyUpdateHint(...)`, not `const f = bridge.applyUpdateHint`).
  Full update flow was validated on Android (v0.4.23 -> v0.4.24).
- Android keeps the screen awake while deck is visible
  (`FLAG_KEEP_SCREEN_ON`), releases multicast lock on pause and reacquires on
  resume. Android 17+ needs `ACCESS_LOCAL_NETWORK`/Nearby devices permission.
- Mobile layout: portrait grid preserves `cols / rows` aspect ratio and is
  centered via a `(orientation: portrait) and (pointer: coarse)` CSS rule. This
  prevents a 5 × 3 clean Home from stretching into huge tall keys. Phone
  landscape transposes the grid. Header padding reserves room for 5 action
  icons (update + ping + fullscreen + settings + disconnect).
- Import offer banner wraps via flex-wrap and stacks full-width buttons below
  the text on <=560px screens.
- Fullscreen: new window icon in deck header enters native fullscreen, hides the
  entire header, removes grid width cap; a floating eye button (or Esc) restores
  header/exits fullscreen. Tauri permission `core:window:allow-set-fullscreen`
  is in `src-tauri/capabilities/default.json`; state lives in `deck-page.ts`.
- Fonts/icons: lucide subset in `core/ui/icon-nodes.generated.ts`; no
  `maximize`/`minimize` icon — fullscreen uses `app-window`, restore uses `eye`.

## Platform install layouts

### Windows

- Server app installed to `%LOCALAPPDATA%\StreamDeck\Server` as
  `streamdeck-server.exe` (GUI) plus `streamdeck-server-cli.exe`, `server.ico`,
  `server.toml`.
- Installed server data: `%LOCALAPPDATA%\StreamDeck\data`; scripts:
  `%LOCALAPPDATA%\StreamDeck\scripts`.
- Client installed to `%LOCALAPPDATA%\StreamDeck\Client\streamdeck-client.exe`.
- Server `--install` creates Desktop / Start Menu / Startup shortcuts and an
  Uninstall registry entry (HKCU), then starts the app. `--uninstall` keeps
  data unless `--purge-data`. Existing install/config/data are kept on update.
- Windows installer is **per-user**. Run it as the Windows account that should
  get the app/shortcuts (don't elevate with a different admin account and expect
  shortcuts in the original user's profile).
- Server and client update themselves in-app from GitHub latest-release assets.
- Windows Firewall: allow inbound UDP 41920 (QUIC) and UDP 5353 (mDNS) on
  Private networks.

### macOS

- Client DMG: `StreamDeck-<ver>-macos-universal.dmg` -> `StreamDeck.app`.
- Server DMG: `StreamDeck-Server-App-<ver>-macos-universal.dmg` -> contains
  `StreamDeck Server.app`, `StreamDeck Server CLI`, `/Applications` symlink and
  README. Bundle config is `Contents/MacOS/server.toml`, scripts root is
  `Contents/scripts`, icon is `Contents/Resources/server.icns`, Info.plist from
  `apps/server-app/macos/Info.plist`.
- Runtime data: `~/Library/Application Support/StreamDeck`.
- Self-signed only; first launch needs right-click -> Open; server needs
  Accessibility permission for input injection, Local Network, and Apple Events
  (usage strings in Info.plist). See [docs/macos.md](docs/macos.md).
- **Never attempt to build macOS app/DMG on Windows.** Only the GitHub Actions
  macOS workflow works (Tauri/Rust macOS bundles cannot be cross-built here).

### Android

- APK: `StreamDeck-<ver>-android.apk` (arm64, signed with the Android debug
  keystore). Debug build: `npm run android:apk:debug`.
- Local phone in this workspace is reachable via wireless ADB; port changes.
  Find it with `adb mdns services` (`adb-R5CY42DCQAX-mhzaji _adb-tls-connect...`),
  then `adb connect <ip>:<port>` and use `-s <serial>` on later commands.
  ADB path on the Windows host:
  `%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe`.
- The app can update itself through the deck download icon; local sync previously
  also used `adb install -r`. Don't interrupt it while the user is editing a key
  (unsaved editor state is lost on reinstall).

## Build, test, release

### Toolchain on this Windows workspace

- Rust: `rust-toolchain.toml` pins 1.98.1 (MSRV 1.95).
- Node/npm are installed under
  `C:\Users\devtips\AppData\Local\Author Software\nvm\installs\v26.10.0`
  (`node.exe`, `node_modules\npm\bin\npm-cli.js`) in this workspace; otherwise
  use `npm`/`node` from PATH.
- Android SDK: `%LOCALAPPDATA%\Android\Sdk`; build-tools 36.0.0; JDK at
  `C:\Program Files\Android\Android Studio\jbr`; debug keystore
  `%USERPROFILE%\.android\debug.keystore` (alias `androiddebugkey`, store/key
  password `android` — local debug signing only).

### Common commands

```powershell
# Rust foundation / server
cargo test -p streamdeck-protocol
cargo test --workspace --exclude streamdeck-client
cargo run -p streamdeck-server -- --config config/server.example.toml --check
cargo run -p streamdeck-server -- --config config/server.example.toml

# Frontend
cd apps/client
npm ci                       # or npm install
npm run build                # Angular production build
npm run test:ci              # Vitest/Angular tests (watch=false)
npm run tauri dev            # desktop shell (Angular dev server on :4200)
npm run tauri build -- --bundles nsis     # Windows client exe + installer
npm run android:apk          # signed release APK build (output under gen/android)

# Server release binaries
cargo build --release -p streamdeck-server -p streamdeck-server-app
```

`.github/workflows/ci.yml` runs on pull requests and pushes to `main`. On Linux
it tests the workspace excluding the Tauri shell and `streamdeck-server-app`
(avoids installing the full X11/GL stack for egui); Windows and macOS test every
default member except the Tauri shell. The Angular job runs `test:ci` and the
production build. The macOS loopback launch regression test uses `cmd /C` on
Windows and `/bin/sh -c` elsewhere so the suite is portable.

Android signing after `npm run android:apk`:

```powershell
$bt = "$env:LOCALAPPDATA\Android\Sdk\build-tools\36.0.0"
$env:JAVA_HOME = 'C:\Program Files\Android\Android Studio\jbr'
& "$bt\zipalign.exe" -p -f 4 `
  'apps\client\src-tauri\gen\android\app\build\outputs\apk\universal\release\app-universal-release-unsigned.apk' `
  'target\android-aligned.apk'
& "$bt\apksigner.bat" sign --ks "$env:USERPROFILE\.android\debug.keystore" `
  --ks-pass pass:android --key-pass pass:android --key-alias androiddebugkey `
  --out 'target\final-android.apk' 'target\android-aligned.apk'
```

### macOS GitHub Actions workflow

`.github/workflows/release-macos.yml` is the only supported macOS build path.
It is manually dispatched with an existing release tag:

```text
POST /repos/AnassAzeroual/StreamDeckv2/actions/workflows/release-macos.yml/dispatches
{"ref":"main","inputs":{"tag":"v0.4.31"}}
```

It runs on `macos-15-intel` (the arm64 `macos-latest`/`macos-15` pools were
unavailable; Intel can still cross-build arm64). Jobs:

1. `preflight` (ubuntu-latest) checks the release for
   `StreamDeck-<ver>-macos-universal.dmg` and
   `StreamDeck-Server-App-<ver>-macos-universal.dmg`; existing assets skip the
   corresponding job. This makes reruns partial/idempotent.
2. `client`: build universal `.app` only
   (`npm run tauri build -- --target universal-apple-darwin --bundles app`),
   resolve its executable from `CFBundleExecutable` via plutil, verify both
   `lipo -archs` contain `x86_64 arm64`, then create a plain UDZO DMG with
   `hdiutil create -srcfolder` (do not use Tauri's flaky `bundle_dmg.sh`).
3. `server`: build `streamdeck-server-app` and `streamdeck-server` for both
   targets, `lipo` into one universal app binary and CLI, create the `.app`
   bundle with Info.plist/icon/config/scripts, stable codesign
   `streamdeck-server --check` against the bundled config, make and verify a
   DMG with `hdiutil`, verify the mounted DMG architectures/Info.

Both jobs upload their DMG + `.sha256` (plus workflow artifacts) and attach
them to the release. `actions/upload-artifact` names are
`streamdeck-macos-client-<tag>` / `streamdeck-macos-server-<tag>`.

### Version/release procedure (used through v0.4.31)

1. Bump `0.4.x` consistently in:
   `Cargo.toml` (`[workspace.package] version`), `Cargo.lock` (via cargo),
   `apps/client/package.json`, `apps/client/package-lock.json` (top two
   entries), `apps/client/src-tauri/tauri.conf.json`, and the macOS workflow
   default/example tag. Add `docs/release-vX.md` and update README + status.
2. Build Windows server/CLI/app, Windows client (NSIS), Android APK; sign APK
   with the debug keystore. Stage release copies under
   `target/release-assets/vX/` with `SHA256SUMS.txt` (Windows assets only;
   macOS has per-DMG `.sha256`).
   `release-windows.yml` now builds and uploads the four Windows assets from
   the tag on a native `windows-latest` runner.
3. Commit, push `main`, create annotated tag `vX`, push tag.
4. Create GitHub release for the tag using the release script (ad-hoc Node
   scripts live in ignored `target/create-release-*.mjs`, using a GitHub token
   obtained via `git credential fill`; never print tokens) and upload Windows/
   Android assets + `SHA256SUMS.txt`.
5. Dispatch `release-macos.yml` with `tag=vX`, wait for preflight/client/server
   jobs to succeed; fetch job logs, `lipo -archs`, DMG `.sha256`s to verify.
6. Update `docs/release-vX.md` with verification/checksums; commit, move tag to
   final source commit if docs/CI fixes landed after the first tag push
   (`git tag -f -a vX ...`, `git push --force origin vX`), patch the release
   body with the final notes.
7. Optional local sync: Windows server app/CLI and client use their in-app
   update buttons; Android uses its update icon or `adb install -r`.

### Release assets at v0.4.29

Ten assets: `SHA256SUMS.txt`; Android APK; Windows client portable + NSIS
client setup + server CLI + server app; macOS client DMG + `.sha256`; macOS
server app DMG + `.sha256`. v0.4.29 macOS checksums:

```text
b20f7ccad318c95c1bcbdcfe428bf78c7fc55ea5b29c76928a3e9ce62bacede2  StreamDeck-0.4.29-macos-universal.dmg
08f2f4543276cb851e2977c0f4e84129d81eb4a2ffc4472775cad3655cad753d  StreamDeck-Server-App-0.4.29-macos-universal.dmg
```

The final v0.4.29 tag points at `931664a` (docs/CI verification included);
the release body is generated from `docs/release-v0.4.29.md`.

### Release assets at v0.4.30

The same ten-asset layout. Release checksum file contains the Android APK and
four Windows assets; each macOS DMG has its own `.sha256` sidecar. Successful
builds: CI `51670326088`, macOS `51668792319`, Windows `51668796553`.

- Android APK is arm64, versionName 0.4.30, versionCode 4030, signed with a
  new debug certificate
  `c8b3c8609805e558bc998a0572da0bc5bc45e792a21b14e0135dc49bd159d7aa`.
  The previous key (`d3485597…`) was unavailable, so Android installs require
  uninstall/reinstall once. Keep `~/.android/debug.keystore` for future updates.

The final v0.4.30 tag points at the final docs commit; the release body is
generated from `docs/release-v0.4.30.md`.

### Release assets at v0.4.31

Ten assets: the standard Windows/Android/macOS set. Android uses the same debug
signing key as v0.4.30 (versionCode 4031); Windows and Android hashes are in
`SHA256SUMS.txt`; each macOS DMG has its own `.sha256`. macOS client and server
are universal, self-signed with `StreamDeck Local Code Signing`, and their
designated requirements use certificate root
`ea2d6eee622a4668af3691e773237e1ee7a613e5`. Successful runs: CI
`51768819789` (rerun after runner acquisition), macOS `51768826233`, Windows
`51768829913`. See `docs/release-v0.4.31.md` for checksums and verification.

### Release assets at v0.4.32

Ten assets in the standard layout. Android is versionCode 4032, signed with the
same debug certificate `c8b3c860…` as v0.4.30+; `SHA256SUMS.txt` contains the
Android + Windows hashes; each macOS DMG has its own `.sha256`.

- CI `51797619256` (success, final commit), Windows `51797627364` (success),
  macOS client `51797623654` (success), and the macOS server-only follow-up
  `51800596737` (success; run after deleting the pre-fix draft server DMG
  because the workflow preflight skips an already-existing same-name asset).
- Both macOS DMGs: universal, version 0.4.32, `StreamDeck Local Code Signing`,
  certificate root `ea2d6eee622a4668af3691e773237e1ee7a613e5`.
- Final checksums, asset digests and verification details:
  `docs/release-v0.4.32.md`.

## Recent fixes and invariants (do not regress)

- **v0.4.32 — rolling protocol compatibility + independent updates.**
  `SUPPORTED_PROTOCOL_VERSIONS=[6,7]`; server/client offer both ALPNs and use
  the negotiated version for Hello. `ServerReply/ServerEvent/ProfilesState::
  for_protocol` strips `repeat_after_ms` and `stopped` for v6. The engine's
  `execute_for_protocol` treats a repeat action as one-shot for v6; legacy
  saves preserve repeats. mDNS publishes a separate v6 alias via
  `Advertiser::start_with_supported_protocols` because v0.4.30 compares `pv`
  exactly. `ClientUpdate` now starts in the app shell, with picker banner and
  protocol-mismatch update cards. The rolling window is max 3: future v8 must
  support8,7,6; update path must stay independent of protocol compatibility.
- **v0.4.31 — repeating actions (protocol v7).** `CustomAction.repeat_after_ms`
  (minimum 100 ms) makes a momentary/drop action repeat after each fully
  successful run, waiting with the normal `ActionCountdown` (Number style).
  Pressing the active repeat action again returns the new
  `ExecuteDisposition::Stopped`, cancels its active script/countdown and starts
  nothing else. Timeout/failure stops repeating. Toggle feedback, other
  concurrency policies and folder actions are rejected. A repeat run is one
  admitted run (so `running` remains true through the countdown) and does not
  resume after a server restart. Client-core clears the stop request's pending
  entry without a flash. Protocol v7 was initially a hard cutover; v0.4.32
  restored the v6 compatibility window.
- **v0.4.31 — stable macOS code-signing identity.** The macOS CI and local
  install helper sign both bundles with the persistent self-signed
  `StreamDeck Local Code Signing` certificate (SHA-1
  `EA2D6EEE622A4668AF3691E773237E1EE7A613E5`, imported by SHA-1 fingerprint).
  The stable designated requirement is
  `certificate root = H"ea2d6eee622a4668af3691e773237e1ee7a613e5"`, not a
  cdhash, so Accessibility/Local Network grants given to this identity should
  persist across future releases. Releases through v0.4.30 used ad-hoc signing
  and require a one-time reset/re-enable. The CI secrets are
  `MACOS_SIGNING_CERTIFICATE` (base64 PKCS#12) and
  `MACOS_SIGNING_CERTIFICATE_PASSWORD`; the private key/p12 stays under
  ignored `target/codesigning/`. Do not commit them or replace them with a
  different certificate without warning users. This is still not notarized or
  Developer ID signed. A push-only CI job (`macos-signing`) imports the same
  identity and signs/verifies a probe binary on every main push; fork PRs skip
  because they cannot read repository secrets.
- **v0.4.31 — server-reported script language availability.**
  `ServerInfo.available_script_languages: Option<Vec<ScriptLanguage>>` lists the
  interpreters that resolve on the server (honoring `runner.interpreters`
  overrides). It is additive and optional: missing means an older server
  (clients keep the legacy fixed list); `Some([])` means explicitly none.
  Tauri snapshots carry it in `connection.availableScriptLanguages`; the
  ActionBuilder shows unavailable languages as disabled "(not installed)"
  options, defaults new script steps to an installed language, and blocks
  creating a Script step when the server reports no interpreter. It probes at
  server startup. Regression tests cover server resolution, protocol round-trip,
  store propagation, defaults, and disabled options.
- **v0.4.24 — Android long-idle reconnect.** After a long freeze, a Hello RPC
  timeout was classified fatal and ended the supervisor. `perform_hello()` now
  returns `HelloOutcome::Retry` for transient RPC failures; `authenticate()`
  calls the bounded reconnect backoff (`retry_delay`, capped around 5 s) and
  returns `SessionStep::Reconnect(delay)`. Explicit server/protocol errors stay
  fatal. Regression test:
  `transient_hello_failure_schedules_a_reconnect_instead_of_stopping` in
  `crates/streamdeck-client-core/src/supervisor.rs`.
- **v0.4.25 — fullscreen/header toggle** (see client facts above). Capability
  permission and restore button must stay.
- **v0.4.26 — fresh Windows server install.** `install_impl` must create the
  base/app/**scripts** directories **before** generating/validating the default
  config, because validation canonicalizes `../scripts`. Without it, a clean
  user profile (KOCO) fails with "invalid script root ... scripts: file not
  found", creating no shortcuts and never starting. `copy_configured_scripts()`
  must copy into a pre-created empty scripts root. Tests in
  `apps/server/src/install/windows.rs`.
- **v0.4.27 — mobile layout/import banner/header spacing.** The QR workaround in
  that release (omitting the format list) was **wrong** and reverted in
  v0.4.28. Layout fixes remain: portrait grid aspect ratio, banner wrap, header
  right padding (`238px` at <=760 and phone landscape; `206px` at <=560) for
  5 action icons.
- **v0.4.28 — Android QR scanner crash.** The real cause was R8 removing the
  no-argument constructors of ML Kit's manifest-discovered
  `ComponentRegistrar`s. `MlKitContext.get(SharedPrefManager.class)` returned
  null; `InputImage.fromMediaImage()` threw `NullPointerException` on the first
  camera frame. Fixed in
  `apps/client/src-tauri/gen/android/app/proguard-rules.pro`:

  ```proguard
  -keep class * implements com.google.firebase.components.ComponentRegistrar {
    <init>();
  }
  ```

  Do not remove/alter this rule. The client keeps the original
  `formats: [scanner.Format.QRCode]`; the scanner format was never the cause.
- **v0.4.29 — macOS universal client + server.** Workflow builds both universal
  DMGs. `MediaStop` maps to `Key::MediaPlayPause` on macOS because enigo's
  macOS `Key` enum has no `MediaStop`; test assertions are cfg-gated for macOS.
  macOS client `.app` binary is `Contents/MacOS/streamdeck-client` (read
  `CFBundleExecutable` rather than assuming `StreamDeck`).
- **v0.4.30 — macOS parity follow-up.**
  Pass `serverPlatform()` into both profile-editor `ActionBuilder` instances.
  macOS app entries now use direct `.app` paths, discovery recurses into nested
  standard app folders (depth 3), and legacy app-picker targets stay marked
  current. macOS `osascript` system steps are awaited up to 15 seconds and
  cancelled with the run token; an unfinished permission prompt is a retryable
  failure, **not** an early success. Generic AppleScript errors must not claim
  a permission problem. Manual TCC checks are listed in `docs/macos.md`;
  automated tests cannot grant/revoke privacy permissions.
- **Per-platform updates.** Windows keeps the PowerShell installer. macOS uses
  `/usr/bin/curl` for the GitHub latest-release redirect and DMG download,
  `/usr/bin/shasum` for the `.dmg.sha256` sidecar, `/usr/bin/hdiutil` to verify
  and mount, `/usr/bin/ditto` to stage, and `/usr/bin/open` to relaunch after a
  detached helper waits for the old process to exit. The server update
  preserves bundled `Contents/MacOS/server.toml` and `Contents/scripts` and
  relaunches with the current config/data paths. Builder/installed-app
  copies are checked for the expected bundle ID and version before replacement.
  Ad-hoc signature updates can leave a stale Accessibility record, so remove
  and re-add the app or reset its Accessibility grant before enabling it again.

## Known gotchas / operational cautions

- **Never run Windows switch-user tests from automation.** A previous
  automation test signed out devtips and left Windows auto-logging into KOCO
  after reboot. Auto-login/password/credential code was removed; signed-in
  session switching (`tscon`/helper) is the only supported path. See the
  README/status table and `docs/angular-migration-audit.md`.
- **Do not use Tauri's macOS DMG packager in CI** (`--bundles dmg` or
  `app,dmg`): it was flaky (`bundle_dmg.sh`, busy disk4, and it deletes the app).
  Build `--bundles app`, verify the `.app`, then create a plain DMG with
  `hdiutil`. The final workflow is v0.4.29's; cache-on-failure is enabled for
  Rust builds.
- macOS `macos-latest`/`macos-15` hosts queued/cancelled for this repo during
  v0.4.29; `macos-15-intel` worked. Build time on Intel is long (~30 min cold).
  Preflight skips already uploaded macOS assets, so after one job succeeds only
  the other rebuilds.
- The Mac artifacts are **ad-hoc signed**, not Developer ID signed/notarized.
  First launch is right-click -> Open; server needs Accessibility for input
  injection and Local Network permission. Physical Mac runtime validation is
  still recommended (CI verifies build/package/sign structure, not TCC input).
  The release workflow uses repository secrets `MACOS_SIGNING_CERTIFICATE`
  (base64 PKCS#12) and `MACOS_SIGNING_CERTIFICATE_PASSWORD`; the imported
  self-signed certificate fingerprint is `EA2D6EEE622A4668AF3691E773237E1EE7A613E5`.
  Signing by that SHA-1 fingerprint produces the stable requirement
  `certificate root = H"ea2d6eee622a4668af3691e773237e1ee7a613e5"` (no cdhash),
  so TCC grants persist across releases signed with the same certificate.
- Runtime `target/` contains local evidence/logs and ad-hoc release scripts; do
  not commit it. At the v0.4.29 checkpoint the repo also had untracked
  `.claude/`, `backup/`, and a phone screenshot; they are not source.
- Server scripts run with user privileges; only pair trusted devices and import
  trusted profile bundles. Tokens are bearer credentials and stored as hashes
  server-side; server config/pairing data are sensitive.
- The shipped example config has no demo actions/scripts; the old demo catalog
  lives under server test fixtures only.
- Server app data/config locations differ from the docs wording: the installed
  Windows layout is `%LOCALAPPDATA%\StreamDeck\{Server,data,scripts}`; portable
  runs use the explicit `--data-dir`/`STREAMDECK_DATA_DIR` or the OS
  `ProjectDirs` default.
- Unit/build tests do not validate OS input injection (Accessibility/UIPI/etc).
  On Windows, a normal app cannot input into elevated windows.

## Documentation map

| Document | Contents |
|---|---|
| [README.md](README.md) | High-level features, release table, quickstart, status matrix. |
| [docs/architecture.md](docs/architecture.md) | Full architecture, protocol/session flow, security, platform notes. |
| [docs/protocol.md](docs/protocol.md) | Wire v6 frames, auth, profile/custom-action schema, events, compatibility. |
| [docs/configuration.md](docs/configuration.md) | server.toml schema, CLI, scripts, data dirs, installer/ops. |
| [docs/workspace.md](docs/workspace.md) | Crate map/dependencies, conventions, build matrix. |
| [docs/server-app.md](docs/server-app.md) | Native control-center pages, tray, pairing approval, per-device PINs. |
| [docs/macos.md](docs/macos.md) | Mac support matrix, install, permissions, key mapping note. |
| [docs/android-setup.md](docs/android-setup.md) | Android toolchain, build and verification. |
| [docs/device-validation.md](docs/device-validation.md) | Validation evidence/logs for phone+Windows, latest device checks. |
| [docs/release-v0.4.32.md](docs/release-v0.4.32.md) | Latest release notes: rolling v6/v7 compatibility, independent updates, protocol-update UI. |
| [docs/release-v0.4.31.md](docs/release-v0.4.31.md) | Prior release notes: repeating actions, script availability, protocol v7, stable signing. |
| [docs/release-v0.4.30.md](docs/release-v0.4.30.md) | Prior macOS parity, native updater and CI release notes. |
| [docs/release-v0.4.29.md](docs/release-v0.4.29.md) | Prior macOS universal client/server release notes. |
| [docs/release-v0.4.28.md](docs/release-v0.4.28.md) | QR crash root cause/fix (ML Kit/R8). |
| [docs/release-v0.4.27.md](docs/release-v0.4.27.md) | Mobile layout fixes + QR correction. |
| [docs/release-v0.4.26.md](docs/release-v0.4.26.md) | Fresh-profile server installer fix. |
| [docs/roadmap.md](docs/roadmap.md) | Remaining work/acceptance criteria. |

## Current known limitations (as of v0.4.32)

- Not notarized/Developer ID signed on macOS; no Apple credentials configured.
  The self-signed persistent identity is only a TCC stability measure, not
  Gatekeeper trust. Its permission persistence still needs a physical update
  check after the next certified release.
- No prebuilt Linux artifact; Linux source support is not device-validated.
- Android v0.4.30 and newer use the same new debug signing key; an install from
  v0.4.27–v0.4.29 needs one uninstall/reinstall.
- Repeating actions are process-lifetime only; a server restart does not resume
  them. The current build speaks v6, v7 and v8; v6 clients treat repeat actions
  as one-shot, and v7 clients cannot decode the v8 animation preset (stripped
  from their view; server-owned animation choices are preserved on save).
- Two-PC / DHCP change / Wi-Fi roam soak and long Android Doze behavior are not
  fully device-validated; the long-idle reconnect retry fix is unit-tested.
- Barcode/QR pairing uses the rotating six-digit PIN flow; QR/PAKE hardening,
  token encryption at rest and other roadmap Phase 5 hardening remain planned.
- macOS input/accessibility and Apple Events behavior needs physical Mac
  validation. The manual checklist is in `docs/macos.md`; CI verifies tests plus
  universal build/package/sign structure, not TCC consent or real input.
- The native server app uses the startup input-health snapshot: when macOS
  reports Accessibility-permission denial, it opens System Settings directly
  on the Accessibility permission page once per launch (never in UI-capture
  mode), brings System Settings to the foreground, and shows a toast. On
  macOS 27+ that page is labelled **Device Control and Data Access** and lists
  each app with a switch. A newly logged engine `run failed` message naming the
  Accessibility/input-permission failure also reopens the page automatically,
  so a failed Lock/hotkey action triggers the same guidance. It does not
  change the permission itself.
