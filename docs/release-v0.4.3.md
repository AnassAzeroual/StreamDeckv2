# StreamDeck v0.4.3

Small **patch release**: only the version number changed (0.4.2 → 0.4.3); there
are no feature changes. Installed v0.4.2 Android, Windows client and server-app
builds should now show their update button and offer this release.

## Downloads

| Platform | File |
|---|---|
| **Android** | `StreamDeck-0.4.3-android.apk` (versionName 0.4.3, versionCode 4003) |
| **Windows x64 client** | `StreamDeck-0.4.3-windows-x64-client.exe` |
| **Windows x64 client installer** | `StreamDeck_0.4.3_x64-setup.exe` |
| **Windows client helper** | `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` |
| **Windows x64 server (headless installer)** | `StreamDeck-Server-0.4.3-windows-x64.exe` |
| **Windows x64 server app** | `StreamDeck-Server-App-0.4.3-windows-x64.exe` |
| **Windows server helper** | `Install-StreamDeck-Server.cmd` |
| **Checksums** | `SHA256SUMS.txt` |
| **macOS** | `StreamDeck-0.4.3-macos-universal.dmg` (attached by `release-macos.yml`) |

For v0.4 server installs, keep both server executables next to the helper.
Protocol remains **v6**. The in-app update buttons verify SHA-256 against
`SHA256SUMS.txt` (Windows) or the Android APK signature/version/digest before
installing. Existing config, profiles and pairings are preserved.

## Asset SHA-256

```text
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
0c7ad48e987565453cda72ee8dc8a8e24669af028c71337f57628fcfafe59c56  StreamDeck_0.4.3_x64-setup.exe
adaab91afe93ad35abfc24578f8b85647a71461566d487f89fcbb7004a1247da  StreamDeck-0.4.3-android.apk
941fb38d23cdbd27891b6e204dc00154b10ef51590060f277ac00a2b766eba0c  StreamDeck-0.4.3-windows-x64-client.exe
5ce22e4d8dc11b3adc93c5e380ba23c482f73c764fd21c74d747a412288d479f  StreamDeck-Server-0.4.3-windows-x64.exe
ddfcbf581f410fbc3c435a9524c306a83db4f5230cb448722b259dd460071de5  StreamDeck-Server-App-0.4.3-windows-x64.exe
```
