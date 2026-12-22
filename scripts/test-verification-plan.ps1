$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/verification-plan.ps1"
$cases = @(
    @{ Paths = @(); Expected = 'All' },
    @{ Paths = @('README.md', 'docs/SPEC.md'); Expected = 'Docs' },
    @{ Paths = @('crates/favum-presentation/src/input/mod.rs', 'docs/SPEC.md'); Expected = 'Presentation' },
    @{ Paths = @('crates/favum-infrastructure/src/imaging/mod.rs'); Expected = 'Infrastructure' },
    @{ Paths = @('crates/favum-application/src/viewing/service.rs'); Expected = 'All' },
    @{ Paths = @('crates/favum-domain/src/viewing/mod.rs'); Expected = 'All' },
    @{ Paths = @('Cargo.lock'); Expected = 'All' },
    @{ Paths = @('verify.ps1'); Expected = 'All' },
    @{ Paths = @('src/main.rs'); Expected = 'All' },
    @{ Paths = @('crates/favum-presentation/src/lib.rs', 'crates/favum-infrastructure/src/imaging/mod.rs'); Expected = 'All' }
)
foreach ($case in $cases) {
    $actual = Get-VerificationScope $case.Paths
    if ($actual -ne $case.Expected) { throw "Selection failed: $($case.Paths) -> $actual, expected $($case.Expected)" }
}
Write-Output "PASS: $($cases.Count) verification selection cases"
