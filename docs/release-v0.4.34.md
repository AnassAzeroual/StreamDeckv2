# StreamDeck v0.4.34

Adds explicit **None** feedback/animation choices, seven app-wide themes including
**Rainy day** rain, **Foggy day** volumetric fog and **Sunny day** weather-lock-screen
atmosphere, a silent key-click option, and a sticky key preview.

## What's new

- **Feedback → None (no feedback)** — the key still runs, but shows no success
  flash, no result badge, and no persistent lit state.
- **Animation → None** — no press, completion, flip, bounce, pulse, shine or
  ripple motion on preview or live keys.
- Preview and real keys both respect the None selections; the preview shows a
  `NONE` state badge.
- Protocol **v9** introduces the `none` enum values and the rolling compatibility
  window moves to **v7–v9** (ALPN `streamdeck/9`, `streamdeck/8`, `streamdeck/7`).
  v8 peers automatically see `none` as `momentary`/`classic`; server-owned None
  values are preserved when they save or import.
- **App-wide themes** — Settings → Appearance offers **Midnight**, **Aurora**,
  **Daylight**, **Blush**, and **Rainy day**. The selection persists locally,
  applies before Angular boots, and syncs the native window titlebar.
- **Themed default keys** — keys without explicit style/background/text follow the
  active theme surface and text; explicit per-key artwork and colors still
  override.
- **Rainy day** — a canvas rain engine draws 3D falling rain, droplets that stick,
  merge and glide on real keys, impact splashes, wet trails and key-press droplet
  scatter. No lightning strobe.
- **Key click sound → None (silent)** — the Settings key-sound list leads with a
  silent option; selecting it disables the click and hides the preview button.
- **Sticky key preview** — while editing key appearance, the Edit key title
  scrolls away and the key preview stays pinned beside the scrolling controls so
  style and color changes remain visible.
- 190 Angular tests; Rust protocol, engine, client-core, server and loopback tests
  cover the new compatibility window.
