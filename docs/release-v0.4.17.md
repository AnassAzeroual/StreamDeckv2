# StreamDeck v0.4.17

Fix the Android **“Downloading StreamDeck 0.4.17…”** stuck toast when the
update was offered by a server version hint.

## Root cause

- Android's new `applyUpdateHint` JS bridge method returned a Java/Kotlin
  `Boolean`; the Angular bridge wrapper accepted only a strict `=== true`.
  When that result did not arrive as a strict boolean, `ClientUpdate.install()`
  returned early — **before** calling `downloadAndInstallUpdate()`.
- The deck's click handler had already displayed the optimistic
  “Downloading StreamDeck …” toast after calling `install()`, so the UI looked
  like a download had started even though no native download thread was started.
- The native updater also avoided overriding an update that was already
  available from its own GitHub check, but the JS hint handoff could still abort
  the install before the download call.

## Fix

- The Android `applyUpdateHint` `@JavascriptInterface` now returns an explicit
  `String` (`"ok"` / `"rejected"`) instead of relying on Boolean bridge
  conversion. The Angular `NativeBridge` accepts the new string and still
  accepts a legacy boolean.
- If the native update state is already `available` for the same version (from
  the regular GitHub check), the client now proceeds to
  `downloadAndInstallUpdate()` even if the hint-prep return value is not
  accepted. A hint call is no longer able to silently cancel an available
  native download.
- No download verification was weakened: the APK still uses an allowlisted
  GitHub release URL, checks the APK SHA-256 when the native GitHub check
  supplied a digest, validates package/version/signature, and opens the system
  installer.

## Verification

- Reproduced on the attached Android phone on v0.4.14: the deck showed
  “Downloading StreamDeck 0.4.16…” and stayed on 0.4.14; native logcat showed
  the update was available, but no download thread / installer activity began.
- A fixed **0.4.16** test APK was installed directly on the phone, then this
  patch release was used to verify the complete hint-driven update path
  (details recorded after the live check).

## Asset SHA-256

```text
8257380e66284ef24b43225d2c211b11e4b24b9d81f4b7068a12dd980cc68d66  StreamDeck-0.4.17-android.apk
2c18c28e333a8ca573642e7b8154c15fd43afec288187696ae5dde0c47b017e2  StreamDeck-0.4.17-windows-x64-client.exe
0632265929f8426da6ade8115b35dc6345ba50305eab9aaea7cd1636f9ef854d  StreamDeck-Client-Setup-0.4.17-windows-x64.exe
674250ff080419e4951c307ed0a5c756da0dcbf77c3260ceaa2278061db444c1  StreamDeck-Server-0.4.17-windows-x64.exe
102bc0394f7987db3ccf6b5cc08f1d7ff95527336bd9aafe73a5a5dea4353c58  StreamDeck-Server-App-0.4.17-windows-x64.exe
```

