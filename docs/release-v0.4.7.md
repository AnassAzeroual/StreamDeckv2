# StreamDeck v0.4.7

Patch release making the Windows **server App executable install itself with a
normal double-click** — no CMD/PowerShell command required.

## What changed

- Download `StreamDeck-Server-App-0.4.7-windows-x64.exe` and **double-click it**.
  If it is run from Downloads/Desktop and no portable `server.toml` sits beside
  it, it now calls the existing self-installer automatically:
  - stops an older installed server app,
  - copies itself to `%LOCALAPPDATA%\StreamDeck\Server\streamdeck-server.exe`,
  - creates the default config/data if needed (existing config/data are kept),
  - creates Start Menu, Desktop and Startup entries and the Installed-apps
    entry,
  - starts the installed server app visibly.
- The separate headless `StreamDeck-Server-0.4.7-windows-x64.exe` is now optional
  (advanced/CLI use). It is no longer needed for a normal server install.
- Explicit `--install`, `--no-start`, `--uninstall` flags still work for
  maintenance and custom config/data paths.

Verified on this PC by copying only the built App exe to an empty folder under
the release-asset filename and launching it with no arguments: the installed GUI
was replaced with the new hash, a new visible `StreamDeck Server` process
started with the existing config/data, and no install-error log was written.

## Downloads

| Platform | File |
|---|---|
| **Android** | `StreamDeck-0.4.7-android.apk` (versionName 0.4.7, versionCode 4007) |
| **Windows x64 client** | `StreamDeck-0.4.7-windows-x64-client.exe` |
| **Windows x64 client installer** | `StreamDeck_0.4.7_x64-setup.exe` |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` |
| **Windows x64 server app (recommended, double-click to install)** | `StreamDeck-Server-App-0.4.7-windows-x64.exe` |
| **Windows x64 server CLI/headless installer (optional)** | `StreamDeck-Server-0.4.7-windows-x64.exe` |
| **Windows server helper (optional)** | `Install-StreamDeck-Server.cmd` |
| **Checksums** | `SHA256SUMS.txt` |
| **macOS** | `StreamDeck-0.4.7-macos-universal.dmg` (attached by `release-macos.yml`) |

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
df0c6905165d2a81eda1f05ed776b90e9833232564e9c22cc44f7159d1bec322  StreamDeck_0.4.7_x64-setup.exe
3f3ae72f177ae8a539b36a58f372f65b76a7b5f2ffa233bde7c34419c28098b7  StreamDeck-0.4.7-android.apk
7731e30cfd6768ca2aead12f83323d8f61119a61505cce225c4f7704ccc3040f  StreamDeck-0.4.7-windows-x64-client.exe
1921be43862a9ee2264fa553e05bfac9631f464edc08ef89295c9699593d89f8  StreamDeck-Server-0.4.7-windows-x64.exe
9f3570cd1f588ac92bd6d742657bd31df77be586fe4b2b339b32ba30304a0838  StreamDeck-Server-App-0.4.7-windows-x64.exe
```
