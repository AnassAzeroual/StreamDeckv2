# StreamDeck v2

A local-first, cross-platform **virtual Stream Deck**: a native Rust PC server
(Windows, Linux, macOS) + an Android client (Tauri v2 + Rust core, optimized for
Samsung S25 Ultra). PCs are discovered on the LAN with mDNS, controlled over
QUIC/UDP with TLS pinning and pairing, and buttons bind to server-side actions
that run keyboard/mouse macros or external Python/Shell/PowerShell scripts.

> **What this repository is:** the complete architecture/blueprint (the requested
> deliverable) plus a working reference implementation: engine, PC server (mDNS,
> QUIC, pairing, scripts/macros, state sync), client core, typed Tauri/Angular 22
> UI, and an Android app validated on a Samsung S25 Ultra running Android 17.
> Hardening, packaging, and remaining device checks are tracked in
> [docs/roadmap.md](docs/roadmap.md) and
> [docs/device-validation.md](docs/device-validation.md). Start with
> [docs/architecture.md](docs/architecture.md), then the roadmap.

---

## Download (GitHub Releases)

Prebuilt downloads are attached to the latest GitHub Release:

**https://github.com/AnassAzeroual/StreamDeckv2/releases/latest**

| Platform | Asset | Notes |
|---|---|---|
| **Windows client** | `streamDeckv2-client-windows-64-<version>.exe` | Unsigned: SmartScreen may ask **More info → Run anyway**. **Double-click the client exe**: it installs itself to `%LOCALAPPDATA%\StreamDeck\Client`, creates Desktop + Start Menu shortcuts, registers an **Apps & Features** uninstall entry and starts. Uninstall from **Settings → Apps → Installed apps → StreamDeck**, or run `streamdeck-client.exe --uninstall`. |
| **Windows server** | `streamDeckv2-server-windows-64-<version>.exe` | The native **GUI server app**. **Double-click it**: it installs itself to `%LOCALAPPDATA%\StreamDeck\Server`, keeps config/data, creates Start Menu/Desktop/Startup shortcuts and starts. No CMD/PowerShell command or separate CLI is needed. |
| **Android** | `streamDeckv2-android-<version>.apk` | arm64-v8a release-optimized APK (~12 MB), signed with the Android debug key for sideloading; allow install from unknown sources. On Android 17+ allow **Nearby devices** for discovery. v0.4.10+ supports **Scan QR code instead** on the pairing page (camera permission is requested on first use). Keeps the screen on while the deck is in the foreground; rotating the phone reflows only the keys while the header stays unchanged. |
| **macOS client** | `streamDeckv2-client-macos-64-<version>.dmg` | Universal **Apple Silicon (M1–M6) + Intel** DMG, built by `release-macos.yml` and checksummed by a matching `.dmg.sha256`. Self-signed after v0.4.30 (not notarized): right-click → **Open** on first launch. See [docs/macos.md](docs/macos.md). |
| **macOS server app** | `streamDeckv2-server-macos-64-<version>.dmg` | Universal **Apple Silicon (M1–M6) + Intel** server control center + CLI in the DMG. Self-signed after v0.4.30 (not notarized): right-click → **Open**, then grant **Accessibility** for input actions and **Local Network**. See [docs/macos.md](docs/macos.md). |
| **Linux** | build from source | See [docs/configuration.md](docs/configuration.md) and the quickstart below. |

Each release also includes `SHA256SUMS.txt` and a macOS `.dmg.sha256`. This
Current builds speak **protocol v8, v9 and v10** so older clients can reconnect and update.
Download matching or newer compatible versions together. The repository and
releases are public.

## What's new in v0.4.43

- **Maintenance rebuild of v0.4.42** — same features and protocol v10.
- **Updater reliability fix:** the public latest-release lookup now sends a
  cache-busting query so GitHub's cached `/releases/latest` redirect can't keep
  serving the previous tag after a release is published. No extra packages.
- Published to exercise the existing built-in updater: installed **0.4.42** clients
  and server apps can update to **0.4.43** using their own update buttons, with no
  extra packages or dependencies.
- macOS uses the native curl/hdiutil/shasum updater; Windows uses PowerShell;
  Android uses its built-in GitHub APK downloader. See
  [docs/release-v0.4.43.md](docs/release-v0.4.43.md).

## What's new in v0.4.42

- **Layout manager page:** arrange the deck on a custom grid — columns/rows
  (1–8), column/row weights, cell gap, spans, positions, and empty spacer cells.
  The RØDECaster-style studio template preserves existing keys and adds
  controller placeholders. See [docs/release-v0.4.42.md](docs/release-v0.4.42.md).
- **Interactive swipers:** Volume and Brightness controllers can be dragged
  vertically or horizontally. macOS volume uses native media keys so the system
  volume HUD appears; brightness uses the macOS brightness keys (Accessibility).
  Windows and Linux targets are supported as well.
- **Controllers, key slots & naming:** decorative controllers ignore taps
  (long-press/right-click edits), key slots open the action chooser, and
  swipers are automatically named **Volume** / **Brightness**.
- **New Fader icon:** selectable in the controller icon picker, used by the
  studio template faders; a detailed SVG illustration is in `docs/icons/`.
- **Protocol v10:** key placement/role/layout options and the `SetSwiper`
  control RPC. v8/v9 clients still connect and receive a compatible view;
  update all devices together to use layout/swiper features.

## What's new in v0.4.32

- **Rolling protocol compatibility (v8 + v9 + v10):** the client and server
  speak v8, v9 and v10. The server advertises legacy v8 and v9 mDNS aliases beside
  its normal v10 advertisement, so older clients can reconnect and receive the
  update hint instead of getting stuck at protocol mismatch. Older clients get a
  compatible view: fields they cannot decode are omitted or downgraded, and
  server-owned repeat/animation/appearance/None choices are preserved when
  older clients save or import actions.
- **Update check is independent of the connection:** it starts at app startup
  and the server picker shows an **Update available** banner. A
  protocol-incompatible macOS server appears as an **Update required** card with
  its protocol mismatch explained and a **Download compatible version** button.
- **Rolling support window:** current + previous two protocol versions, at most
  three. A future v8 must support v8, v7 and v6. The update path does not depend
  on this window.
- See [docs/release-v0.4.32.md](docs/release-v0.4.32.md).

## What's new in v0.4.31

- **Repeating actions:** turn on **Repeat until stopped** and set **Repeat
  after (ms)**. The action waits with a countdown on the key and runs again.
  Pressing it again stops the script/countdown. See
  [docs/release-v0.4.31.md](docs/release-v0.4.31.md).
- **Installed-language feedback:** unavailable script languages are shown as
  disabled `(not installed)` choices based on server feedback.
- **Stable macOS signing:** releases use a persistent self-signed
  `StreamDeck Local Code Signing` certificate so Accessibility/Local Network
  grants survive compatible updates.
- **Protocol v7:** update the server and all clients together; v0.4.30 clients
  cannot connect to a v0.4.31 server.

## What's new in v0.4.30

- **macOS parity and hardening:** platform-aware editor defaults, nested app
  discovery, legacy app-choice highlighting, reliable system actions that
  report localized permission failures, and automatic opening of the
  Accessibility / Device Control and Data Access page when permission is
  missing or an action fails.
- **Native macOS updates:** server and client updates use curl, shasum,
  hdiutil, ditto, and LaunchServices instead of the Windows PowerShell path.
  Server config and scripts are preserved across an update.
- **Quality:** portable Rust launch tests, exact permission-log regression
  coverage, repaired documentation, and pull-request CI across Ubuntu, Windows,
  macOS, Angular tests, and the production build. See
  [docs/release-v0.4.30.md](docs/release-v0.4.30.md).

## What's new in v0.4.29

- **macOS server app release:** a universal `StreamDeck-Server-App` DMG with the
  native server control center, server CLI, Info.plist, icon and bundled
  default config.
- **Universal macOS client and server:** each binary contains native **arm64**
  (Apple Silicon M1–M6) and **x86_64** (Intel) slices. See
  [docs/macos.md](docs/macos.md) and
  [docs/release-v0.4.29.md](docs/release-v0.4.29.md).

## What's new in v0.4.28

- **Actually fix the Android QR scan crash:** R8 was dropping the no-argument
  constructors of ML Kit's manifest-discovered component registrars, leaving
  `SharedPrefManager` absent. `InputImage.fromMediaImage()` then threw a
  `NullPointerException` on the first camera frame. A ProGuard keep rule now
  retains every `ComponentRegistrar` constructor. See
  [docs/release-v0.4.28.md](docs/release-v0.4.28.md).

## What's new in v0.4.27

- **Mobile layout:** portrait no longer stretches a 5 × 3 clean Home into huge
  tall keys; the grid preserves its aspect ratio and centres. The import
  offer text now wraps properly with buttons below on phones. Header spacing
  accounts for the fullscreen and update buttons.
- The QR scanner workaround previously listed here did not fix the crash; it
  is superseded by the v0.4.28 R8 keep-rule fix.

## What's new in v0.4.26

- **Fix first-time server installs for a fresh Windows profile:** the installer
  validated the generated config before creating its `scripts` directory,
  failing before shortcuts or launch. The install layout now exists before
  validation, and configured scripts copy into the pre-created empty root.
  This is the fix for the KOCO-session installation failure. See
  [docs/release-v0.4.26.md](docs/release-v0.4.26.md).

## What's new in v0.4.25

- **Full-screen deck mode:** a new window button in the deck header enters
  fullscreen and hides the header; the grid uses the full window area. A small
  floating eye button (or Escape) restores the header and exits fullscreen.
  See [docs/release-v0.4.25.md](docs/release-v0.4.25.md).

## What's new in v0.4.24

- **Fix long-idle Android reconnect giving up:** a Hello RPC timeout during
  automatic reconnect was classified as fatal, ending the supervisor after
  one 5-second attempt. Transient Hello/timeout failures now return to the
  bounded reconnect loop in the Reconnecting state. See
  [docs/release-v0.4.24.md](docs/release-v0.4.24.md).

## What's new in v0.4.23

- **Fix Android server-hint update button:** `NativeBridge.applyServerUpdateHint`
  now calls `applyUpdateHint` on the injected `StreamDeckNative` bridge object
  instead of invoking a detached method. Detached Android WebView Java-bridge
  calls threw “Java bridge method can't be invoked on a non-injected object”,
  which silently prevented the server-hint download path. Added a
  receiver-sensitive regression test. See
  [docs/release-v0.4.23.md](docs/release-v0.4.23.md).

## What's new in v0.4.22

- **Fix Wait style resetting after save:** the client's typed Tauri save
  mapping now keeps the selected `style` on Wait steps instead of rebuilding
  them without it. Added a regression test for the save payload. See
  [docs/release-v0.4.22.md](docs/release-v0.4.22.md).

## What's new in v0.4.21

- **Wait/Timer appearance:** each Wait step has a **While running** style —
  Ring + countdown, Progress bar, Pulse animation, Number (default) or None —
  plus quick duration presets (10 s to 10 min). Built-in Timer now defaults to
  Ring + countdown. See [docs/release-v0.4.21.md](docs/release-v0.4.21.md).

## What's new in v0.4.20

- **Android update-hint install fixed and verified on device:** the native hint
  bridge returns an explicit `ok`/`rejected` string (legacy boolean still
  accepted), an already-available native download is no longer cancelled by a
  hint-result mismatch, and the `streamdeck-update` log records the hint,
  download URL and HTTP response. See
  [docs/release-v0.4.20.md](docs/release-v0.4.20.md).

## What's new in v0.4.18

- **Android update-hint diagnostics:** logcat now records the hint handoff,
  native update phase, download start/URL and HTTP response to isolate failures
  where the UI shows “Downloading…” without a native download. See
  [docs/release-v0.4.18.md](docs/release-v0.4.18.md).

## What's new in v0.4.17

- **Android update-hint install fix:** the native `applyUpdateHint` bridge now
  returns an explicit string result, the JS bridge accepts both the new string
  and legacy boolean, and an already-available native update is no longer
  aborted when hint preparation reports a problem. This fixes the stuck
  “Downloading StreamDeck …” toast where no download thread started. See
  [docs/release-v0.4.17.md](docs/release-v0.4.17.md).

## What's new in v0.4.16

- **Stream Deck built-ins in the key chooser:** a new **Stream Deck** group with
  **Timer** (5-minute editable countdown using the Wait step), **Brightness up**
  and **Brightness down** (per-OS best-effort commands; WMI on Windows,
  brightness keys on macOS, `brightnessctl`/`xbacklight`/`light` on Linux) and
  **Sleep** (existing OS action). Virtual Stream Deck show/hide is intentionally
  not included in this basic set. See
  [docs/release-v0.4.16.md](docs/release-v0.4.16.md).

## What's new in v0.4.15

- Patch-bump verification release for the v0.4.14 server-driven update sync.
  No protocol or feature behavior changed beyond the version number. See
  [docs/release-v0.4.15.md](docs/release-v0.4.15.md).

## What's new in v0.4.14

- **Update sync fix:** the server app's 20-second check now uses GitHub's public
  `releases/latest` redirect instead of the rate-limited REST API, so it no
  longer consumes the quota clients need. Connected Windows/Android clients
  use the server's reported app version as an update hint if their own GitHub
  check fails; installing from that hint builds the deterministic allowlisted
  release URL without another API call. See
  [docs/release-v0.4.14.md](docs/release-v0.4.14.md) for the root cause,
  compatibility note (older clients need one manual update), and verification.

## What's new in v0.4.13

- **Client version is visible in the apps:** Windows and Android show a compact
  `v0.4.13` badge next to the connected server name in the deck header, and
  `· StreamDeck v0.4.13` in the PC-picker subtitle. The value comes from the
  client's own build version and updates automatically in each release. See
  [docs/release-v0.4.13.md](docs/release-v0.4.13.md).

## What's new in v0.4.12

- **Server app checks for updates every 20 seconds** (and immediately at
  launch). A newly published release shows the header **↓ Update x.y.z** button
  without restarting; installation still requires clicking the button. Checks
  use GitHub ETag / `If-None-Match` so unchanged results return `304 Not
  Modified` and do not consume the unauthenticated API quota. Transient check
  failures keep an already-offered update visible. See
  [docs/release-v0.4.12.md](docs/release-v0.4.12.md).

## What's new in v0.4.11

- **Rename the server from the server app:** open **Server → Settings → Server
  name** on the PC, type a new name (1–48 characters) and click **Rename
  server**. It is saved to the config, updates discovery and is pushed live to
  every connected Windows/Android client.
- **Clients can no longer rename the server:** the rename form was removed from
  client Settings and the PC list, the client RPC/command is gone, and the
  server rejects old client rename requests. Clients show the name read-only
  and update automatically when the server is renamed. See
  [docs/release-v0.4.11.md](docs/release-v0.4.11.md).

## What's new in v0.4.10

- **QR-code pairing on Android:** the server app now shows a scannable QR beside
  the rotating legacy PIN on the first-run page and on Access & PINs. In the
  Android pairing page tap **Scan QR code instead**, allow camera access, and
  point at the QR; the PIN is submitted automatically for the selected server.
  PC approval is still required. The QR is short-lived and contains no token or
  long-lived secret. Windows keeps PIN entry. See
  [docs/release-v0.4.10.md](docs/release-v0.4.10.md).

## What's new in v0.4.9

- **Fresh servers start clean:** a new data directory gets one empty `Home`
  profile (5 x 3 keys, no actions/scripts). Existing profiles are never touched.
  Windows, macOS and Linux use the same portable page with no OS-specific keys.
- **No silent profile upload:** connecting to a new PC no longer pushes cached
  client profiles. If the device has older pages/actions, a one-time banner
  offers **Import old pages** or **Keep clean Home**; nothing is uploaded until
  Import is chosen. See [docs/release-v0.4.9.md](docs/release-v0.4.9.md).
- **First-run pairing page:** an unpaired PIN-mode server app opens with a clean
  setup page and a very large centered rotating PIN. Enter it in a client,
  approve the request, and the normal dashboard appears.

## What's new in v0.4.8

- **All Windows downloads are double-click installers.** The Windows client
  release exe now self-installs (copies itself to `%LOCALAPPDATA%\StreamDeck\Client`,
  recreates Desktop/Start Menu shortcuts, starts the installed client), just
  like the server App exe. The NSIS installer is also named explicitly as
  `StreamDeck-Client-Setup-<version>-windows-x64.exe`.
- Portable builds, if provided later, use a distinct `-portable-` filename (for
  example `StreamDeck-Server-portable-App-<version>-windows-x64.exe`) and do not
  auto-install. No portable or helper-script assets are published in v0.4.8.
- The separate headless CLI remains optional/advanced; it is not needed to
  install the server. Android APK and macOS DMG remain the platform installers.
  See [docs/release-v0.4.8.md](docs/release-v0.4.8.md).

## What's new in v0.4.7

- **Server one-click install:** double-clicking the downloaded
  `StreamDeck-Server-App-<version>-windows-x64.exe` from Downloads/Desktop now
  runs the self-installer automatically — no `--install` command needed. It
  copies itself to `%LOCALAPPDATA%\StreamDeck`, keeps existing config/data,
  creates shortcuts/Startup and starts the installed app visibly. A separate
  `StreamDeck-Server-<version>-windows-x64.exe` is optional (headless CLI).
  See [docs/release-v0.4.7.md](docs/release-v0.4.7.md).

## What's new in v0.4.6

- **Code-smell remediation release (G1–G12):** session/server/client code split
  into focused modules, shared `streamdeck-update` crate, deduplicated pairing
  flow, client components/templates/styles extracted, shared StatusDot,
  hardened lock/error handling and IPC mappings. No intended feature changes;
  protocol v6. G13 remains open for the manual smoke check in `plan.md`. See
  [docs/release-v0.4.6.md](docs/release-v0.4.6.md).

## What's new in v0.4.5

- **Server update reopen fixed (replaces v0.4.4):** the installer now tolerates
  its inherited stdout pipe closing when the old server app is stopped, so it
  finishes copying both exes, writes shortcuts and starts the new GUI visibly.
  The server updater redirects installer output to a log, checks its exit code
  and launches the updated app itself. See
  [docs/release-v0.4.5.md](docs/release-v0.4.5.md).

## What's new in v0.4.4

- **Server app update restart fixed:** the installer now waits/retries for the
  old executable lock, and starts the updated server GUI visibly instead of
  leaving it minimized in the tray. The server updater runs the installer with
  `--no-start`, checks the exit code, then starts the new app visibly (Startup
  still runs minimized). Android/Windows client updates are unchanged. See
  [docs/release-v0.4.4.md](docs/release-v0.4.4.md).

## What's new in v0.4.3

- **Patch release:** version bump only (0.4.2 → 0.4.3), no feature changes.
  Installed 0.4.2 Android, Windows client and server app should now show their
  update button and offer v0.4.3. See
  [docs/release-v0.4.3.md](docs/release-v0.4.3.md).

## What's new in v0.4.2

- **Native Rust server app:** `streamdeck-server-app` is a pure-Rust egui/eframe
  desktop control center (egui_glow renderer, tray-icon; **no WebView/HTML/JS**)
  around the existing headless core. Closing/minimizing hides it to the
  notification-area tray; Startup runs it minimized. A second launch asks the
  running instance to show its window.
- **Server dashboard:** Overview (status, listening address, fingerprint, counters,
  recent activity), live **Logs** (search, levels, auto-follow, copy, clear view),
  live **Clients** (platform, device name, app version, protocol, address,
  duration; revoke & disconnect), **Compatibility** matrix, **Settings** and a
  **pairing-request dialog** that replaces the console prompt.
- **Per-device PIN access:** add/change/delete device PIN entries for phones or
  PCs, generated or typed 6-digit PINs stored as Argon2id hashes, Ask-on-PC or
  auto-approve, token linking, disable, revoke and disconnect. Entries are
  **scoped by type** (Phone → Android/iOS, PC → Windows/macOS/Linux, Any →
  both); a type without a matching entry keeps the legacy server-PIN/no-PIN
  setting. Adding or changing a PIN immediately logs out devices of that scope
  (revoking their tokens) so they must pair again; other types are untouched.
  Disabling revokes/disconnects the linked device. Existing paired devices of
  unaffected types keep working. See [docs/server-app.md](docs/server-app.md).
- **Startup auto-enter (client):** when the app opens on the server picker with
  **exactly one connectable PC** (and no other/incompatible PCs), it enters that
  PC automatically after a short discovery settle delay. With more than one PC
  it stays on the list. An explicit **power-off / Disconnect**, “Back to PCs”,
  “Switch PC”, or any manual picker action suppresses auto-enter for the rest of
  that app session — so after disconnecting, even a single-PC list stays on the
  list. Reopening/relaunching the app enables the one-shot again.
- **Update button in all apps:** the Android deck header, the Windows desktop
  client deck header and the native server app header all check the latest public
  GitHub release and show a download/update button only when it is **newer than
  the installed app**.
  - Android downloads the APK, verifies SHA-256/signing/version and opens the
    system package installer (permission + confirmation required).
  - Windows client downloads the release client exe, verifies SHA-256 against
    `SHA256SUMS.txt`, then a detached helper waits for the app to exit, replaces
    the installed exe and relaunches it.
  - Server app shows **↓ Update X.Y.Z** between the connected-clients count and
    the Online pill; it downloads both server executables, verifies their
    SHA-256 and runs the new server installer, keeping config/data.
  If the latest release is the same or older, no button is shown. See
  [docs/device-validation.md](docs/device-validation.md).
- **Key click sounds:** Settings → **Key click sound** lists the five bundled
  clips (humordome “Soft UI Pop · Light Minimal Click”, freesoundeffects
  “Button Click”, Universfield “UI Button Click” and “Menu Button Click”, and
  SoundReality “Sound of Mouse Click 4”, the existing default). Preview any clip,
  then select it; the choice is saved only on this device and used for deck key
  presses (normal ringer mode on Android). Clips are used under the Pixabay
  Content License; credits and source links are in
  [docs/sound-credits.md](docs/sound-credits.md).
- **Windows installer:** installs the GUI as `streamdeck-server.exe` (preserving
  existing Windows Firewall allowances for that path — the previous GUI filename
  had no rule and blocked LAN clients) and the headless CLI as
  `streamdeck-server-cli.exe`; embeds the rack icon, points
  Start Menu/Desktop/Installed apps at the GUI, and uses `--minimized` for the
  Startup shortcut.
- **Renderer:** eframe 0.38.1 with the **egui_glow** renderer for broad Windows
  driver/RDP compatibility. Protocol stays **v6**: released 0.3.0 Windows/Android
  clients remain compatible; no client rebuild is required for these features.

Build/run: `cargo build --release -p streamdeck-server-app -p streamdeck-server`
then `target\release\streamdeck-server-app.exe --config <server.toml> --data-dir <data-dir>`.
Full usage and PIN semantics: [docs/server-app.md](docs/server-app.md).
Release notes and checksums: [docs/release-v0.4.27.md](docs/release-v0.4.27.md).

## What's new in v0.3.0

- **Key-press feedback:** clicking a key plays the bundled click sound on Windows and Android normal ringer mode; Android vibrate mode gives a quick haptic tick with no sound; Android silent mode does nothing. Long-press/right-click edits are silent.
- **Automatic delay names:** every Wait-before/Wait total is appended to the action/key name — `Shutdown` + `1200000` ms becomes **`Shutdown 20 min`**; suffixes update automatically when delays change (30 s, 1 min 30 s, 60 min, …).
- **Unbounded waits:** Wait-before and Wait steps have **no upper cap** (1 h, 24 h, … allowed). Script **Timeout** stays capped at 120 s as an execution safety cutoff.
- **Wide-screen layouts:** chooser, Edit key, Edit profile, Profiles, Import/Export/Delete, app picker and hotkey recorder are centred/width-adapted for large windows (Settings keeps its two-column layout); mobile collapses to one column.
- **Server icon:** the rack artwork is embedded in the exe and installed as `server.ico`; Desktop/Start Menu/Startup and Installed apps point at it so Explorer refreshes immediately.
- **Shutdown fix:** countdown is engine-driven (Wait before) and the script is PowerShell `shutdown.exe /s /f /t 0` (a Git Bash `cmd.exe /c` script silently opened an interactive shell instead).

Release notes/checksums: [docs/release-v0.3.0.md](docs/release-v0.3.0.md) and the
[v0.3.0 release page](https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.3.0).

## What's new in v0.2.0

v0.2.0 replaces the React client with the **Angular 22** UI on Windows and
Android and adds real app icons, server-driven OS actions, Windows session
switching and a polished Settings page.

- **Angular 22 client (React removed):** standalone/zoneless UI with signals,
  typed forms, lazy routes and 75 Vitest tests; collapsible sticky chooser
  categories; redesigned **Settings** page with a centred two-column layout,
  connection/page details, device info (name, platform, app version) and the
  Android keep-screen-on control.
- **Installed apps with real icons:** searchable launcher tiles with 64×64 PNG
  icons extracted by the PC (monogram fallback); 123 real icons on the
  validation PC.
- **OS actions:** server-selected **Lock, Sleep, Sign out, Restart, Shut down**
  on Windows (plus macOS/Linux equivalents). The old generic `tsdiscon`
  “Switch user” action that only reached the sign-in screen was removed.
- **Windows User accounts (signed-in switching only):** the key chooser lists
  only accounts that currently have a signed-in Windows session; **Switch**
  creates a password-less `switch_session` key (`tscon`, both sessions keep
  running), and **Use toggle** creates a one-key **Switch user** action for the
  other signed-in account. Passwords, credentials and auto-login were
  **removed** after the 2026-12-20 lockout incident; a missing session only
  returns an error and never signs the current user out. The helper also keeps
  the Windows 11 25H2 account chooser enabled and logs every request to
  `C:\ProgramData\StreamDeckSwitch\worker.log`.
- **Icons and Windows install:** `streamdeck-server.exe` now embeds the
  server-rack icon (glowing StreamDeck key in a rack) for its shortcuts,
  taskbar and Installed-apps entry. The server installs with `--install` as
  before; the desktop UI is installed with
  `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` (Desktop/Start
  Menu **StreamDeck** shortcuts) or the attached NSIS installer.
- **Fixes:** blank-`SESSIONNAME` `qwinsta` rows (disconnected local sessions)
  are parsed correctly; key-editor dirty discard is deterministic; the hidden
  Windows 11 account chooser is re-applied by the helper every ~10 s.

Protocol stays **v6**; all additions are optional fields keyed off
`hello_accepted` (see [docs/protocol.md](docs/protocol.md)). Release notes and
checksums are in [docs/release-v0.2.0.md](docs/release-v0.2.0.md) and on the
[v0.2.0 release page](https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.2.0);
validation history is in [docs/angular-migration-audit.md](docs/angular-migration-audit.md)
and [docs/device-validation.md](docs/device-validation.md).

---

## Architecture at a glance

```mermaid
flowchart LR
    subgraph PC["PC server (Rust + Tokio)"]
        CFG["config/server.toml<br/>actions + scripts"]
        MDNS["mDNS advertiser<br/>identity + certificate fingerprint"]
        QUIC["QUIC listener<br/>UDP 41920 · TLS 1.3"]
        AUTH["Pairing / token auth"]
        SESS["Sessions<br/>control + event streams"]
        STATE["Shared state<br/>snapshots · deltas · feedback"]
        PROF["Shared profiles<br/>revisioned · broadcast"]
        ENGINE["Action engine<br/>state + concurrency"]
        INPUT["enigo input worker"]
        SCRIPTS["Script runner<br/>Python · PowerShell · shell"]
    end

    subgraph CLIENTS["Clients (Windows desktop + Android)"]
        UI["Angular 22 UI<br/>picker · pairing · grid · profiles"]
        TAURI["Tauri shell<br/>typed IPC · file dialogs · overlay"]
        CORE["streamdeck-client-core<br/>mDNS cache · supervisor · state"]
    end

    CFG --> ENGINE
    ENGINE --> INPUT
    ENGINE --> SCRIPTS
    MDNS -.->|"mDNS discovery"| CORE
    CORE -->|"QUIC control + events"| QUIC
    QUIC --> AUTH --> SESS
    SESS --> STATE
    SESS --> ENGINE
    PROF --> STATE
    UI --> TAURI --> CORE
```

- **Discovery:** mDNS/DNS-SD (`mdns-sd`), stable server UUID + configurable name,
  instance `<name> [<id8>]`, TXT `id/name/proto/pv/fp/pair/os`; auto address
  updates + active `verify()` for DHCP changes.
- **Transport:** QUIC v1 over UDP (`quinn` + `rustls` ring + `rcgen`),
  self-signed cert pinned by SHA-256, ALPN `streamdeck/9` + `streamdeck/8` + `streamdeck/7`, keepalive
  5 s / idle 15 s, ordered streams. No TCP listener.
- **Security:** six-digit rotating PIN + default PC approval → 256-bit bearer
  token (hashed server-side); actions are invoked by ID and execute only on the
  PC. Protocol v3/v4/v5 lets paired clients author custom actions/inline scripts that
  run on the server when pressed; import bundles may contain code. Pair only
  trusted devices and import only trusted bundles (UI warns). First-pair TOFU and
  QR/PAKE hardening are documented in [ADR-0004](docs/adr/0004-pairing-and-security.md).
- **Actions:** server-owned multi-step chains (`script` / `macro` / `wait`, plus
  v3 `open_url`, `launch`, `switch_profile`), toggle feedback, per-action
  concurrency (`drop`, `queue`, `cancel_previous`, `parallel`), deduplicated
  `RequestId`s, cancellation and state sync. Config catalog still loads at
  startup; app-authored actions compile and sync live.
- **Rename PC live:** in **Switch PC**, the connected PC has **Rename PC**.
  Enter 1–48 characters and save; the server persists `[identity] name` in its
  config, re-registers mDNS under the new name, and broadcasts
  `ServerRenamed` to every connected client. Headers, the Switch PC list, and
  stored pairing names update immediately on all clients; pairings, server ID and
  running actions are unchanged.
- **Minimal header:** connection dot + PC name + latency and the four deck
  controls, plus the brand mark on desktop — one centred row. The
  active-profile selector and key-count chip were removed from the header on all
  platforms; switch profiles from the **Profiles** dialog (grid icon). Folder
  pages still show their folder name below the PC row. On phones the header is
  just PC name + controls.
- **Phone landscape:** rotating the phone 90° keeps the header exactly as it is
  and reflows only the deck content — a C×R profile becomes R columns × C rows
  so the keys fill the wide screen; icons and labels stay upright.
- **Android screen stays on:** while the Android app is in the foreground the
  display stays awake (`FLAG_KEEP_SCREEN_ON`, no permission needed); leaving or
  exiting the app clears the flag and restores the normal screen timeout. A
  manual power-button press still turns the screen off.
- **Deck key editing (two ways):** the header has **no Edit button**. Click an
  **empty key** to open the **New key** action grid: Create tiles grouped into
  Automation (Script, Multi-action, Wait), Input (Hotkey, Text, Close window),
  Web & apps (Open website, Open application), Media (Play/Pause, Next/Previous
  track, Volume up/down, Mute), Deck (Folder, Switch profile), plus **Your
  actions** (saved custom actions). Pick a tile, configure it, then **Save key**.
  **Right-click** any key (or long-press on Android) to open **Edit key**
  directly; **Change action** returns to the grid, and **Remove key** /
  **Delete action** are available. The old full-profile editor (profile name,
  grid size, drag & drop) is still available under **Profiles → Edit**.
  Placeholder tiles and the Empty/Placeholder choices are gone.
- **In-app action builder:** the key editor supports inline scripts
  (Python/PowerShell/sh/bash), multi-action sequences, hotkeys, text, open
  website, open application/file, waits, close window, media/volume keys,
  folders, switch profile, feedback/concurrency, icon, and color. Key appearance
  offers a searchable visual icon grid, a 16-color named palette, a custom color
  picker, and a reset-to-defaults control. An **Animation** select beside
  Feedback offers 3D Classic, Bounce, Flip, Pulse, Shine and Ripple presets for
  both preview and real keys; Feedback and Animation each also offer **None** to
  disable the indicator or motion. Per-key Background & text controls add solid
  background colors, eight artwork backgrounds, four background motion styles,
  text colors, six fonts, three text sizes, and a 3×3 text-position picker. The
  live 3D key preview replays the selected feedback: a momentary flash or a
  toggle that stays lit (click it to switch or replay). Real deck keys echo that
  motion with an immediate 3D press, an accent-colored 3D success flash, and a
  persistent lit/breathing glow for active toggles. Script
  source is stored in the app; no external file or `server.toml` edit needed.
- **App-wide themes:** **Settings → Appearance** offers eight complete looks —
  **Midnight** (deep navy + electric cyan + violet glow), **Aurora** (deep emerald night
  + teal light + violet aurora), **Daylight** (warm linen + deep teal + terracotta), and
  **Blush** (soft rose-petal white + pink/berry accents),
  **Rainy day** (dark storm window with falling rain and glass keys), and
  **Foggy day** (cold silver-blue volumetric mist with frosted glass keys), and
  **Sunny day** (One UI weather-lock-screen daylight with sunbeams, lens flare and golden bokeh), and
  **Moon night** (clear indigo sky with twinkling stars, shooting stars and a full moon).
  Choosing a theme recolors every screen, card, form, dialog, menu, chip, button,
  deck chrome and native window titlebar immediately; the choice is saved on this
  device (localStorage) and applied before Angular boots so there is no flash.
  Key tiles remain dark key objects in all themes, so key artwork/typography stays
  legible. The theme picker uses native radio inputs with focus rings and a
  visual preview for each palette.
- **Step timing:** each authored step's **Start delay (ms)** runs *before* that step
  — e.g. `5000` on Mute waits 5 seconds, then mutes. Add a separate **Wait** step
  to pause after an action. (Config-defined `[[actions.steps]]` keep their
  after-step `delay_ms` semantics.)
- **Folder actions:** the **Folder** template creates an empty folder page and
  binds it to the key. Left-clicking the key opens the full folder grid with a
  **Back** key fixed in the first cell (always rendered, never stored) and the
  folder's own keys after it; a new folder is an empty grid with Back. Folder
  pages reserve slot 1 for Back, so existing first-cell keys move one cell later
  (no data migration). Click an **empty key inside the folder** to open the New
  key chooser; right-click/long-press a folder key to edit it. Folder pages are
  shared profiles, sync live, and are included in export/import. Folder pages
  stay out of the root profile picker; deleting a folder action removes its page.
- **Key count:** the header key-count chip was removed in the minimal header;
  configured keys still occupy the grid slots, and folder pages keep Back/Home
  reserved (folder key counts exclude fixed navigation keys).
- **Drag & drop keys:** open **Profiles → Edit** for the full profile editor;
  hold a key and drag it to another cell. Dropping on an empty cell moves it;
  dropping on another key swaps the two. Works with mouse and touch; the source
  dims and the target cell is highlighted. Fixed Back/Home cells cannot be
  dragged onto, and changes persist with **Save profile**.
- **Folder Home key:** when you are more than one folder level deep, a second
  fixed grid key **Home** appears next to Back (cell 2) and takes you straight to
  the main root deck. Back still pops one level. At the first folder level there is
  only Back. Folder keys are displayed after the fixed navigation cells (after
  Back at depth 1, after Back + Home at depth 2+), and the editor reserves those
  same slots.
- **Countdown on keys:** while any wait/delay is active (`Wait` step, `Start delay`
  > 0, or config `delay_ms`), the key's icon is replaced by a live countdown
  (5, 4, 3, 2, 1) on every connected client. The server broadcasts countdown
  events (protocol v4) and snapshots include remaining time on reconnect; the
  countdown clears as soon as the wait ends and the icon returns. Start delays
  and Wait steps have **no upper cap** — hour-long (or longer) countdowns work;
  only **Max script runtime** remains bounded (max 120 000 ms) as an execution
  safety cutoff.
- **Hotkey recorder:** the Hotkey step's **Key chord** is a button that opens a
  listening modal; press the combination instead of typing it. The modal shows
  the held modifiers/captured chord and a **Save** button; clicking Save (or
  activating it with Enter/Space) is never captured as part of the combination.
  Esc cancels, modifier-only input keeps Save disabled, and OS-reserved combos
  (Alt+Tab, Alt+F4, Win+L, ...) cannot be captured.
- **Installed applications picker:** the **Open application / file** step has a
  **Choose from installed applications…** button. It lists GUI applications
  installed on the PC (Windows Start-menu shortcuts resolved to their executable
  plus packaged/UWP apps; Linux `.desktop` launchers; macOS `.app` bundles) with
  a search box; picking one fills the target and its launch arguments **and
  renames the action to the selected application's name**. The key shows the
  action name; the separate Label input was removed because it duplicated it.
  The picker still clears any legacy per-key label override on keys bound to
  this action in the current profile. The list is a snapshot
  reported by the PC when the client connects (restart/reconnect to refresh), and
  manual path entry is still supported. Icons are not shown.
- **Bash scripts + console:** inline **bash/sh** actions on Windows run through
  Git for Windows' bash (auto-detected; WSL/PATH bash is the fallback). Pressing
  one opens a **Git Bash console window** at run start showing “Waiting for the
  script to finish…”, then the action name, exit code, duration, stdout/stderr and
  “Press Enter to close”. The window is independent of the script run and stays
  open for reading; the action still completes/fails normally and its output is
  captured in server logs. Non-shell scripts and config scripts stay headless.
- **Scripts:** Python, Shell (`sh`/`bash`), PowerShell (`pwsh`/`powershell`),
  config-owned preflight checks, root containment, tree-kill on timeout/cancel,
  bounded stdout/stderr capture and per-run logs. Inline scripts use the same
  hardened runner; source is stored in the shared deck state and materialized
  into a managed data-dir folder by the server.
- **Profiles:** server-authoritative shared set per PC, synced live to every
  connected client (Windows + Android) with revisioned broadcasts and a shared
  active profile; custom actions/inline scripts included in the same shared
  state; versioned JSON bundle; 15 (3×5), 32 (4×8), 40 (5×8), custom up to 8×8;
  one-file export/import restores runnable actions; offline migration via
  `--import-profiles`.
- **Client:** Tauri v2 + **Angular 22** (standalone, zoneless, signals, typed
  reactive forms, lazy router + guards) + TypeScript strict + typed IPC; mDNS
  browser with Android `MulticastLock` and API 37 `ACCESS_LOCAL_NETWORK`;
  Android keep-screen-on while the deck is visible; responsive CSS grid; live
  active/running/success/error feedback; key chooser with collapsible, sticky
  categories (including an **OS actions** category driven by the connected PC's
  platform: lock, sleep, sign out/log out, restart, shut down) and a searchable
  Installed-apps launcher using **real app icons extracted by the server's OS
  scan** (optional PNG data URLs; monogram fallback), with the Rust protocol kept
  backward-compatible. The React UI was migrated to Angular in
  `docs/angular-migration-audit.md` (Rust server/protocol unchanged apart from the
  additive app-icon field).

Full details: [docs/architecture.md](docs/architecture.md) ·
[docs/protocol.md](docs/protocol.md) · [docs/configuration.md](docs/configuration.md).

---

## Repository structure

```
.
├─ Cargo.toml / Cargo.lock / rust-toolchain.toml   # Rust workspace (Rust 1.98.1, MSRV 1.95)
├─ apps/
│  ├─ server/              # streamdeck-server binary (config, mDNS, QUIC, auth, sessions, engine wiring)
│  │  ├─ src/
│  │  └─ tests/            # QUIC loopback + console-approval end-to-end tests
│  ├─ server-app/          # streamdeck-server-app: native egui control center (pages/, state, widgets, modals, capture, update)
│  └─ client/              # Tauri v2 app: Angular 22 UI (src/) + src-tauri shell
│     ├─ src/              # standalone Angular app (core/state, core/ui, features/*)
│     └─ src-tauri/
│        ├─ src/           # typed commands/events/DTOs, native lifecycle glue
│        ├─ android-overlay/  # source-of-truth Manifest + MainActivity (permissions, MulticastLock, keep-awake)
│        └─ gen/android/   # generated Android project (targetSdk 37; version this)
├─ crates/
│  ├─ streamdeck-protocol/     # shared wire/profile/discovery types + validation (no I/O)
│  ├─ streamdeck-discovery/    # mDNS advertise/browse/verify
│  ├─ streamdeck-transport/    # TLS identity, pinned QUIC endpoints, framing
│  ├─ streamdeck-input/        # typed macro DSL + serialized enigo worker
│  ├─ streamdeck-script/       # script registry, preflight, process-tree-safe runner
│  ├─ streamdeck-engine/       # action catalog, execution, concurrency, state
│  ├─ streamdeck-update/       # shared release lookup, version comparison, PowerShell helpers
│  └─ streamdeck-client-core/  # discovery cache, connection supervisor, profiles, state projection
├─ config/
│  ├─ server.example.toml  # annotated server config (no demo actions; add your own)
│  └─ profiles/starter.json# empty 15/32/40 layout presets (no demo keys)
├─ scripts/README.md      # your server-owned scripts folder (demo scripts moved to tests)
├─ docs/                   # architecture, protocol, configuration, workspace, roadmap, android setup, ADRs, research
├─ assets/icon.png         # master app icon (tools/generate_icon.py)
└─ tools/                  # icon generator
```

Crate boundaries and dependency graph: [docs/workspace.md](docs/workspace.md).

---

## Delivery status

Update this table as phases complete; see [docs/roadmap.md](docs/roadmap.md) for
acceptance criteria.

| Area | Status | Notes |
|---|---|---|
| Architecture, protocol spec, ADRs, research, roadmap | **Done** | Complete blueprint and verified crate research |
| Cargo workspace + pinned dependencies + lints | **Done** | 8 libraries + server + server-app + Tauri client; `Cargo.lock` + `package-lock.json` |
| `streamdeck-protocol` (wire v6, frames, shared deck state, custom actions, folder steps, countdowns, PC rename, TXT, validation) | **Done** | 49 unit + 1 starter-bundle integration test |
| Example server config | **Done** | Clean shipped config: 0 demo actions/scripts, `--check` passes; add your own `[[scripts]]`/`[[actions]]` or create actions in the app. The old 16-action/9-script demo catalog now lives only in `apps/server/tests/fixtures/demo/`. |
| Starter profile bundle (15/32/40) | **Done** | 3 empty layout presets (15/32/40), no demo keys/actions; validated |
| `streamdeck-input` (macro DSL + enigo worker) | **Implemented** | 23 unit tests + doctest; no OS input injected in tests |
| `streamdeck-script` (preflight + process-tree runner) | **Implemented** | 6 unit + 21 integration tests (Python/PowerShell/timeout/cancel/cap) |
| `streamdeck-discovery` + `streamdeck-transport` | **Implemented** | 13 + 2 unit tests (+doctests); 3 mDNS loopback tests are `#[ignore]` by default and 4 transport loopback tests require `--features client,server` |
| `streamdeck-engine` | **Implemented** | 50 tests: steps/delays, fail-fast, toggle, repeat, concurrency, dedupe, cancellation, state ordering |
| `streamdeck-update` (shared updater helpers) | **Implemented** | 15 tests: version parsing/comparison, GitHub release metadata + asset allowlist, PowerShell quoting/runner, macOS checksum parsing + native DMG helper; shared by the server installer, server app and Tauri client |
| `streamdeck-server` | **Implemented (PC server)** | 80 unit + 11 QUIC loopback (+1 ignored) + 1 console-approval e2e tests; `--check`, mDNS, QUIC, pairing/token, fixed/no-PIN modes, remove/re-pair, `--unpair`, shared deck state (profiles + custom actions), live catalog recompile/broadcast, inline script execution, `--import-profiles`, execute, state, logs, shutdown |
| `streamdeck-server-app` (native Rust GUI) | **Implemented; Windows release verified** | egui/eframe 0.38.1 + egui_glow + tray-icon 0.28; tray/background, live logs, connected clients, compatibility, per-device PINs (Argon2id), GUI pairing approval. 7 lib tests + device-PIN loopback e2e; all six pages captured. See [docs/server-app.md](docs/server-app.md). |
| `streamdeck-client-core` | **Implemented** | 49 tests: shared deck cache/apply/bootstrap, online mutation gating, custom action export/import, storage/pairing, discovery cache, state projection, supervisor |
| Tauri shell + Angular 22 UI + typed IPC | **Implemented; phone and Windows UI validated** | 29 commands, 7 events, generated bindings; `npm run build` + 190 Vitest tests green; Windows release exe/NSIS built and launched (`target\release\streamdeck-client.exe`); server picker, deck/folders, settings, profiles/import/export, key editor, ActionBuilder, app picker/hotkey recorder, dirty guard and delete confirmation validated on S25 Ultra + Windows. React UI removed; see [Angular migration audit](docs/angular-migration-audit.md). |
| Android `gen/android` + overlay + release APK | **Built and validated on S25 Ultra (Android 17)** | targetSdk 37, API 37 `ACCESS_LOCAL_NETWORK` prompt/denial verified, MulticastLock lifecycle, 16 KB-aligned native lib; minimal header, **keep-screen-on**, and landscape deck reflow (header unchanged, keys 8×5 for a 5×8 profile) validated on device (screenshots 66–67; [keep-screen-on](docs/device-validation.md#android-keep-screen-on-2026-12-19), [landscape](docs/device-validation.md#header-and-android-landscape-2026-12-19)) |
| Full live phone ↔ PC session | **Validated** | Discover → pair → execute → live state/feedback → profiles export/import → multi-PC switch → reconnect, over Wi-Fi/QUIC; see [device-validation](docs/device-validation.md) |
| Real-time profile sync (Windows ↔ Android) | **Implemented and validated** | Protocol v2 shared profiles: Windows-added key migrated to Android; Android key appeared live on Windows; Windows key appeared live on Android; shared active profile switched both ways; server restart persistence; per-server set in `shared_profiles.json`; see [profile-sync validation](docs/device-validation.md#follow-up-profile-sync-2026-12-17) |
| In-app action options, inline script editor, one-file export/import | **Implemented and validated** | Protocol v3 custom actions: created inline Python script key in Windows editor, saved, ran from Windows and Android; Android saw new action live; exported bundle contains custom action + source; imported into Streaming Rig and ran immediately; multi-action (script + wait + script) built and run; see [action-builder validation](docs/device-validation.md#follow-up-action-builder-and-inline-scripts-2026-12-17) |
| Hotkey listening modal | **Implemented and validated in WebView2** | Click **Key chord** → **Record hotkey** modal listens for keys; modifier-only keeps Save disabled; Ctrl+Shift+F9 captured as `ctrl+shift+f9`; Save click/Enter not included; Esc cancels only the recorder; saved action compiled. See [hotkey-recorder validation](docs/device-validation.md#follow-up-hotkey-recorder-2026-12-17) |
| Step start-delay (Mute 5 s) | **Fixed and validated** | A Hotkey step with delay_ms: 5000 now compiles to Wait 5000 **before** the hotkey step (previously the delay ran after Mute, so Mute sounded immediately). Loopback test with two timestamped script steps asserts the second runs >=500 ms after the first with delay_ms: 600; UI field now labelled **Start delay (ms)**. See [delay fix validation](docs/device-validation.md#follow-up-wait-before-delay-fix-2026-12-17) |
| Folder action + Back button + key count | **Implemented and validated** | Clicking a folder key opens the full grid with Back fixed as the first grid key (always present, even on empty folders); configured folder keys follow Back; Edit folder reserves slot 1 for Back and adds keys that execute; deleting the folder action removes its page. The old header key-count chip was later removed (minimal header). See [folder grid validation](docs/device-validation.md#follow-up-folder-grid-back-key-and-key-count-2026-12-18). |
| Key drag & drop + nested Home key | **Implemented and validated** | Editor: hold-drag moves a key to an empty cell and swaps onto an occupied cell (mouse/pointer and real Android touch); saved mapping verified. Nested folder (depth 2) shows **Home** next to **Back** and returns to root; Back pops one level; depth 1 has no Home. See [drag/Home validation](docs/device-validation.md#follow-up-key-drag-and-drop-and-home-key-2026-12-18). |
| My Script Hello fix + script-language warning | **Fixed and validated** | Action was stored as `bash` with Python code on a PC whose bash is the WSL launcher with no installed distribution, so every press exited 1. Switched the action to Python (code unchanged); press now exits 0, prints Hello from StreamDeck, and shows DONE / “Action completed.” The script editor warns that sh/bash on Windows need Git Bash or WSL. See [script fix validation](docs/device-validation.md#follow-up-my-script-hello-failure-2026-12-18). |
| Bash script + visible Git Bash console | **Implemented and validated** | Inline bash/sh now resolves Git for Windows' bash (instead of the WSL stub), passes Git-Bash-safe script paths, and opens a Git Bash console at run start that shows waiting, exit code, duration and stdout/stderr and stays open. `My Script Hello` (`echo "Hello, World!"`, sleep 3) exited 0 and its console showed `Hello, World!`. See [bash console validation](docs/device-validation.md#follow-up-bash-scripts-and-visible-console-2026-12-18). |
| Installed application picker | **Implemented and validated** | Launch step → **Choose from installed applications…** shows a searchable list reported by the PC (Start-menu shortcuts + packaged apps); picking an app fills target/arguments and the saved step launches it. See [app picker validation](docs/device-validation.md#follow-up-installed-application-picker-2026-12-18). |
| Key chooser apps + real OS icons | **Implemented and validated (Windows + Android)** | Installed apps appear as a searchable, collapsible/sticky launcher in the New key / Change action chooser; selecting one creates a Launch action. The server exposes optional 64x64 PNG icons (`hello_accepted.applications[].icon`, bounded, additive; protocol stays v6): Windows extracts shell icons for desktop shortcuts and packaged apps; macOS uses a best-effort AppKit batch (not locally validated); Linux falls back to monograms. Tauri fetches icons separately from snapshots (`get_application_icons`), cached per app set. Windows and Android both showed 123 real icons with no monograms; verified 2026-12-19 (audit log). |
| OS actions chooser (shutdown, sleep, ...) | **Implemented and validated (Windows + Android)** | The server advertises its platform-appropriate OS actions in `hello_accepted.system_actions` (Windows: lock, sleep, sign out, restart, shut down; macOS: lock, sleep, brightness up/down, log out, restart, shut down; Linux: lock, sleep, restart, shut down). The key chooser shows them as the first collapsible/sticky **OS actions** category; choosing one creates a Launch custom action with the server target/args (nothing runs until the bound key is pressed). Additive protocol field (v6 unchanged); older servers simply omit the category. Verified 2026-12-19: Windows chooser showed 5 actions and prefilled `shutdown.exe`/`rundll32.exe` steps; also fixed dirty key-editor close/discard history so Discard returns to the deck/folder. |
| Windows Switch user + user accounts | **Implemented; signed-in switching + toggle only; auto-login removed** | Fixed hidden account chooser on Windows 11 25H2 (`LogonUI\UserSwitch\Enabled` and `FaceLogon\UserSwitchEnabled`; helper re-applies every ~10 s; one-time UAC, not bypassed). The generic `tsdiscon` action was removed (it only reached the sign-in screen). The **User accounts** chooser lists only accounts that currently have a signed-in Windows session: **Switch** creates a password-less `switch_session` key (`tscon`, both sessions keep running), and with two or more signed-in accounts **Use toggle** creates the one-key **Switch user** action (`toggle_session`). **Auto-login, password inputs, stored credentials and `set_user_credential` were removed on 2026-12-20** after an automated live switch test plus a `switch_session` press while KOCO was signed out hit the old auto-login fallback, signed out devtips and left Windows auto-logging into KOCO across a reboot (see [incident](docs/angular-migration-audit.md)). A missing target session now only returns `No signed-in session for <user>. Nothing was changed.` — no key can sign the current user out. Never run switch tests from automation. `worker.log` records every request with `ok`/message. See [helper README](apps/server/windows/README.md). |
| Click-to-add action grid + right-click editing | **Implemented and validated** | Header Edit button removed; clicking an empty key opens a categorized action grid (Create tiles + Your actions); right-click/long-press opens Edit key; Change action, Remove key and Delete action work; Placeholder/Empty choices and the placeholder tile removed. See [key UX validation](docs/device-validation.md#follow-up-click-to-add-grid-and-right-click-editing-2026-12-18). |
| Live PC rename | **Implemented and validated** | Switch PC → Rename PC on the connected server. Server validates/persists `[identity] name` (preserving config comments), re-registers mDNS, broadcasts `ServerRenamed`; Windows and Android headers/lists and stored pairing names update live; new Hello sees the new name; pairings/server ID preserved. Protocol v6. See [PC rename validation](docs/device-validation.md#follow-up-live-pc-rename-2026-12-18). |
| App picker names the key | **Implemented and validated** | Selecting an installed app fills Launch target/args, renames the action to the app name (≤48 chars) and clears legacy per-key label overrides on the current profile, so the key shows the selected app name. Existing Open application key was re-picked as Android Studio and now reads Android Studio. See [app-name validation](docs/device-validation.md#follow-up-selected-app-names-the-key-2026-12-18). |
| Action countdown on keys | **Implemented and validated** | Protocol v4 `ActionCountdown` events + snapshot countdowns; key icon replaced by seconds remaining during waits; validated 5-second countdown on Windows + Android for the Mute action. See [countdown validation](docs/device-validation.md#follow-up-on-key-countdown-2026-12-17) |
| Two physical PCs / DHCP / Wi-Fi roam | **Not validated** | Two server instances on one PC were validated; two separate PCs, DHCP change, and Wi-Fi drop/roam remain in the roadmap matrix |
| Pairing controls: fixed PIN, no-PIN mode, remove/re-pair, server-side unpair | **Implemented and validated on device** | Client **Remove pairing**, server `--pairing-pin` / `pairing_pin`, `--pairing disabled`, `--unpair`/`--list-paired`; fixed-PIN lockout; verified on S25 Ultra |
| Background/resume | **Validated (basic)** | Lock released on pause, reacquired on resume; existing session stayed connected. Long soak/Doze/foreground service remain |
| Hardening: QR/PAKE pairing, token encryption at rest, manual IP fallback, state hooks | **Planned (Phase 5)** | Documented in ADR-0004/architecture/roadmap |

> Exact scope, test counts, and remaining work are in
> [docs/roadmap.md § Current implementation status](docs/roadmap.md#current-implementation-status),
> [docs/device-validation.md](docs/device-validation.md), and
> [docs/android-setup.md § Verification](docs/android-setup.md#verification).
> The complete architecture and Cargo dependency plan are delivered; the
> on-device core matrix passed, and the remaining Phase 4–6 items (two-PC/DHCP/Wi-Fi
> roam, hardening, release packaging) are tracked in the roadmap.

---

## Quickstart

### Prerequisites

- Rust **1.98.1** (pinned in `rust-toolchain.toml`; workspace MSRV 1.95). Tauri
  needs 1.92+; specta 2 RC needs 1.95.
- Node **>= 22.12** + npm (Node 24/26 LTS recommended). `pnpm` is optional; the
  checked commands use npm.
- Android: Android Studio (SDK 37, platform-tools, build-tools 36, NDK 28.2+,
  command-line tools), JDK 17+, `ANDROID_HOME`/`NDK_HOME`/`JAVA_HOME`, and Rust
  Android targets. Full setup: [docs/android-setup.md](docs/android-setup.md).
- Windows firewall: allow inbound **UDP 41920** (QUIC) and **UDP 5353** (mDNS) on
  Private networks. macOS needs Accessibility permission for input injection.
- Linux: `libxkbcommon` / `libxkbcommon-x11` (default X11/XWayland input backend).

### Verify the foundation

```powershell
cargo test -p streamdeck-protocol
cargo test --workspace --exclude streamdeck-client   # libraries + real-QUIC server loopback tests
cargo run -p streamdeck-server -- --check --config config/server.example.toml
```

The mDNS multicast loopback tests are `#[ignore]` by default (they need a
multicast-capable host); run them with
`cargo test -p streamdeck-discovery -- --ignored --test-threads=1` and
`cargo test -p streamdeck-server -- --ignored`. CI runs the core workspace suite
on Ubuntu, Windows and macOS. The server has 80 unit + 11 QUIC loopback (+1
ignored) + 1 console-approval e2e tests; client core has 49 tests, the protocol
52+1, input 23, script 26, engine 50, discovery 13, transport 13, update 15
(+doctests). The real-QUIC loopback suite was stress-run 15 times after fixing
an accept-control-stream/extra-stream rejector race found during verification.

### Run the PC server

```powershell
# Validate configuration, action/script references, and paths without opening sockets
cargo run -p streamdeck-server -- --config config/server.example.toml --check

# Run (prints name, ID, cert fingerprint prefix, pairing PIN, UDP port, mDNS status)
cargo run -p streamdeck-server -- --config config/server.example.toml
```

The example config contains **no demo actions or scripts**. Keys are created in
the app (inline scripts, hotkeys, text, websites, applications, waits, folders,
switch-profile) or added as server-owned [[scripts]]/[[actions]] in the
config. See [docs/configuration.md](docs/configuration.md) and
[config/server.example.toml](config/server.example.toml).

### Windows server install & auto-start

The release server is a portable `.exe`; run `--install` once to make it a
per-user Windows app that is easy to find and starts at sign-in:

```powershell
# Release download: put the server exe and Install-StreamDeck-Server.cmd in one folder
.\Install-StreamDeck-Server.cmd
# or directly:
.\StreamDeck-Server-0.3.0-windows-x64.exe --install

# Migrate an existing setup (config + data + scripts are copied; identity,
# pairings and profiles are preserved):
.\StreamDeck-Server-0.3.0-windows-x64.exe --install --config config\server2.local.toml --data-dir .streamdeck-device2
```

`--install` does the following for the current user (no admin required):

- Copies `streamdeck-server.exe`, `server.toml`, `scripts\` and data into
  `%LOCALAPPDATA%\StreamDeck\` (`Server\`, `scripts\`, `data\`), independent of
  Downloads. If no config is supplied it generates a clean default config.
- Creates **StreamDeck Server** shortcuts in the **Start Menu** (search
  “StreamDeck Server”), on the **Desktop**, and in the **Startup** folder — the
  Startup shortcut runs **minimized at every Windows sign-in**.
- Adds a **StreamDeck Server** entry under **Installed apps** with an Uninstall
  action.
- Starts the server now (minimized); pass `--no-start` to skip.

The server's Windows executable embeds a **server-rack icon** — a dark rounded
artwork of a server rack with the glowing StreamDeck key in the centre — so its
Desktop, Start Menu, Startup and Installed-apps entries are recognisable next to
the **StreamDeck** client icon. The icon is generated from
`apps/server/assets/server-icon-source.png` by `tools/generate-server-icon.py`
and embedded at build time. `--install` also writes `%LOCALAPPDATA%\StreamDeck\Server\server.ico`
and points the shortcuts and Installed-apps entry at that file, so Windows
Explorer refreshes the icon immediately after an upgrade replaces the exe.

At sign-in the server runs in a minimized console in the taskbar; click it (or
open **StreamDeck Server** from the Start Menu) to see the pairing PIN and live
logs. The server must run in the signed-in desktop session for input injection;
it is a per-user Startup app, not a Windows service. Allow **UDP 41920 + 5353**
on Private networks when Windows Firewall asks.

Uninstall from **Installed apps → StreamDeck Server**, or run
`"%LOCALAPPDATA%\StreamDeck\Server\streamdeck-server.exe" --uninstall`. Data
(identities, pairings, profiles, logs) and scripts are kept by default; add
`--purge-data` to remove them too. Re-running `--install` updates the program
and shortcuts while keeping an existing installed config and data; if the
installed server is running, it is stopped and replaced, then started again. See
[docs/configuration.md](docs/configuration.md#windows-installation-and-auto-start)
for details.

### Build the client UI (desktop dev)

```powershell
cd apps/client
npm install
npm run build          # Angular 22 production build (dist/streamdeck-angular/browser)
npm run test:ci        # Vitest unit/component tests
npm run tauri dev      # desktop shell (starts Angular dev server on :4200)
```

### Install the Windows desktop UI (Desktop + Start Menu shortcuts)

The server installer only installs the server (`StreamDeck Server` shortcuts).
The Windows desktop UI (`streamdeck-client.exe`) is a separate Tauri app and is
not auto-installed by `--install`. To install it for the current user and create
**StreamDeck** shortcuts on the Desktop and in the Start Menu:

```powershell
powershell -ExecutionPolicy Bypass -File tools\install-windows-client.ps1
# or double-click tools\Install-StreamDeck-Client.cmd
```

It copies the built client to
`%LOCALAPPDATA%\StreamDeck\Client\streamdeck-client.exe` (independent of the
build folder), creates **StreamDeck** on the Desktop and Start Menu, and starts
the UI. Re-run it after rebuilding the client to update the installed copy;
pass `-NoStart` to install shortcuts without opening the window. Shortcuts
survive reboots. The Tauri NSIS installer
(`target\release\bundle\nsis\StreamDeck_0.3.0_x64-setup.exe`) is an alternative
that also creates shortcuts and an uninstaller.

The server remains the only piece that auto-starts at sign-in. To also open the
UI automatically, copy the **StreamDeck** shortcut into
`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup` (optional).

### Where are the Windows executables?

| Executable | What it is | How it was built |
|---|---|---|
| `target\release\streamdeck-server.exe` (7 MB) | **PC server** — the Windows app/backend that advertises mDNS, accepts QUIC, pairs the phone, and runs actions/scripts | `cargo build -p streamdeck-server --release` |
| `target\release\streamdeck-client.exe` | **Optional Windows desktop deck UI** — the same Angular 22/Tauri client used on Android, running natively on Windows. Install with shortcuts via `tools\Install-StreamDeck-Client.cmd` (copies to `%LOCALAPPDATA%\StreamDeck\Client` and adds Desktop/Start Menu **StreamDeck** icons) | `cd apps/client; npm run tauri build -- --bundles nsis` (or `npm run tauri build`) |
| `target\debug\streamdeck-server.exe` | Debug server used by the tests and by the currently running test instances | `cargo build -p streamdeck-server` |
| `apps\client\src-tauri\gen\android\app\build\outputs\apk\universal\debug\app-universal-debug.apk` | Android debug APK installed on the S25 Ultra | `cd apps/client; npm run android:apk:debug` |

Run the release server from the repository root so the example config's relative
`../scripts` path resolves:

```powershell
.\target\release\streamdeck-server.exe --config config\server.example.toml
```

The Windows desktop client takes no arguments (`.\target\release\streamdeck-client.exe`):
it discovers the same LAN servers and opens the same server picker/deck UI. It was
built, launched, driven via WebView2/CDP, and screenshot-verified (PrintWindow) for
the profile-sync and action-builder tests in [device-validation.md](docs/device-validation.md);
at handoff it runs as a clean relaunch without remote debugging.
The `--no-bundle` build produces standalone `.exe` files only; run
`npm run tauri build -- --bundles nsis` in `apps/client` to also produce the
NSIS installer used for the v0.2.0 Windows client release (MSI is not built).

### Pairing, PIN, and removing/reconnecting

The default is a random six-digit PIN printed on the server console, with PC
console approval. You can choose your own fixed PIN, disable the PIN entirely
(trusted LAN only), or skip the approval prompt:

```powershell
# Fixed PIN you choose (reusable, never rotates); enter 246810 on the phone.
.\target\release\streamdeck-server.exe --config config\server.example.toml --pairing-pin 246810

# No PIN required; any client on the LAN connects. Trusted/isolated networks only.
.\target\release\streamdeck-server.exe --config config\server.example.toml --pairing disabled

# Unattended pairing with the fixed PIN: no console y/n prompt.
.\target\release\streamdeck-server.exe --config config\server.example.toml --pairing-pin 246810 --pairing-approval auto
```

The same options can be set in `[security]` (`pairing`, `pairing_pin`,
`pairing_approval`, `pairing_pin_ttl_secs`) or overridden per run with the flags
above. `--pairing-pin` implies PIN pairing; a fixed PIN is printed at startup and
never rotates. After `max_pairing_attempts` wrong guesses it locks for
`pairing_pin_ttl_secs` (default 120 s).

**Remove and reconnect:**

- **Client:** open **Switch PC** → **Remove pairing** and confirm. The phone/PC
  clears its stored fingerprint/token and disconnects. Tap the PC again to pair
  with the current PIN (or connect directly if open access is enabled).
- **Server:** stop the server, then remove the pairing from disk and restart:

  ```powershell
  .\target\release\streamdeck-server.exe --data-dir .streamdeck-data --list-paired
  .\target\release\streamdeck-server.exe --data-dir .streamdeck-data --unpair all
  # or --unpair <client-uuid> for one device; then start the server again
  ```

  The next connection with the removed token gets `AuthRequired` and is prompted
  for the PIN. A running server keeps pairings in memory, so stop it before
  editing or restart it afterwards.

Full details and security notes: [docs/configuration.md § Security and § Session,
pairing, and state settings](docs/configuration.md). The on-device follow-up
matrix (fixed PIN, no PIN, remove/re-pair, server-side unpair) is in
[docs/device-validation.md](docs/device-validation.md#follow-up-pairing-controls-2026-12-17).

### Android (S25 Ultra)

```powershell
# One-time env (see docs/android-setup.md for details):
#   JAVA_HOME, ANDROID_HOME, NDK_HOME, adb on PATH
cd apps/client
npm run android:dev            # build + install on a USB-debugged S25 Ultra
npm run android:apk:debug      # or produce an arm64 debug APK without a device
```

`gen/android` (targetSdk 37) is already generated and contains the manifest
permissions, API 37 `ACCESS_LOCAL_NETWORK` runtime request, and foreground
`MulticastLock` (`MainActivity`). Source copies live in
`src-tauri/android-overlay/`. Follow [docs/android-setup.md](docs/android-setup.md)
for env vars, building, signing, and the device test checklist.

An arm64 debug APK was built and **installed on a Galaxy S25 Ultra running
Android 17** (`SM-S938B`, API 37):
`apps/client/src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`
(453.4 MB debug; native library 16 KB-aligned). On-device results—including the
API 37 permission prompt/denial, MulticastLock, discovery, pairing, live
execution/state, profiles export/import, real-time profile sync with the Windows
client, multi-PC switching, reconnect, and
background/resume—are recorded in
[docs/device-validation.md](docs/device-validation.md). If Gradle cannot resolve
its distribution/plugin hosts from the JVM, set
`JAVA_TOOL_OPTIONS=-Djava.net.preferIPv4Stack=true` (see troubleshooting in the
setup guide).

### Import the starter profiles / profile sync

Profiles and app-authored actions are **shared live per PC server** (protocol v7).
Both Windows and Android connected to the same server show the same keys, custom
actions, and active profile; edits added in the profile editor propagate in real
time. The client seeds empty 15-, 32-, and 40-key layout presets locally on first
launch (no demo bindings); the first client connecting to a server with no shared set publishes them
as the initial shared deck. Later clients adopt the server state.

**Writing a script on a key:** click an **empty key** on the deck, choose
**Script** in the action grid (or pick **Your actions** to reuse an existing
action), write the code, then **Save key**. The action and source are stored on
the PC, appear live on every client, and are included in exports. The same grid
creates multi-actions, hotkeys, text, websites, applications, waits, folders,
media/volume keys, and switch-profile steps. **Right-click** a key (or
long-press on Android) to edit it; **Delete action** clears its bound keys.

**Recording a hotkey:** choose **Hotkey...** (or add a Hotkey step), click the
**Key chord** button, press the keys in the listening modal, then click **Save**.
The Save click itself is not recorded; the chord shown in the field is exactly
the keys you pressed. On Android, a hardware keyboard is needed for recording.

**Export/import:** **Profiles → Export** writes one JSON file containing profiles
+ custom actions + inline script source. **Profiles → Import** (merge/replace)
installs profiles and actions on the connected server; imported keys run
immediately. Only import bundles you trust — custom actions are executable code.
Config-defined actions/scripts are PC-specific and not included.

To restore or share a bundle while connected, use **Profiles → Import** and select
[`config/profiles/starter.json`](config/profiles/starter.json) (merge/replace is
applied by the server and broadcast). For offline migration or a server with no
shared set, stop the server and run:

```powershell
.\target\release\streamdeck-server.exe --data-dir .streamdeck-data --import-profiles .\streamdeck-profiles.json
```

The shipped config has no demo actions; bindings for actions not exposed by a
connected server show as unavailable. Adding/changing server
**actions** in `[actions]`/`[[scripts]]` still requires a server restart; profile
and key changes do not.

---

## Requirements coverage

| Requirement | Where it is addressed |
|---|---|
| mDNS zero-config discovery of multiple PCs with unique configurable identity | [architecture §4.2–4.3](docs/architecture.md), [protocol §2](docs/protocol.md); `streamdeck-discovery`; `mdns_instance_name`/`mdns_host_name`; client `DiscoveryManager` |
| Tokio + UDP low-latency async communication | QUIC over UDP on Tokio; [ADR-0002](docs/adr/0002-quic-over-udp.md); `streamdeck-transport` (quinn) |
| `enigo` cross-platform macros | `streamdeck-input`; [configuration §3.5](docs/configuration.md); research [input-and-scripts](docs/research/input-and-scripts.md) |
| External script runner (Python/Shell/PowerShell) + config path/args/preflight + stdout/stderr logs + status | `streamdeck-script`; [configuration §4](docs/configuration.md); server run logs |
| Multi-action chaining with ms delays | `ActionStep` sequences (`script`/`macro`/`wait`, `delay_ms`); [configuration §3.2](docs/configuration.md); engine sequential execution |
| Real-time state sync / illumination / feedback | `ActionState`, `StateSnapshot`, `ActionStateChanged`, `ExecutionFinished`; [protocol §5](docs/protocol.md); UI state projection/flash |
| Android UI: Iced or Tauri v2 | Tauri v2 chosen; UI migrated from React to **Angular 22** (2026-12-19); [ADR-0001](docs/adr/0001-tauri-v2-client.md), [Angular migration audit](docs/angular-migration-audit.md) |
| Auto mDNS discovery + one-tap connect/switch | Client discovery/cache + connection supervisor; UI server picker; `CancellationToken`/reconnect semantics in [architecture §5.3](docs/architecture.md) |
| Dynamic grid 15/32/40/custom | `GridLayout` presets and validation; CSS grid UI; starter bundle; editor presets |
| Live PC state visual on buttons (active/inactive, success/error flash) | Event protocol + UI state precedence; [architecture §5.4](docs/architecture.md) |
| Full JSON profile export/import | `ProfileBundle` schema/validation, server-shared set + local cache, merge/replace import, export UI, offline `--import-profiles`; [protocol §7](docs/protocol.md) |
| Real-time action/key sync between clients | Protocol v2/v3 `ProfilesState` in `HelloAccepted`, `profile_*`/custom-action RPCs, `ProfilesChanged` + `CatalogChanged` broadcasts, shared active profile + server persistence; [ADR-0006](docs/adr/0006-realtime-shared-profiles.md), [ADR-0007](docs/adr/0007-in-app-actions-and-inline-scripts.md), [architecture §5.5](docs/architecture.md) |
| Stream Deck-style per-key action options + inline script editor | Editor grouped Action list/Create templates, `CustomAction` typed steps, inline script source stored on server, live catalog compile/broadcast, multi-action builder; [protocol §7.4](docs/protocol.md), [ADR-0007](docs/adr/0007-in-app-actions-and-inline-scripts.md) |
| One-file export/import that restores runnable scripts | `ProfileBundle.custom_actions` (inline code) exported/imported; import installs + compiles actions live; `--import-profiles` offline; [protocol §7](docs/protocol.md), [device validation](docs/device-validation.md#follow-up-action-builder-and-inline-scripts-2026-12-17) |
| Clean modularity, strong typing | Workspace crates, newtypes/enums/validated serde, DTO IPC + tauri-specta, lints; [ADR-0005](docs/adr/0005-strong-typing.md), [workspace.md](docs/workspace.md) |
| Zero paid plugins / open source | All crates/libs open source; dependencies + rationale in [workspace.md §3](docs/workspace.md) |
| High reliability / minimal latency | QUIC reliability, idempotency/dedupe, bounded queues/captures, cancellation, tree kill, keepalive/idle, reconnect/snapshot; latency budget in [architecture §7](docs/architecture.md) |
| Resilient to dynamic IP changes | mDNS `addr_auto`, TTLs, `verify()`, reconnect by server ID, wildcard UDP bind; [protocol §2.3](docs/protocol.md), [architecture §6.4](docs/architecture.md) |

---

## Documentation map

| Document | What it covers |
|---|---|
| [docs/architecture.md](docs/architecture.md) | System context, components, lifecycle, data flows, reliability, threat model, limitations |
| [docs/protocol.md](docs/protocol.md) | mDNS TXT/identity, TLS/pinning, framing, requests/replies/events, state rules, pairing, profile schema, versioning |
| [docs/configuration.md](docs/configuration.md) | Server TOML, actions, concurrency/feedback, macro DSL, scripts/preflight/runners, logging, CLI, operations |
| [docs/workspace.md](docs/workspace.md) | Folder/crate structure, dependency graph, exact Cargo/npm dependencies and rationale, typing/build conventions |
| [docs/roadmap.md](docs/roadmap.md) | Step-by-step phases, acceptance tests, current status, device test matrix, definition of done |
| [docs/android-setup.md](docs/android-setup.md) | Android toolchain, permissions (API 37), MulticastLock, build/run, S25 Ultra checks |
| [docs/device-validation.md](docs/device-validation.md) | 2026-12-17 S25 Ultra / Android 17 validation results, screenshots, observations, pairing controls, real-time profile sync, and what remains untested |
| [docs/adr/](docs/adr/) | Tauri vs Iced, QUIC/UDP, profile/action trust split, pairing/security, strong typing, real-time shared profiles (ADR-0006), in-app actions/inline scripts (ADR-0007) |
| [docs/research/](docs/research/) | Verified API research: mDNS/QUIC, Tauri Android, enigo/process-wrap |
| [config/server.example.toml](config/server.example.toml) | Authoritative annotated server config (clean; add your own actions/scripts) |
| [config/profiles/starter.json](config/profiles/starter.json) | Empty 15/32/40 layout presets |

---

## Security notes (read before exposing on a network)

- Pairing is required by default; pairing disabled is an explicit, advertised
  opt-in for isolated labs. Treat the PC as a remote control for **configured
  actions only** — never expose arbitrary shell/scripts through action
  definitions.
- A fixed `pairing_pin` (or `--pairing-pin`) is convenient for home setups but
  reusable: anyone who learns it and can reach the PC can pair while the server
  runs (subject to `pairing_approval` and the wrong-attempt lockout). Prefer the
  random rotating PIN on shared/untrusted networks. Removing a pairing on the
  client deletes its token locally; use server-side `--unpair` to revoke a token
  (stop/restart the server for it to take effect).
- First pairing uses mDNS-advertised certificate pinning + PIN + PC approval; this
  is trust-on-first-use. On untrusted/shared networks, verify the server name and
  fingerprint shown on both devices, or wait for QR/PAKE pairing
  ([roadmap Phase 5](docs/roadmap.md)). Never pair while an unfamiliar approval
  prompt is pending.
- Scripts run with your user privileges. Keep `scripts/`, `server.toml`, and the
  server data directory writable only by trusted users; review third-party
  scripts. The runner contains paths but is not a sandbox.
- Run the server in your interactive desktop session, not elevated unless
  necessary (UIPI). Allow UDP 41920/5353 on Private networks only.
- Profile exports never contain tokens, fingerprints, preferences, or PC config;
  as of protocol v3/v4/v5 they **do** include custom actions, folder pages, inline script source, and v4 countdowns drive the on-key timer.
  Custom actions run with your user privileges when pressed. Any paired client
  can author them (and imports can install them), so only pair trusted devices
  and import bundles you trust. Protect `tls/key.der`, `paired_clients.json`,
  `shared_profiles.json`, and `<data>/custom_scripts/`; back them up privately.
  The UI warns on import and never auto-runs scripts on import.

Full threat model and residual risks: [architecture §8](docs/architecture.md) and
[ADR-0004](docs/adr/0004-pairing-and-security.md).

---

## Known limitations and next steps

- **Windows session switching:** both accounts must already be signed in to Windows. The **Switch user** toggle (Slot 7) or **Switch to &lt;user&gt;** keys move the console with `tscon`; apps stay running, the server stays alive and no password is stored. After signing out, shutting down or rebooting, sign in to the second account in Windows once; there is no password auto-login or Windows autologon. Accounts not signed in are not listed and cannot be switched to.
- **On-device validation** was performed on a Galaxy S25 Ultra on Android 17
  (debug APK): discovery, pairing, scripts, toggles/feedback, 15/32/40 grids,
  profile export/import, two-server switching, reconnect, background/resume, and
  API 37 permission grant/denial all passed; pairing controls and real-time
  profile sync with the Windows client were validated in follow-ups. See
  [docs/device-validation.md](docs/device-validation.md) for the matrix,
  screenshots, and observations.
- Shared deck limits: profiles/actions are shared **per server instance** (not
  per user account); offline UI edits are refused instead of merged; concurrent
  edits are last-writer-wins per operation. App-authored custom actions sync and
  compile live; **config** `[actions]`/`[[scripts]]` still load at server startup
  and require a restart. Custom action IDs are separate from config actions;
  deleting an action leaves keys in *other* profiles unavailable until cleared.
- Action-builder scope: implemented actions are inline script, multi-action,
  hotkey, text, open website, open application/file, wait, close window,
  multimedia keys, and switch profile. Not implemented yet: multi-action
  switch, random action, key logic, soundboard, timer/brightness/sleep/show-hide,
  custom image icons, press/hold/release triggers, per-key parameters,
  plugin/marketplace actions, and an in-app test/log viewer.
- Hotkey recording maps browser key events to the app's chord vocabulary
  (letters, digits, F1–F20, arrows, Space/Tab/Enter/Esc, Home/End/Page, punctuation,
  numpad, media and volume keys). Combinations reserved by the OS (Alt+Tab,
  Alt+F4, Win+L, Ctrl+Alt+Del, …) are intercepted before the app can see them and
  must be used from existing templates/import if needed. Recording has no manual
  text fallback currently, and Android needs a hardware keyboard.
- Folder pages are client-local navigation: opening a folder does not change the
  shared active profile, so two clients can browse different folders at once.
  Nested folders are supported by the folder stack; only one level was
  live-validated. Folder export/import is included by design but was not
  separately exercised in the folder pass.
- Folder grid layout: cell 1 is always the fixed Back key. At depth 2+ cell 2 is
  the fixed Home key. Configured folder keys are displayed after those fixed
  cells (one cell later at depth 1, two cells later at depth 2+); stored keys are
  not rewritten, so a folder page's keys shift visually with nesting depth. The
  editor reserves the same slots (slot 1 Back; slot 2 Home when nested). Key
  counts in the folder editor exclude fixed Back/Home keys; a folder holds at most
  `cells - 1` keys at depth 1 and `cells - 2` at depth 2+.
- Drag & drop reorders keys only inside the open profile/folder editor (move to an
  empty cell, swap onto an occupied one); it does not move keys between profiles,
  folders or servers, and there is no keyboard-only reorder fallback yet. A drag
  counts as an unsaved edit until **Save profile**; closing the editor discards
  it. Empty cells and fixed navigation cells are not drag sources.
  Folder pages are ordinary profiles with the same grid limits; empty slots are
  hidden while viewing a folder but shown (and editable) in the editor. Folder
  pages are hidden from the root profile list; reach them via their folder key.
  Deleting a folder action removes its page unless another folder action targets
  the same page. There is no per-folder custom back label/icon; Back stays fixed.
- Wait countdowns (protocol v4) display whole seconds, rounding up; sub-second
  waits briefly show `1`. Explicit **Wait** steps, **Start delay** fields, and
  config `delay_ms` all show a countdown in place of the key icon on every
  connected client. Countdowns are transient: if the server restarts mid-wait the
  wait ends; otherwise reconnecting clients restore the remaining seconds from the
  snapshot. For parallel runs of the same action, the most recently started
  countdown wins on clients.
- Picking an app renames the action (and therefore the key) to the app name,
  truncated to 48 characters. The key editor has no separate **Label** input:
  it duplicated the action name, so the action name is now the key label.
  Legacy per-key label overrides remain compatible and are cleared for keys
  using the picked action in the current profile; overrides in other profiles
  are left untouched.
- Installed-application list: it is a best-effort GUI-app snapshot reported by the
  PC on connect and cached for the server process; it only includes Start-menu
  shortcuts that resolve to an `.exe`/`.com` plus packaged apps on Windows
  (`.desktop` launchers on Linux, `.app` bundles on macOS), so console tools,
  drivers and apps without launchers are not listed. The list is cached for up
  to 60 seconds; reconnect after that or restart the server to refresh after
  installing apps. Icons are extracted on Windows (64×64 shell PNGs; validated
  on 123 apps) and best-effort on macOS (untested); apps without a usable icon
  fall back to generated monograms. Manual path entry remains available for
  anything missing.
- Inline script language must match the code and an installed interpreter. On
  Windows, inline `sh`/`bash` prefer Git for Windows' bash (auto-detected via the
  `git` executable/standard install locations) and fall back to PATH `bash`/`sh`
  (often the WSL launcher) — without Git Bash or a WSL distribution they fail
  with a non-zero exit code. The script editor warns about this; interpreter
  availability is still not probed before saving. Config-defined shell scripts
  do not open a console window; only inline sh/bash actions do. On non-Windows
  hosts scripts stay headless (no console viewer).
- Authoring is trusted-client based: any paired client can create code that runs
  on the PC, and imported bundles can contain code. Role separation, per-action
  PC approval, and signing/scanning are future hardening.
- Still untested on device: two **physically separate** PCs (two server instances
  on one host were validated), DHCP/IP change and Wi-Fi drop/roam while connected,
  a 16 KB-page device (the S25 Ultra reports 4 KB pages; the library is
  statically 16 KB-aligned), release signing/AAB, multi-action/text macros,
  long soak/Doze, and Android 15/16.
- Minor observations from the device pass: force-stopping the app makes the
  server log a cosmetic `ProtocolError` close; abrupt server loss is detected
  after the QUIC idle window (~20 s); the default client name is “Android Phone”.
  None block the validated flows; details are in the device-validation report.
- The Windows desktop client exe was built, launched, driven via CDP, and
  screenshot-verified for profile sync and key editing; v0.2.0 also ships an
  NSIS installer for the desktop UI. MSI installers are not built.
- **Windows session switching / removal of auto-login:** switch keys use the
  optional SYSTEM helper (one-time UAC install; no UAC bypass). Signed-in
  session switching (`tscon`) was live-tested; **password auto-login, saved
  credentials, password inputs and the `set_user_credential` RPC were removed**
  on 2026-12-20 after an automated switch test and a saved-password fallback
  locked the user out of the current session across a reboot (see
  [audit](docs/angular-migration-audit.md)). Both accounts must be signed in to
  Windows; after a reboot/sign-out sign in to the second account once. Accounts
  not signed in are not listed and cannot be switched to. Accounts/session
  switching are Windows-only; profiles are shared per server, not per OS
  account.
- First-pair MITM/TOFU risk: QR/PAKE pairing and token encryption at rest are
  Phase 5 hardening. Tokens/pins currently live in app-private JSON (`0600` on
  Unix), not Android Keystore/DPAPI/Keychain.
- Server log is a single append-only `logs/server.log` (no built-in rotation in
  v1; rotate externally). Script logs are capped per stream (`max_output_bytes`).
- Linux Wayland-native input is experimental (enigo backends); v1 targets
  X11/XWayland. macOS requires Accessibility; Windows UIPI blocks elevated windows.
- Toggle illumination is inferred from configured feedback, not read back from OBS
  or the OS (script state hooks planned).
- mDNS is link-local; VLANs, guest Wi-Fi, and AP isolation need the planned manual
  address-entry fallback. Android 17 permission denial blocks manual fallback too.
- Android background operation is reconnect-on-resume in v1 (no foreground
  service).
- tauri-specta v2 is an RC; versions are pinned exactly and bindings are committed.
  A `ts-rs` fallback is documented in [workspace.md](docs/workspace.md).

---

## License

Workspace source is dual-licensed under **MIT OR Apache-2.0**; see
[LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE). Review third-party
licenses with `cargo deny`/`cargo about` before distribution. Tauri, Angular,
RxJS, Lucide icons (ISC), and all listed crates are open source; no paid plugins
are used.
