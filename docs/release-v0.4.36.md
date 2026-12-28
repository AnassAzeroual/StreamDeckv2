# StreamDeck v0.4.36

Adds the **Moon night** theme and switches every platform download to one uniform asset naming scheme.

## New theme: Moon night

- Deep indigo clear-night palette with silver-lavender accents
- **Full moon** with craters, soft halo and slow breathing glow behind the deck
- **Twinkling starfield** (~190 stars on desktop, 120 on mobile) with cross-glint on the brightest
- **Shooting stars** every ~2–5 seconds with glowing heads and fading tails
- Subtle pointer parallax across stars; key-click silvery ripple + star sparkle burst
- Mobile-friendly: delta-time based, 60fps cap, lower render scale, rotation-safe resizing

Settings → Appearance now lists eight themes: Midnight, Aurora, Daylight, Blush, Rainy day, Foggy day, Sunny day, Moon night.

## Uniform release asset names

Starting with v0.4.36, release downloads use:

| Platform | Asset |
|---|---|
| macOS client | `streamDeckv2-client-macos-64-<version>.dmg` |
| macOS server | `streamDeckv2-server-macos-64-<version>.dmg` |
| Windows client (portable/self-install) | `streamDeckv2-client-windows-64-<version>.exe` |
| Windows client (NSIS setup) | `streamDeckv2-client-setup-windows-64-<version>.exe` |
| Windows server app | `streamDeckv2-server-app-windows-64-<version>.exe` |
| Windows server CLI | `streamDeckv2-server-windows-64-<version>.exe` |
| Android APK | `streamDeckv2-android-<version>.apk` |

- macOS DMG checksums remain matching `<dmg>.sha256` sidecars; Windows SHA-256 entries remain in `SHA256SUMS.txt`.
- Client, server-app and Android auto-updaters and installers now resolve the new names.
- **One-time manual update:** versions 0.4.35 and older still look for the old `StreamDeck-…` names, so they cannot auto-update directly to v0.4.36. Install v0.4.36 manually once; updates after that use the new naming scheme.

## Also included in v0.4.35

- Foggy day: single-canvas normal-alpha shader removes the rectangular seam on Android rotation; lower density/opacity; hover fog warp removed while click swirl/ripple stay; mobile 60fps cap, reduced octaves/resolution, context-loss recovery.
- Sunny day: removed the repeating key glint reflection; softened light-theme key bottom edges; substantially lowered sun bloom/god-ray/haze/lens-flare brightness; removed hover warp/unused effects; click sparkle/ripple kept.
- Rainy day: frame-rate-independent physics fixes double speed on 120Hz Android displays.
- 190 Angular tests; Rust protocol, engine, client-core, server and loopback tests pass.
