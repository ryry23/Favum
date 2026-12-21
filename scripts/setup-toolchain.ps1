# Downloads the PixHive toolchain into the gitignored toolchain folder. Does not change the user or machine PATH.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
. "$PSScriptRoot/toolchain.ps1"
$root = Get-PixHiveToolchain
$cargo = Join-Path $root 'cargo\bin\cargo.exe'
$gcc = Join-Path $root 'gcc\mingw64\bin\gcc.exe'
$fxc = Join-Path $root 'windows-sdk-cpp\c\bin\10.0.28000.0\x64\fxc.exe'
$timer = [Diagnostics.Stopwatch]::StartNew()
if ((Test-Path $cargo) -and (Test-Path $gcc) -and (Test-Path $fxc)) {
    Write-Host "Toolchain ready: $root ($([math]::Round($timer.Elapsed.TotalSeconds, 2))s)"
    exit 0
}
function Invoke-SetupStep([int]$Index, [int]$Total, [string]$Name, [scriptblock]$Action) {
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
New-Item -ItemType Directory -Force $root | Out-Null
$fetch = Join-Path $root '_fetch'
New-Item -ItemType Directory -Force $fetch | Out-Null
try {
    if (-not (Test-Path $gcc)) {
        Invoke-SetupStep 1 3 'gcc' {
            $zip = Join-Path $fetch 'winlibs.zip'
            Invoke-WebRequest -Uri 'https://github.com/brechtsanders/winlibs_mingw/releases/download/16.2.0posix-23.1.3-14.0.0-ucrt-r3/winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64ucrt-14.0.0-r3.zip' -OutFile $zip
            $extract = Join-Path $fetch 'winlibs'
            New-Item -ItemType Directory -Force $extract | Out-Null
            tar -xf $zip -C $extract
            $dest = Join-Path $root 'gcc\mingw64'
            if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
            New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
            Move-Item (Join-Path $extract 'mingw64') $dest
        }
    } else {
        Write-Host '[1/3] gcc skipped (ready)'
    }
    if (-not (Test-Path $fxc)) {
        Invoke-SetupStep 2 3 'fxc' {
            $nupkg = Join-Path $fetch 'sdk.nupkg'
            Invoke-WebRequest -Uri 'https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.cpp/10.0.28000.3231/microsoft.windows.sdk.cpp.10.0.28000.3231.nupkg' -OutFile $nupkg
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $zip = [System.IO.Compression.ZipFile]::OpenRead($nupkg)
            $prefix = 'c/bin/10.0.28000.0/x64/'
            foreach ($entry in $zip.Entries) {
                if (-not $entry.FullName.StartsWith($prefix) -or $entry.FullName.EndsWith('/')) { continue }
                $target = Join-Path $root ('windows-sdk-cpp\' + ($entry.FullName -replace '/', '\'))
                New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
                [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
            }
            $zip.Dispose()
        }
    } else {
        Write-Host '[2/3] fxc skipped (ready)'
    }
    if (-not (Test-Path $cargo)) {
        Invoke-SetupStep 3 3 'rustup' {
            $init = Join-Path $fetch 'rustup-init.exe'
            Invoke-WebRequest -Uri 'https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile $init
            $env:RUSTUP_HOME = Join-Path $root 'rustup'
            $env:CARGO_HOME = Join-Path $root 'cargo'
            $env:PATH = "$(Join-Path $root 'gcc\mingw64\bin');$env:PATH"
            & $init -y --no-modify-path --default-host x86_64-pc-windows-gnu --profile minimal --component rustfmt --component clippy
            if ($LASTEXITCODE -ne 0) { throw "rustup-init failed (exit $LASTEXITCODE)" }
        }
    } else {
        Write-Host '[3/3] rustup skipped (ready)'
    }
} finally {
    if (Test-Path $fetch) { Remove-Item -Recurse -Force $fetch }
}
if (-not ((Test-Path $cargo) -and (Test-Path $gcc) -and (Test-Path $fxc))) { throw "Toolchain is incomplete: $root" }
Write-Host "Toolchain ready: $root ($([math]::Round($timer.Elapsed.TotalSeconds, 1))s)"
