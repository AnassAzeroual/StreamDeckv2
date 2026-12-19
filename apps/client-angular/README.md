# StreamDeck Angular client (migration in progress)

Angular **22.3.4** implementation of the StreamDeck v2 client UI, built in
parallel with the existing React app in `apps/client`. Tauri still points at the
React app until the Angular UI reaches feature parity; see
`docs/angular-migration-audit.md` for the full audit, architecture, route map,
risk register and phased plan.

## Toolchain

- Angular CLI **22.3.2**, TypeScript **6.0.x**, Vitest (Angular CLI default).
- Node: use **26.10.0** (`.nvmrc`; `nvm use`) or a supported Node ≥24.15.
  Angular 22 does not officially support Node 25; builds print a warning there.
- Tauri API/plugin versions match the React app (`@tauri-apps/api` 2.13.0,
  dialog 2.9.0, fs 2.8.0).

## Commands

```powershell
nvm use
npm install
npm start            # ng serve
npm run build        # production build -> dist/streamdeck-angular
npm run test:ci      # Vitest unit/component tests
npm run icons:generate  # regenerate static Lucide icon data
```

## Phase 1 status (foundation)

Implemented and verified:

- Angular 22 standalone bootstrap, explicit `provideZonelessChangeDetection()`,
  global error listeners + recoverable `AppErrorHandler` UI, lazy router with
  guards and connection-state -> route synchronization.
- Typed API facade (`core/api`): tauri-specta `bindings.ts` copied unchanged,
  `ClientApi` service with Result unwrapping, `ApiError`, import/export file
  fallbacks (fs plugin -> Rust fallback), single canonical event invalidation +
  feedback bridge.
- `ClientStore` signal store: snapshot, boot/sync/live-update errors,
  coalesced (80 ms) event refresh, request sequence guard, feedback toasts,
  computed connection/deck/profile selectors.
- Static icon component (no `lucide-react`/`lucide-angular` runtime; generated
  from Lucide icon data for the 64 icons in use).
- Core UI primitives: `PageFrame`, `StatusScreen`, `Banner`, `Spinner`, `Toast`,
  common control styles and design tokens.
- Route skeleton for `/connect`, `/pair`, `/connecting`, `/deck`, `/settings`,
  `/profiles` with lazy placeholders; boot/error/starting states are real.
- Tests: store coalescing/stale-response/error/toast behavior, connection
  routing, and app-shell error screens (15 tests).

Not yet ported (next phases): real ServerPicker/Pairing/Connecting views, deck
header/grid/key tiles/folders/feedback, Settings + keep-screen bridge, Profiles
+ import/export, ProfileEditor, ActionBuilder, app picker, hotkey recorder,
Android hardware-back bridge, Tauri/Android cutover. The React app remains the
shipping UI until parity sign-off.
