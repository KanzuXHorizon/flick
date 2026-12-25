$ErrorActionPreference = "Continue"
$binDir = "C:\Users\KanzuWakazaki\.gemini\antigravity\scratch\flick\p0-bench\target\release"
$results = @()

function Measure-Renderer {
    param(
        [string]$ExeName,
        [int]$Hz,
        [int]$Duration = 8
    )
    $exePath = Join-Path $binDir $ExeName
    $sizeMiB = [math]::Round((Get-Item $exePath).Length / 1MB, 3)
    $outFile = [System.IO.Path]::GetTempFileName()
    $errFile = [System.IO.Path]::GetTempFileName()

    $p = Start-Process -FilePath $exePath -ArgumentList "--hz $Hz --duration $Duration" -PassThru -NoNewWindow -RedirectStandardOutput $outFile -RedirectStandardError $errFile
    Start-Sleep -Seconds 3

    $ws = 0; $priv = 0; $cpuStart = 0; $gfxDlls = ""
    if (-not $p.HasExited) {
        $p.Refresh()
        $ws = [math]::Round($p.WorkingSet64 / 1MB, 2)
        $priv = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        $cpuStart = $p.TotalProcessorTime.TotalMilliseconds
        try {
            $mods = $p.Modules | Where-Object { $_.ModuleName -match "^(d3d|dxgi|d2d|dwrite|nvapi|nvwgf|nvml|igdgmm|gdi32)" } | Select-Object -ExpandProperty ModuleName
            $gfxDlls = ($mods | Sort-Object -Unique) -join ", "
        } catch { $gfxDlls = "n/a" }
    }

    Start-Sleep -Seconds 4
    $ws2 = $ws; $priv2 = $priv; $cpuEnd = $cpuStart
    if (-not $p.HasExited) {
        $p.Refresh()
        $ws2 = [math]::Round($p.WorkingSet64 / 1MB, 2)
        $priv2 = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        $cpuEnd = $p.TotalProcessorTime.TotalMilliseconds
    }

    $p.WaitForExit(10000) | Out-Null
    $stdout = (Get-Content $outFile -Raw -ErrorAction SilentlyContinue).Trim()
    $stderr = (Get-Content $errFile -Raw -ErrorAction SilentlyContinue).Trim()
    Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue

    $cpuMs4s = [math]::Round($cpuEnd - $cpuStart, 1)
    $cpuPctTotal = [math]::Round(($cpuMs4s / (4000.0 * [Environment]::ProcessorCount)) * 100.0, 4)

    [PSCustomObject]@{
        Binary      = $ExeName
        Hz          = $Hz
        Size_MiB    = $sizeMiB
        WS_MiB      = $ws2
        Private_MiB = $priv2
        CPU_ms_4s   = $cpuMs4s
        CPU_pct_all = $cpuPctTotal
        Output      = $stdout
        Error       = $stderr
        GfxDLLs     = $gfxDlls
    }
}

foreach ($exe in @("bench-gdi.exe", "bench-tiny-skia.exe", "bench-d2d.exe")) {
    foreach ($hz in @(4, 10)) {
        Write-Host "Running $exe @ ${hz}Hz..."
        $results += Measure-Renderer -ExeName $exe -Hz $hz -Duration 8
    }
}

Write-Host "`n=== RENDERER BAKE-OFF RESULTS ==="
$results | Format-Table Binary, Hz, Size_MiB, WS_MiB, Private_MiB, CPU_ms_4s, CPU_pct_all, Output -AutoSize
Write-Host "`n=== LOADED GRAPHICS DLLS (10Hz run) ==="
$results | Where-Object { $_.Hz -eq 10 } | Select-Object Binary, GfxDLLs, Error | Format-List

Write-Host "`n=== NVML + WIN32 CPU/RAM BENCHMARK ==="
$nvmlPath = Join-Path $binDir "bench-nvml.exe"
$nvmlSize = [math]::Round((Get-Item $nvmlPath).Length / 1MB, 3)
$outFile = [System.IO.Path]::GetTempFileName()
$p = Start-Process -FilePath $nvmlPath -ArgumentList "--duration 8" -PassThru -NoNewWindow -RedirectStandardOutput $outFile
Start-Sleep -Seconds 3
$p.Refresh()
$nvmlWs = [math]::Round($p.WorkingSet64 / 1MB, 2)
$nvmlPriv = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
$p.WaitForExit(15000) | Out-Null
$nvmlOut = Get-Content $outFile -Raw
Remove-Item $outFile -ErrorAction SilentlyContinue
Write-Host "bench-nvml.exe size=${nvmlSize}MiB WS=${nvmlWs}MiB Private=${nvmlPriv}MiB"
Write-Host $nvmlOut
