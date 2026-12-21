# Builds dist/PixHive.zip with PixHive.exe and an empty viewer-data folder.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'target\release\pixhive.exe'
$zipPath = Join-Path $root 'dist\PixHive.zip'
$notices = Join-Path $root 'THIRD_PARTY_LICENSES.txt'
if (-not (Test-Path -LiteralPath $exe) -or (Get-Item -LiteralPath $exe).Length -eq 0) {
    throw "Missing release executable: $exe"
}

$timer = [Diagnostics.Stopwatch]::StartNew()
function Invoke-PackageStep([int]$Index, [int]$Total, [string]$Name, [scriptblock]$Action) {
    $stepTimer = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "[$Index/$Total] $Name ..."
    try {
        & $Action
    } catch {
        $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
        Write-Host "[$Index/$Total] $Name failed (${elapsed}s)"
        throw
    }
    $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
    Write-Host "[$Index/$Total] $Name ok (${elapsed}s)"
}

Invoke-PackageStep 1 3 'licenses' {
    & "$PSScriptRoot/write-third-party-licenses.ps1" -Check
    if (-not (Test-Path -LiteralPath $notices) -or (Get-Item -LiteralPath $notices).Length -eq 0) {
        throw "Missing third-party licenses: $notices"
    }
    # include_str! stores the complete UTF-8 file. Compare bytes, not timestamps.
    $bytes = [Text.Encoding]::GetEncoding(28591)
    $binary = $bytes.GetString([IO.File]::ReadAllBytes($exe))
    $expected = $bytes.GetString([IO.File]::ReadAllBytes($notices))
    if (!$binary.Contains($expected)) {
        throw 'Release executable lacks current licenses. Run ./build.ps1 before packaging.'
    }
}

Invoke-PackageStep 2 3 'zip' {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    New-Item -ItemType Directory -Force -Path (Split-Path $zipPath -Parent) | Out-Null
    if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }

    $zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $exe, 'PixHive.exe') | Out-Null
        $dir = $zip.CreateEntry('viewer-data/')
        $dir.ExternalAttributes = 0x10
    } finally {
        $zip.Dispose()
    }
}

Invoke-PackageStep 3 3 'verify' {
    $check = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $names = @($check.Entries | ForEach-Object { $_.FullName })
        if ($names -notcontains 'PixHive.exe') { throw 'PixHive.zip is missing PixHive.exe' }
        if ($names -notcontains 'viewer-data/') { throw 'PixHive.zip is missing empty viewer-data/' }
        if ($names | Where-Object { $_ -like 'viewer-data/*' -and $_ -ne 'viewer-data/' }) {
            throw 'PixHive.zip must not include files inside viewer-data/'
        }
    } finally {
        $check.Dispose()
    }
    if ((Get-Item -LiteralPath $zipPath).Length -eq 0) { throw 'Empty release zip' }
}

Write-Host "PASS: package ($zipPath); elapsed=$([math]::Round($timer.Elapsed.TotalSeconds, 1))s"
Write-Output $zipPath
