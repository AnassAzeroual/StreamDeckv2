# StreamDeck v0.4.20

Android update-hint install fix, verified end to end on the attached phone.

## Root cause

The Android update button's **“Downloading StreamDeck …”** toast was optimistic:
the deck showed it before the native download had actually been started.

In v0.4.14 the new `@JavascriptInterface applyUpdateHint(version, name, url)`
returned a Java/Kotlin `Boolean`, and the web bridge required it to be exactly
`true`. When that hint hand-off returned false/rejected (or when the method was
not callable as expected), `ClientUpdate.install()` returned **before**
calling `downloadAndInstallUpdate()`. No native download thread existed, so the
toast stayed stuck and the APK never changed.

Two conditions could hide the problem:

- a native GitHub check already had `available` for the same version, so an
  early return in `applyServerUpdateHint` skipped its log too;
- the deck's toast was shown after `install()` returned regardless of whether
  the download was actually started.

## Fix

- The Android bridge method now returns an explicit `String` — `"ok"` or
  `"rejected"` — instead of relying on Boolean bridge conversion. The Angular
  `NativeBridge` accepts the new string and still accepts a legacy boolean.
- If native state is already `available` for the same version (from the native
  GitHub check), the deck now calls `downloadAndInstallUpdate()` even when the
  hint-preparation report is not accepted. A hint cannot silently cancel an
  already-available native download.
- The Android updater logs the hint request/phase, rejection reason, download
  action, download URL and HTTP response under the `streamdeck-update` tag, so
  a stuck toast can no longer masquerade as a download.
- Download validation is unchanged: allowlisted GitHub release URL, optional
  SHA-256 digest from the native GitHub check, APK package/version/signature
  validation, then the Android system installer.

## Verification on the attached Android phone

- Reproduced the original symptom on the installed **0.4.14** client with the
  **0.4.16** update offered: the deck showed “Downloading StreamDeck 0.4.16…”
  and did not start a download.
- Installed a test build with the fixed bridge directly on the phone; after a
  native GitHub check found **0.4.17 available**, tapping the download icon
  showed the spinner, downloaded the APK, opened Android's update dialog and,
  after the Play Protect scan cleared it, installed **0.4.17** successfully.
- With the bridge checked through a temporary WebView inspection build,
  `applyUpdateHint("0.4.20", "", "")` returned **`ok`** and moved native state
  from `up_to_date` to `available` for `StreamDeck-0.4.20-android.apk`; a
  subsequent traced tap called `downloadAndInstallUpdate` and started the
  worker. Before v0.4.20 was published that worker correctly reported
  **HTTP 404** for the not-yet-existing release asset.
- After v0.4.20 was published, the official update button on the diagnostic
  0.4.19 client showed the spinner and native logcat showed:
  `update action requested: phase=available latest=0.4.20`,
  `update download starting`, and
  `update download response: HTTP 200 length=13109018`.
  Android's “Update this app?” dialog appeared; after Play Protect reported
  the app safe and installation completed, the package was
  **versionName 0.4.20 / versionCode 4020**.
- The final v0.4.20 local sync matched the published assets: Android APK
  SHA-256 `e2890941…cb76f`, Windows client `5ebe0715…f89`, server app
  `321cf686…32c`, and server CLI `32ce258b…bcf`. The temporary WebView
  debugging flag was removed from the final build.

## Asset SHA-256

```text
e2890941e0085d731fe8d4f72a3db3262ebe1205efe7b6f03e721cd8910cb76f  StreamDeck-0.4.20-android.apk
5ebe0715817c3559b8505c30b74f809e03484e97e73e6ebbc683014228dc9f89  StreamDeck-0.4.20-windows-x64-client.exe
449efe9877816e088e9d28b1e40b078b04192d0c460995e8811c2c4ed4e38fe3  StreamDeck-Client-Setup-0.4.20-windows-x64.exe
32ce258bf38211f936551131a36d25ca285271ecc9801527cb192e02e8ee6bcf  StreamDeck-Server-0.4.20-windows-x64.exe
321cf6867808955412b3d992727b5c8dc4c441f7f1dc6f887a1b600debcab32c  StreamDeck-Server-App-0.4.20-windows-x64.exe
```
