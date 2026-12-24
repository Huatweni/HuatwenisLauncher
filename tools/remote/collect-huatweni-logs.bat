@echo off
setlocal
powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File "%~dp0collect-huatweni-logs.ps1"
if errorlevel 1 (
  echo Collection failed. Read the message above.
  pause
  exit /b 1
)
