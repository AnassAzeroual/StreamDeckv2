# StreamDeck agent rules

## Mandatory UI/UX change rule

Apply this after **every** task that changes UI/UX, layout, copy, or interaction (phone, desktop, server UI, or web).

### 1. Final double-check before saying it's done

- Inspect the rendered result on the real target when available: phone via ADB in **portrait and landscape**, plus desktop/web at the relevant width. Source and tests alone are not enough.
- Review it as a modern app user would: hierarchy, legibility, spacing/alignment, contrast in the dark theme, touch targets, safe areas, clipping/truncation/overlap, unintended scroll, and clear close/cancel/back paths.
- Check the affected states where relevant: empty, loading, error, offline, warning, long labels, keyboard focus/ARIA.
- Run the relevant tests/build. Report only checks actually performed; say what was not verified.
- Fix clear in-scope issues found during this pass, then re-check.
- If something is still not good, or needs a larger redesign outside the request: **tell me plainly what is wrong and why, propose the improvement, and ask me whether to do it.** Do not hide it or claim it is finished.
- Final UI check: run `node scripts/fold-screens.mjs` (wipes and recreates `fold-screens/`, S25 by default, all pages in portrait+landscape with scroll shots). Then inspect the screens. Use `--page <name> --orientation portrait --no-scroll` for a single-screen check.

### 2. Always summarize

- **Hard cap: 5 short bullets or ~8 lines per final reply.** No section headers, tables, exhaustive test lists, or walkthroughs unless I ask for a detailed report.
- Cover only: what changed, what was checked, and any remaining issue/decision.
- Put the one thing I must decide or act on first.

### 3. Project preferences

- Keep the desktop / MacBook layout unchanged unless I ask for a desktop change.
- Phone layouts should stay compact and avoid unnecessary scroll; keep close/cancel paths obvious.
- Verify on the actual Samsung S25 when a phone change is involved; do not install on other ADB devices (e.g. the TV).
- A headless Android 17 emulator AVD `StreamDeck_API37` (usually `emulator-5554`) is installed for full-control automated checks. Target devices explicitly per command (`-s emulator-5554` or `-s R5CY42DCQAX`); never install or send input to the TV at `192.168.1.23:5555`.
