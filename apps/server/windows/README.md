# Windows fast-user-switch helper

Optional helper that lets Stream Deck keys switch the Windows console between
**already signed-in** user sessions without entering a password (Fast User
Switching), keeping both sessions logged in and their apps running.

## One-time install (elevated)

Run **as administrator** while signed in to the account that will create keys:

```powershell
powershell -ExecutionPolicy Bypass -File apps\server\windows\install-switch-helper.ps1
```

It creates `C:\ProgramData\StreamDeckSwitch` with:

- `worker.ps1` — SYSTEM worker started at boot by the scheduled task
  `StreamDeckSwitchHelper`; polls `request.json` and switches the console with
  `tscon <sessionId> /dest:console`.
- `request.ps1` — user-mode request writer (writable by the installing user,
  SYSTEM and Administrators only).
- `installed.txt` — marker read by the server to decide whether to advertise
  session-switch actions.

No UAC prompt is needed again for normal switching. To remove: delete the
scheduled task `StreamDeckSwitchHelper` and the `C:\ProgramData\StreamDeckSwitch`
directory.

## How keys use it

When the helper is installed, the server advertises enabled local accounts
(`user_accounts` in `hello_accepted`). The client's **User accounts** chooser
category creates normal Launch actions that run `request.ps1`:

```text
powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass ^
  -File C:\ProgramData\StreamDeckSwitch\request.ps1 -Action switch_session -User KOCO
```

or `-Action auto_login -User KOCO` for an account that is not signed in. Pressing
the key writes a request; the SYSTEM worker resolves the target's current session
and runs `tscon`, or (only when no session exists) configures autologon and logs
off the current console. Passwords are stored separately by the helper and are
never part of the action/profile.

### One-key toggle (`toggle_session`)

A single key can switch to **the other** signed-in account without knowing which
account is currently active:

```text
powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass ^
  -File C:\ProgramData\StreamDeckSwitch\request.ps1 -Action toggle_session
```

The worker reads the active console session, picks another signed-in session
(skipping `services`/listeners), and runs `tscon`. If no other account is signed
in it replies with an error explaining that. This is the least error-prone key
for phone use: press it once to go to the other account and again to come back.
The `Switch user` key shipped in the local deck uses `toggle_session`.

## Logs and troubleshooting

Two logs show what happened when a key is pressed:

- `C:\ProgramData\StreamDeckSwitch\worker.log` — every helper request, including
  no-ops and failures. Example no-op:
  `switch_session ok=True msg=devtips is already the active console session.`
  (pressing “Switch to devtips” while already in devtips). A real switch:
  `toggle_session ok=True msg=Switched console from devtips to KOCO (session 2).`
  or `switch_session ok=True msg=Switched console to KOCO (session 2).`
- `%LOCALAPPDATA%\StreamDeck\data\logs\server.log` — the server logs the key
  action run (`action_id=custom.…`), and Windows'
  `Microsoft-Windows-TerminalServices-LocalSessionManager/Operational` log
  records the actual session reconnection (`Session reconnection succeeded …`).
- If a switch key seems to “do nothing”, check whether its label is the
  **current** account (a no-op by design) and read the last `worker.log` line.
  A real switch disconnects the current desktop and reconnects the target; both
  sessions stay logged in. The generic `tsdiscon` action is gone — it only
  reached the lock/sign-in screen.
- If a `switch_session` request fails with `No signed-in session for <user>`, the
  target is signed out; pressing that key again will keep failing until the
  target signs in (or an explicit auto-login key is used). It will **not** sign
  out the current user. Use the one-key **Switch user** toggle when both
  accounts are signed in.
- `credentials.json` is created only when a password was saved through the UI;
  `auto_login` is the only action that reads it. Delete the file (as admin) or
  save an empty password to clear stored credentials.

## User accounts, passwords and auto-login

The current helper also supports password-based keys and keeps the Windows 11
25H2 sign-in account chooser enabled:

- The worker re-applies `LogonUI\UserSwitch\Enabled = 1` and
  `LogonUI\FaceLogon\UserSwitchEnabled = 1` every ~10 s (25H2 resets them on
  sign-in; without them the lock/sign-in screen hides the other accounts). The
  old generic `tsdiscon` **Switch user** OS action was removed: it only reached
  the sign-in screen and read like a lock; session switching now uses the
  **User accounts** category.
- `set_credential` requests store the password in
  `C:\ProgramData\StreamDeckSwitch\credentials.json`, restricted to SYSTEM and
  Administrators (`icacls`). The server hands the password over via
  `request.json`; the file is processed and deleted by the worker. Passwords
  never appear in profiles, snapshots, exports or logs.
- `auto_login` (**explicit key only**): if the account is already signed in, the
  console switches with `tscon` (no sign-out). Otherwise the worker writes
  Windows autologon (`AutoAdminLogon`, `DefaultUserName`,
  `DefaultDomainName`, `DefaultPassword`, `ForceAutoLogon`) and logs off the
  current console session; Windows then signs in as the target account. Before
  logging off, the worker writes `autologin.pending.json`; once the target
  session is active it clears the autologon values again (`AutoAdminLogon=0`,
  `ForceAutoLogon=0` and removes `DefaultPassword`, `DefaultUserName`,
  `DefaultDomainName` and `AutoLogonSID`). If sign-in does not complete within
  3 minutes the settings are cleared as a safety net. Without this cleanup
  Windows would keep signing back into the target after every sign-out and
  reboot, locking the other account out of the sign-in screen.
- **`switch_session` never falls back to auto-login.** If the target account has
  no signed-in session it returns an error (`No signed-in session for <user>.
  Nothing was changed.`) and leaves the current desktop alone. An earlier build
  fell back to auto-login when a saved password existed; a switch key pressed
  while the target was signed out then signed out the current user and kept
  Windows auto-logging into the target across reboots. That fallback was
  removed on 2026-12-20.
- **Important:** `auto_login` signs out the current user. The Stream Deck server
  runs inside the signed-in user's session, so signing out `devtips` also stops
  the server and drops the phone's connection until the server is started again
  under the new session. For remote/phone switching, prefer **signed-in session
  switches** (both accounts signed in once): those keep both sessions and the
  server alive, store no passwords, and need no UAC. Use auto-login only when
  you are at the PC and can sign back in. Never press or script auto-login keys
  while relying on the current session; test with the user present.
- Auto-login requires the account's Windows **password**, not a PIN/Windows
  Hello gesture. Leave the password empty for passwordless accounts.
- New accounts/sessions are read at `Hello`; reopen/reconnect the client after
  signing an account in so the list refreshes.

## Requirements and limits

- Both accounts must be **signed in** for session switching (the target session
  may be disconnected / locked; it must exist). Sign in to the target account
  once, then reconnect the app so the server refreshes its session list. Session
  IDs are resolved by username at switch time, so keys survive session
  re-creation/reboots.
- If the target account is not signed in and no password is saved, keys fail
  (the helper logs the reason). Signing out (`Sign out`) or rebooting removes
  that user's session; auto-login can still be used with a saved password.
- The helper runs as SYSTEM and can switch the console and change autologon; it
  is powerful, so protect `C:\ProgramData\StreamDeckSwitch` (the installer removes
  inheritance and grants only SYSTEM, Administrators and the installing user) and
  the `credentials.json` file.
- `tscon` requires the console session; remote/RDP-only setups may behave
  differently. Session parsing relies on the English `qwinsta` column layout.
- No UAC bypass is used. The helper is installed once with an elevated prompt;
  switching later needs no elevation.
