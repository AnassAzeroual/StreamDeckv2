# Tauri v2 Android client stack — research (task-2)

> **Lead note — decisions applied (2026-12-17).** Option A was chosen: keep Tauri
> 2.13.1's targetSdk **37** and implement `ACCESS_LOCAL_NETWORK` (manifest +
> runtime request on API 37+) plus the Kotlin `MulticastLock`; targetSdk 36 is only
> a fallback. The client uses a **thin DTO layer** with tauri-specta 2.0.0-rc.30
> (rather than adding specta derives to protocol newtypes), npm (not pnpm), and
> TypeScript ~6.0.3 conservatively. Android setup is in
> [android-setup.md](../android-setup.md); the frozen protocol is
> [protocol.md](../protocol.md). This research remains the verified API evidence
> behind those choices.

Verified 2026-12-17 against crates.io/npm, the `tauri-v2.13.1` tag, and current Android docs. Scope: `apps/client` (Tauri v2 + TypeScript; Samsung S25 Ultra on Android 15/16). **[unverified]** marks items not reproduced on a device. Discovery/QUIC protocol design lives in [transport-and-discovery.md](./transport-and-discovery.md); this doc covers the Tauri shell, Android integration, and typed IPC.

## 1. Decisions and risks

- **Tauri stack**: `tauri 2.13.1`, `tauri-build 2.8.1`, CLI/`@tauri-apps/cli 2.13.1`, `@tauri-apps/api 2.13.0`. Workspace declares `tauri-build = "2.5.1"` but `Cargo.lock` already resolves **2.8.1**; bump the declaration. Template is **edition 2024**, Tauri MSRV **1.92**; `specta 2.0.0-rc.29` raises the project MSRV to **1.95** (workspace already 1.95; local `rustc 1.98.1`; stable 1.101.0).
- **Android template**: `compileSdk = 37`, **`targetSdk = 37`**, AGP `9.5.2`, Gradle `9.9.2`, Kotlin `2.2.10`; `minSdkVersion` default 24. `targetSdk` is not in `tauri.conf.json` — it lives in `gen/android/app/build.gradle.kts`. Tauri CLI defaults: SDK 37, NDK `29.0.13846066`, but it uses the latest installed NDK; AGP 9.5 defaults to NDK `28.2.13676358`, build-tools `36.0.0`, JDK 17. Local SDK/NDK/JDK are adequate (§3).
- **`gen/android`**: generated once by `tauri android init`; **commit it** (only `gen/schemas/` is ignored). Re-running `init` preserves existing custom files (CLI source writes only missing files; only `BuildTask.kt` is overwritten); deleting it or changing the identifier loses edits.
- **Typing**: **tauri-specta `2.0.0-rc.30` + specta `2.0.0-rc.29` + specta-typescript `0.0.16`**. `tauri-specta 1.0.2` is Tauri v1-only (`tauri ^1.2.4`) and unusable here. RC.30 requires `tauri >=2.13` (enables Tauri's `specta` feature), is the RC aligned with Tauri 2.13's command metadata, and has **no `.build()`** — use `invoke_handler()`, `mount_events()`, `export()`.
- **Shared types**: **thin IPC DTO layer in the Tauri shell** (`src-tauri/src/ipc.rs`) deriving `specta::Type`, mapped from `streamdeck-protocol`/`streamdeck-client-core`; no specta annotations in the protocol crate (lead decision). Keep `wire` frames and secrets out of IPC (see §5).
- **Multicast lock**: **Kotlin in `gen/android`** (manifest + `MainActivity`), no new plugin crate. Do not use Rust JNI: workspace sets `unsafe_code = "forbid"`, and Tauri/tao owns `ndk_context` with crash-prone init ordering. Promote to a local mobile plugin only if the permission/lock must be driven from the UI.
- **Android 17 local network (decision)**: keep Tauri's `targetSdk = 37`, declare + runtime-request `ACCESS_LOCAL_NETWORK`, and hold the `MulticastLock` from Kotlin; `tauri android dev` auto-declares/auto-grants in debug, release uses the manifest + prompt. The transport research's target-36 assumption is superseded (§6).
- **Rust networking**: `mdns-sd 0.23.0` + `quinn 0.11.12` are viable on Android with a Kotlin `MulticastLock`. `Cargo.lock` resolves `quinn-udp 0.5.16`, `rustls 0.23.49`, `ring 0.17.14` with **no** `aws-lc-rs` and **no** `rustls-platform-verifier`. Known Android gaps are in quinn UDP/GSO (§7).
- **Frontend/env**: React 19 + Vite 8 + TS 7.0.2 (§2/§8); gaps: **pnpm missing**, no Android Rust targets, `JAVA_HOME`/`ANDROID_HOME`/`NDK_HOME` unset, `adb` not on `PATH`; no device attached during audit.

## 2. Verified versions

| Component | Version | Notes |
|---|---|---|
| `tauri` / `tauri-build` / `tauri-plugin` | **2.13.1** / **2.8.1** / 2.8.1 | tauri 2026-12-12; MSRV 1.92 |
| `tauri-cli` / `@tauri-apps/cli` / `@tauri-apps/api` | **2.13.1** / **2.13.1** / **2.13.0** | keep 2.x minors aligned |
| `tauri-specta` | **2.0.0-rc.30** (2026-12-09) | `tauri >=2.13,<3.0.0-beta`; `specta =2.0.0-rc.29`; features `derive, typescript` |
| `specta` / `specta-typescript` | **2.0.0-rc.29** / **0.0.16** | MSRV 1.95; exporter is 0.0.x |
| `tauri-specta` stable | 1.0.2 | **Tauri v1 only** (`tauri ^1.2.4`, `specta ^1.0.3`) |
| Official plugins | log 2.10.2, os 2.4.0, haptics 2.4.2, notification 2.8.1, http 2.10.0, store 2.5.1, dialog 2.9.0, fs 2.8.0, process 2.4.0, shell 2.6.0, opener 2.7.3 | npm versions match; require `tauri ^2.12`/`^2.13`; MSRV 1.90–1.95. Workspace uses dialog 2.9.0 + fs 2.8.0 |
| Frontend tooling | React 19.3.1, Vite 8.4.4, `@vitejs/plugin-react` 6.3.1, TS 7.0.2, pnpm 12.29.0 | Vite 8 needs Node `^20.19 || >=22.12`; local Node 25.9.0 works (not LTS) |
| Android chain | compile/target SDK **37**; build-tools 36.0.0; AGP 9.5.2; Gradle 9.9.2; Kotlin 2.2.10; JDK 17+ | AGP 9.5 max API 37, Gradle min/default 9.6.0, NDK default 28.2.13676358 |
## 3. Prerequisites and this machine

Tauri docs require: Android Studio; `JAVA_HOME` → Android Studio JBR; SDK Platform, Platform-Tools, Build-Tools, NDK (side-by-side), Command-line Tools; `ANDROID_HOME` + `NDK_HOME`; and the four Android rustup targets (`aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`). `tauri android init` installs missing Rust targets itself (unless `--skip-targets-install`) and can install `platform-tools`, `platforms;android-37`, `ndk;29.0.13846066` when the SDK is absent.

| Check | Required/default | Local status (2026-12-17) |
|---|---|---|
| Android Studio / JBR | current; `JAVA_HOME` → JBR | **2026.2.1**, JBR **25.0.3**; `JAVA_HOME` unset (Tauri auto-detects JBR) |
| JDK / AGP | AGP 9.5: JDK min/default 17; Gradle 9.9.2 runs on ≤Java 26 | JBR 25 works; AGP issue #553121473 warns under JDK 25 — fall back to JDK 21 if release resources misbehave |
| SDK / build-tools / NDK | API 37; build-tools 36.0.0; NDK ≥28 (Tauri CLI default 29.0.13846066, AGP default 28.2.13676358) | platform `android-37.0` (Android 17, API 37.0); build-tools **36.0.0**; NDK **28.2.13676358** (r28c); CLI picks latest installed → 28.2; no need for 29 |
| Platform-tools | adb | `adb 37.0.1` installed at `%LOCALAPPDATA%\Android\Sdk\platform-tools`, **not on PATH** |
| Rust | Tauri 1.92; specta 1.95 | `rustc 1.98.1`; only Windows/Linux targets — **Android targets missing** |
| Node / pnpm | Node `^20.19 || >=22.12`; pnpm | Node 25.9.0 / npm 11.20.0; **pnpm missing** (no corepack) |
| Device | USB debugging | `adb devices` showed **no device** at audit time |

```powershell
$env:JAVA_HOME    = "C:\Program Files\Android\Android Studio\jbr"
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:NDK_HOME     = "$env:ANDROID_HOME\ndk\28.2.13676358"   # or 29.0.13846066 if installed
$env:Path += ";$env:ANDROID_HOME\platform-tools;$env:ANDROID_HOME\cmdline-tools\latest\bin"
rustup target add aarch64-linux-android      # S25 Ultra (arm64-v8a); init installs all 4
npm install -g pnpm@12.29.0                  # or enable corepack
```

Persist the env vars with `[Environment]::SetEnvironmentVariable(..., "User")` as in the Tauri docs. **16 KB pages**: NDK 28+ is the requirement (local r28c qualifies, so does the CLI default 29); verify on the S25 Ultra (`adb shell getconf PAGE_SIZE`; `llvm-readelf -l libstreamdeck_client_lib.so` → `LOAD ... Align 0x4000`) **[unverified]**. A 4 KB-aligned `.so` fails to load on 16 KB phones (outl docs). **Platform naming [unverified]**: local platform is `android-37.0`; Tauri CLI's auto-install string is `platforms;android-37`. AGP 9.5 should resolve it; if the first build complains, install the matching SDK package or adjust `compileSdk`.

## 4. `apps/client` layout, config, capabilities, Android project

```
apps/client/
├─ package.json, vite.config.ts, tsconfig.json, index.html
├─ src/                       # React + TS; src/bindings.ts generated by tauri-specta
└─ src-tauri/
   ├─ Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json, icons/, src/
   └─ gen/android/             # COMMIT (generated once; Kotlin + manifest live here)
```

`workspace` already includes `apps/client/src-tauri`; keep the shell thin around `streamdeck-client-core`. Physical-device Vite config needs the template's `TAURI_DEV_HOST` handling (port 1420/1421, `strictPort`, ignore `src-tauri`).

`src-tauri/tauri.conf.json` (Android-relevant):

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "StreamDeck", "version": "0.1.0", "identifier": "com.streamdeck.client",
  "build": { "beforeDevCommand": "pnpm dev", "devUrl": "http://localhost:1420",
             "beforeBuildCommand": "pnpm build", "frontendDist": "../dist" },
  "app": { "windows": [{ "title": "StreamDeck", "width": 900, "height": 600 }], "security": { "csp": null } },
  "bundle": {
    "active": true, "targets": "all",
    "icon": ["icons/32x32.png", "icons/128x128.png", "icons/128x128@2x.png", "icons/icon.icns", "icons/icon.ico"],
    "android": { "minSdkVersion": 24 }
  }
}
```

- `bundle.android` accepts only `minSdkVersion` (default 24), `versionCode`, `autoIncrementVersionCode`, `debugApplicationIdSuffix`. `compileSdk`/`targetSdk` are only editable in generated Gradle (preserved by init); see §6 for target 36 vs 37.
- Template-controlled Android behavior: release `usesCleartextTraffic=false`, debug `true`; `MainActivity` extends `TauriActivity` → `WryActivity` → `AppCompatActivity`; `androidx.webkit:1.14.0` etc.
- Choose the final `identifier` **before** `android init` (it sets `applicationId`, `namespace`, Kotlin package path); changing it later requires regenerating or moving Kotlin. Avoid hyphens. Run `pnpm tauri icon <png>` after init for Android mipmaps.
- **Capabilities** (`src-tauri/capabilities/default.json`; auto-discovered, no `tauri.conf.json` entry). App commands are allowed by default; plugin/core commands need entries. `core:default` includes event listen/emit. `fs:default` only grants app-specific dirs (read/create) — user-picked profiles need extra fs scope or Rust-side I/O. Add `"platforms": ["android"]` for Android-only capabilities.

```json
{ "identifier": "default", "description": "Default capability for the main window",
  "windows": ["main"], "permissions": ["core:default", "dialog:default", "fs:default"] }
```

- **`gen/android` commit policy**: `tauri android init` generates the project; `android dev`/`build` do not create it. Commit `gen/android` including `AndroidManifest.xml` and Kotlin. Generated `.gitignore` files already exclude `.gradle`, `build`, `local.properties`, `jniLibs/*.so`, `tauri.properties`, `tauri.build.gradle.kts`, `tauri.settings.gradle`, `assets/tauri.conf.json`; root ignores `gen/schemas/`, keystores, keys, certs. Re-running `init` in 2.13.1 only writes missing files (and rewrites `BuildTask.kt`); `ensure_init` warns if the identifier no longer matches the Java folder.
- `android:init`/`dev`/`build` commands are in §8.

## 5. Strong typing: tauri-specta 2 RC vs 1.0.2 vs manual

| Option | Tauri 2.13.1? | Verdict |
|---|---|---|
| **tauri-specta 2.0.0-rc.30** | Yes (`tauri >=2.13`; enables Tauri `specta` feature; `specta =2.0.0-rc.29`) | **Recommended**: typed commands **and** events in one `bindings.ts`, from shared Rust types. RC, 8 days old at verification; MSRV 1.95. |
| tauri-specta 1.0.2 (stable) | **No** — Tauri v1 only | Rejected |
| Manual TS types/wrappers | Yes | Rejected as primary (drift); fallback only |
| `ts-rs 12.0.1` + hand-written wrappers | Yes | Stable fallback for types; commands/events manual |

**API facts (rc.30)**: `Builder::<tauri::Wry>::new().commands(collect_commands![...]).events(collect_events![...]).error_handling(ErrorHandlingMode::Result)`; `.typ::<T>()` for standalone types; `.export(Typescript::default(), path)`; `.invoke_handler()`; `.mount_events(app)`. **No `.build()`** (v1 API). `collect_commands!` reads Tauri 2.13 command metadata (tauri-apps/tauri#15326); commands only need `#[tauri::command]` (args/returns/docs/rename are collected). Generated `bindings.ts` exports `commands` (camelCase keys → snake_case wire names), `events`, `tauriEvents`, and types; with `Result` error mode fallible commands resolve `{status:"ok",data} | {status:"error",error}` instead of throwing. Events use `#[derive(tauri_specta::Event)]`, `MyEvent { .. }.emit(&app)`, and `events.myEvent.listen(({payload}) => ...)`. `specta-typescript` must be a direct dep for `Typescript::default()`. Earlier RCs (rc.29 pins specta rc.28) were not verified against Tauri 2.13.1.

**Shared Rust types → IPC** (decision: DTO layer, no specta in `streamdeck-protocol`):
- Define UI-facing DTOs and events in `apps/client/src-tauri/src/ipc.rs` with `#[derive(specta::Type)]`, mapped from `streamdeck-protocol`/`streamdeck-client-core` via `From`/`TryFrom`; the shared crates stay free of specta and RC codegen.
- Rationale: the protocol crate has `try_from`/`into` newtypes (`ActionId`, `KeyLabel`, `ColorHex`, …), custom `Serialize` (`CertificateFingerprint`), and `GridLayoutWire`; specta does not infer those (specta issue #402), so direct derivation needs overrides. DTOs also let IPC omit secrets and transport internals.
- Keep transport frames (`RequestFrame`, `ReplyFrame`, `FrameError`) and secrets (device tokens, pairing PINs) out of IPC; expose state, profiles, action catalog, server summaries. `.typ::<T>()` exports DTOs not referenced by a signature; use newtypes/IDs as strings.
- Optional later: add a `specta` feature to `streamdeck-protocol` if DTO duplication becomes painful; do not block this milestone on it.
- Export bindings in debug and in a Rust test; **commit `src/bindings.ts`** so `tsc` runs without Rust, and fail CI on drift.

```rust
// apps/client/src-tauri/src/ipc.rs (shape; ClientState wraps streamdeck-client-core)
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::{collect_commands, collect_events, Builder, ErrorHandlingMode, Event};
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct HostsChanged { pub hosts: Vec<HostSummary> }
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HostSummary { pub id: String, pub name: String, pub online: bool } // id = ServerId hex
#[derive(Debug, thiserror::Error, Serialize, Type)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum ClientError { #[error("no server selected")] NoServer }
#[tauri::command]
async fn list_hosts(state: tauri::State<'_, ClientState>) -> Result<Vec<HostSummary>, ClientError> {
    Ok(state.hosts().await) // delegates to streamdeck-client-core
}
pub fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Result)
        .commands(collect_commands![list_hosts])
        .events(collect_events![HostsChanged])
}
// lib.rs run(): in debug/test also builder.export(Typescript::default(), "../src/bindings.ts")
let builder = ipc::builder();
tauri::Builder::default()
    .invoke_handler(builder.invoke_handler())
    .setup(move |app| { builder.mount_events(app)?; Ok(()) /* start mdns/QUIC; emit HostsChanged */ })
    .run(tauri::generate_context!())
```

```ts
import { commands, events } from "./bindings";
const res = await commands.listHosts();        // {status:"ok",data} | {status:"error",error}
if (res.status === "ok") renderHosts(res.data);
events.hostsChanged.listen(({ payload }) => renderHosts(payload.hosts));
```

Events emitted before JS subscribes are lost: fetch initial state via command, use events for deltas. High-rate streams can use typed `tauri::ipc::Channel<T>` arguments. **Risk**: rc.30 is new; pin exact versions, keep IPC in one module, commit bindings, keep the ts-rs/wrapper fallback. Specta codegen is pure Rust and should not add Android native deps **[unverified on device]**.

## 6. Android LAN permissions, MulticastLock, and Android 16/17

```xml
<!-- gen/android/app/src/main/AndroidManifest.xml -->
<uses-permission android:name="android.permission.INTERNET" />
<uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
<uses-permission android:name="android.permission.ACCESS_WIFI_STATE" />
<uses-permission android:name="android.permission.CHANGE_WIFI_MULTICAST_STATE" />
<!-- Only when targetSdk >= 37 (Tauri 2.13 default); ignored below API 37. -->
<uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />
```

| Permission | Type | Needed for |
|---|---|---|
| `INTERNET`, `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE` | normal | sockets, connectivity checks, `WifiManager` |
| `CHANGE_WIFI_MULTICAST_STATE` | normal | **required** to create/acquire `WifiManager.MulticastLock` |
| `ACCESS_LOCAL_NETWORK` | **runtime** (API 37+, `NEARBY_DEVICES` group) | any LAN socket: mDNS **and** QUIC/UDP; only for targetSdk ≥37 |
| `NEARBY_WIFI_DEVICES` / `ACCESS_FINE_LOCATION` | runtime | Wi-Fi scan/connect/Wi-Fi Aware/`startLocalOnlyHotspot` only — **not** needed for MulticastLock or raw mDNS |

**Android 16/17 local network (verified)**: Android 17 (API 37) enforces local-network protection for targetSdk 37+: local network is **blocked by default**; outgoing/incoming TCP, UDP unicast/multicast/broadcast to local addresses, mDNS, and `.local` resolution require `ACCESS_LOCAL_NETWORK` (runtime, `NEARBY_DEVICES` group). WebView traffic inherits the app's grant; raw Rust sockets are covered. Denial blocks mDNS **and** QUIC — a manual IP/QR fallback does not bypass it (system pickers such as `NsdManager` with `FLAG_SHOW_PICKER` avoid the broad permission). Android 16's `RESTRICT_LOCAL_NETWORK`/`NEARBY_WIFI_DEVICES` opt-in is deprecated. Android 15/16 devices have no enforcement. For targetSdk ≤36, local access is implicit via `INTERNET`, and Android docs explicitly say **not** to declare/request `ACCESS_LOCAL_NETWORK`.

**Decision (lead): keep Tauri's targetSdk 37 and implement the permission.** No prompt on Android 15/16 (permission unknown there; request guarded by `SDK_INT >= 37`); on Android 17 the user grants "Nearby devices". Tauri dev auto-grants; release uses the manifest + runtime request below. Rejected alternative: pin `targetSdk = 36` in `gen/android/app/build.gradle.kts` and omit `ACCESS_LOCAL_NETWORK` (the transport research's original assumption; Play-compliant since API 36 is the current minimum, but requires rework when API 37 is required).

**MulticastLock options:**

| Option | Assessment |
|---|---|
| **App-local Kotlin in `gen/android` (recommended)** | Manifest + `MainActivity`; ~40 lines; no new crate/JNI/permission wiring. Kotlin at `gen/android/app/src/main/java/<identifier path>/`; commit `gen/android`. Lock follows foreground resume/pause. |
| Local Tauri mobile plugin (Kotlin) | Official extension point (`@TauriPlugin`, `@Command`, `Permission`, `PluginHandle::run_mobile_plugin`); Kotlin under the plugin crate's `android/` module, permissions in its manifest. Best if the UI must trigger/check the Android 17 prompt or toggle the lock; more scaffolding + capability entries. |
| Rust JNI (`jni` + `ndk-context`) | Works in real apps (agaric/outl; `ndk_context::android_context()` seeded by tao's `onCreate`) but needs `unsafe` — **forbidden by the workspace lint** — plus thread-attach/`Global` refs and known init-order crashes; jni 0.21 (Tauri's) vs 0.22.5 churn. Not recommended. |
| Community plugins | `tauri-plugin-mdns 0.5.2` (mdns-sd 0.23, browse-only, handles Android 17 permission, plugin commands/events, not tauri-specta-typed, young); `tauri-plugin-dns-sd 0.1.0` (very young). Reference/fallback, not primary. |

**Concrete minimal integration** — manifest above + `gen/android/app/src/main/java/com/streamdeck/client/MainActivity.kt`:

```kotlin
package com.streamdeck.client
// imports: android.Manifest, android.content.Context, android.content.pm.PackageManager, android.net.wifi.WifiManager,
//   android.os.Build, android.os.Bundle, android.util.Log, androidx.activity.enableEdgeToEdge,
//   androidx.activity.result.contract.ActivityResultContracts, androidx.core.content.ContextCompat
class MainActivity : TauriActivity() {
    private var multicastLock: WifiManager.MulticastLock? = null
    private val localNetworkPermission =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            Log.i(TAG, "ACCESS_LOCAL_NETWORK granted=$granted")   // surface denial in UI later
        }
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 37 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.ACCESS_LOCAL_NETWORK)
                != PackageManager.PERMISSION_GRANTED) {
            localNetworkPermission.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
        }
    }
    override fun onResume() {
        super.onResume()
        val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager ?: return
        try {
            multicastLock = wifi.createMulticastLock(TAG).apply {
                setReferenceCounted(false)
                acquire()
            }
        } catch (e: SecurityException) {
            Log.w(TAG, "multicast lock refused; mDNS will not resolve", e)
        }
    }
    override fun onPause() {
        multicastLock?.takeIf { it.isHeld }?.release()
        multicastLock = null
        super.onPause()
    }
    companion object { private const val TAG = "streamdeck-mdns" }
}
```

- `WryActivity` extends `AppCompatActivity`, so `registerForActivityResult` is available; template `MainActivity` already overrides `onCreate`. Android docs: the Wi-Fi stack filters non-device multicast; acquiring a `MulticastLock` makes it receive multicast-addressed packets (battery cost; auto-released on process exit/crash). Non-refcounted + resume/pause follows outl/agaric.
- The lock only enables **receiving** multicast; QUIC unicast needs no lock, only `ACCESS_LOCAL_NETWORK` on Android 17 target 37.
- Launch-time request is minimal, not ideal UX: denial can't be seen from Rust without a bridge. For "Nearby devices" guidance/retry in the UI, move this to a local plugin with check/request commands. The system prompt can pause the activity (lock released/reacquired on resume); verify grant/denial on an Android 17 device — debug `pm grant` does not cover release **[unverified]**.
- **Battery/background**: hold the lock only in foreground; background/cached apps may be filtered/throttled and WebView timers stop. Keep v1 foreground-only and reconnect on resume. True background control needs a `connectedDevice` foreground service (`FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_CONNECTED_DEVICE`, notification) — extra scope, device-test it. `FLAG_KEEP_SCREEN_ON` in `onCreate` is the simple virtual-deck choice (battery cost).
- **Cleartext/network security config**: cleartext policy and network security config govern HTTP stacks/WebView, **not** raw UDP/QUIC/mDNS. No network security config is needed for QUIC/mDNS. Tauri release sets `usesCleartextTraffic=false`; if the WebView ever fetches `http://` from the PC in release, add a `network_security_config.xml` exception or use HTTPS. Keep LAN traffic behind typed Rust commands.

## 7. mdns-sd and quinn on Android

- **Target/link**: `aarch64-linux-android` (S25 Ultra, `arm64-v8a`). Tauri/cargo-mobile2 sets the NDK clang linker, `CARGO_TARGET_*_RUSTFLAGS` (`-landroid -llog -lOpenSLES`), and `ANDROID_NATIVE_API_LEVEL`, `TARGET_CC`, `TARGET_CXX`, `TARGET_AR`. `ring 0.17.14` builds C/asm via `cc`/NDK clang (no CMake); the historical Windows cross-compile `ar` failure (ring #1891) should be mitigated by `TARGET_AR` — first Windows→Android build is the real test **[unverified]**. Do not enable `aws-lc-rs` (needs CMake/toolchain; rustls 0.23 default features pull it; workspace correctly disables defaults).
- **mdns-sd 0.23.0** (pure Rust: `if-addrs`, `mio`, `socket2`, `socket-pktinfo`; no JNI) works on Android in real Tauri apps (outl, agaric, `tauri-plugin-mdns`) **provided** the Wi-Fi `MulticastLock` is held; otherwise the daemon starts/queries and resolves nothing. Restrict interfaces to Wi-Fi station/Ethernet (`disable_interface(All)` then `enable_interface(Predicate(...wlan/eth, IPv4...))`; snippet in transport research). Android 13's known-answer bug was fixed in 0.22.0, but upstream has no Android CI — pin 0.23.0 and keep the manual-IP fallback.
- **quinn 0.11.12** runs on Tokio/UDP on Android; workspace uses `default-features = false, features = ["runtime-tokio", "rustls-ring", "log"]` → quinn-udp 0.5.16, ring only. Android caveats:
  - `platform-verifier` (a quinn default) pulls `rustls-platform-verifier`, which on Android needs the app context/JVM and a vendored AAR not on Maven (rustls-platform-verifier#115; outl docs). Workspace avoids it; keep using a pinned-certificate verifier.
  - Open upstream Android UDP/GSO issues: #2399 and #2724 (dropped/failed GSO batches), #2246 (>~100 KB send/receive fails on some devices), #1778 (no mobile CI); Mozilla also hit Android GSO EIO. Keep control messages small (protocol already frames JSON), test large payloads/icons on the S25 Ultra, keep quinn-udp at 0.5.16 **[unverified on device]**.
  - `tauri::async_runtime` is Tokio: create the endpoint/mdns bridge in `setup`/spawned tasks, never in a static initializer. Reconnect/rebind after network changes; mDNS is link-local.

## 8. Exact manifests and setup

**Workspace (`Cargo.toml`)**: already pins `tauri-specta =2.0.0-rc.30` (`derive,typescript`), `specta =2.0.0-rc.29`, `specta-typescript =0.0.16`, `tauri 2.13.1`, `tauri-build 2.8.1`, dialog/fs (confirmed by lead). `crates/streamdeck-protocol` is **unchanged** — IPC DTOs live in the shell.

**`apps/client/src-tauri/Cargo.toml`** — existing entries plus:

```toml
[dependencies]
streamdeck-protocol.workspace = true          # no specta feature; DTOs in ipc.rs
tauri-specta.workspace = true                 # 2.0.0-rc.30
specta.workspace = true                       # 2.0.0-rc.29
specta-typescript.workspace = true            # 0.0.16
tauri.workspace = true                        # 2.13.1
tauri-plugin-dialog.workspace = true
tauri-plugin-fs.workspace = true
# keep existing: streamdeck-client-core, streamdeck-discovery, serde, serde_json,
# thiserror, tokio, tracing, tracing-subscriber, directories, uuid
```

No direct `mdns-sd`/`quinn`/`rustls` in the shell while `streamdeck-client-core` owns discovery/transport; workspace pins stay as verified (`mdns-sd 0.23.0`; `quinn 0.11.12` + `runtime-tokio,rustls-ring,log`; `rustls 0.23.49` + `ring,std`). `tauri-plugin-log 2.10.2` is the compatible add for logcat/JS logging (needs `log:default` + `@tauri-apps/plugin-log` if used from JS); haptics 2.4.2 (`@tauri-apps/plugin-haptics`, `haptics:default`) is optional.

**`apps/client/package.json`**:

```json
{
  "name": "streamdeck-client", "private": true, "version": "0.1.0", "type": "module",
  "packageManager": "pnpm@12.29.0", "engines": { "node": ">=22.12" },
  "scripts": { "dev": "vite", "build": "tsc && vite build", "preview": "vite preview", "tauri": "tauri",
    "android:apk:debug": "tauri android build --debug --apk --target aarch64",
    "android:apk": "tauri android build --apk --target aarch64", "android:aab": "tauri android build --aab --target aarch64" },
  "dependencies": {
    "@tauri-apps/api": "2.13.0", "@tauri-apps/plugin-dialog": "2.9.0", "@tauri-apps/plugin-fs": "2.8.0",
    "react": "19.3.1", "react-dom": "19.3.1"
  },
  "devDependencies": {
    "@tauri-apps/cli": "2.13.1", "@types/react": "19.3.4", "@types/react-dom": "19.3.0",
    "@vitejs/plugin-react": "6.3.1", "typescript": "7.0.2", "vite": "8.4.4"
  }
}
```

(TypeScript 7.0.2 is npm `latest` and used by the tauri-specta example; create-tauri-app still pins `~6.0.3` — conservative if tooling objects. Prefer Node 24/26 LTS over local 25.9.0.)

**Setup** (from repo root; env vars per §3):

```powershell
npm install -g pnpm@12.29.0
cd apps/client
pnpm install
pnpm tauri android init                 # installs Android targets; generates gen/android
# edit gen/android manifest + MainActivity (§6); commit them
pnpm tauri icon ..\..\assets\icon.png   # after init, if custom icons
pnpm tauri android dev                  # USB debugging; --device "<name>" / --open / --host as needed
pnpm tauri android build --debug --apk --target aarch64
```

`--target` names: `aarch64`, `armv7`, `i686`, `x86_64` (default all four; S25 Ultra = `aarch64`). `android dev` uses the machine's LAN IP for the dev server on physical devices (allow Node through Windows firewall), which is why debug builds declare `ACCESS_LOCAL_NETWORK`; `--host`/`--force-ip-prompt` override. Release APK/AAB needs Android signing (Tauri signing docs; keystores are git-ignored). Outputs land under `gen/android/app/build/outputs/` (AAB documented at `.../bundle/universalRelease/app-universal-release.aab`).

## 9. Sources

- Tauri releases 2.13.1/2.13.0 (MSRV 1.92, Android 17 dev permission fix): [tauri-v2.13.1](https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.13.1) · [tauri-v2.13.0](https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.13.0) · [Prerequisites](https://v2.tauri.app/start/prerequisites/) · [Google Play guide](https://v2.tauri.app/distribute/google-play/) · [Project structure](https://v2.tauri.app/start/project-structure/) · [Capabilities](https://v2.tauri.app/security/capabilities/) · [Mobile plugin dev](https://v2.tauri.app/develop/plugins/develop-mobile/) · [Signing](https://v2.tauri.app/distribute/sign/android/)
- Android template at `tauri-v2.13.1`: [app/build.gradle.kts](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/templates/mobile/android/app/build.gradle.kts) · [AndroidManifest.xml](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/templates/mobile/android/app/src/main/AndroidManifest.xml) · [MainActivity.kt](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/templates/mobile/android/app/src/main/MainActivity.kt) · [gradle-wrapper.properties](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/templates/mobile/android/gradle/wrapper/gradle-wrapper.properties) · [src-tauri/.gitignore](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/templates/app/src-tauri/.gitignore)
- Tauri CLI source at `tauri-v2.13.1`: [android/mod.rs](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/src/mobile/android/mod.rs) (NDK/SDK constants, `grant_local_network_permission`) · [debug AndroidManifest.xml](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri/mobile/android/src/debug/AndroidManifest.xml) · [project.rs](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/src/mobile/android/project.rs) · [dev.rs](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/src/mobile/android/dev.rs) · [build.rs](https://github.com/tauri-apps/tauri/blob/tauri-v2.13.1/crates/tauri-cli/src/mobile/android/build.rs) · [cargo-mobile2 target.rs](https://github.com/tauri-apps/cargo-mobile2/blob/dev/src/android/target.rs) · [config schema](https://schema.tauri.app/config/2)
- tauri-specta: [README](https://github.com/specta-rs/tauri-specta/blob/main/README.md) · [Builder docs](https://docs.rs/tauri-specta/2.0.0-rc.30/tauri_specta/struct.Builder.html) · [example lib.rs](https://github.com/specta-rs/tauri-specta/blob/main/examples/app/src-tauri/src/lib.rs) · [example bindings.ts](https://github.com/specta-rs/tauri-specta/blob/main/examples/app/src/bindings.ts) · [deps](https://crates.io/crates/tauri-specta/2.0.0-rc.30/dependencies) · specta [Type derive](https://docs.rs/specta/2.0.0-rc.29/specta/derive.Type.html) · [specta #402](https://github.com/specta-rs/specta/issues/402)
- Android: [local network permission](https://developer.android.com/privacy-and-security/local-network-permission) · [`WifiManager.MulticastLock`](https://developer.android.com/reference/android/net/wifi/WifiManager.MulticastLock) · [Wi-Fi permissions](https://developer.android.com/develop/connectivity/wifi/wifi-permissions) · [AGP 9.5 release notes](https://developer.android.com/build/releases/agp-9-5-0-release-notes) · [Play target API](https://developer.android.com/google/play/requirements/target-sdk)
- quinn: [default features](https://github.com/quinn-rs/quinn/blob/quinn-0.11.12/quinn/Cargo.toml) · [quinn-proto features](https://github.com/quinn-rs/quinn/blob/quinn-0.11.12/quinn-proto/Cargo.toml) · issues [#2399](https://github.com/quinn-rs/quinn/issues/2399), [#2724](https://github.com/quinn-rs/quinn/issues/2724), [#2246](https://github.com/quinn-rs/quinn/issues/2246), [#1778](https://github.com/quinn-rs/quinn/issues/1778) · [ring #1891](https://github.com/briansmith/ring/issues/1891) · [rustls-platform-verifier #115](https://github.com/rustls/rustls-platform-verifier/issues/115) · Mozilla Android GSO: [bug 2049334](https://bugzilla.mozilla.org/show_bug.cgi?id=2049334)
- Real-world Tauri v2 + mdns-sd + MulticastLock: outl [android-platform.md](https://github.com/outlmd/outl/blob/main/docs/android-platform.md), [OutlMulticast.kt](https://github.com/outlmd/outl/blob/main/crates/outl-mobile/src-tauri/gen/android/app/src/main/java/app/outl/mobile_app/OutlMulticast.kt) · agaric [android_multicast.rs](https://github.com/jfolcini/agaric/blob/302b1fa4ce879f0772ba59b4814d88e702338af5/src-tauri/src/sync_daemon/android_multicast.rs) · [tauri-plugin-mdns](https://github.com/hrzlgnm/tauri-plugin-mdns) · [plugin-fs default permissions](https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/fs/permissions/default.toml) · [dialog permissions](https://github.com/tauri-apps/plugins-workspace/blob/v2/plugins/dialog/permissions/default.toml)
- Workspace evidence: `Cargo.lock` (tauri 2.13.1, tauri-build 2.8.1, tauri-utils 2.11.1, quinn-udp 0.5.16, ring 0.17.14; no aws-lc-rs/platform-verifier), root `Cargo.toml` (`unsafe_code = "forbid"`, rust-version 1.95), `rust-toolchain.toml` (1.98.1), local machine audit.

## 10. Open items

- **Device validation** (no device attached; no Android build attempted at audit time): ring under NDK 28.2 on Windows, Tauri Android build, mDNS with lock, QUIC/payload sizes, 16 KB alignment, Android 17 grant/denial, Samsung background behavior.
- **tauri-specta rc.30 + DTO layer**: compile/export bindings and type-check them; keep the ts-rs/wrapper fallback. JDK 25 warning at AGP 9.5 — fall back to JDK 21 if release resources fail.
