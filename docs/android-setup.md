# Android setup â€” StreamDeck v2 client

This guide covers building and running the Android client in `apps/client` on a Samsung S25 Ultra
(Android 15/16, arm64) with the current Tauri v2 stack. Research and version evidence live in
[research/tauri-android-client.md](./research/tauri-android-client.md); transport/discovery design lives in
[research/transport-and-discovery.md](./research/transport-and-discovery.md).

## Status (2026-12-17)

- `apps/client/src-tauri/gen/android` **is generated and present**; `AndroidManifest.xml` and `MainActivity.kt`
  contain the local-network + multicast-lock overlay. Source copies live in
  `apps/client/src-tauri/android-overlay/`.
- Android Rust targets (`aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android`,
  `x86_64-linux-android`) were installed by `tauri android init`.
- A **debug APK was built successfully** for `aarch64` (`arm64-v8a`):
  `gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk` (453.4 MB universal debug build;
  debug symbols inflate it). The native library is **16 KB page aligned** (`LOAD ... Align 0x4000`) and includes
  ring/quinn/mdns-sd/Tauri compiled for `aarch64-linux-android`.
- The APK was **installed and run on a Galaxy S25 Ultra (`SM-S938B`) running Android 17 / API 37** via
  USB debugging. Full on-device validation passed: API 37 `ACCESS_LOCAL_NETWORK` prompt/grant/denial,
  `MulticastLock` foreground lifecycle, mDNS discovery of two servers, PIN pairing + token reconnect, script
  and macro execution, toggle/feedback states, 15/32/40 grids, profile export/import, two-server switching,
  reconnect after server loss, background/resume, pairing controls, real-time profile sync with the
  Windows client, protocol v3 in-app action builder/inline scripts, v4 on-key countdown, and v5 folder pages with Back (Android executed a Windows-authored
  inline script action and displayed it live). Details, screenshots, and remaining untested items:
  [device-validation.md](./device-validation.md) and [Verification](#verification).
- The Windows desktop client exe was built, launched, screenshot-verified, and driven via CDP for the sync and
  action-builder passes; the phone app runs the same Angular 22 UI and client core.
- `targetSdk` remains **37** (Tauri 2.13.1 default): Android 17 local-network protection is implemented with
  `ACCESS_LOCAL_NETWORK` + a runtime request and a foreground `WifiManager.MulticastLock`.

## Machine prerequisites

The following were verified on this host:

| Component | Value / location |
|---|---|
| Android Studio | 2026.2.1, bundled JBR **25.0.3** at `C:\Program Files\Android\Android Studio\jbr` |
| Android SDK | `C:\Users\devtips\AppData\Local\Android\Sdk` |
| SDK platform | `platforms/android-37.0` (Android 17, API 37.0) |
| Build-tools | `36.0.0` (AGP 9.5 default) |
| NDK | `28.2.13676358` (r28c; â‰¥28, compatible with 16 KB pages; Tauri CLI default is 29.0.13846066 but it uses the latest installed NDK) |
| ADB | `Sdk\platform-tools\adb.exe` (37.0.1) â€” installed, **not on PATH** |
| JDK / env | `JAVA_HOME`, `ANDROID_HOME`, `NDK_HOME` were **unset**; Tauri falls back to Android Studio's JBR and the default SDK location, but set them explicitly |
| Node / npm | Node 25.9.0, npm 11.20.0 â€” **pnpm is not installed**; use npm |
| Rust | 1.98.1 (`rust-toolchain.toml`); Tauri MSRV 1.92, workspace MSRV 1.95; Android targets now installed |
| Test device | Samsung Galaxy S25 Ultra `SM-S938B` (`pa3q`), **Android 17 / API 37**, build `CP2A.260605.016.S938BXXSEDZL1`, 1440Ã—3120 @ 600 dpi, 4 KB page size, Wi-Fi `192.168.1.52` |
| PC / network | Windows, Ethernet `192.168.1.28/24`, Private firewall profile, firewall rules for `streamdeck-server.exe` and mDNS inbound |
| Device | none attached at audit time (`adb devices` empty) |

Set these in each new shell (or persist with `[Environment]::SetEnvironmentVariable(..., "User")`):

```powershell
$env:JAVA_HOME    = "C:\Program Files\Android\Android Studio\jbr"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:NDK_HOME     = "$env:ANDROID_HOME\ndk\28.2.13676358"   # or 29.0.13846066 if you install it
$env:Path        += ";$env:ANDROID_HOME\platform-tools;$env:ANDROID_HOME\cmdline-tools\latest\bin"
adb devices                                                  # confirm the phone is listed
```

Notes:

- JDK 17+ is required by AGP 9.5; the JBR 25.0.3 is in Gradle 9.9.2's supported range. AGP 9.5 has a known
  warning under JDK 25 (`generateReleaseRFile`); if release resource generation misbehaves, install JDK 21 and
  point `JAVA_HOME` at it.
- On Windows, allow Node through Windows Firewall the first time `tauri android dev` runs (the physical device
  loads the Angular dev server from the machine's LAN address; Tauri sets `TAURI_DEV_HOST`/host binding for the
  Android dev flow).
- The local platform directory is `android-37.0`; Tauri CLI's auto-install string is `platforms;android-37`.
  AGP 9.5/compileSdk 37 resolves the installed platform; if a first build complains, install the matching SDK
  package or adjust `compileSdk` (not needed for the current tree).

## What is in `apps/client`

```
apps/client/
â”œâ”€ package.json, package-lock.json, angular.json, tsconfig*.json
â”œâ”€ src/                      # Angular 22 UI + generated app/core/api/bindings.ts
â”œâ”€ tools/                    # self-contained Lucide icon source/generator
â””â”€ src-tauri/
   â”œâ”€ Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json
   â”œâ”€ icons/                 # generated from ../../assets/icon.png by `tauri icon`
   â”œâ”€ src/                   # lib.rs, commands.rs, dto.rs, ipc.rs, state.rs
   â”œâ”€ android-overlay/       # source-of-truth AndroidManifest.xml + MainActivity.kt
   â””â”€ gen/android/           # generated Android Studio project (commit; runtime edits live here)
```

Key configuration:

- `tauri.conf.json`: identifier `com.streamdeck.client`, product name `StreamDeck`, CSP limited to local assets
  + Tauri IPC (`connect-src ipc: http://ipc.localhost`), `bundle.android.minSdkVersion = 24`.
- `capabilities/default.json`: `core:default`, `dialog:default`, `fs:default`, `fs:allow-read-text-file`,
  `fs:allow-write-text-file`. Application commands are allowed by default; only plugin/core permissions appear.
- `gen/android/app/build.gradle.kts`: `compileSdk = 37`, `targetSdk = 37`, `minSdk = 24`, AGP 9.5.2,
  Gradle 9.9.2, Kotlin 2.2.10. `targetSdk` is not a `tauri.conf.json` field.
- Android icons come from **`assets/icon.png`** (root-owned): `npx tauri icon ../../assets/icon.png` from
  `apps/client`, run after `android init` so the mipmaps in `gen/android` are updated too.

Do **not** commit: `node_modules/`, `dist/`, `target/`, `src-tauri/gen/schemas/`, keystores (`*.keystore`,
`keystore.properties`), `gen/android/local.properties`, `gen/android/app/tauri.properties`,
`gen/android/app/src/main/jniLibs/*.so`. `gen/android` already has a `.gitignore` for its build outputs; the root
`.gitignore` covers the rest. See [What to commit](#what-to-commit).

## Android permissions and the two runtime prerequisites

`AndroidManifest.xml` (generated copy + overlay) declares:

| Permission | Type | Why |
|---|---|---|
| `INTERNET` | normal | UDP/QUIC + mDNS sockets (template default) |
| `ACCESS_NETWORK_STATE` | normal | connectivity checks / future network-change handling |
| `ACCESS_WIFI_STATE` | normal | `WifiManager` access for the multicast lock |
| `CHANGE_WIFI_MULTICAST_STATE` | normal | **required** to create/acquire `WifiManager.MulticastLock` |
| `ACCESS_LOCAL_NETWORK` | **runtime** (API 37+, `NEARBY_DEVICES` group) | Android 17 local-network protection: mDNS and QUIC/UDP to LAN addresses are blocked without it |

Intentionally **not** declared:

- `NEARBY_WIFI_DEVICES` â€” only needed for Wi-Fi scan/connect/Wi-Fi Aware/`startLocalOnlyHotspot` APIs, not for
  `MulticastLock` or raw mDNS. Android 17's `ACCESS_LOCAL_NETWORK` is a separate runtime permission (though in the
  same `NEARBY_DEVICES` group, so the system prompt says "Nearby devices").
- `ACCESS_FINE_LOCATION` â€” not needed for multicast or raw mDNS; only Wi-Fi scanning APIs.

### 1) Android 17 local-network permission

Tauri 2.13.1 targets SDK 37, so Android 17 enforces local-network protection: mDNS **and** QUIC/UDP to the PC are
blocked by default until `ACCESS_LOCAL_NETWORK` is granted. Android 15/16 devices do not enforce it and never
show a prompt (the permission is unknown there and the request is guarded by `Build.VERSION.SDK_INT >= 37`).

`MainActivity.kt`:

- On `onCreate` (API 37+ only, if not granted) launches `ActivityResultContracts.RequestPermission()` for
  `android.permission.ACCESS_LOCAL_NETWORK`.
- On grant: logs `ACCESS_LOCAL_NETWORK granted`.
- On denial: logs and shows a `Toast` explaining that **Nearby devices** must be allowed in
  Settings â†’ Apps â†’ StreamDeck â†’ Permissions; the UI additionally repeats the hint in the server picker and
  reconnect/error screens. The app does not loop the prompt.
- `tauri android dev` (debug builds) already declares the permission in Tauri's debug manifest and the CLI grants
  it via `adb`; release builds rely on the app manifest + the runtime request above.

Manual grant for a debug/test install (should be unnecessary with `android dev`):

```powershell
adb shell pm grant com.streamdeck.client android.permission.ACCESS_LOCAL_NETWORK
adb shell dumpsys package com.streamdeck.client | Select-String ACCESS_LOCAL_NETWORK
```

If denied permanently, the user must enable **Nearby devices** in system settings (or clear app data), then
reconnect. A manual IP/QR fallback cannot bypass the block on targetSdk 37 + Android 17 â€” the OS blocks raw
sockets, not just discovery.

### 2) Wi-Fi multicast lock (mDNS reception)

Android's Wi-Fi stack filters multicast/broadcast frames not addressed to this device, so `mdns-sd` starts,
sends queries and never receives answers unless a lock is held.

`MainActivity.kt`:

- `onResume`: `applicationContext.getSystemService(WIFI_SERVICE)` â†’ `createMulticastLock("streamdeck-mdns")` â†’
  `setReferenceCounted(false)` â†’ `acquire()`. Exceptions are caught and logged; discovery degrades, the app keeps
  running.
- `onPause`: `release()` if held, then `null`.
- Holding it only while foreground limits the documented battery cost. Android releases all multicast locks
  automatically when the process exits/crashes. Reconnect-on-resume is the v1 background strategy; no foreground
  service is implemented.

Verify while the deck is foregrounded:

```powershell
adb logcat -s streamdeck-mdns
adb shell dumpsys wifi | Select-String "streamdeck-mdns"
```

### 3) Keep the screen awake while using the deck

`MainActivity.kt`:

- `onResume`: `window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)`.
- `onPause`: `window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)`.

No permission is required and no global stay-awake setting is changed. The flag
is honoured only while the activity window is in the foreground, so the display
stays on for as long as the deck is in use; leaving or exiting the app restores
the normal screen timeout. A manual power-button press still turns the screen off.
The flag is independent of the multicast lock; both are managed in
`onResume`/`onPause`.

Verify:

```powershell
# The MainActivity window attributes should include bit 0x80 (FLAG_KEEP_SCREEN_ON),
# e.g. fl=81810180 while the app is foreground.
adb shell dumpsys window windows | Select-String "MainActivity" -Context 0,8
adb shell dumpsys power | Select-String "mWakefulness=|mStayOn="
adb shell settings get system screen_off_timeout
```

Physical validation (S25 Ultra, 2026-12-19): with `screen_off_timeout=15000`
and `svc power stayon false`, the app foregrounded stayed `mWakefulness=Awake`
after 22 s untouched; pressing Home returned the launcher and after 18 s the
device was `Dozing` at the normal timeout. `screen_off_timeout` was restored to
300000 and `svc power stayon` to false. Full evidence:
[device-validation.md Â§ Android keep-screen-on](./device-validation.md#android-keep-screen-on-2026-12-19).

## Orientation and landscape

Portrait is the primary layout. The header is minimal on every platform:
connection status + PC name + latency and the four deck controls (plus the brand
mark on desktop). The active-profile selector and key-count chip were removed;
profiles are switched from the **Profiles** dialog (grid icon), and folder pages
still show their folder name below the PC row.

When the phone is rotated 90Â° to landscape:

- the **header stays exactly as it is** (same PC name + controls, no brand, no
  selector);
- only the **deck content reflows**: a CÃ—R profile is laid out as R columns Ã—
  C rows (a 5Ã—8 profile becomes 8 across Ã— 5 down), filling the wide screen;
- key icons and labels stay upright; folder Back/Home keys keep their reserved
  slots in the reflowed grid.

This is CSS-only for touch phones, in `styles.css`:
`@media (orientation: landscape) and (max-height: 560px) and (pointer: coarse)`
swaps `grid-template-columns`/`grid-template-rows` to `var(--rows)`/`var(--cols)`
and keeps the mobile header rules. Desktop windows are unaffected.

Validation (S25 Ultra, Android 17, 2026-12-19): with `user_rotation=1` and
`accelerometer_rotation=0`, a 5Ã—8 profile rendered as 8 columns Ã— 5 rows, the
header stayed PC name + controls, and the screenshot matched the desktop
emulation at 832Ã—384; rotation settings were restored to the user's original
`accelerometer_rotation=0`, `user_rotation=0`. Screenshot 67; see
[device-validation.md Â§ Header and Android landscape](./device-validation.md#header-and-android-landscape-2026-12-19).

## Build and run

From `apps/client` (use the env block above first):

```powershell
npm install                    # already done; node_modules is git-ignored
npm run build                  # ng build -> dist/streamdeck-angular/browser (Tauri frontendDist)
npm run test:ci                # Vitest unit/component tests
npm run android:init           # one-time; already run â€” regenerates only missing files
npx tauri icon ../../assets/icon.png   # only if icons/ changed or after re-running init
npm run android:dev            # USB-debugged S25 Ultra; Angular dev server (:4200) + hot reload
```

`android:dev` details:

- Enable Developer options â†’ USB debugging on the phone and accept the RSA prompt. If multiple devices are
  attached, pass a device name: `npx tauri android dev --device "<name>"`; `--open` launches Android Studio
  instead of installing directly.
- On a physical device Tauri serves the Angular dev server from the machine's LAN address; allow Node through
  Windows Firewall and keep PC + phone on the same Wi-Fi.
- Tauri grants `ACCESS_LOCAL_NETWORK` for debug installs via `adb`; the debug manifest already declares it.
- No server is required to see the server picker; the deck/pairing flow needs the PC server running.

Build an installable debug APK without a device:

```powershell
npm run android:apk:debug      # tauri android build --debug --apk --target aarch64
```

Release builds need an Android keystore (never commit it; root `.gitignore` covers `*.keystore`,
`keystore.properties`). Follow Tauri's signing guide: <https://v2.tauri.app/distribute/sign/android/>. Then:

```powershell
npm run android:apk            # release APK, arm64 only
npm run android:aab            # Play App Bundle, arm64 only
```

Without `--target aarch64` Tauri builds all four ABIs (aarch64, armv7, i686, x86_64); the S25 Ultra is
`aarch64`/`arm64-v8a`. Outputs land under `src-tauri/gen/android/app/build/outputs/` (AAB documented at
`.../bundle/universalRelease/app-universal-release.aab`).

Debug vs release differences:

- `usesCleartextTraffic`: debug `true`, release `false`. QUIC/mDNS are raw UDP sockets and are **not** affected by
  Android's cleartext policy; no network security config is needed. Keep LAN traffic in the Rust core instead of
  WebView `http://` calls; if you ever add an HTTP LAN API, use HTTPS or a scoped `network_security_config.xml`.
- Configuration changes (rotation, size, locale) are handled by `configChanges`; the activity is `singleTask`.
- 16 KB page size: build with NDK 28+ (current NDK r28c; Tauri CLI default r29). After a build, verify with
  `adb shell getconf PAGE_SIZE` and `llvm-readelf -l <lib>.so` (`LOAD ... Align 0x4000`) on a 16 KB device.

## What to commit

The repository root has no `.git` metadata in this workspace snapshot, so "commit" here means **keep and
version**:

- `apps/client/` sources: `package.json`, `package-lock.json`, `angular.json`, `tsconfig*.json`,
  `src/**` (including generated `src/app/core/api/bindings.ts`), `tools/**`,
  `src-tauri/{Cargo.toml,build.rs,tauri.conf.json}`, `src-tauri/capabilities/`, `src-tauri/icons/`,
  `src-tauri/src/**`, `src-tauri/examples/export_bindings.rs`.
- `apps/client/src-tauri/gen/android/**` (whole generated project minus its ignored build outputs) â€”
  it carries the manifest/MainActivity overlay and Gradle targetSdk 37.
- `apps/client/src-tauri/android-overlay/**` â€” source-of-truth copies for regenerating `gen/android`.
- `crates/streamdeck-client-core/**` (including the embedded `starter_profiles.json`, a copy of
  `config/profiles/starter.json` â€” empty 15/32/40 layout presets, no demo keys).
- Do not commit build outputs, keystores, `*.pem`/`*.key`, `node_modules`, `dist`, `target`,
  `src-tauri/gen/schemas`.

Regenerating `gen/android`:

- `tauri android init` in Tauri 2.13 only writes missing files (the overlay survives a re-run), but deleting
  `gen/android` or changing `identifier` creates new files. Copy `android-overlay/AndroidManifest.xml` and
  `android-overlay/MainActivity.kt` back over the generated files, then re-run `tauri icon`.
- If the identifier changes, the Android `applicationId`/Kotlin package path changes too; do not change it after
  pairing users (pairings are keyed by server, not client, but the app data dir and installed app identity
  change).

## How local discovery/connection works on Android

- `streamdeck-client-core` starts an mDNS browser (`wifi_only = true` on Android) restricted to `wlan*`/`eth*`
  non-p2p IPv4 interfaces. Servers are merged by `ServerId`; the picker shows online/offline, pinned/unpaired,
  fingerprint-changed/conflict, and incompatible services.
- First pairing: mDNS TXT gives server name, ID, protocol version and certificate fingerprint. The phone connects
  with QUIC/TLS pinned to that fingerprint, sends `Hello`, gets `AuthRequired`, the user enters the 6-digit PIN
  shown on the PC, and the PC operator approves the request. The bearer token is stored only in app-private
  `servers.json`; it never crosses IPC to the WebView. The UI receives pairing state and a sanitized error.
- Execute: tapping a key sends `Execute` with a fresh `RequestId`; optimistic running state is cleared by
  `ExecutionFinished` or a reconnect snapshot. The final `ActionStateChanged` normally arrives before
  `ExecutionFinished`; the projection tolerates either order.
- Reconnect: on connection loss the core retries with 250 ms â†’ 5 s exponential backoff + jitter, re-resolving via
  mDNS, and refreshes the snapshot on success. A fingerprint change blocks auto-connect; the user must remove the
  pairing and pair again. Android 17 permission denial blocks both mDNS and QUIC until granted.
- Network security: QUIC/TLS 1.3 with a pinned self-signed server certificate and application-layer token; no
  cleartext HTTP and no Android network-security-config entry are involved.

## Troubleshooting

| Symptom | Check |
|---|---|
| No PCs listed | Same Wi-Fi, AP/client isolation off, VPN off, server running, Windows firewall allows UDP 41920 + 5353, Windows network profile is Private. On Android 17+: allow **Nearby devices**. |
| PC listed but connect fails | Check the PC's server log / firewall; the first attempt may use a stale IP â€” `verify()` triggers a fresh mDNS query; wait for reconnect or tap the PC again. |
| "Server identity changed" | The PC's certificate no longer matches the stored pin (reinstall/identity rotation or another machine). Remove the pairing in the picker (**Switch PC â†’ Remove pairing**) and pair again only if you trust it. |
| Pairing PIN rejected | PIN rotates (default 120 s), the operator must approve within the timeout (default 60 s), and attempts are rate-limited. Request a fresh PIN on the PC and retry. A fixed PIN locks for `pairing_pin_ttl_secs` after too many wrong attempts; wait and reconnect. |
| Need to re-pair / change PIN | Tap **Switch PC â†’ Remove pairing**, then tap the PC again and enter the current PIN. On the PC, set `pairing_pin`/`--pairing-pin` for a fixed PIN or `pairing = "disabled"`/`--pairing disabled` for open access; use `--unpair` to revoke tokens server-side. |
| Pairing waits forever | Check the PC console for the approval prompt; the phone waits up to 65 s for a reply, then reports failure. Cancel and retry. A pairing-disabled server skips the prompt. |
| `adb devices` empty | Install/point at platform-tools (on PATH); enable USB debugging; accept the RSA prompt; try another cable/port. |
| `npx tauri android dev` can't reach the Angular dev server | Allow Node through Windows Firewall; PC and phone on the same subnet; try `--force-ip-prompt` / `--host`. |
| Gradle/JDK failure | Ensure `JAVA_HOME` points at Android Studio's JBR (or JDK 21). AGP 9.5 + JDK 25 has a known warning; fall back to JDK 21 if release resources fail. |
| Gradle cannot resolve `services.gradle.org`/`plugins-artifacts.gradle.org` from the JVM, but curl/PowerShell can | Set `JAVA_TOOL_OPTIONS=-Djava.net.preferIPv4Stack=true` and `GRADLE_OPTS=-Djava.net.preferIPv4Stack=true` and retry; on restricted networks pre-fetch `gradle-9.9.2-bin.zip` into `~/.gradle/wrapper/dists/gradle-9.9.2-bin/<hash>/`. |
| `ring` / NDK build failure | Confirm `NDK_HOME` is the r28c (or r29) directory, not the `ndk` parent; Tauri passes `TARGET_CC`/`TARGET_AR` to the NDK toolchain. A stale `gen/android/local.properties` or spaces in paths can also break Gradle. |
| No mDNS answers | Confirm `CHANGE_WIFI_MULTICAST_STATE` in the merged manifest, the lock is held (`dumpsys wifi`), and the browser is restricted to Wi-Fi station interfaces. |
| Profile import says use manual paste | Android file pickers may return `content://` URIs; the app tries the fs plugin, then a direct path, then the paste box in the import dialog. |

## Verification

Commands run in this workspace (Windows; setup baseline 2026-12-17, refreshed for the Angular 22 cutover on 2026-12-19; Node 26.10.0, Rust 1.98.1):

| Command | Result |
|---|---|
| `cargo test -p streamdeck-client-core` | **37 passed, 0 failed** (profile store/import/atomicity, pairing storage, discovery cache/trust/grace, state projection, supervisor basics) |
| `cargo check -p streamdeck-client` | **Finished** (no errors) |
| `cargo run -p streamdeck-client --example export_bindings` | exported `apps/client/src/app/core/api/bindings.ts` (typed commands + 7 events) |
| `npm install` | Angular 22 + Tauri 2.13 dependencies; Lucide icon data vendored in `tools/icon-source.json` (no React/lucide runtime) |
| `npm run test:ci` | **75 passed / 17 files** (Vitest) |
| `npm run build` | **Angular 22 production build green**; `dist/streamdeck-angular/browser/` emitted (~306 kB initial) |
| `npx tauri android init --ci` | **Project generated successfully**; `gen/android` created; four Android Rust targets installed; NDK r28c selected |
| `npx tauri icon ../../assets/icon.png` | Tauri icons + Android mipmaps regenerated from `assets/icon.png` |
| `cargo check -p streamdeck-client` after `android init` | compiled with the real `dist` |
| `npm run android:apk:debug` (`tauri android build --debug --apk --target aarch64`) | **Succeeded** after setting `JAVA_TOOL_OPTIONS=-Djava.net.preferIPv4Stack=true` (see note below): Rust `aarch64-linux-android` build (ring, quinn, mdns-sd, Tauri), Kotlin/Gradle, packaging. Output: `gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk` (453.4 MB universal debug, arm64-v8a; build outputs are git-ignored). |
| 16 KB page alignment | `llvm-readelf -l` on the extracted `libstreamdeck_client_lib.so` â†’ all `LOAD` segments `Align 0x4000` (16 KB). NDK r28c. Device reports 4 KB pages. |
| On-device install/launch | `adb install -r app-universal-debug.apk` â†’ Success; launched on Android 17; no crash/ANR in logcat. |
| Android 17 `ACCESS_LOCAL_NETWORK` | System prompt shown at first launch; grant enables mDNS/QUIC; revoke + Back-dismissed prompt â†’ denied state + native Toast + UI guidance; re-grant restores discovery. |
| MulticastLock | `dumpsys wifi` shows `Multicaster{streamdeck-mdns uid=10030}` in foreground; absent while backgrounded; reacquired on resume. |
| Keep screen on | `dumpsys window windows` shows `fl=81810180` (0x80 `FLAG_KEEP_SCREEN_ON`) while foreground; with a 15 s timeout the screen stayed `Awake` after 22 s untouched; after Home + 18 s it was `Dozing`; timeout restored to 300000. See [keep-screen-on](./device-validation.md#android-keep-screen-on-2026-12-19). |
| Phone landscape | Forced `user_rotation=1`: header stayed PC name + controls (no brand/selector), profile 5Ã—8 reflowed to 8 columns Ã— 5 rows, labels upright; restored `user_rotation=0`, `accelerometer_rotation=0`. Screenshot 67. |
| End-to-end on device | Two servers discovered over Wi-Fi; pairing/token reconnect; Python/PowerShell scripts; toggle/feedback; preflight + script failure; volume macros; 15/32/40 grids; profile export/import; two-server switch; reconnect after server kill; background/resume. See [device-validation.md](./device-validation.md). |
| Pairing controls | Fixed PIN from config (246810) and CLI (`--pairing-pin 482913`); **Remove pairing** â†’ confirm â†’ re-pair; server `--list-paired`/`--unpair <uuid>` â†’ restart â†’ client token rejected â†’ PIN screen; `--pairing disabled` â†’ card shows **No PIN required**, connects with no PIN, switch/reconnect works. See [follow-up](./device-validation.md#follow-up-pairing-controls-2026-12-17). |
| Real-time profile sync | Windows-added key migrated to Android (5Ã—8, 16 keys); Android-added key appeared live on Windows; Windows-added â€œFrom Windowsâ€ key appeared live on Android; active profile switched both ways; server restart preserved the set; Chrome/CDP-driven Windows UI and PrintWindow screenshots. See [profile-sync follow-up](./device-validation.md#follow-up-profile-sync-2026-12-17). |
| Action builder + inline scripts (v3) | Windows editor created an inline Python script action, saved it, ran it from Windows and Android, and Android displayed the new key/custom action live; exported one-file bundle included custom action + source; import into Streaming Rig ran immediately; multi-action (script + wait + script) built and run; custom-action deletion and restart persistence validated. See [action-builder follow-up](./device-validation.md#follow-up-action-builder-and-inline-scripts-2026-12-17). |
| On-key countdown (v4) | 5-second Wait before on the Mute key showed 5, 4, 3, 2, 1 in place of the icon on Windows and Android, then sent Mute. See [countdown follow-up](./device-validation.md#follow-up-on-key-countdown-2026-12-17). |
| Folder pages (v5) | Folder key opened the full folder grid with Back fixed in cell 1 and a `1 / 40 keys` count; Back returned to the root deck; Edit folder reserved slot 1 for Back and edited keys inside; Android rendered the same full grid and Back. See [folder grid follow-up](./device-validation.md#follow-up-folder-grid-back-key-and-key-count-2026-12-18). |

Build-environment note: the first APK attempt failed before Gradle started (`services.gradle.org` unresolvable from
the JVM), and the second failed resolving `plugins-artifacts.gradle.org`; both hosts resolved normally from
PowerShell/curl. Setting `JAVA_TOOL_OPTIONS=-Djava.net.preferIPv4Stack=true` (and `GRADLE_OPTS` similarly) fixed
Gradle's DNS in this environment; the Gradle 9.9.2 distribution was also pre-fetched into
`~/.gradle/wrapper/dists` because the wrapper downloader hit the same JVM DNS issue. On a normal network these
steps should not be necessary. Gradle 9.9.2 also emits AGP 9.5/Kotlin/Java-8 deprecation warnings from
Tauri/plugins; they are non-fatal.

Not run / not verified in this session:

- Two physically separate PCs; DHCP/IP change and Wi-Fi drop/roam while connected.
- A 16 KB-page device (the S25 Ultra reports 4 KB pages; alignment is statically verified).
- The Windows desktop client exe was **built and launched** (window/responsiveness verified) but not screenshot-reviewed; the phone UI was fully exercised.
- On-device profile editor/custom-layout save, profile replace mode, cancel-pairing flow, multi-action/text
  macros (avoided to not inject input into the desktop), and `Control 40` interactions beyond layout rendering.
- Long soak/Doze/process-death behavior, background execution beyond pause/resume, and battery profiling.
- Release signing/keystore, Play AAB upload, and app-store metadata.
- Android 15/16 behavior; the test phone is already on Android 17.
- QR/PAKE pairing, manual IP fallback, and token-at-rest encryption (Phase 5 hardening).
- Deliberately locking out the fixed PIN on the physical device (covered by unit tests instead).

## Known limitations

- **Shared deck is per PC server (protocol v2/v3/v4/v5/v6):** the Android app's `profiles.json` is a local cache; while
  connected, profile changes and app-authored custom actions go through the server and appear on Windows/other
  clients live. Offline edits are refused (connect first), decks do not sync across two different PC servers, and
  concurrent edits are last-writer-wins per operation. Config `[actions]`/`[[scripts]]` still require a server
  restart; app-authored actions and keys compile/sync live. Offline migration uses `streamdeck-server --import-profiles`.
- **Custom actions are executable content:** the editor can create inline scripts and typed actions; any paired
  client can author them and imported bundles can install them. Only pair trusted devices and import bundles you
  trust. Scripts run on the PC (not Android) with server-side timeouts/output caps/tree-kill. Not yet supported:
  folders/pages, press/hold/release triggers, per-key parameters, custom image icons, plugin/marketplace actions.
  Permission/role separation for authoring is future hardening.
- **Folders (v5):** folder pages are shared profiles opened from their folder key (hidden from the root profile picker); the full grid is always shown with a client-rendered Back key fixed in the first cell and configured keys after it. At depth 2+ a fixed Home key joins in cell 2 and jumps to the root deck. Folder open/back is client-local, so clients can browse different folders. Inside a folder, tap an empty key to open the New key action grid and add a key (stored with slot 1 Back / slot 2 Home reserved); long-press a folder key to edit it. Profiles â†’ Edit still exposes the full profile editor for layout/drag (touch works; fixed navigation cells are not drag targets); the profile editor reserves the same fixed cells. Deleting a folder action removes its page unless shared by another folder action. The deck header shows a configured-key count chip on root and folder pages. The connected PC can be renamed live from Switch PC â†’ Rename PC (protocol v6).
- **On-key countdowns (v4):** waits display whole seconds (`ceil(remaining_ms / 1000)`) in place of the key icon on every connected client; a reconnect mid-wait restores the remaining seconds from the snapshot.
- **Hotkey recording needs a hardware keyboard on Android:** the Record hotkey modal listens for hardware key events
  (`keydown`/`keyup`); on-screen keyboards do not emit them. OS-reserved combinations (Alt+Tab, Alt+F4, Win+L, â€¦)
  cannot be captured on any platform; use an existing template/import for those. The same recorder works with a
  physical/Bluetooth keyboard on the phone and in the Windows client.
- The native permission denial is surfaced via a **Toast + logs + UI hints**; the WebView cannot read the native
  permission state, so the app cannot show a permanent "permission denied" banner or deep-link to Settings
  automatically. A local Tauri mobile plugin can add a native check/request bridge later.
- No foreground service: when the app is backgrounded/Doze, discovery and execution pause; reconnect happens on
  resume. Background control would need a `connectedDevice` foreground service and notification.
- No QR pairing and no manual `IP:port` add yet; discovery is mDNS-only. A denied Android 17 local-network
  permission cannot be bypassed by manual IP anyway.
- Tokens and pins (fingerprints) live in app-private JSON (`servers.json`) with `0600` on Unix; Android Keystore/
  EncryptedSharedPreferences hardening is not implemented.
- `gen/android` was generated while `ANDROID_HOME`/`NDK_HOME` were set only for that process; re-running Android
  commands later requires the env block above.
- `targetSdk = 37` is in `gen/android/app/build.gradle.kts`; if the app must ship without the Nearby-devices
  prompt, change it to 36 **and** remove `ACCESS_LOCAL_NETWORK` from the manifest/activity together (see the
  research doc's target-SDK section).
- Execute requests carry a fresh `RequestId` (the server's idempotency key, deduped per `ClientId`), but the client
  does not automatically re-send an `Execute` after a timeout/reconnect; the reconnect snapshot re-syncs state and
  any late `ExecutionFinished` is still honored. Add explicit retry/queueing if the server's dedupe cache should be
  exercised on device.
- The live clientâ†”server flow was validated on the S25 Ultra, but there is still no automated mock-transport
  integration test for the supervisor's full pairing/session loop; its pure/disconnected paths are unit-tested.
- Observed on device (none blocking; see [device-validation.md](./device-validation.md#issues--minor-observations)):
  force-stopping the app makes the server log a cosmetic `ProtocolError` close; abrupt server loss is detected
  after the QUIC idle window (~20 s); the client name defaults to â€œAndroid Phoneâ€; profile summaries count
  placeholders as â€œbound keysâ€; SAF may report `0 octets` metadata for a freshly saved export while the file is
  complete and importable.
- `starter_profiles.json` is a copy of the root `config/profiles/starter.json` (embedded so first launch works
  offline); it now contains empty 15/32/40 layout presets with no demo keys. If the root starter bundle changes,
  update the copy to keep first-launch decks in sync.





