# StreamDeck v2 — Code Smell Remediation Plan

Baseline: `main` @ `bb85b20` (v0.4.5) · Analysis date: 2026-12-21

This plan tracks every issue found in the code smell analysis. Each goal below is a checklist:
mark a step `[x]` and change its status from `TODO` to `DONE` when it is fixed and verified.
Do not mark a goal `DONE` until all of its steps are `DONE` and its acceptance criteria pass.

**Status legend:** `TODO` = not started · `DONE` = implemented and verified

Related docs: `docs/roadmap.md` (feature roadmap), `docs/architecture.md`, `docs/workspace.md`.

---

## Progress dashboard

| Goal | Priority | Status |
|------|----------|--------|
| G1 — Decompose `run_session` (`streamdeck-client-core`) | High | DONE |
| G2 — Split `ServerApp` god object and isolate capture harness | High | DONE |
| G3 — Extract shared update/version/PowerShell crate | High | DONE |
| G4 — Deduplicate pairing approval/persist flow | High | DONE |
| G5 — Break up long orchestration functions in `apps/server` | High | DONE |
| G6 — Decompose client god components and gesture state | Medium | DONE |
| G7 — Refactor startup auto-connect timer and singleton | Medium | DONE |
| G8 — Consolidate profile presets and grid limits | Medium | DONE |
| G9 — Harden silent error suppression and mutex poison handling | Medium | DONE |
| G10 — Remove unsafe casts in `ClientApi` IPC facade | Medium | DONE |
| G11 — De-duplicate shared client UI styles/status indicator | Medium | DONE |
| G12 — Low-priority cleanups and nits | Low | DONE |
| G13 — Final verification and regression gate | Gate | TODO |

### Verification commands used throughout

```bash
# Rust: clippy over default workspace members (Tauri shell excluded for speed)
cargo clippy --workspace --exclude streamdeck-client --all-targets --message-format=short

# Rust: tests
cargo test --workspace --exclude streamdeck-client

# Tauri client backend (when touched)
cargo check -p streamdeck-client

# Angular client (when touched)
cd apps/client && npm run test:ci && npm run build
```

---

## G1 — Decompose `run_session` in `streamdeck-client-core`

**Priority:** High · **Status:** DONE

**Location:** `crates/streamdeck-client-core/src/supervisor.rs:938-1985`

**Problem:** `run_session` is a ~1,050-line async function that owns the entire
connection lifecycle: reconnect/backoff loop (`:966`), route lookup and
fingerprint/pin check, QUIC connect, Hello RPC (`:1114`), pairing PIN retry
loop (`:1217`), profile sync/seed (`:1427`), and the connected `select!` loop
(`:1684`). Control flow uses `'session: loop` with 8+ `continue 'session` exits
and an `#[allow(unused_assignments)]` at `:937` because `authenticated` and
`connection_lost` are mutated across loop iterations. Any fix requires reasoning
about the whole state machine, and it cannot be unit-tested in phases.

**Steps:**

- [x] **Step 1.1 — Map the state machine before editing.** List every loop,
      `continue 'session`, and early `return` in `run_session` with its
      condition and resulting view/connection state. Record it as a comment or
      doc note next to the function. **Status: DONE**
- [x] **Step 1.2 — Introduce a `SessionStep` / `SessionOutcome` enum** that
      replaces the loop-local `authenticated` / `connection_lost` booleans and
      the `#[allow(unused_assignments)]` workaround (e.g. `Authenticated`,
      `Reconnect`, `Fatal(String)`, `Stopped`). **Status: DONE**
- [x] **Step 1.3 — Extract the reconnect/backoff + route/identity check phase**
      into a helper returning either a resolved route or a retry/fatal outcome.
      **Status: DONE**
- [x] **Step 1.4 — Extract the Hello RPC + pairing retry phase** (PIN command
      loop, pairing submit, approval wait) into its own async function.
      **Status: DONE**
- [x] **Step 1.5 — Extract the sync / profile-seeding phase** into a helper
      returning continue vs reconnect. **Status: DONE**
- [x] **Step 1.6 — Extract the connected control/event loop** (`select!` over
      commands, profile events, connection closed) into a helper.
      **Status: DONE**
- [x] **Step 1.7 — Add tests** covering the extracted outcomes (reconnect
      backoff, identity-change block, fatal error) without needing a live
      server where possible. **Status: DONE**
- [x] **Step 1.8 — Verify** with `cargo clippy -p streamdeck-client-core`
      (function no longer flagged `too_many_lines`) and `cargo test -p
      streamdeck-client-core`. **Status: DONE**

**Acceptance criteria:** No single function in `supervisor.rs` exceeds ~150
lines; `#[allow(unused_assignments)]` at `:937` is removed; all existing
client-core tests pass; behavior is unchanged.

---

## G2 — Split `ServerApp` god object and isolate test capture harness

**Priority:** High · **Status:** DONE

**Location:** `apps/server-app/src/app.rs:110-142` (struct), `:147` (`new`),
`:158` + `:174` (duplicate `icon::rgba()`), `:99` `UiCapture`, `:352-428`
`capture_step`, `:2210-2215` capture + sentinel call in `logic()`.

**Problem:** `ServerApp` holds 31 fields mixing config, log buffer + filters,
page state, runtime handles, pairing prompt, tray, icon texture, modal/form
state, toasts, update handle, and test-only capture state. `new()` takes 8
arguments. Page methods are 100–180 lines (`overview_page` :734,
`clients_page` :867, `access_page` :1020, `access_entry_card` :1203,
`add_device_modal` :1843). The `icon::rgba()` RGBA buffer is decoded twice.
Test-only `UiCapture` / `capture_step` / `STREAMDECK_CAPTURE_*` env handling
lives in the production struct and hot UI loop.

**Steps:**

- [x] **Step 2.1 — Group page-specific state** into per-page structs (e.g.
      `LogsState` for log entries/filters/follow, `AccessFormState` for
      add/PIN modals, `ToastState`) so `ServerApp` only composes them.
      **Status: DONE**
- [x] **Step 2.2 — Extract each page into its own module** (`pages/overview.rs`,
      `pages/clients.rs`, `pages/access.rs`, `pages/logs.rs`,
      `pages/compatibility.rs`, `pages/settings.rs`) with smaller helper
      functions; split `access_entry_card` and `add_device_modal` into
      sub-widgets. **Status: DONE**
- [x] **Step 2.3 — Decode `icon::rgba()` once** in `new()` and reuse the
      result for both the texture and the tray icon. **Status: DONE**
- [x] **Step 2.4 — Isolate the capture harness** (`UiCapture`, `capture_step`,
      capture env vars, `save_color_image`, `page_file_name`) into a separate
      module/feature (e.g. `capture.rs` behind `--capture-ui` / dev cfg) and
      stop calling it from `ServerApp::logic()` in normal builds.
      **Status: DONE**
- [x] **Step 2.5 — Reduce `ServerApp::new` arguments** (8 → a `ServerAppDeps`
      / builder struct). **Status: DONE**
- [x] **Step 2.6 — Verify** `cargo clippy -p streamdeck-server-app` no longer
      reports `too_many_lines` / `too_many_arguments` on these functions except
      deliberate, documented per-function allows; capture flow still works.
      **Status: DONE**

**Acceptance criteria:** `app.rs` is reduced to app lifecycle + composition
(routes/tray/polling); each page file is small and focused; icon decoded once;
no capture/test code referenced from the default UI loop.

---

## G3 — Extract shared update/version/PowerShell helpers

**Priority:** High · **Status:** DONE

**Locations:**
- `apps/server-app/src/update.rs:214-284` (`allowed_asset_url`,
  `normalize_version`, `is_newer`, `ps_quote`, `run_powershell`,
  non-Windows stubs)
- `apps/server-app/src/update.rs:149-212` (`fetch_latest_release`,
  `asset_url`)
- `apps/client/src-tauri/src/update.rs:162-254` (`allowed_asset_url`,
  `normalize_version`, `parse_version`, `is_newer`, `ps_quote`,
  `run_powershell`, `spawn_powershell`)
- `apps/server-app/src/app.rs:2527-2540` (`semver_at_least`)
- `apps/server/src/install.rs:733-769` (`run_powershell` variant)

**Problem:** Release lookup, asset URL allowlisting, version normalization and
comparison, PowerShell quoting/invocation are copy-pasted between the server
GUI and the Tauri client, and already drifted (`parse_version` vs inline
closure; different validation in `fetch_latest_*`). `app.rs` adds a third
semver parser. The duplicated `allowed_asset_url` allowlist is
security-sensitive.

**Steps:**

- [x] **Step 3.1 — Create a shared workspace crate** (e.g.
      `crates/streamdeck-update`) exposing: version parsing/comparison
      (`is_newer`, `semver_at_least` replacement), release metadata fetching,
      `allowed_asset_url`, `asset_url`, `ps_quote`, and the PowerShell helper.
      Add it to `Cargo.toml` workspace members/dependencies. **Status: DONE**
- [x] **Step 3.2 — Decide version semantics once** (pre-release/build suffix
      handling, invalid version behavior) and implement with tests; consider
      using the `semver` crate instead of hand parsing. **Status: DONE**
- [x] **Step 3.3 — Migrate `apps/server-app/src/update.rs`** to the shared crate
      and delete local duplicates; delete `semver_at_least` in `app.rs:2527`
      and update its call at `:1650`. **Status: DONE**
- [x] **Step 3.4 — Migrate `apps/client/src-tauri/src/update.rs`** to the
      shared crate and delete local duplicates. **Status: DONE**
- [x] **Step 3.5 — Move the PowerShell runner used by `install.rs`** into the
      shared crate (keeping install-specific args/envs) and delete the local
      copy at `install.rs:733`. **Status: DONE**
- [x] **Step 3.6 — Verify** with `cargo test -p streamdeck-update`,
      `cargo check -p streamdeck-client`, `cargo test --workspace --exclude
      streamdeck-client`, and confirm both apps still build. **Status: DONE**

**Acceptance criteria:** Exactly one implementation each of `normalize_version`,
version comparison, `allowed_asset_url`, `ps_quote`, and PowerShell execution
exists in the workspace; both apps and `install.rs` consume it.

---

## G4 — Deduplicate pairing approval/persist flow

**Priority:** High · **Status:** DONE

**Location:** `apps/server/src/session.rs` — `handle_pair` (`:480-625`) and
`handle_device_pair` (`:626-811`); parallel backends in
`apps/server/src/pairing.rs` and `apps/server/src/access.rs`.

**Problem:** Both handlers repeat the approval decision tree
(`ApprovalOutcome` Approved/Busy/Denied/TimedOut/Unavailable at `:531-582` vs
`:707-756`), token generation error branch (`:584-600` vs `:757-773`), and
`paired.add_or_replace` persistence + abort rollback (`:597-609` vs
`:771-782`). The two pairing models (`PairingManager` with `PinFailure` and
`DeviceAccessStore` with `DevicePinFailure`) also duplicate
claim/abort/complete semantics.

**Steps:**

- [x] **Step 4.1 — Extract approval-outcome mapping** into a shared helper
      that converts `ApprovalOutcome` (+ the abort call and failure counter
      bump) into `Result<(), ServerReply>` with the appropriate error codes and
      messages; reuse in both handlers (preserving handler-specific wording
      via parameters if needed). **Status: DONE**
- [x] **Step 4.2 — Extract token issue + persist + rollback** into a helper
      (`issue_token_and_pair`) returning `Result<(ClientId, ClientToken),
      ServerReply>`, including abort-on-failure behavior. **Status: DONE**
- [x] **Step 4.3 — Evaluate a shared `PairingBackend` abstraction** (trait or
      enum over global vs device access) for `begin`/`abort`/`complete` so
      future pairing changes touch one implementation; document if deferred.
      **Status: DONE**
- [x] **Step 4.4 — Add/extend tests** covering denied, timed-out, unavailable,
      busy, token failure, and persistence failure paths (existing loopback
      tests should remain green). **Status: DONE**
- [x] **Step 4.5 — Verify** `cargo test -p streamdeck-server` (including
      `tests/loopback.rs`) and clippy. **Status: DONE**

**Acceptance criteria:** No duplicated approval/token/persist blocks between
`handle_pair` and `handle_device_pair`; error codes/messages unchanged; tests
pass.

---

## G5 — Break up long orchestration functions in `apps/server`

**Priority:** High · **Status:** DONE

**Locations:**
- `apps/server/src/runtime.rs:668-1001` — `serve_with_options` (335 lines)
- `apps/server/src/runtime.rs:463-652` — `build_check_summary` (190 lines)
- `apps/server/src/session.rs:900-1064` — `run_authenticated` (165 lines)
- `apps/server/src/session.rs:1065-1195` — `control_loop` (~130 lines)
- `apps/server/src/install.rs:247-512` — Windows `install_impl` (266 lines)
- `apps/server/src/lib.rs:30-34` — crate-level
  `#![allow(clippy::too_many_lines, clippy::doc_markdown, clippy::missing_errors_doc)]`

**Problem:** Large linear functions are hidden by a blanket crate-level lint
allow, so new long functions are never flagged. The startup path, request
dispatch, and Windows installer are hard to navigate and test piecewise.

**Steps:**

- [x] **Step 5.1 — Narrow the crate-level lint allow** in `lib.rs`: remove
      `clippy::too_many_lines` from the crate allow; document any genuinely
      cohesive function with a per-function `#[allow(clippy::too_many_lines)]`
      and a reason comment. **Status: DONE**
- [x] **Step 5.2 — Decompose `serve_with_options`** into helpers: load/validate
      state (data dir, identity, pairings, profiles), build pairing/approval +
      input worker, spawn engine, start mDNS advertiser, spawn shutdown/accept
      tasks. **Status: DONE**
- [x] **Step 5.3 — Decompose `build_check_summary`** into per-section builders
      (config, security/pairing, scripts/preflight, input/executors, etc.).
      **Status: DONE**
- [x] **Step 5.4 — Decompose `run_authenticated` / `control_loop`** by
      extracting request dispatch (Execute, Ping, profile ops, custom actions,
      rename) and shutdown/cleanup handling into focused functions.
      **Status: DONE**
- [x] **Step 5.5 — Split the Windows installer** into smaller steps (config
      preparation, file copy/scripts, shortcuts, startup task) and move
      Windows-only code into a `install_windows` submodule alongside the
      non-Windows stubs. **Status: DONE**
- [x] **Step 5.6 — Verify** clippy warnings for `streamdeck-server` drop to the
      intentional per-function allows; full `cargo test -p streamdeck-server`
      passes (config, console E2E, loopback). **Status: DONE**

**Acceptance criteria:** No function in `apps/server` exceeds ~150 lines without
a documented per-function allow; crate-level `too_many_lines` allow removed;
tests green.

---

## G6 — Decompose client god components and gesture state

**Priority:** Medium · **Status:** DONE

**Locations:**
- `apps/client/src/app/features/profiles/profile-editor-page.ts` (1,281 lines,
  class at `:113`, DOM rect hit-testing `slotAtPoint` `:852-865`, loose mutable
  flags around `:388-401`, `save` `:970`, `confirmDeleteAction` `:1104`)
- `apps/client/src/app/features/profiles/action-builder.ts` (909 lines, inline
  template)
- `apps/client/src/app/features/deck/deck-page.ts` (1,207 lines; ~900-line
  inline template `:41-939`; `pressTimer`/`pressFired` `:1014-1015`; pointer
  handlers `:1068-1122`; update effect in constructor `:1018-1040`)

**Problem:** Components combine routing/query-param parsing, draft persistence,
catalog chooser, custom-action editing, delete confirmation, dirty guard,
drag-and-drop and long-press gesture detection. Gesture/dirty state is held in
ad-hoc mutable fields (`dragSession`, `suppressClick`, `allowLeave`,
`blockedByGuard`; `pressTimer`, `pressFired`, `lastUpdatePhase`), making
interactions hard to reason about and test. Templates and styles live inline in
TypeScript.

**Steps:**

- [x] **Step 6.1 — Extract pure view-model helpers** from `ProfileEditorPage`
      (mirroring `deck-view.ts` / `server-picker-helpers.ts`): cell view model,
      layout clamping/messages, collapse-state helpers, draft diffing.
      **Status: DONE**
- [x] **Step 6.2 — Extract profile-editor sub-components/sections** (key
      chooser, action inspector, grid/key editor, delete confirm) or reorganize
      into child components with clear inputs/outputs. **Status: DONE**
- [x] **Step 6.3 — Replace `dragSession`/`suppressClick` boolean cluster** with
      an explicit small state type (e.g. discriminated union `idle | pending |
      dragging | suppressClick`) or extract drag-and-drop into a reusable
      directive/helper with tests. **Status: DONE**
- [x] **Step 6.4 — Extract long-press/tap handling from `DeckPage`** into a
      reusable directive/helper (used by deck tiles) and move template/styles
      into `deck-page.html` / `deck-page.css`. **Status: DONE**
- [x] **Step 6.5 — Split `action-builder.ts`** template/markup into an external
      HTML file and extract step-kind helpers if reusable. **Status: DONE**
- [x] **Step 6.6 — Keep/extend specs** (`profile-editor-page.spec.ts`,
      `deck-page.spec.ts`, new helper specs) and verify with
      `cd apps/client && npm run test:ci && npm run build`. **Status: DONE**

**Acceptance criteria:** `ProfileEditorPage` and `DeckPage` are meaningfully
smaller and delegate to extracted pure helpers/sub-components; no raw
`pressFired`-style boolean state leaks in components; all client tests and
build pass.

---

## G7 — Refactor startup auto-connect timer and singleton

**Priority:** Medium · **Status:** DONE

**Locations:**
- `apps/client/src/app/features/connection/server-picker-page.ts:711-755`
  (`scheduleStartupAutoConnect`), repeated
  `suppress()` + `cancelStartupAutoTimer()` at `:762`, `:777`, `:788`, `:801`,
  `:816`, `:835`
- `apps/client/src/app/features/connection/server-picker-page.ts:814`
  (`submitRename(event, _serverId)` unused parameter; template passes
  `row.server.id` at `:229`)
- `apps/client/src/app/core/state/startup-auto-connect.ts:12-29`
- Other suppress call sites: `connecting-page.ts:143`, `deck-page.ts:1200`,
  `app.ts:78`

**Problem:** The one-shot rule is enforced by mutable singleton state
(`pending`/`claim`/`suppress`) and an imperative `setTimeout`, with cleanup
duplicated across six handlers; races are possible between the timer callback,
effect re-runs, and manual actions. An unused rename parameter hints at stale
template/API coupling.

**Steps:**

- [x] **Step 7.1 — Encapsulate cancel+suppress** into one helper on
      `ConnectPage` (e.g. `cancelStartupAuto()`), replacing the six repeated
      pairs. **Status: DONE**
- [x] **Step 7.2 — Replace the imperative timer** with a reactive derivation
      (RxJS `timer`/`switchMap` from snapshot/rows, or an effect with explicit
      cleanup) so conditions re-evaluated on state changes cancel naturally.
      **Status: DONE**
- [x] **Step 7.3 — Clarify `StartupAutoConnect` API/state** (e.g. explicit
      state or document invariants; ensure `pending` and `claim` cannot
      contradict) and keep its spec covering suppress-after-disconnect and
      single-claim. **Status: DONE**
- [x] **Step 7.4 — Remove the unused `_serverId` parameter** from
      `submitRename` and update the template binding at `:229`.
      **Status: DONE**
- [x] **Step 7.5 — Verify** with `npm run test:ci` (including new timer/settle
      tests for `server-picker-helpers` / page) and `npm run build`.
      **Status: DONE**

**Acceptance criteria:** One startup-cancel helper; no raw duplicated
`setTimeout` orchestration in handlers; dead parameter removed; tests cover
auto-enter once, suppression on explicit disconnect, and cancellation on
manual action.

---

## G8 — Consolidate profile presets and grid limits

**Priority:** Medium · **Status: DONE**

**Locations:**
- `apps/client/src/app/features/profiles/profile-utils.ts:12-16`
  (`PROFILE_PRESETS`), `:18-35` (`MIN_GRID`, `MAX_GRID`, `MAX_KEYS`,
  `layoutIsValid`, `isPresetLayout`)
- `apps/client/src/app/features/profiles/action-model.ts:18-22` (`PRESETS`)
- `apps/client/src/app/features/profiles/profile-editor-page.ts:802-806`
  (hardcoded `8` / `64` clamp), `:838-840` (`presetSelected`)
- `apps/client/src/app/features/profiles/profiles-page.ts:437-439`
  (`isPresetSelected`)

**Problem:** Layout presets are defined twice with different labels;
selection helpers are duplicated; grid limits are hardcoded in the editor
instead of using the shared constants/validator, risking divergence.

**Steps:**

- [x] **Step 8.1 — Choose a single preset definition** (in `profile-utils.ts`),
      update imports in `profiles-page.ts`, `profile-editor-page.ts`, and
      `action-model.ts` consumers; delete the duplicate `PRESETS`. Check which
      label wording is used in templates and preserve intended UI text.
      **Status: DONE**
- [x] **Step 8.2 — Remove duplicate selection helpers** (`presetSelected` /
      `isPresetSelected`) or delegate both to shared helper.
      **Status: DONE**
- [x] **Step 8.3 — Use `MIN_GRID`/`MAX_GRID`/`MAX_KEYS`/`layoutIsValid` in
      `ProfileEditorPage.applyLayout`** and surface the same validation message
      as the profiles page. **Status: DONE**
- [x] **Step 8.4 — Update/extend specs** (`profile-utils.spec.ts`,
      `profiles-page.spec.ts`, `profile-editor-page.spec.ts`) and verify with
      `npm run test:ci && npm run build`. **Status: DONE**

**Acceptance criteria:** One presets table and one grid-limit source; no
hardcoded `8`/`64` grid limits in the editor; tests green.

---

## G9 — Harden silent error suppression and mutex poison handling

**Priority:** Medium · **Status: DONE**

**Locations:**
- `apps/server/src/access.rs:583-587` — `abort_pairing` ignores a poisoned
  lock (`if let Ok(mut inner)`), leaving `pending` stuck and future pairings
  returning `Busy`
- `apps/server/src/access.rs:528` — poison mapped to `DevicePinFailure::Busy`
- `apps/server/src/access.rs:257-320` — `map_or` / `is_ok_and` silently treat
  poison as `false`/`0`
- `apps/server/src/install.rs:573-574` — `--uninstall --purge-data` silently
  ignores `remove_dir_all` failures yet reports success
- General: ~201 production `let _ =` / `.ok()` occurrences; notable
  concentrations: `apps/server/src/runtime.rs` (33),
  `crates/streamdeck-client-core/src/supervisor.rs` (31),
  `apps/server-app/src/app.rs` (19), `apps/server/src/script_console.rs` (17)

**Problem:** Swallowed failures hide real faults. The poisoned-lock path in
`DeviceAccessStore` is the most serious: an unrelated panic elsewhere makes
pairing permanently busy until restart. Data purge failure is reported as
success.

**Steps:**

- [x] **Step 9.1 — Fix `DeviceAccessStore` poison handling**: recover the
      poisoned mutex with `unwrap_or_else(PoisonError::into_inner)` (as the
      engine actor already does) or return an explicit `Poisoned` error; at
      minimum `abort_pairing` must clear `pending` even after a panic.
      **Status: DONE**
- [x] **Step 9.2 — Unify read-helper lock handling** (`device_mode`, `len`,
      `requires_device_pin`, `allows_device_token`) so poison is logged and
      handled consistently rather than silently returning empty results.
      **Status: DONE**
- [x] **Step 9.3 — Make `uninstall --purge-data` fail loudly** when data or
      scripts directories cannot be removed (or report partial failure with
      warning and non-zero exit). **Status: DONE**
- [x] **Step 9.4 — Audit production `let _ =` / `.ok()`** in `runtime.rs`,
      `supervisor.rs`, `app.rs`, `script_console.rs`, `session.rs`; keep
      intentional best-effort calls but add `tracing::warn!` for unexpected
      failures (especially sends that indicate shutdown/state issues, file
      removals, and command spawning). **Status: DONE**
- [x] **Step 9.5 — Add regression tests** for poisoned-lock recovery in
      `access.rs` and purge failure behavior where feasible. **Status: DONE**
- [x] **Step 9.6 — Verify** relevant crate tests (`cargo test -p
      streamdeck-server`, `-p streamdeck-client-core`) and clippy.
      **Status: DONE**

**Acceptance criteria:** `abort_pairing` cannot wedge `pending` on poison;
purge failures are surfaced; unexpected swallowed errors log warnings; tests
cover poison recovery.

---

## G10 — Remove unsafe casts in `ClientApi` IPC facade

**Priority:** Medium · **Status: DONE**

**Locations:**
- `apps/client/src/app/core/api/client-api.ts:85` —
  `profile as unknown as ProfileDto_Deserialize`
- `apps/client/src/app/core/api/client-api.ts:108` —
  `action as unknown as Parameters<typeof commands.saveCustomAction>[0]`
- `apps/client/src/app/core/api/bindings.ts:1302` — `e as any` (generated;
  only change if generator/template allows)

**Problem:** Double casts bypass the generated IPC contract for profile and
custom-action saves. Field drift (Serialize vs Deserialize shapes) will fail
only at runtime / across IPC instead of at compile time.

**Steps:**

- [x] **Step 10.1 — Inspect generated `*_Serialize` vs `*_Deserialize` types**
      for `ProfileDto` and `CustomActionDto` and identify the actual mismatch
      forcing the cast (e.g. optional/nullable fields, discriminated unions).
      **Status: DONE**
- [x] **Step 10.2 — Fix at the source** (Rust DTO/specta annotations or
      serializer mapping) so the frontend types line up; if a cast is truly
      needed, replace `as unknown as` with an explicit typed mapping function
      that converts shapes safely. **Status: DONE**
- [x] **Step 10.3 — Confirm no `as unknown as` remains in `client-api.ts`**;
      add a small spec verifying save round-trip mapping. **Status: DONE**
- [x] **Step 10.4 — Verify** `npm run test:ci && npm run build`; if Rust DTOs
      changed, re-run binding generation and `cargo check -p streamdeck-client`.
      **Status: DONE**

**Acceptance criteria:** No `as unknown as` casts in `client-api.ts`; typed
mapping or aligned generated types; build/tests pass.

---

## G11 — De-duplicate shared client UI styles/status indicator

**Priority:** Medium · **Status:** DONE

**Locations:**
- `overflow-wrap: anywhere` repeated in 7 TS files (e.g.
  `server-picker-page.ts:443,449`, `deck-page.ts:537`,
  `settings-page.ts:319`, `profile-editor-page`/`action-builder`/`profiles-page`
  etc.)
- `.status-dot` rules + `statusDotClass` computed duplicated in
  `deck-page.ts:1010` and `settings-page.ts:676`
- Large inline templates: `deck-page.ts:41-939`,
  `settings-page.ts:37-596`, `server-picker-page.ts:60-629`

**Problem:** Repeated CSS rule blocks and duplicated computed status logic
across components; visual changes require touching multiple TS template
strings.

**Steps:**

- [x] **Step 11.1 — Extract a shared status indicator** (component or shared
      class/util, e.g. `status-dot` + `statusDotClass(phase)`) used by deck
      and settings headers; remove duplicate computed logic. **Status: DONE**
- [x] **Step 11.2 — Move shared text-wrapping/utility rules** into the global
      stylesheet or a shared style partial; remove repeated `overflow-wrap:
      anywhere` inline rules. **Status: DONE**
- [x] **Step 11.3 — Move the largest inline templates/styles** in
      `deck-page.ts`, `settings-page.ts`, `server-picker-page.ts` into
      dedicated `.html`/`.css` files (following `profile-editor-page`), or a
      shared page-frame style where applicable. **Status: DONE**
- [x] **Step 11.4 — Verify** visual behavior via existing specs plus
      `npm run test:ci && npm run build`. **Status: DONE**

**Acceptance criteria:** Single status-dot implementation; no duplicated
`overflow-wrap` rule blocks across TS files; large page templates externalized.

---

## G12 — Low-priority cleanups and nits

**Priority:** Low · **Status:** DONE

**Steps:**

- [x] **Step 12.1 — Replace filesystem sentinel IPC** `server_app.show.request`
      polling in `apps/server-app/src/app.rs:2211-2215` (checked every 200 ms
      repaint, `:2229`) with an explicit single-instance/show channel if
      feasible; if kept, document why and only poll on a slower cadence.
      **Status: DONE**
- [x] **Step 12.2 — Remove dead `_schema_marker` function** and its
      `#[allow(dead_code)]` in `apps/server/src/config.rs:550` (or convert the
      compile-time reminder into a real test/assertion). **Status: DONE**
- [x] **Step 12.3 — Fix `SharedProfiles` manual `Debug` impl** at
      `apps/server/src/profiles.rs:92` to include all fields (clippy
      `missing_fields_in_debug`). **Status: DONE**
- [x] **Step 12.4 — Address remaining clippy pedantic nits** where cheap:
      `map_or` simplifications (`access.rs:257`, `app.rs:569`), `sort_by_key`
      (`apps.rs:142`, `sessions.rs:130`), identical match arms
      (`streamdeck-protocol/src/deck.rs:402`,
      `streamdeck-engine/src/action.rs:492`), `format!` appended to `String`
      (`app.rs:926,1251`), needless raw-string hashes
      (`install.rs:119,124`, `update.rs:288`), missing `# Errors` docs in
      `streamdeck-protocol` (28 warnings) — or document intentional ones.
      **Status: DONE**
- [x] **Step 12.5 — Document platform assumption** in `default_pc_name`
      (`apps/server/src/install.rs:590`, uses `COMPUTERNAME`) or add a
      non-Windows fallback if install ever expands. **Status: DONE**
- [x] **Step 12.6 — Verify** with clippy and the relevant crate tests.
      **Status: DONE**

**Acceptance criteria:** Dead marker removed, Debug impl complete, remaining
clippy warnings either fixed or explicitly justified; no behavior regression.

---

## G13 — Final verification and regression gate

**Priority:** Gate · **Status:** TODO

**Steps:**

- [x] **Step 13.1 — Run full Rust checks**:
      `cargo clippy --workspace --exclude streamdeck-client --all-targets
      --message-format=short` and
      `cargo test --workspace --exclude streamdeck-client`; plus
      `cargo check -p streamdeck-client`. **Status: DONE**
- [x] **Step 13.2 — Run client checks**:
      `cd apps/client && npm run test:ci && npm run build`. **Status: DONE**
- [ ] **Step 13.3 — Manual smoke check of affected flows**: pair a client via
      device PIN (auto + ask on PC), approve/deny/timeout, auto-enter single
      PC then explicit disconnect stays on list, profile edit/save/drag/drop,
      deck long-press edit, update check UI in server app and client.
      **Status: TODO** (requires a human with devices/GUI; not run by this
      automated session — see progress log for existing automated coverage)
- [x] **Step 13.4 — Re-run smell audit** (line counts of `run_session` and
      `server-app` pages, duplicate helper search, production `let _ =`
      count) and record before/after metrics in this file. **Status: DONE**
- [ ] **Step 13.5 — Confirm all goals G1–G12 are DONE**, then mark this gate
      DONE. **Status: TODO** (G1–G12 are DONE; the gate remains open only for
      the manual smoke check in step 13.3)

**Acceptance criteria:** All automated checks green, smoke checks pass, and
the dashboard table has every goal marked `DONE`.

---

## Progress log

- **2026-12-21 — G1 DONE.** Split `run_session` (938–1985, ~1,048 lines) into
  `SessionRun` phase helpers (`run_attempt`, `resolve_route`, `connect_peer`,
  `open_control`, `authenticate`/`perform_hello`, `run_pairing`,
  `pair_attempt`/`finish_pairing`, `begin_sync`, `accept_initial_state`,
  `apply_initial_snapshot`, `sync_shared_profiles`/`seed_or_wait_profiles`,
  `mark_connected`, `run_connected`/`reconnect_after_loss`,
  `handle_command`/`handle_execute`/`handle_profile`/`handle_rename`/
  `handle_ping`/`handle_server_event`) with `SessionStep`, `StepResult<T>`,
  `HelloOutcome`, `HelloReply`, `PairAttempt`, and `LoopControl` outcome
  types. Removed `#[allow(unused_assignments)]`; fixed four corrupted
  ellipsis strings ("…") in sync messages. Longest function in
  `supervisor.rs`: 73 lines. Added tests for identity-change detection,
  Hello reply classification, Hello frame construction, retry-delay view
  updates, and superseded-generation stops. `cargo test -p
  streamdeck-client-core`: 42 passed. Clippy: only the two pre-existing
  warnings (`profile_rpc_error` by value, `reply.id != frame.id`).

- **2026-12-21 — G2 DONE.** Split `apps/server-app/src/app.rs` (2,589 lines)
  into focused modules: `state.rs` (`LogsState`, `AccessUiState`, `Toasts`,
  `PairingUiState`, `Page`, `ToastKind`), `widgets.rs` (shared pills/cards/
  formatting helpers + duration test), `capture.rs` (`Capture` harness,
  `--capture-ui` step, demo seeding, PNG save; only invoked from `logic()`
  while a capture pass is active), `modals.rs` (pairing prompt, add-device /
  change-PIN forms split into `add_device_form`/`submit_add_device` and
  `change_pin_form`/`submit_change_pin`, confirm modal, toasts,
  `logout_access_scope`), and `pages/{overview,clients,access,logs,
  compatibility,settings}.rs` with page helpers split below 100 lines
  (`access_entry_card` → header/metadata/actions + action handlers).
  `ServerApp` now composes 18 fields instead of 31; `ServerApp::new` takes
  `(cc, ServerAppDeps)` instead of 8 positional args; `icon::rgba()` is
  decoded once and reused for window texture and tray (`app.rs` now 591
  lines). Clippy: no `too_many_lines` / `too_many_arguments` warnings on
  refactored code; server-app warnings dropped 36 → 9 (remaining are in
  untouched modules). `cargo test -p streamdeck-server-app`: 5 passed. Capture
  harness verified by compile/clippy and unchanged logic; no GUI launch run.

- **2026-12-21 — G3 DONE.** Added workspace crate `crates/streamdeck-update`
  (`version.rs`, `release.rs`, `powershell.rs`):
  - version semantics centralized and documented (optional `v`/`V`, suffix
    `-`/`+` ignored, dot-separated numeric core with missing components
    zero-padded, invalid input never newer / never compatible); exposes
    `normalize_version`, `is_newer`, `at_least`, `is_valid_version`;
  - `fetch_latest_release(user_agent)` with shared CHECK_SCRIPT/JSON parsing
    (including `name`), invalid release tags rejected with
    "Release tag is not a valid version";
  - shared `allowed_asset_url`, `asset_url`, `checksums_url`, `ps_quote`;
  - `PowerShellError`, `run_powershell(script, envs)` and
    `spawn_powershell(script, envs)` with Windows `${CREATE_NO_WINDOW}`
    invocation and non-Windows `Unsupported`.
  Migrated `apps/server-app/src/update.rs` (delegates fetch/versions/quoting/
  PowerShell; keeps UI state + server install script), removed its
  `semver_at_least` from `pages/compatibility.rs` (now
  `streamdeck_update::at_least`), migrated
  `apps/client/src-tauri/src/update.rs`, delegated `install.rs`'s
  `run_powershell` (keeps install-specific envs and error formatting), replaced
  `settings.rs` local `ps_quote`, and added the dependency to server-app,
  client and server manifests. Tests moved/expanded in shared crate (11
  passed). `cargo test --workspace --exclude streamdeck-client`: all passed;
  `cargo check -p streamdeck-client`: ok (pre-existing missing-docs
  warnings). Clippy: no warnings in new crate or migrated files. Note:
  non-Windows update-check errors now use the shared "PowerShell automation is
  supported on Windows only" wording; app-specific unsupported messages are
  kept for install/spawn paths.

- **2026-12-21 — G4 DONE.** Refactored `apps/server/src/session.rs`:
  added `PairingBackend` enum (`Legacy`/`Device`) abstracting the shared abort
  step and documented why a full begin/complete pairing trait is deferred
  (different contracts: global rotating PIN vs per-device entries); added
  `resolve_approval()` (shared approval-outcome mapping: abort claim, bump
  `pair_failures` for denied/timed-out/unavailable but not busy, return shared
  error replies; preserves per-backend unavailable guidance constants) and
  `issue_token_and_pair()` (token generation + `PairedClients::add_or_replace`
  with abort-on-failure and shared internal errors; generator injectable for
  tests). Both `handle_pair` (97 lines, was ~144) and `handle_device_pair`
  now call the helpers instead of duplicating ~120 lines of approval/token
  handling. Added 6 unit tests covering approved, busy, denied, timed-out,
  unavailable (legacy + device), token-generation failure, persistence failure,
  and abort release. `cargo test -p streamdeck-server`: 69 lib tests + 1
  console_e2e + 10 loopback passed (1 ignored); clippy: no warnings in
  `session.rs`.

- **2026-12-21 — G5 DONE.** Narrowed `apps/server/src/lib.rs` crate allow to
  `doc_markdown` + `missing_errors_doc` only (removed `clippy::too_many_lines`).
  Decomposed:
  - `runtime.rs`: `build_check_summary` (17 lines) → `write_check_overview`
    (107 physical / under clippy threshold), `write_check_actions` (22),
    `write_check_scripts` (39), `write_check_warnings` (14);
    `serve_with_options` (112 physical) → `load_startup_identity` (16),
    `load_server_stores` (68), `spawn_input_worker` (43), `build_engine` (55),
    `build_server_info` (7), `bind_endpoint` (22), `start_advertiser` (38),
    `log_preflight_warnings` (3), `spawn_pin_maintenance` (29),
    `announce_startup` (14), `spawn_accept_task` (13).
  - `session.rs`: `run_authenticated` (73) → `gather_capabilities` (12),
    `subscribe_engine` (15), `register_session` (18),
    `send_hello_and_open_events` (31), `publish_presence` (27),
    `close_authenticated_session` (37); `control_loop` (32) →
    `dispatch_request` (68), `late_hello_reply` (8), `rename_server_reply`
    (25).
  - `install.rs` → `install/mod.rs` (public API + non-Windows stubs) +
    `install/windows.rs` (Windows-only code); `install_impl` (43) split into
    `prepare_config` (57), `copy_configured_scripts` (27), `prepare_data`
    (47), `install_executables` (67), `create_shortcuts` (17),
    `print_install_summary` (16), `start_installed` (28); `uninstall_impl`
    (51) + `spawn_delayed_remove` (30).
  Documented per-function `#[allow(clippy::too_many_lines)]` (with reasons)
  remain only on genuinely cohesive functions: `deck::compile`,
  `print_startup_banner`, `run_handshake`, `handle_device_pair`.
  `cargo test -p streamdeck-server`: 69 lib + 1 console_e2e + 10 loopback
  passed (1 ignored); clippy: no `too_many_lines` warnings; remaining warnings
  are pre-existing nits. `cargo check -p streamdeck-server-app`: ok.

- **2026-12-21 — G6 DONE.** Client component decomposition:
  - New `profile-editor-view.ts` (454 lines) holds pure view-model/layout/
    collapse/draft helpers: `buildEditorCells`, `buildVisibleApplications`,
    `buildCustomActionMap`/`buildResolvedActionMap`/`serverActionsFor`/
    `sortedCustomActions`/`keyMapFor`, `resolveEditorSlot`/
    `initialEditorSlot`/`displayProfileForEditor`/`storedProfileForSave`,
    `planLayoutChange` (uses shared `MIN_GRID`/`MAX_GRID`/`MAX_KEYS`),
    `parseCollapsedSections`/`toggleCollapsedSection`/
    `serializeCollapsedSections`, `referencedActionIds`/
    `selectDirtyActionsToSave`/`folderProfileToCreate`/`folderProfileId`/
    `folderProfileReferenced`/`clearLabelsForAction`.
  - New `profile-editor-drag.ts` (119 lines) explicit discriminated-union
    `DragState` (`idle | pending | dragging`) with
    `startPointerDrag`/`movePointerDrag`/`endPointerDrag`/`cancelPointerDrag`;
    `ProfileEditorPage` replaced `dragSession`/`suppressClick` booleans with
    this state machine + explicit `clickGate` union and `leaveState`
    (`editing | allow-leave | blocked-by-guard`) replacing
    `allowLeave`/`blockedByGuard`.
  - Extracted child components `delete-action-confirm.ts`,
    `discard-changes-confirm.ts`, `key-color-picker.ts` (clear inputs/outputs,
    scoped CSS) and wired them into `profile-editor-page.html`.
  - New `deck/long-press.ts` (`LongPressGate`) replacing `pressTimer`/
    `pressFired` in `DeckPage`; deck template/styles moved to
    `deck-page.html` / `deck-page.css` (deck-page.ts 1,207 → 291 lines).
  - `action-builder.ts` template/styles moved to `action-builder.html` /
    `action-builder.css` (909 → 274 lines; step options already centralized
    in `action-model.ts`). `profile-editor-page.ts` 1,281 → 1,060 lines.
  - Added specs `profile-editor-view.spec.ts` (8 tests),
    `profile-editor-drag.spec.ts` (5), `long-press.spec.ts` (3).
  - Verification: `npm run test:ci` 24 files / 108 tests passed;
    `npm run build` succeeded.

- **2026-12-21 — G7 DONE.** `server-picker-page.ts`: replaced the imperative
  `startupAutoTimer`/`scheduleStartupAutoConnect`/`cancelStartupAutoTimer`
  effect with a reactive `startupAutoStep` computed (pure
  `startupAutoConnectStep` helper in `server-picker-helpers.ts`) plus an
  effect with `onCleanup` that cancels the settle timer on any state change or
  destroy; `fireStartupAutoConnect()` re-checks state and consumes the
  one-shot via `claim()` before connecting. Added `STARTUP_AUTO_CONNECT_SETTLE_MS
  = 1200` constant. Encapsulated the six repeated suppress/cancel pairs in
  `cancelStartupAuto()`. Removed unused `_serverId` parameter from
  `submitRename` and updated its template binding.
  `startup-auto-connect.ts`: explicit `available | consumed | suppressed`
  signal state with `status` readonly signal, documented invariants
  (`pending ⇔ available`); `claim`/`suppress` terminal transitions.
  Tests: extended `startup-auto-connect.spec.ts` (state transitions),
  `server-picker-helpers.spec.ts` (`startupAutoConnectStep` table cases),
  and added `server-picker-page.spec.ts` (4 tests: settle delay 1199/1200ms
  then consume, multiple-PC suppression, reactive timer cancellation when a
  second PC appears, manual action suppression). Verification:
  `npm run test:ci` 25 files / 114 tests passed; `npm run build` succeeded.

- **2026-12-21 — G8 DONE.** `profile-utils.ts`: added shared
  `layoutErrorMessage(columns, rows)` (whole-number, min, max, and max-keys
  messages) and `presetMatches(...)`; `layoutIsValid` and `isPresetLayout` now
  delegate to them; `PROFILE_PRESETS` remains the single preset table.
  Removed duplicate `PRESETS` from `action-model.ts`; `profile-editor-page.ts`
  now imports `PROFILE_PRESETS` and binds `MIN_GRID`/`MAX_GRID`/`PROFILE_NAME_MAX`
  in the template (removed hardcoded `min="1"`/`max="8"`/`maxlength="48"`).
  `planLayoutChange` in `profile-editor-view.ts` now validates raw dimensions
  with `layoutErrorMessage` instead of clamping and hardcoding the max-keys
  message; `ProfileEditorPage.applyLayout` clears stale errors on success.
  `profiles-page.ts` computes `layoutError` from the shared helper, renders it
  in a `role="alert"` `.form-error` element, and disables create while invalid.
  Both `presetSelected` and `isPresetSelected` delegate to `presetMatches`.
  Extended `profile-utils.spec.ts`, `profile-editor-view.spec.ts`,
  `profiles-page.spec.ts` (invalid grid error + disabled create, selected
  preset `aria-pressed`), and `profile-editor-page.spec.ts` (preset labels,
  shared preset application, out-of-range rejection using the shared message).
  Verification: `npm run test:ci` 25 files / 116 tests passed; `npm run build`
  succeeded.

- **2026-12-21 — G9 DONE.** `apps/server/src/access.rs`: `DeviceAccessStore`
  now has one infallible `lock()` returning a `MutexGuard` via
  `unwrap_or_else(PoisonError::into_inner)` with a `tracing::warn!` on poison;
  all read helpers (`device_mode`, `len`, `requires_device_pin`,
  `allows_device_token`, `client_is_blocked`, `snapshot`), `begin_pairing`,
  `abort_pairing`, and mutating paths use it, so poison never maps to `Busy`,
  empty results, or a wedged pending claim. Added regression test
  `poisoned_lock_recovers_and_clears_pending_claim` covering poisoned mutex
  recovery, read helpers, `abort_pairing`, re-claiming, and completion.
  `apps/server/src/install/windows.rs`: added `purge_data_dirs(data_dir,
  scripts_dir)` reporting failures (with `NotFound` ignored) and used it in
  both uninstall branches before reporting success; removed the silent purge
  path from the delayed-remove PowerShell helper; added Windows tests for
  successful purge/missing dirs and failure reporting. Audited swallowed
  results in `runtime.rs`, `supervisor.rs`, `script_console.rs`, `session.rs`,
  and server-app (`app.rs`, `widgets.rs`, `modals.rs`, `pages/access.rs`,
  `lib.rs`, `capture.rs`): added warnings for persistence failures, closed
  event channels, UI cleanup/file-removal failures, command spawning, shutdown
  timeouts, forwarder/stream failures, and capability/account join failure;
  kept intentional best-effort calls (oneshot reply sends, stream finish on
  disconnect, formatting writes). Added `tracing` is already a dependency.
  Clippy on touched crates reports no new warnings. Verification:
  `cargo test -p streamdeck-server -p streamdeck-client-core` passed (42
  client-core tests; server 72 unit + 1 console e2e + 10 loopback, 1 ignored);
  `cargo test -p streamdeck-server-app --lib` passed (3 tests);
  `cargo check -p streamdeck-server-app` and clippy on all three touched
  crates clean for new code.

- **2026-12-21 — G10 DONE.** Inspected generated bindings: `*_Deserialize`
  types make serde optional/default fields optional (`ProfileKeyDto`
  `actionId/label/icon/color?`, `AppearanceDto.accent?`, custom-action
  `description/color?`, step `timeoutMs?`/`delayMs?`/`launch.args?`), while
  `*_Serialize` types have those fields required/nullable; command inputs take
  `*_Deserialize` and return `*_Serialize`. `client-api.ts` now exports typed
  mapping functions `profileSaveInput` and `customActionSaveInput` (plus
  per-step normalization filling missing `delayMs` with `0`, `launch.args`
  with `[]`, and optional fields with `null`), and `saveProfile` /
  `saveCustomAction` pass mapped payloads without double casts or return
  casts. No `as unknown as`/`as any` remains in `client-api.ts`; no Rust DTO
  changes needed. Added `client-api.spec.ts` (5 tests: serialize round-trip,
  sparse profile normalization, serialize action round-trip, sparse step
  defaults, and mocked command forwarding/unwrapping via `vi.spyOn` because
  Angular's Vitest patch forbids `vi.mock` on relative imports). Verification:
  `npm run test:ci` 26 files / 121 tests passed; `npm run build` succeeded.

- **2026-12-21 — G11 DONE.** Added shared `apps/client/src/app/core/ui/status-dot.ts`
  with the `StatusDot` standalone component (`app-status-dot`, inputs
  `connected` and `phase`) and pure `statusDotClass(connected, phase)` helper,
  plus `status-dot.spec.ts` (3 tests). `DeckPage` and `SettingsPage` now import
  `StatusDot` and render `<app-status-dot>`; both duplicate `statusDotClass`
  computeds were removed. `styles/base.css` gained the global
  `.wrap-anywhere { overflow-wrap: anywhere; }` utility (alongside the existing
  `code` rule) and all per-component `overflow-wrap: anywhere` declarations
  were removed from `page-frame.ts`, `deck-page.css`, `settings-page.css`,
  `server-picker-page.css`, `profile-editor-page.css`, `profiles-page.ts`, and
  `hotkey-recorder.ts`; affected elements use the shared class. Externalized
  `settings-page.html`/`.css` (211/343 lines; `settings-page.ts` 767 → 203)
  and `server-picker-page.html`/`.css` (238/321 lines;
  `server-picker-page.ts` 817 → 254) via `templateUrl`/`styleUrl`; `deck-page`
  was already externalized in G6. Verification: `npm run test:ci` 27 files /
  124 tests passed; `npm run build` succeeded.

- **2026-12-21 — G12 DONE.**
  - 12.1: `single-instance` 0.3.3 exposes only mutex ownership (no
    cross-process message channel) and the app has no IPC socket, so the
    `server_app.show.request` marker file is kept. `apps/server-app/src/app.rs`
    now checks it through `poll_show_request(ctx)` at
    `SHOW_REQUEST_POLL_INTERVAL = 500 ms` using a `show_request_next_poll:
    Instant` field instead of on every 200 ms repaint; rationale documented in
    code and `docs/server-app.md`.
  - 12.2: removed the dead `_schema_marker` function, its `#[allow(dead_code)]`,
    and the unused `PreflightCheck` import from `apps/server/src/config.rs`.
  - 12.3: `SharedProfiles` manual `Debug` now reports `path`, `state`
    (`StateSummary`: revision, profile count, custom-action count) and the
    `validator` installed flag using the same lock order as `commit`.
  - 12.4: fixed all remaining workspace clippy warnings: identical match arms
    merged (`streamdeck-protocol/src/deck.rs`,
    `streamdeck-engine/src/action.rs`), `sort_by_key` (`apps.rs`, `sessions.rs`),
    `clone_into` (`access.rs`, `system_actions.rs`, `tray.rs`), raw-string
    hashes, case-insensitive `.exe` check, nested or-pattern and `is_ok_and`
    in `install/windows.rs`, `map_or_else` (`server-app/update.rs`),
    `#[must_use]` additions, needless by-value parameters borrowed (`deck.rs`,
    `pairing.rs`, `profiles.rs`, `server_identity.rs`), `matches!`/collapsible
    `if`s/inverted comparison in `client-core`, documented
    `struct_excessive_bools`/`too_many_lines` allowances on CLI, settings and
    view structs and `start_server`, test-module
    `unwrap_used`/`expect_used`/`panic` allowances matching the existing
    convention, `expect_used` allowances in the two build scripts, and
    `streamdeck-protocol` `# Errors`/backtick/`#[must_use]` docs plus removal
    of two `expect()`s in `validate_action_id`. Result:
    `cargo clippy --workspace --exclude streamdeck-client --all-targets`
    reports 0 warnings.
  - 12.5: documented `default_pc_name`'s Windows-only `COMPUTERNAME`
    assumption in `apps/server/src/install/windows.rs`.
  - 12.6 verification: clippy clean; `cargo test --workspace --exclude
    streamdeck-client` all passed; `cargo check -p streamdeck-client` ok
    (11 pre-existing missing-docs warnings).

- **2026-12-21 — G13 automated verification (steps 13.1, 13.2, 13.4 DONE;
  gate open for manual smoke 13.3).**
  - 13.1: `cargo clippy --workspace --exclude streamdeck-client
    --all-targets --message-format=short` — 0 warnings. `cargo test
    --workspace --exclude streamdeck-client` — all passed: client-core 42,
    discovery 12 (+2 ignored multicast loopback tests), engine 47, input 23,
    protocol 49 + starter_bundle 1, script 5 + runner 21, server 72 +
    console_e2e 1 + loopback 10 (1 ignored), server-app 3, transport 2 +
    client 3 + identity 5 + loopback 3, update 11, plus doctests.
    `cargo check -p streamdeck-client` — ok (11 pre-existing missing-docs
    warnings).
  - 13.2: `npm run test:ci` — 27 files / 124 tests passed; `npm run build` —
    succeeded (production bundle generated).
  - 13.3 manual smoke (device PIN auto/ask pairing, approve/deny/timeout,
    auto-enter + explicit disconnect, profile edit/save/drag/drop, deck
    long-press edit, update check UI in server app and client) requires a
    human with devices/GUI and was not performed by this automated session.
    Related automated coverage exists: device-PIN loopback test
    (`device_pin_pairing_overrides_legacy_and_uses_gui_approval`), console
    approval/timeout tests, `server-picker-page.spec.ts` /
    `startup-auto-connect.spec.ts` auto-enter & disconnect tests,
    `profile-editor-page.spec.ts`, `profile-editor-drag.spec.ts`,
    `deck-page.spec.ts`, `long-press.spec.ts`, `client-update.spec.ts`,
    `status-dot.spec.ts`.
  - 13.4 before/after metrics:
    - `run_session` (was 1,048 lines in `supervisor.rs` 938–1985) is now a
      43-line orchestrator; longest function in `supervisor.rs` is
      `run_connected` at 73 lines (71 code lines) per the re-audit at
      `73d6cb9` (the earlier 58-line figure was stale).
    - `server-app/src/app.rs` 2,589 → 620 lines; pages split: overview 192,
      clients 201, access 485, logs 121, compatibility 157, settings 140;
      plus `state.rs` 238, `widgets.rs` 277, `modals.rs` 590, `capture.rs` 175.
    - Client pages: `deck-page.ts` 1,207 → 288 (+ HTML 251 / CSS 642),
      `settings-page.ts` 767 → 203 (+ HTML 211 / CSS 343),
      `server-picker-page.ts` 817 → 254 (+ HTML 238 / CSS 321),
      `profile-editor-page.ts` 1,281 → 1,056, `action-builder.ts` 909 → 274.
    - Duplicate helpers: `overflow-wrap: anywhere` 9 sites across TS/CSS → 2
      declarations in `styles/base.css` only (`code` + `.wrap-anywhere`);
      duplicated `statusDotClass` computeds 2 → 1 shared `StatusDot`; single
      implementations of `ps_quote`, `allowed_asset_url`, `normalize_version`
      in `streamdeck-update`; single `PROFILE_PRESETS`.
    - Production `let _ =` / `.ok()` (sources scanned up to `#[cfg(test)]`):
      server 66, server-app 18, client-core 23, engine 11, discovery 10,
      input 6, script 8, transport 6, update 1 → 149 total (baseline analysis
      counted ~201 project-wide with a different scan; not directly
      comparable).
  - 13.5: G1–G12 are all DONE; the gate stays open only for the manual smoke
    check in 13.3 (dashboard keeps G13 as TODO).

- **2026-12-21 — G13 re-verification at HEAD `73d6cb9` (13.1, 13.2, 13.4
  re-run; 13.3 still awaits the human smoke check).**
  - 13.1: `cargo clippy --workspace --exclude streamdeck-client
    --all-targets --message-format=short` — 0 warnings (also passes with
    `-D warnings`). `cargo test --workspace --exclude streamdeck-client` —
    315 passed, 0 failed, 3 ignored (2 discovery multicast, 1 loopback).
    `cargo check -p streamdeck-client` — ok (11 pre-existing missing-docs
    warnings).
  - 13.2: `npm run test:ci` — 27 files / 124 tests passed; `npm run build` —
    succeeded.
  - 13.4 metrics re-audited and confirmed: baseline `run_session` 1,048 lines
    at `bb85b20` (938–1985) → 43 lines; longest `supervisor.rs` function is
    `run_connected` at 73 lines (71 code lines) — correcting the earlier
    stale 58-line figure. `server-app` sizes unchanged (`app.rs` 620, pages
    192/201/485/121/157/140, `state.rs` 238, `widgets.rs` 277, `modals.rs`
    590, `capture.rs` 175). Client sizes unchanged (`deck-page` 288 ts +
    251 html + 642 css, `settings-page` 203/211/343, `server-picker-page`
    254/238/321, `profile-editor-page.ts` 1,056, `action-builder.ts` 274).
    `overflow-wrap: anywhere` = 2 declarations in `styles/base.css` only;
    `statusDotClass` single definition; `ps_quote`, `allowed_asset_url`,
    `normalize_version` single definitions in `streamdeck-update`;
    `PROFILE_PRESETS` single definition in `profile-utils.ts`. Production
    `let _ =` / `.ok()` totals 149 (server 66, server-app 18, client-core 23,
    engine 11, discovery 10, input 6, script 8, transport 6, update 1,
    protocol 0) — matches the recorded figures.
  - 13.3: not performed (human with devices/GUI required). A `--capture-ui`
    run of the refactored server-app could not start because the
    already-running server app holds the per-user single-instance lock; the
    harness was left untouched. Automated coverage for the affected flows is
    green in 13.1/13.2 (device-PIN loopback test, console approval e2e,
    `server-picker-page.spec.ts`, `startup-auto-connect.spec.ts`,
    `profile-editor-page.spec.ts`, `profile-editor-drag.spec.ts`,
    `deck-page.spec.ts`, `long-press.spec.ts`, `client-update.spec.ts`,
    `status-dot.spec.ts`).
  - 13.5: remains open until 13.3 is signed off; G1–G12 are DONE.
