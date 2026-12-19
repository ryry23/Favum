# Builds dist/PixHive.zip with PixHive.exe and an empty viewer-data folder.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'dist\PixHive.exe'
$zipPath = Join-Path $root 'dist\PixHive.zip'
if (-not (Test-Path -LiteralPath $exe) -or (Get-Item -LiteralPath $exe).Length -eq 0) {
    throw "Missing release executable: $exe"
}

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }

$zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $exe, 'PixHive.exe') | Out-Null
    $dir = $zip.CreateEntry('viewer-data/')
    $dir.ExternalAttributes = 0x10
} finally {
    $zip.Dispose()
}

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
Write-Output $zipPath
