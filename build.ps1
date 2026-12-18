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
    New-Item -ItemType Directory -Force (Split-Path -Parent $output) | Out-Null
    Copy-Item "$PSScriptRoot/target/release/pixhive.exe" $output -Force
}
exit $LASTEXITCODE
