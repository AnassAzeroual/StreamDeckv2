# StreamDeck v0.4.43

Maintenance rebuild of v0.4.42 — same features and protocol v10 — plus a
cache-busting fix for the built-in updater.

## Updater fix

- GitHub's public `/releases/latest` web redirect kept serving the previous
  tag (v0.4.42) from its edge cache for several minutes after v0.4.43 was
  published, even though the GitHub API already reported v0.4.43.
- The public latest-release lookup now appends a cache-busting `?cb=<timestamp>`
  query before requesting the redirect. The redirect parser ignores the query,
  and no packages or dependencies are added.
- This applies to the macOS client/server-app path (`/usr/bin/curl`) and the
  Windows PowerShell public-check path. Existing v0.4.42 apps still rely on
  GitHub's cache refresh for this release; v0.4.43 and newer carry the fix for
  all future releases.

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
ee6f13c299fd7f73e516847639f3ac3c86ca95d11f1d396dfc09427a8b94ffc1  streamDeckv2-client-macos-64-0.4.43.dmg
324c69e267c21d5661fb193b8e33abd20ee905f8241ab7259974771ad799545f  streamDeckv2-server-macos-64-0.4.43.dmg
1f032d75db090fcf10bf0aaa99f37e61addb35af390a8ca8100430ac86f3ae5d  streamDeckv2-client-windows-64-0.4.43.exe
2540401d7f37f2200ae9c15abd605c715aafe8ede7a185665243a941da7c0f98  streamDeckv2-server-windows-64-0.4.43.exe
5f356b40fafe6a56c9cb44589e4cbd7d51cd8ff949190951a5102e98774e3016  streamDeckv2-android-0.4.43.apk
```
