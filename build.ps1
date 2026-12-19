param([switch]$Test, [switch]$Check)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/scripts/toolchain.ps1"
Use-PixHiveToolchain | Out-Null
$manifest = "$PSScriptRoot/Cargo.toml"
$output = "$PSScriptRoot/dist/PixHive.exe"
if ($Test) {
    cargo test --release --locked --manifest-path $manifest
} elseif ($Check) {
    cargo check --locked --manifest-path $manifest
} else {
    cargo build --release --locked --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $built = if ($env:CARGO_TARGET_DIR) {
        Join-Path $env:CARGO_TARGET_DIR "release/pixhive.exe"
    } else {
        "$PSScriptRoot/target/release/pixhive.exe"
    }
    New-Item -ItemType Directory -Force (Split-Path -Parent $output) | Out-Null
    Copy-Item $built $output -Force
}
exit $LASTEXITCODE
