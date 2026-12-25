# StreamDeck v2 — Server Configuration, Actions, and Scripts

The server is configured by one TOML file. It owns everything executable:
actions, macro steps, script paths, arguments, environment, timeouts, and
preflight checks. The Android client only receives an action **catalog**
(IDs, names, icons, colors, feedback mode) and sends action IDs back.

A complete, validated server configuration lives at
[`config/server.example.toml`](../config/server.example.toml). It ships with
**no demo actions or scripts**: add your own `[[scripts]]`/`[[actions]]` below,
or create keys in the app (inline scripts, hotkeys, text, websites,
applications, waits, folders, switch-profile). The starter profile bundle at
[`config/profiles/starter.json`](../config/profiles/starter.json) contains three
empty 15/32/40 layout presets. The old demo scripts used by the automated tests
live only in `apps/server/tests/fixtures/demo/` and are never installed or
advertised by a normal server.
The wire protocol is specified in [protocol.md](./protocol.md).

---

## 1. CLI

```
streamdeck-server --config <path> [--data-dir <path>] [--check] [--log-level <level>]
  [--pairing pin|disabled] [--pairing-pin <six digits>]
  [--pairing-approval console|auto]
  [--list-paired] [--unpair <client-uuid|all>]
  [--import-profiles <path>] [--install] [--no-start]
  [--uninstall] [--purge-data]
```

| Flag | Default | Meaning |
|---|---|---|
| `--config` | `config/server.toml` | Server config file. Relative paths in the config resolve against this file's directory. Not loaded by `--list-paired`/`--unpair`. |
| `--data-dir` | OS app-data dir (`ProjectDirs`), overridable via `STREAMDECK_DATA_DIR` | Server identity, TLS cert/key, paired clients, logs. |
| `--check` | off | Load, validate, and print a summary (identity, port, action/script counts, resolved interpreters, preflight warnings) then exit 0/2 or 1 without opening sockets, creating the data dir, or advertising. Useful in CI. Applies pairing overrides. |
| `--log-level` | config `logging.level` / `RUST_LOG` | `error`, `warn`, `info`, `debug`, `trace`. |
| `--pairing` | config | Override `security.pairing` for this run: `pin` or `disabled`. `disabled` = no PIN required (trusted LAN only). |
| `--pairing-pin` | config | Use a fixed six-digit PIN for this run. Implies `--pairing pin`, overrides `[security].pairing_pin`, never rotates or expires, and is printed at startup. |
| `--pairing-approval` | config | Override approval for this run: `console` or `auto`. |
| `--list-paired` | — | List paired clients in the data directory and exit; offline, no config needed. |
| `--unpair <CLIENT>` | — | Remove one client by UUID or `all` for every client, then exit. Offline; stop a running server first and restart it afterwards. |
| `--import-profiles <PATH>` | — | Replace the server's shared deck (profiles + app-authored custom actions/inline source) from a `ProfileBundle` JSON export, then exit. Offline; stop the server first and restart afterwards (custom actions compile at startup). |
| `--install` | off | Windows: install for the current user (see below). No config file is required — a clean default is generated when `--config` is missing. |
| `--no-start` | off | With `--install`: do not start the installed server now. |
| `--uninstall` | off | Windows: remove shortcuts, Installed-apps entry and program files; stops the installed server first. Data/scripts are kept. |
| `--purge-data` | off | With `--uninstall`: also delete installed data and scripts. |

Common pairing setups:

```powershell
# Random rotating PIN (default): read the PIN from the server console.
.\streamdeck-server.exe --config config\server.example.toml

# Fixed PIN you choose: enter 246810 on the phone; re-use it whenever you remove and re-pair.
.\streamdeck-server.exe --config config\server.example.toml --pairing-pin 246810

# No PIN required (trusted/isolated LAN only): clients connect without pairing.
.\streamdeck-server.exe --config config\server.example.toml --pairing disabled

# Unattended: no PC approval prompt once the PIN matches.
.\streamdeck-server.exe --config config\server.example.toml --pairing-pin 246810 --pairing-approval auto

# Remove all paired clients (stop the server first), then start it again.
.\streamdeck-server.exe --data-dir .streamdeck-data --list-paired
.\streamdeck-server.exe --data-dir .streamdeck-data --unpair all

# Migrate/restore shared profiles from a client export (stop the server first).
.\streamdeck-server.exe --data-dir .streamdeck-data --import-profiles .\streamdeck-profiles.json
```

Startup behavior:

- Validates config, actions, scripts, script root, and action references before
  binding any socket. Structural errors are fatal with a path/field-pointed
  message.
- Loads/creates `identity.json` and TLS identity; loads pairings and shared
  profiles (`shared_profiles.json`); generates/prints the current pairing PIN
  (unless pairing is disabled), identity name, server ID, certificate
  fingerprint prefix, LAN address(es), UDP port, profile count/revision, and
  mDNS service.
- Binds QUIC, starts mDNS, and runs until Ctrl-C/SIGTERM.
- Runtime preconditions (script files, env vars, interpreters) are re-checked
  immediately before each run, not just at startup; `--check` reports static
  problems as warnings where appropriate.

Exit codes: `0` success, `2` config/validation failure, `1` runtime/startup
failure. Errors go to stderr and the log file.

### Data directory

Default: OS application-data directory for `StreamDeck` resolved by the
`directories` crate — on Windows `%APPDATA%\StreamDeck\data`; on macOS/Linux the
corresponding app-data path (e.g. under `~/Library/Application Support` /
`~/.local/share`). Override with `--data-dir` or `STREAMDECK_DATA_DIR`.

```
<data>/
  identity.json          # {"server_id":"<uuid>"} — created once, stable
  tls/cert.der           # self-signed certificate (DER)
  tls/key.der            # PKCS#8 private key (DER; user-only permissions where supported)
  tls/identity.txt       # server ID + cert fingerprint metadata (detects mismatch)
  paired_clients.json    # [{client_id, name, token_sha256, paired_at_ms}]
  shared_profiles.json   # {revision, active_profile_id, profiles, custom_actions} — synced to clients
  custom_scripts/        # managed inline script files materialized from custom actions (do not edit)
  logs/server.log        # append-only structured log (if file logging enabled)
  logs/scripts/<run>.log # per-run captured stdout/stderr + metadata
```

Never copy `tls/key.der` or `paired_clients.json` into the repository. Back them
up to avoid re-pairing if you move the server to another machine.

### Windows installation and auto-start

`--install` turns the portable server executable into a per-user Windows app
that is searchable and starts automatically at sign-in. It needs no admin
rights and does not install a Windows service (input injection must run in the
signed-in desktop session).

```powershell
# Fresh install from the downloaded exe; generates a clean default config.
.\StreamDeck-Server-0.1.0-windows-x64.exe --install

# Or migrate an existing config/data/scripts setup (identity, TLS, pairings and
# profiles are preserved because the data directory is copied as-is).
.\StreamDeck-Server-0.1.0-windows-x64.exe --install --config config\server2.local.toml --data-dir .streamdeck-device2

# Double-click helper shipped in the release (finds the server exe next to it):
.\Install-StreamDeck-Server.cmd
```

Layout under `%LOCALAPPDATA%\StreamDeck`:

| Path | Contents |
|---|---|
| `Server\streamdeck-server.exe` | Installed server executable. |
| `Server\server.toml` | Installed configuration (copied, or generated clean default). |
| `data\` | Installed data: `identity.json`, `tls\`, `paired_clients.json`, `shared_profiles.json`, `custom_scripts\`, `logs\`, `console\`. |
| `scripts\` | Script root for the default `../scripts` relative path. |

Behavior:

- **Shortcuts:** `StreamDeck Server` is created in the Start Menu (searchable),
  on the Desktop, and in the current user's Startup folder. The Startup shortcut
  has WindowStyle *Minimized* (7), so at sign-in the server runs minimized in
  the taskbar; open it from the taskbar or Start Menu to see the pairing PIN and
  logs. The Start Menu/Desktop shortcuts open a normal console window.
- **Client UI shortcuts:** the server installer does **not** install the Tauri
  client UI. Install it separately with
  `powershell -ExecutionPolicy Bypass -File tools\install-windows-client.ps1`
  (or `tools\Install-StreamDeck-Client.cmd`): it copies the client to
  `%LOCALAPPDATA%\StreamDeck\Client\streamdeck-client.exe` and creates
  **StreamDeck** Desktop and Start Menu shortcuts. The UI is not auto-started at
  sign-in; copy the **StreamDeck** shortcut to Startup if you want that.
- **Installed apps:** registers
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckServer`
  (DisplayName `StreamDeck Server`, UninstallString `<exe> --uninstall`) so
  Windows Settings → Apps lists it and can uninstall it.
- **Start now:** after installing, the server is launched minimized unless
  `--no-start` is passed. If `--install` is run from the installed exe while it
  is running, it is not started twice. If it is run from a fresh download while
  an installed server is running, the old instance is stopped, the exe replaced
  and the new build started (config/data are kept).
- **Data migration:** `--data-dir` + `--config` are read from the invocation
  directory and copied only when the installed config/data do not exist yet.
  Re-running `--install` updates the program and shortcuts but **keeps** an
  existing installed `server.toml`, `data\` and `scripts\` (so user changes are
  not overwritten). `data\` includes the server identity, TLS key, pairings and
  shared profiles, so clients reconnect without re-pairing.
- **Scripts:** for a freshly installed config, a relative
  `runner.script_root` (the shipped `../scripts`) is copied next to the install.
  Preflight `file_exists` paths outside that directory are not migrated.
- **Stop:** close the server console, or `Stop-Process -Name streamdeck-server`.
- **Uninstall:** `Installed apps → StreamDeck Server`, or
  `"%LOCALAPPDATA%\StreamDeck\Server\streamdeck-server.exe" --uninstall`.
  Shortcuts, registry entry and program files are removed; `data\` and
  `scripts\` are kept unless `--purge-data` is passed. Uninstall stops the
  installed server first. When invoked from the installed exe itself, a hidden
  helper finishes removing the program files after it exits.
- **Firewall:** allow UDP 41920/41921 (QUIC) and 5353 (mDNS) on Private networks
  if Windows Firewall prompts; per-user install does not add firewall rules.
- **Portable/other OS:** `--install`/`--uninstall` are Windows-only; on
  Linux/macOS run the server directly or use a user service/LaunchAgent.

---

## 2. Top-level schema

```toml
[identity]
name = "Streaming Rig"                 # required, 1–48 chars, trimmed, no control chars
# The connected client can rename the PC live from Switch PC → Rename PC
# (protocol v7): the server rewrites only this `name` value, preserving the rest
# of the file and its comments, re-registers mDNS, and broadcasts the change.
# Pairings, server ID and the TLS certificate are unchanged.

[network]
bind = "0.0.0.0"                       # default; wildcard survives IP changes
port = 41920                           # default; UDP/QUIC + mDNS SRV
max_connections = 16                   # default; authenticated + unauthenticated
keepalive_secs = 5                     # QUIC keepalive
idle_timeout_secs = 15                 # QUIC idle timeout

[discovery]
enabled = true                         # default; advertise via mDNS
host_ttl_secs = 60                     # SRV/A/AAAA TTL
other_ttl_secs = 300                   # PTR/TXT TTL

[security]
pairing = "pin"                        # "pin" (default) | "disabled" (no PIN; trusted LAN only)
# pairing_pin = "246810"               # optional fixed PIN (reusable; never rotates); remove for random PIN
pairing_approval = "console"           # "console" (default) | "auto"
pairing_pin_ttl_secs = 120             # random-PIN rotation interval; fixed-PIN wrong-attempt lockout
max_pairing_attempts = 5               # wrong PIN attempts per code (or per fixed-PIN lockout window)
pairing_approval_timeout_secs = 60     # console prompt timeout
dedupe_ttl_secs = 300                  # RequestId idempotency cache TTL

[runner]
# Relative to the config file's directory (or absolute). The checked-in example
# lives at config/server.example.toml, so it uses "../scripts" to reach the
# repository's scripts/ directory.
script_root = "../scripts"
max_output_bytes = 8192                # per stream (stdout and stderr separately)
default_timeout_ms = 30000
max_timeout_ms = 120000
max_parallel_scripts = 4
# Optional interpreter overrides (any subset). Omit for OS defaults.
# [runner.interpreters.python]
# program = "py"
# args = ["-3"]

[logging]
level = "info"                         # error|warn|info|debug|trace
file = true                            # append-only server log at <data>/logs/server.log
script_logs = true                     # write per-run stdout/stderr captures

[[scripts]]
# see §5

[[actions]]
# see §4
```

Rules:

- **Unknown fields are rejected** at every level (`deny_unknown_fields`) to catch
  typos early. The example file lists every valid field.
- `[identity] name` is required. The server UUID is generated/persisted, not
  configured in v1.
- `[network] bind` must be a local IP; wildcard `0.0.0.0` is recommended. Use a
  distinct `port` for each server instance on one PC.
- `[discovery] enabled = false` skips mDNS (direct-address clients only); the
  server still starts. Discovery failure at runtime is logged and does not kill
  the server.
- Pairing `disabled` accepts `Hello` without token from any client on the LAN. Use
  only on isolated, trusted networks; it is explicit and shown in mDNS `pair=disabled`.
  No PIN is printed or required, and no token is issued.
- `pairing_pin` (or `--pairing-pin`) selects an operator-chosen **fixed** six-digit
  PIN: it is printed on the startup console, never rotates or expires, and can be
  reused to re-pair after removing a pairing. `pairing_pin_ttl_secs` then becomes
  the wrong-attempt lockout window; after `max_pairing_attempts` failures the PIN
  is locked for that duration (attempts reset after the lockout). A fixed PIN
  cannot be combined with `pairing = "disabled"`; validation fails fast.
- Without a fixed PIN, the PIN is random: it rotates every `pairing_pin_ttl_secs`,
  after a successful pairing, and after `max_pairing_attempts` failures. PINs are
  shown on the console only and never written to mDNS, logs, or files.
- `pairing_approval = "console"` prompts the operator for each pairing; `"auto"`
  issues a token as soon as the PIN matches. Both require the current PIN.
- Removing a pairing: on the client, open **Switch PC → Remove pairing** (clears the
  saved fingerprint/token and disconnects; tap the PC again to re-pair). On the
  server, use `--list-paired` / `--unpair <uuid|all>` offline with the server
  stopped, then start it again. A removed client's next `Hello` gets
  `AuthRequired`, so it is prompted for the PIN (or connects directly if open
  access is enabled). Server-side removal revokes the token; the client keeps its
  stale token until the server rejects it or the user removes the pairing.
- A fixed PIN is a convenience for home/lab setups; anyone who learns it can pair
  while the server runs (subject to approval and lockout). Prefer the random PIN
  on shared networks, and keep `pairing_approval = "console"` unless the LAN is
  trusted.
- Unauthenticated connections have 10 s to send `Hello`; after `AuthRequired` the
  server keeps the connection open for an interactive pairing window of
  `max(180 s, pairing_pin_ttl_secs + pairing_approval_timeout_secs + 30 s)`
  (default 210 s) so PIN entry and PC approval fit. `Pair` itself can wait up to
  the approval timeout (60 s default).
- `max_output_bytes` bounds captured stdout and stderr **per stream**; output past
  the cap is drained and discarded (truncation recorded). Raise it for verbose
  scripts; logs remain bounded.
- `max_parallel_scripts` is a global semaphore across actions; per-action
  concurrency is separate.

### Defaults for omitted optional fields

| Field | Default |
|---|---|
| `network.bind` | `0.0.0.0` |
| `network.port` | `41920` |
| `network.max_connections` | `16` |
| `network.keepalive_secs` | `5` |
| `network.idle_timeout_secs` | `15` |
| `discovery.enabled` | `true` |
| `discovery.host_ttl_secs` | `60` |
| `discovery.other_ttl_secs` | `300` |
| `security.pairing` | `pin` |
| `security.pairing_pin` | unset (random rotating PIN) |
| `security.pairing_approval` | `console` |
| `security.pairing_pin_ttl_secs` | `120` |
| `security.max_pairing_attempts` | `5` |
| `security.pairing_approval_timeout_secs` | `60` |
| `security.dedupe_ttl_secs` | `300` |
| `runner.script_root` | `scripts` (relative to config dir; sample uses `../scripts`) |
| `runner.max_output_bytes` | `8192` |
| `runner.default_timeout_ms` | `30000` |
| `runner.max_timeout_ms` | `120000` |
| `runner.max_parallel_scripts` | `4` |
| `logging.level` | `info` |
| `logging.file` | `false` by default; the example enables the append-only `<data>/logs/server.log` (no built-in rotation in v1; rotate externally/logrotate) |
| `logging.script_logs` | `true` (per-run captures under `<data>/logs/scripts/`) |

---

## 3. Actions

An action is one thing a button can trigger. It is a validated, non-empty,
ordered sequence of steps. Multi-action chaining is expressed directly as
multiple steps; there is no remote code and no client-supplied parameter.

```toml
[[actions]]
id = "obs.record.toggle"             # required, unique, [a-z0-9._-], boundaries alnum
name = "Record"                      # required catalog name (1–48 chars)
description = "Toggle OBS recording" # optional (<= 160 chars, no control chars)
icon = "record"                      # optional; IconName kebab-case, default "command"
color = "#ef4444"                    # optional; #rrggbb override
feedback = "toggle"                  # "momentary" (default) | "toggle"
initial_active = false               # optional; only allowed for feedback="toggle"
concurrency = "drop"                 # "drop" (default) | "queue" | "cancel_previous" | "parallel"
repeat_after_ms = 60000              # optional; repeat after 60 s until stopped
enabled = true                       # optional; default true

[[actions.steps]]
type = "script"
script = "obs_record_toggle"         # must reference a [[scripts]] id
delay_ms = 500                       # optional delay after this step

[[actions.steps]]
type = "wait"
ms = 250

[[actions.steps]]
type = "macro"
ops = [
  { type = "key_tap", key = "ctrl+c", delay_ms = 50 },
  { type = "text", text = "Copied from StreamDeck" },
]
delay_ms = 0
```

### 3.1 Fields

| Field | Rules |
|---|---|
| `id` | `ActionId`: 1–64 chars, lowercase ASCII alnum plus `.` `_` `-`, first/last alphanumeric. Globally unique. This is the only action value clients see. |
| `name` | Catalog display name; 1–48 chars, trimmed, no control chars. |
| `description` | Optional; max 160 chars, no control chars, shown in binding picker. |
| `icon` | Optional `IconName`; see [protocol.md §7.2](./protocol.md#72-profile). Default `command`. |
| `color` | Optional `#rrggbb`; default derived from profile accent/theme. |
| `feedback` | `momentary`: flash only, `active` stays false. `toggle`: flip `active` after a fully successful run; persistent illumination. Default `momentary`. |
| `initial_active` | Initial toggle state; default `false`. Rejected when `feedback = "momentary"`. In-memory; resets on restart. |
| `concurrency` | Per-action admission policy; see below. `parallel` is rejected with `feedback = "toggle"`. |
| `repeat_after_ms` | Optional integer ≥100. After the steps finish, wait this long with a countdown, then run again. Requires momentary feedback and `drop` concurrency. Pressing the action again while active stops it. |
| `enabled` | Default `true`; disabled actions appear in the catalog (for bind pickers) but execute returns `action_disabled`. |
| `steps` | Non-empty; max 32 steps; validated recursively (all or nothing). |

### 3.2 Steps

`[[actions.steps]]` uses a `type` tag:

| `type` | Fields | Behavior |
|---|---|---|
| `script` | `script` (required `ScriptId`), `delay_ms` (optional; **no upper cap**) | Run the referenced server-side script (preflight → spawn → bounded capture → outcome). |
| `macro` | `ops` (required non-empty, 1–128 typed macro operations), `delay_ms` (optional; **no upper cap**) | Send the whole batch to the input worker atomically, then optionally wait. Macro **operation** delays still obey `streamdeck-input`'s 60 s / 10 min bounds. |
| `wait` | `ms` (required; **no upper cap**) | Sleep, cancellation-aware. No `delay_ms` on wait. |
| `open_url` | `url` (http/https, ≤2048), optional `delay_ms` | Open in the OS default browser (v3; also used by app-authored actions). |
| `launch` | `target` (≤512), optional `args` (≤16×512), optional `delay_ms` | Spawn an application/file directly (no shell); it keeps running independently (v3). |
| `switch_profile` | `profile_id` (must exist in shared profiles), optional `delay_ms` | Switch the shared active profile; every connected client follows (v3). |

Step delays are measured **after** the step completes (or after the wait).
`delay_ms` on non-wait steps is capped at 60,000 ms; `wait.ms` at 600,000 ms;
total declared delay across an action is capped at 600,000 ms. A single macro
batch is additionally capped at 128 operations and 600,000 ms of operation delays
by `streamdeck-input`. Execution is fail-fast: a failed/cancelled step skips all
remaining steps. There is no nested action reference in v1, which keeps
termination and cancellation bounded and prevents cycles.

### 3.3 Feedback and state semantics

- `momentary`: press → running, finish → success/error flash; `active` stays false.
- `toggle`: press → running; on full success, `active` flips exactly once; on
  failure/cancel, `active` is unchanged.
- `active` is server state keyed by action ID, so every connected client sees the
  same illumination. It is initialized from `initial_active` at start.
- Toggle state is inferred from configured feedback, not read back from OBS or the
  OS. If the underlying app changes state independently, the indicator can be
  stale; a script-controlled state hook is a future extension.
- `running` is true while any run is active. For `parallel`, it remains true until
  the last run completes; each run emits its own `ExecutionFinished`.

### 3.4 Concurrency policies

| Value | Admission behavior | Notes |
|---|---|---|
| `drop` | If any run is active, a new request returns `action_busy` | Default; prevents double-fire. A duplicate `RequestId` is still deduplicated first. |
| `queue` | If a run is active, accept one pending request; further requests return `queue_full` | Queue depth 1. The queued run starts after the active one finishes; if the active run is cancelled/fails, the queued run still runs unless server shutdown cancels it. |
| `cancel_previous` | Cancel the active run's token, wait for cleanup, then start the new run | Previous run emits `execution_finished` with `cancelled`. |
| `parallel` | Start immediately alongside active runs | Each run has its own `RunId` and outcome; no toggle feedback. |

### 3.5 Macro operations

`macro.ops` is a typed DSL (validated by `streamdeck-input` at config load, not
sent over the network). Every operation accepts optional `delay_ms` (0–60000)
executed after the operation. A macro batch executes atomically on the input
worker, so chords from different actions cannot interleave. Key/button holds must
be balanced: every `key_down`/`mouse_down` needs a matching `key_up`/`mouse_up`,
and a tap/click may not target something already held. Invalid macros fail config
validation.

| `type` | Fields | Meaning |
|---|---|---|
| `key_tap` | `key` (chord string) | Press modifiers, click key, release modifiers (reverse order). |
| `key_down` | `key` (key or modifier) | Press and hold. |
| `key_up` | `key` | Release. |
| `text` | `text` | Enter literal text via the keyboard; 1–4096 characters, no NUL; not for shortcuts. |
| `mouse_move_abs` | `x`, `y` (i32, ±1,000,000) | Move to absolute screen coordinates (main display origin; enigo limitation). |
| `mouse_move_rel` | `dx`, `dy` (i32, ±1,000,000) | Relative movement. |
| `mouse_click` / `mouse_down` / `mouse_up` | `button` = `left` \| `middle` \| `right` \| `back` \| `forward` | Mouse button click/press/release. |
| `scroll` | `dx`, `dy` (i32, ±1,000) | Scroll; vertical (`dy`) then horizontal (`dx`) when both are non-zero. |

Key syntax:

- Chords join modifiers and one key with `+`, e.g. `ctrl+shift+s`, `alt+tab`,
  `meta+space`, `ctrl+plus` (use names; a literal `+` is not a key token).
- Modifier aliases: `ctrl`/`control`, `shift`, `alt`/`option`,
  `meta`/`super`/`win`/`windows`/`cmd`/`command`. Canonical press order is ctrl,
  shift, alt, meta.
- Key names are case-insensitive and ignore `_`, `-` and whitespace: single
  letters `a`–`z` and digits `0`–`9`; `enter`/`return`, `escape`/`esc`, `tab`,
  `space`, `backspace`, `delete`/`del`, `home`, `end`, `pageup`/`pgup`,
  `pagedown`/`pgdn`, arrows (`up`/`down`/`left`/`right` or `arrowup`…),
  `f1`–`f20`, `volumeup`/`volup`, `volumedown`/`voldown`,
  `volumemute`/`mute`, `medianext`/`nexttrack`, `mediaprev`/`prevtrack`,
  `mediaplaypause`/`playpause`, `mediastop`, `numpad0`–`numpad9` (or
  `num0`–`num9`), `numpadadd`/`numpadplus`, `numpadsubtract`/`numpadminus`,
  `numpadmultiply`/`numpadstar`, `numpaddivide`/`numpadslash`,
  `numpaddecimal`/`numpadperiod`, and punctuation names `plus`, `minus`,
  `equals`, `comma`, `period`/`dot`, `slash`, `backslash`, `semicolon`,
  `apostrophe`/`quote`, `backtick`/`grave`, `bracketleft`, `bracketright`.
- Modifiers: `ctrl+c`, `shift+tab`; holding a modifier uses `key_down`/`key_up`
  with `key = "ctrl"` etc.
- Unsupported key names are rejected at config load (strong typing; no arbitrary
  keycodes). Platform-dependent keys are intentionally excluded; text uses
  `Unicode` under the hood.

Macro timing is best-effort (OS scheduling and enigo delays apply). On Linux X11
the default per-key delay is 12 ms; see platform caveats in
[research/input-and-scripts.md](./research/input-and-scripts.md).

---

## 4. Scripts

Scripts are declared once and referenced by actions. This keeps paths and
arguments out of actions and allows reuse.

```toml
[[scripts]]
id = "my_script"                       # required, unique ScriptId
display_name = "My Script"             # optional, for diagnostics/--check
runner = "python"                      # "python" | "sh" | "bash" | "pwsh" | "powershell"
path = "my_script.py"                  # relative to runner.script_root; no absolute/traversal
args = ["--from-streamdeck"]           # fixed argv, never from the client
timeout_ms = 10000                     # optional; within [min, max] runner bounds
env = { MY_SETTING = "1" }             # optional environment overrides
# cwd defaults to the script's parent directory; stdin is null

[[scripts.preflight]]
kind = "file_exists"
path = "../scripts/my_script.py"       # relative to config file directory

[[scripts.preflight]]
kind = "env_set"
name = "MY_SETTING"

[[scripts.preflight]]
kind = "command_available"
command = "python"

[[scripts.preflight]]
kind = "platform"
one_of = ["windows", "linux", "macos"]

[[scripts.preflight]]
kind = "hostname"
one_of = ["DESKTOP-ABC"]
```

### 4.1 Script fields

| Field | Rules |
|---|---|
| `id` | Validated identifier (`[a-z0-9._-]`, 1–64, alnum boundaries), unique. |
| `display_name` | Optional display/diagnostic name; not sent to clients. |
| `runner` | `python`, `sh`, `bash`, `pwsh`, or `powershell`; selects argv construction and interpreter resolution. |
| `path` | Relative to `runner.script_root`; absolute paths, `..`, root/prefix components and escapes are rejected at load and by canonicalization before launch. Must resolve to a regular file. |
| `args` | Array of strings; passed directly as argv, never through a shell. No client influence. |
| `timeout_ms` | Optional; default `runner.default_timeout_ms`; must be non-zero and at most `runner.max_timeout_ms`. Exceeding it tree-kills the process and reports failure. |
| `env` | Optional map of environment overrides; inherited environment is kept. Scripts receive `STREAMDECK_RUN_ID`, `STREAMDECK_ACTION_ID`, `STREAMDECK_REQUEST_ID` for correlation and self-dedupe. |
| `preflight` | Optional ordered list of user checks (below); all must pass immediately before spawn. |
| `cwd` | Not configurable in v1: script's parent directory under the root. Avoids accidental working-directory confusion. |

Startup validation checks duplicate IDs, lexical root containment, path shape,
timeout bounds, PowerShell extension rules, env name/value sanity, and that every
action's script reference exists. `--check` also reports missing files and
unresolvable interpreters as warnings/errors without executing anything.

### 4.2 Runners and interpreter resolution

| `runner` | Default (Windows) | Default (Unix) | Argv |
|---|---|---|---|
| `python` | `py -3`, then `python`, then `python3` | `python3`, then `python` | `<interp> [override args] -u <script> [args...]` |
| `sh` | only if available (`sh`) | `sh` | `<interp> [override args] <script> [args...]` |
| `bash` | only if available (`bash`) | `bash` | `<interp> [override args] <script> [args...]` |
| `pwsh` | `pwsh` (if installed) | `pwsh` | `pwsh -NoLogo -NoProfile -NonInteractive [-ExecutionPolicy Bypass on Windows] -File <script> [args...]` |
| `powershell` | `powershell.exe`, then `pwsh` | `pwsh` (if installed) | `powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <script> [args...]` |

- Overrides: `[runner.interpreters.<kind>] program = "..."`, `args = [...]` (for
  example a virtualenv Python or `pwsh`). An override replaces the default chain.
- Interpreters are resolved with `which::which_global` (not the script directory)
  and checked at run time; missing/unresolvable interpreters fail the step with a
  clear preflight-style message. `command_available` checks and startup checks use
  the same resolution.
- PowerShell `-File` is always last; script args follow. Scripts must use explicit
  `exit N` when they need a non-zero status (PowerShell does not automatically
  propagate native command exit codes). On Windows, `powershell`/`pwsh -File`
  require a `.ps1` path; config validation enforces this.
- `sh`/`bash` on Windows require Git Bash/WSL or another provided shell; prefer
  `powershell`/`pwsh` there. A "shell" requirement is met by `sh`/`bash` (Unix) and
  `cmd`-independent scripts can be run via PowerShell; `cmd.exe` batch files are
  not a supported runner in v1.
- The server reports the languages whose interpreter currently resolves in
  `ServerInfo.available_script_languages`. The key editor marks unavailable
  choices "(not installed)" and disables them; new script steps choose an
  installed language by default. Older servers omit the field, so their
  clients keep the legacy list of all languages.
- Scripts are foreground processes. A script that starts a long-lived daemon keeps
  the run alive until timeout; run daemons outside the runner.

### 4.3 Preflight checks

All checks are evaluated immediately before launch, in declared order. Failure
returns `ExecutionOutcome::Failed` with a bounded message and starts nothing.
Declared order applies after implicit checks (containment/file, interpreter,
PowerShell extension).

| `kind` | Fields | Passes when |
|---|---|---|
| `file_exists` | `path` (relative to config file directory, or absolute) | Path exists and is a regular file. Relative paths are resolved against the config directory. |
| `env_set` | `name` | Environment variable exists and is non-empty in the inherited process environment or in the script's configured `env` overrides. |
| `command_available` | `command` | Resolves via `which_global` or is an existing executable path. |
| `platform` | `one_of` = array of `windows`, `linux`, `macos` | Current OS is included. |
| `hostname` | `one_of` = array of strings | Current hostname matches case-insensitively. |

`file_exists` checks are for prerequisites outside the script root (credentials,
config files). The script file itself is always implicitly checked for containment
and existence. Preflight checks are configuration, not a security sandbox; use
filesystem permissions for boundaries.

### 4.4 Execution and logging

- stdin = null. stdout/stderr are drained concurrently and bounded (see
  `max_output_bytes`), so a chatty child cannot deadlock on a full pipe.
- Windows: Job Object + `CREATE_NO_WINDOW` + kill-on-drop; Unix: process group +
  kill-on-drop. Timeout/cancel uses `start_kill` on the tree and a bounded wait
  (5 s grace); escaping descendants are an OS-level limitation.
- Outcome mapping: exit code 0 → success; non-zero/timeout/spawn/preflight failure
  → failed with a short server-authored message (e.g. `script 'x' exited with code
  1`, `timed out after 15000 ms`, `preflight failed: env OBS_WS_PASSWORD is not
  set`); cancellation → `Cancelled`.
- Captured output is attached to the run log (`logs/scripts/<run>.log`) with
  metadata and is available in server logs at debug level. The full output is
  **not** sent to clients. `ExecutionOutcome::Failed.message` is bounded and
  sanitized; stdout/stderr details remain on the PC.
- A global semaphore (`max_parallel_scripts`) limits concurrent script runs; a
  script waiting for a permit is still cancellable and counts toward its timeout
  only once started (implementation detail; see engine docs).
- Run context environment variables are set for correlation:
  `STREAMDECK_RUN_ID`, `STREAMDECK_ACTION_ID`, `STREAMDECK_REQUEST_ID`. Scripts can
  use them to make non-idempotent side effects idempotent (e.g. a lock file keyed
  by request ID) because server-side dedupe is in memory only.

---

## 5. Session, pairing, and state settings

- Pairing code: six digits, console-only. By default it is random and rotates
  every `pairing_pin_ttl_secs` (default 120 s), after successful pairing, and
  after `max_pairing_attempts` failures. A client with an expired code gets
  `pairing_failed`; the operator reads the new code and retries. With a fixed
  `pairing_pin`, the code never rotates; wrong attempts reduce the attempt budget
  and then lock the PIN for `pairing_pin_ttl_secs` (default 120 s), while the
  correct PIN is refused during the lockout.
- Removing a pairing / reconnecting:
  - **Client:** in **Switch PC**, choose **Remove pairing** on the card and confirm.
    The client clears the stored fingerprint and token and disconnects. Tapping the
    PC again opens the PIN screen (or connects directly when the PC advertises
    `pair=disabled`).
  - **Server:** stop the server, run `--unpair <client-uuid|all> --data-dir <dir>`
    (optionally `--list-paired` first), then start the server again. The client's
    next `Hello` with the old token receives `AuthRequired` and the app shows the
    pairing screen on reconnect. A running server keeps pairings in memory, so an
    offline unpair does not affect it until a restart; the CLI prints this reminder.
  - Removing a pairing does **not** change the server identity (UUID, certificate)
    or profiles; re-pairing with the same client ID replaces the old token hash.
- Console approval: when `pairing_approval = "console"`, the server prints the
  pairing request details (client name, platform, app version, client ID prefix)
  and waits up to `pairing_approval_timeout_secs` for `y`/`yes`; anything else or
  timeout denies. In `"auto"`, a valid PIN issues a token immediately. Only one
  pending approval at a time; additional requests fail/queue with a clear error.
- Tokens: 256-bit random, base64url; sent once in `PairAccepted` over pinned TLS;
  stored server-side as SHA-256 hash with client metadata; constant-time compare.
  Client ID comes from the client but is bound to the token; a client can present
  a new random ID only by pairing again.
- Dedupe: `(ClientId, RequestId)` cached for `dedupe_ttl_secs`; bounded (e.g. 1024
  entries) with oldest eviction. Applies only to `Execute`. Duplicate returns the
  original `RunId` and `disposition = duplicate`; no new events.
- Pairing disabled: `Hello` without token is accepted and no token is issued;
  mDNS advertises `pair=disabled`; no PIN is printed. Do not use on shared
  networks.
- See [protocol.md §6](./protocol.md#6-pairing-and-authentication-details) for the
  exact flow and security notes.

---

## 6. Profiles, custom actions, and inline scripts

The **shared deck** is per server instance (current protocol v7; profiles v2 +
custom actions v3 + countdowns v4 + folder actions v5 + live PC rename v6 +
repeat actions v7): the server owns
`<data>/shared_profiles.json` (revision + active profile + profiles +
custom actions) and syncs every accepted change to all clients in real time.
Windows and Android connected to the same server therefore show the same keys,
custom actions, and active profile.

- **Profiles** remain layout/labels/icon/color and `ActionId` bindings.
- **Custom actions** are authored in the app: inline scripts and typed steps
  (hotkey, text, open website, open application/file, wait, switch profile;
  multi-action = multiple steps). They are stored in the shared state, compiled
  into the action catalog at runtime, and synced live. No `server.toml` edit or
  external script file is needed; the editor writes code and the server
  materializes it into `<data>/custom_scripts/` for execution with the hardened
  script runner. Per-step **Start delay (ms)** values run before the step (5000
  on Mute waits 5 s, then mutes); config `[[actions.steps]]` keep after-step
  `delay_ms`. Folder actions open a folder page (a shared profile) with an
  always-present Back button; folder pages are created empty and edited from
  inside the folder. Enable **Repeat until stopped** and set **Repeat after
  (ms)** to repeat an action. The countdown is shown on the key between runs;
  pressing the key again stops the active script or countdown. Repeat actions
  require momentary feedback and `drop` concurrency.
  See [protocol §7.4](./protocol.md#74-custom-actions-and-inline-scripts-v3)
  and [ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md).
- **Editing while connected:** profile and custom-action changes are sent to the
  server (`profile_*`, `custom_action_save`/`delete`, `profiles_import`); the
  server validates/compiles, persists atomically, increments the revision,
  broadcasts `catalog_changed` (when actions changed) and `profiles_changed`, and
  returns the authoritative state. Every client replaces its local cache and
  updates its active-profile preference.
- **Initial seed:** a server with no shared state (`revision == 0`) adopts the
  first connecting client's local profiles + custom actions via
  `profiles_bootstrap`. Later clients adopt server state.
- **Offline:** the local `profiles.json` is a cache for rendering/export. Profile
  and custom-action mutations from the UI require a connected server; offline
  restore/migration uses `--import-profiles <bundle.json>` with the server
  stopped, then a restart (custom actions compile at startup).
- **Export/import:** one `ProfileBundle` JSON contains profiles, custom actions,
  and inline script source. Import installs both on the connected server,
  compiles the actions, and broadcasts; imported keys run immediately. `merge`
  upserts by ID; `replace` swaps profiles and custom actions. Tokens, fingerprints,
  preferences, and **config** actions/scripts are not included.
- **Per-server scope:** switching servers loads that server's shared deck. To
  move a deck to another PC, export from one client and import into the other
  server; config actions on each PC remain PC-specific.
- **Action catalog:** config `[actions]`/`[[scripts]]` load at server startup and
  still require a restart to change. App-authored custom actions compile and sync
  live.
- **Security:** custom actions and imported bundles are executable code. They run
  on the PC as the server user when pressed; **any paired client can author
  them**, and import can install them. Pair only trusted devices and import only
  trusted bundles. The UI warns on import and never auto-runs scripts on import.
- The starter bundle at [`config/profiles/starter.json`](../config/profiles/starter.json)
  is used to seed new clients and can be imported. Its schema and validation
  rules are specified in [protocol.md §7](./protocol.md#7-portable-profile-format).

The starter bundle contains:

- `Streaming 15` — empty 3×5 layout preset.
- `Studio 32` — empty 4×8 layout preset.
- `Control 40` — empty 5×8 layout preset.

They bind no actions (no demo keys). Bindings for actions not present on the
connected server show as unavailable; the client does not silently rebind them.

---

## 7. Security and operations notes

- Config and scripts are trusted inputs. Restrict write access to the config
  directory and `scripts/`; do not let untrusted local users modify them (TOCTOU
  between preflight and spawn).
- App-authored custom actions and imported bundles are executable content. Any
  paired client can create, edit, or import actions that the PC server runs;
  protect pairing/tokens and import only bundles you trust. The shared data dir
  (`shared_profiles.json`, `custom_scripts/`) should be user-only writable.
- Do not run the server elevated unless you need to inject input into elevated
  windows. Elevated servers also elevate launched scripts.
- Windows: allow inbound UDP 41920 (QUIC) and UDP 5353 (mDNS) on **Private**
  networks only, or use the installer's firewall rule. First launch may prompt.
- macOS: grant Accessibility permission to the server binary/app
  (System Settings → Privacy & Security → Accessibility); `Enigo::new` fails with
  `NoPermission` otherwise. Terminal-launched binaries are attributed to the
  terminal's permission context; a packaged `.app`/LaunchAgent should request it
  in the app context.
- Linux: build with default X11/XWayland backend (`x11rb`); install
  `libxkbcommon` runtime/build libs (e.g. `libxkbcommon-dev`,
  `libxkbcommon-x11-dev`). Wayland-native injection requires a separate enigo
  feature build and is experimental; do not combine backends. Scripts use
  `bash`/`sh`; ensure they are installed and executable.
- Linux service managers: run as the logged-in desktop user (user unit), not a
  system service, so input injection reaches the session. `DISPLAY`/Wayland
  environment must be present.
- Windows firewall rule and the Android 17 local-network permission are the two
  most common "works on localhost, not across devices" causes. See
  [android-setup.md](./android-setup.md).
- mDNS is link-local: VLANs, guest Wi-Fi, and AP isolation block discovery.
  Manual address entry is a planned fallback; it does not bypass Android 17
  permission denial.

---

## 8. Minimal full example (trimmed)

```toml
[identity]
name = "Streaming Rig"

[network]
port = 41920

[security]
pairing = "pin"
pairing_approval = "console"

[runner]
script_root = "../scripts"     # config lives in config/; scripts live in ../scripts/

[[scripts]]
id = "my_script"
runner = "python"
path = "my_script.py"                # relative to script_root
args = ["--from-streamdeck"]
timeout_ms = 10000
env = { MY_SETTING = "1" }

[[scripts.preflight]]
kind = "file_exists"
path = "../scripts/my_script.py"     # relative to config file directory

[[scripts.preflight]]
kind = "env_set"
name = "MY_SETTING"

[[actions]]
id = "sample.script"
name = "Sample Script"
icon = "terminal"
feedback = "momentary"
concurrency = "drop"

[[actions.steps]]
type = "script"
script = "my_script"
delay_ms = 0

[[actions]]
id = "volume.up"
name = "Volume Up"
icon = "volume-up"
feedback = "momentary"

[[actions.steps]]
type = "macro"
ops = [{ type = "key_tap", key = "volumeup", delay_ms = 20 }]

[[actions]]
id = "sample.multi"
name = "Sample Multi Action"
icon = "zap"
feedback = "momentary"
concurrency = "drop"

[[actions.steps]]
type = "wait"
ms = 100

[[actions.steps]]
type = "macro"
ops = [{ type = "text", text = "StreamDeck v2" }]
delay_ms = 200

[[actions.steps]]
type = "script"
script = "my_script"
```

The checked-in example is authoritative and validated by the server's `--check`;
the loopback tests use the dedicated fixture in `apps/server/tests/fixtures/demo/`. See the [roadmap](./roadmap.md) for what is implemented and
which device/hardening checks remain.
