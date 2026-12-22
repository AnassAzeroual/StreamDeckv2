# StreamDeck v0.4.21

Wait / Timer appearance options: ring, progress bar, pulse, number, or none.

## What's new

When a step is **Wait**, the Action Builder now shows a **While running** selector:

| Style | Key while waiting |
|---|---|
| **Ring + countdown** | A circular accent ring drains around the remaining seconds. |
| **Progress bar** | The normal icon stays visible; a thin bar along the key's bottom edge drains. |
| **Pulse animation** | The normal icon gently scales/pulses with an accent glow. |
| **Number** | Shows the remaining whole seconds (the previous default). |
| **None** | Keeps the normal icon and running border only. |

Details:

- Built-in **Timer** now defaults to **Ring + countdown**. Existing Wait steps
  keep **Number** unless changed, so older actions look the same.
- Wait duration has quick presets: **10 s, 30 s, 1 min, 5 min, 10 min**.
  Presets only change the duration; the selected animation style is preserved.
- The progress ring/bar use the key accent color and transition smoothly between
  the server's one-second countdown ticks. `prefers-reduced-motion` disables
  the pulse and progress transitions.
- The existing feedback setting controls the completion flash. The existing
  "If pressed while running" setting is relabeled to make the timer choices
  clearer: **Ignore (keep running)** and **Restart (cancel previous)**.
- The countdown protocol is extended additively with `total_ms` and `style` so
  the key can compute proportional progress. Older clients ignore the new
  fields; older servers produce a number-style countdown.

Not included in this patch: pause/resume, add-time, cancel-only, finish
chime/vibrate, and repeat-until-tapped alerts. The current completion flash and
Done badge remain.

## Verification

- Angular tests: 28 files / 134 tests passed, including the five display
  choices, duration presets, preserved style on duration edits, Timer's ring
  default, and ring/bar DOM rendering with a computed 25% bar.
- Rust: protocol 43, engine 47, client-core 49, server lib 73 tests passed;
  loopback countdown test passed with `total_ms=600` and `style=ring`.
- Windows server, Windows client + NSIS and Android APK builds completed.

## Manual update

Local apps were **left on v0.4.20** so the update buttons can be used to test
this release manually. Publish date: 2026-12-22.

## Asset SHA-256

```text
d4e5e15d2df9fedde24e0bab7c00429707e9a34570405ecd9f62f099feb41ec9  StreamDeck-0.4.21-android.apk
efd5478b0cbd9e631ecaf34d8e75706811f8b422ee6cc26bc48ad84c3b9db98e  StreamDeck-0.4.21-windows-x64-client.exe
b12239871f70499683c930c09e21a21f7a0c841ef4e8955f3c88d54649f233be  StreamDeck-Client-Setup-0.4.21-windows-x64.exe
7caa45dcd93eab206066d1d67e1a78a774c707eb98160e9a4d6b577b131a656e  StreamDeck-Server-0.4.21-windows-x64.exe
ec37ce735cefb98ef696fe7e22862f1ddf2a3d2b7e397690f6cfc860e001ed56  StreamDeck-Server-App-0.4.21-windows-x64.exe
```

