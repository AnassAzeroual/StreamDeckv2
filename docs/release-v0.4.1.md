# StreamDeck v0.4.1

This release adds the **key-click sound picker**, the **Android update button**, and
the first public release of the native Windows server app with per-device PINs.
Protocol is **v6**. The repo and releases are now public.

## Downloads

| Platform | File | Notes |
|---|---|---|
| **Windows x64 client** | `StreamDeck-0.4.1-windows-x64-client.exe` | Desktop deck UI (Angular 22 + Tauri). Unsigned: SmartScreen may ask **More info → Run anyway**. |
| **Windows x64 client installer** | `StreamDeck_0.4.1_x64-setup.exe` | NSIS installer for the desktop UI; creates **StreamDeck** shortcuts and an uninstaller. |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` | Put both next to the client exe and double-click the `.cmd`: installs the UI to `%LOCALAPPDATA%\StreamDeck\Client`, adds Desktop/Start Menu **StreamDeck** shortcuts, starts it. |
| **Windows x64 server (headless CLI/installer)** | `StreamDeck-Server-0.4.1-windows-x64.exe` | PC server and installer. For v0.4 also put the server app exe next to it. |
| **Windows x64 server app** | `StreamDeck-Server-App-0.4.1-windows-x64.exe` | Native egui server control center + tray. Required sibling for the v0.4 server installer. |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` | Put both server exes and this helper in one folder, then double-click the helper. |
| **Android** | `StreamDeck-0.4.1-android.apk` | arm64-v8a release-optimized APK, debug-key signed for sideloading; versionName `0.4.1`, versionCode 4001. |
| **Checksums** | `SHA256SUMS.txt` | SHA-256 for all attached assets. |
| **macOS** | `StreamDeck-0.4.1-macos-universal.dmg` | Attached by the `release-macos.yml` workflow to this release; checksum in the matching `.dmg.sha256`. Unsigned/ad-hoc; runtime not device-validated on macOS. |

## Highlights

- **Key click sounds (Settings → Key click sound):** exactly five bundled clips
  are offered; preview first or select one. The choice is saved only on that
  device and used for deck key presses. Clips:
  - humordome — “Soft UI Pop · Light Minimal Click”
  - freesoundeffects — “Button Click”
  - Universfield — “UI Button Click”
  - Universfield — “Menu Button Click”
  - SoundReality — “Sound of Mouse Click 4” (the existing default)
  Used under the Pixabay Content License; credits/source links are in
  [sound-credits.md](sound-credits.md).
- **Android update button:** the deck header shows a download icon only when the
  latest public GitHub release is newer than the installed app (checks
  `releases/latest`). Tapping it downloads the release APK, verifies SHA-256
  when GitHub provides an asset digest, checks package name, exact version,
  newer versionCode and signing certificate, then opens Android's installer.
  First install asks to allow StreamDeck to install unknown apps; Android always
  shows its own final confirmation.
- **Startup auto-enter:** with exactly one connectable PC, the initial server
  picker enters it automatically after a short discovery settle; tapping the
  deck power-off icon / Back to PCs keeps the list visible instead.
- **Native Windows server app:** tray GUI (no WebView), Overview/Clients/Access &
  PINs/Logs/Compatibility/Settings, live approval prompts, per-device PIN entries
  scoped by Phone/PC/Any. Adding or changing a PIN immediately logs out matching
  devices; disabling revokes/disconnects the linked device. The GUI is installed
  as `streamdeck-server.exe` (retaining existing Windows Firewall allowances),
  the CLI as `streamdeck-server-cli.exe`; both ship in this release.
- **Windows client:** same shared Angular UI (including the sound picker and
  auto-enter). The in-app updater is Android-only; desktop has no native update
  bridge.

## Upgrading from 0.4.0 / 0.3.0

- Android 0.4.0: because v0.4.1 is newer, launch the app while connected to the
  deck and tap the new download icon in the header.
- Windows: install the new client and server using the installers/helper above.
  For an existing v0.4 GUI install, place both server exes together and run
  `Install-StreamDeck-Server.cmd`.

## Quick start (Windows)

1. Put `StreamDeck-Server-0.4.1-windows-x64.exe`,
   `StreamDeck-Server-App-0.4.1-windows-x64.exe` and
   `Install-StreamDeck-Server.cmd` in one folder; double-click the helper.
2. Install the UI with `StreamDeck_0.4.1_x64-setup.exe`, or put the client exe plus
   `Install-StreamDeck-Client.cmd` and `install-windows-client.ps1` together.
3. Launch **StreamDeck**, connect to the PC and pair (device PIN + PC approval).
4. On Android, install `StreamDeck-0.4.1-android.apk` or update from 0.4.0 with
   the in-app download button.

Allow **UDP 41920/41921** (QUIC) and **UDP 5353** (mDNS) on Private networks if
Windows Firewall asks. The v0.4 installer keeps the historical
`streamdeck-server.exe` GUI filename so existing firewall rules continue to work.

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
f19f770ea1fc185194b9f1c9d35eb7b124925a569dc0cec6c29685fbbcdb158e  StreamDeck_0.4.1_x64-setup.exe
d489420227138411e72efb1c3b3d67ce862cc47c569cde92905134f076a3b5a1  StreamDeck-0.4.1-android.apk
3a61b1a8450870f772171c43381df13cd0057345f6e1138af657b8aaacc83393  StreamDeck-0.4.1-windows-x64-client.exe
27beb3bf01f935be1e6ed77052ca84ba756d48a18ea0a4b0e7c454b061fdf2d4  StreamDeck-Server-0.4.1-windows-x64.exe
4c48811bc09f85f52cc4cd21a0c9a0edc5b4556a6c8888b47ba67379359b5eb9  StreamDeck-Server-App-0.4.1-windows-x64.exe
```

## Validation on the S25 Ultra

- Installed 0.4.0 (versionCode 4000) detected v0.4.1:
  `update check: current=0.4.0 latest=0.4.1 -> available
  (StreamDeck-0.4.1-android.apk)`.
- The header showed the blue download icon and the “StreamDeck 0.4.1 is
  available” toast. Tapping it downloaded/validated the APK, opened Android's
  install-unknown-apps permission screen, then the package installer. Play
  Protect reported the app safe and the install completed;
  `dumpsys package com.streamdeck.client` showed versionName 0.4.1 /
  versionCode 4001.
- The updated app logged `current=0.4.1 latest=0.4.1 -> up_to_date` and hid the
  download icon.
- Settings → **Key click sound** showed the five clips with Preview buttons and
  selected SoundReality (the old default). Universfield “UI Button Click” was
  previewed and selected; the highlight moved and the confirmation toast
  appeared. Angular 92 tests pass.

The macOS DMG is attached by the `release-macos.yml` workflow after release
(dispatched for v0.4.1).
