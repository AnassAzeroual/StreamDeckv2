# StreamDeck v0.4.31

Repeating actions, server-reported script availability, and stable macOS
code signing.

## What's new

- **Repeat until stopped:** enabled actions now have a `Repeat after (ms)`
  interval (default 60 seconds, minimum 100 ms). The action runs, completes its
  steps, shows a countdown on the key for the repeat interval, then runs again
  indefinitely.
- **Press again to stop:** pressing the same repeating action while it is
  running or counting down cancels the script/countdown and removes its
  countdown. It does not start another run.
- **Safety rules:** a script timeout or failed step stops the repeat and shows
  the error. Repeat actions use momentary feedback and `drop` concurrency;
  folder actions cannot repeat. The repeat timer is not persisted across a
  server restart.
- **Dynamic script languages:** the server now reports the interpreters that
  resolve on it, and the key editor shows unavailable languages disabled as
  `(not installed)`. New script steps choose an installed language. The same
  server feedback is honored by Windows, macOS and Android clients.
- **Stable macOS signing:** CI signs both macOS bundles with a persistent
  `StreamDeck Local Code Signing` certificate. The designated requirement uses
  a certificate root instead of a changing cdhash, so Accessibility and Local
  Network grants survive later releases signed with the same certificate.
  This remains self-signed/not notarized.
- **Protocol v7:** `CustomAction.repeat_after_ms` and the `stopped` execute
  disposition are breaking for older peers. Update the server and all clients
  to v0.4.31 together. v0.4.30 clients cannot connect to a v0.4.31 server.

## Install

- **Windows client:** `StreamDeck-0.4.31-windows-x64-client.exe` or
  `StreamDeck-Client-Setup-0.4.31-windows-x64.exe`.
- **Windows server:** `StreamDeck-Server-App-0.4.31-windows-x64.exe`; optional
  headless CLI: `StreamDeck-Server-0.4.31-windows-x64.exe`.
- **Android:** `StreamDeck-0.4.31-android.apk` for arm64-v8a.
- **macOS client:** `StreamDeck-0.4.31-macos-universal.dmg`.
- **macOS server:** `StreamDeck-Server-App-0.4.31-macos-universal.dmg`.

The macOS builds are universal (`arm64` + `x86_64`), self-signed and not
notarized. After moving from an older ad-hoc build, reset and re-enable
Accessibility once:
`tccutil reset Accessibility com.streamdeck.server`, then relaunch and enable
it. Later releases signed with the same certificate retain the grant.

The Android signing key is unchanged from v0.4.30; release-over-release updates
from v0.4.30 work.

## Verification

- Full Rust workspace tests pass on macOS.
- Angular: 28 test files, 152 tests, plus production build.
- CI includes a macOS signing-identity smoke check and validates the
  certificate-root designated requirement.
- Build and checksum verification for the release assets is recorded below
  once the release workflows complete.

`SHA256SUMS.txt` covers the Windows and Android assets. Each macOS DMG has its
own `.sha256` sidecar.
