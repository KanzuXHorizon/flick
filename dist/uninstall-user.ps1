param(
    [switch]$RemoveSettings
)
$ErrorActionPreference = "Stop"
$destDir = Join-Path $env:LOCALAPPDATA "FLICK"
$cfgDir = Join-Path $env:APPDATA "flick"
$lnkPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\FLICK.lnk"

Stop-Process -Name "flick","PresentMon-2.6.1-x64" -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "FLICK" -ErrorAction SilentlyContinue
if (Test-Path $lnkPath) { Remove-Item $lnkPath -Force }
if (Test-Path $destDir) { Remove-Item $destDir -Recurse -Force }

if ($RemoveSettings -and (Test-Path $cfgDir)) {
    Remove-Item $cfgDir -Recurse -Force
    Write-Host "Removed user settings at $cfgDir."
} else {
    Write-Host "Preserved user settings at $cfgDir. Pass -RemoveSettings to delete."
}
Write-Host "FLICK uninstalled cleanly."
