# StreamDeck v0.4.16

Stream Deck-style built-ins in the profile editor: **Timer**, **Brightness up**,
**Brightness down** and **Sleep**.

## What's new

The key chooser now has a **Stream Deck** group with four built-in choices:

| Choice | Behavior |
|---|---|
| **Timer** | Creates a normal replaceable custom action with one editable `Wait` step set to **5 minutes** (300,000 ms). Pressing the key starts the existing server-side countdown on the key; edit the Wait step (ms) to choose another duration. |
| **Brightness up** | OS action that raises the PC display brightness by about 10%. |
| **Brightness down** | OS action that lowers the PC display brightness by about 10%. |
| **Sleep** | Reuses the existing per-OS Sleep action. |

Brightness is implemented as a best-effort per-OS command:

- **Windows:** PowerShell + WMI `WmiMonitorBrightness` / `WmiMonitorBrightnessMethods` (built-in displays that expose WMI brightness; desktops without WMI brightness are a silent no-op).
- **macOS:** `osascript` sends brightness key codes 144 (up) / 145 (down) through System Events; requires the existing Accessibility permission.
- **Linux:** tries `brightnessctl` (±10%), then `xbacklight` (±10), then `light` (±10).

**Virtual Stream Deck (show/hide) is not included in this release.** Our app has
no separate desktop virtual-deck window to show/hide; that needs its own design
(window + restore path such as tray/global shortcut) and was intentionally left
out of this basic set.

## Manual update test

Local apps were **not** reinstalled for this release, as requested. The local
state remains server app/CLI and Windows client 0.4.15, Android 0.4.14, so the
update buttons can be used manually to test this release.

## Verification

- Server system-action tests pass (including new Brightness up/down entries on
  Windows with the PowerShell brightness script).
- Angular tests: 28 files / 131 tests passed, including the new Stream Deck
  chooser group and Timer template (Timer name, bell icon, editable Wait step
  at 300000 ms).
- Windows server/client/NSIS and Android APK builds completed. Brightness was
  not validated against adjustable display hardware here; this desktop exposes
  no WMI brightness control, so the Windows action is a no-op on non-adjustable
  displays.

## Asset SHA-256

```text
db0db50acbdf8fe8b5673fe243373e235855365d06d7b2648e3f4eb35d503738  StreamDeck-0.4.16-android.apk
b498e6832ea2ca8d2b704da5d51f880b4a97372b498f327c195b126d1570aa10  StreamDeck-0.4.16-windows-x64-client.exe
6b20dd192c632d22ecd1172a99b533e76afa1e11dc48c0ddeaf350310e00dfce  StreamDeck-Client-Setup-0.4.16-windows-x64.exe
c93bbbedd7c4d4726e94a95c386d12e66a0239769f8d82bda16b93e91d9a03b2  StreamDeck-Server-0.4.16-windows-x64.exe
882d075ef5e7606acf7961867c453a792ea367b2e8917d8f5519bba258426901  StreamDeck-Server-App-0.4.16-windows-x64.exe
```

