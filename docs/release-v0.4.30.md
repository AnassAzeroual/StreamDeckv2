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

## Verification

- Full Rust workspace tests pass on macOS.
- Angular: 28 test files, 146 tests, plus production build.
- `streamdeck-update`: 15 tests, including macOS checksum parsing and helper
  quoting.
- macOS updater smoke check against the published v0.4.29 client and server
  DMGs: curl download, `.dmg.sha256`, `hdiutil verify`, read-only mount, and
  bundle identifier/version inspection all passed.
- Universal macOS client and server builds pass signature, architecture, and
  `--check` validation.

The release assets are built from the `v0.4.30` tag; Windows and Android assets
use the matching package names above and `SHA256SUMS.txt`. macOS has a matching
`.dmg.sha256` for each DMG.
