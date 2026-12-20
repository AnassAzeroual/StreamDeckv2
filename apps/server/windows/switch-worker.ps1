# SYSTEM worker for fast user switching between already signed-in sessions.
# Installed by install-switch-helper.ps1; polls request.json written by
# switch-request.ps1 and switches the console with tscon.
#
# Scope is intentionally narrow: it only switches between sessions that are
# already signed in (Active/Disc). It never enters passwords, never signs a user
# out, and never changes Windows autologon settings.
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

# Windows 11 25H2 can reset the sign-in account-chooser switches; keep them on
# so the sign-in screen lists the other signed-in account.
function Enable-UserSwitch {
  try {
    $userSwitch = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI\UserSwitch'
    $faceLogon = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI\FaceLogon'
    if (-not (Test-Path $userSwitch)) { New-Item -Path $userSwitch -Force | Out-Null }
    if (-not (Test-Path $faceLogon)) { New-Item -Path $faceLogon -Force | Out-Null }
    New-ItemProperty -Path $userSwitch -Name Enabled -PropertyType DWord -Value 1 -Force | Out-Null
    New-ItemProperty -Path $faceLogon -Name UserSwitchEnabled -PropertyType DWord -Value 1 -Force | Out-Null
  } catch {
    Write-WorkerLog ('enable user switch failed: ' + $_.Exception.Message)
  }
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
    if ($idIndex -eq 1) {
      # Disconnected local sessions can have an empty SESSIONNAME column:
      # "         KOCO                      2  Disc"
      # tokens[0] is the user; skip services/listeners that share this shape.
      $name = ''
      $user = $tokens[0].TrimStart('>')
      $state = if ($tokens.Count -gt 2) { $tokens[2] } else { '' }
      if ($user -ieq 'services' -or $user -ieq 'rdp-tcp') { continue }
    } else {
      $name = $tokens[0].TrimStart('>')
      $user = $tokens[1]
      $state = if ($idIndex + 1 -lt $tokens.Count) { $tokens[$idIndex + 1] } else { '' }
    }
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

function Switch-ToSession($active, $match) {
  $output = & "$env:WINDIR\System32\tscon.exe" ([string]$match.Id) '/dest:console' 2>&1
  $code = $LASTEXITCODE
  if ($code -ne 0) {
    throw "tscon exited $code : " + ($output -join ' ')
  }
  if ($active) {
    return "Switched console from $($active.User) to $($match.User) (session $($match.Id)). " + ($output -join ' ')
  }
  return "Switched console to $($match.User) (session $($match.Id)). " + ($output -join ' ')
}

Add-Content -LiteralPath $log -Value ((Get-Date).ToString('o') + ' worker starting; actions: switch_session, toggle_session, list_sessions') -Encoding UTF8
Enable-UserSwitch
Write-WorkerLog 'worker started'
$lastSwitchFix = Get-Date
while ($true) {
  try {
    if (((Get-Date) - $lastSwitchFix).TotalSeconds -ge 10) {
      Enable-UserSwitch
      $lastSwitchFix = Get-Date
    }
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
              # Fail closed: a switch key never signs out the current user and
              # never starts an autologon. Both accounts must already be signed in.
              throw "No signed-in session for $target. Nothing was changed. Sign in to $target in Windows first (both accounts must be signed in)."
            }
            $active = $sessions | Where-Object { $_.Name -ieq 'console' -and $_.State -eq 'Active' } | Select-Object -First 1
            if ($active -and $active.User -ieq $target) {
              $response.ok = $true
              $response.message = "$target is already the active console session."
            } else {
              $response.message = Switch-ToSession $active $match
              $response.ok = $true
            }
          }
          'toggle_session' {
            # Single-key workflow: switch to the other signed-in account,
            # whichever account is currently on the console.
            $sessions = @(Get-UserSessions)
            $active = $sessions | Where-Object { $_.Name -ieq 'console' -and $_.State -eq 'Active' } | Select-Object -First 1
            if (-not $active) { throw 'No active console session was found.' }
            $match = $sessions | Where-Object {
              $_.User -ine $active.User -and $_.Id -ne 0 -and
              $_.User -notin @('services', 'rdp-tcp') -and
              $_.State -in @('Active', 'Disc')
            } | Select-Object -First 1
            if (-not $match) {
              throw "No other signed-in account is available to switch to (active: $($active.User)). Sign in to the other account in Windows first."
            }
            $response.message = Switch-ToSession $active $match
            $response.ok = $true
          }
          default {
            throw "Unknown action: $($request.action) (this helper only supports switch_session, toggle_session and list_sessions)."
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
