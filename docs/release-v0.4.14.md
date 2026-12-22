# StreamDeck v0.4.14

Fix update discovery when GitHub's unauthenticated API is rate-limited:
the server checks without using the API quota, and clients use the server's
reported app version as an update hint.

## Root cause

- The Windows server app's 20-second poll and the Windows/Android client checks
  all called `api.github.com/repos/.../releases/latest` unauthenticated. When
  the IP's 60-request/hour quota was exhausted (the v0.4.13 server log showed
  `API rate limit exceeded` every 20 seconds), the server kept retrying 403s
  and clients could not see a release.
- The client update services checked only once per app session and stayed in
  `error`; they never retried, so the download/update button stayed hidden.
- The server already sends its own `ServerInfo.app_version` in `HelloAccepted`
  (and on server-info updates), but the client did not use it as an update
  signal.

## Fix

- **Server polling no longer uses the GitHub API.** Every 20 seconds the server
  follows the public `https://github.com/AnassAzeroual/StreamDeckv2/releases/latest`
  redirect and reads the tag from its `Location` header. Release asset names
  are deterministic, so the tag gives the installer URLs without an API call.
  This keeps the 20-second cadence and leaves the API quota for client checks.
- **Connected clients use the server's version as an update hint.** The
  authenticated server-info version is now carried through the client core
  (`serverVersion`) to the update service. If the server reports a version
  newer than the client, the deck shows the update button even when the local
  GitHub check failed or is rate-limited. The normal local GitHub check remains
  as a fallback and still wins if it reports an even newer release.
- **Installing from a hint needs no extra API call.**
  - Windows: `install_client_update(version?)` validates the hinted version and
    builds the allowlisted deterministic client asset URL; the existing
    SHA-256 checksum verification helper runs unchanged.
  - Android: a native `applyUpdateHint(version, releaseName, releaseUrl)` bridge
    seeds the available state with the deterministic APK URL; download still
    checks the GitHub release URL allowlist and validates the APK signature +
    version before opening the installer. A failed background API check can no
    longer overwrite a hint-offered update.
- The server version is untrusted display metadata: it is validated as a
  version, only used when strictly newer than the installed client, and the
  resulting download URL must still be on this repository's release download
  allowlist. No token, protocol version, or pairing behavior changed.

## Compatibility note

Clients older than v0.4.14 (including ones that show no version badge in the
deck header) do not contain the server-hint code. They can still update with
their existing GitHub check once the server is on v0.4.14 (and the API quota
has reset); if an old client is stuck showing the earlier rate-limit error,
restart it or install v0.4.14 manually once. From v0.4.14 onward, server
updates propagate their version to connected clients through the existing
server-info handshake.

## Verification

- `fetch_latest_version_public` was run twice against GitHub and returned
  `0.4.13` via the public redirect without making an API request.
- `streamdeck-update` tests: 13 passed; client-core 43 passed; server unit
  tests 73 passed. Angular tests: 28 files / 129 tests passed, including new
  numeric version comparison, server-hint availability, and hint-URL tests.
- Windows client/server/NSIS and Android APK builds completed; client
  FileVersion is 0.4.14 and Android versionCode is 4014.
- Actual tap-to-install from the new server hint was not exercised on a
  physical Android device in this session; it compiled and the hint logic is
  covered by the shared/installer tests above.

## Asset SHA-256

```text
91026e3cd5cfd522bc98951f5620aec1aedd200b45e22f05458eff42a2d0374a  StreamDeck-0.4.14-android.apk
ceaf11f1d54a65a87c37088274544447c80055cb68e8df1f47f99e1c58e5a22c  StreamDeck-0.4.14-windows-x64-client.exe
92ecff5b144bf95371a794773f100a4017340930d968e87360c9851c84aa6367  StreamDeck-Client-Setup-0.4.14-windows-x64.exe
2475e7240747b502507795ae44a706b1707fa55e06747cd4d63c1c7384524aeb  StreamDeck-Server-0.4.14-windows-x64.exe
3371a5f7d1e2904d61d34cb4fda387d2b00ab17e5b15e3089250d06143be6c85  StreamDeck-Server-App-0.4.14-windows-x64.exe
```

