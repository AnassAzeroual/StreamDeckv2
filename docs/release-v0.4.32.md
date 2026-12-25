# StreamDeck v0.4.32

Compatibility recovery: the client and server speak both protocol v6 and v7,
and app updates no longer depend on a successful server connection.

## Why this release exists

v0.4.31 introduced protocol v7 (repeating actions). A v0.4.30 client could not
connect to the updated server, so it never received the server version hint or
reached its update button. This release makes the transition window compatible.

## What's new

- **Rolling protocol compatibility:** v0.4.32 client and server support both
  v6 and v7. The server accepts either ALPN, requires Hello to match the
  negotiated ALPN, and remembers the version for the session.
- **v6-compatible wire view:** repeat metadata is omitted from v6
  `CustomAction` / `ProfilesState` data and a v6 client is never sent the
  v7-only `stopped` disposition. A v6 Execute of a repeat-enabled action runs
  once without the loop. A v6 save/import cannot erase repeat settings.
- **Legacy discovery:** because v0.4.30 compares mDNS `pv` exactly, a v0.4.32
  server advertises its normal `pv=7` service plus a separate `pv=6` alias (same
  server ID, certificate and port). v0.4.30 clients can discover and reconnect
  to the v0.4.32 server again.
- **Update check at app startup:** the client checks for updates before any
  server connection. The server picker shows an **Update available** banner
  with an **Install update** action.
- **Contextual protocol-update card:** a newer protocol server appears as an
  **Update required** card with the protocol mismatch explained and a
  **Download compatible version** action, instead of a dead-end incompatibility
  message.
- **Rolling support policy:** keep at most three live protocol versions:
  current, previous, previous-previous. v0.4.32 supports v6 and v7; a future v8
  must support v8, v7 and v6. The app-update path is independent of that window.

## Upgrade path

From the current v0.4.31 server, use the server app's normal update path (or
install the v0.4.32 server DMG). Once the v0.4.32 server is running:

- a v0.4.30 client discovers the legacy v6 advertisement. It may also still show
  the pv7 alias as a second “Incompatible service” entry, and its old
  auto-connect rule may therefore wait at the picker. **Tap the v6-compatible
  server card once.** It connects, sees the newer server app version, and
  offers its normal client update;
- a v0.4.31 client connects using v7 and sees the update normally.

No manual client reinstall should be needed for this step. Existing pairings
and the stable macOS signing identity are preserved.

The picker update card also has a **Check for updates** retry and an **Open
release page** link, so a failed GitHub check does not hide the update action.

## Verification

- Full Rust workspace suite passes: client-core 48, discovery 13, engine 50,
  protocol 52 (+ the starter-bundle test), server 80 unit tests, plus the
  loopback suites (including a forced-v6 QUIC/Hello/execute test and the
  dual-advertisement mDNS loopback test).
- Angular: 28 test files, 157 tests, plus production build.
- CI includes the macOS signing-identity smoke check.
- Final-commit workflows: [CI 51797619256](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51797619256)
  passed, [Windows 51797627364](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51797627364)
  passed, [macOS client 51797623654](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51797623654)
  passed, and the server-only [macOS follow-up 51800596737](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/51800596737)
  passed after the stale pre-fix draft server asset was removed.
- Android: `versionName=0.4.32`, `versionCode=4032`, arm64-v8a, APK Signature
  Scheme v2/v3 verified; signer is the same certificate
  (`c8b3c860…`) used since v0.4.30.
- Both DMGs were mounted and checked: `arm64` + `x86_64`, bundle IDs,
  version 0.4.32, `StreamDeck Local Code Signing`, and the certificate-root
  designated requirement. `hdiutil verify` reports both valid.

`SHA256SUMS.txt` (Windows + Android):

```text
20d1aae763520e86cdc971c5c57475c596d120cfad90884d9dbb0065add99816  StreamDeck-0.4.32-android.apk
259bb3b8cebf3675ca233975bdeca119b61428e74e93bf6c5ec0ccb08b56c603  StreamDeck-0.4.32-windows-x64-client.exe
d2c43edd47e8469a3515084ed6353d440182cd2b15b93fd08e8118c798a7a8d6  StreamDeck-Client-Setup-0.4.32-windows-x64.exe
72106260f25ac265fe64496ac703ec3652b448c804fa3f0f60169787386d56e6  StreamDeck-Server-0.4.32-windows-x64.exe
13de724525bd16c9db5985ec29529b39910d9a6c2a77bc0f9746bf504ed701eb  StreamDeck-Server-App-0.4.32-windows-x64.exe
```

macOS DMG sidecars:

```text
1a6bf737d775e1c92e54445be8881c05af34636679503edb2186b57bc5e33bbf  StreamDeck-0.4.32-macos-universal.dmg
846bc5a5b3ca4f8b7f1d06d71611b0de2e3009a9fd5ea2cc289218c6ac6ada38  StreamDeck-Server-App-0.4.32-macos-universal.dmg
```
