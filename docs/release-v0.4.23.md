# StreamDeck v0.4.23

Android update-hint fix: keep the Java bridge receiver when calling
`applyUpdateHint`.

## Root cause

`NativeBridge.applyServerUpdateHint()` extracted the injected Java method into
a local variable and called it detached:

```ts
const apply = this.bridge()?.applyUpdateHint;
const result = apply(version, releaseName, releaseUrl);
```

Android WebView Java-bridge methods are receiver-sensitive. Calling a detached
method throws:

```text
Error invoking applyUpdateHint: Java bridge method can't be invoked on a non-injected object
```

The surrounding `try/catch` turned that into `false`, so the native
`applyUpdateHint` code never ran and no `server hint` log appeared.

That only broke the **server-hint-only** path:

- App started while v0.4.20 was latest → native check `up_to_date`.
- Server later advanced to v0.4.22 → deck shows an update via server version
  hint.
- Tap → `applyServerUpdateHint()` returns false; raw native status is still
  `up_to_date`, so `install()` returns before `downloadAndInstallUpdate()`.
- The deck still showed its optimistic “Downloading StreamDeck 0.4.22…” toast.
- Restarting the app made the native GitHub check mark v0.4.22 `available`;
  the fallback then downloaded and installed it successfully. That is why
  earlier tests passed after a restart and the bug looked version-dependent.

The v0.4.17 string-return/finalization changes were downstream of this call and
could not help because the Java method was never reached. The fallback added
there only covered the already-`available` native state.

## Fix

```ts
const bridge = this.bridge();
if (typeof bridge?.applyUpdateHint !== 'function') return false;
const result = bridge.applyUpdateHint(version, releaseName, releaseUrl);
```

The call is now made as a method of the injected bridge object. Added a
regression test with a receiver-sensitive fake bridge that throws when its
method is detached.

## Verification

- Confirmed on the attached Android phone:
  - `v0.4.20`, server on v0.4.22, stale native state → tap produced only the
    toast and no `streamdeck-update` native log; version stayed 0.4.20.
  - After force-stop/restart → native log showed `current=0.4.20 latest=0.4.22
    -> available`, then tapping logged `update action requested`, download
    `HTTP 200 length=13125402`, and opened the installer.
  - In a temporary WebView-debug build, direct bridge calls worked while
    detached `getUpdateStatus`/`applyUpdateHint` calls threw the exact
    “non-injected object” error and produced no native hint log.
- Angular tests: 28 files / 136 tests passed, including the new receiver
  regression test.

## Local sync

All local apps were synced to v0.4.23 after publishing:

- Server app and CLI were updated through the server app's **↓ Update 0.4.23**
  button; installed hashes match the release assets.
- Windows client was updated from v0.4.22 through its deck **Download and
  install StreamDeck 0.4.23** button; the installed hash matches the release
  asset.
- Android v0.4.23 (versionCode 4023) was installed directly with ADB because
  the phone had gone to sleep / was otherwise in use when synced. Its startup
  check reported `current=0.4.23 latest=0.4.23 -> up_to_date`.

A final live hint-only tap on the fixed prod APK was attempted against a
temporary unreleased v0.4.24 server, but the phone switched to another app
before the tap could be delivered, so that live check was not counted. The
receiver regression is covered by the receiver-sensitive unit test, and the
exact detached-call failure was reproduced on the phone's WebView before the
fix.

## Asset SHA-256

```text
782ef24ccbf7fe312dec08ac0d8205f669be01eea16697b60fe9d2a54e2dea34  StreamDeck-0.4.23-android.apk
b1092eed007352366e0c68a6bbdb145f86979eac6456358fde84f4de6fb009ff  StreamDeck-0.4.23-windows-x64-client.exe
fc9eb0802f7d0273acebb01976569c426c1956001ede6faed1af13938cad89e8  StreamDeck-Client-Setup-0.4.23-windows-x64.exe
930be1c889fe5d3b1462bbc56bffcdcedc7593d4d563daeb78089b90e7033a9d  StreamDeck-Server-0.4.23-windows-x64.exe
2399ac8980aac4d29be24cf484b8fbca9d088d814822a07a9d8cdc63bf2e831b  StreamDeck-Server-App-0.4.23-windows-x64.exe
```
