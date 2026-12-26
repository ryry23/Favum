param(
    [string]$Path = "",
    [string]$Compare = "",
    [int]$Top = 5,
    [double]$ThresholdPct = 5.0,
    [switch]$Json
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

function Resolve-PerfLog {
    param([string]$InputPath)

    if ($InputPath -ne "") {
        if (-not (Test-Path -LiteralPath $InputPath)) {
            throw "Perf log not found: $InputPath"
        }
        return (Resolve-Path -LiteralPath $InputPath).Path
    }

    $perfDir = Join-Path $RepoRoot "target\perf"
    if (-not (Test-Path -LiteralPath $perfDir)) {
        throw "No perf directory found at $perfDir (run Favum with FAVUM_PERF=1 first)."
    }
    $latest = Get-ChildItem -LiteralPath $perfDir -Filter "perf-*.jsonl" -File |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1
    if ($null -eq $latest) {
        throw "No perf-*.jsonl files found in $perfDir"
    }
    return $latest.FullName
}

function Get-Stats {
    param([double[]]$Values)

    if ($null -eq $Values -or $Values.Count -eq 0) {
        return $null
    }
    $sorted = $Values | Sort-Object
    $n = $sorted.Count
    $sum = 0.0
    foreach ($v in $sorted) { $sum += $v }
    $avg = $sum / $n
    $p50 = $sorted[[int][math]::Floor($n / 2)]
    $p95Idx = [int][math]::Ceiling($n * 0.95) - 1
    if ($p95Idx -lt 0) { $p95Idx = 0 }
    if ($p95Idx -ge $n) { $p95Idx = $n - 1 }
    $p95 = $sorted[$p95Idx]
    $max = $sorted[$n - 1]
    return [ordered]@{
        n   = $n
        avg = [math]::Round($avg, 3)
        p50 = [math]::Round($p50, 3)
        p95 = [math]::Round($p95, 3)
        max = [math]::Round($max, 3)
    }
}

function Analyze-PerfLog {
    param(
        [string]$LogPath,
        [int]$TopCount
    )

    $events = New-Object System.Collections.Generic.List[object]
    $parseErrors = 0

    foreach ($line in Get-Content -LiteralPath $LogPath) {
        $trimmed = $line.Trim()
        if ($trimmed -eq "") { continue }
        try {
            $obj = $trimmed | ConvertFrom-Json
            $events.Add($obj)
        } catch {
            $parseErrors++
        }
    }

    $metricSpecs = @(
        @{ Label = "ui_frame.render_ms";          Kind = "ui_frame";        Field = "render_ms";          Filter = $null }
        @{ Label = "ui_frame.frame_gap_ms";       Kind = "ui_frame";        Field = "frame_gap_ms";       Filter = $null }
        @{ Label = "ui_poll_sync.total_ms";       Kind = "ui_poll_sync";    Field = "total_ms";           Filter = $null }
        @{ Label = "ui_poll_sync.accept_ms";      Kind = "ui_poll_sync";    Field = "accept_ms";          Filter = $null }
        @{ Label = "image_presented.open_to_ms";  Kind = "image_presented"; Field = "open_to_present_ms"; Filter = $null }
        @{ Label = "image_accept.build_ms";       Kind = "image_accept";    Field = "build_ms";           Filter = $null }
        @{ Label = "image_drop.drop_ms";          Kind = "image_drop";      Field = "drop_ms";            Filter = $null }
        @{ Label = "image_job(disp).queue_ms";    Kind = "image_job";       Field = "queue_ms";           Filter = { param($e) (-not $e.skipped) -and (-not $e.ahead) } }
        @{ Label = "image_job(disp).decode_ms";   Kind = "image_job";       Field = "decode_ms";          Filter = { param($e) (-not $e.skipped) -and (-not $e.ahead) } }
        @{ Label = "image_job(disp).deliver_ms";  Kind = "image_job";       Field = "deliver_ms";         Filter = { param($e) (-not $e.skipped) -and (-not $e.ahead) } }
        @{ Label = "image_job(pref).decode_ms";   Kind = "image_job";       Field = "decode_ms";          Filter = { param($e) (-not $e.skipped) -and ($e.ahead) } }
        @{ Label = "cover_job.scan_ms";           Kind = "cover_job";       Field = "scan_ms";            Filter = $null }
        @{ Label = "folder_scan.scan_ms";         Kind = "folder_scan";     Field = "scan_ms";            Filter = $null }
        @{ Label = "tree_scan.scan_ms";           Kind = "tree_scan";       Field = "scan_ms";            Filter = $null }
        @{ Label = "metadata_batch.ms";           Kind = "metadata_batch";  Field = "ms";                 Filter = $null }
        @{ Label = "poll_batch.ms";               Kind = "poll_batch";      Field = "ms";                 Filter = $null }
    )

    $summary = [ordered]@{}
    foreach ($spec in $metricSpecs) {
        $vals = New-Object System.Collections.Generic.List[double]
        foreach ($ev in $events) {
            if ($ev.kind -ne $spec.Kind) { continue }
            if ($null -ne $spec.Filter -and -not (& $spec.Filter $ev)) { continue }
            $prop = $ev.PSObject.Properties[$spec.Field]
            if ($null -ne $prop -and $null -ne $prop.Value) {
                $vals.Add([double]$prop.Value)
            }
        }
        if ($vals.Count -gt 0) {
            $summary[$spec.Label] = Get-Stats -Values ($vals.ToArray())
        }
    }

    $imageJobs = @($events | Where-Object { $_.kind -eq "image_job" })
    $skippedJobs = @($imageJobs | Where-Object { $_.skipped -eq $true }).Count
    $frameSpikes = @($events | Where-Object { $_.kind -eq "ui_frame" -and $_.spike -eq $true }).Count
    $pollSpikes = @($events | Where-Object { $_.kind -eq "ui_poll_sync" -and $_.spike -eq $true }).Count

    $slowDecodes = @($imageJobs |
        Where-Object { $_.skipped -ne $true } |
        Sort-Object { [double]$_.decode_ms } -Descending |
        Select-Object -First $TopCount |
        ForEach-Object {
            [ordered]@{
                decode_ms = [math]::Round([double]$_.decode_ms, 3)
                queue_ms  = [math]::Round([double]$_.queue_ms, 3)
                size      = "$($_.w)x$($_.h)"
                ahead     = [bool]$_.ahead
                path      = "$($_.path)"
            }
        })

    $slowPresented = @($events |
        Where-Object { $_.kind -eq "image_presented" } |
        Sort-Object { [double]$_.open_to_present_ms } -Descending |
        Select-Object -First $TopCount |
        ForEach-Object {
            [ordered]@{
                open_to_present_ms = [math]::Round([double]$_.open_to_present_ms, 3)
                size               = "$($_.w)x$($_.h)"
                path               = "$($_.path)"
            }
        })

    return [ordered]@{
        file            = $LogPath
        total_events    = $events.Count
        parse_errors    = $parseErrors
        image_jobs      = $imageJobs.Count
        image_skipped   = $skippedJobs
        ui_frame_spikes = $frameSpikes
        ui_poll_spikes  = $pollSpikes
        metrics         = $summary
        slowest_decodes = $slowDecodes
        slowest_opens   = $slowPresented
    }
}

function Format-Delta {
    param(
        [double]$BaseVal,
        [double]$CurrVal,
        [double]$Threshold
    )
    if ($BaseVal -le 0.0) {
        return @{ Delta = "n/a"; Status = "SAME" }
    }
    $pct = (($CurrVal - $BaseVal) / $BaseVal) * 100.0
    $sign = if ($pct -ge 0) { "+" } else { "" }
    $delta = "{0}{1:F1}%" -f $sign, $pct
    $status = if ($pct -le -$Threshold) { "FASTER" } elseif ($pct -ge $Threshold) { "SLOWER" } else { "SAME" }
    return @{ Delta = $delta; Status = $status }
}

$logPath = Resolve-PerfLog -InputPath $Path
$current = Analyze-PerfLog -LogPath $logPath -TopCount $Top

if ($Compare -ne "") {
    $basePath = Resolve-PerfLog -InputPath $Compare
    $base = Analyze-PerfLog -LogPath $basePath -TopCount $Top

    if ($Json) {
        [ordered]@{ before = $base; current = $current } | ConvertTo-Json -Depth 6
        exit 0
    }

    Write-Host "Perf Comparison [threshold=+/-$ThresholdPct%]:"
    Write-Host "  Before : $($base.file)"
    Write-Host "  Current: $($current.file)"
    Write-Host ("  Spikes : frame $($base.ui_frame_spikes) -> $($current.ui_frame_spikes), poll $($base.ui_poll_spikes) -> $($current.ui_poll_spikes), skipped $($base.image_skipped) -> $($current.image_skipped)")
    Write-Host ""
    Write-Host ("{0,-28} {1,9} {2,9} {3,8} {4,9} {5,9} {6,8} {7}" -f "Metric", "B.P50", "C.P50", "dP50", "B.P95", "C.P95", "dP95", "Status")
    Write-Host ("-" * 96)

    foreach ($k in $current.metrics.Keys) {
        $c = $current.metrics[$k]
        if (-not $base.metrics.Contains($k)) {
            Write-Host ("{0,-28} {1,9} {2,9:F3} {3,8} {4,9} {5,9:F3} {6,8} {7}" -f $k, "-", $c.p50, "-", "-", $c.p95, "-", "NEW")
            continue
        }
        $b = $base.metrics[$k]
        $d50 = Format-Delta -BaseVal $b.p50 -CurrVal $c.p50 -Threshold $ThresholdPct
        $d95 = Format-Delta -BaseVal $b.p95 -CurrVal $c.p95 -Threshold $ThresholdPct
        Write-Host ("{0,-28} {1,9:F3} {2,9:F3} {3,8} {4,9:F3} {5,9:F3} {6,8} {7}" -f $k, $b.p50, $c.p50, $d50.Delta, $b.p95, $c.p95, $d95.Delta, $d50.Status)
    }
    exit 0
}

if ($Json) {
    $current | ConvertTo-Json -Depth 6
    exit 0
}

Write-Host "Perf Log: $($current.file)"
Write-Host ("Events: total={0}, parse_errors={1}, image_jobs={2} (skipped={3}), spikes(frame={4}, poll={5})" -f `
    $current.total_events, $current.parse_errors, $current.image_jobs, $current.image_skipped, $current.ui_frame_spikes, $current.ui_poll_spikes)
Write-Host ""
Write-Host ("{0,-30} {1,6} {2,10} {3,10} {4,10} {5,10}" -f "Metric", "Count", "Avg(ms)", "P50(ms)", "P95(ms)", "Max(ms)")
Write-Host ("-" * 82)
foreach ($k in $current.metrics.Keys) {
    $s = $current.metrics[$k]
    Write-Host ("{0,-30} {1,6} {2,10:F3} {3,10:F3} {4,10:F3} {5,10:F3}" -f $k, $s.n, $s.avg, $s.p50, $s.p95, $s.max)
}

if ($current.slowest_decodes.Count -gt 0) {
    Write-Host ""
    Write-Host "Top $($current.slowest_decodes.Count) slowest image decodes:"
    foreach ($d in $current.slowest_decodes) {
        Write-Host ("  decode={0,8:F3}ms queue={1,8:F3}ms [{2}] ahead={3} {4}" -f $d.decode_ms, $d.queue_ms, $d.size, $d.ahead, $d.path)
    }
}

if ($current.slowest_opens.Count -gt 0) {
    Write-Host ""
    Write-Host "Top $($current.slowest_opens.Count) slowest open-to-present:"
    foreach ($p in $current.slowest_opens) {
        Write-Host ("  open_to_present={0,8:F3}ms [{1}] {2}" -f $p.open_to_present_ms, $p.size, $p.path)
    }
}
