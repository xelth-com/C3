@echo off
set "FAKE_QWEN_ARGS=%*"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fake-qwen.ps1"
exit /b %ERRORLEVEL%
