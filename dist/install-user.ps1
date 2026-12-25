param(
    [switch]$EnableAutoStart,
    [switch]$NoShortcut
)
$ErrorActionPreference = "Stop"
$srcDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$destDir = Join-Path $env:LOCALAPPDATA "FLICK"

# Stop running instance safely before upgrade/replace
Stop-Process -Name "flick","PresentMon-2.6.1-x64" -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $destDir | Out-Null
foreach ($file in @("flick.exe", "PresentMon-2.6.1-x64.exe", "README.md", "SECURITY.md", "THIRD_PARTY_NOTICES.md", "CHANGELOG.md")) {
    $src = Join-Path $srcDir $file
    if (Test-Path $src) {
        Copy-Item $src (Join-Path $destDir $file) -Force
    }
}

$exePath = Join-Path $destDir "flick.exe"

if (-not $NoShortcut) {
    $menuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
    $lnkPath = Join-Path $menuDir "FLICK.lnk"
    $ws = New-Object -ComObject WScript.Shell
    $sc = $ws.CreateShortcut($lnkPath)
    $sc.TargetPath = $exePath
    $sc.WorkingDirectory = $destDir
    $sc.IconLocation = "$exePath,0"
    $sc.Description = "FLICK — Lightweight Performance Overlay"
    $sc.Save()
    Write-Host "Created Start Menu shortcut: $lnkPath"
}

if ($EnableAutoStart) {
    Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "FLICK" -Value "`"$exePath`" --silent"
    Write-Host "Enabled per-user Auto Start."
}

Write-Host "Installed FLICK to $destDir (settings preserved in %APPDATA%\flick)."
