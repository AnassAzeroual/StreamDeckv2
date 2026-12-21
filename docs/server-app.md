# StreamDeck Server native app (v0.4.0)

The PC server now has a **native Rust desktop app** built with **egui/eframe 0.38.1**
(egui_glow renderer) and **tray-icon 0.28.0**. It is a separate process from a
WebView: no HTML, CSS, JavaScript, Electron or Tauri is used for the server UI.

The existing headless `streamdeck-server` remains the core/CLI (matching the
previous configuration, data, identities, pairings and tests). The GUI binary
`streamdeck-server-app` starts the same server runtime inside its process, so
there is no second server: both binaries share `server.toml` and the data
directory.

## Run / install (Windows)

```powershell
# from this repo, after cargo build --release -p streamdeck-server-app -p streamdeck-server
.\target\release\streamdeck-server-app.exe --config <server.toml> --data-dir <data-dir>

# install/update the native app for the current user
.\target\release\streamdeck-server-app.exe --install --config <your server.toml> --data-dir <your data-dir> --no-start
# or let the CLI installer do it (GUI + headless CLI next to each other)
.\target\release\streamdeck-server.exe --install --config <your server.toml> --data-dir <your data-dir>

# uninstall (keeps data unless --purge-data)
.\streamdeck-server-app.exe --uninstall
```

`--minimized` starts hidden in the tray (the Startup shortcut uses it). The
Windows installer copies the **GUI app** to
`%LOCALAPPDATA%\StreamDeck\Server\streamdeck-server.exe` and the headless CLI to
`streamdeck-server-cli.exe`, embeds the rack icon in both, writes `server.ico`,
and points Start Menu, Desktop and Installed apps at the GUI. Startup runs the
GUI with `--minimized`.

> **Why the GUI keeps the `streamdeck-server.exe` filename:** Windows Firewall
> stores per-program allowances. Installing the GUI as `streamdeck-server-app.exe`
> left the old `streamdeck-server.exe` allowance behind, so LAN clients (Android)
> were blocked even though the local Windows client connected over loopback.
> Keeping the original path for the GUI preserves the firewall allowance for
> upgraded installs; the CLI is the separate `streamdeck-server-cli.exe`.
> If no rule exists on a new PC, allow **UDP 41920/41921 (QUIC) and UDP 5353
> (mDNS)** for `streamdeck-server.exe` on **Private** networks when Windows
> Firewall asks (or create an inbound rule for that file).

## Tray and background behaviour

- **Close (X)** hides the window to the notification-area tray; the server keeps
  running, accepting clients and executing actions. **Minimize** also sends it to
  the tray (configurable in Settings).
- Tray menu: **Open StreamDeck Server** and **Quit**. Left-click the tray icon to
  restore the window. The tooltip/status row shows online state and client count.
- A second launch uses the single-instance lock; it writes
  `<data>/server_app.show.request` and exits, which asks the running (possibly
  hidden) instance to show its window. The running instance polls this marker
  at most every 500 ms (not on every 200 ms UI repaint) because the
  single-instance crate exposes no cross-process message channel.
- Settings → Start with Windows creates/removes the per-user Startup shortcut
  `StreamDeck Server.lnk`; Settings → Start minimized controls normal launches.
- Quit (tray or sidebar) gracefully shuts down sessions, cancels runs, closes the
  QUIC endpoint, removes mDNS and flushes logs.

## Pages

| Page | What it shows |
|---|---|
| **Overview** | Online status, name, listening address, server ID, TLS fingerprint (copy), client/access/profile/uptime counters, access mode and recent server activity. |
| **Clients** | Live authenticated clients: platform icon/label, device name, app version, protocol version, remote address, connected duration, linked access entry. **Revoke & disconnect** removes the token, unlinks the access entry and disconnects. Paired (offline) devices are listed with revoke. |
| **Access & PINs** | Per-device PIN entries: add, generate/copy, enable/disable, Ask on PC vs auto-approve, change PIN (revokes the old token + disconnects), delete. The legacy server PIN is shown only while no device entries exist. |
| **Logs** | Live in-memory mirror of tracing (5,000 lines), search, level toggles (ERROR/WARN/INFO/DEBUG), auto-follow, copy visible, clear view, open log folder. The append-only `logs/server.log` is never modified by Clear view. Hover a line for its timestamp, target and full message. |
| **Compatibility** | Server app version, protocol version, minimum client version, platform status (Windows and Android supported/verified; macOS build pipeline only — runtime validation parked; Linux parked/no prebuilt), and each connected client's app/protocol compatibility. |
| **Settings** | Close-to-tray, minimize-to-tray, start minimized, Start with Windows, config/data/log paths with Open buttons, and About/version details. |

The interface uses the same dark navy/cyan StreamDeck look, responsive layouts
that fit the 1020px minimum window, and a server-rack icon in the window/header
and tray.

## Per-device PIN access

Device PIN entries are **scoped by their device type**:

1. A **Phone** entry applies only to Android/iOS clients; a **PC** entry applies
   only to Windows/macOS/Linux; an **Any** entry applies to both.
2. For a given client, if any entry (including a disabled one) matches its
   platform family, that client must use an enabled device PIN from its matching
   entries. The legacy server PIN/no-PIN setting is bypassed **only for that
   type**. If all matching entries are disabled, that type is blocked from
   pairing (no silent fallback to legacy/no-PIN).
3. Types with **no matching entry** keep the existing legacy `[security]`
   setting — rotating/fixed server PIN or no-PIN trusted LAN — and approval as
   before (`Ask on PC` via this GUI, or `auto` from config).

Example: adding only a **Phone** PIN means Android/iOS must enter that PIN,
while the Windows PC can still connect with the legacy setting (for
`pairing = "disabled"`, that means no PIN for PCs). Add a **PC** entry to require
a PIN on PCs as well, or use **Any** to cover both types. Existing paired tokens
only keep working for types that are not governed by device PINs; once a PIN
governs a type, a token must be linked to an enabled entry of that type.

**Setting a PIN logs out matching devices immediately.** When a Phone/PC/Any
entry is added or its PIN changed, every connected device matched by that scope
is disconnected, its bearer token is revoked and its access link cleared; other
device types are untouched. On reconnect the affected app is asked for the
PIN (and PC approval if configured) and pairs again. The server also refuses
unlinked legacy tokens for a PIN-governed type, so an offline device can never
bypass the new PIN.

**Add a device:** Access & PINs → **Add device PIN** → name, expected type
(Any / Phone / PC), approval (Ask on PC recommended, or auto-approve), and a
6-digit PIN (generated or typed). The plaintext PIN is shown once in a highlighted
card with Copy; only an Argon2id PHC hash is stored. Add the entry and give the
PIN to the phone. **Adding it logs out matching connected devices immediately**
(the phone for Phone, the PC for PC, both for Any); they must pair again with the
new PIN. Other device types are not affected.

**Pair a phone:** the phone taps the PC, enters that PIN, and (for Ask on PC) the
server window comes forward with a pairing-request dialog showing the client
name/platform/app/version and the matched entry label. Approve or deny. On
approval the client token is linked to the entry. Expected phone/PC type is
enforced (a Windows client cannot use a Phone entry's PIN). Wrong PINs are
attempt-limited and temporarily locked. A PIN is never written to tracing/logs.

**Change PIN:** replaces the hash, clears the link, revokes the old client token
and disconnects the linked session; the device must pair again with the new PIN.
**Disable** blocks the PIN from pairing and immediately revokes the linked
device token, unlinks the entry and disconnects the device (if the token is
already gone it still blocks new pairings); the client will fall back to the
pairing screen. **Enable** allows the entry to pair again, but the device must
enter its PIN (and be approved, if configured) once more. Toggling is logged in
the server log.
**Delete:** removes the entry and revokes any linked session. Deleting the last
entry returns to the legacy pairing mode shown in the UI.

Data: `<data>/device_access.json` (hashes, labels, approval, linked client ID,
timestamps). Keys are generated/rotated by `argon2`; no plaintext PIN or bearer
token is stored in the file.

## Technical notes

- Crate `apps/server-app` (lib + thin main) is split into `src/app.rs`
  (lifecycle/composition, single-instance show-request polling every 500 ms),
  `src/pages/{overview,clients,access,logs,compatibility,settings}.rs`,
  `src/state.rs` (logs/access/pairing/toast/page state), `src/widgets.rs`,
  `src/modals.rs`, `src/capture.rs` (test-only `--capture-ui` harness),
  `src/update.rs` (self-update UI on the shared `streamdeck-update` crate),
  `src/runtime.rs` (background Tokio server thread, PIN watcher, GUI approval
  channel), `src/tray.rs`, `src/theme.rs`, `src/icon.rs`, `src/settings.rs`.
- Server library additions: `access.rs` (device PIN store), `presence.rs` (live
  clients), `logging::{LogHub, UiLogEntry, init_logging_with}` (UI mirror),
  `ApprovalCoordinator::channel` / `request_interactive` (GUI approval prompts),
  `runtime::{Presentation, ServeOptions, serve_with_options}` and accessors on
  `RunningServer`.
- Headless `serve()`/`--install` behaviour is unchanged except the Windows
  installer now targets the GUI app and copies both executables; the headless
  binary remains usable for CLI, `--check`, `--list-paired`, `--unpair`, etc.
- Protocol stays **v6**; clients 0.3.0+ (the released Windows/Android apps) remain
  compatible. No client rebuild is required for the server app features.
- Tests: server library 72; loopback 10 (+1 ignored); console e2e 1; GUI library
  tests 3; protocol 49 (+1 starter bundle); engine 47; client-core 42; update 11;
  Angular 124. Windows release GUI built and captured all pages with eframe
  screenshots at the v0.4.0 validation (including live Windows client and seeded
  access entries on an isolated test config/data); the refactored module layout
  keeps the same screenshot harness behind `src/capture.rs`.
