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

Because the build is unsigned/ad-hoc, the first launch needs **right-click →
Open**. If macOS still blocks it, open System Settings → Privacy & Security
and choose **Open Anyway**. Allow **Local Network** access for mDNS discovery.

## Server app

Download `StreamDeck-Server-App-<version>-macos-universal.dmg`, open it, and
drag **StreamDeck Server** to Applications. The same volume includes
**StreamDeck Server CLI** for Terminal/headless use.

First launch:

1. Right-click **StreamDeck Server** → **Open** (ad-hoc signed, not notarized).
2. Allow **Local Network** so phones can discover the server.
3. Allow **Accessibility** in System Settings → Privacy & Security →
   Accessibility, then restart the app. Without it, keyboard/mouse actions
   cannot be injected. The app reports the missing permission in its control
   center.
4. Allow **Automation / Apple Events** when macOS asks for app launches and
   system actions.

The app bundle is self-contained: its default configuration is
`Contents/MacOS/server.toml` and its script root is `Contents/scripts`.
Runtime data (identity, TLS key, pairings, profiles, logs) is stored outside
the app at `~/Library/Application Support/StreamDeck`.

For a custom config, launch the CLI or app binary with
`--config /path/to/server.toml --data-dir /path/to/data`.

The builds are ad-hoc signed, not Developer ID signed/notarized, so Gatekeeper
requires the first-launch **Open** confirmation. CI validates both slices,
the Info.plist, the bundle's default config, and the CLI `--check`; physical
Mac runtime validation is still recommended for Accessibility/input actions.

### Key mapping note

macOS has no distinct hardware **Media Stop** key code in Enigo's macOS
backend. On macOS the `MediaStop` binding is therefore sent as the closest
available media control, **Play/Pause**. All other mapped named keys (including
media next/previous, volume, function keys and numpad keys) use their native
macOS Enigo equivalents.
