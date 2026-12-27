# StreamDeck v0.4.34

Adds explicit **None** choices to Feedback and Animation, plus three app-wide themes.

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
- **App-wide themes** — Settings → Appearance lets the user choose **Midnight**,
  **Aurora**, **Daylight**, **Blush**, or **Rainy day**. Every screen, card, form, dialog, menu, chip, deck
  surface and native titlebar changes palette immediately. The selection persists
  locally and is applied before Angular boots (no flash). Key tiles stay dark
  objects in every theme, preserving key artwork and text legibility.
- The theme picker uses native radio inputs, keyboard focus rings, selected-state
  checks, and a palette preview per theme; Daylight keeps text contrast above
  WCAG AA on primary surfaces.
- **Key click sound → None (silent)** — the Settings key-sound list now leads with a silent option; selecting it stops the deck click (and hides the preview button).
- 190 Angular tests; Rust protocol, engine, client-core, server and loopback tests
  cover the new compatibility window.
