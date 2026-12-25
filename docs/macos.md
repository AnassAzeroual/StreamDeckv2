# StreamDeck on macOS

StreamDeck ships **universal** macOS builds for both the client and the server.

## Supported Macs

Every release artifact contains two native slices in one binary:

- **arm64** — Apple Silicon, native on the whole M-series: M1, M2, M3, M4, M5
  and M6. No Rosetta is needed.
- **x86_64** — Intel Macs.

Support is by architecture rather than by marketing name, so a future
Apple Silicon Mac runs the same arm64 slice. Release CI runs `lipo -archs` on
every bundled executable and fails if either slice is missing.

Minimum macOS: **11.0 Big Sur**.

## Client

Download `StreamDeck-<version>-macos-universal.dmg`, open it, and drag
**StreamDeck** to Applications.

The build is self-signed and not notarized, so the first launch needs
**right-click → Open**. If macOS still blocks it, open System Settings →
Privacy & Security and choose **Open Anyway**. Allow **Local Network** access
for mDNS discovery.

## Server app

Download `StreamDeck-Server-App-<version>-macos-universal.dmg`, open it, and
drag **StreamDeck Server** to Applications. The same volume includes
**StreamDeck Server CLI** for Terminal/headless use.

First launch:

1. Right-click **StreamDeck Server** → **Open** (self-signed, not notarized).
2. Allow **Local Network** so phones can discover the server.
3. Allow **Accessibility** in System Settings → Privacy & Security →
   Accessibility, then restart the app. On macOS 27+, Apple renamed this
   permission page to **Device Control and Data Access**; enable
   **StreamDeck Server** there. Without it, keyboard/mouse actions cannot be
   injected. If the input worker is unavailable for missing Accessibility
   permission, or an action fails for that permission, the native server app
   opens the page automatically, explicitly brings System Settings to the
   foreground, and shows a toast. Startup detection runs once per launch;
   each newly detected permission failure reopens the page. It only opens the
   page; the user still enables the permission. Screenshot/capture runs do not
   open System Settings.
4. Allow **Automation / Apple Events** when macOS asks to control System Events.
   **Lock**, **Sleep**, **Brightness up/down**, **Log out**, **Restart** and
   **Shut down** run through System Events, so they require Automation; Lock
   and Brightness also inject keystrokes and need Accessibility. Opening
   websites and `.app` bundles goes through `/usr/bin/open` and normally
   requires neither permission. The server waits up to 15 seconds for a system
   command to finish and report its actual result. Answer a first-run
   permission prompt within that window; if the permission is denied, or the
   command does not finish in time, the deck reports a retryable failure with
   an actionable message instead of silently reporting success. Permissions
   are tied to the code-signing identity. Releases signed with the same
   `StreamDeck Local Code Signing` certificate retain the grant across updates.
   If you first authorized an older ad-hoc build (through v0.4.30), reset the
   stale entry once as described below before granting the certificate-signed
   build.

### Creating keys on macOS

Every add-key option in the editor is macOS-aware when the connected server is
a Mac:

- **Script** defaults to a built-in `sh` script so it runs without extra tools.
  Python (`python3`) and PowerShell 7 (`pwsh`) remain selectable when installed;
  macOS `sh`/`bash` run natively (no Git Bash/WSL).
- **Hotkeys** show the Meta modifier as **Cmd**, and **Close window** uses
  **Cmd+W** instead of Alt+F4. Media/volume keys use Enigo's native macOS
  mappings (Media Stop maps to Play/Pause as noted below).
- **Open application** / **Installed apps** scan `/Applications`,
  `/System/Applications` and `~/Applications`, including nested folders such
  as `/System/Applications/Utilities` (three directory levels, without entering
  other app bundles or hidden/symlinked folders). `.app` bundles (including
  paths typed manually) are opened with `/usr/bin/open -a`; **Open website**
  also uses `/usr/bin/open`. App choices saved by v0.4.29 as
  `/usr/bin/open -a <bundle>` remain current in the picker.
- **Lock**, **Sleep**, **Brightness up/down**, **Log out**, **Restart** and
  **Shut down** run through `/usr/bin/osascript` (System Events) so they use the
  desktop session rather than requiring root. Saved actions that still target
  `pmset sleepnow` are translated to the same System Events sleep call.
- **User accounts** are Windows-only and are not shown for macOS servers.

The app bundle is self-contained: its default configuration is
`Contents/MacOS/server.toml` and its script root is `Contents/scripts`.
Runtime data (identity, TLS key, pairings, profiles, logs) is stored outside
the app at `~/Library/Application Support/StreamDeck`.

For a custom config, launch the CLI or app binary with
`--config /path/to/server.toml --data-dir /path/to/data`.

The server app and desktop client use a native macOS updater path:
`/usr/bin/curl` checks GitHub's public latest-release redirect and downloads the
universal DMG plus its `.dmg.sha256` sidecar; `/usr/bin/shasum` verifies the
DMG; `/usr/bin/hdiutil` verifies and mounts it; and `/usr/bin/ditto` stages the
app. A detached helper waits for the old app to exit, replaces the bundle, and
reopens it with `/usr/bin/open`. The server bundle keeps its existing
`server.toml` and `scripts` directory during an update. Internal errors are
reported in the app and server log. Windows continues to use PowerShell.

Releases from the certificate-signed macOS workflow (after v0.4.30) use one
persistent self-signed certificate, `StreamDeck Local Code Signing`, whose
SHA-1 fingerprint is `EA2D6EEE622A4668AF3691E773237E1EE7A613E5`. Their
designated requirement is:

```text
identifier "com.streamdeck.server" and certificate root = H"ea2d6eee622a4668af3691e773237e1ee7a613e5"
```

That requirement is stable across rebuilds, so an Accessibility grant given to
that identity survives later releases signed with the same certificate. The
certificate is self-signed and not notarized; Gatekeeper still requires the
first-launch **Open** confirmation. Releases through v0.4.30 were ad-hoc signed
and their permission was tied to the changing code hash. After updating from
such an older build, remove StreamDeck Server from the list and add it again,
or run `tccutil reset Accessibility com.streamdeck.server`, then relaunch and
enable it once. Replacing or rotating the certificate (changing its root)
likewise requires reauthorization.

The GitHub release workflow imports two repository secrets:
`MACOS_SIGNING_CERTIFICATE` (base64 PKCS#12) and
`MACOS_SIGNING_CERTIFICATE_PASSWORD`. The local install helper uses the same
identity from a local keychain. A push-to-main CI smoke job also imports the
secret and signs a probe binary; fork pull requests skip it because they cannot
read repository secrets. CI validates both slices, Info.plist, the bundle's
default config, the CLI `--check`, and the certificate-based designated
requirement; physical Mac runtime validation is still required for
Accessibility, Automation and input actions.

### Manual TCC validation checklist

These checks change macOS privacy state and are intentionally not part of
automated tests. Run them on a physical Mac with a fresh self-signed build:

1. Run a harmless app-authored Launch step: target `/usr/bin/osascript`, args
   `-e` and `tell application "System Events" to get name of first process`.
   Confirm the expected Automation prompt appears, then allow it and confirm
   the action succeeds.
2. Revoke Automation, retry, and confirm the deck names the missing permission
   instead of reporting success.
3. Revoke Accessibility, restart the server app, and confirm it opens the
   Accessibility pane automatically. Grant it, restart the app again, and
   verify input with a hotkey.
4. Leave a first-run permission prompt unanswered for more than 15 seconds.
   Confirm the step reports the retryable timeout and does not report success.
5. Verify a `.app` launch, including one in `/System/Applications/Utilities`,
   and a website launch. Save a key, press it, and confirm it launches.
6. Rebuild/update with the same certificate and confirm Accessibility and
   Automation grants remain effective. Separately test that an old ad-hoc
   install needs the documented reset/re-enable flow once.

Do not use Lock, Sleep, Log out, Restart or Shut down for this checklist until
you have saved all work and are ready for that system transition.

### Key mapping note

macOS has no distinct hardware **Media Stop** key code in Enigo's macOS
backend. On macOS the `MediaStop` binding is therefore sent as the closest
available media control, **Play/Pause**. All other mapped named keys (including
media next/previous, volume, function keys and numpad keys) use their native
macOS Enigo equivalents.
