#!/usr/bin/env python3
"""Final script step of the `multi.demo` action chain.

`multi.demo` demonstrates a sequential multi-step action: a cancellation-aware
wait, then a macro step (typing "StreamDeck v2"), then this script. Steps run
in order; a failure in any step skips the rest and reports the run as failed.
"""

from __future__ import annotations

import os
import sys


def main() -> int:
    print("sequence: wait + macro finished, running the final script step")
    print(f"sequence: action={os.environ.get('STREAMDECK_ACTION_ID', '(unknown)')}")
    print("sequence: done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
