# StreamDeck v0.4.22

Fix the Wait style resetting to **Number (default)** after saving.

## Root cause

The Action Builder emitted and displayed the selected Wait `style` correctly.
The save path then converted each step into the typed Tauri command input, and
`customActionStepSaveInput()` rebuilt a wait step as:

```ts
return { type: 'wait', ms: step.ms };
```

That dropped `style` before the IPC command reached the server. The server
therefore stored the default (`number`), and the editor showed **Number
(default)** again after refresh — even though the temporary draft selection
looked right.

## Fix

- `customActionStepSaveInput()` now preserves `style` for Wait steps
  (`ring`, `bar`, `pulse`, or `none`); an absent style still means the old
  default number display.
- Added a regression test asserting that saving a styled Wait action keeps
  `style: 'ring'` in the IPC payload.
- No server, engine, or protocol change was needed for this save-path bug; the
  v0.4.21 server/engine already stores and emits the style correctly.

## Verification

- Angular: 28 files / 135 tests passed, including the new save-mapping
  regression test.
- Windows server/client + NSIS and Android APK builds completed.

## Manual update

Local apps were left on **v0.4.21** so the update button can be used for this
manual test.

## Asset SHA-256

```text
dc42b6b29bd0103b31dcd02740cf15c90fa9185536353f2c77ee96280cdd0e21  StreamDeck-0.4.22-android.apk
05d26c7b1135264dfe0c119b3cf0de1a599e4124445611fce28dec2185291613  StreamDeck-0.4.22-windows-x64-client.exe
90fc77b88567215fc7cf330c23e9871f97a4960aa99e24b5d65103fc066f8d2a  StreamDeck-Client-Setup-0.4.22-windows-x64.exe
5df20e201c693cb51fd89f2c382c79023b23409f9f0e08716f212f03afa3a7e9  StreamDeck-Server-0.4.22-windows-x64.exe
a1265224c70852e9e4e764ac4fc82f52846800de434064468b62932a396bfab2  StreamDeck-Server-App-0.4.22-windows-x64.exe
```

