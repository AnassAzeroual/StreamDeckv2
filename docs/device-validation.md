# On-Device Validation — Samsung S25 Ultra (2026-12-17)

This is the first real-device validation of the StreamDeck v2 Android client,
debug APK, and two live PC servers on the same LAN. It exercises the complete
user path over Wi-Fi: discovery → pairing → token auth → profiles → action
execution → live state/feedback → multi-PC switching → reconnect → profile
export/import, plus the Android 17 local-network permission flow.

## Result at a glance

**Passed** for all core flows listed below, the follow-up pairing controls
(fixed PIN, no-PIN/open access, remove/re-pair, server-side unpair), the
protocol-v2 **real-time profile sync** pass (Windows↔Android keys and active
profile, server persistence), and the protocol-v3 **app-authored actions /
inline scripts** pass (in-app script editor, live catalog sync, one-file
export/import restoring runnable actions, multi-action, delete). No app crash,
ANR, or protocol desync was observed. At handoff the Android and Windows clients
are both connected to **anass PC** (renamed live by the user) and show the clean **Devtips PC** deck
(5×8, **5 keys**, `5 / 40 keys`): **Open website**, **Mute**, **Level 1** folder,
**Android Studio** and **My Script Hello**. All demo actions/scripts/keys, the
demo-only Streaming Rig server, and the old Placeholder tile are gone (shipped
config has 0 actions/0 scripts; profiles are Devtips PC, Level 1 and Folder 2;
six user custom actions intact). The header has **no Edit button**: clicking an
empty key opens the **New key** action grid (grouped Create tiles + Your actions),
while **right-click** (or Android long-press) on a key opens **Edit key** with
Change action / Remove key / Delete action, Label/Icon/Color and **Save key**.
The PC itself can be renamed live from **Switch PC → Rename PC**: the server
persists `[identity] name`, re-registers mDNS, and broadcasts the new identity to
every client (protocol v6; validated to Editing Studio and back to Editing
Station with Windows and Android updating live; the user then renamed it to
**anass PC**, which both clients picked up). Level 1 contains Open
website and the nested **Folder 2**; Folder 2 is two levels deep and shows fixed
**Back** (cell 1) and **Home** (cell 2), where Home returns to the root deck.
**My Script Hello** is an inline **bash** action (`echo "Hello, World!"`,
`sleep 3`); it runs through Git for Windows' bash, exits 0, and opens a visible
Git Bash console. The **Open application / file** step has a searchable
installed-app picker (121 applications on this PC), and picking an app renames
the action/key after it (Android Studio). Protocol-v4 countdowns, protocol-v5
folders, protocol-v6 live PC rename, hotkey recording, wait-before delays, key
counts, drag/drop in Profiles → Edit, nested Home, the bash console, app picker,
app-name-on-key, demo removal, and the click-to-add / right-click key UX were
validated on Windows and Android.

## Environment

| Component | Value |
|---|---|
| Phone | Samsung Galaxy S25 Ultra (`SM-S938B`, codename `pa3q`), serial `R5CY42DCQAX` |
| Android | **Android 17**, API **37**, build `CP2A.260605.016.S938BXXSEDZL1` |
| Display / density | 1440 × 3120 px, 600 dpi (~480 × 1040 dp), 4096-byte page size |
| Phone network | Wi-Fi `wlan0`, `192.168.1.52/24` |
| PC | Windows, Ethernet `192.168.1.28/24`, Private network profile |
| APK | `app-universal-debug.apk` (`arm64-v8a`), version 0.1.0, targetSdk 37, minSdk 24, debug-signed; rebuilt for protocol v5 in the folder follow-up (earlier passes: v3 action builder, hotkey recorder, wait-before, v4 countdown) |
| Server binary | Initial first pass: `target/debug/streamdeck-server.exe`, protocol v1, ALPN `streamdeck/1`. Pairing-controls and profile-sync follow-ups: release build, protocol v2 / ALPN `streamdeck/2`. Action-builder follow-up: protocol v3 / ALPN `streamdeck/3`; countdown follow-up: protocol v4 / ALPN `streamdeck/4`; **folder follow-up: protocol v5 / ALPN `streamdeck/5`** |
| ADB | 37.0.1, USB transport `R5CY42DCQAX` (used for install, screenshots, UI input, permission revocation, log capture) |

The app and servers communicate only over mDNS and QUIC/UDP 41920/41921 on the
LAN; ADB is not used for app traffic.

## Test setup

Two temporary, **git-ignored** test configs were used so pairing could be driven
without waiting on the PC console. They are test-only and not the default security
mode. In the first pass both used `pairing = "pin"` with a random rotating PIN
(TTL 600 s) and `pairing_approval = "auto"`; for the follow-up pairing-controls
pass they were changed to:

- `config/server.local.toml` — identity **Streaming Rig**, port **41920**,
  fixed `pairing_pin = "246810"`, `pairing_approval = "auto"`, data dir
  `.streamdeck-device/`.
- `config/server2.local.toml` — identity **Editing Station**, port **41921**,
  `pairing = "disabled"` (open access), `pairing_approval = "auto"`, data dir
  `.streamdeck-device2/`.

Normal operation should use `config/server.example.toml` (random rotating PIN +
console approval). The production path (`pairing_approval = "console"` with a
real console prompt) was separately verified by the server's
`tests/console_e2e.rs`. For the profile-sync pass, both servers were seeded from
the user's Windows local profiles with
`streamdeck-server --import-profiles target\user-windows-profiles-backup.json --data-dir <dir>`
(so the Windows-added key became the shared revision-1 set before clients
reconnected). The action-builder pass then ran against those live servers:
Editing Station was the primary (Windows + Android), and Streaming Rig was used
as the import target (Windows paired with its fixed PIN).

```powershell
# Installed APK
adb install -r apps/client/src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk

# Test servers (current release instances; see "Current machine state")
target\release\streamdeck-server.exe --config config\server.local.toml --data-dir .streamdeck-device
target\release\streamdeck-server.exe --config config\server2.local.toml --data-dir .streamdeck-device2
```

## Validation matrix

| Flow | Result | Evidence |
|---|---|---|
| Debug APK installs and launches on Android 17 / S25 Ultra | ✅ Pass | `adb install -r` → Success; launcher → StreamDeck UI; no crash |
| Android 17 `ACCESS_LOCAL_NETWORK` runtime prompt | ✅ Pass | System “Allow StreamDeck to find and connect to nearby devices…?” dialog shown at first launch (French locale); grant works; API 37-only guarded |
| Permission denial UX | ✅ Pass | Revoked permission + Back-dismissed prompt → permission stays denied, native Toast shown, picker guidance visible; re-grant restores discovery |
| `WifiManager.MulticastLock` lifecycle | ✅ Pass | Foreground: `Multicaster{streamdeck-mdns uid=10030}`; backgrounded: lock absent; resumed: lock reacquired |
| mDNS discovery of multiple servers | ✅ Pass | Both **Streaming Rig** (ID `e6f1af5d`, `192.168.1.28:41920`) and **Editing Station** (ID `81eddeed`, `192.168.1.28:41921`) listed with fingerprint and pairing state |
| First-time pairing with PIN + auto approval | ✅ Pass | Phone entered 6-digit PIN; server logged `pairing approved; token issued` and `session authenticated`; deck loaded |
| Pairing token persistence | ✅ Pass | Switching back to Streaming Rig authenticated without a PIN; after server restart, reconnect used the token and `paired_clients=1` was loaded |
| Grid layouts 15 / 32 / 40 keys | ✅ Pass | 3×5, 4×8, 5×8 all rendered with no scroll on the S25 Ultra; placeholders visible; profile selector shows all three |
| Profile per server | ✅ Pass | Streaming Rig opened **Studio 32** on return; Editing Station opened **Streaming 15** |
| Multi-PC one-tap switch | ✅ Pass | Switch sheet listed both online PCs; tapping Editing Station closed the old session and paired; switching back used the stored token |
| Action execution — Python script | ✅ Pass | `demo.python` → server `run succeeded`; per-run log `logs/scripts/<run_id>.log`; key flashed green/DONE; toast “Action completed.” |
| Action execution — PowerShell script | ✅ Pass | `demo.powershell` → `hello from Windows PowerShell 5.1…`; run succeeded |
| Toggle feedback (active / inactive) | ✅ Pass | `obs.record.toggle` → active illumination after success; second press toggled off; state persisted across profile switch; server restart snapshot reset it to inactive |
| Preflight failure feedback | ✅ Pass | `demo.shell` failed before spawn (`sh` unavailable on Windows): red FAILED badge + bounded toast; no script launched |
| Script failure feedback | ✅ Pass | `demo.fail` exit 1 → FAILED badge + “script 'fail_demo' exited with code 1”; stdout/stderr stayed in server logs, not on the wire |
| Keyboard macro path (`enigo`) | ✅ Pass | `volume.down` and `volume.up` ran successfully (≈41 ms each) through the input worker; volume restored |
| Profile export (full JSON bundle) | ✅ Pass | Export → Android save picker → `Download/streamdeck-profiles.json` (12,368 bytes); valid `format=streamdeck.profiles`, `schema_version=1`, 3 profiles, no token |
| Profile import (merge) | ✅ Pass | Imported test bundle with one new profile: “Imported: 1 added, 3 replaced, 4 total.”; test profile then deleted |
| Reconnect after server loss | ✅ Pass | Force-killed server; after QUIC idle detection (~20 s) the app showed **Connecting…**; restarting the server auto-authenticated with the token and restored the deck; state snapshot reset the toggle |
| Background / resume | ✅ Pass | Home → lock released; relaunch → lock reacquired; existing session remained connected; Studio 32 and header intact |
| App stability | ✅ Pass | No crash/ANR in logcat; force-stop/reopen only produced a cosmetic server-side close classification (below) |

## Screenshots

| | |
|---|---|
| ![Server picker with discovered PC](assets/validation/01-server-picker.jpg) **01 — Discovered PC** (mDNS, fingerprint, ID, pairing state) | ![Pairing PIN screen](assets/validation/02-pairing-pin.jpg) **02 — Pairing** (6-digit PIN, Android 17 guidance) |
| ![15-key deck](assets/validation/03-deck-15.jpg) **03 — Streaming 15** (3×5) | ![Success feedback](assets/validation/04-success-feedback.jpg) **04 — Success** (green flash, DONE, toast) |
| ![Persistent active toggle](assets/validation/05-active-toggle.jpg) **05 — Active toggle** | ![Preflight error](assets/validation/06-error-preflight.jpg) **06 — Preflight failure** |
| ![Fail Demo error](assets/validation/07-fail-demo.jpg) **07 — Script failure** | ![32-key deck](assets/validation/08-deck-32.jpg) **08 — Studio 32** (4×8 + placeholders) |
| ![40-key deck](assets/validation/09-deck-40.jpg) **09 — Control 40** (5×8) | ![Two PCs](assets/validation/10-two-pcs-switch.jpg) **10 — Two PCs** (paired, one-tap switch) |
| ![Android 17 permission prompt](assets/validation/11-android17-permission.jpg) **11 — Android 17 prompt** | ![Permission denied UX](assets/validation/12-permission-denied.jpg) **12 — Denial** (Toast + guidance) |
| ![Export success](assets/validation/13-export-success.jpg) **13 — Export** (SAF save) | ![Import result](assets/validation/14-import-result.jpg) **14 — Import** (merge result) |
| ![Reconnecting](assets/validation/15-reconnecting.jpg) **15 — Reconnecting** | ![Reconnected](assets/validation/16-reconnected.jpg) **16 — Reconnected** (token auth, state reset) |

## Detailed observations

### Android 17 local-network permission

- The first launch displayed the system prompt (observed in the phone's French
  locale: “Autoriser StreamDeck à détecter les appareils à proximité, s'y
  connecter et déterminer leur position relative ?”).
- With the permission granted, mDNS and QUIC work. When revoked and the prompt
  dismissed, the app stays functional but cannot discover/connect; `MainActivity`
  shows a native Toast (“Local network access is needed to find and control PCs…”)
  and the picker repeats the Nearby-devices guidance. Granting again (or
  `pm grant`) restores discovery.
- This confirms the targetSdk 37 decision: **do not ship targetSdk 37 without
  this permission and runtime request**.

### Discovery, identity, and switching

- Both servers were discovered over Wi-Fi with their full identity data
  (name, Windows, address/port, UUID prefix, certificate fingerprint prefix,
  paired/unpaired).
- Switching PCs closes the old QUIC session promptly; the previous server logged
  `exit=Disconnected`. Returning to the paired PC required no PIN.
- Per-server active profiles were preserved.

### Pairing and auth

- PIN entry, `PairingRequired`/`PairAccepted` flow, token `Hello`, and snapshot
  all worked with the real binary and phone.
- Server logs contained no PIN or token; `paired_clients.json` stores only
  `token_sha256` and metadata.
- The default client name is “Android Phone”. Using the device model
  (“Galaxy S25 Ultra”) would require a small native model bridge; cosmetic.

### Execution, state, and feedback

- Success flash, persistent active illumination, error flash/badge, and toast
  messages all rendered correctly and cleared/retained appropriately.
- Toggle state is server-authoritative and shared across profiles. After a server
  restart the new snapshot reset the indicator (state is in-memory in v1).
- `demo.shell` demonstrated preflight failure before spawn. The toast is
  intentionally bounded: `script 'hello_shell' preflight failed: interpreter
  'sh' is unavailable`. On Windows, install Git Bash/WSL or remove the shell
  action; `demo.python`, `demo.powershell`, toggles, and failure demos work.
- Only volume-up/down macros were pressed. Typing/copy/paste and `multi.demo`
  were not pressed to avoid injecting text/shortcuts into the desktop while
  validating; those paths are covered by engine unit tests and server tests.
- Per-run script logs were written under `.streamdeck-device/logs/scripts/` with
  args, environment, run/action/request IDs, stdout/stderr, and exit status.

### Profiles export/import

- Export used Android's system save picker (SAF) and wrote
  `/sdcard/Download/streamdeck-profiles.json` (12,368 bytes). The bundle
  validates locally and contains no tokens, fingerprints, or preferences.
- Import used the system open picker (content URI), then the app's Rust-side
  validation. A test bundle with one new profile produced
  “Imported: 1 added, 3 replaced, 4 total.” (merge). Deleting the test profile
  worked.
- SAF picker showed `0 octets` metadata for the freshly saved file in one
  DocumentsUI view while the actual file was 12,368 bytes and import read it
  correctly; this is a DocumentsUI/MediaStore metadata quirk, not a file-write
  failure.
- The profile editor/custom-grid save path was not exercised on device; the UI
  is present and compile-verified, and profiles can be imported/exported.

### Reconnect, background, and lock

- Forcing the server process down did not immediately notify the phone (UDP);
  the app detected loss after the QUIC idle window (~20 s total) and moved to a
  **Connecting…** screen. Restarting the server re-authenticated automatically
  with the stored token and restored the deck (state reset).
- A graceful server shutdown sends mDNS goodbye and `ServerShutdown`, so
  detection is faster in normal operation.
- Backgrounding released `MulticastLock`; resuming reacquired it and the session
  remained alive. This matches the foreground-only design.

## Issues / minor observations

1. **Cosmetic server close classification:** force-stopping the Android app while
   connected makes the server log
   `session ended with error ... exit=ProtocolError` (WARN) instead of
   `Disconnected`. It does not affect reconnection or state. Treating
   peer/connection-lost stream resets as a normal disconnect would clean up logs.
2. **Reconnect detection latency:** abrupt server loss is detected only after the
   QUIC idle timeout (~15 s) plus client loop/backoff. Tuning idle/keepalive or
   probing on app resume could shorten the “still shows connected” window.
3. **Client display name:** defaults to “Android Phone”; deriving `Build.MODEL`
   would show “Galaxy S25 Ultra” in pairing prompts and logs.
4. **Profile summary wording:** the manager shows “32 bound keys” for Studio 32,
   counting the 16 label-only placeholders along with 16 action bindings.
   Displaying “16 actions · 16 placeholders” (or “32 keys”) would be clearer.
5. **Force-stopping the app** closes the session without a QUIC close frame;
   this is expected for `am force-stop` and only affects server log severity.

None of these block the demonstrated flows.

## Follow-up: pairing controls (2026-12-17)

After the first device pass, pairing controls were added and validated on the
same S25 Ultra (Android 17 / API 37), rebuilt debug APK, and release server:

- **Fixed PIN:** `[security].pairing_pin = "246810"` or `--pairing-pin 246810`
  (configurable, never rotates/expires, reusable; wrong-attempt lockout uses
  `pairing_pin_ttl_secs`).
- **No PIN required:** `[security].pairing = "disabled"` or `--pairing disabled`
  (open access on the LAN; no PIN prompt, no token).
- **Remove and re-pair:** **Switch PC → Remove pairing** on the client; server
  `--list-paired` / `--unpair <uuid|all>` offline with a restart.
- **Client visibility:** open-access PCs now show **No PIN required** with a
  **Connect** action; paired PCs offer **Remove pairing** with a confirmation.

Local test configs for this pass (git-ignored): Streaming Rig uses fixed PIN
`246810` with auto approval; Editing Station uses `pairing = "disabled"` with
auto approval. Both servers were rebuilt in release mode; the APK was rebuilt and
reinstalled (`adb install -r`). PIN values here are test-only.

| Flow | Result | Evidence |
|---|---|---|
| Config validation and `--check` | ✅ Pass | Fixed PIN parses; `--check --pairing-pin` shows `fixed PIN set` and never prints the PIN; `--pairing disabled --pairing-pin …` exits 2 with a clear error |
| Pair with fixed PIN from config (246810) | ✅ Pass | Pairing screen → PIN → `pairing approved; token issued` → deck `Streaming 15` |
| Remove pairing on the client | ✅ Pass | Confirm dialog → toast (legacy copy “Pairing forgotten. You can pair this PC again.”; current build says “Pairing removed.”) → card shows **Not paired**; server logged `session closed … exit=Disconnected` |
| Re-pair after removal with the same fixed PIN | ✅ Pass | Same PIN accepted; server logged `pairing approved`; no rotation; deck loaded |
| Fixed PIN via CLI override (`--pairing-pin 482913`) | ✅ Pass | Editing Station started with a disabled config + CLI override → pairing screen → 482913 accepted → session authenticated |
| Server-side list/unpair | ✅ Pass | `--list-paired` showed the phone; `--unpair <uuid>` removed it; restart loaded `paired_clients=0`; reconnect with old token logged `hello presented a token that is not paired; requesting pairing` and the app showed the PIN screen |
| Reconnect after server-side unpair | ✅ Pass | Entered the fixed PIN 246810 again → approved → session authenticated |
| No-PIN mode (`--pairing disabled`) | ✅ Pass | Server banner `pairing: DISABLED`; no PIN printed; card showed **No PIN required**; tapping connected with no PIN screen; server logged `session authenticated` with no pairing |
| No-PIN reconnect/switch | ✅ Pass | Switched to the paired Streaming Rig (token auth), then back to Editing Station (no PIN) — both reconnected |
| Existing flows/tests | ✅ Pass | `cargo test --workspace --exclude streamdeck-client` green (server lib 36, loopback 2 + 1 ignored, console e2e 1); `cargo fmt --all --check` clean; frontend and APK builds green |

| | |
|---|---|
| ![Fixed PIN pairing](assets/validation/17-fixed-pin-pairing.jpg) **17 — Fixed PIN pairing** | ![Remove pairing confirmation](assets/validation/18-remove-pairing-confirm.jpg) **18 — Remove pairing** |
| ![Pairing removed](assets/validation/19-pairing-removed.jpg) **19 — Removed** (toast + Not paired) | ![Server unpair requires re-pairing](assets/validation/20-server-unpair-requires-repair.jpg) **20 — Server-side unpair** (old token rejected → PIN screen) |
| ![No PIN required](assets/validation/21-no-pin-required.jpg) **21 — No PIN required** (open access) | ![No-PIN connected](assets/validation/22-no-pin-connected.jpg) **22 — Connected without PIN** |

Notes:

- After an open-access connection the client pins the server fingerprint (with
  no token) and shows **Paired** / **Remove pairing**; removing that pairing only
  clears the local pin. Reconnecting still requires no PIN while `pairing =
  "disabled"`.
- The fixed-PIN wrong-attempt lockout was covered by unit tests
  (`fixed_pin_locks_after_wrong_attempts_then_recovers`), not by deliberately
  locking out the real device. The `--check`/`--unpair`/`--list-paired` CLI paths
  were exercised both offline and against the live phone.
- The pairing-controls screenshots show the legacy toast copy “Pairing
  forgotten.”; the current build (profile-sync pass) uses “Pairing removed.” —
  a copy-only change validated by the frontend build.
- Previously installed app pairing data was absent at the start of this follow-up
  (both servers showed **Not paired**), so pairing was performed fresh; the
  remove/re-pair tests above were then executed end-to-end.

## Follow-up: profile sync (2026-12-17)

**Reported issue:** a key added in the Windows app did not appear in the Android
app. Root cause confirmed from the data: profiles were client-owned, so the
Windows edit lived only in `%APPDATA%\com.streamdeck.client\profiles.json`
(Streaming 15 changed to 5×8 with an added `Placeholder` key) while Android still
had the original 3×5 Streaming 15. The server had no profile state to broadcast.
Action state, pairing, and execution were unaffected.

**Fix (protocol v2):** server-authoritative shared profiles per PC server.
`HelloAccepted.profiles` carries the initial set; profile save/delete/activate/
import RPCs and one-time bootstrap are validated/persisted in
`<data>/shared_profiles.json`; every accepted change broadcasts `ProfilesChanged`
to all connected clients. Client `profiles.json` is now a cache; the UI shows
**Synced live to every client connected to this PC** in the profile manager/editor
and requires a connection for profile mutations.

**Migration:** the Windows local profile (with the user's added key) was backed up
and seeded into both test servers with the new offline CLI before clients
reconnected:

```powershell
streamdeck-server --import-profiles target\user-windows-profiles-backup.json --data-dir .streamdeck-device2
streamdeck-server --import-profiles target\user-windows-profiles-backup.json --data-dir .streamdeck-device
```

Both servers loaded 3 shared profiles, revision 1, active Streaming 15 (5×8,
16 keys: 15 actions + the added placeholder).

| Flow | Result | Evidence |
|---|---|---|
| Migration of the Windows-added key to Android | ✅ Pass | Android connected to Editing Station and showed **Streaming 15 · 5×8** with the added Placeholder key; no edit was needed on the phone |
| Shared active profile: Android → Windows | ✅ Pass | Android selected Studio 32; server rev 2; Windows automatically switched to Studio 32 (no reconnect) and updated its preferences |
| Shared active profile: Windows → Android | ✅ Pass | Windows selected Studio 32 via the UI; server rev 5; Android automatically switched to Studio 32 |
| Live key add: Android → Windows | ✅ Pass | Android added a placeholder key (slot 17) and saved; server rev 4; Windows `profiles.json` changed 16 → 17 keys and its deck rendered the new key live; no reconnect |
| Live key add: Windows → Android | ✅ Pass | Windows added a “From Windows” placeholder (slot 18) and saved; server rev 7; Android displayed it immediately (18 keys, 5×8) |
| Live key removal | ✅ Pass | Windows cleared both test keys; server rev 8; Android removed them live, leaving the user's original placeholder |
| Server restart persistence | ✅ Pass | Editing Station restarted; loaded `shared_profiles=3 profiles_revision=8`; Windows and Android reconnected and retained the same set/active profile |
| Local caches converge | ✅ Pass | After sync, both clients' `profiles.json` contain Streaming 15 (5×8, 16 keys), Studio 32, Control 40; server-specific active profile is Streaming 15 |
| Existing behavior/tests | ✅ Pass | `cargo test --workspace --exclude streamdeck-client` green (protocol 40+1, server 42 + 3 loopback + 1 console e2e, client-core 36, engine 46); frontend/Windows/APK builds green |

| | |
|---|---|
| ![Windows profile with added key before sync](assets/validation/23-windows-before-sync.jpg) **23 — Before:** Windows had the added key | ![Android before sync](assets/validation/24-android-before-sync.jpg) **24 — Before:** Android still had 3×5 |
| ![Android after sync](assets/validation/25-android-after-sync.jpg) **25 — After migration:** the Windows-added key appears on Android | ![Android-added key live in Windows](assets/validation/26-android-key-live-in-windows.jpg) **26 — Android → Windows:** the added key appears live on the Windows deck |
| ![Windows-added key live in Android](assets/validation/27-windows-key-live-in-android.jpg) **27 — Windows → Android:** “From Windows” appears live | ![Active profile switch synced](assets/validation/28-profile-switch-synced.jpg) **28 — Shared active profile:** Windows followed Android to Studio 32 |
| ![Shared profile editor](assets/validation/29-shared-profile-editor.jpg) **29 — Shared editor:** Android profile editor with sync copy | ![After server restart](assets/validation/30-sync-after-server-restart.jpg) **30 — After restart:** persisted profile and user's original key |

**How the Windows side was exercised.** The Windows client was built, launched,
and driven through WebView2's remote-debugging port (CDP) for the profile-sync
pass: connect, open the editor, add/remove keys, save, and switch active profile.
Its rendered window was captured with `PrintWindow` (screenshots 23, 26–28).
Remote debugging was enabled only for testing (env
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`); the client was relaunched without it at
handoff. The Windows UI proved it receives and sends live updates through the
same server protocol as Android.

**Notes and limits:**

- Profiles are shared **per server instance**, not synced across separate PCs; the
  two test servers were seeded identically, but later edits are per server.
- A server with no `shared_profiles.json` adopts the first connecting client's
  local set (`profiles_bootstrap`); that migration path preserves local edits.
  Offline profile-editing UI mutations are refused while disconnected, and
  concurrent edits are last-writer-wins per operation (revision broadcast, no
  per-key merge).
- Server action definitions (`[actions]`/`[[scripts]]`) are still loaded at
  server startup: adding a new server action requires a restart. Profile/key
  changes sync live; a catalog hot-reload was not implemented.
- Revision trail during testing: seed=1; Android Studio 32 switch=2; back to
  Streaming 15=3; Android added key=4; Windows Studio 32=5; back to Streaming
  15=6; Windows added key=7; cleanup=8. Both test servers were seeded at 1.

## Follow-up: action builder and inline scripts (2026-12-17)

**Request:** add Stream Deck-style per-key action options to the key list, keep
the existing app design, let users write script code directly in an editor (no
external script files), and include everything in one export file so import
restores runnable actions.

**Implemented (protocol v3):**

- Grouped Action list in the profile editor: saved **Custom actions**, config
  **Server actions**, and **Create** categories — Script (inline
  Python/PowerShell/sh/bash), Multi-action, Hotkey, Text, Open website, Open
  application/file, Wait, Close window (Alt+F4), Play/pause, Next/previous track,
  Volume up/down, Mute, and Switch profile.
- Inline script editor (language, code, timeout) and dynamic multi-step builder
  (steps run top-to-bottom; failure stops the action) inside the existing
  inspector. Title/label/icon/color overrides and placeholders remain.
- Custom action definitions + inline source live in the shared deck state
  (`shared_profiles.json`), compile into the action catalog live
  (`catalog_changed`), and are included in the one-file `ProfileBundle` export.
  Import installs/compiles them; `--import-profiles` covers offline migration.
- `Save profile` saves dirty custom actions first, then the profile. Custom
  actions can be deleted from the inspector (keys bound to them are cleared and
  the profile auto-saved); imported code never auto-runs on import.
- Server-side execution: inline sources materialize to managed files under
  `<data>/custom_scripts/` and run through the existing hardened script runner
  (timeouts, tree-kill, bounded logs). Open URL / launch / switch-profile steps
  use a new server `SystemExecutor`; config actions can use them too.

| Flow | Result | Evidence |
|---|---|---|
| Action list/options | ✅ Pass | Inspector showed `<optgroup>` groups: Custom actions, Server actions (16), and Create groups with 15 templates; selecting Script created a draft bound to slot 17 |
| Inline script editor + save | ✅ Pass | Created **Inline Script Demo** (Python) in the Windows editor, saved; server rev 10→11, catalog recompiled, key appeared; pressing ran the PC script (`ui-inline-ok`, exit 0, toast “Action completed.”) |
| Live sync to Android | ✅ Pass | Rebuilt protocol-v3 APK connected to Editing Station and displayed **Inline Script Demo** on Streaming 15 without edits; pressing the Android key ran the same PC script |
| One-file export includes code | ✅ Pass | `Profiles → Export` produced a 13,167-byte JSON with 3 profiles + `custom_actions`; the action's `steps[0].code` contained the inline Python source (screenshot 32) |
| Import restores runnable actions | ✅ Pass | Windows switched to **Streaming Rig** (fixed PIN `246810`), imported the exported bundle via Profiles → Import (Merge); Streaming Rig rev 2 installed **Inline Script Demo** + 17-key Streaming 15; pressing the imported key executed the script on that server |
| Multi-action builder | ✅ Pass | Built **Multi-action Demo** on Streaming Rig (script A + wait 200 ms + script B), saved, pressed; both outputs written (`multi-a-ok`, `multi-b-ok`) and run succeeded |
| Delete custom action | ✅ Pass | Created a temporary Wait action on Editing Station, then deleted it from the inspector; server rev 15, catalog/custom list dropped it, bound key cleared, profile auto-saved |
| Persistence/recompile | ✅ Pass | Automated loopback test covers bootstrap → save → execute → import → save → delete → server restart → execute; 43 server unit + 8 loopback tests green |
| Regressions | ✅ Pass | Existing macro/script/toggle/pairing/profile tests green; frontend + Windows + Android builds green |

| | |
|---|---|
| ![Action builder editor](assets/validation/31-action-builder-editor.jpg) **31 — Action builder:** streaming keys, grouped Action list, custom action editor, Delete action | ![Export includes inline script](assets/validation/32-export-includes-inline-script.jpg) **32 — One-file export:** `custom_actions` with inline `code` included |
| ![Android live custom action](assets/validation/33-android-live-custom-action.jpg) **33 — Live on Android:** Windows-authored inline script key appears and runs | |

**What is and is not covered from the Stream Deck action reference:**

- **Implemented:** inline script, multi-action, hotkey, text, open website, open
  application/file, wait/delay, close window (Alt+F4), play/pause, next/previous
  track, volume up/down, mute, switch profile; delete action; live catalog sync;
  one-file export/import with code.
- **Not implemented yet:** folders and pages (create folder, previous/next/go-to
  page, page indicator), multi-action switch, random action, key logic,
  soundboard (play/stop sound), hardware/system controls (timer, brightness,
  sleep, show/hide virtual deck), custom image icons, press/hold/release or
  double-tap triggers, per-key parameters, third-party plugin/marketplace
  actions, and an in-app “Test” button or log viewer.

**Notes and limits:**

- Custom actions are **per server instance**; config actions/scripts remain
  PC-specific and are not exported. Inline script source is exported by design,
  so treat exported bundles as executable content. Any paired client can author
  actions; the PC approval/roles model for authoring is future hardening.
- After the script pass, the user removed **Inline Script Demo** from Editing
  Station and created their own **Open website** action (`https://google.com`,
  slot 17) from the Android app; pressing it executed the `open_url` system step
  successfully. That key/action is preserved. **Streaming Rig** still contains
  the test artifacts **Inline Script Demo** and **Multi-action Demo** (slots 17
  and 18); remove them from the editor via **Delete action** if desired. The
  user's original `Placeholder` remains at slot 16 on both servers.
- The exported bundle was saved from the UI to `target/ui-export-utf8.json` for
  inspection. Revision trail: Editing Station rev 9 → 10 → 11 (script action +
  profile) → 13 (temporary Wait action + profile) → 15 (Wait deleted) → 16 → 17
  (user deleted Inline Script Demo) → 18 → 19 (user created/ran Open website) →
  20 → 21 (Hotkey recorder test action + profile) → 22 → 23 (Hotkey action
  deleted; Open website preserved); Streaming Rig rev 1 → 2 (import) → 4
  (multi-action + profile).
- Config `[actions]`/`[[scripts]]` still need a server restart; app-authored
  actions compile and sync live (this closes the earlier catalog hot-reload gap
  for app-authored actions only).

## Follow-up: hotkey recorder (2026-12-17)

**Request:** the Hotkey step's **Key chord** should be recorded, not typed. Click
the field, get a modal that says it is listening, press the combination, then
click **Save**; the Save click must not become part of the combination.

**Implemented:**

- The **Key chord** field is now a button; clicking it opens a dedicated
  **Record hotkey** listening modal (nested above the profile editor) with a
  pulsing *Listening for keys…* area, live modifier preview (`Ctrl + Shift + …`),
  captured chord preview (`Ctrl + Shift + F9` + canonical `ctrl+shift+f9`), and
  **Cancel** / **Save**.
- Keys are captured from `keydown` with capture-phase listeners and mapped from
  `KeyboardEvent.code`/`key` to the app's chord vocabulary: letters, digits,
  F1–F20, numpad, arrows, Space/Tab/Enter/Backspace/Delete, Home/End/Page,
  CapsLock, punctuation, media keys, and volume keys. Browser shortcuts are
  suppressed while listening. Modifier-only input keeps Save disabled. Esc
  cancels the recorder without closing the profile editor.
- **Save is never part of the combination:** mouse clicks emit no keydown; key
  events whose target is a recorder control (`Cancel`, `Save`, close) are ignored
  by the capture handler; and Save unmounts the recorder. The Save button can
  also be activated with Enter/Space after tabbing to it; those keys are ignored
  for capture.
- Unsupported keys show an inline message and keep the previous capture. OS-level
  combinations (Alt+Tab, Alt+F4, Win+L, Ctrl+Alt+Del, …) are intercepted before
  the WebView sees them and cannot be recorded; the modal says so. Android needs
  a hardware keyboard for recording (the modal notes this).

| Flow | Result | Evidence |
|---|---|---|
| Open recorder | ✅ Pass | Clicking **Key chord** opened **Record hotkey**; focus moved to the listening area; **Save** disabled until a key was captured; current `ctrl+shift+s` shown as context |
| Modifier-only input | ✅ Pass | Holding Ctrl showed `Ctrl + …` (listening preview) and kept **Save** disabled |
| Capture combination | ✅ Pass | Ctrl+Shift+F9 produced `Ctrl + Shift + F9` / `ctrl+shift+f9`; Save enabled |
| Save click excluded | ✅ Pass | Pressing Enter with the Save button as event target left the preview unchanged (`Ctrl + Shift + F9`); clicking Save closed the modal and the field showed only `Ctrl + Shift + F9` — no `enter`, `space`, or mouse tokens |
| Esc cancels safely | ✅ Pass | With focus on the listening area, Esc closed only the recorder; the profile editor remained open and unsaved state intact |
| Persisted/compiled chord | ✅ Pass | Saving the profile stored the Hotkey action with `steps[0].key = "ctrl+shift+f9"` and compiled it into the catalog (server rev 21); the temporary test action was then deleted (rev 23) |
| Regression/cleanup | ✅ Pass | The user-created **Open website** action (slot 17, `https://google.com`) was preserved and executed via `open_url`; final Editing Station state has no recorder test artifacts |
| Builds/tests | ✅ Pass | TypeScript/build green; Windows/Android rebuilt; Rust tests/format unchanged and green |

![Hotkey recorder](assets/validation/34-hotkey-recorder.jpg)

**Notes / limits:**

- Capture was validated through WebView2 DOM keyboard events (CDP synthetic
  `KeyboardEvent`s with `code`/modifier flags), not a physical keypress run;
  the mapping mirrors the app's accepted chord vocabulary.
- OS-reserved combinations cannot reach the WebView and remain uncaptured. There
  is no manual text fallback in the recorder yet; use an existing template/import
  if a reserved chord is required.
- Android's on-screen keyboard does not emit hardware key events; recording
  there requires a hardware keyboard.
- The temporary **Hotkey** test action created during validation was deleted after
  saving/compiling; Streaming Rig's earlier demo actions are untouched.

## Follow-up: wait-before delay fix (2026-12-17)

**Reported issue:** a **Mute** key with a Hotkey step `mute` and a 5000 ms delay
muted immediately; the delay did not appear to be respected.

**Root cause:** app-authored step `delay_ms` was compiled into the engine's
**after-step** delay. The order was `Mute → wait 5 s`, so the mute happened at
press time and the action merely stayed "running" for 5 s. The server logs proved
the delay executed: three Mute runs on Editing Station lasted 5014, 5004, and
5009 ms (started 23:42:07, 23:42:15, 23:42:25), yet the audible mute occurred
immediately at the start.

**Fix:**

- The custom-action compiler now emits `Wait { ms: delay_ms }` **before** the
  step and sets the engine step's post-delay to 0. A Hotkey step `mute` with
  `delay_ms = 5000` compiles to `Wait 5000 → Macro(key_tap mute)`.
- The editor field is renamed **Wait before (ms)** with helper text explaining
  the order; **Add step → Wait** remains for pausing after a step.
- Config-defined `[[actions.steps]]` keep their documented after-step
  `delay_ms`; only app-authored step delays changed.
- Existing stored actions (the user's Mute action, `delay_ms: 5000`) need no
  migration: the server compiles the new order from the same field.

**Validation:**

- New loopback test `custom_action_wait_before_delay_runs_before_its_step`:
  two inline Python steps each write an epoch-ms timestamp; step 2 has
  `delay_ms: 600`. The second timestamp is required to be at least 500 ms after
  the first (it measured ~650 ms), proving the wait happens before step 2 rather
  than after it. Full loopback suite: 6 passed, 1 ignored.
- Server rebuilt/restarted with the fix; shared state preserved the user's Mute
  action (`delay_ms: 5000`) and Open website action. Windows and Android clients
  were rebuilt with the **Wait before (ms)** label; the Mute action now waits
  five seconds before sending the mute key.

![Mute wait-before delay](assets/validation/35-mute-wait-before.jpg)

**Notes:** The delay fix is a compiler/UI change only; no wire shape change.
The existing Mute action stayed at `delay_ms: 5000`; after the server restart it
compiles to `Wait 5000 -> Macro(key_tap mute)`. The loopback timestamp test proves
the wait-before ordering; an audible check by pressing the Mute key after the
update is the final user-side confirmation.
The existing `delay_ms` field name is unchanged for compatibility, with
wait-before semantics for app-authored actions (documented in
[protocol §7.4](./protocol.md#74-custom-actions-and-inline-scripts-v3) and
[ADR-0007](./adr/0007-in-app-actions-and-inline-scripts.md)).

## Follow-up: on-key countdown (2026-12-17)

**Request:** "when there is a delay > 0 show me the count down of that delay in
the place of the icon of the key."

**Implemented (protocol v4):**

- The engine now announces each wait: `ActionCountdown { action_id, remaining_ms
  }` at the start of every non-zero delay and `remaining_ms: 0` when it ends or is
  cancelled. This covers explicit **Wait** steps, app-authored **Wait before**
  delays (including Mute's `delay_ms: 5000`), and config action `delay_ms`.
- Countdowns are transient, separate from `StateRevision`, and included in
  `StateSnapshot.countdowns` (and `CatalogChanged` snapshots) so a client that
  connects/reconnects mid-wait restores the remaining time.
- The client projection anchors each countdown locally, ticks it every 250 ms,
  and exposes `KeyView.countdown_seconds = ceil(remaining_ms / 1000)`. The deck
  replaces the key's icon with that number (running border/pulse stay), updates
  the accessible label (`"5 seconds remaining, running"`), and restores the icon
  on the `0` event or local expiry.
- Protocol bump: **v4** (`ALPN streamdeck/4`, mDNS `pv=4`,
  `protocol_version=4`); server and all clients must be updated together. Old
  v3 peers cannot decode the new event and are hidden as incompatible.
- No effect on config action timing semantics: v4 only observes existing waits.

| Flow | Result | Evidence |
|---|---|---|
| Engine/loopback countdown events | ✅ Pass | New loopback test `action_delay_emits_countdown_events_in_order` (Wait 600 ms) reads raw events: `running=true` → `ActionCountdown(600)` → `ActionCountdown(0)` → `running=false` → `ExecutionFinished`. Engine test `wait_emits_countdown_and_snapshot_reports_remaining` verifies a mid-wait subscriber sees `remaining_ms` in its snapshot. |
| Client projection/tick | ✅ Pass | `countdown_events_tick_down_and_feed_key_views`: 5000 ms shows 5 → 4 → 1 → gone; reconnect snapshot `remaining_ms: 4200` seeds 5; explicit `0` clears immediately. |
| Windows live countdown | ✅ Pass | Temporary **Countdown Test** (Wait 5000 ms, slot 19) created in the editor; pressing it showed `5, 4, 3, 2, 1` in place of the icon, with the icon removed from the DOM (`hasIcon: false`) and the accessible label updating (`"3 seconds remaining, running"`). After the wait the icon returned and the run succeeded in 5003 ms. |
| Android live countdown | ✅ Pass | While the same run was started from Windows, the S25 Ultra displayed **4** in place of the Countdown Test icon (Windows showed **3** at the same moment), proving the countdown is server-broadcast and shared, not local-only optimism. |
| Mute action path | ✅ Pass (by construction) | The user's Mute action (`hotkey: mute`, `delay_ms: 5000`) compiles to `Wait 5000 → key_tap mute`, so it uses the exact same countdown signal exercised above. The Mute key was not pressed during this pass to avoid toggling the desktop audio state; pressing it now should show `5 … 1` then mute. |
| Cleanup/regression | ✅ Pass | Countdown Test deleted through the editor; final Editing Station state has the user's `Open website` + `Mute` intact. All tests green: protocol 46+1, engine 47, client-core 37, server 45 unit + 7 loopback (1 ignored) + 1 console e2e, fmt clean. |
| Builds | ✅ Pass | Server (v4), Windows client, and Android APK rebuilt; frontend typecheck/build green; bindings regenerated with `countdownSeconds`. |

![Android on-key countdown](assets/validation/36-on-key-countdown-android.jpg)

![Windows on-key countdown](assets/validation/37-on-key-countdown-windows.jpg)

**Notes / limits:**

- Countdowns display whole seconds (rounding up); sub-second waits briefly show
  `1`. For parallel runs of the same action, the most recently started countdown
  wins on clients.
- Countdown events are transient: restarting the server/clients mid-wait simply
  ends the wait; a reconnect snapshot still carries remaining time if the server
  is still in the wait.
- Protocol v4 is intentionally incompatible with v3 peers. Rebuild/install the
  server, Windows client, and Android APK together (done in this pass).

## Follow-up: folder action (2026-12-17)

> **View layout superseded:** the folder view described here (header Back, empty
> slots hidden) was changed in the next follow-up to always show the full grid
> with Back fixed as the first grid key and a key-count chip. The creation,
> navigation, edit and delete flows below remain valid; see [Folder grid, Back key
> and key count](#follow-up-folder-grid-back-key-and-key-count-2026-12-18).

**Request:** "add a folder action, like stream deck, if i add a folder and click on
it in the app it should open like a clear space no buttons or keys … all is empty
except for the back button it should always added by default to any folder inside."

**Implemented (protocol v5):**

- New Action-list template **Folder (empty page with Back button)…**. Selecting it
  adds a navigation-only folder action with a fresh folder profile ID; saving
  creates the empty folder page, saves the action, and binds the key in the
  current profile (root or another folder).
- Clicking the folder key opens the folder page **client-locally** (the shared
  active root profile is unchanged). Folder view hides the profile picker, shows
  **Back** in its header plus the folder name, hides all empty slots, and renders
  only keys that exist inside the folder. A newly created folder is therefore a
  clean empty space with just Back (no empty tiles, no keys).
- **Back is always rendered by the client** for every folder page (never stored
  as a key, never deletable) and pops one folder level; nested folders use the
  same stack. `Edit folder` opens the normal profile editor against the folder
  profile so keys can be added inside with all existing action types, including
  another folder.
- Folder pages are ordinary shared profiles (sync, export/import, persistence)
  but are hidden from the root profile picker and Profile Manager while a folder
  action references them. Deleting a folder action clears its keys and deletes its
  folder page unless another folder action still targets it; deleting a key/action
  inside a folder clears only that binding.
- Server side: `CustomActionStep::Folder { profile_id }` must be the action's only
  step; the compiler checks the target profile exists and compiles the action to a
  no-op, so a direct `Execute` cannot run or open anything on the PC. Folder keys
  are intercepted by clients before `Execute`.
- Protocol bump: **v5** (`ALPN streamdeck/5`, mDNS `pv=5`,
  `protocol_version=5`); server and all clients rebuilt together.

| Flow | Result | Evidence |
|---|---|---|
| Create folder | ✅ Pass | Folder template added a folder action; saving created an empty `Folder` profile (0 keys), the folder action (`folder → profile_id`), and bound the key at slot 19 in Streaming 15 (rev 32). Root profile picker listed only the three root profiles. |
| Open empty folder (Windows) | ✅ Pass | Clicking the Folder key showed the folder view with `Back`, title `Folder`, `keyTiles: []`, `emptyPlaceholders: 0`, no profile selector, and `Edit folder` in the header — an otherwise empty screen. |
| Add key inside folder | ✅ Pass | `Edit folder` → bound a Wait 2000 ms key at slot 1; folder view then showed only `Folder Key` at its grid position. Pressing it showed the 2 → 1 countdown (slot 0), then succeeded (run 2007 ms), proving actions inside folders execute normally. |
| Back | ✅ Pass | Back returned to the root Streaming 15 deck with the profile selector visible; no folder key state leaked. |
| Android folder page | ✅ Pass | Rebuilt v5 APK: tapping the Folder key on the S25 Ultra showed the same empty folder view (Back + Folder, no keys); tapping Back returned to the root deck. Folder view was client-local (Windows/Android navigated independently). |
| Delete/cascade | ✅ Pass | Deleting `Folder Key` inside the folder left the folder empty; deleting the Folder action from root cleared its key, removed the folder custom action, and removed the `Folder` profile. Final Editing Station state: 3 profiles, custom actions `[Open website, Mute]`, Streaming 15 = 18 keys (rev 45). User actions preserved. |
| Tests/builds | ✅ Pass | Protocol 47+1, engine 47, client-core 37, server 45 unit + 8 loopback (1 ignored) + 1 console e2e; frontend/Windows/Android builds green; fmt clean. New loopback test covers folder target validation + no-op execute. |

![Empty folder (Windows)](assets/validation/38-folder-empty-windows.jpg)

![Folder with a key inside (Windows)](assets/validation/39-folder-with-key-windows.jpg)

![Folder page (Android)](assets/validation/40-folder-android.jpg)

**Notes / limits:**

- Navigation is client-local by design: two clients can browse different folders
  at once, and opening a folder does not switch the shared active profile. A
  reconnect/reload returns to the root deck.
- Folder pages are profiles with the same grid rules; empty slots are hidden in
  folder view but shown for placement in the editor. Back is a fixed header
  control (no per-folder custom back label/icon).
- Nested folders are implemented with the same folder stack (Back pops one
  level); only one folder level was exercised live in this pass.
- Folder pages are shared and bundled with export/import like any profile; export
  includes the folder page plus its folder action. Export/import of a folder
  bundle was not separately exercised in this pass.
- Protocol v5 is intentionally incompatible with v4 peers; rebuild server,
  Windows client, and Android APK together (done).

## Follow-up: folder grid, Back key and key count (2026-12-18)

**Request:** "i want you to always show the grid and the number of keys configured
in general, but in that empty grid always Back button when i'm inside a folder,
for now the folder inside there is no grid just the key i created."

**Implemented (client-only, protocol stays v5):**

- Folder view now always renders the **full grid** (same density/empty tiles as
  the root deck). The **Back** key is a fixed first grid cell, always present on
  every folder page, including empty folders and full grids. It is rendered by
  the client, never stored, and never deletable.
- Folder page keys are stored with slot 1 reserved for Back; the UI displays
  stored key slot `n` at cell `n + 1`. A legacy folder page that already used the
  first cell keeps its key (it moves to the second cell) — no data migration and
  no data loss. The folder page's stored keys/rev are unchanged until the user
  edits and saves.
- The folder editor shows slot 1 as a disabled **Back** cell with an `Always`
  badge and a hint ("slot 1 is the fixed Back key … put your keys in slot 2
  onward"); it cannot be selected or bound. Existing keys are shifted one cell
  for display and mapped back on save.
- Both root and folder headers now show a **key-count chip**: `configured keys /
  grid slots` (for example root `19 / 40 keys`, folder `1 / 40 keys`). The fixed
  Back key is not counted as a configured key.
- The header Back button was removed; Back lives inside the grid. A fallback Back
  button is still shown if a folder page was deleted externally.
- No server or protocol change: folder step, pages and sync remain protocol v5.
  Only the Windows and Android clients were rebuilt.

| Flow | Result | Evidence |
|---|---|---|
| Root key count | ✅ Pass | Root Streaming 15 header showed `19 / 40 keys` (15 demo actions + Placeholder + Open website + Mute + user's Level 1 folder key). |
| User folder full grid | ✅ Pass | The user's existing **Level 1** folder (1 key: Open website in stored slot 1) opened as a full 5×8 grid: `Back` at cell 1, `Open website` at cell 2, **38 empty cells**, title `Level 1`, count `1 / 40 keys`, no header Back, no profile selector. User's stored folder profile was unchanged (`key slot 0`, 1 key, rev 49). |
| Folder grid Back | ✅ Pass | Clicking the grid `Back` key returned to the root deck (`19 / 40 keys`, profile selector visible). On the S25 Ultra, tapping Back in the same grid position also returned to the root deck. |
| Folder editor reservation | ✅ Pass | `Edit folder` showed slot 1 as disabled `Back · Always`, slot 2 as `Open website` (selected), slots 3+ empty, with the folder hint. Closing without saving left the stored folder profile and revision untouched. |
| Android | ✅ Pass | Rebuilt APK displayed the same full grid for Level 1: Back + Open website + 38 empty slots, `1 / 40 keys`; grid Back returned to root. |
| Tests/builds | ✅ Pass | Client-only change; protocol 47+1, engine 47, client-core 37, server 45 unit + 8 loopback (1 ignored) + 1 console e2e all green (server untouched); frontend typecheck/build green; Windows/Android rebuilt; fmt and docs links clean. |

![Folder grid with Back and key count (Windows)](assets/validation/41-folder-grid-windows.jpg)

![Folder grid on Android](assets/validation/42-folder-grid-android.jpg)

**Notes / limits:**

- Folder pages reserve the first grid cell for Back, so a folder grid holds at
  most `cells - 1` configured keys; the key-count chip's denominator remains the
  grid cell count (Back is not a configured key). Configuring capacity is
  reflected by the editor allowing slots 2..N only.
- Legacy folder keys are displayed shifted one cell; their stored slot values
  are not rewritten unless the folder is edited and saved. A key stored in the
  last grid cell is moved to a free display cell (edge case; no data loss).
- Back is fixed UI: no custom Back label/icon/position; the grid Back is always
  the first cell.

## Follow-up: key drag-and-drop and Home key (2026-12-18)

**Request:** "if i hold on a key and move i should drag and drop it in the chosen
place in the grid, also if i go more then one level in folders add a key Home to
get me to the main level."

**Implemented (client-only; protocol stays v5, server untouched):**

- **Drag & drop in the profile/folder editor:** pointer events (`pointerdown` /
  `pointermove` / `pointerup`, with pointer capture) make any configured key or
  placeholder draggable by mouse or touch. After a 6 px movement threshold the
  source tile dims and the cell under the pointer is highlighted; releasing on an
  empty cell **moves** the key, releasing on another key **swaps** the two.
  Dropping outside the grid or on a fixed Back/Home cell cancels. The drag updates
  the editor state only — **Save profile** persists it; closing without saving
  discards it. Because folder editors display keys shifted by the reserved
  navigation cells, saving maps moved keys back to stored slots correctly.
- **Home key for nested folders:** Back is always grid cell 1; when folder depth
  is greater than one, **Home** is added as fixed grid cell 2 and jumps straight
  to the root deck. Back still pops one level. At depth 1 there is no Home (Back
  already returns to the main level). Folder keys are displayed after the fixed
  cells: offset 1 at depth 1, offset 2 at depth 2+; the editor reserves the same
  slots (slot 1 Back; slot 2 Home when nested) and shows them as disabled
  `Always` cells. A folder page's stored keys are not rewritten by nesting depth.
- Nested folders were already supported by the folder stack; this pass validated
  two levels live (Level 1 → Folder 2) and Home at depth 2.

| Flow | Result | Evidence |
|---|---|---|
| Drag to empty cell (Windows, saved) | ✅ Pass | Temporary **Drag Test** folder (root slot 21) bound existing Open website at display slot 2 and Mute at slot 3. Editor drag moved Open website to display slot 6; after Save the stored folder keys were Mute slot 2 (stored 1) and Open website slot 5 (stored 4), and the folder view showed Back, Mute in cell 3 and Open website in cell 6. |
| Drag onto occupied cell = swap (Windows, saved) | ✅ Pass | Dragging Mute (display slot 3) onto Open website (display slot 6) swapped them in the editor; after Save, stored keys were Open website slot 2 (stored 1) and Mute slot 5 (stored 4); folder view showed the swap. |
| Real touch drag (Android) | ✅ Pass | In the Android root editor, an `adb input swipe` holding **My Script Hello** (slot 20) and releasing on **Level 1** (slot 19) swapped the two tiles (editor showed My Script Hello selected at 19, Level 1 at 20, title "unsaved changes"). Closing without saving left the server at rev 70 with the original slots. |
| Home/Back navigation | ✅ Pass | User's **Level 1** (depth 1): Back, Open website, Folder 2 — no Home, 37 empty. Its **Folder 2** (depth 2): Back + Home, 0 / 40 keys, 38 empty. Grid Home returned to the root deck (`20 / 40 keys`); Back from Folder 2 returned to Level 1; Back from Level 1 returned to root. Android showed the same Back + Home on Folder 2 and Home returned to root. |
| Cleanup / user data | ✅ Pass | Drag Test folder/action deleted; no custom actions orphaned (only existing actions were bound). No stored folder keys were rewritten by drag/depth. Final state (rev 70) keeps the user's Level 1 (Open website, Folder 2), Folder 2, My Script Hello (restored at root slot 20), and their earlier actions. |
| Tests/builds | ✅ Pass | Client-only change: protocol 47+1, engine 47, client-core 37, server 45 unit + 8 loopback (1 ignored) + 1 console e2e unchanged and green; frontend typecheck/build green; Windows and Android rebuilt; `cargo fmt --check` and docs links clean. |

![Nested folder with Home key (Windows)](assets/validation/43-folder-home-windows.jpg)

![Nested folder with Home key (Android)](assets/validation/44-folder-home-android.jpg)

![Hold-drag swap in the Android editor](assets/validation/45-editor-drag-android.jpg)

**Notes / limits:**

- Drag & drop is scoped to the open editor: no dragging between profiles,
  folders, or servers, and no keyboard-only reorder fallback. It starts after a
  6 px move (no long-press timer); draggable tiles use `touch-action: none`, so
  swiping on a bound key drags it rather than scrolling — scroll the editor from
  empty cells, headings, or margins.
- Windows drag tests drove DOM `PointerEvent`s through WebView2 (source event
  handlers, target hit-testing, swap/move and save mapping); the same handlers
  were exercised with a real Android touch swipe via `adb input swipe`. A physical
  mouse drag was not separately recorded.
- Fixed navigation cells (Back, Home) are never drag sources or drop targets.
  The drag is an unsaved edit until Save profile.
- Home appears only at depth 2+ (cell 2); it always goes to the root deck, while
  Back pops one level. Neither Back nor Home can be renamed, moved, or bound.
- Nesting validation was two levels (root → Level 1 → Folder 2); deeper stacks
  use the same code path but were not separately exercised. Folder export/import
  of nested pages was not separately exercised.
- While preparing the drag test an empty-slot assumption was wrong because the
  user had just added **My Script Hello** at root slot 20; the temporary folder
  briefly replaced that key. It was removed and the My Script Hello binding was
  restored before the drag tests; the final state above was verified from
  `shared_profiles.json`.

## Follow-up: My Script Hello failure (2026-12-18)

**Report:** "my script hello not working test it."

**Root cause (confirmed from server logs):** the action **My Script Hello** was
stored as `language: "bash"` with Python code:

```python
print("Hello from StreamDeck")
```

On this Windows PC, `bash` resolves to the WSL launcher, and WSL has no installed
distribution. Each press exited with code 1 and emitted 504 bytes of UTF-16 text
on stdout: `Windows Subsystem for Linux has no installed distributions.` Five
failed runs were recorded (00:49:13, 00:49:19, 00:49:25, 00:49:30, 01:00:21);
the runner and UI behaved correctly (exit 1 → error flash/toast). This was not a
server or runner bug — the selected language, the code, and the installed
interpreters did not match.

**Fix:**

- Edited **My Script Hello** in the profile editor: changed **Language** from
  `bash` to **Python** and kept the existing code unchanged; saved the action and
  profile. `shared_profiles.json` now stores `language: "python"` with the same
  code (rev 73). The action's key position was not changed by this fix.
- Added a warning in the script editor when `sh`/`bash` is selected: on Windows
  those need Git Bash or WSL; if bash is unavailable the run exits non-zero, so
  use Python or PowerShell, and make sure the code matches the selected language.
  Windows and Android clients were rebuilt with this hint.

| Check | Result | Evidence |
|---|---|---|
| Before (bash + Python code) | ❌ Failed as expected | Runs at 01:00:21 exited 1 in 62 ms; stdout tail `Windows Subsystem for Linux has no installed distributions.`; UI error flash/toast. |
| After (Python) | ✅ Pass | Pressing **My Script Hello** at 01:02:43: `run started` → `script finished status=Exited exit_code=Some(0) duration_ms=44 stdout_bytes=23` → stdout tail `Hello from StreamDeck` → `run succeeded duration_ms=51`; UI showed **DONE** on the key and toast **“Action completed.”** |
| Repeat press | ✅ Pass | Second press also succeeded; DONE badge and “Action completed.” toast captured. |
| State | ✅ Pass | Rev 73; My Script Hello language now `python`; code unchanged; no other action/profile changed. The user had moved its key to root slot 21 (slot 20 empty) before this fix; that position is preserved. |

![My Script Hello now succeeds](assets/validation/46-my-script-hello-fixed.jpg)

**Notes / limits:**

- The script editor does not probe installed interpreters before saving; choosing
  an unavailable language remains allowed and fails at run time (the server logs
  preflight warnings and the run's exit code). The new inline warning explains the
  Windows sh/bash requirement.
- `bash` on this machine is the WSL launcher with no distribution; Git Bash was
  not on PATH. If bash scripts are needed later, install WSL or Git Bash, or use
  `sh`/PowerShell/Python as appropriate. The config's demo `sh` action has the
  same Windows limitation.

## Follow-up: bash scripts and visible console (2026-12-18)

**Request:** "i added a bash script and selected bach is not openning the bash
console to show me the script executed, test it and see."

**What the user had:** an inline **My Script Hello** action set to `language:
bash`:

```bash
#!/usr/bin/env bash

echo "Hello, World!"
sleep 3
exit 0
```

**Two problems found:**

1. **Bash resolved to the WSL stub, not Git Bash.** On this Windows PC `bash` on
   PATH is `%LOCALAPPDATA%\Microsoft\WindowsApps\bash.exe`; WSL has no installed
   distribution, so runs exited 1 with `Windows Subsystem for Linux has no
   installed distributions.` Git for Windows **was** installed
   (`C:\Program Files\Git\bin\bash.exe`), but the resolver only tried `bash`.
2. **Git Bash rejected the runner's script path.** After preferring Git Bash, the
   first run still exited 127 with:
   `/usr/bin/bash: ?C:UsersdevtipsDocumentsStreamDeckv2.streamdeck-device2custom_scriptssdinline.a4.s0.sh: No such file or directory`.
   The runner passed a canonicalized Windows verbatim path (`\\?\C:\...`); Git
   Bash strips the backslashes, producing an invalid path.

**Fixes (server-side; protocol stays v5):**

- `streamdeck-script` now detects Git for Windows (`find_git_bash`, via the
  `git` executable / standard install locations) and tries `Git\bin\bash.exe`
  and `Git\usr\bin\bash.exe` for `bash` (and `sh`) **before** PATH `bash`/`sh`;
  PATH/WSL remains the fallback.
- For `sh`/`bash` on Windows the runner passes a forward-slash path with the
  `\\?\` prefix stripped (`C:/...` or `//server/share/...`), which Git Bash opens
  correctly.
- Managed inline **sh/bash** scripts now open a visible **Git Bash console**
  window at run start. A small viewer script prints “StreamDeck - bash console /
  Waiting for the script to finish…”, waits for the run's transcript, prints
  action name, language, result, exit code, duration, stdout and stderr, then
  “Press Enter to close this window.” The viewer is independent of the script's
  process tree; the runner still captures output for logs, applies timeout/cancel
  tree-kill, and drives the normal DONE/error feedback. The console stays open
  after the run for reading; it opens even if the run fails before execution and
  shows the failure.
- Config-defined scripts and Python/PowerShell inline scripts stay headless;
  non-Windows hosts keep the previous headless behavior (no console viewer).
- The script editor's Windows note was updated: sh/bash use Git Bash
  (auto-detected) or WSL, a bash action opens a console window, and Python or
  PowerShell should be used if neither shell is installed.

| Check | Result | Evidence |
|---|---|---|
| Before fixes | ❌ Failed | 01:09:44 run: bash → WSL stub → exit 1, stdout `Windows Subsystem for Linux has no installed distributions.` |
| Git Bash preferred, first attempt | ❌ Path bug found | 01:14:54 run: exit 127, stderr `/usr/bin/bash: ?C:Usersdevtips…sdinline.a4.s0.sh: No such file or directory` (verbatim `\\?\` path mangled). Console viewer opened but showed the failure only after the path fix was tested. |
| After path conversion + viewer | ✅ Pass | Pressing **My Script Hello** at 01:16:29 opened a **StreamDeck Bash Console** window immediately (“Waiting for the script to finish…”), then: `run started` → `script finished status=Exited exit_code=Some(0) duration_ms=3050 stdout_bytes=14` → stdout tail `Hello, World!` → `run succeeded duration_ms=3085`. The console then showed `StreamDeck - My Script Hello`, `Language: bash / sh (Git Bash)`, `Result: success (exit code 0)`, `Duration: 3050 ms`, `---- output ----`, `Hello, World!`, and `Press Enter to close this window.` |
| Console stays open / independent | ✅ Pass | The window persisted after the run completed (waits for Enter/close); the action itself completed in ~3.1 s, not blocked by the viewer. Closing the viewer does not affect the run lifecycle; transcripts are written for success and failure. |
| State | ✅ Pass | User's My Script Hello remains `language: bash` with their `#!/usr/bin/env bash` / `echo "Hello, World!"` / `sleep 3` code, at root slot 21; no user data changed. Action now executes; console viewer opened. |

![Bash console showing the executed script](assets/validation/47-bash-console.jpg)

**Notes / limits:**

- Console windows are only opened for **app-authored inline sh/bash** actions on
  Windows with Git for Windows installed; config-defined shell scripts and
  Python/PowerShell remain headless. Shell scripts on Linux/macOS still run
  headless. If Git Bash is absent, sh/bash fall back to PATH/WSL (the previous
  behavior) and the editor hint tells the user to use Python/PowerShell.
- The console is a **viewer**: the script itself still runs through the captured,
  hardened runner. It shows “Waiting…” while running and the complete transcript
  after completion (stdout/stderr are not streamed character-by-character into
  the window). Viewer processes left open are independent; closing the window or
  pressing Enter ends them. Each run opens its own console window.
- The action name in the transcript comes from the compiled action; the console
  window title is fixed (“StreamDeck Bash Console”).

## Follow-up: installed application picker (2026-12-18)

**Request:** when adding a key/action, the **Application** option should show a
list of applications installed on the operating system and let the user choose
one instead of typing an executable path.

**Implemented:**

- **Server app discovery** (`apps.rs`): best-effort list of GUI applications,
  cached for 60 seconds:
  - Windows: Start-menu `.lnk` shortcuts resolved to their `.exe`/`.com` target
    (ProgramData + user Start Menu), plus packaged/UWP apps from `Get-StartApps`
    (launched as `explorer.exe` with `shell:AppsFolder\<AppID>`). Uninstallers,
    help/readme shortcuts, and shortcut targets that are not executables are
    skipped; names are de-duplicated.
  - Linux: `.desktop` launchers (`Name`/`Exec`) from standard application dirs.
  - macOS: `.app` bundles under `/Applications`, `/System/Applications`, and
    `~/Applications`, launched via `/usr/bin/open -a`.
  - Entries are bounded/sanitized and capped at 400.
- **Transport:** `HelloAccepted` now carries an optional `applications:
  [InstalledApplication]` (`{name, path, optional args[]}`). This is an additive,
  defaulted field — **no protocol bump**: old clients ignore it; new clients
  talking to an old server treat it as empty. Docs: [protocol §5.3](protocol.md).
- **Editor:** the **Open application / file** step has **Choose from installed
  applications…**. It opens a searchable modal (name/path/args), lists the
  count reported by the PC, marks the current target, and selecting an entry
  fills both **Application / file** and the launch arguments (e.g. UWP apps).
  Manual path entry remains available; if the list is empty the modal explains
  how to refresh or type a path. The list is cached up to 60 s; reconnect after
  that or restart the server to refresh.
- No change to the Launch execution path: the server still validates and spawns
  the chosen target/args directly (no shell).

| Check | Result | Evidence |
|---|---|---|
| List arrives from PC | ✅ Pass | `My Script Hello` etc. still work; Windows client reported **121 installed applications** in the picker (Start-menu exes + packaged apps such as Bloc-notes/Calculatrice). |
| Search/filter | ✅ Pass | Searching `bloc` narrowed to `1 of 121 applications` — `Bloc-notes · explorer.exe · shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App`. |
| Pick fills Launch fields | ✅ Pass | Selecting Bloc-notes closed the picker and set the Launch step to target `explorer.exe` with arguments `shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App`. |
| Launch chosen app end-to-end | ✅ Pass | Saved a temporary **Open application** action at root slot 22 (chosen Bloc-notes) and pressed it: server logged `run started` → `run succeeded` in 8 ms, and a Notepad window appeared (`Notepad` PID 7668, window `*streamline.log – Bloc-notes`). The temporary action was then deleted; user keys/profiles preserved. |
| Manual fallback / empty list | ✅ Pass | Path/args inputs remain editable; the picker explains the empty state and the list TTL; selecting an app with a comma in its args would need manual editing (none of the reported apps had commas). |
| Tests/builds | ✅ Pass | Server 45 unit tests (two new app-list tests), protocol 47+1, engine 47, client-core 37, server loopback 8 + 1 ignored + 1 console e2e; frontend typecheck/build green; Windows/Android rebuilt; fmt and docs links clean. |

![Installed application picker](assets/validation/48-app-picker.jpg)

**Notes / limits:**

- The list is **GUI applications** only: Start-menu shortcuts that resolve to
  `.exe`/`.com` plus packaged apps on Windows; console tools, services, drivers,
  and apps without launchers are not enumerated. App icons are not extracted;
  entries show the app name and path (plus arguments for packaged apps).
- The list is a **snapshot cached up to 60 seconds**, not a live query per
  open; reconnect after that or restart the server to refresh after installing
  apps. Linux `.desktop` and macOS `.app` enumeration are implemented but were
  not runtime-tested in this Windows pass.
- Shortcut arguments are intentionally not imported for Start-menu shortcuts
  (only packaged-app arguments are applied); a shortcut that needs custom flags
  can be edited manually in the Arguments field.
- An app selected here is launched by the existing direct-spawn Launch step;
  it is not run through a shell.

## Follow-up: selected app names the key (2026-12-18)

**Request:** "now when i select an application is working but i want the selected
app name will be the name used on the key."

**Change (client UI only; no protocol/server change):**

- Choosing an entry in **Choose from installed applications…** now updates the
  Launch step target/arguments **and the action name** in the same edit:
  `name = application.name` (trimmed, capped at 48 characters, matching the
  action-name field limit). Because a key without its own label shows its
  action's name, the key immediately reads the application's name.
- On the picker selection, the current profile's per-key label overrides for keys
  bound to this action are cleared, so the selected app name is what the key
  shows rather than a stale custom label. Label overrides in other profiles are
  left untouched. The name can still be edited manually afterwards.
- Rebuilt Windows and Android clients; server and protocol unchanged (v5).

| Check | Result | Evidence |
|---|---|---|
| Auto-name on pick | ✅ Pass | Existing user action **Open application** (target `C:\Program Files\Android\Android Studio\bin\studio64.exe`) was opened in the editor and Android Studio was re-picked. The action-name field changed from `Open application` to `Android Studio`, and the editor's key label changed to `Slot 20: Android Studio`. |
| Saved state | ✅ Pass | Save action + profile → server revision **85**; custom action `custom.94e9336e38a14fee` is named `Android Studio` with target unchanged; Streaming 15 key at slot 20 has `actionId` = that action and `label: null`; root now has **21 keys** (`21 / 40 keys`). |
| Key on the deck | ✅ Pass | Deck key row 4, column 5 shows **Android Studio** (screenshot 50); My Script Hello remains at slot 21; Open website, Mute, Level 1 and the placeholder are unchanged. |
| Existing action | ✅ Pass | The user's previously-configured Open application key was not deleted or recreated; only its action name was updated to the chosen app's name, so its target/launch behavior is preserved. |
| Android | ✅ Pass | Final APK (same app-name behavior) installed and connected; the key name comes from the shared action state, so Android shows Android Studio too. |

![Editor after picking Android Studio: action and key renamed](assets/validation/49-app-name-editor.jpg)

![Deck with the Android Studio key](assets/validation/50-app-name-deck.jpg)

**Notes / limits:**

- App names longer than the 48-character action-name limit are truncated; the
  full executable path is preserved in the Launch target.
- The picker clears per-key label overrides only in the profile being edited;
  a key with a custom label in another profile keeps that label. Renaming the
  action afterwards will still be reflected on keys that have no override.
- Choosing an app on a multi-step action renames the whole action after the app
  (it does not rename other steps).
- App icons are unchanged; only the key text/name follows the selected app.

## Follow-up: demo content removed (2026-12-18)

**Request:** "remove all demo actions script or keys, no demo needed anymore."

**What was removed:**

- **Demo catalog/actions:** the 16 built-in demo actions (`mic.toggle`,
  `obs.record.toggle`, `obs.replay.save`, `scene.next`, `brb.toggle`,
  `volume.down`, `volume.up`, `media.play_pause`, `macro.copy`, `macro.paste`,
  `macro.text`, `demo.python`, `demo.powershell`, `demo.shell`, `multi.demo`,
  `demo.fail`) and their 9 demo scripts are no longer part of the shipped config
  or action list. `config/server.example.toml` now ships with **0 actions and 0
  scripts**; the local Editing Station config was cleaned the same way.
- **Demo scripts:** `scripts/examples/` was removed; the folder is now an empty
  user-scripts location documented by `scripts/README.md`. The demo scripts were
  moved to `apps/server/tests/fixtures/demo/` and are used **only by automated
  tests** (never installed/advertised by a normal server). `tools/check_samples.py`
  and `tools/generate_starter_profiles.py` were removed with them.
- **Demo profiles/keys in the live deck:** Streaming 15's 15 demo keys were
  removed; the **Studio 32** and **Control 40** demo profiles were deleted. The
  user's keys were compacted to the top in their original order:
  `Placeholder` (user's own, kept), `Open website`, `Mute`, **Level 1** folder,
  **Android Studio**, `My Script Hello`. Level 1 / Folder 2 and all six custom
  actions are unchanged.
- **Starter presets:** `config/profiles/starter.json` and the embedded
  `crates/streamdeck-client-core/starter_profiles.json` are now **empty 15/32/40
  layout presets** (no demo bindings), so fresh installs start clean.
- **Streaming Rig demo server:** stopped; its demo-only data and local config
  were archived under `target/demo-archive-20261218-015740/` and removed from the
  live setup, so only **Editing Station** remains in discovery.
- **Tests:** loopback/config/runtime/console tests now load the dedicated fixture
  `apps/server/tests/fixtures/demo/server.toml` (16 actions / 9 scripts). The
  product `--check` validates the clean config (0 actions/0 scripts). Server unit
  tests are now **46** (new fixture test); other suites unchanged.

| Check | Result | Evidence |
|---|---|---|
| Catalog is demo-free | ✅ Pass | Editing Station starts with `actions: 0`, `scripts: 0`; the action dropdown lists only `Empty slot`, `Placeholder (label only)`, the six user custom actions, and the **Create** templates (Script, Multi-action, Hotkey, Text, Open website, Open application, Wait, Close window, media/volume, Folder, Switch profile) — no Mic/Record/Replay/Python/Shell/Multi/Fail Demo. |
| Demo keys removed | ✅ Pass | Streaming 15 now has **6 keys**: Placeholder, Open website, Mute, Level 1, Android Studio, My Script Hello (slots 1–6), header `6 / 40 keys`. Studio 32 and Control 40 are gone; profiles are Streaming 15, Level 1, Folder 2. |
| User data preserved | ✅ Pass | All six custom actions and their keys/values are intact (Open website URL, Mute hotkey + wait-before, Level 1/Folder 2 folders, My Script Hello bash script, Android Studio target). Revision 85 → **86**. |
| Mobile + desktop agree | ✅ Pass | Windows and Android both show the clean 6-key Streaming 15 deck; Android's server picker lists only **Editing Station** (Streaming Rig demo server gone). |
| Fresh-install starter | ✅ Pass | Starter bundle and embedded copy contain 3 empty 15/32/40 presets; `starter_bundle` test asserts no bindings; client-core seed test still passes. |
| Tests/builds | ✅ Pass | Server 46 unit + 8 loopback + 1 ignored + 1 console e2e; protocol 47+1; engine 47; client-core 37; script 5+21; fmt clean; Windows/Android rebuilt with clean starter; `--check` clean for product config and fixture. |
| Backups | ✅ Pass | Pre-cleanup state/configs are in `target/demo-archive-20261218-015740/` (git-ignored); git history still contains the previous version. |

![Clean Windows deck: 6 user keys, no demos](assets/validation/51-clean-deck-windows.jpg)

![Clean Android deck: 6 user keys, no demos](assets/validation/52-clean-deck-android.jpg)

**Notes / limits:**

- The **Placeholder** key is the user's own original tile (no action bound) and
  was kept; say the word if it should go too.
- User keys were moved from slots 16–21 to slots 1–6 as part of removing the
  demo rows; their order and settings are unchanged.
- The demo fixture (`apps/server/tests/fixtures/demo/`) still contains the old
  demo actions/scripts **for tests only**. It is not referenced by the shipped
  config, starter bundle or a normal server run.
- Historical sections/screenshots below still describe the earlier demo-based
  validation; they are kept as a record. Streaming Rig no longer runs.
- If you want a second PC server later, copy `config/server.example.toml` (clean)
  and run it; the app can still author actions on it.

## Follow-up: click-to-add grid and right-click editing (2026-12-18)

**Request:** remove the header Edit button; clicking an empty key should open a
clean, organized grid of all available actions to choose one for the new key
(no useless text or placeholder items); right-clicking an existing key should
open the edit page for that key in the same new interface.

**Implemented (client UI only; protocol/server unchanged):**

- **Header Edit button removed.** Deck controls are now Ping, Switch PC,
  Profiles, Disconnect.
- **Click an empty key → New key action grid.** The modal shows categorized
  Create tiles in a 4-column grid (2 columns on phones):
  - Automation: Script, Multi-action, Wait
  - Input: Hotkey, Text, Close window
  - Web & apps: Open website, Open application
  - Media: Play / Pause, Next track, Previous track, Volume up, Volume down, Mute
  - Deck: Folder, Switch profile
  - **Your actions:** the saved custom actions (Android Studio, Folder 2,
    Level 1, Mute, My Script Hello, Open website).
  Choosing a tile opens **Edit key**; choosing an existing action binds it to the
  slot. Footer action is **Save key**; closing without saving discards edits.
- **Right-click a key → Edit key** directly (touch: **long-press** ~550 ms).
  The editor has **Change action** (back to the grid), **Remove key** (unbind
  only), **Delete action** (delete the shared action + its keys), and key
  Label/Icon/Color settings. **Save key** persists action + profile, updating
  every client live.
- **Placeholders removed.** The Empty slot/Placeholder choices and
  “Add a placeholder tile” are gone; the Placeholder tile was removed from the
  deck state; loading filters any legacy label-only keys. No UI creates
  placeholders anymore (the wire field remains for old bundles).
- **Useless text removed.** The New/Edit key modal has only the title, slot
  number, controls and fields. The ActionBuilder prose (sync note, script note,
  hotkey note, URL/launch/switch hints, bottom step-mechanics paragraph) and the
  “Action ID” line are gone; folder steps show only the target page name;
  ApplicationPicker subtitle is shortened. Windows/Android picker counts remain
  in the picker only where needed.
- **Full profile editor retained for profile-level work** under
  **Profiles → Edit** (profile name, grid presets, drag & drop layout), with
  placeholder creation and long instructional paragraphs removed there too.

| Check | Result | Evidence |
|---|---|---|
| Edit button gone | ✅ Pass | Windows deck header exposes exactly 4 controls: Ping PC, Switch PC, Profiles and import/export, Disconnect from PC. Android header likewise has no pencil. |
| Empty key → chooser | ✅ Pass | Clicking empty slot 6 opened **New key / Slot 6** with `action-chooser`; headings Automation, Input, Web & apps, Media, Deck, Your actions; cards only create tiles + six custom actions; `Placeholder` absent from the page. Screenshot 53 (Windows), 56 (Android). |
| Pick existing → edit → save | ✅ Pass | Chose **Open website** under Your actions → **Edit key / Slot 6** with target `https://google.com`, Save key, Change action, Remove key, Delete action, no Action ID. Save key → revision **88**, 6 keys; the new key rendered. Right-click (contextmenu) on the new key opened **Edit key / Slot 6**; **Remove key** → revision **89**, back to 5 keys, six custom actions intact. |
| Create path | ✅ Pass | Clicked empty slot 6 → **Text** create tile → **Edit key** with action name `Text`, step type `text`; **Save key** → revision **91**, 7 custom actions, 6 keys. Right-click on the new Text key → **Edit key**; **Delete action** (confirmed) → revision **93**, 5 keys, 6 custom actions, Text removed. |
| Right-click / long-press | ✅ Pass | Desktop `contextmenu` on Open website opened Edit key / Slot 1 without executing the action. Android long-press on Open website opened **Edit key / Slot 1** with Change action and the builder. Empty-key tap on Android opened the 2-column New key grid. Screenshots 56–57. |
| New deck state | ✅ Pass | Streaming 15 now has **5 keys**, `5 / 40 keys`: Open website, Mute, Level 1, Android Studio, My Script Hello (slots 1–5); Placeholder removed; 3 profiles (Streaming 15, Level 1, Folder 2); six custom actions. Final revisions 87 (placeholder removal) → 93 (cleanup after UX tests). |
| Builds/tests | ✅ Pass | React `tsc && vite build` green; Windows client rebuilt with custom-protocol assets; Android APK rebuilt/installed; server unchanged; fmt clean; docs links clean. |

![New key action chooser](assets/validation/53-action-chooser.jpg)

![Edit key view (trimmed)](assets/validation/54-key-editor.jpg)

![Deck without Edit button or Placeholder](assets/validation/55-deck-no-edit-button.jpg)

![Android action chooser](assets/validation/56-action-chooser-android.jpg)

![Android Edit key via long-press](assets/validation/57-key-editor-android.jpg)

**Notes / limits:**

- **Cancel** (or closing the modal) discards unsaved key/action edits; **Save
  key** commits them. Removing a key or deleting an action saves immediately.
- Fixed **Back** / **Home** cells in folder pages are navigation only and are not
  editable. Empty keys inside a folder open the same New key grid and store
  into that folder page.
- Profile name, grid size and drag & drop still live in the full editor under
  **Profiles → Edit**; those are profile-level operations, not per-key ones.
- The chooser lists all saved custom actions plus (when configured) server
  actions under **PC actions**. Creating a Folder tile still creates its folder
  page on Save.
- Selecting an application in a Launch step still renames the action/key to the
  app name and clears label overrides in the current profile.
- The protocol/engine still accept legacy placeholder keys for old bundles;
  they are filtered out of the UI and dropped on the next save.

## Follow-up: live PC rename (2026-12-18)

**Request:** "give me the option to rename my pc, and sync it on change."

**Implemented (protocol v6 + server + both clients):**

- **Protocol v6** (`ALPN streamdeck/6`, mDNS `pv=6`):
  - `ClientRequest::RenameServer { name: DisplayName }` — authenticated only.
  - `ServerReply::ServerRenamed { server: ServerInfo }` — new public identity.
  - `ServerEvent::ServerRenamed { server: ServerInfo }` — broadcast to **every**
    authenticated session (including the requester).
  - `ServerInfo.server_id`, platform, app version and pairings are unchanged.
- **Server identity** (`server_identity.rs`): shared live `ServerInfo`, config
  path, mDNS advertiser and a rename lock. A rename:
  1. validates the already-trimmed 1–48 character `DisplayName`;
  2. rewrites only `[identity] name` in the TOML config using `toml_edit`
     (comments, layout, scripts/actions and all other fields preserved) and
     writes it atomically;
  3. updates the mDNS advertisement in place (`Advertiser::update` now accepts
     `&self`, registers the new `<name> [<id8>]` instance, unregisters the old
     fullname);
  4. updates the shared identity used by `HelloAccepted`/`AuthRequired` and
     pairing summaries.
  A config write failure leaves the name unchanged and returns an `internal`
  error; an mDNS update failure is logged while connected clients still sync via
  the event. A new `Hello` after rename carries the new name.
- **Client-core**: `ClientCore::rename_server` / supervisor RPC; the
  `ServerRenamed` event and reply update the header (`server_name`), the
  discovery/server cache (`ServerCache::rename_server`) and the stored pairing
  name, then emit `ServersChanged` + `ConnectionChanged`. All connected clients
  update without reconnecting.
- **UI**: **Switch PC** now shows **Rename PC** for the connected server.
  Clicking it opens an inline **PC name** field (max 48 chars) with **Save name**
  / **Cancel**; empty names are disabled, server errors are shown inline, and
  success shows a toast. The action lives in the Switch PC sheet (the same sheet
  from the request's screenshot) rather than on the deck header.
- Protocol v6 requires rebuilding server and all clients together; older v5
  peers fail at ALPN/`pv`/Hello as documented in
  [protocol.md §8](protocol.md#8-versioning-and-compatibility).

| Check | Result | Evidence |
|---|---|---|
| Rename option present | ✅ Pass | Switch PC sheet for the connected **Editing Station** showed **Rename PC** next to **Remove pairing**; clicking opened the inline **PC name** form prefilled with the current name (screenshots 58–59). |
| Rename applied live (Windows) | ✅ Pass | Saved `Editing Studio`: server logged `mDNS display name updated fullname=Editing Studio [81eddeed]._streamdeck._udp.local.`, `server display name changed`, `PC renamed by client`; `config/server2.local.toml` now contains `name = "Editing Studio"`; deck header and Switch PC list changed to **Editing Studio** immediately and the form closed with a toast. |
| Sync to the second client | ✅ Pass | Android (v6 APK) connected to the same server showed **Editing Studio** in its deck header (screenshot 60). Renaming back to **Editing Station** from Windows while Android stayed connected changed Android's header live to **Editing Station** without reconnecting (screenshot 61); server log showed the mDNS fullname back to `Editing Station [81eddeed]` and the config restored. |
| User's own rename | ✅ Pass | After the feature shipped, the user renamed the PC from the Windows client to **anass PC** (02:52:50): server logged `mDNS display name updated fullname=anass PC [81eddeed]…` and `PC renamed by client`; config holds `name = "anass PC"`; the Android release APK header showed **anass PC**. The name was left as the user's choice. |
| Pairing/server identity preserved | ✅ Pass | Both clients stayed connected through the renames; server ID `81eddeed-…`, certificate fingerprint and pairing records were unchanged. A new `Hello` after rename returns the new name (loopback `rename_server_broadcasts_persists_and_new_hello_uses_new_name`); unauthenticated `RenameServer` is rejected with `unauthorized`. |
| Persistence / config safety | ✅ Pass | Config file rewritten with `[identity] name` only; unit test asserts comments (`# keep me`, `# header`), surrounding fields (`port = 41920`) and other sections are preserved. Loopback test copies the fixture config to a temp file, renames, and checks the parsed TOML. Real config ended restored to `Editing Station` after the test. |
| Validation | ✅ Pass | `DisplayName` enforces 1–48 chars, trimmed, no control chars; the form disables Save for empty input and enforces `maxLength=48`; Tauri validates with `IpcError::invalid`; server protocol type rejects invalid names at deserialization. |
| Tests/builds | ✅ Pass | Protocol 47+1 (rename request/reply/event round-trips added to existing tests); server unit **48** (+2 identity/config tests) + **9** loopback (+1 live-rename test, 1 ignored) + 1 console e2e; engine 47; client-core 37; script 5+21; `npm run build` green; Windows/Android rebuilt with protocol v6; fmt and docs links clean. |

![Switch PC with Rename PC for the connected server](assets/validation/58-switch-pc-rename.jpg)

![Rename PC form](assets/validation/59-pc-rename-form.jpg)

![Android header after the PC was renamed to Editing Studio](assets/validation/60-android-pc-renamed.jpg)

![Android header updated live after renaming back to Editing Station](assets/validation/61-android-pc-renamed-back.jpg)

**Notes / limits:**

- Only the **currently connected** PC can be renamed (the RPC runs on the
  authenticated session); rename is available from **Switch PC**. Disconnected
  PCs in the list have no rename button.
- PC name and **profile name** are independent: the user's root profile is named
  `Devtips PC`, while the PC/server name is `Editing Station`. Renaming the PC
  does not rename profiles, and vice versa.
- Names are 1–48 characters, trimmed; surrounding whitespace or control
  characters are rejected. The config file must be writable; if not, the rename
  fails with an inline error and the old name stays.
- The mDNS advertisement update is best-effort (a discovery failure is logged
  but connected clients still update live); restarting the server reloads the
  persisted name from `[identity] name`.
- Renaming does not restart running actions, invalidate pairings, change the
  server ID/certificate, or alter profiles/actions.
- Protocol v6 is intentionally incompatible with v5 peers; rebuild server and
  both clients together (done in this pass).

## Remaining validation (not covered by this session)

- Two physically separate PCs (only two server instances on one host were
  tested); DHCP/IP change; Wi-Fi drop/roam while the app is open.
- A true 16 KB-page device (the S25 Ultra reports 4096-byte pages; the APK's
  native library is statically verified 16 KB-aligned).
- Release APK/AAB signing and Play packaging.
- Offline profile editing merge/conflict rules (UI currently refuses offline
  mutations); simultaneous multi-client edits (last-writer-wins), profile replace
  import on device, and cancel-pairing flows.
- **Config** action-catalog hot reload (adding `[actions]`/`[[scripts]]` requires
  a server restart; app-authored actions and profiles sync live).
- Stream Deck actions not implemented: folders/pages, multi-action switch,
  random action, key logic, soundboard, timer/brightness/sleep/show-hide, custom
  image icons, press/hold/release triggers, per-key parameters, plugin actions,
  and an in-app action test/log viewer.
- Authoring roles/per-action PC approval for custom actions/imports (today any
  paired client can author code).
- Hotkey recorder: validation used WebView2 DOM keyboard events (synthetic
  `KeyboardEvent`s), not a physical keyboard run; recording on Android with a
  hardware keyboard and OS-reserved combinations (Alt+Tab, Alt+F4, Win+L) are not
  covered. A manual chord-entry fallback for reserved keys is not implemented.
- Decks shared across two separate PC servers (shared state is per server
  instance; cross-PC exchange uses export/import or `--import-profiles`).
- `multi.demo` and text/copy/paste/mic macros (avoided to not inject input into
  the desktop); engine tests cover sequencing.
- Android 15/16 behavior (this phone is already on Android 17).
- Long soak/battery, Doze, process death under memory pressure, and token
  encryption at rest (Phase 5 hardening).
- QR/PAKE pairing and manual-IP fallback.

## Current machine state at handoff

- **The server is now installed for the current Windows user** (2026-12-19,
  `streamdeck-server --install --config config/server2.local.toml --data-dir
  .streamdeck-device2`): running from
  `%LOCALAPPDATA%\StreamDeck\Server\streamdeck-server.exe` with
  `--config %LOCALAPPDATA%\StreamDeck\Server\server.toml --data-dir
  %LOCALAPPDATA%\StreamDeck\data`.
  - PID **26152** (check `Get-Process streamdeck-server`), **anass PC**, mDNS
    `anass PC [81eddeed]._streamdeck._udp.local.`, protocol **v6**, pairing
    disabled (user's local config), QUIC UDP **41921**, shared state
    **revision 100**, 3 profiles (**Devtips PC** with 5 keys, **Level 1** with 2
    keys, **Folder 2** empty), 6 custom actions. Data was migrated from the
    repo's `.streamdeck-device2`; identity `81eddeed…`, TLS key, the 1 paired
    client and the shared profiles are preserved, so existing clients reconnect
    without re-pairing. The repo `.streamdeck-device2` is the pre-install
    snapshot; the installed `data\` is now live.
  - Installed layout: `%LOCALAPPDATA%\StreamDeck\Server\{streamdeck-server.exe,server.toml}`,
    `%LOCALAPPDATA%\StreamDeck\data\`, `%LOCALAPPDATA%\StreamDeck\scripts\`.
  - Shortcuts: **Start Menu → StreamDeck Server** (style 1), **Desktop →
    StreamDeck Server** (style 1), **Startup → StreamDeck Server** (style 7,
    minimized at sign-in). Installed-apps registry entry
    `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\StreamDeckServer`
    with UninstallString `"…\streamdeck-server.exe" --uninstall`.
  - Latest reinstall at 15:51:25 ran from the repo while the installed server was running: the old PID 26152 was stopped, the new build was copied, and PID 27204 started with the same config/data (upgrade path verified).
  - **Windows client** PID **6064** (`target\release\streamdeck-client.exe`,
    final minimal-header build: brand + PC name + controls only, profile
    selector/key count removed; launched clean — no CDP; connected to the
    installed server at 17:31:41). Earlier sessions validated the picker,
    reconnect after server restarts/upgrades and the pre-fix header; CDP is
    closed.
  - Android: final v0.1.0 release APK (`SHA-256 8b7880d4…be4d`) installed on the
    S25 Ultra, connected to **anass PC** (Android session authenticated
    17:28:13); minimal header verified in portrait (screenshot 66), and rotating
    to landscape kept the header while reflowing the 5×8 deck to 8×5
    (screenshot 67). **Keep-screen-on** verified (flag `fl=81810180`,
    `mWakefulness=Awake`; 15 s timeout test stayed awake for 22 s and normal
    timeout resumed after Home on the keep-screen build). App left foreground
    in portrait; `screen_off_timeout` restored to 300000, `svc power stayon`
    false, lock screen enabled, rotation restored to the user's original
    `accelerometer_rotation=0`, `user_rotation=0`. Wireless debugging at
    `192.168.1.52:35465` at handoff.
  - **Starting/stopping:** Start Menu search **StreamDeck Server**, or sign out
    and back in (Startup shortcut). Stop with `Stop-Process -Name
    streamdeck-server` (or close its console). Uninstall via **Installed apps →
    StreamDeck Server** or `"%LOCALAPPDATA%\StreamDeck\Server\streamdeck-server.exe"
    --uninstall`; data/scripts are kept unless `--purge-data`.
  - **Streaming Rig removed:** demo server stopped; config/data archived to
    `target/demo-archive-20261218-015740/` and removed from the live setup.
- The example config contains **no demo actions or scripts**. Keys are created in
  the app (inline scripts, hotkeys, text, websites, applications, waits, folders,
  switch-profile). The user's five keys, Level 1 / Folder 2, six custom actions,
  profile name **Devtips PC**, and PC name **anass PC** should be kept.
- **Original problem fixed:** after the Windows restart the server was not
  running and could not be found in Start Menu search because it had only ever
  been launched as a portable exe from the repo/Downloads. It is now a
  per-user installed app with Start Menu/Desktop/Startup shortcuts and an
  Installed-apps entry. See the next section for the validation.

## Windows server install & auto-start (2026-12-19)

**Reported:** after restarting Windows, `--install`-less server was not running
at sign-in and could not be found by searching Windows.

**Fixed in `apps/server/src/install.rs` + `apps/server/src/main.rs`:**
new CLI flags `--install`, `--no-start`, `--uninstall`, `--purge-data`, exposed
through the release server exe and `Install-StreamDeck-Server.cmd`.

| Step | Result |
|---|---|
| Initial state | No `streamdeck-server` process, no UDP 41921 listener, no Start Menu/Desktop/Startup StreamDeck shortcuts, no `%LOCALAPPDATA%\StreamDeck` folder. |
| Install with existing setup (`--install --config config/server2.local.toml --data-dir .streamdeck-device2`) | Copied exe, config, scripts and data to `%LOCALAPPDATA%\StreamDeck`; copied data loaded PID 26084 at 15:46:41 with identity `81eddeed…`, pairings=1, profiles_revision=100, mDNS `anass PC`; QUIC bound `0.0.0.0:41921`. ✅ |
| Start Menu search / shortcuts | `StreamDeck Server.lnk` created in Start Menu, Desktop and Startup; WScript.Shell properties verified: target installed exe, args `--config …\Server\server.toml --data-dir …\data`, Start Menu/Desktop WindowStyle 1, Startup **WindowStyle 7 (minimized)**. ✅ |
| Installed apps | HKCU Uninstall entry `StreamDeck Server` 0.1.0, InstallLocation and UninstallString verified. ✅ |
| Client connectivity | Fresh Windows client showed **anass PC Online Paired**; clicking Connect produced `session authenticated` at 15:47:05. Existing pairing survived migration (identity/TLS/pairings copied). ✅ |
| Startup shortcut simulation | Stopped installed server, launched `Startup\StreamDeck Server.lnk`: new server PID 8468 at 15:47:14, QUIC `0.0.0.0:41921`, mDNS `anass PC`, rev 100 loaded; Windows client auto-reconnected at 15:47:33. ✅ (Actual sign-out/sign-in across a reboot was not performed; the Startup shortcut and its WindowStyle were verified and launched directly.) |
| Uninstall | Ran installed exe `--uninstall`: server stopped, Start Menu/Desktop/Startup shortcuts removed, HKCU Uninstall entry removed, `Server\` program dir removed, `data\` kept. ✅ |
| Reinstall | Re-ran `--install`: config copied, existing data preserved, exe installed, shortcuts/registry recreated, server PID 26152 started at 15:47:58, client reconnected 15:48:11. ✅ |
| Upgrade while running | Re-ran `--install` from the repo while installed PID 26152 was serving: the installer stopped the running installed server, replaced the exe, recreated shortcuts, and started PID 27204; config/data were kept (rev 100, mDNS `anass PC`). ✅ |
| Pipe/background behavior | First build used `cmd start` and inherited stdout pipes, so `--install \| …` / background callers could hang. Switched to `Start-Process` (own minimized console, no pipe inheritance); verified `--install` returns cleanly and starts the server. ✅ |
| Firewall | Existing inbound allow rules for `streamdeck-server.exe` (Private/Public) were present; per-user install intentionally does not create firewall rules (Windows prompts on first run). ✅ |
| Release assets | v0.1.0 server exe replaced with the `--install` build (`SHA-256 0d6462e1…e68e`) and `Install-StreamDeck-Server.cmd` added (`4ab38d19…f1b6`); `SHA256SUMS.txt` updated; release notes/README/config docs updated. Client/APK/DMG unchanged. ✅ |

Limitations / notes:
- No installer framework (MSI/NSIS) is used: `--install` is an unsigned
  per-user installer built into the server exe, plus a `.cmd` helper. Windows
  SmartScreen may warn on the unsigned exe; the helper is a plain `.cmd`.
- Install is **per-user** and uses the Startup folder, not a Windows service;
  input injection requires the signed-in desktop session. At sign-in the server
  console is minimized in the taskbar (restore it to see the pairing PIN if the
  config uses PIN/console pairing).
- `--install` without a config generates a clean default config (PIN + console
  approval, PC name = hostname). The shipped example config uses
  `../scripts`; a relative `runner.script_root` is copied into the install, but
  preflight `file_exists` paths outside it are not migrated.
- Re-running `--install` keeps an existing installed `server.toml`, `data\` and
  `scripts\`, updating only the exe/shortcuts/registry; `--uninstall` keeps data
  unless `--purge-data`.
- No actual reboot test was possible in this session; the Startup shortcut was
  launched directly and its target/args/WindowStyle verified. The installed
  server was running at handoff, so the immediate state after reboot remains to
  be observed at the next sign-in.

## Header and Android landscape (2026-12-19)

This went through three rounds of user feedback:

1. **Misaligned desktop header** (before: screenshot 63): PC name and profile
   selector stacked in two rows, dropdown starting under the status dot, 42 px
   controls floating in a tall header.
2. **Compact mobile header:** desktop became one centred row; phones got a
   two-row layout. The first attempt put the action icons on top of the profile
   selector; fixed by reserving the full top-row height (`min-height: 40/42px`).
3. **Final minimal header (user request):** the **active-profile selector and
   key-count chip were removed from the header on all platforms**. The header is
   now: brand mark (desktop) + connection dot + PC name + latency + the four deck
   controls. Profiles are switched from the **Profiles** dialog (grid icon;
   switch buttons remain); folder pages still show the folder name below the PC
   row.
4. **Phone landscape:** rotating the phone 90° keeps the header exactly as it is
   (no brand, no selector) and reflows only the deck content — a C×R profile is
   laid out as R columns × C rows (5×8 → 8×5); key icons and labels stay upright.

**Final validation (2026-12-19):**

| Check | Result |
|---|---|
| Desktop header (WebView2 960×720) | Header 62 px; no `.profile-select`, no `.chip-keys`; brand + dot + **anass PC** + four controls centred on one row. Screenshot 64. |
| Mobile portrait (412×900 emulation) | Header 62 px; controls y6 155×40 at the top-right; PC row only, no selector/key row. Screenshot 65. |
| Android portrait (S25 Ultra) | Final APK (`SHA-256 8b7880d4…be4d`) installed and connected to **anass PC** (Android session authenticated 17:28:13); header shows **anass PC** + four controls only; profile selector and key count gone; screenshot 66. |
| Android landscape (S25 Ultra) | Forced `user_rotation=1` (`accelerometer_rotation=0`; user's original setting was auto-rotate off/portrait): header structure stayed identical (PC name + controls, no brand/selector) and the 5×8 deck reflowed to **8 columns × 5 rows**, keys upright and filling the width; screenshot 67. Settings restored to `user_rotation=0`, `accelerometer_rotation=0`. |
| Windows client | Rebuilt and relaunched clean — PID **6064**, connected 17:31:41; CDP closed. Desktop header live-verified. |
| Builds | `npm run build` (TypeScript strict + Vite) green; Windows Tauri release build and Android release APK build + debug-key signing green. |

Screenshots: 63 before; **64** desktop final; **65** mobile portrait; **66**
Android portrait; **67** Android landscape.

![Desktop header — final minimal header](assets/validation/64-header-after-desktop.png)

![Mobile header — portrait](assets/validation/65-header-after-mobile.png)

![Android header — portrait](assets/validation/66-android-header-after.jpg)

![Android — landscape reflows only the deck](assets/validation/67-android-landscape-after.jpg)

## Android keep-screen-on (2026-12-19)

**Requested:** while using the Android app, the screen must stay on until the
app is exited.

**Change (native, in `apps/client/src-tauri/android-overlay/MainActivity.kt` +
the generated copy):**

- `onResume`: `window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)`.
- `onPause`: `window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)`.
- No permission is needed and no global `svc power stayon` is used. The flag is
  honoured only while the activity window is in the foreground, so the display
  stays awake for the whole time the deck is in use and the normal screen
  timeout resumes as soon as the user leaves or exits the app. A manual
  power-button press still turns the screen off.
- The existing multicast-lock lifecycle and Android 17 runtime permission
  handling are unchanged.

**Validation on the S25 Ultra (Android 17, 2026-12-19):**

| Check | Result |
|---|---|
| Installed APK | Final release APK (`SHA-256 8b7880d4…be4d`) installed with `adb install -r`; app connected to **anass PC** (Android session authenticated 17:28:13). |
| Window flag | `dumpsys window windows` for `MainActivity`: `fl=81810180` — bit `0x80` = `FLAG_KEEP_SCREEN_ON` set. |
| Screen stays on beyond timeout | Set `settings put system screen_off_timeout 15000` (15 s), `svc power stayon false` (no global stay-awake), app foreground, waited **22 s untouched**: `mWakefulness=Awake`, `mStayOn=false`, `mHoldingDisplaySuspendBlocker=true`; focus stayed `MainActivity` and screenshot captured the live deck. |
| Flag scoped to the app | Pressed Home: launcher focused; waited 18 s with the same 15 s timeout → `mWakefulness=Dozing` (normal timeout resumed), confirming the flag is not left on after leaving the app. |
| Restore | `screen_off_timeout` restored to **300000**; `svc power stayon false`; `locksettings get-disabled` = **false**; app relaunched foreground. |
| Final build | After the minimal-header/landscape build was installed, the flag was re-verified on the final APK (`fl=81810180`), `mWakefulness=Awake`, `screen_off_timeout=300000`, lock screen enabled, portrait orientation restored. |

![Android header and live deck with keep-screen-on](assets/validation/66-android-header-after.jpg)

## Release v0.1.0 (2026-12-18)

**Release page:** https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.1.0
(tag `v0.1.0` at commit `d296ba4`, private repository — sign in to GitHub to
download).

| Asset | Size | Notes |
|---|---|---|
| `StreamDeck-0.1.0-windows-x64-client.exe` | 15.5 MB | Windows desktop client (unsigned; SmartScreen → More info → Run anyway); **final 2026-12-19 build** with the minimal header and phone-landscape deck reflow (`SHA-256 4ebed906…622b`). |
| `StreamDeck-Server-0.1.0-windows-x64.exe` | 8.2 MB | Windows PC server (unsigned), **refreshed 2026-12-19** with `--install`/`--uninstall` auto-start support. |
| `Install-StreamDeck-Server.cmd` | 661 B | Double-click helper: finds the server exe next to it, runs `--install`, starts the server. |
| `StreamDeck-0.1.0-android.apk` | 11.5 MB | arm64-v8a **release-optimized** APK built with `npm run android:apk`, zipaligned, signed with the Android debug key (v2+v3 signature) for sideloading; **final 2026-12-19 build** with the minimal header, **keep-screen-on**, and landscape deck reflow (`SHA-256 8b7880d4…be4d`; installed and validated on the S25 Ultra). |
| `StreamDeck-0.1.0-macos-universal.dmg` | 9.1 MB | Universal (Apple Silicon + Intel) DMG built by the `.github/workflows/release-macos.yml` workflow; final 2026-12-19 rebuild from `main` (minimal header + landscape deck layout) by run 50517775586. Unsigned/ad-hoc; runtime not device-validated. |
| `SHA256SUMS.txt` | 407 B | SHA-256 for the Windows client/server, Android APK and install helper. |
| `StreamDeck-0.1.0-macos-universal.dmg.sha256` | 91 B | SHA-256 for the macOS DMG (`8cbe998e…184c`). |

Android APK verified:
- `aapt2 dump badging`: `com.streamdeck.client`, versionName `0.1.0`, minSdk
  24, targetSdk 37.
- `apksigner verify`: v2 + v3 signatures valid (signed with
  `~/.android/debug.keystore`, alias `androiddebugkey` — side-load only, not a
  Play Store release key).
- Installed with `adb install -r` over the earlier debug build and connected to
  the server (session authenticated at 02:59:39); the UI/header/5-key deck
  rendered correctly (screenshot 62).

![Android release APK connected to anass PC](assets/validation/62-android-release-apk.jpg)

`SHA256SUMS.txt` contents:

```
4ebed906cb97f4cc9d98ad5af2191487b6b687f2316006635fe52037116d622b  StreamDeck-0.1.0-windows-x64-client.exe
0d6462e1000841d5c34dc9b35fdd8efe99046328762012ef24a3c3d01316e68e  StreamDeck-Server-0.1.0-windows-x64.exe
8b7880d4a5bc203f1341037482c975e575d4d7ffff08e9eee34cd25c5bd1be4d  StreamDeck-0.1.0-android.apk
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
```

**macOS:** Tauri cannot cross-build a `.app`/`.dmg` from Windows, so the
macOS artifact is produced by the committed `release-macos.yml` GitHub Actions
workflow (manual `workflow_dispatch` with the release tag; universal
`aarch64` + `x86_64`, DMG, checksum, uploads to the release). It was rebuilt
from `main` with the final minimal header and landscape deck layout by run
[50517775586](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50517775586)
(success), replacing the DMG and `.dmg.sha256`.
Checksum: `8cbe998eea39db435c3e14d27824094c4de6b226d3be9649002906a0ce9b184c`.
The DMG is unsigned/ad-hoc and was **not runtime-tested on a Mac**; Linux has no
prebuilt artifact (build from source).

**Release update 2026-12-19:** the server exe and new `Install-StreamDeck-Server.cmd` helper were replaced/added on v0.1.0 (the tag `v0.1.0` source predates `--install`; the install code is on `main`). The Windows client and Android APK were refreshed with the **minimal header** (profile selector and key count removed), Android keep-screen-on and phone-landscape deck reflow; the macOS DMG was rebuilt from `main` by run 50517775586. All assets remain protocol v6 compatible.

**Release notes / limitations:** both Windows binaries are unsigned; the
Android APK is debug-key signed and arm64-only; the macOS DMG is unsigned/ad-hoc
(right-click → Open or `xattr -dr com.apple.quarantine`; grant Accessibility);
protocol **v6** requires matching server/client versions; GitHub release assets
are private to repository collaborators. Full notes are on the release page.

## Native server app v0.4.0 (2026-12-21, unreleased/local)

**Not published as a GitHub release.** Windows server/client/CLI source version
is bumped to 0.4.0 (protocol stays **v6**; existing 0.3.0 Windows/Android
clients remain compatible).

- **Native app:** `streamdeck-server-app.exe` (Rust, egui/eframe 0.38.1 with the
  egui_glow renderer + tray-icon 0.28; no WebView/JS) around the existing
  `streamdeck-server` library. Headless `streamdeck-server.exe` remains.
- **Built and installed:** release GUI and headless CLI built; `streamdeck-server
  --install` copied **both** exes to `%LOCALAPPDATA%\StreamDeck\Server`, wrote
  embedded rack icons/`server.ico`, installed Start Menu/Desktop shortcuts
  pointing at `streamdeck-server-app.exe --config ... --data-dir ...`, and made
  the Startup shortcut use `--minimized`. Installed app launched hidden in the
  tray, stayed responsive (`Responding=True`), started the server on 0.0.0.0:41921
  and the installed Windows Desktop client reconnected. A second app launch wrote
  `server_app.show.request` and exited; the running instance consumed the request
  (single-instance/show behaviour verified by file handshake).
- **UI capture verification:** eframe `ViewportCommand::Screenshot` harness
  (`--capture-ui DIR`, hidden test hook) rendered and saved all six pages at
  1240×840 with an isolated test config/data: Overview, Clients, Access & PINs,
  Logs, Compatibility, Settings. A second capture against real config/data after
  waiting for reconnection showed the **Windows Desktop client** connected
  (`windows · app 0.3.0 · protocol 6 · 192.168.1.73`) and the offline Android
  pairing. Seeded two test access entries (Galaxy S25/Phone/Ask on PC and Office
  PC/PC/Auto) were rendered on Access & PINs. No test entries were written to real
  data.
- **Per-device PIN e2e:** new loopback test `device_pin_pairing_overrides_legacy_and_uses_gui_approval`
  starts `serve_with_options(... Presentation::Gui)` with legacy pairing disabled
  and approval auto, adds a Phone entry with Ask on PC, verifies `hello` returns
  `auth_required(Pin)`, a wrong PIN is rejected, the correct PIN emits a GUI
  approval prompt naming the entry/client, approval yields a token, the new
  client appears in presence with platform/app version, and the entry is linked.
- **Tests:** server library **60**; loopback **10** (+1 ignored); console e2e **1**;
  GUI library **3**; protocol **49**; engine **47**; client-core **37**; Angular
  **81** (last run before the 0.4.0 bump; no Angular code changed).
- **Not verified interactively:** tray left/right-click, close-X/minimize-to-tray
  and the approver Add/Change-PIN dialogs were not clicked because the desktop
  session was locked (`SESSION_LOCKED`, screen recording/accessibility
  permissions false). The release GUI survived that state and rendered via
  eframe screenshots; logic/state paths are covered by tests. Android client did
  not reconnect during the 9 s real-data capture window (offline list entry is
  shown); Windows client did.
- **Out of this pass:** dangerous-action guard and cancel-running-countdown UI
  remain future ideas; pairing approval already requests user attention and opens
  the window.

**Follow-up — Android stuck on “Connecting…” (2026-12-21 11:24):** after the GUI
was installed as `streamdeck-server-app.exe`, the phone kept retrying and the
server log showed **no** connection attempts from the phone. Firewall inspection
showed inbound UDP/TCP allow rules only for the old installed
`streamdeck-server.exe` path, not for `streamdeck-server-app.exe`. Fixed the
installer so the **GUI is installed as `streamdeck-server.exe`** (reusing the
existing firewall path/allowance) and the headless CLI as
`streamdeck-server-cli.exe`; retired the old app filename. Reinstalled at 11:26;
the Android phone (192.168.1.52) connected at 11:26:15 and authenticated as
`Android Phone` (client 219eafd3…), and the deck screenshot showed **anass PC**
online. Windows Desktop also re-authenticated (11:26:31). At that moment
`paired_clients.json` was empty, `device_access.json` absent and config pairing
`disabled` — legacy no-PIN mode, so the phone reconnected without entering a
PIN. To require a PIN, add a Phone and/or PC device PIN entry in Access & PINs
and pair the matching devices (entries are scoped by device type).

**Follow-up — Disable/Enable semantics (2026-12-21 11:30):** the first
implementation only toggled the `enabled` flag; an already-connected device (and
its token) kept working, so the button looked ineffective. Disable now also
revokes the paired token, unlinks the entry and disconnects the linked client;
authentication rejects a client linked to a disabled entry as defense in depth.
Enable lets the device pair again with its PIN (re-approval as configured).
Store unit test `disable_persists_and_blocks_new_pairing_until_enabled` added
(server library 61 tests); access toggles are logged.

**Follow-up — PIN scope by device type (2026-12-21 12:19):** the user added a
Phone-only PIN and reported it also applied to the Windows PC (Windows
disconnected/re-authenticated only after the entry was removed). Changed the
policy from global "any entry switches everything to device PINs" to per-type
scope: `DeviceAccessStore::requires_device_pin(platform)` counts Phone entries
for Android/iOS, PC entries for Windows/macOS/Linux, Any for both, including
disabled entries (blocked until enabled). Hello auth, AuthRequired's pairing
mode and Pair dispatch now use the client's platform; a Phone-only entry leaves
PCs on the legacy config (`pairing = disabled` → no PIN). Unit test
`device_pin_scope_is_limited_to_matching_device_type`; loopback e2e now also
asserts a Windows PC gets `HelloAccepted` without a token while a Phone entry
exists. Server library 62, loopback 10 (+1 ignored). UI policy card/Overview now
show Phone and PC policy separately (Phone PIN required · PC legacy etc.).

**Follow-up — setting a PIN logs out existing devices (2026-12-21 12:30):** the
user asked that a PC/phone already logged in be logged out immediately when a
PIN is set. Adding an entry (and changing a PIN) now calls the GUI
`logout_access_scope(expected_platform)`: matching connected clients (by
reported platform) and clients linked to overlapping-scope entries have their
tokens revoked, access links cleared and sessions cancelled. Hello auth now
requires a device-PIN-governed platform's token to be linked to an enabled
matching entry (`DeviceAccessStore::allows_device_token`), so old/offline legacy
tokens cannot bypass a newly set PIN; unaffected types keep legacy pairing.
Add/Change PIN dialogs and docs explain the immediate logout. Unit test
`legacy_tokens_cannot_bypass_scoped_device_pin`; server library 63.

**Follow-up — Android startup auto-enter with one PC (2026-12-21 12:59):** added
`StartupAutoConnect` (one-shot per Angular app launch) and a picker effect.
On the initial disconnected picker, if discovery has exactly one connectable
PC (excluding incompatible PCs), it waits 1.2 s to let other PCs appear, then
selects it automatically; two or more PCs (or a non-connectable one) do
nothing. The Deck power-off `disconnect()`, Connecting → “Back to PCs”, Switch
PC/connected picker, refresh/connect/rename/forget/back all suppress the
one-shot, so after disconnecting the list stays even with one PC. Pure helper
`startupAutoConnectChoice` tests waiting/auto/none; `StartupAutoConnect` unit
tests cover once-only/suppression. Angular 19 files / 84 tests pass.
Rebuilt clients to **0.4.0**: Windows NSIS `StreamDeck_0.4.0_x64-setup.exe`
installed; Android APK signed with debug key (`versionCode 4000`, `0.4.0`)
installed on the S25 Ultra. Device validation: fresh Android launch (force-stop
then start) with the user's Phone PIN active auto-entered `anass PC` and showed
the connected deck; tapping the deck power-off showed the single-PC list and it
remained on the list after 4 s and 7 s (auto-enter did not re-fire). Manual
Connect/Refresh still work as before.

**Follow-up — Android GitHub-release updater (2026-12-21 13:18):** made the
GitHub repository public (with user approval) so anonymous release API/assets
are readable. Added Android native bridge methods in `MainActivity.kt`
(`getUpdateStatus`, `checkForUpdate`, `downloadAndInstallUpdate`) and the
Angular `ClientUpdate` service/deck header button. The native side checks
`https://api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest`,
compares SemVer against `BuildConfig.VERSION_NAME`, selects
`StreamDeck-<version>-android.apk` from the release, downloads to
`cacheDir/updates/`, validates SHA-256 against GitHub's asset digest when
present, checks package name, exact versionName, newer versionCode and that the
APK signing certificate matches the installed app, then opens the system
installer through FileProvider. Added `REQUEST_INSTALL_PACKAGES`; on first use
the app opens Android's "install unknown apps" screen, and `onResume` retries
the pending installer after permission is granted. If the latest release is
not newer, the download icon is hidden. Angular 20 files / 87 tests pass;
Android release APK (0.4.0, versionCode 4000, same debug signing key) rebuilt and
installed. Device check: logcat `update check: current=0.4.0 latest=0.3.0 ->
up_to_date`; header shows no download icon as expected. The available →
download → installer path is **not yet device-exercised** because the public
latest release (v0.3.0) is older than 0.4.0; it is exercised with v0.4.1 in the
release section below. Windows NSIS 0.4.0 rebuilt/installed with the shared
Angular code (no native update bridge → no icon on desktop).

## Release v0.4.1 (2026-12-21)

**Release page:** https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.1
(tag `v0.4.1` at commit `fe6449b`). The repository was made public (user
approved) and the release was published with 9 assets:
`StreamDeck-0.4.1-android.apk` (12,451,395 bytes, versionCode 4001),
`StreamDeck-0.4.1-windows-x64-client.exe`,
`StreamDeck-Server-0.4.1-windows-x64.exe`,
`StreamDeck-Server-App-0.4.1-windows-x64.exe`,
`StreamDeck_0.4.1_x64-setup.exe`, the three installer helpers and
`SHA256SUMS.txt`. `release-macos.yml` was dispatched for v0.4.1 (run
50813282930, queued) to attach the universal DMG.

**Android update button — full device pass.** The S25 Ultra was left on 0.4.0
(versionCode 4000, updater build) and relaunched after the v0.4.1 release:

- Logcat: `update check: current=0.4.0 latest=0.4.1 -> available
  (StreamDeck-0.4.1-android.apk)`.
- The deck header showed the blue download icon before the signal icon and the
  toast “StreamDeck 0.4.1 is available. Tap the download icon to install it.”
- Tapping it downloaded the 12.45 MB APK, validated it and opened Android's
  “install unknown apps” screen for StreamDeck. Enabling the switch and
  returning to the app opened the package installer (“Update this app?” →
  Update). Google Play Protect scanned and reported the app safe; Install
  completed. `dumpsys package com.streamdeck.client` showed versionName 0.4.1
  / versionCode 4001; the relaunched app logged `current=0.4.1 latest=0.4.1 ->
  up_to_date` and showed no download icon.

**Key click sound picker.** After the update, Settings → **Key click sound**
showed exactly the five bundled clips with author credits and a Preview button
for each. SoundReality “Sound of Mouse Click 4” was selected by default
(existing `key-click.mp3`). Preview was tapped for Universfield “UI Button
Click”, then its row was selected: the radio highlight moved to it and a toast
“Key click sound set to ‘UI Button Click’.” appeared. Angular 92 tests pass,
including selected-sound switching/preview and persistence specs. The new APK
is signed with the same debug key; release asset SHA-256 is
`d489420227138411e72efb1c3b3d67ce862cc47c569cde92905134f076a3b5a1`.
Sound credits/source links: [sound-credits.md](sound-credits.md).

## Release v0.4.3 (2026-12-21)

**Release page:** https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.3
Patch version bump only. Local installed apps were intentionally left at
**0.4.2** (Android versionCode 4002, Windows client FileVersion 0.4.2, server
app hashes matching the 0.4.2 assets) so the user can manually verify that the
update buttons in all three apps show v0.4.3. No local installer was run for
this release.

## Release v0.4.2 (2026-12-21)

**Release page:** https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.2
(tag at commit `24a2d52`). Patch release adding the update button to all three
apps. Windows client and server app were built with the new updater code at
0.4.1 and installed locally before the version bump (public 0.4.1 predates the
updaters), then v0.4.2 was built, tagged and released with 9 assets.

- **Windows client:** 0.4.1 header showed the blue download icon; clicking it
  downloaded `StreamDeck-0.4.2-windows-x64-client.exe`, verified SHA-256, exited,
  replaced the exe and relaunched. `FileVersion`/`ProductVersion` now 0.4.2; the
  button is hidden on the updated deck.
- **Server app:** 0.4.1 showed **↓ Update 0.4.2** exactly between
  “0 clients connected” and **Online**. Clicking fetched both v0.4.2 server
  executables + SHA256SUMS; the installed GUI and CLI now match the 0.4.2 asset
  hashes (`ee29ef85…f823e`, `c8a9d55f…97a1a`) and the header reads v0.4.2 with no
  button. Data/PINs remained intact, phone + Windows clients reconnected.
- **Android:** 0.4.1 logged `update check: current=0.4.1 latest=0.4.2 ->
  available (StreamDeck-0.4.2-android.apk)` after unlock and the deck header
  showed the blue download icon. Tapping it downloaded the APK, opened the
  system installer (Update), then Play Protect “Analyser l'appli” reported the
  app safe and Install completed. `dumpsys package` now shows versionName
  0.4.2 / versionCode 4002; logcat shows `current=0.4.2 latest=0.4.2 ->
  up_to_date` and the button is hidden. All three local apps are now 0.4.2.

Windows client update Rust tests 2, server-app tests 5, Angular tests 92 pass.
`release-macos.yml` was dispatched for v0.4.2 (run 50819843203).

## Release v0.3.0 (2026-12-20)

**Release page:** https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.3.0
(tag `v0.3.0` at commit `bf97e97`).

Adds key-click sound + Android vibrate/silent-aware haptics, automatic delay
suffixes in action/key names, unbounded Wait/Wait-before (1 h+ countdowns),
centred wide-screen layouts on every page, the server-rack icon/shortcut fix,
and the Git Bash/PowerShell shutdown fixes. Protocol stays **v6**.

| Asset | Notes |
|---|---|
| `StreamDeck-0.3.0-windows-x64-client.exe` | Angular 22 + Tauri client (`a44d6355…0b07`). |
| `StreamDeck_0.3.0_x64-setup.exe` | NSIS client installer (`b14467ec…8410`). |
| `StreamDeck-Server-0.3.0-windows-x64.exe` | Server with embedded rack icon (`1532df54…b247`). |
| `StreamDeck-0.3.0-android.apk` | arm64-v8a, versionName 0.3.0, versionCode 3000, v2+v3 signed, `VIBRATE` permission (`40ba8c3e…4cc5`). |
| `Install-StreamDeck-Client.cmd`, `install-windows-client.ps1`, `Install-StreamDeck-Server.cmd` | Install helpers (unchanged hashes). |
| `StreamDeck-0.3.0-macos-universal.dmg` (+ `.dmg.sha256`) | Universal DMG built by run [50574001327](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50574001327) (success); SHA-256 `8a525e8e921c23f0065829eb161c79807628a54dc9badb03cf5808245f702c21` (9,779,367 bytes). Not runtime-tested on macOS. |
| `SHA256SUMS.txt` | Hashes for the Windows + Android assets and helpers. |

**Validation:** Angular **81/81**; protocol **49**; engine **47**; server **54**;
client-core **37**. Server/client/Android built from the version bump; Windows
client installed and validated at 2560×1369 (Settings, chooser, Profiles, Edit
profile, Import, pickers); key-click playback confirmed via CDP; 20-minute
`Shutdown 20 min` action saved with `delay_ms: 1200000` and PowerShell
`shutdown.exe /s /f /t 0` (not pressed). Auto-delay naming covered by unit tests
(`Shutdown` + 1,200,000 ms → `Shutdown 20 min`; existing suffix replaced; Wait
steps summed). Android haptics were built and `VIBRATE` verified in the APK, but
no ADB device was attached for a live phone test. Release assets uploaded and
verified; release body finalised with the macOS run/hash.

## Release v0.2.0 (2026-12-20)

**Release page:** https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.2.0
(tag `v0.2.0` at commit `13a4b18`).

v0.2.0 replaces the React client with **Angular 22**, adds real installed-app
icons, server-driven OS actions, a Windows session-switch helper (signed-in
sessions only, no auto-login), the server-rack icon and a redesigned Settings
page. Protocol stays **v6** (additive optional fields only).

| Asset | Size | Notes |
|---|---|---|
| `StreamDeck-0.2.0-windows-x64-client.exe` | 16.4 MB | Angular 22 + Tauri desktop client; Settings two-column layout, installed-apps icons, OS actions, User accounts (Switch/toggle), no password UI. **Unsigned** (`0b6b0ce7…e068`). |
| `StreamDeck_0.2.0_x64-setup.exe` | 4.0 MB | NSIS installer for the desktop client (shortcuts + uninstaller; alternative to the helper). **Unsigned** (`f2af3bb3…52ff`). |
| `StreamDeck-Server-0.2.0-windows-x64.exe` | 8.8 MB | Windows server with embedded **server-rack** icon, signed-in-only account list, no credential/auto-login RPC; `--install`/`--uninstall` as before (`070ceb17…f92a`). |
| `Install-StreamDeck-Server.cmd` | 661 B | Server install helper (`4ab38d19…f1b6`, unchanged). |
| `Install-StreamDeck-Client.cmd` + `install-windows-client.ps1` | 3.2 KB | Client install helper: copies the UI to `%LOCALAPPDATA%\StreamDeck\Client`, creates **StreamDeck** Desktop/Start Menu shortcuts; the `.ps1` also locates a release client exe next to itself (`ac0c98ef…d7cf`, `5356ce30…4c59`). |
| `StreamDeck-0.2.0-android.apk` | 14.2 MB | arm64-v8a release-optimized APK, versionName `0.2.0`, versionCode `2000`, zipaligned, debug-key signed (v2+v3 verified) (`66d3b8f5…81db`). |
| `StreamDeck-0.2.0-macos-universal.dmg` | 9.7 MB | Universal DMG built by `release-macos.yml` run [50567424643](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50567424643) (success). Unsigned/ad-hoc; not device-validated (`768ed660…f2c7`). |
| `SHA256SUMS.txt` | 696 B | SHA-256 for the Windows/Android assets above. |

`SHA256SUMS.txt` contents:

```
ac0c98ef95b6e6cc3d2b208598ddac4499ab5a095b973c7a90b0bf3b5cb4d7cf  Install-StreamDeck-Client.cmd
4ab38d19650344ecc4dfc9dc75bd6a60776d9aab81e4f4c360f3e52cabbdf1b6  Install-StreamDeck-Server.cmd
5356ce30e8e6e250633a39ce468ab4d518059fc0fc8dd346138a8d7a71aa4c59  install-windows-client.ps1
f2af3bb3bd874e4718d308d47bf771ab0a6f108e13735e2dec275814ccdd52ff  StreamDeck_0.2.0_x64-setup.exe
66d3b8f52df1a3f747f2254700f551eea5d84f927d73bea59d51dd62c63581db  StreamDeck-0.2.0-android.apk
0b6b0ce71a5e76d16fdbdd20d952befdec280b125f5ed7fc5f53517c2ff0e068  StreamDeck-0.2.0-windows-x64-client.exe
070ceb172a8151e3c0029e471dbcee298105206259b8a43835f3dac72f2af92a  StreamDeck-Server-0.2.0-windows-x64.exe
```

**Validation (2026-12-20):**

- Tests: Angular **75/75**, protocol **48**, server library **54**, client-core
  **37**; loopback integration suite compiles.
- Windows: server binary reports `streamdeck-server 0.2.0`; embedded rack icon
  extracted from the released exe; client built with Tauri + NSIS, installed via
  the release helper and launched; connected client reports app version
  `0.2.0`; Settings page rendered in the maximized 2560×1440 window (two-column
  layout, Device info, Server ID pill). Android APK badging:
  `com.streamdeck.client`, versionName `0.2.0`, versionCode `2000`, minSdk 24,
  targetSdk 37; `apksigner verify` v2+v3. No physical Android device was attached
  during packaging, so the 0.2.0 APK was not installed on the phone.
- Session switching was **not** exercised from automation in this release (the
  helper only supports `switch_session`/`toggle_session`/`list_sessions` and
  never signs a user out). The 2026-12-20 lockout incident and the removal of
  password auto-login are documented in
  [docs/angular-migration-audit.md](angular-migration-audit.md).
- **macOS:** Tauri cannot cross-build a DMG from Windows; the committed
  `release-macos.yml` workflow built the universal DMG on a macOS runner from
  `main` at tag `v0.2.0` (run [50567424643](https://github.com/AnassAzeroual/StreamDeckv2/actions/runs/50567424643), success at 2026-12-20T01:59:45Z) and attached `StreamDeck-0.2.0-macos-universal.dmg` (9,748,033 bytes) plus its `.dmg.sha256`. Checksum:
  `768ed66021641d99ca1433e8c965267b4cd409b9017fba6886b81dc293f8f2c7`. The DMG
  is unsigned/ad-hoc and was **not runtime-tested on a Mac**; Linux has no
  prebuilt artifact.
- Release body/notes: [docs/release-v0.2.0.md](release-v0.2.0.md).
- Local installed server/client were refreshed to 0.2.0; release assets were
  uploaded and verified on the GitHub release. `main` was pushed with the
  version bump and docs.
