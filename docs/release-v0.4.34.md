# StreamDeck v0.4.34

Adds explicit **None** choices to Feedback and Animation.

## What's new

- **Feedback → None (no feedback)** — the key still runs, but shows no success
  flash, no result badge, and no persistent lit state. Toggle/parallel rules stay
  valid and `initial_active` is cleared when switching to None.
- **Animation → None** — no press, completion, flip, bounce, pulse, shine or
  ripple motion on preview or live keys. Static feedback styling and independent
  background motion/artwork remain available.
- Preview and real key both respect the None selections; the preview shows a
  `NONE` state badge and keeps its artwork/typography styling.
- Protocol **v9** introduces the `none` enum values and the rolling compatibility
  window moves to **v7–v9** (ALPN `streamdeck/9`, `streamdeck/8`, `streamdeck/7`).
  v8 peers automatically see `none` as `momentary`/`classic`; server-owned None
  values are preserved when they save or import.
- 182 Angular tests; Rust protocol, engine, client-core, server and loopback tests
  cover the new compatibility window.
