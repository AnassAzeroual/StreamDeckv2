# Demo PowerShell script for the StreamDeck v2 example config ("powershell" runner).
#
# Demonstrates: fixed argv, configured environment overrides (STREAMDECK_DEMO=1
# is set in server.toml and checked by an env_set preflight), and the
# correlation environment variables injected for every run.
#
# The runner invokes this as:
#   powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <this> <args...>
# Windows PowerShell does not propagate native exit codes automatically, so the
# script ends with an explicit `exit 0`.

Write-Output ("hello from Windows PowerShell " + $PSVersionTable.PSVersion.ToString())
if ($args.Count -gt 0) {
    Write-Output ("args: " + ($args -join " "))
} else {
    Write-Output "args: (none)"
}

foreach ($name in @("STREAMDECK_DEMO", "STREAMDECK_RUN_ID", "STREAMDECK_ACTION_ID", "STREAMDECK_REQUEST_ID")) {
    $value = [Environment]::GetEnvironmentVariable($name)
    if ($value) {
        Write-Output ("{0}={1}" -f $name, $value)
    }
}

Write-Output "hello_powershell: done"
exit 0
