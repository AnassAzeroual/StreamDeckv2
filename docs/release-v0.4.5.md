# StreamDeck v0.4.5

Patch release **replacing v0.4.4** with the complete server update-reopen fix.

## Why v0.4.5

The v0.4.4 installer fixed the file-lock race and visible restart, but the server
app update from v0.4.3 still closed without reopening. Root cause: the updater
launched the downloaded installer from a PowerShell child whose stdout pipe was
connected to the server app. When the installer stopped that app, the pipe's
read end closed; the installer's first `println!` then panicked on the broken
pipe **after copying only the new GUI exe** (leaving the old CLI and no restart).

v0.4.5 fixes the installer to tolerate a closed stdout pipe (best-effort output),
so it finishes copying both executables, writes shortcuts and starts the app.

## Fixes included

- Installer output uses best-effort writes: a closed stdout/stderr pipe can no
  longer abort the install halfway.
- Server-app updater redirects the installer's stdout/stderr to an install log
  file and checks its exit code.
- Installer waits for the old process to release its exe lock and retries
  lock-related copy errors for up to 15 s.
- Server app starts **visibly** after an install/update (Startup/sign-in still
  uses `--minimized`).
- Server-app updater runs the installer with `--no-start`, then launches the
  installed GUI itself and logs failures to
  `%TEMP%\StreamDeck-Server-Update-error.log`.

## Downloads

| Platform | File |
|---|---|
| **Android** | `StreamDeck-0.4.5-android.apk` (versionName 0.4.5, versionCode 4005) |
| **Windows x64 client** | `StreamDeck-0.4.5-windows-x64-client.exe` |
| **Windows x64 client installer** | `StreamDeck_0.4.5_x64-setup.exe` |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` |
| **Windows x64 server (headless installer)** | `StreamDeck-Server-0.4.5-windows-x64.exe` |
| **Windows x64 server app** | `StreamDeck-Server-App-0.4.5-windows-x64.exe` |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` |
| **Checksums** | `SHA256SUMS.txt` |
| **macOS** | `StreamDeck-0.4.5-macos-universal.dmg` (attached by `release-macos.yml`) |

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
c7e654451c631972055a437d73d2c7db6c6aaca8931df55541a4466f2f7e088d  StreamDeck_0.4.5_x64-setup.exe
f5e3fb0e85f1c6d4d0a8339f4fe0149b368e0a2d0370951b050e9e92e062454d  StreamDeck-0.4.5-android.apk
df18b77b715c32c3f106bf7a7c8195d468270ae277bc651340545e6b652a0afa  StreamDeck-0.4.5-windows-x64-client.exe
515d247d918365f92534cb41c0201cdfb01d885fbfb9bd929a1bf78048a6fed0  StreamDeck-Server-0.4.5-windows-x64.exe
756c594ff27f79c5dc4570844c17732b8ac62e890a33acf484bfd4475f16beb1  StreamDeck-Server-App-0.4.5-windows-x64.exe
```
