# StreamDeck v0.4.25

Full-screen deck mode that hides the header and gives the keys the full window.

## What's new

- New **Full screen** button in the deck header (window icon, before Settings).
- Pressing it:
  - hides the whole header (title, controls, update indicator),
  - requests native fullscreen through the Tauri window API
    (`core:window:allow-set-fullscreen`),
  - removes the grid width cap and reduces the main padding so the keys fill
    the available window area.
- While the header is hidden, a small translucent **eye** button stays at the
  top-right. Pressing it restores the header and leaves fullscreen. **Escape**
  does the same.
- Leaving the deck page (for example on disconnect) also exits the requested
  fullscreen state.
- On platforms where the window API cannot enter fullscreen (some Android
  builds), the header still hides and the floating button restores it, so the
  deck still gets the extra space.

## Verification

- Angular tests: 28 files / 137 tests passed, including a new test that hides
  the header, checks the immersive layout class and floating restore button,
  then restores the header.
- Windows server/client + NSIS and Android APK built and published.
- **Windows live check (v0.4.25):** pressing the new window button changed the
  client window from **962×752 at (799, 320)** to **2560×1440 at (0, 0)**;
  the header disappeared, the grid filled the display, and the translucent
  eye restore button appeared at the top-right. Pressing it restored the
  header and returned the window to **962×752 at (799, 320)**.
- Local sync: server app/CLI and Windows client were updated to v0.4.25 and
  match the release hashes. Android was left on v0.4.24 at verification time
  because the phone was in an active key-editor screen (`New key`, slot 12);
  it was not interrupted. The deck update button will offer v0.4.25 when the
  editor is closed.

## Asset SHA-256

```text
0a1331a75b7efa23f3a95457df0e621a76371752d4e82d04e9ade528f11f8949  StreamDeck-0.4.25-android.apk
1bd3e7705195ab98fe03f91b03b0890305440a976019e59b2cb67f31fcf3bf5f  StreamDeck-0.4.25-windows-x64-client.exe
35fbff7d99145714397f5c95065a5a889e40a9dd2416c2a5ae75b4ab86f6c667  StreamDeck-Client-Setup-0.4.25-windows-x64.exe
d178a24b47c11454499651c8992a42ac30d8132699a5ad5f3ae54334f928de2d  StreamDeck-Server-0.4.25-windows-x64.exe
3af7b34cb1152240fcb983fef08521292b4333cc875990f4582b1387aea45d8c  StreamDeck-Server-App-0.4.25-windows-x64.exe
```
