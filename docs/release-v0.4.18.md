# StreamDeck v0.4.18

Android update diagnostics for the server-hint-only install path.

## What changed

- Logcat now records the Android update hint handoff: the requested/installed
  version and native phase at the bridge call, rejection reasons, the requested
  download action, and the download URL/HTTP response. This makes a silent
  “Downloading…” toast distinguishable from a real download thread.

This is a diagnostic patch on top of v0.4.17's Android update-hint handoff fix.
Local apps are intentionally left on v0.4.17 (phone) / v0.4.17 (server and
Windows) so the server-hint-only path can be tested before syncing locally.

## Asset SHA-256

```text
b69d15d589c48f0b52e29d2e58e0d99d4017c6e48e4dafbdc344e035e016d9ef  StreamDeck-0.4.18-android.apk
5c3c87f2bd611f3261ac72bf7bceba345c1912451fccc16379d7a43c5c3d7eb3  StreamDeck-0.4.18-windows-x64-client.exe
d6e7ed53491c48f6256cdbb31bd00b79b307ad75bb5fadfda0681050fc1759ac  StreamDeck-Client-Setup-0.4.18-windows-x64.exe
f2d2501edfc480349434027b0dc7fe00d5c1446da2836855f89da1664dc370cf  StreamDeck-Server-0.4.18-windows-x64.exe
43351a27379b6e29d646b062314b6e30d92e4ca17f57395225eae8ff2cdcc480  StreamDeck-Server-App-0.4.18-windows-x64.exe
```

