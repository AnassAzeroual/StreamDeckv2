# StreamDeck v0.4.8

Packaging release: every Windows app download is now **double-click installable**;
portable builds use a distinct `-portable-` filename and are not mixed into the
normal download list.

## Installers (download these)

| App | File | Install behaviour |
|---|---|---|
| **Windows client** | `StreamDeck-0.4.8-windows-x64-client.exe` | Double-click from Downloads/Desktop: installs itself to `%LOCALAPPDATA%\StreamDeck\Client`, creates Desktop + Start Menu shortcuts, starts the installed client. The existing NSIS installer is also provided as `StreamDeck-Client-Setup-0.4.8-windows-x64.exe`. |
| **Windows server** | `StreamDeck-Server-App-0.4.8-windows-x64.exe` | Double-click: self-installs to `%LOCALAPPDATA%\StreamDeck\Server` (keeps config/data), creates Start Menu/Desktop/Startup entries, starts. |
| **Android** | `StreamDeck-0.4.8-android.apk` | Standard Android package installer. |
| **macOS** | `StreamDeck-0.4.8-macos-universal.dmg` | DMG from `release-macos.yml`. |

## Optional / advanced

| File | Purpose |
|---|---|
| `StreamDeck-Server-0.4.8-windows-x64.exe` | Headless CLI/advanced installer (also kept so existing v0.4.5–0.4.7 server updaters can still resolve their expected asset names). Normal users do not need it. |
| `SHA256SUMS.txt` | SHA-256 for every attached asset. |

No portable packages are published in this release. If a portable build is
needed later it will be a separate package named like
`StreamDeck-Server-portable-App-<version>-windows-x64.exe` and will not trigger
the auto-installer. The old `.cmd`/`.ps1` helper scripts are no longer required
for installation and are not part of the v0.4.8 asset list.

## What changed

- Windows client release exe now self-installs on double-click using the same
  pattern as the server App exe. Installed/dev names (`streamdeck-client.exe`),
  explicit updater payloads and `-portable-` names do not trigger it.
- Shortcuts are recreated and the older installed client is stopped before the
  new exe is copied and started.
- Installer assets are named explicitly (`Client-Setup`,
  `StreamDeck-Server-App`) in the release page.
- No protocol/feature changes; all earlier features remain.

Verified on this PC: copying only the built client exe to an empty folder under
the release filename and launching with no arguments replaced the installed
client (hash matched, FileVersion 0.4.8), recreated both shortcuts and started
the installed client.

## Asset SHA-256

```text
7ee44efc33d60af452f9d186ab4056a37cccd3cfb1c7e2be2edd7aa7dcaec5b0  StreamDeck-0.4.8-android.apk
824255ccc85d513809709f8d8152014449eeb9fea1b9e1faa055d7ace8c46252  StreamDeck-0.4.8-windows-x64-client.exe
fa07d6c1a3899dae219acf85d0fdabdf374e4d3c313739a0d8f8103159990d1b  StreamDeck-Client-Setup-0.4.8-windows-x64.exe
828509df64c0c10ee7aad9cd1057738cd9c8c05be5f298995497e21074da7222  StreamDeck-Server-0.4.8-windows-x64.exe
8e302da9ca63d4790eac39640e043c341be1dc31087cf45566a76bafda3fb167  StreamDeck-Server-App-0.4.8-windows-x64.exe
```
