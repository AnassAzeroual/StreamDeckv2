# StreamDeck v0.4.28

Fix: Android QR pairing scanner crash in release builds.

## Correction to v0.4.27

v0.4.27 blamed the barcode plugin's explicit `[QR_CODE]` format list. That
workaround did **not** fix the crash: the phone still crashed at 13:18 on
v0.4.27 with the same null dereference. The format change has been reverted;
the v0.4.27 layout and import-prompt fixes are unrelated and remain in place.

## Actual root cause

The R8-retraced v0.4.27 crash:

```text
java.lang.NullPointerException: Attempt to invoke virtual method
'java.lang.Class java.lang.Object.getClass()' on a null object reference
  at com.google.android.gms.internal.mlkit_vision_common.zzkx.<init>
  at com.google.android.gms.internal.mlkit_vision_common.zzlf.create
  at com.google.mlkit.common.sdkinternal.LazyInstanceMap.get
  ...
  at com.google.mlkit.vision.common.InputImage.fromMediaImage
  at app.tauri.barcodescanner.BarcodeScannerPlugin.analyze(BarcodeScannerPlugin.kt:286)
```

`InputImage.fromMediaImage()` immediately asks `MlKitContext` for
`SharedPrefManager`. That returns null because ML Kit discovers its component
registrars by reflection from `AndroidManifest.xml` metadata
(`MlKitComponentDiscoveryService`), and **R8 removed their no-argument
constructors**. The registrar classes were kept by their manifest names, but
`ComponentDiscovery` could not construct them, so ML Kit had no registered
components.

Confirmed from the v0.4.27 R8 mapping: these registrars had no `<init>` entries:

- `com.google.mlkit.common.internal.CommonComponentRegistrar`
- `com.google.mlkit.vision.common.internal.VisionCommonRegistrar`
- `com.google.mlkit.vision.barcode.internal.BarcodeRegistrar`

## Fix

Added a keep rule to `apps/client/src-tauri/gen/android/app/proguard-rules.pro`:

```proguard
-keep class * implements com.google.firebase.components.ComponentRegistrar {
  <init>();
}
```

ML Kit's `ComponentDiscovery` can now instantiate its registrars in release
builds. After rebuilding v0.4.28, the R8 mapping contains `-> <init>` for all
three registrars above (verified).

## Verification

- R8 mapping: all three `ComponentRegistrar` classes retain
  `1:4:void <init>():0:0 -> <init>`.
- v0.4.28 installed on the phone (`versionName=0.4.28`); the layout fixes from
  v0.4.27 remain present.
- **Live retest:** on v0.4.28 the phone's QR pairing screen now opens the
  camera and stays open — no crash (confirmed on the phone after install).
- No Angular source changes versus v0.4.27 (the format workaround and its test
  were reverted); Android release build + Windows client/server + NSIS APK
  built.

## Assets

```text
5e0b3385dac281cfdee7415b23254ac12947117b28f292c83d2c0ec013a5ec67  StreamDeck-0.4.28-android.apk
eab9e0b0dc1fd3ef44dd9899229b6b1f32740734e9ded1555b4f0d18aeed40ec  StreamDeck-0.4.28-windows-x64-client.exe
0b37eb15370ee10fc36fb93cff14928a52938769cf9a0a720bf9cbd6b52abfb4  StreamDeck-Client-Setup-0.4.28-windows-x64.exe
914a1de539623d0810ae63289e852a285367121703050d75146c321653409b6d  StreamDeck-Server-0.4.28-windows-x64.exe
e07129d0fc0ede7e06f7ffe35cb328d1401c53c980b4d4c621bb2d56ced3192a  StreamDeck-Server-App-0.4.28-windows-x64.exe
```
