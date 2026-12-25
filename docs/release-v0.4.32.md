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

Build and checksum verification for the release assets is recorded once the
release workflows complete.
