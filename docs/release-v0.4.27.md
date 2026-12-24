# StreamDeck v0.4.27

> **QR correction:** the scanner-format workaround in this release did **not**
> fix the QR crash. The actual cause was R8 removing ML Kit's component
> registrar constructors; see [release-v0.4.28.md](release-v0.4.28.md). The
> mobile layout/import-prompt fixes in this release remain valid.

Mobile fixes: QR-code pairing scanner crash, oversized clean-Home keys in
portrait, and the one-time import offer text being squeezed into one-word
lines.

## 1. QR scanner crash on Android

Phone crash log at 12:53:53 (repeated at 12:54:02/21/29 on v0.4.26):

```text
FATAL EXCEPTION: main
Process: com.streamdeck.client
java.lang.NullPointerException: Attempt to invoke virtual method
'java.lang.Class java.lang.Object.getClass()' on a null object reference
  at app.tauri.barcodescanner.BarcodeScannerPlugin.a(...)
```

The R8 mapping identifies `BarcodeScannerPlugin.a` as `analyze()` (the QR
result callback), with the NPE inside ML Kit vision-common.

Root cause is in `tauri-plugin-barcode-scanner` 2.5.3's Android bridge.
`PairingPage.scanQr()` passed `formats: [Format.QRCode]`. The plugin's
`mapFormats()` removes `QR_CODE` from the extra list but does **not** shrink
the array, leaving a zero (`FORMAT_UNKNOWN`) entry:

```text
setBarcodeFormats(FORMAT_QR_CODE, 0)
```

ML Kit then throws a `NullPointerException` when decoding the QR.

Fix: call `scan({ windowed: false, cameraDirection: 'back' })` with no
`formats` list. Without a list the plugin takes its `FORMAT_ALL_FORMATS`
branch, so the invalid zero is never passed. The decoded payload is still
validated with `parsePairingQr()` and checked against the selected server.

Added a regression test that clicks the Android scan button and asserts the
scanner is called with exactly `{ windowed: false, cameraDirection: 'back' }`
and no `formats`.

## 2. Clean-Home layout in phone portrait

The fresh server seeds a 5 × 3 Home. In portrait the grid stretched its rows
to fill the whole remaining height (`grid-template-rows: repeat(3, 1fr)`),
producing 5 columns of extremely tall keys.

Fix, for `(orientation: portrait) and (pointer: coarse)` only:

- the grid keeps its `columns / rows` aspect ratio,
- height is derived from width instead of filling the screen,
- the grid is vertically centred in the remaining space.

The keys are now roughly square (5 × 3), and larger layouts such as 5 × 8 are
also centred with square cells. Desktop layout is unchanged.

## 3. Import-offer prompt was squeezed

The banner is a flex row: icon, text, action. The import action contains two
wide buttons, so on a phone it consumed nearly the whole width and left the
text a few characters wide.

Fix:

- `app-banner` now wraps (`flex-wrap: wrap`); text has a sensible flex basis
  and the action can move onto its own row on screens up to 560 px.
- Import-offer buttons stack full-width on phones.

Also reserved enough header space for the new fullscreen button + optional
update icon, so the download icon no longer overlaps the version chip on
phones.

## Verification

- Angular tests: **28 files / 138 tests passed**, including the new QR
  scanner-options regression test.
- Live Android check: v0.4.27 installed on the phone (versionCode 4027) and
  opened on the portrait deck. The previously stretched grid now renders as
  square, centred keys, and the version chip no longer overlaps the update
  icon. (The on-phone profile checked was 5 × 8; the same aspect-ratio rule
  applies to the 5 × 3 clean Home.)
- Windows server/client + NSIS and Android APK built and published.

## Assets

```text
04744cbdf75ba4abfb4042decc3f60c1e774fb01e45ccc2275f3de4977eb2067  StreamDeck-0.4.27-android.apk
c897524ebca59350c3d3ab185480d5c307c8efb373514acf80387f7b7da5f5fa  StreamDeck-0.4.27-windows-x64-client.exe
3069d5f98155a8b26412395f8796e4724665442d85f4f67ca676e56b07de4ff1  StreamDeck-Client-Setup-0.4.27-windows-x64.exe
2b6db09d8178ff06603a6e09bbf99265449a2e79bb74316234de090495ce7eb3  StreamDeck-Server-0.4.27-windows-x64.exe
03982362365dbea1b0df0d398b11dc82f68b0e0e8cfb18ca00144f85637a6e1e  StreamDeck-Server-App-0.4.27-windows-x64.exe
```
