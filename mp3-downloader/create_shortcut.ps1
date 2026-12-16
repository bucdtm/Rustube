$scriptDir = $PSScriptRoot
if (-not $scriptDir) {
    $scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
}
if (-not $scriptDir) {
    $scriptDir = (Get-Location).Path
}

$guiExe = Join-Path $scriptDir "mp3-downloader.exe"
if (-not (Test-Path $guiExe)) {
    $guiExe = Join-Path $scriptDir "target\release\mp3-downloader.exe"
}

$wsh = New-Object -ComObject WScript.Shell
$desktop = [System.Environment]::GetFolderPath('Desktop')
$shortcut = $wsh.CreateShortcut("$desktop\MP3 Downloader.lnk")
$shortcut.TargetPath = "$guiExe"
$shortcut.WorkingDirectory = "$scriptDir"
$shortcut.Description = "Instant MP3 & Media Downloader"
$shortcut.IconLocation = "$guiExe,0"
$shortcut.Save()

Write-Output "Shortcut created successfully on Desktop!"
