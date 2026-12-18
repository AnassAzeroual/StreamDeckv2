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
