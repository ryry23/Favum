# Process-local toolchain. Does not read or write the user or machine PATH.
$script:PixHiveRepo = Split-Path $PSScriptRoot -Parent

function Get-PixHiveToolchain {
    Join-Path $script:PixHiveRepo 'toolchain'
}

function Use-PixHiveToolchain {
    $portable = Get-PixHiveToolchain
    if (-not (Test-Path (Join-Path $portable 'cargo\bin\cargo.exe'))) { return $false }
    $env:RUSTUP_HOME = Join-Path $portable 'rustup'
    $env:CARGO_HOME = Join-Path $portable 'cargo'
    $gcc = Join-Path $portable 'gcc\mingw64\bin'
    $env:PATH = "$(Join-Path $portable 'cargo\bin');$gcc;$env:PATH"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $gcc 'gcc.exe'
    $fxc = Join-Path $portable 'windows-sdk-cpp\c\bin\10.0.28000.0\x64\fxc.exe'
    if ((-not $env:GPUI_FXC_PATH -or -not (Test-Path $env:GPUI_FXC_PATH)) -and (Test-Path $fxc)) {
        $env:GPUI_FXC_PATH = $fxc
    }
    return $true
}
