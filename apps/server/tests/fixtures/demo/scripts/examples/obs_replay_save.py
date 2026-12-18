#!/usr/bin/env python3
"""Demo OBS replay-buffer save script.

The example action `obs.replay.save` declares a `file_exists` preflight for
`scripts/examples/demo_prereq.txt` (a stand-in for something external the
action needs, such as an OBS config or a token file). If that file is missing,
the runner fails the run before spawning anything and reports a bounded
preflight message; if it exists, this script runs.
"""

from __future__ import annotations

import os
import sys


def main() -> int:
    print("obs_replay_save: prerequisite present, saving replay buffer")
    print(f"obs_replay_save: request={os.environ.get('STREAMDECK_REQUEST_ID', '(unknown)')}")
    print("obs_replay_save: done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
