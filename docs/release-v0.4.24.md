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

## Build

- Windows server/client + NSIS and Android APK built and published.

