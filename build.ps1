param([switch]$Test, [switch]$Check)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/scripts/toolchain.ps1"
Use-PixHiveToolchain | Out-Null
$manifest = "$PSScriptRoot/Cargo.toml"
if ($Test) {
    cargo test --release --locked --manifest-path $manifest
} elseif ($Check) {
    cargo check --locked --manifest-path $manifest
} else {
    & "$PSScriptRoot/scripts/write-third-party-licenses.ps1"
    cargo build --release --locked --manifest-path $manifest
}
exit $LASTEXITCODE
