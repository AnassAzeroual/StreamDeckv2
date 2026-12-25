# StreamDeck v2 — Step-by-Step Build Roadmap

This is the implementation and validation sequence from the current working base
to a reliable, fully validated cross-platform release. Each phase has concrete
deliverables, acceptance checks, and exit criteria. Architecture invariants live
in [architecture.md](./architecture.md); wire/profile contracts in
[protocol.md](./protocol.md); configuration in [configuration.md](./configuration.md).

Status legend: `[x]` done in this repository, `[~]` in progress/scaffold,
`[ ]` planned.

> **UI update (2026-12-19):** the frontend was migrated from React 19 + Vite to
> **Angular 22.3.4** in `apps/client/src` (Tauri shell, Rust core, server and
> protocol unchanged). Historical phase notes below that mention React/Vite
> describe the pre-migration implementation. See
> [angular-migration-audit.md](./angular-migration-audit.md) for the updated
> architecture, parity checklist and validation log.

---

## Phase 0 — Architecture and workspace foundation (this deliverable)

**Goal:** a coherent, typed foundation and executable specifications that a team
can build on without re-deciding fundamentals.

- [x] Architecture, protocol, configuration, workspace, roadmap, ADRs, and
      research notes.
- [x] Cargo workspace with 7 shared crates + server app + Tauri client app,
      pinned toolchain/MSRV, lints, shared dependencies, release profile.
- [x] `streamdeck-protocol`: IDs, validated names, icons, action catalog/state,
      request/reply/event frames, framing codec, discovery TXT, naming helpers,
      profile bundle schema, validation; protocol v2 shared-profile messages;
      protocol v3 custom actions/inline scripts (`CustomAction`,
      `CustomActionStep`, save/delete RPCs, `catalog_changed`, bundle
      `custom_actions`); protocol v4 wait countdowns (`ActionCountdown`,
      countdowns in snapshots); protocol v5 folder steps, v6 live PC rename, v7 repeat actions; 52+1 tests.
- [x] Example server config/scripts/profile bundle (checked against validation).
- [x] Client project structure and dependencies; Tauri v2 + React/Vite skeleton.
- [x] Research: verified APIs and pitfalls for mdns-sd, quinn/rustls/rcgen,
      enigo, process-wrap, Tauri Android, tauri-specta.

**Exit:** `cargo test -p streamdeck-protocol` passes; workspace manifests resolve;
all architecture decisions have an owner and a testable contract.

---

## Phase 1 — Low-level execution & transport libraries

**Goal:** independently testable building blocks with no server/client coupling.

- [x] `streamdeck-input`: typed macro DSL, validation, enigo mapping, single
      worker thread, cancellation, health. 23 unit tests; no OS input injected.
- [x] `streamdeck-script`: registry, interpreter resolution, preflight checks,
      process-tree execution, bounded capture, timeout/cancel, run results;
      6 unit + 21 integration tests (Python/PowerShell/sh/timeout tree-kill/cancel/cap).
- [x] `streamdeck-discovery`: advertiser/browser/verify, TXT ↔ type, address
      merge, Wi-Fi-only filter; 12 tests + 2 ignored multicast loopback tests
      (pass with `--ignored --test-threads=1` on the dev host).
- [x] `streamdeck-transport`: identity load/generate, pinned QUIC endpoints,
      framing, loopback handshake/wrong-pin tests; client compiles without rcgen.
- [x] Resolve API contract mismatches across crates and update docs.

**Acceptance:**

1. `cargo test -p streamdeck-input -p streamdeck-script -p streamdeck-discovery -p streamdeck-transport`
   passes on Windows; Linux/macOS compile in CI.
2. Script timeout/cancel kills descendants; output caps prevent deadlock; path
   traversal and missing preflight checks fail with clear errors.
3. QUIC loopback connects with the pinned cert and rejects a mismatched
   fingerprint; frames round-trip; oversized/malformed frames are rejected.
4. mDNS advertiser/browser round-trips a service with TXT and resolves multiple
   servers keyed by ID.
5. On Linux, enigo default x11rb builds with `libxkbcommon`; macOS permission
   failure is surfaced (manual test); Windows probe passes.

**Risks:** mdns-sd loopback flakiness in CI (mark/time-bound); ring cross-compile
for Android (first tested in Phase 4); enigo Wayland limitations (documented).

---

## Phase 2 — Action engine and PC server (desktop end-to-end)

**Goal:** a PC server that discovers, pairs, authenticates, executes scripts/macros
and streams state.

- [x] Engine: action registry/config validation; state store + revision; dedupe;
      concurrency policies (`drop`, `queue`, `cancel_previous`, `parallel`);
      sequential steps/delays; toggle on success; cancellation; final state before
      `execution_finished`; event broadcast; wait countdown start/end and snapshot remaining; repeat-until-stopped with repeat countdown; 50 tests with fake/real executors.
- [x] Server config: TOML schema, defaults, `--check`, path/action/script
      validation, clean sample config (0 demo actions/scripts; the 16-action/9-script demo catalog lives under apps/server/tests/fixtures/demo/ for tests).
- [x] Identity/data: UUID, TLS cert/key/identity.txt, paired clients (hashed
      tokens), atomic writes, permissions.
- [x] Auth/pairing: PIN rotation/TTL/attempts, console approval/auto, token
      issue/verify, initial 10 s Hello timeout + interactive pairing window; mDNS
      `pair` TXT; 3 console-approval/loopback tests. Follow-up: optional fixed
      reusable PIN with lockout, pairing-disabled/open-access mode, client
      Remove pairing/re-pair, offline `--list-paired`/`--unpair` revocation.
- [x] QUIC sessions: accept loop, control/event streams, RequestFrame/ReplyFrame,
      Hello/Pair/Execute/Ping, initial snapshot + deltas/feedback, ServerShutdown,
      connection limits, idle/keepalive config.
- [x] Graceful shutdown; logging and per-run script logs; input worker health.
- [x] CLI: `--config`, `--data-dir`, `--check`, `--log-level`; startup summary.
      Follow-up: `--pairing`, `--pairing-pin`, `--pairing-approval`,
      `--list-paired`, `--unpair`.

**Acceptance / current status:**

1. [x] `streamdeck-server --check --config config/server.example.toml` exits 0 and
   reports actions/scripts/interpreter resolution; invalid config exits 2.
2. [x] Loopback QUIC client (real TLS identity, engine, script runner) pairs,
   authenticates, receives `hello_accepted` + `snapshot`, executes fixture scripts,
   observes final state → `execution_finished`, toggle-only-on-success, dedupe,
   reconnect/token persistence, and session replacement (`tests/loopback.rs`).
3. [x] Duplicate `Execute` with the same `RequestId` does not run twice; fresh IDs
   obey concurrency policies (engine tests + loopback).
4. [x] PIN validation/rotation/attempts, fixed-PIN lockout/reuse, wrong PIN,
   invalid token, pairing-disabled mode, console approval/denial/timeout,
   unknown/disabled/busy/queue errors are covered by unit/loopback/console tests.
   Remove/re-pair, fixed PIN, open access, and server-side unpair were validated
   on the S25 Ultra ([device-validation.md](./device-validation.md#follow-up-pairing-controls-2026-12-17)).
5. [x] Shutdown cancels runs, closes sessions, sends `ServerShutdown`, unregisters
   mDNS, and flushes logs (loopback + console e2e). Ctrl-C smoke is manual.
6. [~] LAN test: a real S25 Ultra discovered and controlled **two server
   instances** on this PC over Wi-Fi (firewall/Private profile, pairing, switch,
   reconnect). Two physically separate PCs and a DHCP/IP change remain pending.
7. [ ] mDNS advertise test is implemented but `#[ignore]` by default (multicast
   loopback); run with `cargo test -p streamdeck-server -- --ignored`.

**Risks:** console approval in non-interactive shells (use `pairing_approval =
"auto"` for tests); crypto API drift (pin versions, test vectors); pairing state
across test restarts (temp data dirs).

---

## Phase 3 — Client core and Tauri UI (desktop + Android-ready)

**Goal:** the full phone UX wired to real server behavior.

- [x] `client-core`: ProfileStore (local cache of shared profiles, presets,
      validation, export/import, atomic writes, 2 MiB cap);
      DiscoveryManager (merge/removal, fingerprint-change/incompatible flags,
      verify); ConnectionSupervisor (pin+token auth, Hello/Pair, RPC timeouts,
      idempotent execute, **shared-profile bootstrap/apply/broadcast and profile
      RPCs**, reconnect backoff, server switch, pairing store); StateProjection
      (offline/missing/pending/running/active/flash precedence); 46 tests.
- [x] Tauri shell: narrow DTOs, tauri-specta commands/events (23 commands, 7
      events), bindings export; identity/name; token/pinned-fingerprint storage in
      app data; profile file dialogs + fs; CSP/capabilities.
- [x] UI: server picker (live list, online/offline, incompatible/fingerprint
      warnings, switch/forget), pairing modal (PIN, waiting for PC approval,
      errors), deck grid (15/32/40/custom, S25 Ultra portrait, safe areas), live
      states and flashes, profile switcher/editor, import/export (dialogs + paste
      fallback), reconnect/offline banners, empty/error states.
- [x] Android overlay + `gen/android`: manifest permissions, `MainActivity` with
      MulticastLock + API 37 `ACCESS_LOCAL_NETWORK` runtime request/denial Toast;
      docs/android-setup; Android Rust targets installed; icon set generated.
- [x] Verify client against the real server: the **Android debug APK** ran the
      full flow on the S25 Ultra (discovery, pairing, execute, state/feedback,
      profiles export/import, multi-PC switch, reconnect, background/resume).
      `npm run build`, bindings export, and `cargo check -p streamdeck-client` are
      green. The **Windows desktop client** was later built/launched and driven
      over WebView2/CDP for the profile-sync pass (pair/connect, editor key add,
      live receive); its visual flows were screenshot-verified via PrintWindow.
- [x] Protocol v2 real-time shared profiles: server-authoritative set +
      active profile persisted in `shared_profiles.json`; live broadcast; client
      bootstrap/cache update; UI "synced live" copy; offline CLI
      `--import-profiles`; Windows↔Android key/active sync validated on device.
- [x] Protocol v3 app-authored actions + inline scripts: Stream Deck-style
      grouped Action list/Create templates (inline script, multi-action, hotkey,
      text, website, application, wait, close, multimedia, switch profile);
      in-app script editor and dynamic multi-step builder; live compile/catalog
      swap; one-file export/import with code; action delete; validated on
      Windows + Android (script run, live catalog sync, export→import→execute,
      multi-action, persisted restart). Config `[actions]` hot reload remains
      future work.
- [x] Protocol v4 on-key countdown: server `ActionCountdown` events + snapshot
      countdowns for Wait / Wait-before / config delays; key icon replaced by
      seconds remaining on Windows + Android; validated with a 5 s Wait action
      (5,4,3,2,1 then icon restored) and reconnect snapshot seeding.
- [x] Protocol v5 folders: Folder action opens an auto-created empty folder page
      with only a Back button (client-rendered, always present); nested folders,
      Edit folder to add keys, clean delete/cascade, root picker hides folder
      pages; validated on Windows + Android; export/import includes folder pages.

**Acceptance / current status:**

1. [x] Server protocol does the full pair → connect → execute → state/feedback →
   reconnect flow against a real loopback client, and the React UI was exercised
   live from the S25 Ultra against two real servers. The desktop Tauri window
   itself was not visually launched (phone UI validated instead).
2. [x] Profile tests cover store/cache validation, atomic writes, size caps,
   merge/replace, round-trip export/import, server shared-profile save/delete/
   activate/import/bootstrap, two-client broadcast, and offline mutation refusal;
   UI import/export and editor key add are validated; real-time Windows↔Android
   sync is validated on device/desktop.
3. [x] Client supervisor/state projection/reconnect logic is unit-tested (snapshot
   and delta ordering, revision handling, optimistic execute, stale-generation
   discard, backoff); live address-change behavior needs device/LAN testing.
4. [x] `npm run build` (tsc strict + Vite) and `cargo check -p streamdeck-client`
   pass; `src/bindings.ts` is generated and present.
5. [x] Android overlay + `gen/android` are generated with the permissions and
   MulticastLock code; an `aarch64` debug APK builds successfully (Rust NDK,
   ring/quinn/mdns-sd, Kotlin/Gradle, packaging), the native library is 16 KB
   page aligned, and the APK was validated on the S25 Ultra / Android 17
   ([device-validation.md](./device-validation.md)).

**Risks:** tauri-specta RC API/binding drift; Android content-URI file I/O
(dialog+fs) behavior; Tauri build time; client/server protocol mismatches (test
against real server, not just mocks).

---

## Phase 4 — Android build and S25 Ultra validation

**Goal:** a signed debug/release APK running on the target phone over real Wi-Fi.

- [x] Install Android Rust targets; run `tauri android init --ci`; generate
      `gen/android` (targetSdk 37); apply manifest/MainActivity overlay; generate
      icons from `assets/icon.png`; document env vars and build commands.
      (JDK/SDK/NDK env vars must be set per shell for future Gradle commands.)
- [x] Build debug APK for `aarch64`: `app-universal-debug.apk` (453.4 MB debug);
      `llvm-readelf` confirms 16 KB (`0x4000`) LOAD alignment.
- [x] Install on S25 Ultra (USB) and run it: `SM-S938B`, **Android 17 / API 37**.
      Full results and screenshots: [device-validation.md](./device-validation.md).
- [x] Validate on device: mDNS discovery + foreground MulticastLock; API 37
      `ACCESS_LOCAL_NETWORK` prompt, grant, denial Toast/guidance, re-grant; PIN
      pairing + token reconnect; Python/PowerShell scripts; preflight and script
      failure feedback; toggle active/inactive; 15 (3×5), 32 (4×8), 40 (5×8)
      grids; profile export/import (SAF + fs); two-server one-tap switch;
      reconnect after server loss; background/resume lock lifecycle; volume
      macros via enigo.
- [x] Pairing controls on device: fixed PIN (config + CLI override), no-PIN open
      access, **Remove pairing** → re-pair, server `--list-paired`/`--unpair
      <uuid>` → restart → old token rejected → PIN prompt, confirm dialogs, and
      the new **No PIN required** card state.
- [x] Profile sync on device/desktop: Windows-added key migrated to Android;
      Android-added key appeared live on Windows; Windows-added key appeared live
      on Android; shared active-profile switches synced both ways; server restart
      preserved the shared set (rev 8).
- [x] Action builder + inline scripts on device/desktop: created an inline Python
      script action in the Windows editor, saved, ran from Windows and Android,
      saw it appear live in Android's deck; exported the bundle (code included);
      imported into Streaming Rig and ran immediately; built and ran a
      multi-action (script + wait + script); deleted a custom action and verified
      catalog removal; restarted server and confirmed custom actions still run.
- [~] Remaining device checks: two physical PCs; DHCP/IP change and Wi-Fi
      drop/roam; 16 KB-page hardware (phone reports 4 KB pages); long soak/Doze;
      profile editor/custom layout save; multi-action/text macros. Touch targets,
      safe areas, edge-to-edge, keyboard handling, and back behavior looked good
      in the captured flows; screen-keep-on is not implemented.
- [ ] Release signing (keystore outside repo), AAB build, smoke test.

**Acceptance / current status:** Core matrix passes on the S25 Ultra running
Android 17: install/launch, permission prompt/grant/denial, MulticastLock
foreground lifecycle, mDNS discovery, PIN pairing + token reconnect, scripts,
toggles/feedback, preflight and script failure UX, 15/32/40 grids, profile
export/import, two-server switch, reconnect after server loss, and
background/resume. No app crash/ANR. Remaining: two physical PCs, DHCP/Wi-Fi
roam, long soak/Doze, release AAB/keystore, on-device editor/custom layout and
text macros. See [device-validation.md](./device-validation.md).

**Risks:** Windows→Android ring build/toolchain and Gradle/JVM DNS environment
(worked around and documented); Android 17 permission prompt now verified, but
OEM/OS updates can change wording/behavior; multicast behavior on other Wi-Fi
networks; background throttling/Doze; release signing not yet configured.

---

## Phase 5 — Hardening, security, and UX polish

- [ ] Pairing hardening: QR code (fingerprint + one-time code) and/or SPAKE2;
      PC approval verification; pairing audit log. Token encryption at rest
      (Android Keystore / DPAPI / Keychain).
- [ ] Client revocation/management (CLI or admin UI), per-client action scopes,
      optional rate limits per action.
- [ ] Script-controlled state hooks / OBS integration so toggle illumination can
      reflect real state; persisted action state option.
- [ ] Manual server add-by-IP/fingerprint + saved-server reconnect (AP isolation);
      discovery diagnostics; in-app logs export.
- [ ] Profile editor refinements (drag/reorder, duplicate, delete, custom theme,
      icon picker, validation messages); profile import preview/conflict UI;
      expected-revision/conflict handling for concurrent editors; offline edit
      queue/merge; optional per-client active-profile override.
- [ ] Server action-catalog hot reload (`catalog_changed`) so config action/script
      edits apply without restarting; today profile/key/custom-action changes sync
      live while config `[actions]`/`[[scripts]]` require a restart.
- [ ] Action-authoring hardening: Windows/local-only authoring or PC approval per
      action, audit log, signed/trusted bundles; test-run button and in-app action
      log viewer.
- [ ] Stream Deck parity: multi-action switch, random action/key logic,
      soundboard, timer/brightness/sleep/show-hide, custom image icons,
      press/hold/release/double-tap triggers, per-key parameters, plugin model.
- [ ] Performance: measure touch→execute and state→render latency; tune grid
      animation/re-render; keep control messages small; optional QUIC datagrams
      only if justified.
- [ ] Robustness: fuzz/property tests for frames and profiles; clock injection
      tests for PIN/dedupe; DoS/rate-limit tests; long-run soak.
- [ ] Accessibility: labels, contrast, large touch targets, screen-reader names.
- [ ] Linux Wayland decision (separate build or documented X11-only support);
      multi-monitor input verification; macOS TCC onboarding.

**Acceptance:** threat model reviewed and residual risks documented; import
fuzzing clean; first-pair MITM mitigation decided and tested; UX review on device.

---

## Phase 6 — Packaging, CI, and release

- [ ] CI (GitHub Actions or equivalent): rustfmt/clippy, workspace tests, protocol
      binding drift check, frontend lint/typecheck/build; optional Android build
      runner; cargo-deny/license check.
- [ ] Server packaging: Windows installer/firewall rule (Private UDP 41920/5353),
      macOS `.app`/notarization guidance, Linux `.deb`/AppImage + user unit.
- [ ] Android release signing, Play/enterprise distribution docs, versioning policy.
- [ ] README polish, screenshots, demo GIF, troubleshooting guide, changelog.
- [ ] Release checklist: protocol/profile version gates, migration test, rollback.

**Acceptance:** repeatable tagged release builds for all targets; upgrade from
v0.1 preserves pairings/profiles; docs cover install, firewall, permissions, and
recovery.

---

## Current implementation status

See [README.md](../README.md#delivery-status) for the quick table. Current
summary (2026-12-24):

- **Architecture, protocol, workspace, ADRs, research, config/profile samples:**
  implemented; shipped config and starter profiles are demo-free (the demo catalog lives only in apps/server/tests/fixtures/demo/ for tests).
- **Libraries:** protocol (52+1 tests), input (23), script (6 unit + 21
  integration), discovery (12 + 2 ignored loopback), transport (13 + doctest),
  engine (50) — the core suite passes on the current macOS host. The CI workflow
  runs it on Ubuntu, Windows and macOS; physical platform behavior still needs
  device validation.
- **Server:** config/`--check`, identity/TLS, mDNS, QUIC sessions, Hello/Pair/
  Execute/Ping, snapshot/deltas/feedback, dedupe, concurrency, console approval,
  script logs, shutdown, fixed/no-PIN pairing, remove/re-pair, offline
  `--list-paired`/`--unpair`, shared deck store (profiles + custom actions) +
  bootstrap/broadcast + `--import-profiles`, runtime custom-action compile and
  catalog broadcast, inline script execution, open-url/launch/switch-profile
  system steps — 80 unit + 11 QUIC loopback (+1 ignored) + 1 console e2e tests
  green; mDNS
  advertise test `#[ignore]` by default (passes with `--ignored` on the dev host).
- **Client:** `streamdeck-client-core` (48 tests), Tauri shell with 29 typed
  commands + 7 events and committed bindings, Angular 22 UI; `npm run build` and
  `cargo check -p streamdeck-client` green; Windows release exe built and driven
  for sync + action-builder tests.
- **Android:** `gen/android` generated (targetSdk 37) with manifest,
  `ACCESS_LOCAL_NETWORK` runtime request, and MulticastLock overlay. An
  **`aarch64` debug APK** built, installed, and **validated on a Galaxy S25 Ultra
  running Android 17** (`SM-S938B`, API 37): discovery, pairing, token reconnect,
  scripts, toggles/feedback, preflight/script errors, 15/32/40 grids, profile
  export/import, two-server switch, reconnect, background/resume, API 37
  permission grant/denial; follow-ups: fixed PIN, no-PIN open access, Remove
  pairing/re-pair, server-side unpair/token rejection, profile sync with Windows
  (migrated key + live key add + shared active switch + restart persistence),
  and protocol v3 action builder/inline scripts (created script key ran on PC
  from Windows and Android; imported bundle ran immediately; multi-action ran).
  Native library verified 16 KB-aligned. Details and screenshots:
  [device-validation.md](./device-validation.md).
- **Not yet validated:** two physically separate PCs; DHCP/IP change and Wi-Fi
  drop/roam; a 16 KB-page device; long soak/Doze; multi-action/text macros;
  press modes/plugin actions; config action-catalog hot reload; release
  signing/AAB; macOS TCC and physical input behavior.
- **Remaining phases:** Phase 4 leftovers (above), Phase 5 hardening (QR/PAKE,
  token protection, manual IP fallback, state hooks), Phase 6 packaging/CI.

---

## Test matrix (target)

| Scenario | Windows server | Linux server | macOS server | S25 Ultra |
|---|---|---|---|---|
| mDNS discover (same Wi-Fi) | required | required | required | required |
| Pair PIN + approval, reconnect token | required | required | required | required |
| Script (Python) + args/preflight | required | required | required | — |
| PowerShell script | required | optional (pwsh) | optional (pwsh) | — |
| Shell script | optional (Git Bash/WSL) | required | required | — |
| Macro keys/mouse | required | X11 required; Wayland documented | required (Accessibility) | — |
| Multi-action delays + fail-fast | required | required | required | — |
| Toggle active + success/error flash | required | required | required | required |
| Multiple clients + shared state | required | required | required | required |
| Multi-PC switching | required (two PCs/instances) | required | required | required |
| DHCP/IP change, Wi-Fi drop/resume | required | required | required | required |
| AP isolation/manual fallback | roadmap | roadmap | roadmap | roadmap |
| Permission denial (Android 17) | — | — | — | required |
| 16 KB page alignment | — | — | — | required |

## Definition of done for v1

1. All Phase 0–4 acceptance checks pass; Phase 5 security essentials (QR/PAKE or
   documented approval gate, token protection, revocation) decided/implemented.
2. S25 Ultra can discover, pair, switch between at least two PCs, run script and
   macro actions, display active/running/success/error states, and import/export
   all profiles.
3. Server survives script failures, timeouts, malformed input, duplicate requests,
   IP changes, and graceful shutdown without panic or stuck children.
4. No unauthenticated execution path; secrets absent from logs/mDNS/IPC/exports;
   scripts confined to configured roots; client cannot supply paths/args.
5. Docs match implementation; CI green; release artifacts reproducible.
