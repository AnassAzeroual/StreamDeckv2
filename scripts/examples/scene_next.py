#!/usr/bin/env python3
"""Demo "next scene" script.

The example action `scene.next` uses the `queue` concurrency policy: a second
press while the first run is active is queued (one waiting request) instead of
being dropped or rejected, which is the right behaviour for sequential scene
changes. This demo script prints and exits 0.
"""

from __future__ import annotations

import sys
import time


def main() -> int:
    print("scene_next: switching to the next OBS scene")
    # A little work so overlapping presses can actually exercise the queue.
    time.sleep(0.05)
    print("scene_next: done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
