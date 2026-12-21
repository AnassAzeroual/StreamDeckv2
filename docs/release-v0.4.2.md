# StreamDeck v0.4.2

Patch release: **the in-app update button now exists in all three apps** — the
Android phone, the Windows desktop client and the native Windows server app.

## Downloads

| Platform | File | Notes |
|---|---|---|
| **Android** | `StreamDeck-0.4.2-android.apk` | arm64-v8a release-optimized APK, debug-key signed; versionName `0.4.2`, versionCode 4002. |
| **Windows x64 client** | `StreamDeck-0.4.2-windows-x64-client.exe` | Desktop deck UI (Angular 22 + Tauri); now checks GitHub for updates and shows the download button in the deck header when one is available. Unsigned. |
| **Windows x64 client installer** | `StreamDeck_0.4.2_x64-setup.exe` | NSIS installer for the desktop UI; creates shortcuts + uninstaller. |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` | Put both next to the client exe and double-click the `.cmd` (or use the NSIS installer). |
| **Windows x64 server (headless CLI/installer)** | `StreamDeck-Server-0.4.2-windows-x64.exe` | PC server and installer; for v0.4 also put the server app exe next to it. |
| **Windows x64 server app** | `StreamDeck-Server-App-0.4.2-windows-x64.exe` | Native egui control center + tray; now shows the update button in the header between the connected-clients label and the Online pill. |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` | Put both server exes and this helper in one folder, then double-click the helper. |
| **Checksums** | `SHA256SUMS.txt` | SHA-256 for all attached assets. |
| **macOS** | `StreamDeck-0.4.2-macos-universal.dmg` | Built by the `release-macos.yml` workflow and attached to this release. |

## What changed

- **All-app update button**
  - **Android** (from 0.4.1): download icon in the deck header; check +
    download + SHA/signature/version validation + Android package installer.
  - **Windows desktop client:** the deck header now checks the latest GitHub
    release at startup. If it is newer, the same download icon appears. Clicking
    it downloads `StreamDeck-<version>-windows-x64-client.exe`, verifies its
    SHA-256 against the release `SHA256SUMS.txt`, then a detached PowerShell
    helper waits for the client to exit, replaces the installed exe and starts
    the new version. Settings, paired servers and profiles are kept.
  - **Server app:** at startup it checks the latest release. When newer, a cyan
    **↓ Update X.Y.Z** button appears in the top bar between
    “N clients connected” and the **Online** pill. Clicking it downloads both
    `StreamDeck-Server-<version>-windows-x64.exe` and
    `StreamDeck-Server-App-<version>-windows-x64.exe`, verifies both against
    `SHA256SUMS.txt`, runs the new server installer (which preserves config/data
    and restarts the GUI).
  - If the latest release is the same or older, no button is shown. Browser
    previews do nothing.
- **Five bundled key-click sounds** (from 0.4.1): Settings → **Key click sound**
  lists humordome, freesoundeffects, Universfield ×2 and SoundReality, with
  Preview + select; the choice is stored only on that device. Credits:
  [sound-credits.md](sound-credits.md).
- **Everything from v0.4.1** remains included: startup auto-enter, per-device
  scoped PINs and immediate logout on PIN add/change, native server control
  center, Windows firewall-path fix.

## Notes

- Windows client/server update checks use the built-in Windows PowerShell for
  HTTPS; no extra runtime is required. Both verify SHA-256 against the release
  checksum asset before installing. No admin/UAC prompt is needed for the
  per-user installs.
- If an update check fails (offline, rate limit), apps keep working and simply
  do not show the button. Restart the app to retry.
- The repository and releases are public; latest release metadata is read from
  `api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest`.

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
dea9d31f91ea04c5a5f329b318d3dee9122ef75153880e48d16d9ce5c6b44606  StreamDeck_0.4.2_x64-setup.exe
7f443f4700a608daae03fede6bb4da0d44d163827bf499cf08fee79d70241a4c  StreamDeck-0.4.2-android.apk
91e66a5313a3d10c6bf00b3800c29669df10bc8b61329b89ac5fa6e8061b20ba  StreamDeck-0.4.2-windows-x64-client.exe
c8a9d55f0f64b0be18617e0c8f4587bb094cb34b0a6cfeaea09f8ae7fac97a1a  StreamDeck-Server-0.4.2-windows-x64.exe
ee29ef8501866446a23cb32523ca379625ed4974e03408d0d647d74f715f823e  StreamDeck-Server-App-0.4.2-windows-x64.exe
```

## Validation (S25 Ultra + this Windows machine)

The Windows client and server app installed locally before this release were
built from the new updater code at 0.4.1 and installed; the public 0.4.1 builds
predate these updaters. After publishing v0.4.2:

- **Windows client 0.4.1:** relaunching showed the download icon in the deck
  header before the signal icon. Clicking it downloaded the 0.4.2 client,
  verified SHA-256, exited, replaced the installed exe and relaunched. File
  version is now 0.4.2 and the download icon is hidden.
- **Server app 0.4.1:** the header showed **↓ Update 0.4.2** between the
  connected-clients label and the Online pill. Clicking downloaded both 0.4.2
  server executables + SHA256SUMS.txt, verified and installed them; the installed
  `streamdeck-server.exe` and `streamdeck-server-cli.exe` now match the 0.4.2
  asset hashes and the header reads v0.4.2 with no update button.
- **Android 0.4.1:** the existing in-app updater logged
  `update check: current=0.4.1 latest=0.4.2 -> available
  (StreamDeck-0.4.2-android.apk)` and the deck header showed the blue download
  icon. Tapping it downloaded the 12.47 MB APK and opened the system installer;
  Update → Play Protect scan (“app seems safe”) → Install completed. The phone
  now reports versionName 0.4.2 / versionCode 4002 and logs
  `current=0.4.2 latest=0.4.2 -> up_to_date` with no download icon. The full
  Android update path was exercised end-to-end in both release passes.

Angular 92 tests pass; Rust `streamdeck-client` update tests 2, server-app
tests 5 pass. The macOS DMG workflow was dispatched for v0.4.2 (run
50819843203).
