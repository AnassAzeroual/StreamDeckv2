# ADR-0001: Tauri v2 + React/TypeScript for the Android client

- Status: **Superseded (UI framework only)** — Tauri v2 + type-safe typed IPC stays;
  the React 19 frontend was replaced by **Angular 22** (standalone, zoneless,
  signals, typed reactive forms, lazy router) on 2026-12-19. See
  [ADR-0001 UI supersession note](#ui-supersession-2026-12-19) and
  [the Angular migration audit](../angular-migration-audit.md).
- Date: 2026-12-17 (UI framework superseded 2026-12-19)

## Context

The Android client (Samsung S25 Ultra first) needs a responsive, touch-first
dynamic grid, profile editing/import/export, and live visual feedback. The brief
allows either Iced (pure Rust) or Tauri v2 (WebView UI + Rust backend). All
networking, discovery, TLS pinning, and secret handling should stay in Rust for
safety and reuse. The PC server is native Rust.

## Decision

Use **Tauri v2 (2.13.1) with a React 19 + Vite + TypeScript frontend** and a Rust
backend. Business logic lives in a UI-agnostic `streamdeck-client-core` crate;
the Tauri shell contains only typed IPC, platform glue, and Android integration.
Discovery, QUIC transport, pairing/token storage, profile validation, and state
projection are Rust.

## UI supersession (2026-12-19)

The Tauri shell, typed commands/events (`bindings.ts`), Rust `client-core`,
Android overlay and protocol are unchanged. The React 19 + Vite UI was replaced
by Angular 22.3.4 in `apps/client/src` (standalone components, zoneless change
detection + signals, typed reactive forms, lazy router with guards,
component-scoped styles; Vitest tests). Rationale and audit:
[`docs/angular-migration-audit.md`](../angular-migration-audit.md). The original
React decision record below is retained for history.

## Consequences

Positive:

- First-class Android build tooling (`tauri android init/dev/build`), permissions,
  and native file dialogs; WebView is always available on Android.
- Fast iteration on grid layout, themes, animations, and profile editing with
  strict TypeScript and typed IPC (`tauri-specta`).
- Rust remains the security boundary: the WebView never opens sockets or handles
  tokens; capabilities are least-privilege.
- `client-core` is reusable by a future Iced/desktop/CLI client.

Negative / risks:

- WebView startup/rendering overhead and memory use vs a native/Iced UI; acceptable
  for a control surface.
- Tauri 2.13.1's Android template targets SDK 37, so Android 17
  `ACCESS_LOCAL_NETWORK` must be declared and requested at runtime; a Kotlin
  `MainActivity` addition is required for `MulticastLock` and the permission.
- tauri-specta v2 is an RC; exact versions are pinned, bindings are committed, and
  a thin DTO layer plus a `ts-rs` fallback limit the blast radius.
- WebView/LAN networking remains Rust-side, so no cleartext HTTP or JS socket
  permissions are needed.

## Alternatives considered

- **Iced:** pure Rust, attractive, but no first-class Android packaging; text
  input, file dialogs, lifecycle, and WebView-free Android builds would be a
  research project. Kept as a possible future desktop client over `client-core`.
- **Native Android (Kotlin/Compose) with Rust JNI:** most native UX, but duplicates
  UI and networking glue and adds JNI/NDK complexity; violates the "Rust system"
  cohesion goal.
- **Tauri with shared specta annotations on all protocol types:** tighter type
  sharing but requires annotating custom-serde newtypes and couples protocol to
  specta; chose narrow shell DTOs instead.

## Follow-ups

- Commit `bindings.ts`; CI regenerates and diffs.
- Validate Android build, MulticastLock, and API 37 permission on device.
- Keep scripts/files access out of the WebView; only profile JSON via dialog+fs.
