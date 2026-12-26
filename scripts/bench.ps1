param(
    [string]$Filter = "",
    [ValidateSet("release-fast", "release", "dev")]
    [string]$Profile = "release-fast",
    [string]$RealDir = "",
    [string]$SaveBaseline = "",
    [string]$Compare = "",
    [double]$ThresholdPct = 3.0
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

function Parse-BenchLines {
    param([string[]]$Lines)

    $results = [ordered]@{}
    foreach ($line in $Lines) {
        if ($line -notmatch '(?:^|\s)BENCH\s+(\S+?):\s*(.+)$') {
            continue
        }
        $name = $Matches[1]
        $rest = $Matches[2].Trim()
        if ($rest -match '^skipped\b') {
            continue
        }
        $metrics = [ordered]@{}
        foreach ($token in ($rest -split '\s+')) {
            if ($token -match '^([a-zA-Z0-9_]+)=(.+)$') {
                $key = $Matches[1]
                $raw = $Matches[2]
                $numStr = $raw -replace '(ms|ns|s|%|KB|MB|MP/s|items/s)$', ''
                $parsed = 0.0
                if ([double]::TryParse(
                        $numStr,
                        [System.Globalization.NumberStyles]::Float,
                        [System.Globalization.CultureInfo]::InvariantCulture,
                        [ref]$parsed)) {
                    $metrics[$key] = $parsed
                } else {
                    $metrics[$key] = $raw
                }
            }
        }
        $results[$name] = $metrics
    }
    return $results
}

function Load-BenchResultMap {
    param(
        [string]$Spec,
        [string]$BaselinesDir
    )

    $candidate = $Spec
    if (-not (Test-Path -LiteralPath $candidate)) {
        $byName = Join-Path $BaselinesDir "$Spec.json"
        if (Test-Path -LiteralPath $byName) {
            $candidate = $byName
        } else {
            throw "Baseline or log file not found: $Spec (checked $byName)"
        }
    }

    if ($candidate.EndsWith(".json", [System.StringComparison]::OrdinalIgnoreCase)) {
        $doc = Get-Content -LiteralPath $candidate -Raw | ConvertFrom-Json
        $map = [ordered]@{}
        if ($null -ne $doc.benchmarks) {
            foreach ($prop in $doc.benchmarks.PSObject.Properties) {
                $m = [ordered]@{}
                foreach ($mp in $prop.Value.PSObject.Properties) {
                    $m[$mp.Name] = $mp.Value
                }
                $map[$prop.Name] = $m
            }
        }
        return [PSCustomObject]@{
            Source     = $candidate
            Profile    = $doc.profile
            GitCommit  = $doc.git_commit
            Timestamp  = $doc.timestamp
            Benchmarks = $map
        }
    }

    $lines = Get-Content -LiteralPath $candidate
    return [PSCustomObject]@{
        Source     = $candidate
        Profile    = ""
        GitCommit  = ""
        Timestamp  = ""
        Benchmarks = (Parse-BenchLines -Lines $lines)
    }
}

function Pick-PrimaryMetric {
    param($Metrics)

    foreach ($k in @("p50", "total", "ttff", "avg")) {
        if ($Metrics.Contains($k) -and ($Metrics[$k] -is [double] -or $Metrics[$k] -is [int] -or $Metrics[$k] -is [decimal])) {
            return $k
        }
    }
    return $null
}

function Format-MetricValue {
    param([double]$Value)
    if ($Value -gt 0.0 -and $Value -lt 0.1) {
        return ("{0:F4}" -f $Value)
    }
    return ("{0:F3}" -f $Value)
}

function Show-Comparison {
    param(
        $Base,
        $CurrentMap,
        [double]$ThresholdPct
    )

    Write-Host ""
    $meta = if ($Base.GitCommit) { " (commit=$($Base.GitCommit), profile=$($Base.Profile))" } else { "" }
    Write-Host "Comparison vs $($Base.Source)$meta [threshold=+/-$ThresholdPct%]:"
    Write-Host ("{0,-40} {1,-6} {2,10} {3,10} {4,9} {5,-7} {6}" -f "Benchmark", "Metric", "Base(ms)", "Curr(ms)", "Delta", "Status", "AllocDelta")
    Write-Host ("-" * 102)

    $improved = 0
    $regressed = 0
    $unchanged = 0
    $added = 0

    foreach ($name in $CurrentMap.Keys) {
        $curr = $CurrentMap[$name]
        $key = Pick-PrimaryMetric -Metrics $curr
        if ($null -eq $key) { continue }
        $currVal = [double]$curr[$key]
        $currStr = Format-MetricValue -Value $currVal

        $allocInfo = "-"
        if ($curr.Contains("allocs") -and $Base.Benchmarks.Contains($name) -and $Base.Benchmarks[$name].Contains("allocs")) {
            $bAlloc = [int][double]$Base.Benchmarks[$name]["allocs"]
            $cAlloc = [int][double]$curr["allocs"]
            $dAlloc = $cAlloc - $bAlloc
            if ($dAlloc -eq 0) {
                $allocInfo = "0 ($cAlloc)"
            } elseif ($dAlloc -gt 0) {
                $allocInfo = "+$dAlloc ($cAlloc)"
            } else {
                $allocInfo = "$dAlloc ($cAlloc)"
            }
        } elseif ($curr.Contains("allocs")) {
            $allocInfo = "$(([int][double]$curr['allocs']))"
        }

        if (-not $Base.Benchmarks.Contains($name) -or -not $Base.Benchmarks[$name].Contains($key)) {
            $added++
            Write-Host ("{0,-40} {1,-6} {2,10} {3,10} {4,9} {5,-7} {6}" -f $name, $key, "-", $currStr, "-", "NEW", $allocInfo)
            continue
        }

        $baseVal = [double]$Base.Benchmarks[$name][$key]
        $baseStr = Format-MetricValue -Value $baseVal
        if ($baseVal -le 0.0) {
            Write-Host ("{0,-40} {1,-6} {2,10} {3,10} {4,9} {5,-7} {6}" -f $name, $key, $baseStr, $currStr, "n/a", "SAME", $allocInfo)
            $unchanged++
            continue
        }
        $pct = (($currVal - $baseVal) / $baseVal) * 100.0
        $sign = if ($pct -ge 0) { "+" } else { "" }
        $deltaStr = "{0}{1:F1}%" -f $sign, $pct
        if ($pct -le -$ThresholdPct) {
            $status = "FASTER"
            $improved++
        } elseif ($pct -ge $ThresholdPct) {
            $status = "SLOWER"
            $regressed++
        } else {
            $status = "SAME"
            $unchanged++
        }
        Write-Host ("{0,-40} {1,-6} {2,10} {3,10} {4,9} {5,-7} {6}" -f $name, $key, $baseStr, $currStr, $deltaStr, $status, $allocInfo)
    }

    Write-Host ("-" * 102)
    Write-Host "Summary: faster=$improved slower=$regressed same=$unchanged new=$added"
}

try {
    . (Join-Path $PSScriptRoot "toolchain.ps1")
    if (-not (Use-FavumToolchain)) {
        & (Join-Path $PSScriptRoot "setup-toolchain.ps1")
        if (-not (Use-FavumToolchain)) {
            throw "Failed to initialize toolchain."
        }
    }
    $CargoExe = Join-Path $RepoRoot "toolchain\cargo\bin\cargo.exe"

    $Timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $BenchRoot = Join-Path $RepoRoot "target\verification\bench"
    $OutDir = Join-Path $BenchRoot $Timestamp
    $BaselinesDir = Join-Path $BenchRoot "baselines"
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $LogFile = Join-Path $OutDir "bench.log"
    $JsonFile = Join-Path $OutDir "results.json"

    $ArgsList = @("test", "--workspace", "--lib", "--profile", $Profile)
    $ArgsList += "--"
    $ArgsList += "--ignored"
    $ArgsList += "--nocapture"
    $ArgsList += "--test-threads=1"
    if ($Filter -ne "") {
        $ArgsList += $Filter
    }

    $PrevBenchDir = $env:FAVUM_BENCH_DIR
    if ($RealDir -ne "") {
        $env:FAVUM_BENCH_DIR = $RealDir
    }
    try {
        Write-Host "[1/1] bench (profile=$Profile, filter='$Filter', threads=1) ..."
        $Stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
        $PrevEAP = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        & $CargoExe @ArgsList 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $LogFile | ForEach-Object {
            if ($_ -match '(BENCH\s+\S+?:.+)$') {
                $Matches[1]
            } elseif ($_ -match '^test result:') {
                $_
            }
        }
        $ExitCode = $LASTEXITCODE
        $ErrorActionPreference = $PrevEAP
        $Stopwatch.Stop()
        $elapsed = [math]::Round($Stopwatch.Elapsed.TotalSeconds, 2)
    }
    finally {
        if ($null -eq $PrevBenchDir) {
            Remove-Item Env:FAVUM_BENCH_DIR -ErrorAction SilentlyContinue
        } else {
            $env:FAVUM_BENCH_DIR = $PrevBenchDir
        }
    }

    if ($ExitCode -ne 0) {
        Write-Host "[1/1] bench failed (${elapsed}s)"
        Get-Content $LogFile -Tail 25
        Write-Host "Logs: $LogFile"
        exit 1
    }

    $gitExe = "C:\Program Files\Git\cmd\git.exe"
    $gitCommit = ""
    $gitBranch = ""
    if (Test-Path -LiteralPath $gitExe) {
        $PrevEAP = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        $gitCommit = (& $gitExe rev-parse --short HEAD 2>$null | Out-String).Trim()
        $gitBranch = (& $gitExe rev-parse --abbrev-ref HEAD 2>$null | Out-String).Trim()
        $ErrorActionPreference = $PrevEAP
    }

    $logLines = Get-Content -LiteralPath $LogFile
    $benchMap = Parse-BenchLines -Lines $logLines

    $payload = [ordered]@{
        timestamp  = $Timestamp
        profile    = $Profile
        filter     = $Filter
        git_commit = $gitCommit
        git_branch = $gitBranch
        elapsed_s  = $elapsed
        benchmarks = $benchMap
    }
    $payload | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $JsonFile -Encoding UTF8

    if ($SaveBaseline -ne "") {
        New-Item -ItemType Directory -Force -Path $BaselinesDir | Out-Null
        $baselineFile = Join-Path $BaselinesDir "$SaveBaseline.json"
        Copy-Item -LiteralPath $JsonFile -Destination $baselineFile -Force
        Write-Host "Saved baseline: $baselineFile"
    }

    if ($Compare -ne "") {
        $base = Load-BenchResultMap -Spec $Compare -BaselinesDir $BaselinesDir
        Show-Comparison -Base $base -CurrentMap $benchMap -ThresholdPct $ThresholdPct
    }

    Write-Host "[1/1] bench ok (${elapsed}s)"
    Write-Host "Logs: $LogFile"
    Write-Host "JSON: $JsonFile"
}
finally {
    Pop-Location
}
