# Install the StreamDeck Windows desktop UI for the current user and create
# Desktop / Start Menu shortcuts.
#
# The server installer (`streamdeck-server.exe --install`) only installs the PC
# server. This script installs the Tauri/Angular UI into
# %LOCALAPPDATA%\StreamDeck\Client and adds "StreamDeck" shortcuts, so the UI
# remains available after a reboot without the build directory.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\install-windows-client.ps1
#   powershell -ExecutionPolicy Bypass -File tools\install-windows-client.ps1 -Source path\to\streamdeck-client.exe
#   ... -NoStart   (install shortcuts without launching the UI)
param(
  [string]$Source,
  [switch]$NoStart
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
if (-not $Source) {
  # Release download: a streamDeckv2-client-windows-64-*.exe (or
  # streamdeck-client.exe) sitting next to this script.
  $Source = Get-ChildItem -LiteralPath $PSScriptRoot -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like 'streamDeckv2-client-windows-64-*.exe' -or $_.Name -ieq 'streamdeck-client.exe' } |
    Sort-Object Name -Descending |
    Select-Object -First 1 -ExpandProperty FullName
  if (-not $Source) {
    # Repository checkout: the configured release build output.
    $Source = Join-Path $repo 'target\release\streamdeck-client.exe'
  }
}
if (-not (Test-Path -LiteralPath $Source -PathType Leaf)) {
  throw "Client executable not found: $Source. Put streamDeckv2-client-windows-64-<version>.exe in this folder, or pass -Source <path>."
}

$clientDir = Join-Path $env:LOCALAPPDATA 'StreamDeck\Client'
$clientExe = Join-Path $clientDir 'streamdeck-client.exe'
New-Item -ItemType Directory -Path $clientDir -Force | Out-Null

# If an older installed client is running, stop it so the binary can be replaced.
$running = Get-CimInstance Win32_Process -Filter "Name='streamdeck-client.exe'" |
  Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $clientExe) }
foreach ($process in $running) {
  Stop-Process -Id $process.ProcessId -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 500
Copy-Item -LiteralPath $Source -Destination $clientExe -Force

$shell = New-Object -ComObject WScript.Shell
function New-StreamDeckShortcut([string]$Path) {
  $shortcut = $shell.CreateShortcut($Path)
  $shortcut.TargetPath = $clientExe
  $shortcut.WorkingDirectory = $clientDir
  $shortcut.IconLocation = "$clientExe,0"
  $shortcut.Description = 'StreamDeck deck UI'
  $shortcut.Save()
}

$desktop = [Environment]::GetFolderPath('Desktop')
$programs = [Environment]::GetFolderPath('Programs')
New-StreamDeckShortcut (Join-Path $desktop 'StreamDeck.lnk')
New-StreamDeckShortcut (Join-Path $programs 'StreamDeck.lnk')

Write-Output "Installed client: $clientExe"
Write-Output "Shortcuts: $desktop\StreamDeck.lnk and $programs\StreamDeck.lnk"
if (-not $NoStart) {
  Start-Process -FilePath $clientExe
  Write-Output 'Started StreamDeck UI.'
}
