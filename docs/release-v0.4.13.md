# StreamDeck v0.4.13

Show the client app version directly in the clients.

## What changed

- **Windows and Android client — deck header:** a compact `v0.4.13` badge now
  sits next to the connected server name (with a tooltip “StreamDeck client
  v0.4.13”). The value comes from the client snapshot's compile-time
  `client.appVersion`, so it always matches the installed client build.
- **PC picker:** the hero subtitle now shows `· StreamDeck v0.4.13` alongside
  “Choose the PC you want to control”. This makes the client version visible
  before connecting as well.
- The existing Settings → App version row remains unchanged. Both desktop and
  Android share these Angular screens.
- Native file versions were bumped to 0.4.13 for the Windows client/NSIS and
  Android APK (versionCode 4013). Server-side behavior and protocol v6 are
  unchanged from v0.4.12.

## Verification

- Angular tests: 28 files / 127 tests passed, including assertions that the
  deck header and PC picker render `v0.4.13` from the snapshot's client app
  version.
- Built Windows client FileVersion reports 0.4.13; Windows server, server-app,
  NSIS and signed Android APK were rebuilt.

## Asset SHA-256

```text
00e15c64bdff4ef07e9a5855ae095876e65cc50f613f34bbd705c78005ba6efc  StreamDeck-0.4.13-android.apk
786797f05d852a74f76e324f9df1de3b4ca9c4f74a4c2f0dda5a1000870dbf42  StreamDeck-0.4.13-windows-x64-client.exe
a033d8879cfa649a12633b165d6cb5b00ea9f42a562c5780783ac6f556da3a71  StreamDeck-Client-Setup-0.4.13-windows-x64.exe
435ab9f4f214a1fdf32e59f99fb6b84cce72bce31c17ef391385081145e12bf5  StreamDeck-Server-0.4.13-windows-x64.exe
9c7e5c4e41e9fea8cd36f762bfd66bb82053f9bda92dc2a0c4999c5d32316ba7  StreamDeck-Server-App-0.4.13-windows-x64.exe
```

