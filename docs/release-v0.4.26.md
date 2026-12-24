# StreamDeck v0.4.26

Fix: the server app installer now works for a **fresh Windows user profile**
(such as the KOCO account). Previously a first-time install failed before
creating any shortcuts or starting the app.

## Observed failure

On the KOCO account, double-clicking/running
`StreamDeck-Server-App-0.4.25-windows-x64.exe` (with or without elevation)
created no desktop icon and did not start the server. The installer's hidden
error log at `%TEMP%\StreamDeck-Server-Install-error.log` said:

```text
generated default config is invalid: invalid [[scripts]]/[[runner]]
configuration: invalid script root
\\?\C:\Users\KOCO.DESKTOP-VETEL28\AppData\Local\StreamDeck\scripts:
The system cannot find the file specified. (os error 2)
```

The KOCO profile had no `AppData\Local\StreamDeck\Server` or `scripts`
directory. The devtips profile already had an older install, so the same
installer worked there and hid the bug.

## Root cause

`install_impl()` generated the default config (which sets
`runner.script_root = "../scripts"`), then validated it **before** creating
`%LOCALAPPDATA%\StreamDeck\scripts`. Config validation canonicalizes the
script root, so it failed with "file not found" on every fresh profile.
Because the failure happened before `create_shortcuts()` and
`start_installed()`, there was no shortcut, no Installed-apps entry, and no
process to launch.

## Fix

- `create_install_dirs()` now creates the install base, `Server`, and
  `scripts` directories **before** generating/validating the config.
- A pre-created empty scripts directory no longer blocks
  `copy_configured_scripts()` from copying the scripts supplied by a source
  config.
- Added two installer regression tests:
  - fresh default config validates after the new directory setup;
  - source-configured scripts copy into the pre-created empty scripts root.

`streamdeck-server` installer tests: **4 passed**.

## Verification

With a brand-new isolated `LOCALAPPDATA` (no prior StreamDeck files), the
fixed release binary ran:

```text
StreamDeck-Server-App-0.4.26-windows-x64.exe --install --no-start
```

It exited **0**, generated the default config, installed the GUI app and CLI,
created the desktop/Start Menu/Startup shortcuts, and reported:

```text
Generated default config: ...\StreamDeck\Server\server.toml
Installed app: ...\StreamDeck\Server\streamdeck-server.exe
Installed CLI: ...\StreamDeck\Server\streamdeck-server-cli.exe
```

That is the same first-run path that failed in KOCO with v0.4.25. The devtips
shortcuts were restored after the isolated test. The probe was repeated with
the exact published v0.4.26 Server App asset (SHA-256 `025db01a…b3747`) and
also exited 0. The local devtips server was then updated to v0.4.26 with its
shortcuts pointing at the normal installed location.

## Assets

```text
8aeb8ef9fc4f0cbc66010010ed4cc06e5670a95ecb63c1b3012f1cadbe0ea8c8  StreamDeck-0.4.26-android.apk
7c6d4c26a51e85c0e2f2871afdad24c903714107a2b250aae566c417e0d577f9  StreamDeck-0.4.26-windows-x64-client.exe
70663d1d753ec75ccc9cd21a6d4fe274a30ffb8d71957276c8be8794ed1806a9  StreamDeck-Client-Setup-0.4.26-windows-x64.exe
15340e9c6bf332d55ea4a9205d4b7c78611dd436f8bb4f19f44e56e8f2cf3ea1  StreamDeck-Server-0.4.26-windows-x64.exe
025db01ade916d7223aa593bfa9781e3b0db0951b6241650589d4ea1477b3747  StreamDeck-Server-App-0.4.26-windows-x64.exe
```
