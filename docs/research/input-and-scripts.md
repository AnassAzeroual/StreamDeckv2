# Input & Script Execution Layer — Research (task-3)

> **Lead note — implementation deltas (2026-12-17).** The architecture and
> implementation follow this research (dedicated enigo thread, process-wrap tree
> kill, bounded concurrent capture, preflight, interpreter chains). The typed
> macro DSL in `streamdeck-input` permits up to 128 operations, 60,000 ms per
> operation, 600,000 ms total operation delay, and 4,096 characters of text; the
> action engine caps steps at 32 and total declared action delay at 600,000 ms.
> See [configuration.md §3](../configuration.md) and the crate docs for the
> authoritative limits; the protocol/types and server config use those values.

**Scope:** enigo 0.6.1 input injection and an external script runner for the Stream Deck PC server (Windows, macOS, Linux), plus multi-action execution semantics that fit the existing `streamdeck-protocol` types (`ActionId`, `RequestId`, `RunId`, `ExecutionOutcome`, `ActionState`). Suggested crate mapping: worker + enigo → `crates/streamdeck-input`; runner → `crates/streamdeck-script`; planner, concurrency/dedupe, outcome/state → `crates/streamdeck-engine`. **Labels:** `[V]` read from the exact published crate sources/docs or upstream tag; `[C]` compiled; `[R]` compiled and run on Windows; `[U]` unverified here (operational guidance or platform-specific claim to re-test on target hardware).

**What was actually checked.** enigo 0.6.1, process-wrap 11.1.0, command-group 5.0.1, tokio-util 0.7.20, tokio 1.54.2 and windows 0.101.0 were downloaded from crates.io and inspected; enigo's `v0.6.1` tag, README and `Permissions.md` were read. A probe using the same code as the snippets below compiled and ran on Windows x86_64 (Rust 1.98.1, PowerShell 5.1, Python 3.12): input worker start + display query, PowerShell and Python runs, timeout tree-kill of PowerShell+`ping`, 4 KiB capture cap, `CancellationToken` cancel, and preflight rejections all passed (`[R]`, probe exit 0). The same probe passed `cargo check --target x86_64-unknown-linux-gnu` (`[C]`, Unix branch compiles; not linked or run). macOS was not compiled or run. The workspace already declares `enigo = "0.6.1"`, `process-wrap = { version = "11.1.0", features = ["tokio1"] }`, `tokio 1.54.2`, `tokio-util 0.7.20`, `serde`, `toml = "1.2.3"` and `thiserror = "2.0.21"`; only `which` and a target-specific `windows` dependency below are additions. Probe details `[R]`: PowerShell `exit 7` + params + stderr, Python 3.12 via `py -3` (exit 3), 1.5 s timeout killed PowerShell **and** its spawned `ping.exe`, 200 KB stdout was capped at 4096 bytes (`truncated=true`) and drained without deadlock, 300 ms cancellation returned in ~315 ms, and path-escape/missing-interpreter/missing-env preflights were rejected; direct run exit code 0. **Not verified here:** Linux runtime behavior (X11/XWayland, Wayland protocols, libei portal, system-library linking), macOS TCC/event behavior, Windows Session 0/service or UAC/secure-desktop injection, multi-monitor coordinates, and TOML config parsing; the probe was local/temporary and is not part of the repository.

## 1. Decisions

| Topic | Decision |
|---|---|
| Input injection | `enigo 0.6.1`, default features (X11 on Linux). One `Enigo` owned by one dedicated OS thread. |
| Input API | `Enigo::new(&Settings)`; `Keyboard::{key, text}`; `Mouse::{move_mouse, button, scroll}`; `Key`, `Button` (there is **no `MouseButton`** in 0.6.x), `Direction`, `Coordinate`. |
| Script process control | `process-wrap 11.1.0` with `tokio1`: `JobObject` + `CreationFlags(CREATE_NO_WINDOW)` on Windows, `ProcessGroup::leader()` on Unix, plus `KillOnDrop`. Explicit `start_kill()` + bounded `wait()` on timeout/cancel. |
| Cancellation | `tokio-util 0.7.20` `CancellationToken` (always compiled; default features suffice): server token → client/device token → per-run `child_token()`. `tokio::select!` + `timeout_at`. |
| Rejected | bare `tokio kill_on_drop` (direct child only); `command-group 5.0.1` (capable, but older `winapi 0.3`/`nix 0.27` and explicitly superseded by process-wrap). |
| Concurrency | Input worker serializes OS input. Actions are single-flight per `ActionId` by default (`drop_if_running`), with `queue`/`cancel_previous` opt-in. Scripts also bounded by a global semaphore (e.g. 4). |
| Dedupe | Client `RequestId` is the idempotency key (reuse on retry). Cache `(ClientId, RequestId) -> RunId/outcome` with TTL (e.g. 5 min), check-and-insert before enqueue; duplicates return the same `RunId`/state. |

## 2. enigo 0.6.1

### 2.1 Verified API

```rust
use enigo::{
    Button, Coordinate, Direction::{Click, Press, Release}, Enigo, Key, Keyboard, Mouse, Settings,
};
fn demo() -> Result<(), Box<dyn std::error::Error>> {
    let mut enigo = Enigo::new(&Settings::default())?; // Result<Enigo, NewConError>
    enigo.key(Key::Control, Press)?;
    enigo.key(Key::Unicode('v'), Click)?;
    enigo.key(Key::Control, Release)?;
    enigo.text("hello ❤️")?;                       // bulk text, layout-independent, not shortcuts
    enigo.move_mouse(500, 200, Coordinate::Abs)?;  // top-left origin, pixels
    enigo.move_mouse(100, 100, Coordinate::Rel)?;
    enigo.button(Button::Left, Press)?;
    enigo.button(Button::Left, Release)?;
    enigo.scroll(1, enigo::Axis::Vertical)?;
    let _ = enigo.main_display()?;                 // main/primary display only
    let _ = enigo.location()?;
    Ok(())
}
```

| Item | 0.6.1 facts |
|---|---|
| `Enigo::new(&Settings)` | Synchronous; returns `Result<Enigo, NewConError>`; no async constructor, no `Default`/`Clone`. |
| `Keyboard` | `key(Key, Direction)`, `raw(u16 keycode, Direction)`, provided `text(&str)`. A doc-hidden, required `fast_text(&str)` also exists — only relevant if you implement/mock the trait. |
| `Mouse` | `button(Button, Direction)`, `move_mouse(i32, i32, Coordinate)`, `scroll(i32, Axis)`, `main_display()`, `location()`. `smooth_scroll` is `platform_specific` (macOS). |
| Enums | `Key::{Unicode(char), Other(u32), Control, Shift, Alt, Meta, Return, Tab, Space, F1..F35, ...}`; `Button::{Left, Middle, Right, Back, Forward, ScrollUp, ScrollDown, ScrollLeft, ScrollRight}`; `Direction::{Press, Release, Click}`; `Coordinate::{Abs, Rel}`; `Axis::{Horizontal, Vertical}`. |
| `Settings` defaults | `linux_delay: 12`, `x11_display: None`, `wayland_display: None`, `windows_dw_extra_info: None`, `event_source_user_data: None`, `release_keys_when_dropped: true`, `open_prompt_to_get_permissions: true`, `independent_of_keyboard_state: true`, `windows_subject_to_mouse_speed_and_acceleration_level: false`. |
| Errors | `InputError::{Mapping(String), Unmapping(String), NoEmptyKeycodes, Simulate(&'static str), InvalidInput(&'static str)}`; `NewConError::{EstablishCon(&'static str), NoPermission, Reply, NoEmptyKeycodes}`. `\0` in `text` is invalid input. |

**API pitfalls (all `[V]`):**
- `MouseButton`, `key_sequence`, `enter_key` etc. are pre-0.2 names; 0.6.1 uses `Button`, `text`, `key`. Blog snippets using `MouseButton` will not compile.
- `text()` is not for shortcuts (`Ctrl+V` etc.); press/click/release keys explicitly. On X11 `fast_text` returns `None`, so `text()` loops `key(Key::Unicode(c))` and remaps keycodes (slow; keymap exhaustion surfaces as `NoEmptyKeycodes`/`Mapping`). Windows sends bulk `SendInput` with `KEYEVENTF_UNICODE`; macOS uses `CGEventKeyboardSetUnicodeString` in 20-char chunks; the Wayland backend uses input-method `commit_string` when available; libei's `fast_text` is unimplemented (returns `None`), so it is per-key there too (each key runs the 10 ms update loop).
- Coordinates are pixels relative to the **main** display. Windows maps absolute coordinates using `GetSystemMetrics(SM_CXSCREEN/SM_CYSCREEN)` with a TODO for `MOUSEEVENTF_VIRTUALDESK`; monitors left/above the primary are not reliably addressable. macOS uses `CGDisplay::main()`. Multi-monitor targeting needs verification or an external approach.
- **DPI:** 0.6.1 exposes `enigo::set_dpi_awareness()` (process-wide, Windows-only) and warns to prefer an application manifest. The newer `main` README's claim that enigo temporarily switches the calling thread to per-monitor DPI awareness is **not** in 0.6.1's `win_impl.rs`. Set DPI awareness (manifest or API) before the first enigo call if using physical pixels.

### 2.2 Blocking, thread-safety, and worker architecture
**Blocking (`[V]` source):** enigo has no async API. X11 performs `connection.sync()` roundtrips (after keymap changes and each raw event); Wayland does `roundtrip()`/`flush()`; libei's update loop sleeps 10 ms; `libei_tokio` creates a current-thread runtime if none is active and otherwise falls through to `futures::executor::block_on` (`libei_smol` always uses the latter); xdo calls libxdo synchronously; macOS `Drop` sleeps up to its last-event delay. X11 also passes `linux_delay` (default 12 ms) into XTest, and X11 text is per-character. None of this belongs on a Tokio worker thread. `spawn_blocking` per action would still need serialization of a non-`Sync` object, has no ordering guarantees, and loses the warm connection; use one long-lived worker thread instead.

**Thread safety (`[V]`):** docs.rs (Linux) shows `Enigo: Send + !Sync`; macOS has `unsafe impl Send for Enigo {}` and no `Sync`; Windows' struct fields are plain data (auto `Send + Sync`). Cross-platform contract: `Send`, not `Sync`, not `Clone`. Do not hold an `Arc<Mutex<Enigo>>` lock across `.await`; ownership belongs to the worker.

**Recommended shape:** bounded mpsc inbox + oneshot replies. The worker creates `Enigo` on its own thread, processes commands serially, retains a sticky startup error for health/status, and never runs scripts. A macro orchestrator task sends input steps and awaits script steps separately. Keep the queue bounded (e.g. 32–64) and expose queue depth/wait latency; on shutdown drop `Enigo` while `release_keys_when_dropped` is true so held keys are released (macOS drop may block briefly). The snippet below sets `open_prompt_to_get_permissions: false` (appropriate for a daemon); use `true` for first-run interactive onboarding or prompt explicitly.

```rust
use std::thread;
use enigo::{Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use tokio::sync::{mpsc, oneshot};
pub enum Cmd { Text(String), Key(Key, Direction), MoveAbs(i32, i32), Click(Button), Display }
pub enum Out { Done, Display(i32, i32) }
pub struct Job { pub cmd: Cmd, pub reply: oneshot::Sender<Result<Out, String>> }
/// The only owner of `Enigo`; callers get an ordered, bounded inbox.
pub fn spawn_input_worker() -> mpsc::Sender<Job> {
    let (tx, mut rx) = mpsc::channel::<Job>(64);
    thread::Builder::new().name("input-worker".into()).spawn(move || {
        let settings = Settings { open_prompt_to_get_permissions: false, ..Settings::default() };
        let mut startup_error = None;
        let mut enigo = match Enigo::new(&settings) {
            Ok(e) => Some(e),
            Err(e) => { eprintln!("input worker disabled: {e}"); startup_error = Some(e.to_string()); None }
        };
        while let Some(job) = rx.blocking_recv() {
            let result: Result<Out, String> = match (enigo.as_mut(), &job.cmd) {
                (Some(e), Cmd::Text(t)) => e.text(t).map(|()| Out::Done).map_err(|e| e.to_string()),
                (Some(e), Cmd::Key(k, d)) => e.key(*k, *d).map(|()| Out::Done).map_err(|e| e.to_string()),
                (Some(e), Cmd::MoveAbs(x, y)) => e.move_mouse(*x, *y, Coordinate::Abs).map(|()| Out::Done).map_err(|e| e.to_string()),
                (Some(e), Cmd::Click(b)) => e.button(*b, Direction::Click).map(|()| Out::Done).map_err(|e| e.to_string()),
                (Some(e), Cmd::Display) => e.main_display().map(|(w, h)| Out::Display(w, h)).map_err(|e| e.to_string()),
                (None, _) => Err(startup_error.clone().unwrap_or_else(|| "input unavailable".into())),
            };
            let _ = job.reply.send(result);
        }
    }).expect("spawn input worker"); // production: map io::Error per workspace lints
    tx
}
```

**Error mapping.** Keep enigo's error types behind a stable server error: `NewConError::NoPermission` → `PermissionDenied` (macOS Accessibility; tell the user to grant it and restart); `EstablishCon` → `InputUnavailable` (no X11/Wayland/libei; headless; no DISPLAY); `Reply`/`NoEmptyKeycodes` → `InputUnavailable`; `InputError::InvalidInput` → `BadRequest` (e.g. `\0` in text); `Mapping`/`Unmapping`/`Simulate` → `ActionFailed` (include short reason in logs, bounded message on wire). A worker that starts without `Enigo` should still answer health/status requests and reply with the sticky error; optionally support a `Reconnect` command after the user grants permission. For cancellation, track keys and buttons the current macro pressed and release them explicitly; `held()` exists per platform but its keycode type differs (`u16` / `CGKeyCode` / `ScanCode`), so it is not a portable release-all API.

**Latency.** Costs are queue wait + OS call + per-key delay. Windows `SendInput` batches; macOS CGEvent is synchronous; X11 has the 12 ms default (`Settings::linux_delay`, adjustable via `set_delay`, only Linux) and per-character remapping for `text()`. Prefer `text()` for bulk text and `key()` for shortcuts; avoid sending large X11 text on a button press. In the probe a trivial Windows PowerShell 5.1 action took ~180 ms end-to-end (startup-dominated), while a 300 ms cancel completed in ~315 ms and a 1.5 s timeout killed the tree at ~1.52 s `[R]`. Scripts should never run on the input worker; a macro that includes a script awaits it without blocking other input (unless the concurrency policy says otherwise).

### 2.3 Platform permissions and limitations
- **macOS (`[V]` enigo, `[U]` TCC details):** posting input requires the user to grant Accessibility (System Settings → Privacy & Security → Accessibility). `Enigo::new` calls `AXIsProcessTrustedWithOptions`; with `open_prompt_to_get_permissions: true` (default) it asks, with `false` it returns `NewConError::NoPermission`. `independent_of_keyboard_state` defaults to `true` so physical modifiers do not alter injected input. Grants attach to the responsible process (the `.app` bundle or the launching terminal for a CLI); re-signing/rebuilding can invalidate the grant, and LaunchAgent/background contexts may not show the prompt, so the daemon should surface `NoPermission` in the UI and let the user grant it in the app context. The relevant TCC service for posting is reported as `kTCCServicePostEvent`, surfaced under Accessibility; `AXIsProcessTrusted` is enigo's check `[U]` (Apple Developer Forums, see sources). Dropping `Enigo` sleeps (macOS-specific); do not drop it on a latency-sensitive runtime thread.
- **Windows (`[V]` enigo + Microsoft docs, `[U]` service/session details):** enigo uses `SendInput`. UIPI allows injection only into equal/lower-integrity processes; elevated windows (Task Manager, UAC-elevated apps) ignore injected input unless the server runs elevated. Microsoft: "This function fails when it is blocked by UIPI. Note that neither GetLastError nor the return value will indicate the failure was caused by UIPI blocking." Treat silent no-ops as a permissions/UIPI issue, not a bug. Running the server elevated also elevates every script it launches — a real security tradeoff. A Windows service in Session 0 cannot inject into the interactive desktop; run as a user-session app/tray process `[U]`. Secure desktop/UAC prompts and some RDP/remote sessions cannot be injected `[U]`.
- **Linux X11 (`[V]`):** `x11rb` (default) uses the XTest extension; no root needed. Works on X11 desktops; under Wayland it depends on XWayland and only reaches X11 clients — native Wayland windows are not targeted `[U]`. No `uinput` backend exists in 0.6.1 (source/feature list); `/dev/uinput` or `ydotool` would be an external helper with its own privilege/udev requirements.
- **Linux Wayland (`[V]` source, `[U]` compositor behavior):** the `wayland` feature binds `zwp_virtual_keyboard_manager_v1`, `zwp_input_method_manager_v2` and `zwlr_virtual_pointer_manager_v1`; it only works on compositors exposing those protocols, and upstream still labels Wayland/libei "experimental" with known bugs. GNOME/Mutter does not expose these wlr virtual-device/input-method protocols, so it needs libei `[U]`. `libei_tokio`/`libei_smol` use the XDG RemoteDesktop portal (`ashpd`, `reis`), which may show a user-consent dialog and needs a working portal session; restore-token passing is still a TODO in 0.6.1's source, so expect repeated consent or re-verification on target machines. They are mutually exclusive (`compile_error!`).
- **Do not enable multiple Linux backends in one build.** `Enigo::new` connects every enabled backend that succeeds, and every method sends to **all** connected backends (`libei`, `wayland`, `x11`). Enabling `wayland` together with default `x11rb` on a Wayland/XWayland box can inject duplicate events. Backend choice is compile-time in 0.6.1; build separate binaries/variants or pick one feature set. No Linux backend enabled is a `compile_error!`.

### 2.4 Features and Linux dependencies

| Feature | Effect | Notes |
|---|---|---|
| `x11rb` (default) | X11 XTest backend | Pure-Rust x11rb; needs an X server/XWayland. Feature table in newer README lists libxkbcommon + libxkbcommon-x11 runtime libs; 0.6.1 README only mentions libxdo. |
| `xdo` | Legacy libxdo backend | Requires `libxdo` (`libxdo-dev`/`libxdo-devel`/`xdotool`); no x11rb keycode control. Not recommended. |
| `wayland` | Experimental compositor protocols | wlroots/Sway/KDE-style compositors; not GNOME. |
| `libei_tokio` / `libei_smol` | Experimental libei via portal | Mutually exclusive; user consent; GNOME 46+ per changelog `[V]`; restore token TODO. |
| `platform_specific` | macOS `smooth_scroll` | Not needed for core macros. |
| `serde` | Serialize keys/buttons/settings/agent tokens | Not needed for our own action schema. |

**Linux build deps:** enigo 0.6.1 unconditionally depends on `xkbcommon 0.9` on Linux; that crate links `libxkbcommon` (`#[link(name = "xkbcommon")]`), so budget for `libxkbcommon-dev` (Debian/Ubuntu) / `libxkbcommon-devel` (Fedora) even for the default x11rb build; the newer `main` README also lists `libxkbcommon-x11-dev` for x11rb. `xdo` additionally needs `libxdo-dev`. Package names: `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxdo-dev`; Arch `libxkbcommon`, `xdotool`; Fedora `libxkbcommon-devel`, `libxkbcommon-x11-devel`, `libxdo-devel` `[V]` newer README + crate metadata; actual Linux linking was not run here `[U]`. Windows/macOS builds pull no X11/Wayland crates; Windows uses `windows 0.61`, macOS uses `core-graphics`/`objc2`.

```toml
# Root workspace already has the first two; shown for clarity.
enigo = "0.6.1"                                              # default = ["x11rb"] on Linux
process-wrap = { version = "11.1.0", features = ["tokio1"] }
# Wayland/libei must be separate builds; never combine with x11rb:
# enigo = { version = "0.6.1", default-features = false, features = ["wayland"] }
# enigo = { version = "0.6.1", default-features = false, features = ["libei_tokio"] }
```

## 3. Script runner

### 3.1 Dependencies

```toml
# Root workspace dependencies (keep versions aligned): tokio 1.54.2, tokio-util 0.7.20, serde,
# toml, thiserror, process-wrap 11.1.0, enigo 0.6.1. Add these two:
[workspace.dependencies]
which = "8.0.7"                                                         # which_global()
windows = { version = "0.101", features = ["Win32_System_Threading"] }  # CREATE_NO_WINDOW
# crates/streamdeck-script/Cargo.toml
[dependencies]
which = { workspace = true }
tokio = { workspace = true, features = ["process", "io-util", "time", "sync"] }
tokio-util = { workspace = true }
process-wrap = { workspace = true }
[target.'cfg(windows)'.dependencies]
windows = { workspace = true }
```
`which` and `windows` were not in the root workspace at research time (`windows` is pulled transitively by process-wrap, but a direct dependency is needed for `CREATE_NO_WINDOW`); the probe used the equivalent direct target dependency `windows = { version = "0.101", features = ["Win32_System_Threading"] }`. All of these were compiled in the probe (`tokio` also needs `fs` only if you persist dedupe state). `process-wrap` default features supply `job-object`, `process-group`, `creation-flags`, `kill-on-drop`; `tokio1` selects the Tokio frontend. `process-wrap 11.1.0` requires Rust 1.88/edition 2024; the workspace's MSRV 1.95 and toolchain 1.98.1 satisfy it. Because the workspace forbids `unsafe`, using process-wrap (which encapsulates the unsafe Job Object/syscalls) is the right boundary.

### 3.2 Interpreter invocation

| Kind | Default resolution | Command line | Notes |
|---|---|---|---|
| Python | Windows: `py -3` → `python` → `python3`; Unix: `python3` → `python` | `<interp> [override args] -u <script.py> [args...]` | `-u` unbuffered. Prefer `py -3`/`python` on Windows: `python3` resolved to a `WindowsApps\python3.exe` app-execution alias on the probe machine `[R]` — a Store stub can pass `which` but fail at run time. |
| sh | `sh` | `<interp> [override args] <script> [args...]` | Unix default. On Windows only if Git Bash/WSL provides `sh`; configure explicitly. |
| bash | `bash` | `<interp> [override args] <script> [args...]` | Same; use explicit script file, never `-c` with remote input. |
| pwsh | `pwsh` | `pwsh -NoLogo -NoProfile -NonInteractive [-ExecutionPolicy Bypass on Windows] -File <script.ps1> [args...]` | PowerShell 7; optional install on Windows/macOS/Linux. `-ExecutionPolicy` applies only on Windows. |
| powershell | `powershell.exe` | `powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <script.ps1> [args...]` | Windows PowerShell 5.1; inbox on Windows, not on Unix. Good default when `pwsh` is absent. |

- `-File` **must be the last PowerShell parameter**; everything after it is script path + script arguments `[V]`. Never use `-Command`/`-EncodedCommand` for remote-influenced values; pass config-defined argv elements directly to `Command::arg` (no shell, no `cmd /c`, no `sh -c`).
- `-NonInteractive` turns prompts (`Read-Host`, confirmations) into terminating errors instead of hangs; `-NoProfile` avoids user-profile side effects. `-ExecutionPolicy Bypass` is Windows-only and only affects the session.
- PowerShell `-File` exit codes: `exit N` sets the code; script-terminating errors set 1; a non-zero native command does not necessarily propagate unless the script ends with `exit $LASTEXITCODE` (or `exit N`) `[V]` docs. Make scripts end explicitly.
- pwsh 7.2+ on Windows only accepts `.ps1` for `-File`; enforce the extension in preflight `[V]`. Python/sh/bash do not require a particular extension; the explicit interpreter is authoritative, not the shebang/executable bit.
- Config supports per-kind `{ program, args }` overrides (e.g. `{ program = "py", args = ["-3"] }` or an absolute interpreter path). Default chains are only used when no override is set. Resolve with `which::which_global` (ignores cwd; avoids PATH hijack from a script directory); reject relative executable paths. Recommended startup probe: run `<interp> --version` with a short timeout and cache the result, because `which` alone cannot catch Windows execution-alias stubs `[R]`.
- Do not pass remote-supplied arguments or interpreter flags. Remote requests carry only `ActionId`; script path/args/interpreter come from server-owned config (consistent with `streamdeck-protocol` refusing to disclose execution details).

### 3.3 Allowlisted roots and preflight (from config)
Illustrative TOML (schema only; parsing not in the probe): per-script entries, unique `id`, relative path, kind, fixed args, timeout, and preconditions. The engine compiles config entries into `ActionDescriptor`s and keeps the rest server-side.

```toml
[runner]
script_root = "scripts"                 # canonicalized once at startup
max_output_bytes = 8192
min_timeout_ms = 100
max_timeout_ms = 120_000
[interpreters]
python = { program = "py", args = ["-3"] }   # omit to use the OS default chain
# pwsh = { program = "pwsh", args = [] }
# powershell = { program = "powershell.exe", args = [] }
[[scripts]]
id = "obs_scene"
path = "obs/switch_scene.py"            # relative to script_root
kind = "python"
args = ["--scene", "Gaming"]            # fixed by config, never from the wire
timeout_ms = 15_000
platforms = ["windows", "linux", "macos"]
hostnames = ["DESKTOP-ABC"]             # optional; empty = any host
require_env = ["OBS_WS_PASSWORD"]       # optional; non-empty required
```

Preflight order (cheap checks before spawn; startup validation for everything):
1. **Root containment:** canonicalize the configured root and the joined script path; reject absolute paths, `..`/root/prefix components, and any canonical target not `starts_with(root)`. Require `metadata().is_file()` (rejects directories, devices). This catches symlink/junction escapes. TOCTOU remains: the script root must be writable only by trusted users/admin, and script files should not be creatable by unprivileged local users; otherwise a file can be swapped between check and spawn. Do not rely on extension allowlists as a security boundary.
2. **Interpreter:** config override or OS default chain; absolute path or `which_global`; optional cached `--version` probe; map spawn `NotFound`/`PermissionDenied` to a preflight/spawn error rather than a panic.
3. **Policy gates:** `platforms`, `hostnames` (case-insensitive; `COMPUTERNAME`/`HOSTNAME`/`/etc/hostname`), `require_env` (non-empty) / `forbid_env`, timeout within `[min_timeout, max_timeout]`, output cap ≤ runner max, `.ps1` check for PowerShell on Windows.
4. **Process setup:** `stdin(null)`; `stdout`/`stderr` piped; cwd = script's parent (or configured root), never arbitrary; env inherited by default (or explicit allowlist/overrides; avoid leaking server secrets to scripts, and pass `STREAMDECK_RUN_ID`/`STREAMDECK_ACTION_ID`/`STREAMDECK_REQUEST_ID` for correlation/self-dedupe). Start scripts in a new group/job so children are included.
5. **Failure policy:** invalid config at startup marks the action unavailable (logged, catalog disabled) rather than crashing the server; per-run failures become `ExecutionOutcome::Failed` with a bounded, server-authored message. Keep stdout/stderr and paths in logs, not on the control channel (per `ExecutionOutcome` docs).

### 3.4 Process-tree kill: option comparison

| Option | OS support | Tree kill / wait semantics | Verdict |
|---|---|---|---|
| `tokio::process::Command::kill_on_drop(true)` | Cross-platform | Kills only the direct child (`TerminateProcess`/SIGKILL); no process group/job. Tokio docs: drop sends kill but reaping is best-effort; `wait_with_output` reads unbounded. | Insufficient alone. Fine for `Command`-only fallback, not for scripts spawning children. |
| `command-group 5.0.1` (`with-tokio`) | Unix process group; Windows Job Object | `AsyncCommandGroup::group_spawn()` / `group().kill_on_drop(true).spawn()`; `AsyncGroupChild::kill()` = `start_kill` + `wait`; `wait()` waits for leader then reaps the whole group/job; `wait_with_output` unbounded; stdout via `inner().stdout.take()`; `kill_on_drop` only affects the Windows Job Object (`KILL_ON_JOB_CLOSE`) — Unix ignores it and `AsyncGroupChild` has no `Drop`. Uses `winapi 0.3`/`nix 0.27`; its `wait` docs warn cancellation can leave an unreaped waiter. Last release 2023-11-18. | Capable and battle-tested, but older dependency stack; maintained successor is available. |
| `process-wrap 11.1.0` (`tokio1`) | Unix `ProcessGroup`/`ProcessSession`; Windows `JobObject` | `CommandWrap::from(cmd)` + `wrap(...)` + `spawn() -> Box<dyn ChildWrapper>`; `wait()` waits until every process in the group/job has exited; `start_kill()` sends SIGKILL to the group / `TerminateJobObject`; `kill()` = `start_kill` + `wait`; `stdout()/stderr()` expose `ChildStdout`/`ChildStderr`; `wait_with_output` still unbounded. Windows Job Object uses `CREATE_SUSPENDED` + assign + resume and `KILL_ON_JOB_CLOSE` when `KillOnDrop` is present; use the `CreationFlags` wrapper (not `Command::creation_flags`) so flags are preserved. Current release 2026-12-09; MSRV 1.88; active repo; docs explicitly call it the successor to command-group. | **Chosen.** Best API, current deps (`windows 0.101`, `nix 0.32`), explicit tree kill, composable wrappers. |

**Chosen semantics and pitfalls:**
- Use `JobObject` + `CreationFlags(CREATE_NO_WINDOW.0)` + `KillOnDrop` on Windows; `ProcessGroup::leader()` + `KillOnDrop` on Unix. Wrapper order between `JobObject`/`CreationFlags`/`KillOnDrop` is not significant here (crate tests cover both orders; probe used `JobObject`, `CreationFlags`, `KillOnDrop` `[R]`).
- `wait()` completes only when the **whole tree** has exited. That is what makes a timeout bound tree lifetime, but a script that intentionally starts a long-lived daemon will keep the run (and timeout) alive until that daemon exits. Scripts should be foreground; if you need daemons, run them outside this runner. A descendant that escapes the group (`setsid`) or job (breakaway) is not killed; do not rely on tree-kill for untrusted code.
- On Unix, `KillOnDrop` (Tokio's `kill_on_drop`) only kills the direct child; it is not a tree-kill on drop. Always call `start_kill()` + `wait()` explicitly on timeout/cancel. On Windows, `JobObject` + `KillOnDrop` sets `KILL_ON_JOB_CLOSE`, so dropping the child kills the job (crate tests cover descendants) `[V]`.
- `ChildWrapper::kill()`/`wait_with_output()` return `Box<dyn Future>` (not `Unpin`), so they require `Box::into_pin(...)`; `wait()` returns `Pin<Box<...>>` and is directly awaitable. The probe avoids this by using `start_kill()` + `wait()`.
- `wait()` is cancel-safe in Tokio; dropping the wait future on timeout then calling `start_kill` + `wait` works (probe `[R]`). Bound the post-kill `wait()` (5 s grace in the probe); if it still does not complete, report timeout and let `KillOnDrop`/OS cleanup handle the rest.
- Do not use `Command::output()`/`wait_with_output()` for untrusted output: both are unbounded and a large writer can OOM or fill pipes. Use `wait_with_output` only for small, trusted commands.

### 3.5 Timeout, cancellation and bounded capture
`CancellationToken` is the right primitive: clone it into the run task, cancel server-wide → per-device → per-run (`child_token()`), `DropGuard` cancels if a task is aborted, and `cancelled()` is cancel-safe `[V]`. `TaskTracker` (`tokio-util` `rt` feature, already enabled by the workspace) is useful for graceful shutdown: `tracker.close(); tracker.wait().await` after cancelling the root token; `JoinSet` manages grouped run tasks. `watch`/`oneshot` are alternatives for simple cases but do not give hierarchical cancellation. Use `tokio::select! { biased; _ = cancel.cancelled() => ..., r = timeout_at(deadline, child.wait()) => ... }` and collect the outcome before doing kill/wait, so the child borrow ends.

Capture both pipes **concurrently** and keep draining after the cap; otherwise a chatty script blocks on a full pipe and looks like a timeout. Store at most `cap` bytes per stream, mark `truncated`, and optionally kill on output limit (config) to stop log floods. Output is bytes; decode lossily for logs/preview (or base64 for binary). `ExitStatus::code()` is `None` when killed by a signal on Unix; record `ExitStatusExt::signal()` there, and `success()` for normal exits. A timeout kill through `TerminateJobObject(1)` yields exit code 1 on Windows; use the runner status (`TimedOut`/`Cancelled`) rather than the synthetic code. `finish_reader` (omitted from the snippet) joins each reader with a 2 s timeout and aborts it if a descendant escaped and kept the pipe open.

```rust
// Core of the compiled `run_script` probe; ScriptEntry/RunError/preflight/interpreter setup omitted.
use process_wrap::tokio::{CommandWrap, KillOnDrop};
#[cfg(unix)] use process_wrap::tokio::ProcessGroup;
#[cfg(windows)] use process_wrap::tokio::{CreationFlags, JobObject};
#[cfg(windows)] use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use tokio::{io::{AsyncRead, AsyncReadExt}, time::timeout};
use std::time::Duration;
async fn drain_capped<R: AsyncRead + Unpin>(mut r: R, cap: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut truncated = false;
    loop {
        let n = r.read(&mut buf).await?;
        if n == 0 { break; }
        if out.len() < cap {
            let take = (cap - out.len()).min(n);
            out.extend_from_slice(&buf[..take]);
            truncated |= take < n;
        } else { truncated = true; }
    }
    Ok((out, truncated))
}
// `cmd` is the fully built interpreter+script Command with stdin null and stdout/stderr piped.
let mut wrap = CommandWrap::from(cmd);
#[cfg(unix)] { wrap.wrap(ProcessGroup::leader()); }
#[cfg(windows)] {
    wrap.wrap(JobObject);
    wrap.wrap(CreationFlags(CREATE_NO_WINDOW.0));
}
wrap.wrap(KillOnDrop);
let mut child = wrap.spawn()?;
let out_task = child.stdout().take().map(|s| tokio::spawn(drain_capped(s, cap)));
let err_task = child.stderr().take().map(|s| tokio::spawn(drain_capped(s, cap)));
enum Wait { Exited(std::io::Result<std::process::ExitStatus>), TimedOut, Cancelled }
let deadline = tokio::time::Instant::now() + timeout_dur; // per-step timeout
let wait = tokio::select! {
    biased;
    _ = cancel.cancelled() => Wait::Cancelled,
    r = tokio::time::timeout_at(deadline, child.wait()) => match r {
        Ok(r) => Wait::Exited(r),
        Err(_) => Wait::TimedOut,
    },
};
let (status, exit_status) = match wait {
    Wait::Exited(r) => (RunStatus::Exited, Some(r?)),
    Wait::TimedOut => {
        let _ = child.start_kill();
        (RunStatus::TimedOut, timeout(Duration::from_secs(5), child.wait()).await.ok().and_then(|r| r.ok()))
    }
    Wait::Cancelled => {
        let _ = child.start_kill();
        (RunStatus::Cancelled, timeout(Duration::from_secs(5), child.wait()).await.ok().and_then(|r| r.ok()))
    }
};
let (stdout, stdout_truncated) = finish_reader(out_task).await;
let (stderr, stderr_truncated) = finish_reader(err_task).await;
// status -> protocol: Exited + success => Succeeded; non-zero/timeout/preflight/spawn => Failed{message};
// Cancelled => Cancelled. Keep code, stdout/stderr, and truncated flags server-side.
```

## 4. Multi-action execution

**Model.** Align with `streamdeck-protocol`: the client sends only an `ActionId` plus a `RequestId`; the server resolves the action from its own catalog and creates a `RunId` per accepted run. A macro is a validated step list; steps are `input` (key/text/mouse), `delay`, `script { script_id, timeout? }`, or a reference to another macro/nested group.

- **Validation/planning at load:** enforce unique IDs, max depth (e.g. 8), no reference cycles, max expanded step count (e.g. 256), max total delay, per-step timeout bounds, and allowed `on_error` (`stop` default; `continue` opt-in). Either expand macro refs into a flat plan at load or run an iterative work stack; avoid unbounded async recursion (`Box::pin`) and never `await` while holding a config/state lock. Future step types can be added behind the same validated `Step` enum without changing the transport.
- **Sequential execution:** each step completes before the next; `delay_after_ms` is measured after step completion, cancellation-aware (`select!` on the run token vs `sleep`), never before an already-cancelled step. Give the macro a total timeout as well as per-step timeouts; on timeout/cancel, kill the active script tree and stop dispatching input steps. `on_error: stop` yields `Failed`; continue can be used for "best effort" macros but be explicit in config.
- **Concurrency policy (per `ActionId`):** default `drop_if_running` (bounded, avoids half-finished side effects; `ActionState.running` stays true for the active run). `queue` with a bounded per-action/per-device depth is useful for toggles; `cancel_previous` matches `ExecutionOutcome::Cancelled`'s "newer request" wording — cancel the old run's token, await its cleanup, then start the new run. `RequestId` dedupe happens **before** the running check: a retry of the same request must not be treated as a newer request. Scripts additionally obey a global semaphore (e.g. 4, configurable) and optional per-script single-flight. Input steps remain serialized by the input worker; to keep chords (`Ctrl` down → `V` → `Ctrl` up) atomic, either hold an input gate for the whole macro or add an atomic batch command to the worker. Other devices' macros can interleave between steps otherwise.
- **State/outcome:** update `ActionState.running` on start/finish and bump `StateRevision`; for `FeedbackMode::Toggle` flip `active` only after `Succeeded`, and only once per run (a cancelled run must not toggle). Broadcast snapshots/deltas as the protocol prescribes; execution output stays server-side. Map runner results: normal exit 0 → `Succeeded`; non-zero/timeout/spawn/preflight → `Failed { message }` (bounded summary; details in logs); token cancel → `Cancelled`. A worker-unavailable/preflight-blocked action should fail fast with an actionable bounded message.
- **Cancellation hierarchy:** server shutdown token → device/session tokens → per-run tokens. Cancel during delay, during script execution (runner selects on token and kills the tree), and between steps. Track pressed keys/buttons for the current run; on any abnormal exit, release them before finishing. A `DropGuard` on the run token ensures aborted tasks still cancel children. `TaskTracker`/`JoinSet` lets shutdown wait for cleanup; ignore `Cancelled` from intentional preemption when logging errors.
- **Idempotency for UDP/QUIC:** scope the dedupe cache by `(ClientId, RequestId)` (or session-scoped if clients may change IDs; `RequestId` is already the protocol's idempotency key and `RunId` is per-run). TTL ~5 min and bounded size; check-and-insert atomically before enqueue/start, then return the existing `RunId` and its current/past outcome. The client must reuse the same `RequestId` on every transport retransmit/reconnect attempt; a deliberate second press uses a fresh `RequestId`. Transport details (sequence windows, ACK semantics) belong to the transport layer, but the engine needs this cache for both UDP retries and QUIC reconnects/app retries. For non-idempotent scripts choose at-most-once semantics: record the request before spawning; a crash between record and spawn loses the run rather than duplicating it. In-memory caches do not survive restart; if script side effects are critical, pass `STREAMDECK_REQUEST_ID`/`RUN_ID` and make the script itself dedupe, or persist the cache. Retries after a lost response should get the cached result (`deduped: true`), not a rerun.
- **Latency/backpressure:** acknowledge request acceptance; enqueue input steps on the bounded worker channel; keep script steps off the input worker; prefer interpreters with low startup cost for latency-sensitive actions (probe: a trivial Windows PowerShell 5.1 action took ~180 ms end-to-end; input steps avoid interpreter startup altogether). Reject/drop when per-action or global queues are full with a clear error; never let unbounded macro/script queues build up behind a slow interpreter.

## 5. Sources

- enigo 0.6.1: [docs](https://docs.rs/enigo/0.6.1/enigo/), [Cargo.toml](https://docs.rs/crate/enigo/0.6.1/source/Cargo.toml), [source tag](https://github.com/enigo-rs/enigo/tree/v0.6.1), [lib.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/lib.rs), [Permissions.md](https://github.com/enigo-rs/enigo/blob/v0.6.1/Permissions.md), [README](https://github.com/enigo-rs/enigo/blob/v0.6.1/README.md), [CHANGES](https://github.com/enigo-rs/enigo/blob/v0.6.1/CHANGES.md), [win_impl.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/win/win_impl.rs), [macos_impl.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/macos/macos_impl.rs), [linux/mod.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/linux/mod.rs), [x11rb.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/linux/x11rb.rs), [libei.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/linux/libei.rs), [wayland.rs](https://github.com/enigo-rs/enigo/blob/v0.6.1/src/linux/wayland.rs); [crate](https://crates.io/crates/enigo/0.6.1); [newer main README](https://github.com/enigo-rs/enigo/blob/main/README.md) (post-0.6.1 lib/runtime notes, used only where marked).
- process-wrap 11.1.0: [docs](https://docs.rs/process-wrap/11.1.0/process_wrap/), [crate](https://crates.io/crates/process-wrap/11.1.0), [CHANGELOG](https://github.com/watchexec/process-wrap/blob/main/CHANGELOG.md), [tokio child API](https://docs.rs/process-wrap/11.1.0/process_wrap/tokio/trait.ChildWrapper.html); command-group 5.0.1: [docs](https://docs.rs/command-group/5.0.1/command_group/), [crate](https://crates.io/crates/command-group/5.0.1).
- Tokio: [process::Command](https://docs.rs/tokio/1.54.2/tokio/process/struct.Command.html), [process::Child](https://docs.rs/tokio/1.54.2/tokio/process/struct.Child.html); tokio-util: [CancellationToken](https://docs.rs/tokio-util/0.7.20/tokio_util/sync/struct.CancellationToken.html); crates: [tokio](https://crates.io/crates/tokio/1.54.2), [tokio-util](https://crates.io/crates/tokio-util/0.7.20), [which](https://crates.io/crates/which/8.0.7), [windows 0.101.0](https://crates.io/crates/windows/0.101.0); workspace: [`action.rs`](../../crates/streamdeck-protocol/src/action.rs), [`ids.rs`](../../crates/streamdeck-protocol/src/ids.rs), root [`Cargo.toml`](../../Cargo.toml), [`rust-toolchain.toml`](../../rust-toolchain.toml).
- Platform docs: [SendInput / UIPI](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput); [about_powershell_exe](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_powershell_exe?view=powershell-5.1); [about_pwsh](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_pwsh?view=powershell-7.5); macOS Accessibility: [Apple support](https://support.apple.com/guide/mac-help/allow-accessibility-apps-to-access-your-mac-mh43185/mac), TCC `PostEvent`/responsible-process reports: [Apple Developer Forums 789896](https://developer.apple.com/forums/thread/789896?answerId=845840022#845840022), [Apple Developer Forums 820594](https://developer.apple.com/forums/thread/820594#1) `[U]`.
