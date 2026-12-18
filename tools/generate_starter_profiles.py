"""Generate config/profiles/starter.json (15, 32, and 40 key demo layouts).

The action IDs must match config/server.example.toml. Run from the repo root:
    python tools/generate_starter_profiles.py
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "config" / "profiles" / "starter.json"

PROFILE_IDS = {
    15: "4a7c1e02-5b6d-4f8a-9c3e-1d2f3a4b5c01",
    32: "6b8d2f13-6c7e-4a9b-8d4f-2e3a4b5c6d02",
    40: "7c9e3a24-7d8f-4b0c-9e5a-3f4b5c6d7e03",
}

# (action_id, label, icon, color)
ACTIONS = [
    ("mic.toggle", "Mic", "mic", "#f97316"),
    ("obs.record.toggle", "Record", "record", "#ef4444"),
    ("obs.replay.save", "Replay", "save", "#22c55e"),
    ("scene.next", "Scene", "skip-forward", "#38bdf8"),
    ("brb.toggle", "BRB", "pause", "#a855f7"),
    ("volume.down", "Vol -", "volume-down", None),
    ("volume.up", "Vol +", "volume-up", None),
    ("media.play_pause", "Play", "play", None),
    ("macro.copy", "Copy", "scissors", None),
    ("macro.paste", "Paste", "clipboard", None),
    ("macro.text", "Type", "keyboard", None),
    ("demo.python", "Python", "terminal", "#38bdf8"),
    ("demo.powershell", "PowerShell", "terminal", "#38bdf8"),
    ("demo.shell", "Shell", "terminal", "#38bdf8"),
    ("multi.demo", "Multi", "zap", "#facc15"),
    ("demo.fail", "Fail Demo", "alert-triangle", "#f43f5e"),
]


def key(slot: int, action: str | None, label: str, icon: str, color: str | None = None) -> dict:
    entry: dict = {"slot": slot}
    if action is not None:
        entry["action_id"] = action
    entry["label"] = label
    entry["icon"] = icon
    if color is not None:
        entry["color"] = color
    return entry


def profile(name: str, columns: int, rows: int, action_count: int) -> dict:
    slots = columns * rows
    entries: list[dict] = []
    for slot in range(slots):
        if slot < action_count:
            action_id, label, icon, color = ACTIONS[slot]
            entries.append(key(slot, action_id, label, icon, color))
        else:
            entries.append(key(slot, None, "Open", "layout-grid"))
    return {
        "id": PROFILE_IDS[slots],
        "name": name,
        "layout": {"columns": columns, "rows": rows},
        "keys": entries,
        "appearance": {"theme": "midnight", "accent": "#38bdf8"},
    }


def main() -> None:
    bundle = {
        "format": "streamdeck.profiles",
        "schema_version": 1,
        "profiles": [
            # 15-key layout: actions 0..=14 (includes multi.demo, omits demo.fail).
            profile("Streaming 15", 3, 5, 15),
            # 32/40 layouts include all 16 actions plus label-only placeholder tiles.
            profile("Studio 32", 4, 8, 16),
            profile("Control 40", 5, 8, 16),
        ],
        "exported_at_ms": 1766000000000,
        "app_version": "0.1.0",
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(bundle, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {OUT} ({len(bundle['profiles'])} profiles)")


if __name__ == "__main__":
    main()
