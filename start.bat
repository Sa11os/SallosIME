@echo off
setlocal
cd /d "%~dp0" || exit /b 1
title SallosIME - Development
where cargo.exe >nul 2>&1
if errorlevel 1 (
    echo Rust and Cargo are required. See README.md.
    pause
    exit /b 1
)
cargo run --locked -- %*
exit /b %errorlevel%
