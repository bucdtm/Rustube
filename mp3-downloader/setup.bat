@echo off
setlocal enabledelayedexpansion
title MP3/Media Downloader Setup
cd /d "%~dp0"

echo =================================================================
echo             MP3 ^& Media Downloader - Setup Launcher
echo =================================================================
echo.

set "CLI_EXE=%~dp0mp3-cli.exe"
if not exist "%CLI_EXE%" set "CLI_EXE=%~dp0target\release\mp3-cli.exe"

if exist "%CLI_EXE%" (
    "%CLI_EXE%" --setup
    exit /b %ERRORLEVEL%
)

where cargo >nul 2>nul
if %ERRORLEVEL% EQU 0 (
    echo [INFO] Building Rust binaries...
    cargo build --release
    if %ERRORLEVEL% NEQ 0 (
        echo [ERROR] Build failed!
        pause
        exit /b 1
    )
    copy /Y "%~dp0target\release\mp3-downloader.exe" "%~dp0mp3-downloader.exe" >nul
    copy /Y "%~dp0target\release\mp3-cli.exe" "%~dp0mp3-cli.exe" >nul
    "%~dp0mp3-cli.exe" --setup
    exit /b %ERRORLEVEL%
)

echo [ERROR] mp3-cli.exe was not found and Cargo is not installed!
pause
exit /b 1
