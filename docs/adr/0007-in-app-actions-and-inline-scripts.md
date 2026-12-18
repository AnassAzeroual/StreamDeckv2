# ADR-0007: App-authored actions and inline scripts (protocol v3)

- Status: Accepted (protocol v3)
- Date: 2026-12-17
- Amends: [ADR-0003](0003-profile-action-split.md) and
  [ADR-0006](0006-realtime-shared-profiles.md) (custom actions are now part of
  the shared/exported deck; the server still owns execution)

## Context

ADR-0003 kept action definitions and script files server-config-owned; ADR-0006
added live shared profiles so Windows and Android show the same keys. Users
then asked for two Stream Deck–style capabilities:

1. a per-key action list with common actions (multi-action, hotkey, text,
   website, application, multimedia, wait, switch profile), and
2. an in-app script editor: write script code directly on a key, save it, and
   have **export** include everything in one file so **import** restores runnable
   actions without creating external script files or editing `server.toml`.

The old workflow required creating a file under `scripts/`, editing
`[[scripts]]`/`[[actions]]` in `server.toml`, restarting the server, and then
binding the action. That is not a Stream Deck–like experience.

## Decision

Add **app-authored custom actions** to the shared deck state and portable profile
bundle (protocol v3), compiled on the server into normal engine actions:

- **Self-contained custom actions.** `CustomAction` = ID/name/icon/color/
  feedback/concurrency plus typed `CustomActionStep`s:
  `script` (inline source + language + optional timeout), `hotkey`, `text`,
  `open_url`, `launch`, `wait`, and `switch_profile`. Multi-actions are simply
  multiple steps. No external file path or `server.toml` edit is required.
- **Inline scripts are stored as source.** The editor saves language + code in
  the action. The server materializes source into a managed
  `<data>/custom_scripts/sdinline.aN.sM.<ext>` directory and runs it with the
  existing hardened script runner (interpreter resolution, timeout, tree-kill,
  bounded logs, per-run logs). Users never manage those files; the source of
  truth is the shared deck state and the exported JSON.
- **Server compilation + live catalog.** On every accepted change the server
  validates, compiles config actions + custom actions into a combined
  `ActionRegistry`, builds a matching managed script runner, and replaces the
  engine registry at runtime. The engine emits
  `CatalogChanged { catalog, state }`; clients replace catalog/action states and
  refresh the key editor, bind pickers, and deck. No reconnect or server restart
  is needed.
- **Per-key actions in the editor.** The key inspector keeps the existing
  design and adds a grouped Action list:
  - saved custom actions,
  - config-defined server actions (bind-only),
  - Create options: inline script, multi-action, hotkey, text, open website,
    open application/file, wait, close window (Alt+F4), play/pause, next/prev
    track, volume up/down, mute, switch profile.
  Selecting a Create option makes a draft custom action bound to the key; the
  inspector shows the action builder (name, feedback, concurrency, steps, code).
  `Save profile` saves dirty custom actions first, then the profile.
- **One-file export/import.** `ProfileBundle` gains optional `custom_actions`
  (inline code included). Export writes profiles + custom actions + source into
  the same JSON file. Import (merge/replace) installs both; the server compiles
  the actions and broadcasts the new catalog, so imported scripts run
  immediately. `ProfilesState` carries `custom_actions` for live sync and
  bootstrap; offline migration uses `--import-profiles` (server restart compiles).
- **RPCs:** `CustomActionSave` (upsert), `CustomActionDelete`,
  `ProfilesImport`/`ProfilesBootstrap` extended with custom actions. Admin/UI
  deletion clears bound keys in the editor and auto-saves the profile.
- **New engine step support:** `open_url`, `launch`, and `switch_profile` are
  first-class engine steps executed by a server `SystemExecutor` (direct
  launch, no shell; OS URL opener; shared active-profile switch). Config
  actions may use them too.
- **Limits:** 64 custom actions, 32 steps/action, 64 KiB inline source, 120 s
  script timeout, 60 s per-step delay, 600 s total delay, 2 MiB bundle, 4 MiB
  frame. Existing script output caps and process-tree kill apply.

## Hotkey recording (editor UX)

Typing chord strings was error-prone and not Stream Deck-like. In the editor, a
Hotkey step's **Key chord** is a button that opens a **Record hotkey** listening
modal:

- Capture uses capture-phase `keydown`/`keyup` listeners, maps `KeyboardEvent`
  `code`/modifier flags to the app's chord vocabulary (letters, digits, F1–F20,
  arrows, Space/Tab/Enter/Backspace/Delete, Home/End/Page, CapsLock, punctuation,
  numpad, media/volume keys), suppresses browser shortcuts while listening, and
  shows held modifiers plus the captured chord and canonical code.
- **Save is never part of the combination:** mouse clicks produce no keydown; key
  events targeting recorder controls (`Cancel`, `Save`, close) bypass capture, so
  tabbing to Save and pressing Enter/Space does not append those keys; and Save
  unmounts the recorder before the profile is saved. Modifier-only input keeps
  Save disabled; Esc cancels only the recorder without closing the editor.
- OS-reserved combinations (Alt+Tab, Alt+F4, Win+L, Ctrl+Alt+Del, …) are
  intercepted before the WebView tries to see them and cannot be captured; the
  modal documents this, and there is no manual-text fallback yet. Android
  recording requires a hardware keyboard (on-screen keyboards emit no hardware
  key events).
- The stored value is still the canonical chord string (for example
  `ctrl+shift+f9`); the wire/protocol shape is unchanged.

## Step timing (wait-before)

App-authored step `delay_ms` is a **wait-before** delay: the compiler emits
`Wait { ms: delay_ms }` immediately before the step (for example, a Hotkey
`mute` with `delay_ms = 5000` waits five seconds, then mutes). The editor labels
it **Wait before (ms)**; add a `wait` step to pause after a step. This was chosen
after the initial after-step implementation made a 5 s Mute delay appear ignored
because the mute fired immediately and only the run's completion was delayed.
Config-defined `[[actions.steps]]` keep their after-step semantics; the wire
field name stays `delay_ms` so existing stored actions need no migration.

## Wait countdowns on keys (protocol v4)

Long waits (for example `Wait before 5000` on Mute) need visible progress, and the
key icon is the natural place for it. The engine announces each wait:
`ActionCountdown { action_id, remaining_ms }` when a delay starts and again with
`0` when it ends/cancels; explicit `wait` steps, app-authored wait-before delays,
and config `delay_ms` all go through the same signal. The actor keeps active
countdowns separate from durable action state (no `StateRevision` churn) and
includes remaining milliseconds in `StateSnapshot.countdowns` (and catalog-change
snapshots) so a late subscriber or reconnect mid-wait resumes correctly.
Clients anchor the remaining time on receipt and tick locally; `KeyView` exposes
`countdown_seconds = ceil(remaining_ms / 1000)`, and the UI replaces the key icon
with that number while it is present. Because the event variant cannot be
decoded by older peers, the wire version is bumped to 4 (ALPN `streamdeck/4`,
mDNS `pv=4`, `protocol_version=4`).

## Folder actions and Back navigation (protocol v5)

Stream Deck-style folders are a navigation concept, not an executable action.
The design reuses the shared profile store as the folder content model:

- A new `CustomActionStep::Folder { profile_id }` variant identifies the folder
  page. A folder action must contain exactly that one step; the server validates
  that the target profile exists at compile time (save/import/bootstrap) and
  compiles the action to a no-op so a stray `Execute` cannot open or run anything
  locally. Clients intercept folder keys and navigate instead of sending Execute.
- The Folder template allocates a fresh profile ID. On first save, the client
  creates an empty profile with the parent profile's grid/appearance, then the
  folder action, then binds the key in the parent profile (the server's
  compiler-backed validator rejects a folder action whose page does not exist).
- Folder pages are ordinary shared profiles: they sync live, export/import, and
  can hold keys added with the normal editor. They are hidden from the root
  profile picker because their IDs are the targets of folder actions; the
  Profile Manager lists top-level profiles only.
- Folder navigation is **client-local** (a UI folder stack), so the shared
  active root profile is unchanged and two clients may browse different folders.
  Every folder view always renders the full grid with a Back button in the first
  grid cell (client-rendered; never stored as a key, never deletable); Back pops
  one level. When the folder depth is greater than one, a second fixed **Home**
  key in cell 2 jumps directly to the root deck. The folder profile reserves the
  leading cells for these navigation keys, so configured folder keys are displayed
  one cell later at depth 1 and two cells later at depth 2+ (legacy first-cell keys
  move to later cells, no data migration); remaining cells show as normal empty
  keys. The editor reserves the same cells (slot 1 Back; slot 2 Home when nested).
  Both root and folder headers show a configured-key count chip (`keys / grid
  slots`). Keys can be reordered inside the editor by hold-drag: dropping on an
  empty cell moves, dropping on an occupied cell swaps; fixed navigation cells
  are not drop targets and drags persist only on Save profile (pointer events for
  mouse and touch).
- `Edit folder` opens the normal profile editor against the folder profile.
  Deleting a folder action clears its keys, deletes the folder page unless
  another folder action still targets it, and refreshes clients.
- Because the new step variant cannot be decoded by older peers, the wire
  version is bumped to 5 (`ALPN streamdeck/5`, mDNS `pv=5`,
  `Hello.protocol_version=5`).

## Security / trust changes

This intentionally changes the earlier "profiles never contain code" property:

- A **paired client can author actions/scripts** that run with the server
  user's privileges when pressed. Pair only trusted devices. Imported bundles
  can install code; the UI warns, requires an explicit import action, and never
  auto-runs scripts on import. The server is still the only executor; no code
  runs on the client.
- Profiles/bundles remain free of tokens, pairings, and server config; config
  actions/scripts are **not** exported (their files/paths are PC-specific).
- Existing safeguards remain: validation, size limits, interpreter allow-list
  (Python/PowerShell/sh/bash), timeouts, process-tree kill, bounded output,
  server logs, and path containment for config scripts. Launches are direct
  argv (no shell interpolation); URLs are restricted to http/https.
- Granular authoring roles/approval (e.g., Windows-only authoring or PC
  approval per action) are future hardening; today all paired clients share the
  existing "trusted controller" authority.

## Consequences

Positive:

- A user can add a key, choose a Stream Deck-style action, write/edit script
  code in the app, save, and press it — no external script or config editing.
- Windows and Android see new actions and keys live; active profile switching is
  itself an action.
- Exporting a profile produces one JSON file containing everything needed to
  run the custom actions elsewhere; importing it makes them work immediately.
- The existing action engine (state, toggle, concurrency, feedback, dedupe,
  cancellation, logs) is reused for custom actions.

Negative / trade-offs:

- Presentation-only profiles are no longer a strict guarantee; a bundle is now
  executable content and must be treated like code. Documentation, UI, and the
  threat model are updated accordingly.
- Custom actions are per server instance; config actions remain PC-specific and
  are not portable.
- Not yet covered from the Stream Deck action catalog: folders/pages,
  multi-action switch, random action, key logic, soundboard, hardware controls
  (timer/brightness/sleep/show-hide), custom image icons, press-hold-release
  triggers, per-key parameters, and third-party plugins.
- Inline scripts are materialized as managed files under the server data dir
  (implementation detail); deleting a custom action removes it from the catalog
  but in-flight runs follow last-writer-wins semantics.

## Alternatives considered

- **Edit `server.toml`/`scripts/` from the UI and restart:** rejected; no live
  catalog, not one-file portable, and requires external script authoring.
- **Embed code directly in each key binding instead of actions:** rejected;
  duplicates state/toggle semantics and prevents reuse across keys/clients.
- **Client-side script execution:** rejected; Android cannot access PC input or
  files, and it would bypass the server trust model.
- **Separate plugin SDK/marketplace now:** rejected as much larger scope; typed
  built-in steps + inline scripts cover the requested actions first.

## Follow-ups

- Authoring approval/roles, optional "Windows/local authoring only" policy.
- Folders/pages, press/hold/release triggers, per-key parameters, custom image
  icons, and a plugin/extension model.
- Test-run button and in-app log viewer for custom actions.
- Action/script sync across separate PC servers (export/import is the current
  path).
