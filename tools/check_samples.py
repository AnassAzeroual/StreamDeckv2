"""Cross-check config/server.example.toml actions against starter.json bindings.

A lightweight consistency check (the Rust server validates the config itself).
"""

from __future__ import annotations

import json
import re
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> None:
    config = tomllib.loads((ROOT / "config" / "server.example.toml").read_text(encoding="utf-8"))
    action_ids = {action["id"] for action in config.get("actions", [])}
    script_ids = {script["id"] for script in config.get("scripts", [])}
    step_scripts = {
        step["script"]
        for action in config.get("actions", [])
        for step in action.get("steps", [])
        if step.get("type") == "script"
    }
    bundle = json.loads((ROOT / "config" / "profiles" / "starter.json").read_text(encoding="utf-8"))
    bound = {
        key["action_id"]
        for profile in bundle["profiles"]
        for key in profile["keys"]
        if key.get("action_id")
    }

    missing_scripts = step_scripts - script_ids
    missing_actions = bound - action_ids
    unbound_actions = action_ids - bound

    print(f"actions: {len(action_ids)}; scripts: {len(script_ids)}")
    print(f"bound action IDs: {len(bound)}; actions not in starter profiles: {sorted(unbound_actions)}")
    print(f"action scripts missing from config: {sorted(missing_scripts)}")
    print(f"profile bindings missing from config: {sorted(missing_actions)}")

    if missing_scripts or missing_actions:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
