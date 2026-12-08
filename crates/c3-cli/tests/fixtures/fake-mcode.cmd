@echo off
set "FAKE_MCODE_ARGS=%*"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fake-mcode.ps1"
exit /b %ERRORLEVEL%
