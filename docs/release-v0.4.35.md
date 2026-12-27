# StreamDeck v0.4.35

A visual release: seven app-wide themes, animated weather atmospheres, themed keys, and new key feedback options.

## Theme system

- **Settings → Appearance** now offers seven complete palettes:
  - **Midnight** — deep navy, electric cyan, violet glow
  - **Aurora** — deep emerald night with teal light and violet aurora
  - **Daylight** — warm linen paper with deep teal and terracotta
  - **Blush** — soft rose-petal white with pink and berry accents
  - **Rainy day** — dark storm window with falling rain and glass keys
  - **Foggy day** — cold silver-blue volumetric mist with frosted glass keys
  - **Sunny day** — One UI weather-lock-screen daylight with sunbeams and golden bokeh
- Theme selection persists locally, applies before Angular boots (no flash), and follows into the native window titlebar.
- Default keys now follow the active theme surface/text/border (explicit per-key artwork/colors still override); light themes use soft bottom edges instead of dark slabs.

## Theme animations

- **Rainy day** — canvas 3D rain: wind, mouse deflection removed for calm motion, droplets that stick, merge and glide down real keys, impact splashes, wet trails, and key-press droplet scatter. Frame-rate independent for 120Hz phones; 60fps mobile cap and lower render scale.
- **Foggy day** — WebGL domain-warped volumetric fog: breathing fog drift, key-click swirl impulse and pearlescent ripple. Single normal-alpha canvas shader removes Android rotation seams; mobile octave/resolution scaling, 60fps cap, ResizeObserver/orientation handling and WebGL context recovery.
- **Sunny day** — Canvas2D weather-lock-screen atmosphere: breathing sun bloom, volumetric god rays, drifting haze banks, lens-flare orbs, golden bokeh/dust motes, pointer parallax, key-click sparkle burst + sunlit ripple + sunbeam pulse; frosted glass keys with warm hover glow. Reduced sun/haze brightness for readable light-theme screens.

## Key editing & sound

- **Feedback → None** (no flash, badge, or lit state) and **Animation → None** (no press/completion motion); protocol **v9** with v7–v9 rolling window.
- **Key click sound → None (silent)** in Settings.
- **Sticky key preview** while editing appearance; Edit key header scrolls away.
- Per-key background color/art/motion, text color/font/size, and 3×3 text position from the previous theme work.
- 190 Angular tests; Rust protocol, engine, client-core, server and loopback tests pass.

## Platform notes

- macOS: universal client + server DMGs, self-signed; right-click → Open on first launch.
- Windows: x64 client portable + NSIS setup and server CLI/app.
- Android: arm64-v8a signed APK with debug key for sideloading; allow unknown sources.
