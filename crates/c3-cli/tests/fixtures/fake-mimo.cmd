@echo off
set "FAKE_MIMO_ARGS=%*"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fake-mimo.ps1"
exit /b %ERRORLEVEL%
