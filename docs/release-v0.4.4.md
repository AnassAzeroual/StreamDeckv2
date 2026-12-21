# StreamDeck v0.4.4

Patch release fixing the **server app update restart**.

## Fix

When the server app updated itself from its header button, the installer stopped
the running app and copied the new files while Windows was still releasing the
old executable handle. The copy could fail with a sharing violation, leaving the
app closed. Also, a successful install launched the GUI with `--minimized`, so
the window stayed in the tray instead of reopening visibly.

- Server installer now waits for terminate to settle and retries lock-related
  copy failures for up to 15 seconds (sharing/access violations only).
- Installing/updating the server app starts the GUI **visible** (Startup/sign-in
  still uses `--minimized`; only the normal installer start changed).
- The server-app updater now runs the installer with `--no-start`, checks its
  exit code, then launches the installed GUI visibly itself; failures are logged
  to `%TEMP%\StreamDeck-Server-Update-error.log`.
- Android/Windows-client update behaviour is unchanged (they already reopened).

## Downloads

| Platform | File |
|---|---|
| **Android** | `StreamDeck-0.4.4-android.apk` (versionName 0.4.4, versionCode 4004) |
| **Windows x64 client** | `StreamDeck-0.4.4-windows-x64-client.exe` |
| **Windows x64 client installer** | `StreamDeck_0.4.4_x64-setup.exe` |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` |
| **Windows x64 server (headless installer)** | `StreamDeck-Server-0.4.4-windows-x64.exe` |
| **Windows x64 server app** | `StreamDeck-Server-App-0.4.4-windows-x64.exe` |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` |
| **Checksums** | `SHA256SUMS.txt` |
| **macOS** | `StreamDeck-0.4.4-macos-universal.dmg` (attached by `release-macos.yml`) |

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
64b1e859b6c663840e9c0439363a4367aa19ab11b0426d477c025ccf445ae6ef  StreamDeck_0.4.4_x64-setup.exe
99e3a046630371fb867a5ae8beba35d79a5f8711a8045aca42800f19045e5f2d  StreamDeck-0.4.4-android.apk
e410509b808b64ad957b92b232263b5f7a00b7916157e982b59143c15f05f8f7  StreamDeck-0.4.4-windows-x64-client.exe
dff592542dbf07e6a21b334a25e196971b0b0c92af49a20bb0bf7a21bf11f61f  StreamDeck-Server-0.4.4-windows-x64.exe
678146914c3b08112b35814e56e498688bbd7746254d443e3d44eeb0c08d30e7  StreamDeck-Server-App-0.4.4-windows-x64.exe
```
