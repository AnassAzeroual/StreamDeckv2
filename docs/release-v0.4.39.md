# StreamDeck v0.4.39

Windows server packaging cleanup — one server download, one name.

## Windows server: single asset, no CLI file

- The Windows server is now published only as `streamDeckv2-server-windows-64-<version>.exe` — the native GUI server app (self-installing, with its own Apps & Features uninstall entry).
- The old `streamDeckv2-server-app-windows-64-…exe` name is retired; the separate headless CLI asset (`streamDeckv2-server-windows-64-…exe` in ≤v0.4.38) is retired too.
- The Windows workflow builds only the GUI server app and attaches it under that single name.
- The server-app Windows updater now downloads **only this exe**, verifies its SHA-256 against `SHA256SUMS.txt`, runs it with `--install` to update, then starts the installed server.

## ⚠️ One-time manual update for existing Windows server installs

- v0.4.38 and older Windows server apps still look for the old two-file names (`server-app` + CLI) when updating, so they cannot auto-update to v0.4.39.
- Download `streamDeckv2-server-windows-64-0.4.39.exe` and run it once. It installs over the existing server (`%LOCALAPPDATA%\StreamDeck\Server`), keeps config/data, and refreshes shortcuts.
- After that, future server updates use the single-asset updater.

Other platforms are rebuilt at this version with no behavior changes. macOS still bundles the server app + CLI in its one DMG.
