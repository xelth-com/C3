@echo off
set "FAKE_ZCODE_ARGS=%*"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fake-zcode.ps1"
exit /b %ERRORLEVEL%
