param(
    [ValidateSet('Auto', 'All', 'Presentation', 'Infrastructure', 'Docs')]
    [string]$Scope = 'Auto',
    [string]$BaseRef = 'HEAD',
    [switch]$PlanOnly,
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. "$PSScriptRoot/scripts/verification-plan.ps1"
$timer = [Diagnostics.Stopwatch]::StartNew()
$logDir = Join-Path $PSScriptRoot ("target/verification/" + [DateTime]::Now.ToString('yyyyMMdd-HHmmss-fff'))
$steps = [Collections.Generic.List[object]]::new()
$passed = 0

function Invoke-Check([string]$Name, [string]$Executable, [string[]]$Arguments, [switch]$Tests) {
    $log = Join-Path $logDir "$Name.log"
    # Windows PowerShell 5 turns a native program's stderr into a terminating error.
    $preference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & $Executable @Arguments *> $log
    $code = $LASTEXITCODE
    $ErrorActionPreference = $preference
    $steps.Add(@{ name = $Name; exitCode = $code; log = $log })
    if ($code -ne 0) {
        Get-Content -LiteralPath $log -Tail 25 | Write-Output
        throw "$Name failed (exit $code)"
    }
    if ($Tests) {
        $count = 0
        foreach ($line in Get-Content -LiteralPath $log) {
            if ($line -match 'test result: ok\. (\d+) passed') { $count += [int]$Matches[1] }
        }
        if ($count -eq 0) { throw "$Name ran no tests; inspect $log" }
        $script:passed += $count
    }
}

Push-Location $PSScriptRoot
try {
    New-Item -ItemType Directory -Force $logDir | Out-Null
    $paths = @(git -c core.safecrlf=false diff --name-only --no-renames $BaseRef -- 2> "$logDir/discovery.log")
    if ($LASTEXITCODE -ne 0) { throw "Cannot compare with $BaseRef" }
    $paths += @(git ls-files --others --exclude-standard 2>> "$logDir/discovery.log")
    if ($LASTEXITCODE -ne 0) { throw 'Cannot list untracked files' }
    if ($Scope -eq 'Auto') { $Scope = Get-VerificationScope $paths }
    if ($PlanOnly) {
        Write-Output "Scope: $Scope; release build: $($Scope -ne 'Docs' -and -not $SkipBuild)"
        Write-Output 'Real GUI: required only for changed visuals/native integration; see docs/TESTING.md.'
        exit 0
    }
    Invoke-Check 'diff' 'git' @('diff', '--check', $BaseRef, '--')
    $shell = (Get-Process -Id $PID).Path
    Invoke-Check 'selection' $shell @('-NoProfile', '-File', "$PSScriptRoot/scripts/test-verification-plan.ps1")
    if ($Scope -ne 'Docs') {
        . "$PSScriptRoot/scripts/toolchain.ps1"
        Use-PixHiveToolchain | Out-Null
        Invoke-Check 'format' 'cargo' @('fmt', '--', '--check')
        $testArgs = @('test', '--release', '--locked', '--workspace', '--lib')
        $buildArgs = @('-NoProfile', '-File', "$PSScriptRoot/build.ps1")
        if ($Scope -eq 'Presentation') { $testArgs = @('test', '--release', '--locked', '-p', 'pixhive-presentation') }
        if ($Scope -eq 'Infrastructure') {
            $testArgs = @('test', '--release', '--locked', '-p', 'pixhive-infrastructure', '-p', 'pixhive-application')
        }
        Invoke-Check 'unit' 'cargo' $testArgs -Tests
        Invoke-Check 'architecture' 'cargo' @('test', '--release', '--locked', '--test', 'architecture') -Tests
        Invoke-Check 'clippy' 'cargo' @('clippy', '--release', '--locked', '--workspace', '--all-targets', '--no-deps', '--', '-D', 'warnings')
        if (-not $SkipBuild) {
            Invoke-Check 'release' $shell $buildArgs
        }
    }
    @{ status = 'passed'; scope = $Scope; testsPassed = $passed; buildSkipped = ($SkipBuild.IsPresent -or $Scope -eq 'Docs'); seconds = $timer.Elapsed.TotalSeconds; steps = $steps } |
        ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$logDir/summary.json" -Encoding utf8
    Write-Output "PASS: scope=$Scope; Rust tests=$passed; release=$($Scope -ne 'Docs' -and -not $SkipBuild); elapsed=$([math]::Round($timer.Elapsed.TotalSeconds, 1))s"
    Write-Output "Logs: $logDir"
} catch {
    if (Test-Path $logDir) {
        @{ status = 'failed'; scope = $Scope; error = $_.Exception.Message; steps = $steps } |
            ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$logDir/summary.json" -Encoding utf8
    }
    Write-Output "FAIL: $($_.Exception.Message)"
    Write-Output "Logs: $logDir"
    exit 1
} finally {
    Pop-Location
}
