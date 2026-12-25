$ErrorActionPreference = "Continue"
$exe = "C:\Users\KanzuWakazaki\.gemini\antigravity\scratch\flick\flick\target\release\flick.exe"
$sizeMiB = [math]::Round((Get-Item $exe).Length / 1MB, 3)
Write-Host "flick.exe binary size: $sizeMiB MiB"

$modes = @(
    @{ Name = "Hidden";              Args = "--hidden --duration 12" },
    @{ Name = "Lite (Win32)";        Args = "--profile lite --layout minimal --duration 14" },
    @{ Name = "Balanced (PDH)";      Args = "--profile balanced --layout compact --duration 14" },
    @{ Name = "Advanced (NVML)";     Args = "--profile advanced --layout compact --duration 14" },
    @{ Name = "Balanced + Panel";    Args = "--profile balanced --layout compact --open-panel --duration 10" }
)

$rows = @()
foreach ($m in $modes) {
    Write-Host "Measuring $($m.Name)..."
    $p = Start-Process -FilePath $exe -ArgumentList $m.Args -PassThru
    Start-Sleep -Seconds 3
    $p.Refresh()
    $ws1 = [math]::Round($p.WorkingSet64 / 1MB, 2)
    $priv1 = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
    $cpu1 = $p.TotalProcessorTime.TotalMilliseconds

    Start-Sleep -Seconds 6
    $ws2 = $ws1; $priv2 = $priv1; $cpu2 = $cpu1; $dlls = ""
    if (-not $p.HasExited) {
        $p.Refresh()
        $ws2 = [math]::Round($p.WorkingSet64 / 1MB, 2)
        $priv2 = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        $cpu2 = $p.TotalProcessorTime.TotalMilliseconds
        try {
            $mods = $p.Modules | Where-Object { $_.ModuleName -match "^(pdh|nvml|d3d|dxgi|d2d|dwrite|nvapi|nvwgf|gdi32)" } | Select-Object -ExpandProperty ModuleName
            $dlls = ($mods | Sort-Object -Unique) -join ", "
        } catch { $dlls = "n/a" }
    }
    $p.WaitForExit(10000) | Out-Null

    $cpuMs6s = [math]::Round($cpu2 - $cpu1, 1)
    $cpuPct16 = [math]::Round(($cpuMs6s / (6000.0 * [Environment]::ProcessorCount)) * 100.0, 4)

    $rows += [PSCustomObject]@{
        Mode        = $m.Name
        WS_MiB      = $ws2
        Private_MiB = $priv2
        CPU_ms_6s   = $cpuMs6s
        CPU_pct_16T = $cpuPct16
        DLLs        = $dlls
    }
}

Write-Host "`n=== FLICK P1 QUALIFICATION RESULTS (binary=${sizeMiB} MiB) ==="
$rows | Format-Table Mode, WS_MiB, Private_MiB, CPU_ms_6s, CPU_pct_16T, DLLs -AutoSize
