@echo off
setlocal
cd /d "%~dp0" || exit /b 1
title SallosIME - System setup
set "action=Install"
if /i "%~1"=="uninstall" (set "action=Uninstall" & goto run)
if /i "%~1"=="rollback" (set "action=Rollback" & goto run)
if /i "%~1"=="status" (set "action=Status" & goto run)
if /i "%~1"=="update" set "action=Update"
if not "%~1"=="" if /i not "%~1"=="install" if /i not "%~1"=="update" exit /b 2
:run
rem Resolve an existing installation before any development build or UAC prompt.
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -File "%~dp0setup-ime.ps1" -Action %action% -Build
if errorlevel 1 goto failed
exit /b 0
:failed
echo SallosIME setup stopped. See the error above.
pause
exit /b 1
