param([switch]$Test)
$ErrorActionPreference = 'Stop'
# Prefer an installed Rust toolchain; use this chat's portable tools when available.
$portable = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../work/toolchain'))
if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path "$portable/cargo/bin/cargo.exe")) {
    $env:RUSTUP_HOME = "$portable/rustup"
    $env:CARGO_HOME = "$portable/cargo"
    $env:PATH = "$portable/cargo/bin;$portable/gcc/mingw64/bin;$env:PATH"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$portable/gcc/mingw64/bin/gcc.exe"
}
if ($Test) {
    cargo test --locked --manifest-path "$PSScriptRoot/Cargo.toml"
} else {
    cargo build --release --locked --manifest-path "$PSScriptRoot/Cargo.toml"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force "$PSScriptRoot/dist" | Out-Null
    Copy-Item "$PSScriptRoot/target/release/minimal-viewer.exe" "$PSScriptRoot/dist/minimal-viewer.exe" -Force
}
exit $LASTEXITCODE
