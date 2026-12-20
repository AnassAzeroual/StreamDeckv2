# StreamDeck client (Tauri v2 + Angular 22)

Android (and desktop) StreamDeck client. The Rust core (`streamdeck-client-core`)
handles discovery, QUIC supervision, pairing, profiles and state projection; the
Tauri shell exposes typed IPC; the UI is an **Angular 22** application.

The frontend was migrated from React 19 to Angular 22 on 2026-12-19. See
[`docs/angular-migration-audit.md`](../../docs/angular-migration-audit.md) for the
audit, architecture, parity checklist and validation record. The Rust server,
protocol, Tauri commands/events and Android native bridge are unchanged.

## Toolchain

- Angular **22.3.4** / CLI **22.3.2**, TypeScript **6.0.x**, Vitest.
- Node **26.10.0** (`.nvmrc`; run `nvm use`) or a supported Node ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â°ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¥24.15.
  Angular 22 does not officially support Node 25; use 24.15+ or 26+.
- Tauri **2.13.1**, `@tauri-apps/api` 2.13.0, dialog 2.9.0, fs 2.8.0.
- Icons: static Lucide icon data vendored in `tools/icon-source.json` (ISC);
  `npm run icons:generate` regenerates `src/app/core/ui/icon-nodes.generated.ts`.
  No `lucide-react` / `lucide-angular` runtime dependency.

## Commands

```powershell
nvm use
npm install
npm start              # Angular dev server on http://localhost:4200
npm run test:ci        # Vitest unit/component tests
npm run build          # Angular production build -> dist/streamdeck-angular/browser
npm run tauri dev      # desktop shell (starts Angular dev server automatically)
npm run tauri build    # Windows desktop bundles (NSIS/MSI)
npm run android:apk    # signed release APK (aarch64; requires Android env, see docs/android-setup.md)
npm run icons:generate # regenerate static Lucide icon data
```

Android fast iteration (local): set `CARGO_PROFILE_RELEASE_LTO=false`,
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`, `CARGO_INCREMENTAL=1`, then
`npm run android:apk` (~30 s warm on this machine). Normal release profile stays
`opt-level=3`, `lto="thin"`, `codegen-units=1`, `strip=true`.

## Architecture

```
src/
  main.ts, index.html
  styles/tokens.css, styles/base.css     # design tokens + shared controls
  app/
    app.ts/html/css, app.config.ts       # shell, boot/UI-error screens, route sync
    app.routes.ts                        # lazy routes + connection/dirty guards
    core/
      api/       bindings.ts (generated), client-api, event-bridge, api-error
      state/     client-store (signals + coalesced refresh), navigation, folders
      guards/    connection-guards
      platform/  native-bridge (Android keep-screen / StreamDeckNative)
      ui/        PageFrame, StatusScreen, Banner, Spinner, Toast, Icon, AppErrorHandler
    features/
      connection/  server picker, pairing, connecting
      deck/        deck page + pure deck-view helpers
      settings/    settings page
      profiles/    profiles, import/export/delete, profile editor, key chooser,
                   ActionBuilder + action model, app picker, hotkey recorder
```

Key practices:

- Standalone bootstrap + `provideZonelessChangeDetection()` (no zone.js),
  signals (`signal`/`computed`/`effect`/`input`/`output`), `inject()`, new control
  flow (`@if`/`@for`/`@switch`/`@let`), typed reactive forms (PIN, rename, create
  profile, import mode), lazy `loadComponent` routes with functional guards.
- One canonical Tauri snapshot event + feedback; event bursts debounce to one
  `getAppSnapshot()` call and a request-sequence guard drops stale responses.
- Full-page routed UI (no popups): connection pages, deck, settings, profiles,
  import/export, delete confirmation, editor, focus key editor via query
  `?slot=N&mode=edit|chooser`; Android hardware back follows WebView history
  (Settings ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ deck, folder ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ parent, root deck ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ exit). State-driven redirects
  use `replaceUrl` so transient states never pollute history.
- Folder navigation is URL query (`/deck?folder=a&folder=b`).
- **Key chooser (add/edit key)** lists the PC's installed applications
  (`snapshot.applications`, enumerated on the server per OS: Windows Start
  Menu/UWP, macOS `/Applications` + `/System/Applications` + `~/Applications`,
  Linux `.desktop`) in an **Installed apps** category: a searchable launcher
  grid (name match, also path/args) with **real app icons extracted by the
  server's OS** (64Ãƒâ€”64 PNG data URLs), full app names wrapping instead of
  truncated paths, and a result count. Selecting an app creates a ready-to-save
  Launch action (name/path/args prefilled) and opens the key editor. Every
  chooser category is collapsible; headers pin flush to the top of the page body
  while scrolling (the apps search bar pins under its header); open/closed state
  persists in `localStorage` (`streamdeck.keyChooser.collapsedSections`).
- **App icons are lazy and optional:** the protocol carries an optional
  `icon` data URL per application in `hello_accepted` (bounded and additive;
  protocol stays v6). Icons are **not** in `AppSnapshot`, so event-driven
  refreshes stay small; `get_application_icons` fetches them once per app set,
  and `ClientStore` caches the `path`/`args` Ã¢â€ â€™ icon map. Missing or malformed
  icons fall back to deterministic coloured monogram tiles. Windows extracts
  shell icons (including packaged apps) via a PowerShell/C# helper; macOS uses
  a best-effort AppKit batch (not locally validated); Linux currently reports no
  icons.
- **OS actions category:** the server sends platform-appropriate OS actions in
  `hello_accepted.system_actions` (Windows: Lock, Sleep, Sign out, Restart,
  Shut down; macOS: Lock, Sleep, Log out, Restart, Shut down; Linux: Lock, Sleep,
  Restart, Shut down). The old generic **Switch user** (`tsdiscon`) action was
  removed because it only returned to the sign-in/lock screen and read as a
  lock; signed-in session switching is handled by **User accounts**. The chooser renders them first, collapsible and sticky
  like every other category; choosing one creates an editable Launch action from
  the server's target/args. Nothing executes until the bound key is pressed.
  Older servers omit the list and the category is hidden.
- **User accounts category:** when the Windows switch helper is installed, the
  server advertises only the local accounts that currently have a **signed-in**
  session (`user_accounts` in `hello_accepted`: `{ name, session_id,
  session_state }`). The chooser's **User accounts** section lists them with
  their session state; there are **no password fields and no auto-login**:
  - **Switch** creates a password-less `switch_session` key (via `tscon`) that
    keeps both sessions and their apps running.
  - With two or more signed-in accounts, **Use toggle** creates the one-key
    **Switch user** action (`toggle_session`): it switches to the other
    signed-in account and back on the next press.
  - Accounts that are not signed in are not listed and can't be switched to; no
    key can sign out the current user. Sign in to the other account in Windows
    first, then reconnect the app to refresh the list. See
    `apps/server/windows/README.md`.
- **Key-press feedback:** tapping/clicking a deck key plays the bundled click
  sound (`public/sounds/key-click.mp3`) on Windows and Android normal ringer
  mode. On Android vibrate mode the native bridge (`StreamDeckNative.keyFeedback`)
  performs an 18 ms haptic tick and no sound plays; on Android silent mode both
  sound and vibration are skipped. Long-press edits and right-clicks are silent.
  Key-press audio is wired through the `KeyFeedback` service; `NativeBridge`
  defaults to sound on desktop/browser.
- Editor dirty state is protected by a `CanDeactivate` guard + full-page discard
  confirmation; delete action uses a back-dismissable `?confirm=delete-action`
  query. Closing the key editor while dirty prompts first (no history pop);
  discard from X/Cancel returns via history, while a guard-blocked hardware back
  navigates explicitly to `/deck` (preserving the folder query) or `/profiles`.
  This avoids a WebView quirk where `history.back()` after a canceled popstate
  did nothing.
- Component-scoped styles plus shared tokens/base controls; responsive mobile
  header, safe areas, landscape CÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂRÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢RÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂC deck reflow, keep-screen bridge.

## Tauri/WebView gotchas

- **CSP:** Angular injects component styles at runtime. `tauri.conf.json` keeps
  `style-src 'self' 'unsafe-inline'` and sets
  `app.security.dangerousDisableAssetCspModification: ["style-src"]` so Tauri's
  nonce injection does not suppress `'unsafe-inline'` (which would block
  component styles). Script CSP stays strict (`'self'`).
- Angular production output lives in `dist/streamdeck-angular/browser/`;
  `frontendDist` points there. Dev server port is 4200.
- Android keep-screen is persisted in `MainActivity` SharedPreferences and read
  through `window.StreamDeckNative`; `NativeBridge` degrades gracefully in
  browser previews/desktop.

## Tests and validation

- **75 tests / 17 files** (`npm run test:ci`): store coalescing/stale responses,
  navigation state, app shell, deck view/interactions/folder URL, server-picker
  helpers, pairing, native bridge, profiles create/activate/edit/delete,
  application picker, hotkey capture/recorder, action model/ActionBuilder,
  profile editor load/save/dirty guard/key editor.
- Production build: ~306 kB initial (83.7 kB transfer), lazy editor ~91 kB.
- Validated on Windows (Tauri dev + production exe/NSIS) and Android S25
  (Angular APK): discovery/connect, deck + folders, Settings + keep-screen,
  profiles/import/export, key editor, ActionBuilder, dirty guard, delete-action
  confirmation, hardware back, and external action execution. See the migration
  audit for the detailed log.





