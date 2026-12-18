# Android overlay (source of truth)

`tauri android init` generates `../gen/android/`. These two files are the only
generated files we customize:

- `AndroidManifest.xml` ? `gen/android/app/src/main/AndroidManifest.xml`
- `MainActivity.kt` ? `gen/android/app/src/main/java/com/streamdeck/client/MainActivity.kt`

`gen/android` is committed. If it is ever deleted or regenerated (for example after
changing the app identifier), copy these files back over the generated ones. Tauri
2.13's `android init` does not overwrite existing files, but a fresh generation does.

See `docs/android-setup.md` for the full setup, permissions, and verification steps.