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

## Phase 1 — foundation (complete)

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

## Phase 2 — connection, deck, settings (complete, validated on Windows + Android)

- **Server picker** (`/connect`): discovery banners, sorted PC cards with
  trust/online chips, connect, pairing labels, live PC rename (typed
  FormControl), remove-pairing inline confirmation, incompatible services,
  refresh/scan, Switch PC back control.
- **Pairing** (`/pair`): 6-digit PIN entry via reactive FormControl with
  numeric sanitization, submit/cancel, awaiting-approval steps, server/local
  errors, autofocus, mobile layout.
- **Connecting** (`/connecting`): connecting/authenticating/syncing/
  reconnecting/error views, attempt + next-retry metadata, Back to PCs.
- **Deck** (`/deck`): header (status dot, PC name, RTT, ping, settings,
  disconnect), 5x5/5x8 dynamic grid, folder pages via URL query
  (`/deck?folder=a&folder=b`) with reserved Back/Home cells, legacy key
  relocation, key tiles with countdown/flash/toggle/running/unavailable states,
  click/long-press/right-click editing, empty-key creation (now clickable),
  offline/reconnecting/error banners, mobile compact header and landscape grid
  reflow. Folder and route state survive page changes.
- **Settings** (`/settings`): connection details (PC/status/address/server ID/
  protocol), live rename (reactive FormControl), Switch PC, Current page + grid,
  Profiles & layout link, Android keep-screen On/Off wired to
  `StreamDeckNative` (persisted by MainActivity).
- **Navigation**: state-driven redirects use `replaceUrl` (transient
  connecting/pairing entries are not left in history); full-page close/back
  uses router history; Escape backs on secondary routes. Android hardware back
  now returns Settings -> deck, folder -> parent, and exits the app at the root
  deck (validated on-device via Tauri/Wry WebView history).
- Tests: **35 passed / 9 files** (store, navigation, app shell, deck view,
  deck interactions/long-press/folder URL, server-picker helpers, pairing
  submit/awaiting, native bridge).
- Validation:
  - Windows: Tauri dev window pointed at the Angular UI connected to the live
    `anass PC` server; deck, folder/nested folder, Home, Settings and Back were
    exercised end-to-end against real client state.
  - Android (S25, wireless adb): Angular build installed via temporary Tauri
    config; server discovery, connect, deck, folder open/back, Settings,
    keep-screen On/Off, hardware back (Settings -> deck, folder -> root, root
    -> app exit) verified. The signed React APK was then restored on the phone.
- **Tauri CSP finding:** Angular runtime-injects component `<style>` tags.
  Tauri's default CSP nonce injection into `style-src` makes the browser ignore
  `'unsafe-inline'`, so component styles are blocked in production/Android.
  The Angular build must set
  `app.security.dangerousDisableAssetCspModification: ["style-src"]` (keep the
  base CSP with `style-src 'self' 'unsafe-inline'`). Verified on Android;
  required for the eventual Tauri cutover.
- **Angular output path:** production build emits
  `dist/streamdeck-angular/browser/`; Tauri `frontendDist` must point there.

## Phase 3a — Profiles, import/export, pickers (in progress)

- **Profiles** (`/profiles`): root profile list (folder pages excluded), active
  state, Use (activate), Edit, full-page delete link, and a typed reactive
  "New profile" form with presets + custom grid and create-and-edit.
- **Import** (`/profiles/import`): typed merge/replace mode, file picker
  (fs-plugin → Rust fallback), pasted JSON, report toast, error banner.
- **Export** (`/profiles/export`): bundle load, save-to-file fallback, copy
  JSON, manual fallback textarea.
- **Delete confirmation** (`/profiles/:profileId/delete`): full-page route with
  missing-profile handling, busy/error states, back/cancel, replace-navigation
  after delete.
- **Application picker** (`app-application-picker`) and **Hotkey recorder**
  (`app-hotkey-recorder`) full-page components with typed search / chord
  capture, `data-recorder-control` key isolation, Escape cancel, and pure,
  tested mapping helpers (`hotkey-capture.ts`).
- **Deck key edit intent** now routes to `/profiles/:profileId/edit?slot=…&mode=…`;
  the editor page is a placeholder until Phase 3b.
- Tests: **50 passed / 14 files**; production initial bundle 305.23 kB.

## Phase 3b — Profile editor + ActionBuilder (complete)

- **Profile editor** (`/profiles/:profileId/edit`): profile name, grid presets,
  custom columns/rows, key grid with pointer drag/drop swapping, reserved
  Back/Home cells and key shifting for folder pages, inspector with action
  selector, ActionBuilder, label/icon/color overrides, unsaved-change marker,
  save sequencing (folder pages → custom actions → profile), dirty
  `CanDeactivate` guard with full-page discard confirmation, and delete-action
  confirmation via query state.
- **Focus key editor** (query `?slot=N&mode=edit|chooser`, used by deck
  long-press/right-click and empty keys): New key chooser (groups, saved
  actions, PC actions), Edit key with Change action, ActionBuilder/PC action
  preview, label/icon/color, Remove key, Delete action, Save key.
- **ActionBuilder** (`app-action-builder`): 16 create templates, all seven step
  types (script/language/timeout/code, hotkey recorder + media keys, text,
  open URL, launch with app picker/args, wait, switch profile), folder hint,
  add/remove/change steps, feedback/concurrency/initial-active rules, delete
  action. Step/model helpers live in `action-model.ts`.
- `app-application-picker` and `app-hotkey-recorder` are wired into Launch
  steps and Hotkey steps.
- Fix: dynamic `<select>` values now use per-option `[selected]` so step
  types/languages/profiles/actions/icons render the correct initial choice.
- Tests: **63 passed / 17 files** (adds action-model, ActionBuilder, editor
  load/save/dirty-guard/key-editor specs). Production initial bundle 305.82 kB;
  lazy editor chunk 91.24 kB (20.36 kB transfer).
- Live validation: Windows Tauri dev against the real `anass PC` server opened
  the key editor from the deck via right-click, rendered the real custom action
  and ActionBuilder, and switched to the New key chooser (step-type select
  verified). Full-profile editor flows are covered by component tests; live
  full-editor + Android validation and Tauri cutover remain.

Remaining for parity/cutover: live full-editor + Android hardware-back checks
for editor subviews, any observed gaps, Tauri config cutover (CSP
`style-src` exception + `browser` frontendDist), removing React, and final
Windows/Android/macOS validation. The React app remains the shipping UI until
then.
