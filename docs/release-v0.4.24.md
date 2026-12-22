# StreamDeck v0.4.24

Reconnect fix: a transient Hello/timeout failure no longer ends the Android
supervisor until the user reconnects manually.

## Observed evidence on the phone

After StreamDeck had been idle in the background for about 2h20m, the user
returned to it at 21:26. The Android app process (`pid 8507`) was alive and the
same `MainActivity` resumed; the Rust supervisor was not restarted.

Server log around that resume:

```text
21:26:03.204  QUIC connection accepted peer=192.168.1.53:48814
21:26:08.539  session ended peer=192.168.1.53:48814 exit=Disconnected
```

No `session authenticated` line appeared, and no more connection attempts
followed. The gap is **5.335 s**. The client's `RPC_TIMEOUT` is exactly
**5 s**. The Android UI ended on the Choose-PC screen; a manual tap on the PC
card reconnected successfully (QUIC accepted 21:31:11, authenticated
21:31:14).

## Root cause

`perform_hello()` in `streamdeck-client-core` treated **every** `rpc_frame`
error as fatal:

```rust
Err(failure) => return HelloOutcome::Fatal(failure.to_string()),
```

`rpc_frame` returns the same error for a timeout, closed stream, or transport
failure. `authenticate()` then set `ConnectionPhase::Error`, and
`run_session()` exited on `SessionStep::Fatal` — **without retrying**. Thus one
missed Hello reply after a long Android freeze left the app disconnected until
the user tapped the PC again.

The incoming UDP/QUIC connection had already been accepted by the server; the
reply simply did not complete inside the 5 s Hello window. A retry would have
recovered, and did recover when the user manually tapped the server card.

## Fix

- Added a transient `HelloOutcome::Retry(String)` result.
- A timeout/closed/transport failure during the Hello RPC now returns that
  transient result. `authenticate()` calls the existing `retry_delay()` and
  returns `SessionStep::Reconnect(delay)`, so the supervisor sets
  `Reconnecting`, increments the attempt counter, waits the bounded backoff
  (max ~5 s), and tries again.
- Explicit server errors (for example an unsupported protocol) remain fatal;
  only transport/timeout failures during Hello are retryable.
- Added a regression test for the retry transition; client-core tests pass
  (44 tests).

## Verification and local sync

- Incident evidence on the attached Android phone (v0.4.23): server log showed
  QUIC accepted → `Disconnected` 5.335 s later with no authentication and no
  subsequent reconnect attempts; a manual tap reconnected immediately.
- Client-core tests: 44 passed, including the new
  `transient_hello_failure_schedules_a_reconnect_instead_of_stopping` test.
- Windows server/client + NSIS and Android APK built and published.
- **Live Android hint update passed:** the v0.4.23 phone (native state
  `up_to_date latest=0.4.23`) was offered v0.4.24 only by the updated server.
  Tapping the download icon produced:

  ```text
  server hint: requested=0.4.24 installed=0.4.23 phase=up_to_date latest=0.4.23
  update hint from server: latest=0.4.24 (StreamDeck-0.4.24-android.apk)
  update action requested: phase=available latest=0.4.24
  update download response: HTTP 200 length=13125402
  ```

  Play Protect reported the app safe; Android installed versionName 0.4.24 /
  versionCode 4024, and the relaunched app logged
  `update check: current=0.4.24 latest=0.4.24 -> up_to_date`.
- Local sync: server app/CLI, Windows client, and Android client all match
  v0.4.24 release assets. Windows client was updated from the deck update
  button; server was installed directly from its release asset after its
  PowerShell update check hit a transient DNS failure.
