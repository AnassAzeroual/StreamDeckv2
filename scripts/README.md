# Scripts

This folder is the default `runner.script_root` for server-owned scripts
(`config/server.example.toml` sets `script_root = "../scripts"`). It starts
empty: you can add your own scripts here and reference them from `[[scripts]]`
in a server config.

Key actions you create in the app (inline Python/PowerShell/bash scripts,
hotkeys, text, websites, applications, waits, folders, switch-profile) are
stored in the shared deck state and run by the server — they do not need files
in this folder. The old demo scripts now live only in the server test fixture
(`apps/server/tests/fixtures/demo/scripts/examples/`) and are not installed or
advertised by a normal server.

## Fold-screens UI screenshot tour

`scripts/fold-screens.mjs` is the Android UI final-check script. It drives the
WebView through ADB/CDP, visits every page in portrait and landscape, rotates
the device, scrolls long pages and horizontal grids, and wipes/recreates
`fold-screens/` on every run. `fold-screens/manifest.json` lists each screen
with its page, orientation, scroll offsets and viewport.

```bash
node scripts/fold-screens.mjs                                   # all pages + both orientations on the S25
node scripts/fold-screens.mjs --page layout-manager --orientation landscape --no-scroll
node scripts/fold-screens.mjs --pages deck,settings,chooser --orientation portrait
node scripts/fold-screens.mjs --device emulator-5554 --server "macOS QA"
```

By default it targets the S25 by USB when present, otherwise `emulator-5554`;
network/IP devices such as the TV are refused. The release client exposes
WebView DevTools only while ADB debugging is enabled so the script can navigate
and screenshot on the real phone. See `--help` for all options.
