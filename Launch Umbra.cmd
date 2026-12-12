@echo off
setlocal
set "UMBRA_ELECTRON=%~dp0node_modules\electron\dist\electron.exe"
if not exist "%UMBRA_ELECTRON%" (
  echo Run npm ci and npm start in the Umbra project folder before using this shortcut.
  pause
  exit /b 1
)
start "" "%UMBRA_ELECTRON%" "%~dp0."
