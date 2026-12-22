# StreamDeck v0.4.10

QR-code pairing: connect an Android phone without typing the rotating PIN.

## What changed

- The server app now draws a scannable QR code beside/under the legacy pairing
  PIN on the **first-run setup page** and on **Access & PINs**, whenever a legacy
  PIN is active. The QR regenerates with the same 120-second rotation as the PIN.
- The QR payload is a small versioned deep link:
  `streamdeck://pair?v=1&server=<server-uuid>&pin=<six-digit pin>`.
  It contains no pairing token or long-lived secret.
- The Android pairing page has a **Scan QR code instead** button:
  - asks for camera permission the first time,
  - opens the native camera QR scanner (Tauri barcode-scanner plugin),
  - accepts only a valid v1 StreamDeck pairing QR for the server already
    selected on the pairing page,
  - submits the PIN through the same normal pairing flow.
- The PC approval dialog is unchanged. Scanning does not bypass approval; if the
  server uses per-device PIN entries, scan the matching QR shown with that PIN
  or type the PIN as before.
- The Windows desktop client does not show the camera button (the plugin is
  Android/iOS-only); typing the PIN continues to work everywhere.
- No protocol or wire-format change (protocol v6). The server QR encoder is
  pure Rust/egui and works on Windows, macOS and Linux; the camera scanner is
  Android-only in this release.

## Verification

- Android release build linked `tauri-plugin-barcode-scanner` 2.5.3 and the APK
  declares `android.permission.CAMERA`; JS bindings and camera permission checks
  compile in the Angular bundle.
- The rendered first-run screenshot QR was decoded back with jsQR to
  `streamdeck://pair?v=1&server=<server-id>&pin=<pin>` (exact server ID and PIN).
- Angular tests: 28 files / 126 tests passed (including pairing-QR parser tests:
  valid v1, wrong scheme/version, invalid server ID and invalid PIN lengths).
- Client-core/server tests from v0.4.9 still apply: no protocol change.

![First-run pairing screen with QR](assets/first-run-qr.png)

## Asset SHA-256

```text
206899812aaec3a8f355c52ddb02837762a6dd9aca3f8b0fdb725d074db776c5  StreamDeck-0.4.10-android.apk
84f82edd4eb7b7ce52e905d2de5f234a11e5c42dc539025ca7fb819cbb0b3627  StreamDeck-0.4.10-windows-x64-client.exe
65ec912cbf80ed3b09d4e072829e8beb4e19f74ce03d24d8c1409334662e1605  StreamDeck-Client-Setup-0.4.10-windows-x64.exe
a5b914c592efe7fdcfbaadd002e2164767224b702ab5cf7d42274a822bae5abd  StreamDeck-Server-0.4.10-windows-x64.exe
141caa2e2cbf54f13b83d3c5d4d0e652d34ee41d432b83192337ba48c0ab3fac  StreamDeck-Server-App-0.4.10-windows-x64.exe
```
