#!/usr/bin/env python3
"""Demo OBS record toggle script.

The example action `obs.record.toggle` uses feedback = "toggle": the server
flips the action's `active` indicator only after this script exits 0. A real
script would call the OBS WebSocket API to start/stop recording and raise on
failure; this demo only reports what it would do.

The run log (`logs/scripts/<run-id>.log`) and stdout are the only place the
correlation IDs appear; the phone never sees script output.
"""

from __future__ import annotations

import os
import sys


def main() -> int:
    action = os.environ.get("STREAMDECK_ACTION_ID", "(unknown action)")
    run_id = os.environ.get("STREAMDECK_RUN_ID", "(unknown run)")
    print(f"obs_record_toggle: action={action} run_id={run_id}")
    print("obs_record_toggle: would toggle OBS recording via the OBS WebSocket API")
    print("obs_record_toggle: done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
