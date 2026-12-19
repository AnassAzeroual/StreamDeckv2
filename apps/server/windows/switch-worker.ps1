# SYSTEM worker for fast user switching between already signed-in sessions.
# Installed by install-switch-helper.ps1; polls request.json written by
# switch-request.ps1 and switches the console with tscon.
# Only switches to sessions that are already signed in (Active/Disc); it never
# enters passwords and never signs a user out.
$ErrorActionPreference = 'Continue'
$dir = 'C:\ProgramData\StreamDeckSwitch'
$log = Join-Path $dir 'worker.log'

# One worker per machine.
$mutex = New-Object System.Threading.Mutex($false, 'Global\StreamDeckSwitchWorker')
if (-not $mutex.WaitOne(0)) {
  exit 0
}

function Write-WorkerLog([string]$message) {
  try {
    Add-Content -LiteralPath $log -Value ((Get-Date).ToString('o') + ' ' + $message) -Encoding UTF8
  } catch {}
}

function Get-UserSessions {
  $rows = @()
  $out = & "$env:WINDIR\System32\qwinsta.exe" 2>$null
  foreach ($line in $out) {
    $trimmed = ([string]$line).Trim()
    if (-not $trimmed) { continue }
    $tokens = $trimmed -split '\s+'
    if ($tokens.Count -lt 3) { continue }
    $idIndex = -1
    for ($i = 1; $i -lt $tokens.Count; $i++) {
      if ($tokens[$i] -match '^\d+$') { $idIndex = $i; break }
    }
    if ($idIndex -lt 1) { continue }
    $name = $tokens[0].TrimStart('>')
    $user = if ($idIndex -ge 2) { $tokens[1] } else { '' }
    $state = if ($idIndex + 1 -lt $tokens.Count) { $tokens[$idIndex + 1] } else { '' }
    if (-not $user) { continue }
    if ($state -notin @('Active', 'Disc')) { continue }
    $rows += [pscustomobject]@{
      Name  = $name
      User  = $user
      Id    = [int]$tokens[$idIndex]
      State = $state
    }
  }
  return $rows
}

Write-WorkerLog 'worker started'
while ($true) {
  try {
    $requestPath = Join-Path $dir 'request.json'
    if (Test-Path -LiteralPath $requestPath) {
      $processing = Join-Path $dir 'request.processing'
      try {
        Move-Item -LiteralPath $requestPath -Destination $processing -Force
      } catch {
        Start-Sleep -Milliseconds 200
        continue
      }

      $request = Get-Content -LiteralPath $processing -Raw | ConvertFrom-Json
      $response = [ordered]@{
        id           = [string]$request.id
        action       = [string]$request.action
        ok           = $false
        message      = ''
        completed_at = (Get-Date).ToString('o')
      }

      try {
        switch ([string]$request.action) {
          'list_sessions' {
            $sessions = @(Get-UserSessions)
            $response.ok = $true
            $response.message = (($sessions | ForEach-Object { "$($_.User):$($_.Id):$($_.State)" }) -join '; ')
          }
          'switch_session' {
            $target = [string]$request.username
            if (-not $target) { throw 'No target user supplied.' }
            $sessions = @(Get-UserSessions)
            $match = $sessions | Where-Object { $_.User -ieq $target } | Select-Object -First 1
            if (-not $match) {
              throw "No signed-in session for $target. Sign in to $target once, then switch without a password."
            }
            $active = $sessions | Where-Object { $_.Name -ieq 'console' -and $_.State -eq 'Active' } | Select-Object -First 1
            if ($active -and $active.User -ieq $target) {
              $response.ok = $true
              $response.message = "$target is already the active console session."
            } else {
              $output = & "$env:WINDIR\System32\tscon.exe" ([string]$match.Id) '/dest:console' 2>&1
              $code = $LASTEXITCODE
              if ($code -eq 0) {
                $response.ok = $true
                $response.message = "Switched console to $target (session $($match.Id)). " + ($output -join ' ')
              } else {
                throw "tscon exited $code : " + ($output -join ' ')
              }
            }
          }
          default {
            throw "Unknown action: $($request.action)"
          }
        }
      } catch {
        $response.message = $_.Exception.Message
      }

      $response | ConvertTo-Json -Compress | Set-Content -LiteralPath (Join-Path $dir 'response.json') -Encoding UTF8
      Write-WorkerLog ("{0} {1} ok={2} msg={3}" -f $response.id, $response.action, $response.ok, $response.message)
      Remove-Item -LiteralPath $processing -Force -ErrorAction SilentlyContinue
    }
  } catch {
    Write-WorkerLog ('worker error: ' + $_.Exception.Message)
  }
  Start-Sleep -Milliseconds 400
}
