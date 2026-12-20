# One-time elevated installer for the StreamDeck fast-user-switch helper.
#
# Creates C:\ProgramData\StreamDeckSwitch with scripts writable by the current
# user and read/run by SYSTEM, and registers a SYSTEM task that starts at boot.
# After this, switch keys can move the console between already signed-in user
# sessions without passwords or further UAC prompts (switch-request.ps1).
#
# Run from an elevated PowerShell:
#   powershell -ExecutionPolicy Bypass -File install-switch-helper.ps1
$ErrorActionPreference = 'Stop'
$source = Split-Path -Parent $MyInvocation.MyCommand.Path
$dir = 'C:\ProgramData\StreamDeckSwitch'

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  throw 'Run this script as administrator (right-click PowerShell -> Run as administrator).'
}

New-Item -ItemType Directory -Path $dir -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $source 'switch-worker.ps1') -Destination (Join-Path $dir 'worker.ps1') -Force
Copy-Item -LiteralPath (Join-Path $source 'switch-request.ps1') -Destination (Join-Path $dir 'request.ps1') -Force

# The password auto-login feature was removed in 2026-12-20. Clean up its
# legacy files and, if a one-shot autologon was still pending, clear the
# Winlogon values so Windows cannot log the target account in automatically.
$pendingAutoLogin = Join-Path $dir 'autologin.pending.json'
if (Test-Path -LiteralPath $pendingAutoLogin) {
  $winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
  Set-ItemProperty -Path $winlogon -Name AutoAdminLogon -Value '0' -Force
  Set-ItemProperty -Path $winlogon -Name ForceAutoLogon -Value '0' -Force
  foreach ($name in @('DefaultPassword', 'DefaultUserName', 'DefaultDomainName', 'AutoLogonSID')) {
    Remove-ItemProperty -Path $winlogon -Name $name -ErrorAction SilentlyContinue
  }
}
foreach ($legacy in @('credentials.json', 'autologin.pending.json')) {
  Remove-Item -LiteralPath (Join-Path $dir $legacy) -Force -ErrorAction SilentlyContinue
}

# SYSTEM/Administrators full control; the installing user may write requests.
# Other users (including KOCO) get no access.
$user = $env:USERNAME
& icacls.exe $dir /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' "${user}:(OI)(CI)M" | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'icacls failed while restricting the helper directory.' }

$taskName = 'StreamDeckSwitchHelper'
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "C:\ProgramData\StreamDeckSwitch\worker.ps1"'
$trigger = New-ScheduledTaskTrigger -AtStartup
$taskPrincipal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
  -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Principal $taskPrincipal -Settings $settings -Force | Out-Null

Set-Content -LiteralPath (Join-Path $dir 'installed.txt') -Value ("installed " + (Get-Date).ToString('o')) -Encoding UTF8

# Restart the worker so the freshly copied script is used.
try { Stop-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue } catch {}
Start-Sleep -Milliseconds 500
Start-ScheduledTask -TaskName $taskName

Write-Output "StreamDeck switch helper installed at $dir (task $taskName)."
