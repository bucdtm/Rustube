# Setup script for MP3 & Media Downloader (Rust)
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $scriptDir) { $scriptDir = (Get-Location).Path }
Set-Location -Path $scriptDir

$cliExe = Join-Path $scriptDir "mp3-cli.exe"
if (-not (Test-Path $cliExe)) {
    $cliExe = Join-Path $scriptDir "target\release\mp3-cli.exe"
}

if (-not (Test-Path $cliExe)) {
    $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargoCmd) {
        Write-Host "[ERROR] mp3-cli.exe not found and Cargo is not in PATH." -ForegroundColor Red
        pause
        exit 1
    }
    Write-Host "[INFO] Building Rust binaries..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Copy-Item (Join-Path $scriptDir "target\release\mp3-downloader.exe") (Join-Path $scriptDir "mp3-downloader.exe") -Force
    Copy-Item (Join-Path $scriptDir "target\release\mp3-cli.exe") (Join-Path $scriptDir "mp3-cli.exe") -Force
    $cliExe = Join-Path $scriptDir "mp3-cli.exe"
}

& $cliExe --setup
