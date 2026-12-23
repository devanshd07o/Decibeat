@echo off
setlocal
title Decibeat - Local Google sign-in setup
set "REPAIR=%~dp0out\Google-Repair\Repair-Decibeat.exe"
if /i "%~1"=="check" goto check
if not exist "%REPAIR%" goto missing
"%REPAIR%" --setup-google
exit /b %errorlevel%
:check
cd /d "%~dp0..\src-tauri" || exit /b 1
set "DECIBEAT_DESKTOP_JSON=@downloads"
cargo test --offline --locked --lib auth::tests::validate_decibeat_download -- --ignored --exact
exit /b %errorlevel%
:missing
echo Local repair tool missing. Build it before updating the Desktop copy.
pause
exit /b 1
