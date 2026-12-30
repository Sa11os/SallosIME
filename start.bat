@echo off
setlocal
cd /d "%~dp0" || exit /b 1
title SallosIME - Development
where cargo.exe >nul 2>&1
if errorlevel 1 (
    if exist "target\debug\sallos-ime.exe" if exist "target\debug\sallos-ime-server.exe" (
        start "" "target\debug\sallos-ime.exe" %*
        exit /b 0
    )
    echo Rust and Cargo are required. See README.md.
    pause
    exit /b 1
)
cargo build --locked -p sallos-ime-server || exit /b 1
cargo run --locked -- %*
exit /b %errorlevel%
