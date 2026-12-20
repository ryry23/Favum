$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/verification-plan.ps1"
$cases = @(
    @{ Paths = @(); Expected = 'All' },
    @{ Paths = @('README.md', 'docs/SPEC.md'); Expected = 'Docs' },
    @{ Paths = @('crates/pixhive-presentation/src/input/mod.rs', 'docs/SPEC.md'); Expected = 'Presentation' },
    @{ Paths = @('crates/pixhive-infrastructure/src/imaging/mod.rs'); Expected = 'Infrastructure' },
    @{ Paths = @('crates/pixhive-application/src/viewing/service.rs'); Expected = 'All' },
    @{ Paths = @('crates/pixhive-domain/src/viewing/mod.rs'); Expected = 'All' },
    @{ Paths = @('Cargo.lock'); Expected = 'All' },
    @{ Paths = @('verify.ps1'); Expected = 'All' },
    @{ Paths = @('src/main.rs'); Expected = 'All' },
    @{ Paths = @('crates/pixhive-presentation/src/lib.rs', 'crates/pixhive-infrastructure/src/imaging/mod.rs'); Expected = 'All' }
)
foreach ($case in $cases) {
    $actual = Get-VerificationScope $case.Paths
    if ($actual -ne $case.Expected) { throw "Selection failed: $($case.Paths) -> $actual, expected $($case.Expected)" }
}
Write-Output "PASS: $($cases.Count) verification selection cases"
