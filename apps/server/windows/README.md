# Windows fast-user-switch helper

Optional helper that lets Stream Deck keys switch the Windows console between
**already signed-in** user sessions without entering a password (Fast User
Switching), keeping both sessions logged in and their apps running.

The helper is deliberately narrow: **only signed-in sessions can be switched
to.** It never enters passwords, never signs the current user out, and never
changes Windows autologon settings. Password auto-login was removed on
2026-12-20 after it locked a user out of the current session (see
[incident note](#why-auto-login-was-removed)).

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
  accounts/session switching.

The installer also removes legacy `credentials.json` / `autologin.pending.json`
files from the retired auto-login feature and clears any pending Windows
autologon values.

No UAC prompt is needed again for normal switching. To remove: delete the
scheduled task `StreamDeckSwitchHelper` and the `C:\ProgramData\StreamDeckSwitch`
directory.

## How keys use it

When the helper is installed, the server advertises the accounts that currently
have a signed-in session (`user_accounts` in `hello_accepted`). The client's
**User accounts** chooser category creates normal Launch actions that run
`request.ps1`:

```text
powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass ^
  -File C:\ProgramData\StreamDeckSwitch\request.ps1 -Action switch_session -User KOCO
```

or, for one key that works both ways:

```text
powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass ^
  -File C:\ProgramData\StreamDeckSwitch\request.ps1 -Action toggle_session
```

Pressing a key writes a request; the SYSTEM worker resolves the target's current
session and runs `tscon`. No password, credentials or autologon settings are
involved.

### One-key toggle (`toggle_session`)

The worker reads the active console session, picks another signed-in session
(skipping `services`/listeners), and runs `tscon`. If no other account is signed
in it replies with an error explaining that. This is the least error-prone key
for phone use: press it once to go to the other account and again to come back.
The **Switch user** key in the local deck uses `toggle_session`.

## Logs and troubleshooting

Two logs show what happened when a key is pressed:

- `C:\ProgramData\StreamDeckSwitch\worker.log` — every helper request, including
  no-ops and failures. Example no-op:
  `switch_session ok=True msg=devtips is already the active console session.`
  (pressing “Switch to devtips” while already in devtips). A real switch:
  `toggle_session ok=True msg=Switched console from devtips to KOCO (session 2).`
  or `switch_session ok=True msg=Switched console from devtips to KOCO (session 2).`
- `%LOCALAPPDATA%\StreamDeck\data\logs\server.log` — the server logs the key
  action run (`action_id=custom.…`), and Windows'
  `Microsoft-Windows-TerminalServices-LocalSessionManager/Operational` log
  records the actual session reconnection (`Session reconnection succeeded …`).
- If a switch key seems to “do nothing”, check whether its label is the
  **current** account (a no-op by design) and read the last `worker.log` line.
  A real switch disconnects the current desktop and reconnects the target; both
  sessions stay logged in.
- If a `switch_session` request fails with `No signed-in session for <user>`, the
  target is signed out; pressing that key again keeps failing (and changes
  nothing) until the target signs in. It will **not** sign out the current user.
  Use the one-key **Switch user** toggle when both accounts are signed in.
- The helper restarts and re-applies `LogonUI\UserSwitch\Enabled = 1` and
  `LogonUI\FaceLogon\UserSwitchEnabled = 1` every ~10 s. Windows 11 25H2 resets
  them on sign-in; without them the sign-in screen hides the other accounts.
  The old generic `tsdiscon` OS action was removed — it only reached the
  sign-in screen and read like a lock.

## Requirements and limits

- Both accounts must be **signed in** for session switching (the target session
  may be disconnected / locked; it must exist). Sign in to the target account in
  Windows once, then reconnect the app so the server refreshes its account list.
  Session IDs are resolved by username at switch time, so keys survive session
  re-creation.
- Signing out (`Sign out`), shutting down or rebooting removes that user's
  session. After a reboot, sign in to the second account once to enable
  switching again; the helper cannot and will not sign it in for you.
- The helper runs as SYSTEM and can switch the console. Protect
  `C:\ProgramData\StreamDeckSwitch` (the installer removes inheritance and grants
  only SYSTEM, Administrators and the installing user).
- `tscon` requires the console session; remote/RDP-only setups may behave
  differently. Session parsing relies on the English `qwinsta` column layout.
- No UAC bypass is used. The helper is installed once with an elevated prompt;
  switching later needs no elevation.

## Why auto-login was removed

An earlier helper could sign out the current user and write Windows autologon
settings (`AutoAdminLogon`, `ForceAutoLogon`) to sign in as an offline account
with a saved password. On 2026-12-20 a switch key pressed while the target was
signed out fell back to that auto-login, signed out the active account, and left
Windows signing back into the target after every reboot; the user was locked out
of the other session until the autologon values were cleared. The fallback,
password storage, `auto_login` action and credential RPC were removed. Only
signed-in session switching and the toggle remain, and no key can sign out the
current user.
