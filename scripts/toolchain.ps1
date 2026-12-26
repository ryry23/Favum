# Process-local toolchain. Does not read or write the user or machine PATH.
$script:FavumRepo = Split-Path $PSScriptRoot -Parent

function Get-FavumToolchain {
    Join-Path $script:FavumRepo 'toolchain'
}

function Use-FavumToolchain {
    # Cargo's default output is <workspace>/target. Drop inherited redirects.
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    $portable = Get-FavumToolchain
    if (-not (Test-Path (Join-Path $portable 'cargo\bin\cargo.exe'))) { return $false }
    $env:RUSTUP_HOME = Join-Path $portable 'rustup'
    $env:CARGO_HOME = Join-Path $portable 'cargo'
    $gcc = Join-Path $portable 'gcc\mingw64\bin'
    $env:PATH = "$(Join-Path $portable 'cargo\bin');$gcc;$env:PATH"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $gcc 'gcc.exe'
    $gccLd = Join-Path $portable 'rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\gcc-ld'
    if (Test-Path (Join-Path $gccLd 'ld.lld.exe')) {
        $lldFlags = "-C link-arg=-fuse-ld=lld -C link-arg=-B$($gccLd -replace '\\', '/') -C link-arg=-Wl,--Xlink=/force:multipleres"
        if (-not $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS) {
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = $lldFlags
        } elseif ($env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS -notlike '*-fuse-ld=lld*') {
            $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "$($env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS) $lldFlags"
        }
    }
    $fxc = Join-Path $portable 'windows-sdk-cpp\c\bin\10.0.28000.0\x64\fxc.exe'
    if ((-not $env:GPUI_FXC_PATH -or -not (Test-Path $env:GPUI_FXC_PATH)) -and (Test-Path $fxc)) {
        $env:GPUI_FXC_PATH = $fxc
    }
    return $true
}
