# StreamDeck v0.4.37

Windows client install & uninstall cleanup.

## Windows client uninstall support

- The one-click `streamDeckv2-client-windows-64-<version>.exe` now registers a per-user **Apps & Features** entry during self-install.
- Uninstall from **Settings → Apps → Installed apps → StreamDeck → Uninstall**, or run `streamdeck-client.exe --uninstall`.
- Uninstall stops the running client, removes the installed folder (`%LOCALAPPDATA%\StreamDeck\Client`), removes the Desktop and Start Menu `StreamDeck.lnk` shortcuts that point at it, and deletes the uninstall registry entry. User data outside the installed folder is left untouched.
- Auto-updates refresh the uninstall entry and `DisplayVersion`; a new client build also backfills the entry when started after an update.
- The separate `streamDeckv2-client-setup-windows-64-<version>.exe` NSIS asset is retired. There is now one Windows client download: the self-install executable (also the auto-update payload).

## Windows server files (unchanged)

Two server files remain because they serve different roles:

- `streamDeckv2-server-app-windows-64-<version>.exe` — native GUI server control center; double-click to self-install (`%LOCALAPPDATA%\StreamDeck\Server`), recommended for normal use.
- `streamDeckv2-server-windows-64-<version>.exe` — headless server CLI + installer; required alongside the server app for server installs/auto-updates and for advanced/headless use.

Other platforms are rebuilt at this version with no behavior changes. Tests: 190 Angular tests pass; Windows/macOS release builds and CI verify the new code.
