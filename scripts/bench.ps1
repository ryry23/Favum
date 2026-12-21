param(
    [string]$Filter = "",
    [ValidateSet("release-fast", "release", "dev")]
    [string]$Profile = "release-fast",
    [string]$RealDir = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    . (Join-Path $PSScriptRoot "toolchain.ps1")
    if (-not (Use-PixHiveToolchain)) {
        & (Join-Path $PSScriptRoot "setup-toolchain.ps1")
        if (-not (Use-PixHiveToolchain)) {
            throw "Failed to initialize toolchain."
        }
    }
    $CargoExe = Join-Path $RepoRoot "toolchain\cargo\bin\cargo.exe"

    $Timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $OutDir = Join-Path $RepoRoot "target\verification\bench\$Timestamp"
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $LogFile = Join-Path $OutDir "bench.log"

    $ArgsList = @("test", "--workspace", "--lib", "--profile", $Profile)
    $ArgsList += "--"
    $ArgsList += "--ignored"
    $ArgsList += "--nocapture"
    if ($Filter -ne "") {
        $ArgsList += $Filter
    }

    $PrevBenchDir = $env:PIXHIVE_BENCH_DIR
    if ($RealDir -ne "") {
        $env:PIXHIVE_BENCH_DIR = $RealDir
    }
    try {
        Write-Host "[1/1] bench (profile=$Profile, filter='$Filter') ..."
        $Stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
        $PrevEAP = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        & $CargoExe @ArgsList 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $LogFile | Where-Object { $_ -match "^BENCH " -or $_ -match "^test result:" }
        $ExitCode = $LASTEXITCODE
        $ErrorActionPreference = $PrevEAP
        $Stopwatch.Stop()
        $elapsed = [math]::Round($Stopwatch.Elapsed.TotalSeconds, 2)
    }
    finally {
        if ($null -eq $PrevBenchDir) {
            Remove-Item Env:PIXHIVE_BENCH_DIR -ErrorAction SilentlyContinue
        } else {
            $env:PIXHIVE_BENCH_DIR = $PrevBenchDir
        }
    }

    if ($ExitCode -ne 0) {
        Write-Host "[1/1] bench failed (${elapsed}s)"
        Get-Content $LogFile -Tail 25
        Write-Host "Logs: $LogFile"
        exit 1
    }
    Write-Host "[1/1] bench ok (${elapsed}s)"
    Write-Host "Logs: $LogFile"
}
finally {
    Pop-Location
}
