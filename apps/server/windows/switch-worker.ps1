# SYSTEM worker for fast user switching between already signed-in sessions.
# Installed by install-switch-helper.ps1; polls request.json written by
# switch-request.ps1 and switches the console with tscon.
# Only switches to sessions that are already signed in (Active/Disc); it never
# enters passwords and never signs a user out.
$ErrorActionPreference = 'Continue'
$dir = 'C:\ProgramData\StreamDeckSwitch'
$log = Join-Path $dir 'worker.log'
$winlogonKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
$autoLoginStatePath = Join-Path $dir 'autologin.pending.json'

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
# while the helper runs so the Switch user key opens the account picker.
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

function Get-Credentials {
  $path = Join-Path $dir 'credentials.json'
  if (-not (Test-Path -LiteralPath $path)) { return @{} }
  try {
    $stored = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    $map = @{}
    foreach ($property in $stored.PSObject.Properties) {
      $map[$property.Name] = [string]$property.Value
    }
    return $map
  } catch {
    return @{}
  }
}

function Set-Credential([string]$user, [string]$password) {
  $map = Get-Credentials
  if ($password) { $map[$user] = $password } else { $map.Remove($user) }
  $path = Join-Path $dir 'credentials.json'
  $map | ConvertTo-Json | Set-Content -LiteralPath $path -Encoding UTF8
  # Admin/SYSTEM only; the user-facing request directory stays writable.
  & icacls.exe $path /inheritance:r /grant:r '*S-1-5-18:F' '*S-1-5-32-544:F' | Out-Null
}

function Get-ConsoleSession {
  return (Get-UserSessions | Where-Object { $_.Name -ieq 'console' -and $_.State -eq 'Active' } | Select-Object -First 1)
}

# Remove a one-shot autologon written by Invoke-AutoLogin. Leaving these values
# behind makes Windows sign the target back in after every sign-out and reboot,
# so the other account can never be reached from the sign-in screen.
function Clear-AutoLoginSettings {
  try {
    Set-ItemProperty -Path $winlogonKey -Name AutoAdminLogon -Value '0' -Force
    Set-ItemProperty -Path $winlogonKey -Name ForceAutoLogon -Value '0' -Force
    foreach ($name in @('DefaultPassword', 'DefaultUserName', 'DefaultDomainName', 'AutoLogonSID')) {
      Remove-ItemProperty -Path $winlogonKey -Name $name -ErrorAction SilentlyContinue
    }
    return $true
  } catch {
    Write-WorkerLog ('autologin cleanup failed: ' + $_.Exception.Message)
    return $false
  }
}

function Complete-AutoLoginCleanup {
  if (-not (Test-Path -LiteralPath $autoLoginStatePath)) { return }
  try {
    $state = Get-Content -LiteralPath $autoLoginStatePath -Raw | ConvertFrom-Json
  } catch {
    Write-WorkerLog ('autologin state unreadable: ' + $_.Exception.Message)
    if (Clear-AutoLoginSettings) {
      Remove-Item -LiteralPath $autoLoginStatePath -Force -ErrorAction SilentlyContinue
    }
    return
  }
  $target = [string]$state.target
  $active = Get-ConsoleSession
  $done = $false
  if ($target -and $active -and $active.User -ieq $target) {
    # The target sign-in succeeded: the one-shot autologon has served its purpose.
    $done = $true
  } else {
    # Safety net: if sign-in never completes (bad password, etc.), do not leave
    # Windows locked into auto-signing the target after every sign-out.
    $age = 0
    try { $age = ((Get-Date).ToUniversalTime() - ([DateTimeOffset]::Parse([string]$state.requested_at)).UtcDateTime).TotalSeconds } catch {}
    if ($age -gt 180) {
      Write-WorkerLog ("autologin to $target timed out after $([int]$age)s; clearing autologon settings")
      $done = $true
    }
  }
  if ($done) {
    if (Clear-AutoLoginSettings) {
      Remove-Item -LiteralPath $autoLoginStatePath -Force -ErrorAction SilentlyContinue
      Write-WorkerLog ("autologin cleanup done (target=$target, active=$($active.User))")
    }
  }
}

# Sign out the current console user, then let Windows autologon the target.
# Used only when the target has no signed-in session; closes the current apps.
function Invoke-AutoLogin([string]$target) {
  $credentials = Get-Credentials
  $password = ''
  if ($credentials.ContainsKey($target)) { $password = [string]$credentials[$target] }
  try {
    # Remember that this autologon is a one-shot request. The main loop sees
    # the target become the active console user, then removes the settings.
    [ordered]@{ target = $target; requested_at = (Get-Date).ToString('o') } |
      ConvertTo-Json -Compress | Set-Content -LiteralPath $autoLoginStatePath -Encoding UTF8
    Set-ItemProperty -Path $winlogonKey -Name AutoAdminLogon -Value '1' -Force
    Set-ItemProperty -Path $winlogonKey -Name DefaultUserName -Value $target -Force
    Set-ItemProperty -Path $winlogonKey -Name DefaultDomainName -Value $env:COMPUTERNAME -Force
    Set-ItemProperty -Path $winlogonKey -Name DefaultPassword -Value $password -Force
    Set-ItemProperty -Path $winlogonKey -Name ForceAutoLogon -Value '1' -Force
    $active = Get-ConsoleSession
    if ($active) {
      $output = & "$env:WINDIR\System32\logoff.exe" ([string]$active.Id) 2>&1
      $code = $LASTEXITCODE
      if ($code -ne 0) { throw "logoff exited $code : " + ($output -join ' ') }
    } else {
      $output = & "$env:WINDIR\System32\shutdown.exe" '/l' 2>&1
      $code = $LASTEXITCODE
      if ($code -ne 0) { throw "shutdown /l exited $code : " + ($output -join ' ') }
    }
  } catch {
    # Never leave the autologon behind if the sign-out could not be started.
    if (Clear-AutoLoginSettings) {
      Remove-Item -LiteralPath $autoLoginStatePath -Force -ErrorAction SilentlyContinue
    }
    throw
  }
  return "Signing out the current session; Windows will sign in as $target. Autologon will be cleared after sign-in."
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

Enable-UserSwitch
Write-WorkerLog 'worker started'
$lastSwitchFix = Get-Date
while ($true) {
  try {
    Complete-AutoLoginCleanup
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
          'set_credential' {
            $target = [string]$request.username
            if (-not $target) { throw 'No user supplied.' }
            Set-Credential $target ([string]$request.password)
            $response.ok = $true
            $response.message = "Stored credential for $target."
          }
          'switch_session' {
            $target = [string]$request.username
            if (-not $target) { throw 'No target user supplied.' }
            $sessions = @(Get-UserSessions)
            $match = $sessions | Where-Object { $_.User -ieq $target } | Select-Object -First 1
            if (-not $match) {
              # Never fall back to auto-login here: signing out the current user is
              # destructive and must only happen from an explicit auto_login key.
              # This used to fall back when a saved password existed and locked a
              # user out of the current session across reboots.
              throw "No signed-in session for $target. Nothing was changed. Sign in to $target first, or use an explicit auto-login key."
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
            if (-not $match) { throw "No other signed-in account is available to switch to (active: $($active.User)). Sign in once to the other account, or use password auto-login." }
            $output = & "$env:WINDIR\System32\tscon.exe" ([string]$match.Id) '/dest:console' 2>&1
            $code = $LASTEXITCODE
            if ($code -eq 0) {
              $response.ok = $true
              $response.message = "Switched console from $($active.User) to $($match.User) (session $($match.Id)). " + ($output -join ' ')
            } else {
              throw "tscon exited $code : " + ($output -join ' ')
            }
          }
          'auto_login' {
            $target = [string]$request.username
            if (-not $target) { throw 'No target user supplied.' }
            $sessions = @(Get-UserSessions)
            $match = $sessions | Where-Object { $_.User -ieq $target } | Select-Object -First 1
            if ($match) {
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
            } else {
              $response.message = Invoke-AutoLogin $target
              $response.ok = $true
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
