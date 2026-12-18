#!/usr/bin/env python3
"""Demo "be right back" overlay toggle script.

The example action `brb.toggle` uses feedback = "toggle": the server flips
`active` only after this script succeeds, so the key stays illuminated while
the BRB scene is on air. This demo script prints and exits 0.
"""

from __future__ import annotations

import sys


def main() -> int:
    print("brb_toggle: toggling the BRB overlay/scene")
    print("brb_toggle: done")
    return 0


if __name__ == "__main__":
    sys.exit(main())
