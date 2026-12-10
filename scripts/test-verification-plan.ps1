$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/verification-plan.ps1"
$cases = @(
    @{ Paths = @(); Expected = 'All' },
    @{ Paths = @('README.md', 'docs/SPEC.md'); Expected = 'Docs' },
    @{ Paths = @('src/presentation/input/mod.rs', 'docs/SPEC.md'); Expected = 'Presentation' },
    @{ Paths = @('src/infrastructure/imaging/mod.rs'); Expected = 'Infrastructure' },
    @{ Paths = @('src/application/viewing/service.rs'); Expected = 'All' },
    @{ Paths = @('src/domain/viewing/mod.rs'); Expected = 'All' },
    @{ Paths = @('Cargo.lock'); Expected = 'All' },
    @{ Paths = @('verify.ps1'); Expected = 'All' },
    @{ Paths = @('src/main.rs'); Expected = 'All' },
    @{ Paths = @('src/presentation/mod.rs', 'src/infrastructure/imaging/mod.rs'); Expected = 'All' }
)
foreach ($case in $cases) {
    $actual = Get-VerificationScope $case.Paths
    if ($actual -ne $case.Expected) { throw "Selection failed: $($case.Paths) -> $actual, expected $($case.Expected)" }
}
Write-Output "PASS: $($cases.Count) verification selection cases"
