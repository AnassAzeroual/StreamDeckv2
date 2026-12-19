# Android overlay (source of truth)

`tauri android init` generates `../gen/android/`. These two files are the only
generated files we customize:

- `AndroidManifest.xml` → `gen/android/app/src/main/AndroidManifest.xml`
- `MainActivity.kt` → `gen/android/app/src/main/java/com/streamdeck/client/MainActivity.kt`

`MainActivity.kt` also handles Android runtime behavior that cannot be done in
the web UI: the Android 17+ local-network permission request, the Wi-Fi multicast
lock for mDNS, and **keeping the screen awake** while the deck is in the
foreground (`FLAG_KEEP_SCREEN_ON` in `onResume`, cleared in `onPause`).

`gen/android` is committed. If it is ever deleted or regenerated (for example after
changing the app identifier), copy these files back over the generated ones. Tauri
2.13's `android init` does not overwrite existing files, but a fresh generation does.

See `docs/android-setup.md` for the full setup, permissions, and verification steps.