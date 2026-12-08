@echo off
set "FAKE_VIBE_ARGS=%*"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fake-vibe.ps1"
exit /b %ERRORLEVEL%
