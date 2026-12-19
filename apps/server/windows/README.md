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

When the helper is installed, the server enumerates signed-in sessions
(`qwinsta`) and appends one read-only OS action per account to
`hello_accepted.system_actions`:

```json
{
  "id": "os.session.koco",
  "name": "Switch to KOCO",
  "description": "Switch to the session signed in as KOCO without signing out",
  "icon": "unlock",
  "target": "powershell.exe",
  "args": ["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden",
           "-ExecutionPolicy", "Bypass", "-File",
           "C:\\ProgramData\\StreamDeckSwitch\\request.ps1",
           "-Action", "switch_session", "-User", "KOCO"]
}
```

Choosing it creates a normal Launch key; pressing it writes a request and the
SYSTEM worker runs `tscon`. No password is stored or passed.

## Requirements and limits

- Both accounts must be **signed in** (the target session may be disconnected /
  locked; it must exist). Sign in to the target account once, then reconnect the
  app so the server refreshes its session list. Session IDs are resolved by
  username at switch time, so keys survive session re-creation/reboots.
- If the target account is not signed in, there is no session-switch action.
  Signing out (`Sign out`) or rebooting removes that user's session.
- This helper does **not** handle passwords or auto-login. Windows does not let
  a normal app submit credentials on the secure sign-in screen; password
  auto-login would require a sign-out + Windows autologon flow, which is a
  separate feature.
- The helper runs as SYSTEM and can switch the console; protect the
  `C:\ProgramData\StreamDeckSwitch` directory accordingly (the installer removes
  inheritance and grants only SYSTEM, Administrators and the installing user).
- `tscon` requires the console session; remote/RDP-only setups may behave
  differently. Session parsing relies on the English `qwinsta` column layout.
