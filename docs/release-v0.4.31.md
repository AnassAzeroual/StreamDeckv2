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
- [CI run 51768819789](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51768819789)
  passed on the rerun (the first attempt could not acquire hosted macOS runners):
  Rust formatting/tests on Ubuntu, Windows and macOS, Angular tests and build,
  and the macOS signing-identity smoke check.
- [macOS run 51768826233](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51768826233)
  built both universal apps. The DMGs were mounted and checked: `arm64` +
  `x86_64`, bundle ID, version, code signature, certificate-root designated
  requirement, and server `--check`.
- [Windows run 51768829913](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51768829913)
  built the portable client, NSIS installer, server CLI and server GUI.
- Android release APK built locally: `versionName=0.4.31`, `versionCode=4031`,
  arm64-v8a, APK Signature Scheme v2/v3 verified; signer is the same
  certificate (`c8b3c860…`) used by v0.4.30.

Checksums in `SHA256SUMS.txt` (Windows + Android):

```text
3d406f6b847af6bbba99ee27dcafd1abc5bf0733a63a865dce5e0a8fee0e8aec  StreamDeck-0.4.31-android.apk
8b80abb96f1b79de5ec866b97276721ed35cd1bdab9afd525daf9fef618bc6a4  StreamDeck-0.4.31-windows-x64-client.exe
de7995e15be7ad77d7f372a55ff64fcc3680b487f5c70059444d281d26fade5f  StreamDeck-Client-Setup-0.4.31-windows-x64.exe
c150df5077079548c864ea08ada4a4386eb51906838dbc087a211ea60df07531  StreamDeck-Server-0.4.31-windows-x64.exe
c793dccffb9e6249b214b3852a45f7b37ffb1f573eb15c0a176a2c96ddf57397  StreamDeck-Server-App-0.4.31-windows-x64.exe
```

Each macOS DMG has its own `.sha256` sidecar:

```text
f0f9b7b92ea502f3cf647a4333999e06b7cf4c72c977b85d01e1fb32a5235971  StreamDeck-0.4.31-macos-universal.dmg
61ef36ddd8574ad0b072d0665ad9e04640a131d2ab52576c633a951381027c1c  StreamDeck-Server-App-0.4.31-macos-universal.dmg
```

`SHA256SUMS.txt` covers the Windows and Android assets. Each macOS DMG has its
own `.sha256` sidecar.
