@echo off
setlocal
echo Installing the StreamDeck Windows UI and shortcuts for this user...
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-windows-client.ps1" %*
if errorlevel 1 (
  echo.
  echo Installation failed. See the message above.
)
echo.
pause
