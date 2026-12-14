param([switch]$Test, [switch]$Check)
$ErrorActionPreference = 'Stop'
$portable = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../work/toolchain'))
if (-not (Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path "$portable/cargo/bin/cargo.exe")) {
    $env:RUSTUP_HOME = "$portable/rustup"
    $env:CARGO_HOME = "$portable/cargo"
    $env:PATH = "$portable/cargo/bin;$portable/gcc/mingw64/bin;$env:PATH"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$portable/gcc/mingw64/bin/gcc.exe"
}
$fxc = "$portable/windows-sdk-cpp/c/bin/10.0.28000.0/x64/fxc.exe"
if (-not $env:GPUI_FXC_PATH -and (Test-Path $fxc)) { $env:GPUI_FXC_PATH = $fxc }
$manifest = "$PSScriptRoot/Cargo.toml"
$output = "$PSScriptRoot/dist/PixHive.exe"
if ($Test) {
    cargo test --release --locked --manifest-path $manifest
} elseif ($Check) {
    cargo check --locked --manifest-path $manifest
} else {
    cargo build --release --locked --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force (Split-Path -Parent $output) | Out-Null
    Copy-Item "$PSScriptRoot/target/release/pixhive.exe" $output -Force
}
exit $LASTEXITCODE
