@echo off
setlocal enabledelayedexpansion
set "SCRIPT_DIR=%~dp0"

set "GUI_EXE=%SCRIPT_DIR%mp3-downloader.exe"
if not exist "%GUI_EXE%" set "GUI_EXE=%SCRIPT_DIR%target\release\mp3-downloader.exe"

set "CLI_EXE=%SCRIPT_DIR%mp3-cli.exe"
if not exist "%CLI_EXE%" set "CLI_EXE=%SCRIPT_DIR%target\release\mp3-cli.exe"

if "%~1"=="" (
    start "" "%GUI_EXE%"
    exit /b 0
)

"%CLI_EXE%" %*
exit /b %ERRORLEVEL%
