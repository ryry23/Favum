param(
    [string]$RepoRoot = (Split-Path $PSScriptRoot -Parent),
    [string]$TargetDir,
    [string]$LockFile,
    [ValidateRange(1, 100)]
    [int]$KeepBuildHashes = 3,
    [ValidateRange(1, 100)]
    [int]$KeepIncremental = 2,
    [ValidateRange(1, 500)]
    [int]$KeepVerificationLogs = 20,
    [switch]$DryRun,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'

if (-not $TargetDir) { $TargetDir = Join-Path $RepoRoot 'target' }
if (-not $LockFile) { $LockFile = Join-Path $RepoRoot 'Cargo.lock' }

if (-not (Test-Path -LiteralPath $TargetDir -PathType Container)) {
    if (-not $Quiet) { Write-Output "Target directory not found: $TargetDir" }
    exit 0
}

function Get-LockPackageNames([string]$Path) {
    $names = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $names }
    $inPackage = $false
    foreach ($line in [System.IO.File]::ReadLines($Path)) {
        $trimmed = $line.Trim()
        if ($trimmed -eq '[[package]]') {
            $inPackage = $true
            continue
        }
        if ($inPackage -and $trimmed -match '^name\s*=\s*"([^"]+)"') {
            [void]$names.Add($Matches[1])
            $inPackage = $false
        } elseif ($trimmed.StartsWith('[')) {
            $inPackage = $false
        }
    }
    return $names
}

function Get-AllowedIncrementalPrefixes([string]$Root, [System.Collections.Generic.HashSet[string]]$PackageNames) {
    $prefixes = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    if ($PackageNames.Count -eq 0) { return $prefixes }
    foreach ($pkg in $PackageNames) {
        [void]$prefixes.Add(($pkg -replace '-', '_'))
    }
    [void]$prefixes.Add('build_script_build')
    foreach ($pattern in @(
        (Join-Path $Root 'crates\*\tests\*.rs'),
        (Join-Path $Root 'crates\*\benches\*.rs'),
        (Join-Path $Root 'crates\*\examples\*.rs'),
        (Join-Path $Root 'tests\*.rs'),
        (Join-Path $Root 'benches\*.rs'),
        (Join-Path $Root 'examples\*.rs')
    )) {
        foreach ($file in (Get-ChildItem -Path $pattern -File -ErrorAction SilentlyContinue)) {
            [void]$prefixes.Add(([System.IO.Path]::GetFileNameWithoutExtension($file.Name) -replace '-', '_'))
        }
    }
    return $prefixes
}

function Get-DirActivityUtc([System.IO.DirectoryInfo]$Dir) {
    $latest = $Dir.LastWriteTimeUtc
    try {
        foreach ($child in $Dir.EnumerateFileSystemInfos()) {
            if ($child.LastWriteTimeUtc -gt $latest) {
                $latest = $child.LastWriteTimeUtc
            }
        }
    } catch {
        # Best-effort inspection; fall back to the directory timestamp.
    }
    return $latest
}

function Get-DirectorySizeBytes([string]$Path) {
    [long]$sum = 0
    try {
        $info = [System.IO.DirectoryInfo]::new($Path)
        foreach ($file in $info.EnumerateFiles('*', [System.IO.SearchOption]::AllDirectories)) {
            $sum += $file.Length
        }
    } catch {
        # Ignore transient access errors while measuring.
    }
    return $sum
}

$lockPackages = Get-LockPackageNames $LockFile
$allowedIncremental = Get-AllowedIncrementalPrefixes $RepoRoot $lockPackages
$toRemove = [System.Collections.Generic.List[string]]::new()

# 1. Prune per-profile build/ and incremental/ artifacts.
foreach ($profileDir in (Get-ChildItem -LiteralPath $TargetDir -Directory -ErrorAction SilentlyContinue)) {
    $buildDir = Join-Path $profileDir.FullName 'build'
    if (Test-Path -LiteralPath $buildDir -PathType Container) {
        foreach ($crateDir in (Get-ChildItem -LiteralPath $buildDir -Directory -ErrorAction SilentlyContinue)) {
            if ($lockPackages.Count -gt 0 -and -not $lockPackages.Contains($crateDir.Name)) {
                $toRemove.Add($crateDir.FullName)
                continue
            }
            $hashDirs = @(Get-ChildItem -LiteralPath $crateDir.FullName -Directory -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -match '^[0-9a-f]{16}$' })
            if ($hashDirs.Count -gt $KeepBuildHashes) {
                $ordered = $hashDirs | Sort-Object -Property @{ Expression = { Get-DirActivityUtc $_ }; Descending = $true }, @{ Expression = { $_.Name }; Descending = $true }
                foreach ($stale in ($ordered | Select-Object -Skip $KeepBuildHashes)) {
                    $toRemove.Add($stale.FullName)
                }
            }
        }
    }

    $incDir = Join-Path $profileDir.FullName 'incremental'
    if (Test-Path -LiteralPath $incDir -PathType Container) {
        $groups = @{}
        foreach ($sessionDir in (Get-ChildItem -LiteralPath $incDir -Directory -ErrorAction SilentlyContinue)) {
            $dashIndex = $sessionDir.Name.LastIndexOf('-')
            if ($dashIndex -le 0) { continue }
            $prefix = $sessionDir.Name.Substring(0, $dashIndex)
            if ($allowedIncremental.Count -gt 0 -and -not $allowedIncremental.Contains($prefix)) {
                $toRemove.Add($sessionDir.FullName)
                continue
            }
            if (-not $groups.ContainsKey($prefix)) {
                $groups[$prefix] = [System.Collections.Generic.List[System.IO.DirectoryInfo]]::new()
            }
            $groups[$prefix].Add($sessionDir)
        }
        foreach ($key in $groups.Keys) {
            $list = $groups[$key]
            if ($list.Count -gt $KeepIncremental) {
                $ordered = $list | Sort-Object -Property @{ Expression = { Get-DirActivityUtc $_ }; Descending = $true }, @{ Expression = { $_.Name }; Descending = $true }
                foreach ($stale in ($ordered | Select-Object -Skip $KeepIncremental)) {
                    $toRemove.Add($stale.FullName)
                }
            }
        }
    }
}

# 2. Prune old verification log directories (named yyyyMMdd-HHmmss-fff).
$verificationDir = Join-Path $TargetDir 'verification'
if (Test-Path -LiteralPath $verificationDir -PathType Container) {
    $logDirs = @(Get-ChildItem -LiteralPath $verificationDir -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^\d{8}-\d{6}-\d{3}$' } |
        Sort-Object Name -Descending)
    if ($logDirs.Count -gt $KeepVerificationLogs) {
        foreach ($staleLog in ($logDirs | Select-Object -Skip $KeepVerificationLogs)) {
            $toRemove.Add($staleLog.FullName)
        }
    }
}

if ($toRemove.Count -eq 0) {
    if (-not $Quiet) { Write-Output 'Prune target: nothing to remove' }
    exit 0
}

[long]$freedBytes = 0
$removedCount = 0
$skippedCount = 0

foreach ($path in $toRemove) {
    $bytes = Get-DirectorySizeBytes $path
    if ($DryRun) {
        $freedBytes += $bytes
        $removedCount++
        continue
    }
    try {
        Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop
        $freedBytes += $bytes
        $removedCount++
    } catch {
        $skippedCount++
    }
}

$freedMB = [math]::Round($freedBytes / 1MB, 1)
$suffix = if ($skippedCount -gt 0) { "; skipped $skippedCount locked" } else { '' }
if ($DryRun) {
    Write-Output "Dry-run prune target: would remove $removedCount dirs (${freedMB} MB)$suffix"
} elseif (-not $Quiet -or $removedCount -gt 0) {
    Write-Output "Pruned target: removed $removedCount dirs (${freedMB} MB freed)$suffix"
}
