# StreamDeck v0.4.33

A feature release focused on making keys feel alive and fully personalisable.

## What's new

- **Styled Action Builder controls** — custom searchable option menus with icons,
  descriptions, disabled states, keyboard navigation, automatic upward placement,
  and a larger animated Repeat checkbox.
- **Interactive 3D key feedback preview** — press the preview to replay Momentary
  flashes or switch Toggle lit state. Toggle keys stay lit with a breathing glow.
- **Real-key 3D feedback** — deck keys now animate with an immediate 3D press,
  accent-coloured 3D success flash/shine, coloured running pulse, and persistent
  lit state for active toggles.
- **Animation presets** — choose 3D Classic, Bounce, Flip, Pulse, Shine, or Ripple
  beside Feedback. Presets play on both the preview and the real key, and persist
  through protocol v8.
- **Per-key Background & Text controls** — solid background colours, eight artwork
  backgrounds (Aurora, Nebula, Sunset, Ocean, Forest, Grid, Ember, Stars), four
  background motions (Drift, Breathe, Shimmer, Orbit), text colours, six fonts,
  three sizes, and a 3×3 text-position picker. Background artwork, text styling
  and motion persist and synchronise with the profile.
- **Protocol v8** — supports v8 plus the rolling v6/v7 compatibility window;
  legacy peers receive compatible views and keep server-owned repeat/animation/
  appearance choices when they save or import profiles.
- **Stable preview and deck rendering** — preview and live keys share appearance
  classes, typography, alignment, artwork layers and drift/breathe/shimmer/orbit
  motion.

## Verification

- Angular: 179 tests across 32 files passing.
- Rust: protocol, engine, client-core and server unit suites plus server loopback
  integration tests passing; full formatting checks pass.
- Local macOS server and client rebuilt, installed and validated with the new
  select menus, animation presets, background artwork/motion and text positioning.
