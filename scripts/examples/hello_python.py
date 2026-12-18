#!/usr/bin/env python3
"""Demo Python script for the StreamDeck v2 example config.

Demonstrates: fixed argv, configured environment overrides, and the
correlation environment variables the server injects for every run
(STREAMDECK_RUN_ID, STREAMDECK_ACTION_ID, STREAMDECK_REQUEST_ID).

Unlike a real integration (which would talk to OBS, Spotify, ...), this
script only prints what it received and exits 0. Its stdout/stderr are
captured by the server (bounded) and written to the per-run log; they are
never sent to the phone.
"""

from __future__ import annotations

import os
import sys


def main(argv: list[str]) -> int:
    version = ".".join(str(part) for part in sys.version_info[:3])
    print(f"hello from Python {version}")
    print("args: " + (" ".join(argv[1:]) if len(argv) > 1 else "(none)"))
    for name in (
        "STREAMDECK_DEMO",
        "STREAMDECK_RUN_ID",
        "STREAMDECK_ACTION_ID",
        "STREAMDECK_REQUEST_ID",
    ):
        value = os.environ.get(name)
        if value:
            print(f"{name}={value}")
    print("hello_python: done")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
