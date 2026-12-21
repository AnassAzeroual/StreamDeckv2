# StreamDeck v0.4.6

Maintenance release: **code-smell remediation** (G1–G12) with no intended
feature changes. Protocol stays v6 and the update buttons work as before.

## Highlights

- Decomposed the large client-core session state machine and server runtime
  functions into focused phases; extracted the native server app into page,
  modal, state, widget and capture modules.
- Shared release/version/PowerShell helpers in the new `streamdeck-update` crate.
- Deduplicated pairing approval/token persistence flow and both PIN backends.
- Split client god components: deck/settings/server-picker templates + styles,
  profile editor view/drag helpers, shared StatusDot and utility styles.
- Refactored startup auto-connect timer, centralized profile presets/grid
  limits, hardened mutex-poison handling/swallowed errors, removed unsafe IPC
  casts and completed low-priority cleanups.
- Updated architecture, workspace, server-app docs and README for the refactor.
- `plan.md` tracks G1–G12 as DONE; G13 remains open for the human manual smoke
  check and final gate sign-off.

## Downloads

| Platform | File |
|---|---|
| **Android** | `StreamDeck-0.4.6-android.apk` (versionName 0.4.6, versionCode 4006) |
| **Windows x64 client** | `StreamDeck-0.4.6-windows-x64-client.exe` |
| **Windows x64 client installer** | `StreamDeck_0.4.6_x64-setup.exe` |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` |
| **Windows x64 server (headless installer)** | `StreamDeck-Server-0.4.6-windows-x64.exe` |
| **Windows x64 server app** | `StreamDeck-Server-App-0.4.6-windows-x64.exe` |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` |
| **Checksums** | `SHA256SUMS.txt` |
| **macOS** | `StreamDeck-0.4.6-macos-universal.dmg` (attached by `release-macos.yml`) |

## Verification

- Rust workspace (excluding the Tauri client): **315 passed, 0 failed, 3 ignored**
- Angular: **27 test files / 124 tests passed**, production build succeeded
- Server release binaries, Windows client NSIS and signed Android APK built from
  the merged refactor commit
- Both Tauri shell and server app release builds compiled successfully

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
45fe901bac7a9a6bd4869964b2b83f13069c658405b2bbbcaeae822b605511e7  StreamDeck_0.4.6_x64-setup.exe
5b69d074365612749077734f0123fabee40ba12c325d35e83cb1982693720050  StreamDeck-0.4.6-android.apk
f29e924fdbaa5b252473655de5a836569971cb34b1e56c4b93f80c973bfb1301  StreamDeck-0.4.6-windows-x64-client.exe
959e98fde37abede69534150bc7f21c062a3fb208655bdb89a82dbb36befe101  StreamDeck-Server-0.4.6-windows-x64.exe
ddf9081531906c25965331fe8e2c52e024d6757ade24cfc584319fa6828d6915  StreamDeck-Server-App-0.4.6-windows-x64.exe
```
