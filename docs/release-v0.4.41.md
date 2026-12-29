# StreamDeck v0.4.41

Windows server port takeover.

- If the QUIC UDP port is already held by an old StreamDeck server process, the server now identifies the owner, stops it, and retries the bind automatically (Windows).
- Only the process owning the configured UDP port is considered, and only StreamDeck server executable names are stopped (`streamdeck-server.exe`, `streamdeck-server-app.exe`, `streamdeck-server-cli.exe`, or downloaded `streamDeckv2-server-*` assets). Elgato StreamDeck processes are never touched.
- If the port is held by another application (or stopping fails), nothing is killed; the error message now suggests closing the other server or changing `[network] port` in `server.toml`.
- All platforms rebuilt locally on the M5 Max; no other behavior changes.
