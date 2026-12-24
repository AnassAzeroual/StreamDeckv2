# StreamDeck v0.4.29

macOS ecosystem release: **universal client and server builds** for Apple
Silicon M1–M6 and Intel Macs.

## What's new

- **macOS Server app is now released:** `StreamDeck-Server-App-0.4.29-macos-universal.dmg`
  contains `StreamDeck Server.app` (native control center), the
  `StreamDeck Server CLI`, an Applications shortcut and quick-start notes.
- **Both apps are universal:** each executable contains an **arm64** slice for
  every Apple Silicon M-series chip (M1, M2, M3, M4, M5, M6) and an **x86_64**
  slice for Intel Macs. Minimum macOS is 11.0 Big Sur.
- The macOS workflow now builds the server GUI and CLI alongside the Tauri
  client, verifies both architectures with `lipo`, validates Info.plist and the
  bundled server config, and runs the CLI `--check`.
- Server `.app` includes a proper Info.plist, the server icon and a default
  `server.toml`; runtime data is kept in `~/Library/Application Support/StreamDeck`.
- Local Network, Apple Events and Accessibility requirements are documented
  in [docs/macos.md](macos.md).

## Install

1. Download **StreamDeck-0.4.29-macos-universal.dmg** (client) and/or
   **StreamDeck-Server-App-0.4.29-macos-universal.dmg** (server).
2. Drag the app to Applications.
3. First launch: right-click → **Open** (ad-hoc signed, not notarized).
4. Grant Local Network; for the server also grant Accessibility (required for
   input injection) and allow Apple Events when prompted.

The client and server are protocol v6 compatible with the matching Windows,
Android and macOS v0.4.29 builds.

## Verification

- macOS GitHub Actions (`release-macos.yml`) builds on `macos-latest`, creates
  both universal DMGs, verifies Info.plist (`plutil -lint`), CLI bundle config
  (`streamdeck-server --check`), codesign integrity and `lipo -archs` for both
  slices. Results are recorded on the workflow run linked from the release.
- Windows server/client + NSIS and Android APK: built and published as
  matching v0.4.29 assets.

The macOS artifacts are ad-hoc signed, not Developer ID signed/notarized;
physical Mac hardware validation of Accessibility/input actions remains
recommended.

