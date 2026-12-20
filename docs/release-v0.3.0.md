# StreamDeck v0.3.0

A local-first, cross-platform virtual Stream Deck: a Rust PC server plus a Windows desktop client and an Android client, discovered over mDNS and controlled over pinned QUIC/UDP. This release adds key-press sound and Android haptics, automatic countdown naming, unbounded waits, wide-screen layouts across every page, the server-rack icon, and several fixes. Protocol is **v6**; all additions are optional fields keyed off `hello_accepted`.

## Downloads

| Platform | File | Notes |
|---|---|---|
| **Windows x64 client** | `StreamDeck-0.3.0-windows-x64-client.exe` | Desktop deck UI (Angular 22 + Tauri). Unsigned: SmartScreen may ask **More info → Run anyway**. |
| **Windows x64 client installer** | `StreamDeck_0.3.0_x64-setup.exe` | NSIS installer for the desktop UI; creates **StreamDeck** shortcuts and an uninstaller. |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` | Put both next to the client exe and double-click the `.cmd`: installs the UI to `%LOCALAPPDATA%\StreamDeck\Client`, adds Desktop/Start Menu **StreamDeck** shortcuts, starts it. |
| **Windows x64 server** | `StreamDeck-Server-0.3.0-windows-x64.exe` | PC server. Run `--install` once (or use the helper) for Start Menu/Desktop/Startup shortcuts, Installed-apps entry and auto-start at sign-in. Embeds the server-rack icon and writes `server.ico` for shortcuts. |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` | Double-click helper: finds the server exe next to it, runs `--install`, and starts the server. |
| **Android** | `StreamDeck-0.3.0-android.apk` | arm64-v8a release-optimized APK, debug-key signed for sideloading; allow install from unknown sources. On Android 17+ allow **Nearby devices**. |
| **macOS** | `StreamDeck-0.3.0-macos-universal.dmg` | Universal (Apple Silicon + Intel) DMG built by the `release-macos.yml` GitHub Actions workflow; checksum in the matching `.dmg.sha256`. Unsigned/ad-hoc; runtime not device-validated on macOS. |
| **Checksums** | `SHA256SUMS.txt` | SHA-256 for the Windows client/setup/server, Android APK and installer helpers. macOS has its own `.dmg.sha256`. |

The repository is private, so sign in to GitHub to download assets.

## Quick start (Windows)

1. Install the server: put `StreamDeck-Server-0.3.0-windows-x64.exe` and `Install-StreamDeck-Server.cmd` in one folder and double-click the helper — or run `StreamDeck-Server-0.3.0-windows-x64.exe --install` (add `--config <toml>` / `--data-dir <dir>` to migrate an existing setup).
2. Install the UI: put `StreamDeck-0.3.0-windows-x64-client.exe`, `Install-StreamDeck-Client.cmd` and `install-windows-client.ps1` in one folder and double-click the `.cmd` — or run `StreamDeck_0.3.0_x64-setup.exe`.
3. Launch **StreamDeck**, connect to the PC (PIN shown in the server console/Start-Menu app; approve it).
4. On Android, install the APK, open it, tap the PC, enter the PIN and approve.

Allow **UDP 41920/41921** (QUIC) and **UDP 5353** (mDNS) on Private networks if Windows Firewall asks.

## Highlights

- **Key-press feedback:** clicking/tapping a deck key plays the bundled click sound on Windows and Android normal ringer mode. Android **vibrate mode** performs a quick 18 ms haptic tick with no sound; **silent mode** does nothing. Long-press edits and right-clicks stay silent. A normal `VIBRATE` permission is used (no runtime prompt).
- **Automatic delay naming:** any Wait-before or Wait-step total is appended to the action/key name automatically — e.g. `Shutdown` + `1200000` ms → **`Shutdown 20 min`**, `30 s`, `1 min 30 s`, `60 min`. Changing or removing the delay updates the suffix; an existing suffix is replaced, never stacked.
- **Unbounded waits/countdowns:** removed the old 60 s/step and 10 min/action caps. Wait-before and Wait steps accept any duration (1 hour, 24 hours, …); only the script **Timeout** remains capped at 120 000 ms as an execution safety cutoff. Countdown keys show the remaining seconds (1200→1 for 20 min, 3600→1 for 1 hour).
- **Wide-screen UI for every page:** the New key/Change action chooser is centred at 1120px with auto-fill grids (OS actions one row, installed apps 5 across); Edit key 860px; Edit profile 1180px; confirmations 720px; Profiles is a centred two-column list + New profile; Import/Export 960px; Delete 720px; application picker 860px; hotkey recorder 700px. Settings keeps its centred two-column layout. Mobile collapses to one column.
- **Server icon:** the server exe embeds the server-rack artwork; `--install` writes `server.ico` and points Desktop/Start Menu/Startup and Installed-apps at it, so Explorer shows the new icon after an upgrade.
- **Shutdown fixes:** the `Shutdown 20 min` action now uses engine countdown (Wait before 1200000) + PowerShell `shutdown.exe /s /f /t 0`. A bash `cmd.exe /c` script was replaced because Git Bash path conversion started an interactive cmd and never ran shutdown.
- **Also included from the 0.2.x line:** Angular 22 client (React removed), real installed-app icons, server-driven OS actions, Windows User accounts with password-less signed-in **Switch** + one-key **Switch user** toggle (auto-login/password storage removed), and the 2026-12-20 lockout-incident fixes.

## Upgrading from v0.2.0

- Protocol stays **v6**; use matching versions for all features. Profiles, actions and pairings are compatible.
- The Wait-before/Wait limits are gone; values like `1200000`, `3600000` or `86400000` are accepted and saved.
- Existing actions with delays are shown with the duration suffix on the next edit/save (for example `Shutdown 20 min`).
- Android versionName `0.3.0` / versionCode `3000`; install over the previous sideload APK.
- The Windows helper is unchanged in scope: signed-in session switching only, no auto-login.

## Known limitations

- **Windows binaries are unsigned** (server, client, NSIS setup); SmartScreen warnings are expected. The server install is a per-user Startup app (not a Windows service) so it runs in the signed-in desktop for input injection.
- **Session switching is Windows-only and needs both accounts signed in.** No password auto-login, saved credential or Windows autologon exists; after a reboot/sign-out sign in to the second account once. The helper is a SYSTEM scheduled task installed with a one-time elevated prompt (no UAC bypass).
- **Android:** arm64-v8a, debug-key signed (sideload only; no Play Store signing/AAB). Key haptics/silent handling were built and permission-verified in the APK but not device-tested in this pass (no ADB device attached). Keep-screen-on applies only while the app is foreground.
- **macOS** CI DMG is unsigned/ad-hoc and not device-validated; Linux has no prebuilt artifact.
- Script **Timeout** remains bounded at 120 s; delays inside a script (e.g. `sleep`) are invisible to the countdown — use Wait-before/Wait for animated countdowns. `remaining_ms` is 32-bit, giving a practical countdown ceiling of ~49 days.
- Config **macro operation** delays still use `streamdeck-input` bounds (60 s/op, 10 min total); this does not affect Wait/Wait-before steps.
- Installed-app icons are extracted on Windows and best-effort on macOS; list cached up to 60 s. Shared state is per server instance; last-writer-wins per operation. Two separate PCs, DHCP/Wi-Fi roam, long soak/Doze and Android 15/16 remain untested as documented in [docs/device-validation.md](docs/device-validation.md).

## Verification summary

- Angular **81/81** tests; Rust: protocol **49**, engine **47**, server library **54**, client-core **37**; loopback integration suite compiles.
- Windows: server `0.3.0` built with embedded rack icon; client built (Tauri + NSIS) and installed; wide layouts and Settings validated at 2560×1369; key-click playback confirmed via CDP (`sounds/key-click.mp3`, volume 0.55); auto-delay naming covered by tests (Shutdown 1200000 → `Shutdown 20 min`).
- Android: `0.3.0` / versionCode `3000` APK built, zipaligned, signed (v2+v3), `VIBRATE` permission present; not installed on a phone in this pass.
- macOS: workflow run [50574001327](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50574001327) built the universal DMG and checksum: run [50574001327](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50574001327) built and attached the 9.3 MB DMG and checksum (hash `8a525e8e…2c21`).
- Full history and incident notes: [docs/angular-migration-audit.md](docs/angular-migration-audit.md); device validation: [docs/device-validation.md](docs/device-validation.md).

## Checksums

`SHA256SUMS.txt` from this release (Windows + Android + helpers):

```
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
b14467ec1ddcfc5c58071e7a5fcefe4041f850b455d15315968636e885b98410  StreamDeck_0.3.0_x64-setup.exe
40ba8c3e5991191170a673be7cd0f47d332f3a8890141c76a2591e9aaf314cc5  StreamDeck-0.3.0-android.apk
a44d635596e2db0694a030afb3cbc7ec35f64804805ce2fa6a9ef4cffa260b07  StreamDeck-0.3.0-windows-x64-client.exe
1532df5425b82185f8d88a7bcd6dd43ef2d227690c6afc6e0b7c58d1f975b247  StreamDeck-Server-0.3.0-windows-x64.exe
```

macOS DMG checksum (`StreamDeck-0.3.0-macos-universal.dmg.sha256`):

```
8a525e8e921c23f0065829eb161c79807628a54dc9badb03cf5808245f702c21  StreamDeck-0.3.0-macos-universal.dmg
```

Full documentation: [README](https://github.com/AnassAzeroual/StreamDeckv2/blob/main/README.md) · [device validation](https://github.com/AnassAzeroual/StreamDeckv2/blob/main/docs/device-validation.md) · [protocol](https://github.com/AnassAzeroual/StreamDeckv2/blob/main/docs/protocol.md).
