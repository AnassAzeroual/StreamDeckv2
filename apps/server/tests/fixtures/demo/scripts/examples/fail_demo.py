#!/usr/bin/env python3
"""Demo failing script for the `demo.fail` action.

Always writes a diagnostic to stderr and exits 1. The server maps a non-zero
exit to `execution_finished` with `outcome.status = "failed"` and a bounded,
output-free message (for example `script 'fail_demo' exited with code 1`);
the captured stderr is available only in the server logs.
"""

from __future__ import annotations

import sys


def main() -> int:
    print("fail_demo: about to fail on purpose")
    print("fail_demo: this script always fails (stderr diagnostic)", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
