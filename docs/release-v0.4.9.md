# StreamDeck v0.4.9

Fresh-server onboarding and clean profiles.

## What changed

### A fresh server starts with one clean page

- A brand-new server data directory is seeded with exactly **one `Home` profile:
  5 columns x 3 rows, no bound keys, no custom actions or scripts**. There is no
  PC-specific content, so the same default works on Windows, macOS and Linux.
- Existing server data is never modified or replaced. The seed runs only when
  the shared profile store is uninitialized.
- Production GUI and CLI entry points enable the seed; the library `serve` /
  embedded test path keeps its historical uninitialized behavior unless
  `ServeOptions.seed_default_profile` is set.

### Clients no longer silently upload cached profiles

- The automatic `ProfilesBootstrap` upload from a client cache was removed.
  Connecting to a new PC no longer pushes old pages/actions into that server.
- If this device still has richer cached pages/actions and the new server is the
  untouched default Home, the client preserves them as a one-time import offer.
  A banner shows **Import old pages** / **Keep clean Home**.
  - **Import old pages** explicitly replaces the empty Home on the server with
    the cached pages + custom actions, then dismisses the offer.
  - **Keep clean Home** discards the offer and leaves the clean default.
  - Nothing is uploaded unless the user chooses Import.
- Fresh clients with only the built-in empty layout presets do not get an offer.

### First-run server page shows the pairing PIN

- When the server app has **no paired clients**, **no device-PIN entries**, and
  legacy pairing mode is `pin`, it opens on a dedicated setup page instead of
  the dashboard: nothing but the server title, short instructions and a very
  large six-digit rotating PIN in the center, with a countdown.
- The normal pairing approval dialog still appears when a client submits the
  PIN. The first successful pairing ends the setup page and shows the normal
  dashboard; no setting needs to be dismissed manually.
- Screenshot: [docs/assets/first-run-pin.png](assets/first-run-pin.png).
- If pairing is disabled, if a device PIN entry exists, or if the server is
  already paired, the normal dashboard is shown as before.

## Verification on this machine

- Rust: `streamdeck-server` lib tests 73 passed; loopback integration 10 passed
  (1 ignored); `streamdeck-server-app` tests passed.
- Client-core tests: 43 passed (including the new import-offer round-trip).
- Angular: 27 files / 124 tests passed.
- Headless first-run capture from an empty temp data directory produced the
  onboarding screenshot above and seeded only empty `Home` (5 x 3, revision 1).
- No protocol or wire-format changes (protocol v6).

## Asset SHA-256

```text
1b070f6e8ef1e1a7f751b7ed394632b0dc12c2c8b7dff223aaeacefe3e4766dc  StreamDeck-0.4.9-android.apk
0b1293e34768316ec4d33d3dc6fd577c764d3a5539a114c46e6fc0418f0a6286  StreamDeck-0.4.9-windows-x64-client.exe
169353c6549d5e9878f3a66630b848590033199c460a6d35081150aada42d8b8  StreamDeck-Client-Setup-0.4.9-windows-x64.exe
77045d878cfa660af8861f77470760cfe9cd3552f31240a00990fef6359144d8  StreamDeck-Server-0.4.9-windows-x64.exe
08d0d1da64c2551ceae6435cf9f54efe26aa38f28e2ca009678caeefa590c9be  StreamDeck-Server-App-0.4.9-windows-x64.exe
```
