# StreamDeck v0.4.15

Patch-bump verification release for the server-driven update sync introduced
in v0.4.14. No protocol or feature behavior changed beyond the version number.

## Purpose

Local server + Windows client + Android APK were synced to v0.4.14 before this
release. Publishing v0.4.15 lets us verify live:

- the v0.4.14 server app discovers v0.4.15 within its 20-second public-redirect
  check (no GitHub API quota used);
- after the server update, connected v0.4.14 Windows/Android clients see
  `serverVersion = 0.4.15` in Hello/server-info and show the update button even
  without a successful GitHub API check;
- the hinted install builds the deterministic v0.4.15 client asset URL.

## Asset SHA-256

```text
937d799f73bfb2daab610f905a8e231cc116894975197046ded0aee7467bf7f5  StreamDeck-0.4.15-android.apk
0ea951efa9909edd5aebe6d2262cf6048e1d7e91bb638c08c0e13fb5e55e02a5  StreamDeck-0.4.15-windows-x64-client.exe
1591032ee90ec0ae2a99a41b9a64ba43956e600899ceffc9ec34c9d60715f25c  StreamDeck-Client-Setup-0.4.15-windows-x64.exe
1701b4beed4c138c2f2cede8c9db0e82829a85331a92472a42fdaa6049a0b4ab  StreamDeck-Server-0.4.15-windows-x64.exe
8735c7ae1e9a55efba25bf54c916bf8454a76880ad02134b1bc2810e15bdaf06  StreamDeck-Server-App-0.4.15-windows-x64.exe
```

