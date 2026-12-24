# StreamDeck v0.4.30

macOS parity, permission recovery, and a native macOS updater for both the
client and server apps.

## What's new

- **macOS-aware key authoring:** script language, launch-tool, close-window, and
  hotkey defaults follow the platform reported by the connected server. The
  default binding is also passed to the profile sidebar as well as the key
  editor.
- **macOS app discovery:** `/Applications`, `/System/Applications`, and user
  Applications are scanned through nested folders such as
  `/System/Applications/Utilities`. App bundles are opened through
  `/usr/bin/open`; old `/usr/bin/open -a <bundle>` choices remain highlighted.
- **Reliable macOS system actions:** `/usr/bin/osascript`, `/usr/bin/open`, and
  `/usr/bin/pmset` are resolved explicitly. Scripts wait up to 15 seconds for a
  result, honor cancellation, report localized permission failures, and never
  report success while a command is still unresolved.
- **Automatic permission recovery:** when Accessibility permission is missing,
  the server app opens System Settings on the correct page and brings it to the
  front. The same guidance re-opens when a Lock or other action fails for that
  permission. The page is called **Device Control and Data Access** on macOS 27+
  and **Accessibility** on earlier versions.
- **Native macOS updater:** macOS no longer calls the Windows-only PowerShell
  path. The server app and desktop client check GitHub through `/usr/bin/curl`,
  verify the DMG with `/usr/bin/shasum`, mount it with `/usr/bin/hdiutil`, stage
  the app with `/usr/bin/ditto`, and relaunch it with `/usr/bin/open`. Server
  config and scripts are preserved across updates. Windows keeps its PowerShell
  installer.
- **Validation and documentation:** the QUIC launch test is portable to macOS;
  the server covers the exact UI-log format used for permission-failure
  detection; CI now runs Rust formatting/tests on Ubuntu, Windows, and macOS and
  the Angular tests plus production build. Documentation links, test counts,
  and encoding were repaired.

## Install

- **Windows client:** `StreamDeck-0.4.30-windows-x64-client.exe`, or the
  traditional `StreamDeck-Client-Setup-0.4.30-windows-x64.exe`.
- **Windows server:** `StreamDeck-Server-App-0.4.30-windows-x64.exe`; the
  optional headless CLI is `StreamDeck-Server-0.4.30-windows-x64.exe`.
- **Android:** `StreamDeck-0.4.30-android.apk` for arm64-v8a.
- **macOS client:** `StreamDeck-0.4.30-macos-universal.dmg`.
- **macOS server:** `StreamDeck-Server-App-0.4.30-macos-universal.dmg`.

The macOS builds are universal (`arm64` + `x86_64`) and ad-hoc signed. Because
of ad-hoc signing, updating the app can invalidate its earlier Accessibility
grant; remove and re-add StreamDeck Server in System Settings, or run
`tccutil reset Accessibility com.streamdeck.server`, then relaunch and enable it
once.

Protocol v6 and the shared profile/action format are unchanged.

**Android signing key changed in v0.4.30.** The APK is signed with a new debug
key (certificate SHA-256
`c8b3c8609805e558bc998a0572da0bc5bc45e792a21b14e0135dc49bd159d7aa`). Android
will reject it as an in-place update over v0.4.27–v0.4.29. Uninstall StreamDeck
once, then install v0.4.30. Keep the new `~/.android/debug.keystore` for all
future Android releases.

## Verification

- GitHub CI [run 51670326088](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51670326088)
  passed: Rust formatting, core workspace tests on Ubuntu, Windows and macOS,
  and the Angular tests (28 files, 146 tests) plus production build.
- [macOS run 51668792319](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51668792319)
  passed both universal jobs; the client and server DMGs were mounted and
  checked (arm64 + x86_64, bundle ID, version, and server `--check`).
- [Windows run 51668796553](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51668796553)
  built and uploaded the portable client, NSIS installer, server CLI and
  server GUI.
- Android release APK built locally: `versionName=0.4.30`, `versionCode=4030`,
  arm64-v8a, signed and verified with APK Signature Scheme v2/v3.
- `streamdeck-update`: 15 tests, including macOS checksum parsing and helper
  quoting.
- macOS updater smoke check against the published v0.4.29 client and server
  DMGs: curl download, `.dmg.sha256`, `hdiutil verify`, read-only mount, and
  bundle identifier/version inspection all passed.
- Universal macOS client and server builds pass signature, architecture, and
  `--check` validation.

Checksums in `SHA256SUMS.txt` (Windows + Android):

```text
f3ac00baa5e4b1aee40c25b68788dffd92ad3e5dae0eecc294a665add904377f  StreamDeck-0.4.30-android.apk
81c362f25a005c5567551290b12c29dafaf884ccfd8d8b43bf77dcbfce83ce4c  StreamDeck-0.4.30-windows-x64-client.exe
d143899ba47635b87517ecf86760e3e7565c0ad9a90af006775aa72c45b1f6b5  StreamDeck-Client-Setup-0.4.30-windows-x64.exe
bce8722c823e07c9cae26ff2b928e8b58bf60b1043c2741e30fffc30bb7d8c0b  StreamDeck-Server-0.4.30-windows-x64.exe
414388ef21bc7235caadb7aea1c8ff0c89c2317430043b6e5a4d665229cfa3fa  StreamDeck-Server-App-0.4.30-windows-x64.exe
```

Each macOS DMG has its own `.sha256` sidecar:

```text
7f66c28e29c6401cfd5a0f60d84f8e9db2dc1b71eb48b5ddad6f201dcd2bcae4  StreamDeck-0.4.30-macos-universal.dmg
6696be54226d52b679e49b9998544eb4dce33651c831c5f5f3771ebad419582c  StreamDeck-Server-App-0.4.30-macos-universal.dmg
```
