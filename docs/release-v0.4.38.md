# StreamDeck v0.4.38

Build & release pipeline speed-up. No app-feature changes.

## What changed

- Release Rust profile: `lto = "off"`, `opt-level = 1`, `codegen-units = 16` (still stripped). Thin LTO + serial `codegen-units=1` was ~16 of the 21 minutes spent building the macOS universal client on CI.
- macOS client is now built as **two parallel jobs** (`arm64` and `x86_64`), then `lipo`-combined, signed and packaged into the one universal DMG.
- macOS toolchain pinned to 1.98.1 (matching `rust-toolchain.toml` and Windows); fresh cache keys for the new profile.
- Cargo network retry/timeout resilience, and build retries for transient crates.io failures.
- Local benchmark: universal client build from 1m13s warm (thin LTO) to ~21s warm / 45s including dependency rebuild (fast profile). CI wall time depends on runner queue.

## Trade-off

- The macOS app binary is larger (~37 MB uncompressed vs ~23 MB) and uses a lighter optimization level. UI/runtime impact is negligible.
- All features from v0.4.37 remain: Windows self-install client with Apps & Features uninstaller, Moon night and the other themes, uniform `streamDeckv2-…` asset names.
