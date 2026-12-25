param(
    [Parameter(Mandatory = $true)][string]$FilePath,
    [string]$CertThumbprint = $env:FLICK_CERT_THUMBPRINT,
    [string]$PfxPath = $env:FLICK_PFX_PATH,
    [string]$PfxPassword = $env:FLICK_PFX_PASSWORD,
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)
$ErrorActionPreference = "Stop"

$signtool = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\signtool.exe"
if (-not (Test-Path $signtool)) {
    throw "signtool.exe not found at $signtool"
}
if (-not (Test-Path $FilePath)) {
    throw "Target binary not found: $FilePath"
}

if ($CertThumbprint) {
    & $signtool sign /sha1 $CertThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $FilePath
} elseif ($PfxPath) {
    if (-not $PfxPassword) {
        throw "Set FLICK_PFX_PASSWORD environment variable (never hardcode passwords)."
    }
    & $signtool sign /f $PfxPath /p $PfxPassword /fd SHA256 /tr $TimestampUrl /td SHA256 $FilePath
} else {
    Write-Warning "No signing credentials provided (FLICK_CERT_THUMBPRINT or FLICK_PFX_PATH). Public signing is BLOCKED."
    exit 2
}

& $signtool verify /pa /v $FilePath
