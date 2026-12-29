# StreamDeck v0.4.40

Maintenance rebuild of v0.4.39 — same features, all assets built together on the Apple M5 Max.

- macOS client + server (universal), Windows client + server app (x64, cross-built with cargo-xwin/LLVM), and Android APK were built in parallel on the host in one pass.
- Windows exe names remain the unified single-asset layout: `streamDeckv2-client-windows-64-0.4.40.exe` and `streamDeckv2-server-windows-64-0.4.40.exe`.
- No app-behavior changes.
