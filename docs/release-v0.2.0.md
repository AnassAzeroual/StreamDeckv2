# StreamDeck v0.2.0

A local-first, cross-platform virtual Stream Deck: a Rust PC server plus a Windows desktop client and an Android client, discovered over mDNS and controlled over pinned QUIC/UDP. This release replaces the React UI with **Angular 22**, adds real app icons, server-driven OS actions, Windows session switching and a redesigned Settings page. Protocol is **v6**; all v0.2.0 additions are optional fields keyed off `hello_accepted`, so v0.1.0 peers remain compatible.

## Downloads

| Platform | File | Notes |
|---|---|---|
| **Windows x64 client** | `StreamDeck-0.2.0-windows-x64-client.exe` | Desktop deck UI (Angular 22 + Tauri). Unsigned: SmartScreen may ask **More info → Run anyway**. |
| **Windows x64 client installer** | `StreamDeck_0.2.0_x64-setup.exe` | NSIS installer for the desktop UI; creates **StreamDeck** shortcuts and an uninstaller. |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` | Put both next to the client exe and double-click the `.cmd`: installs the UI to `%LOCALAPPDATA%\StreamDeck\Client`, adds Desktop/Start Menu **StreamDeck** shortcuts, starts it. |
| **Windows x64 server** | `StreamDeck-Server-0.2.0-windows-x64.exe` | PC server. Run `--install` once (or use the helper) for Start Menu/Desktop/Startup shortcuts, Installed-apps entry and auto-start at sign-in. Embeds the server-rack icon. |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` | Double-click helper: finds the server exe next to it, runs `--install`, and starts the server. |
| **Android** | `StreamDeck-0.2.0-android.apk` | arm64-v8a release-optimized APK (~13.6 MB), debug-key signed for sideloading; allow install from unknown sources. On Android 17+ allow **Nearby devices**. |
| **macOS** | `StreamDeck-0.2.0-macos-universal.dmg` | Universal (Apple Silicon + Intel) DMG, 9.3 MB, built by the `release-macos.yml` GitHub Actions workflow run [50567424643](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50567424643) (success); checksum in the matching `.dmg.sha256`. Unsigned/ad-hoc; runtime not device-validated on macOS. |
| **Checksums** | `SHA256SUMS.txt` | SHA-256 for the Windows client/setup/server, Android APK and installer helpers. macOS has its own `.dmg.sha256`. |

The repository is private, so sign in to GitHub to download assets.

## Quick start (Windows)

1. Install the server: put `StreamDeck-Server-0.2.0-windows-x64.exe` and `Install-StreamDeck-Server.cmd` in one folder and double-click the helper — or run `StreamDeck-Server-0.2.0-windows-x64.exe --install` (add `--config <toml>` / `--data-dir <dir>` to migrate an existing setup). It installs to `%LOCALAPPDATA%\StreamDeck`, creates **StreamDeck Server** shortcuts, and starts minimized.
2. Install the UI: put `StreamDeck-0.2.0-windows-x64-client.exe`, `Install-StreamDeck-Client.cmd` and `install-windows-client.ps1` in one folder and double-click the `.cmd` — or run `StreamDeck_0.2.0_x64-setup.exe`. This creates **StreamDeck** Desktop/Start Menu shortcuts.
3. Launch **StreamDeck**, connect to the PC (PIN shown in the server console/Start-Menu app; approve it).
4. On Android, install the APK, open it, tap the PC, enter the PIN and approve.
5. Click an empty key to open the action chooser; right-click a key (long-press on Android) to edit it.

Allow **UDP 41920/41921** (QUIC) and **UDP 5353** (mDNS) on Private networks if Windows Firewall asks.

## Highlights

- **Angular 22 client (React removed):** standalone/zoneless UI with signals, typed forms, lazy routes and 75 Vitest tests. Collapsible sticky chooser categories; deterministic dirty-discard navigation; all previous features ported (deck, folders, profiles/import/export, settings, key editor, ActionBuilder, app picker, hotkey recorder, pairing).
- **Installed apps with real icons:** the chooser lists installed apps with search, real 64×64 icons extracted by the PC (searchable; monogram fallback), and creates editable Launch actions.
- **OS actions category:** server-selected **Lock, Sleep, Sign out, Restart, Shut down** on Windows (plus macOS/Linux equivalents); choosing one creates a Launch key. The old generic `tsdiscon` “Switch user” action was removed.
- **Windows User accounts — signed-in switching only:** the chooser lists only accounts that currently have a signed-in Windows session. **Switch** creates a password-less `switch_session` key (`tscon`, both sessions keep running); **Use toggle** creates the one-key **Switch user** action for the other signed-in account. No password, credential or auto-login exists in this release: a missing session only returns `No signed-in session for <user>. Nothing was changed.` and never signs the current user out. Both accounts must be signed in; after a reboot/sign-out, sign in to the second account once.
- **Settings redesign:** centred two-column layout on wide windows, device information (This device, Platform, App version), Server ID pill, and the Android keep-screen-on control.
- **Windows icons & shortcuts:** the server exe embeds a server-rack icon (glowing StreamDeck key in a rack) for its Desktop/Start Menu/Startup and Installed-apps entries; the client has its own shortcuts and installer helper.
- **Fixes:** disconnected local sessions (`qwinsta` rows with a blank session name) are parsed correctly; the Windows 11 25H2 account chooser is kept enabled by the helper; key-editor dirty discard returns reliably; macOS/Linux OS actions are server-driven.

## Upgrading from v0.1.0

- Protocol stays **v6**; new `hello_accepted` fields (`applications[].icon`, `system_actions`, `user_accounts`) are optional. Use matching versions for all new features.
- The Windows helper is optional; install it elevated once (`apps/server/windows/install-switch-helper.ps1`) if you want session-switch keys. The installer removes legacy credentials/autologon files from pre-release builds.
- The client UI moved from React to Angular 22; Tauri bindings/commands are regenerated (25 commands). Existing profiles, actions and pairings are compatible.
- The Android APK is now built from Angular and has `versionName 0.2.0` / `versionCode 2000`; install over the previous sideload APK.

## Known limitations

- **Windows binaries are unsigned** (server, client, NSIS setup); SmartScreen warnings are expected. The server install is a per-user Startup app (no admin, no Windows service) so it runs in the signed-in desktop for input injection.
- **Session switching is Windows-only and needs both accounts signed in.** There is no password auto-login, saved credential or Windows autologon; signing out/rebooting removes the second session until you sign in to it once. The helper is a SYSTEM scheduled task installed with a one-time elevated prompt (no UAC bypass).
- **Android APK is arm64-v8a and debug-key signed** (sideload only; no Play Store signing/AAB). Keep-screen-on applies only while the app is in the foreground.
- **macOS build is CI-produced and unsigned**; runtime support (Accessibility, input injection) is implemented but not device-validated. Linux has no prebuilt artifact.
- Installed-app icons are extracted on Windows (validated on 123 apps) and best-effort on macOS (untested); Icon-less apps fall back to monograms. The installed-apps list is cached up to 60 s.
- Shared deck state is per server instance (not per OS account); profiles are last-writer-wins per operation. Inline script stdout/stderr is per run, not streamed. Two physically separate PCs, DHCP/Wi-Fi roam, long soak/Doze and Android 15/16 remain untested as documented in [docs/device-validation.md](docs/device-validation.md).
- When switching from a signed-in session, the screen changes to the other account; if you press a key for the account that is already active it is a logged no-op. Check `C:\ProgramData\StreamDeckSwitch\worker.log` and the server log for what a key did.

## Verification summary

- Angular 75/75 tests; Rust: protocol 48, server library 54, client-core 37; loopback integration suite compiles.
- Windows validation on the S25 Ultra + Windows host: installed-apps chooser with 123 real icons, OS actions, key editor, session switch/toggle and Settings page; server-rack icon embedded and displayed; Windows client built with Tauri + NSIS and installed locally; Android `0.2.0`/`2000` APK built and signed (v2+v3), `aapt2` badging verified.
- macOS DMG built by CI (`release-macos.yml` run [50567424643](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50567424643), success at 2026-12-20T01:59:45Z): `StreamDeck-0.2.0-macos-universal.dmg` (9,748,033 bytes) + `.dmg.sha256` attached to this release; checksum `768ed66021641d99ca1433e8c965267b4cd409b9017fba6886b81dc293f8f2c7`. Not runtime-tested on a Mac.
- Full history and the 2026-12-20 auto-login incident/removal: [docs/angular-migration-audit.md](docs/angular-migration-audit.md); device validation: [docs/device-validation.md](docs/device-validation.md).

## Checksums

`SHA256SUMS.txt` from this release (Windows + Android + helpers):

```
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
f2af3bb3bd874e4718d308d47bf771ab0a6f108e13735e2dec275814ccdd52ff  StreamDeck_0.2.0_x64-setup.exe
66d3b8f52df1a3f747f2254700f551eea5d84f927d73bea59d51dd62c63581db  StreamDeck-0.2.0-android.apk
0b6b0ce71a5e76d16fdbdd20d952befdec280b125f5ed7fc5f53517c2ff0e068  StreamDeck-0.2.0-windows-x64-client.exe
070ceb172a8151e3c0029e471dbcee298105206259b8a43835f3dac72f2af92a  StreamDeck-Server-0.2.0-windows-x64.exe
```

macOS DMG checksum (`StreamDeck-0.2.0-macos-universal.dmg.sha256`):

```
768ed66021641d99ca1433e8c965267b4cd409b9017fba6886b81dc293f8f2c7  StreamDeck-0.2.0-macos-universal.dmg
```

Full documentation: [README](https://github.com/AnassAzeroual/StreamDeckv2/blob/main/README.md) · [device validation](https://github.com/AnassAzeroual/StreamDeckv2/blob/main/docs/device-validation.md) · [protocol](https://github.com/AnassAzeroual/StreamDeckv2/blob/main/docs/protocol.md).
