# StreamDeck v0.4.43

Maintenance rebuild of v0.4.42 — same features, protocol v10, and app behavior.

## Why this release exists

- **In-app updater check:** installed **v0.4.42** apps can now find and install
  **v0.4.43** through their existing update buttons. No new packages or
  dependencies were added.
- The built-in updater paths are unchanged:
  - macOS: native `curl`, `shasum`, `hdiutil`, and `ditto`, with the `.dmg.sha256`
    sidecar and signed universal DMG.
  - Windows: the existing PowerShell updater with `SHA256SUMS.txt` verification.
  - Android: the existing GitHub APK download with signature and version checks.
- The local macOS apps were left on **0.4.42** so the update buttons can be used
  to update to this release.

## Upgrade notes

- **Protocol stays v10**; v8/v9 clients still connect to the v10 server.
- From 0.4.42: restart the client if needed so its once-per-session check runs;
  the server app polls every 20 seconds and shows its update button when ready.
- v0.4.42 Apple Silicon/Intel apps update through the built-in macOS DMG helper;
  Windows and Android use their built-in installers.

## Verification

- Angular tests: **211 tests passed** across 34 files.
- Rust workspace tests: passed.
- Local all-platform build: macOS universal client + server, Android arm64 APK,
  Windows x64 client + server app.
- Release checksums and package verification are listed below.

## Release assets

- `streamDeckv2-client-macos-64-0.4.43.dmg` + `.sha256`
- `streamDeckv2-server-macos-64-0.4.43.dmg` + `.sha256`
- `streamDeckv2-client-windows-64-0.4.43.exe`
- `streamDeckv2-server-windows-64-0.4.43.exe`
- `streamDeckv2-android-0.4.43.apk`
- `SHA256SUMS.txt` (Windows assets)

### Package verification

- Both DMGs pass `hdiutil verify`; mounted apps pass `codesign --verify --deep --strict` and use the `StreamDeck Local Code Signing` certificate root `ea2d6eee622a4668af3691e773237e1ee7a613e5`.
- Both macOS apps and the server CLI are universal **x86_64 + arm64**, version **0.4.43**.
- Server DMG contains the default `server.example.toml` (no local user config/scripts), `README.txt`, the server app, and `StreamDeck Server CLI`.
- Android APK: `versionName 0.4.43`, `versionCode 4043`, arm64-v8a, zipalign verified; APK Signature Scheme v2 + v3 valid with the existing Android Debug certificate `c8b3c8609805e558bc998a0572da0bc5bc45e792a21b14e0135dc49bd159d7aa`.

### SHA-256

```text
8aecc9239d49d748ea4b7d7ed207b06c99a047f61f7724f11602fe0a4cc5a555  streamDeckv2-client-macos-64-0.4.43.dmg
defa844fdef3a864ec1ca4b02056e182ca83ddd0e8e3b88c4bd25748dfd834d9  streamDeckv2-server-macos-64-0.4.43.dmg
16ad51f692ffe95f936e86164c3b56c8ccd97437e8fcfdba9e60387883664b75  streamDeckv2-client-windows-64-0.4.43.exe
5cfabfa28741cb9f0d612c9e313b77c2701d9ac744d2d73154809f739e06ab44  streamDeckv2-server-windows-64-0.4.43.exe
5f356b40fafe6a56c9cb44589e4cbd7d51cd8ff949190951a5102e98774e3016  streamDeckv2-android-0.4.43.apk
```
