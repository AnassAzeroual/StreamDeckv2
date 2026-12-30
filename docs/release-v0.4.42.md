# StreamDeck v0.4.42

Dynamic layout management, interactive Volume/Brightness swipers, and the new Fader controller icon.

## Layout manager

- New **Layout manager** page, opened from the deck header grid button.
- Arrange the deck on a custom grid: columns and rows (1–8), per-column and per-row weights (1–12×), and cell gap (0–32 px). Presets: 5×3, 4×8, 5×8, 8×7.
- Move tiles between cells, resize them across columns and rows, add action keys / controllers / swipers into empty cells, and remove placeholder tiles.
- **Use studio template** arranges existing keys into the RØDECaster-style studio layout without deleting any: up to 25 existing tiles keep their settings, unfilled positions get controller placeholders, and extra tiles move into spacer cells.
- Empty cells in a custom layout appear on the deck as **key slots**; tapping one opens the action chooser. Decorative **controllers** ignore taps; long-press or right-click opens their editor.
- **Open key editor** now saves the layout first, opens the key editor, and returns to the Layout manager when the editor closes or saves.
- Per-key placement, role (key / controller / swiper), and layout options persist on the server and sync to every connected client.

## Interactive swipers

- New **Swiper** tile kind, configured in Layout manager with:
  - **Target:** Volume or Brightness
  - **Drag axis:** Vertical or Horizontal
- Drag with mouse/touch; arrow keys step by 5%, Home = 0, End = 100.
- **macOS volume:** sets the exact 0–100 level, unmutes output, and presses one native media volume key through the server input worker so macOS shows its own volume HUD. Verified live: the system HUD banner appears and the final volume matches the slider.
- **macOS brightness:** uses the native brightness key steps via System Events (requires Accessibility permission, same as existing brightness actions).
- **Windows:** brightness uses WMI absolute levels; volume uses media volume-key steps. Cross-built and compiled.
- **Linux:** falls back to `wpctl`/`pactl`/`amixer` (volume) and `brightnessctl`/`light`/`xbacklight` (brightness).
- macOS brightness is quantized to the native 16 brightness levels; the macOS volume HUD is also drawn from the standard volume-key step while the exact slider level is restored immediately after. On Windows, volume uses the media-key step size.
- The displayed slider value starts at 50% when the app opens and is local to the client; dragging applies the value to the PC. The current OS level is not read back yet.

## Naming, controllers and the Fader icon

- Swipers are named after their feature: a new swiper is **Volume**, and changing the target auto-renames auto-generated names to **Volume** / **Brightness**. Custom names are preserved.
- Converting a controller to a swiper names it after its target; converting Fader 1 to a Volume swiper gives a tile named **Volume**.
- New controller SVG artwork:
  - `docs/icons/fader-controller.svg` — detailed RØDECaster-style fader cap on a tick-marked rail.
  - `docs/icons/fader-icon.svg` — 24×24 monochrome icon, registered as the **Fader** icon in the protocol and icon picker.
- Studio-template Fader 1–4 placeholders use the Fader icon; the icon can be selected for any controller or swiper in Layout manager.

## Protocol v10

- `PROTOCOL_VERSION` is now **10** with ALPN `streamdeck/10`; rolling support covers v8, v9, and v10.
- Added key placement rectangles (`column`, `row`, `columnSpan`, `rowSpan`), `role` (key / controller / swiper), `layout_options` (row heights, column widths, gap), and swiper config (target + axis).
- Added `SetSwiper` / `SwiperAccepted` for interactive controls, handled server-side.
- v8/v9 peers receive the compatible view: placement, roles, layout options, and swiper configuration are stripped when serving older protocol versions.
- Update all devices together to use Layout manager and swiper features; older clients can still connect.

## Verification

- Angular test suite: **211 tests passed** across 34 files, including layout-manager, swiper drag/keyboard, deck view geometry, profile save/return flow, icon picker, and API mapping tests.
- Rust workspace tests: passed (`cargo test --workspace`) including new protocol validation, layout downgrade, swiper RPC round-trip, and platform control tests.
- Local release build: macOS universal client + server, Android arm64 release APK, Windows x64 client + server app built on the M5 Max.
- Live macOS validation: Volume swiper mapped 77% → 35% → 77%, the native macOS volume HUD appeared, and the final system volume matched the slider exactly; mute + swiper unmuted.

## Release assets

- `streamDeckv2-client-macos-64-0.4.42.dmg` + `.sha256`
- `streamDeckv2-server-macos-64-0.4.42.dmg` + `.sha256`
- `streamDeckv2-client-windows-64-0.4.42.exe`
- `streamDeckv2-server-windows-64-0.4.42.exe`
- `streamDeckv2-android-0.4.42.apk`
- `SHA256SUMS.txt` (Windows assets), with per-DMG `.sha256` sidecars.

### SHA-256

```text
2b79497ca1211410ecc968af2a11894580f4d9cf6916e14c9e736c2f0d5f2c4f  streamDeckv2-client-macos-64-0.4.42.dmg
dfe2a9a860942438336d78f3a7f234de68c88edf077c77f58a98a34283468fd8  streamDeckv2-server-macos-64-0.4.42.dmg
b022db4013de82ee2297793d9b0e0aefa5531ce5578d6fbbc9ef0bbd45da0ed5  streamDeckv2-client-windows-64-0.4.42.exe
0e90507ab40b637d814cc6e4e6565e7e31a4890454587ed4dda67033ab190b66  streamDeckv2-server-windows-64-0.4.42.exe
2b63ee4c076b9233777673a0b352385d6a95513aeda2448312d2f4280a89443e  streamDeckv2-android-0.4.42.apk
```

### Package verification

- Both DMGs pass `hdiutil verify`; mounted apps pass `codesign --verify --deep --strict` and carry the `StreamDeck Local Code Signing` certificate root `ea2d6eee622a4668af3691e773237e1ee7a613e5`.
- Mounted client/server bundles report version **0.4.42**; client, server app, and server CLI are universal **x86_64 + arm64**.
- Server DMG contains the default `server.example.toml` (no local user config/scripts), `README.txt`, the server app, and `StreamDeck Server CLI`; CLI `--version` reports `0.4.42` and default-config `--check` passes.
- Android APK: `versionName 0.4.42`, `versionCode 4042`, arm64-v8a, zipalign verified; APK Signature Scheme v2 + v3 valid, signed with the same Android Debug certificate `c8b3c8609805e558bc998a0572da0bc5bc45e792a21b14e0135dc49bd159d7aa` as v0.4.30+.
- Windows assets are PE32+ x86-64 GUI executables; `SHA256SUMS.txt` and all `.sha256` sidecars verify with `shasum -a 256 -c`.
