# User-mode request writer for the StreamDeck switch helper.
# Writes a small JSON request for the SYSTEM worker installed by
# install-switch-helper.ps1. No elevation is required to call this script.
param(
  [Parameter(Mandatory = $true)]
  [ValidateSet('switch_session', 'toggle_session', 'auto_login', 'list_sessions')]
  [string]$Action,
  [string]$User = ''
)

$ErrorActionPreference = 'Stop'
$dir = 'C:\ProgramData\StreamDeckSwitch'
if (-not (Test-Path -LiteralPath $dir)) {
  Write-Error 'StreamDeck switch helper is not installed. Run install-switch-helper.ps1 as administrator.'
  exit 2
}

$id = [guid]::NewGuid().ToString('N')
$request = [ordered]@{
  id           = $id
  action       = $Action
  username     = $User
  requested_by = $env:USERNAME
  requested_at = (Get-Date).ToString('o')
}
$tmp = Join-Path $dir ("request-$id.tmp")
$request | ConvertTo-Json -Compress | Set-Content -LiteralPath $tmp -Encoding UTF8
Move-Item -LiteralPath $tmp -Destination (Join-Path $dir 'request.json') -Force
