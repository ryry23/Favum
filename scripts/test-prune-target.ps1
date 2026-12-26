$ErrorActionPreference = 'Stop'

$pruneScript = Join-Path $PSScriptRoot 'prune-target.ps1'
$tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("favum-prune-test-" + [guid]::NewGuid().ToString('N'))

function New-TimedDir([string]$Path, [datetime]$UtcTime) {
    New-Item -ItemType Directory -Force -Path $Path | Out-Null
    $fp = Join-Path $Path 'fingerprint'
    New-Item -ItemType Directory -Force -Path $fp | Out-Null
    Set-Content -LiteralPath (Join-Path $fp 'stamp') -Value 'ok'
    [System.IO.Directory]::SetLastWriteTimeUtc($fp, $UtcTime)
    [System.IO.Directory]::SetLastWriteTimeUtc($Path, $UtcTime)
}

try {
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $tempRoot 'crates\favum-domain\tests') | Out-Null
    Set-Content -LiteralPath (Join-Path $tempRoot 'crates\favum-domain\tests\architecture.rs') -Value ''

    $lockPath = Join-Path $tempRoot 'Cargo.lock'
    @"
version = 4

[[package]]
name = "favum-domain"
version = "0.1.0"

[[package]]
name = "windows"
version = "0.61.3"
"@ | Set-Content -LiteralPath $lockPath -Encoding utf8

    $targetDir = Join-Path $tempRoot 'target'
    $now = [datetime]::UtcNow

    # Removed/renamed crate should be deleted entirely.
    New-TimedDir (Join-Path $targetDir 'debug\build\pixhive\1111111111111111') $now

    # Active crate with 5 hashes: keep latest 3 even if older than weeks.
    New-TimedDir (Join-Path $targetDir 'debug\build\windows\aaaaaaaaaaaaaaaa') $now.AddDays(-60)
    New-TimedDir (Join-Path $targetDir 'debug\build\windows\bbbbbbbbbbbbbbbb') $now.AddDays(-45)
    New-TimedDir (Join-Path $targetDir 'debug\build\windows\cccccccccccccccc') $now.AddDays(-30)
    New-TimedDir (Join-Path $targetDir 'debug\build\windows\dddddddddddddddd') $now.AddDays(-20)
    New-TimedDir (Join-Path $targetDir 'debug\build\windows\eeeeeeeeeeeeeeee') $now.AddDays(-10)

    # Incremental: keep latest 2 for active crate and integration test; remove obsolete prefix.
    New-TimedDir (Join-Path $targetDir 'debug\incremental\pixhive_domain-aaa111') $now
    New-TimedDir (Join-Path $targetDir 'debug\incremental\favum_domain-111') $now.AddHours(-3)
    New-TimedDir (Join-Path $targetDir 'debug\incremental\favum_domain-222') $now.AddHours(-2)
    New-TimedDir (Join-Path $targetDir 'debug\incremental\favum_domain-333') $now.AddHours(-1)
    New-TimedDir (Join-Path $targetDir 'debug\incremental\architecture-111') $now.AddHours(-2)
    New-TimedDir (Join-Path $targetDir 'debug\incremental\architecture-222') $now.AddHours(-1)
    New-TimedDir (Join-Path $targetDir 'debug\incremental\architecture-333') $now

    # Verification logs: keep latest 2.
    foreach ($name in @('20261220-100000-001', '20261221-100000-001', '20261222-100000-001', '20261223-100000-001')) {
        New-Item -ItemType Directory -Force -Path (Join-Path $targetDir "verification\$name") | Out-Null
    }

    # Dry-run must not delete anything.
    & $pruneScript -RepoRoot $tempRoot -TargetDir $targetDir -LockFile $lockPath -KeepBuildHashes 3 -KeepIncremental 2 -KeepVerificationLogs 2 -DryRun | Out-Null
    if (-not (Test-Path -LiteralPath (Join-Path $targetDir 'debug\build\pixhive'))) {
        throw 'DryRun deleted pixhive'
    }

    # Actual prune.
    & $pruneScript -RepoRoot $tempRoot -TargetDir $targetDir -LockFile $lockPath -KeepBuildHashes 3 -KeepIncremental 2 -KeepVerificationLogs 2 | Out-Null

    if (Test-Path -LiteralPath (Join-Path $targetDir 'debug\build\pixhive')) {
        throw 'Obsolete crate pixhive was not removed'
    }
    $remainingWin = @(Get-ChildItem -LiteralPath (Join-Path $targetDir 'debug\build\windows') -Directory | Select-Object -ExpandProperty Name | Sort-Object)
    if (($remainingWin -join ',') -ne 'cccccccccccccccc,dddddddddddddddd,eeeeeeeeeeeeeeee') {
        throw "Unexpected remaining windows hashes: $($remainingWin -join ',')"
    }
    if (Test-Path -LiteralPath (Join-Path $targetDir 'debug\incremental\pixhive_domain-aaa111')) {
        throw 'Obsolete incremental prefix pixhive_domain was not removed'
    }
    $remainingFavumInc = @(Get-ChildItem -LiteralPath (Join-Path $targetDir 'debug\incremental') -Directory -Filter 'favum_domain-*' | Select-Object -ExpandProperty Name | Sort-Object)
    if (($remainingFavumInc -join ',') -ne 'favum_domain-222,favum_domain-333') {
        throw "Unexpected remaining favum_domain incremental dirs: $($remainingFavumInc -join ',')"
    }
    $remainingArchInc = @(Get-ChildItem -LiteralPath (Join-Path $targetDir 'debug\incremental') -Directory -Filter 'architecture-*' | Select-Object -ExpandProperty Name | Sort-Object)
    if (($remainingArchInc -join ',') -ne 'architecture-222,architecture-333') {
        throw "Unexpected remaining architecture incremental dirs: $($remainingArchInc -join ',')"
    }
    $remainingLogs = @(Get-ChildItem -LiteralPath (Join-Path $targetDir 'verification') -Directory | Select-Object -ExpandProperty Name | Sort-Object)
    if (($remainingLogs -join ',') -ne '20261222-100000-001,20261223-100000-001') {
        throw "Unexpected remaining verification logs: $($remainingLogs -join ',')"
    }

    Write-Output 'PASS: prune-target tests'
} finally {
    if (Test-Path -LiteralPath $tempRoot) {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
