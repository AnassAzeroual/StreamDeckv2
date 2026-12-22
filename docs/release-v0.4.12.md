# StreamDeck v0.4.12

Server app: check for updates every 20 seconds.

## What changed

- The Windows server app now runs its update check **immediately on launch and
  then every 20 seconds for the lifetime of the app**. Previously it checked
  only once at startup.
- When a new release is published while the app is open, the header shows the
  **↓ Update x.y.z** button within the next check — no restart is needed. As
  before, installation happens only when the button is clicked; nothing is
  installed automatically.
- Checks use GitHub's **ETag / `If-None-Match`** condition. An unchanged latest
  release returns `304 Not Modified`; GitHub does not count those conditional
  responses against the unauthenticated API quota, keeping a 20-second poll
  viable. Only a real release change returns a fresh release body.
- A transient check failure no longer hides an already-offered update. The next
  successful check refreshes the state; once installation starts, a late check
  cannot overwrite the “Downloading update…” state.
- Clients and the wire protocol are unchanged (protocol v6). Screenshot capture
  mode still disables update checks so it never touches the network.

## Verification

- Live conditional lookup in the shared updater: first request returned the
  current release with an ETag; the second request with that ETag returned
  `304 Not Modified`.
- `streamdeck-update` tests: 12 passed (including modified/not-modified parser
  cases). Server app rebuilt and its settings/update flow compiles; v0.4.11
  loopback/client test results still apply (no protocol change).

## Asset SHA-256

```text
4227f27828cea096f38ff6d8c381ce7b6e178bb9267c2b1824832cc977cb02c8  StreamDeck-0.4.12-android.apk
82e5abfb60813e984496ee4d7cd93895e43072d6ad38b45b54771879d76ebdf0  StreamDeck-0.4.12-windows-x64-client.exe
49eba3ece890e608ba2c7cf1dfa5032dbaa68d4bd071b27af32a8e1eb114e669  StreamDeck-Client-Setup-0.4.12-windows-x64.exe
40b89bd2bb772778c0e2519a6980bd8a6c44abf38008bf88ea01f4bf65117f66  StreamDeck-Server-0.4.12-windows-x64.exe
fbc938429b723cc22c55120c36652ca76c28c7b70d4754dc3e476b5136f761ff  StreamDeck-Server-App-0.4.12-windows-x64.exe
```

