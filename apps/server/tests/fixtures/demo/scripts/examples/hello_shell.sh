#!/bin/sh
# Demo POSIX shell script for the StreamDeck v2 example config ("sh" runner).
#
# Demonstrates: fixed argv, configured environment overrides, and the
# correlation environment variables injected for every run.
#
# On Windows this requires Git Bash / WSL (or another `sh` on PATH); the
# example config declares a `command_available sh` preflight so a missing
# shell fails with a clear message instead of a spawn error.

printf 'hello from POSIX sh\n'
if [ "$#" -gt 0 ]; then
    printf 'args: %s\n' "$*"
else
    printf 'args: (none)\n'
fi

for name in STREAMDECK_DEMO STREAMDECK_RUN_ID STREAMDECK_ACTION_ID STREAMDECK_REQUEST_ID; do
    value=$(printenv "$name" 2>/dev/null || true)
    if [ -n "$value" ]; then
        printf '%s=%s\n' "$name" "$value"
    fi
done

printf 'hello_shell: done\n'
exit 0
