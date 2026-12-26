param(
    [ValidateSet('Auto', 'All', 'Presentation', 'Infrastructure', 'Docs')]
    [string]$Scope = 'Auto',
    [string]$BaseRef = 'HEAD',
    [switch]$PlanOnly,
    [switch]$SkipBuild,
    [switch]$Fast,
    [switch]$ReleaseFast
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
. "$PSScriptRoot/scripts/verification-plan.ps1"
$timer = [Diagnostics.Stopwatch]::StartNew()
$logDir = Join-Path $PSScriptRoot ("target/verification/" + [DateTime]::Now.ToString('yyyyMMdd-HHmmss-fff'))
$steps = [Collections.Generic.List[object]]::new()
$passed = 0
$stepIndex = 0
$totalSteps = 2

function Invoke-Check([string]$Name, [string]$Executable, [string[]]$Arguments, [switch]$Tests) {
    $script:stepIndex++
    $log = Join-Path $logDir "$Name.log"
    $stepTimer = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "[$script:stepIndex/$totalSteps] $Name ..."
    # Windows PowerShell 5 turns a native program's stderr into a terminating error.
    $preference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & $Executable @Arguments *> $log
    $code = $LASTEXITCODE
    $ErrorActionPreference = $preference
    $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
    $steps.Add(@{ name = $Name; exitCode = $code; seconds = $elapsed; log = $log })
    if ($code -ne 0) {
        Write-Host "[$script:stepIndex/$totalSteps] $Name failed (${elapsed}s)"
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
        Write-Host "[$script:stepIndex/$totalSteps] $Name ok (${elapsed}s, $count passed)"
    } else {
        Write-Host "[$script:stepIndex/$totalSteps] $Name ok (${elapsed}s)"
    }
}

function Invoke-ScriptCheck([string]$Name, [scriptblock]$Action) {
    $script:stepIndex++
    $log = Join-Path $logDir "$Name.log"
    $stepTimer = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "[$script:stepIndex/$totalSteps] $Name ..."
    try {
        & $Action *> $log
        $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
        $steps.Add(@{ name = $Name; exitCode = 0; seconds = $elapsed; log = $log })
        Write-Host "[$script:stepIndex/$totalSteps] $Name ok (${elapsed}s)"
    } catch {
        $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
        $steps.Add(@{ name = $Name; exitCode = 1; seconds = $elapsed; log = $log })
        Write-Host "[$script:stepIndex/$totalSteps] $Name failed (${elapsed}s)"
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 25 | Write-Output }
        throw "$Name failed ($($_.Exception.Message))"
    }
}

Push-Location $PSScriptRoot
try {
    New-Item -ItemType Directory -Force $logDir | Out-Null
    $gitExe = (Get-Command git -ErrorAction SilentlyContinue).Source
    if (-not $gitExe -and (Test-Path 'C:\Program Files\Git\cmd\git.exe')) {
        $gitExe = 'C:\Program Files\Git\cmd\git.exe'
    }
    if (-not $gitExe) { throw 'git not found in PATH or C:\Program Files\Git\cmd\git.exe' }
    $paths = @(& $gitExe -c core.safecrlf=false diff --name-only --no-renames $BaseRef -- 2> "$logDir/discovery.log")
    if ($LASTEXITCODE -ne 0) { throw "Cannot compare with $BaseRef" }
    $paths += @(& $gitExe ls-files --others --exclude-standard 2>> "$logDir/discovery.log")
    if ($LASTEXITCODE -ne 0) { throw 'Cannot list untracked files' }
    if ($Scope -eq 'Auto') { $Scope = Get-VerificationScope $paths }
    $willBuild = $Scope -ne 'Docs' -and -not $SkipBuild -and -not $Fast
    $licenseInputsChanged = @($paths | Where-Object {
        $_ -match '(^|/)Cargo\.(toml|lock)$|^scripts/licenses/|^scripts/write-third-party-licenses\.ps1$|^THIRD_PARTY_LICENSES\.txt$'
    }).Count -gt 0
    $checkLicenses = $Scope -ne 'Docs' -and -not $willBuild -and (($Scope -eq 'All' -and -not $Fast) -or $licenseInputsChanged)
    $totalSteps = if ($Scope -eq 'Docs') { 2 } else { 5 + $(if ($willBuild) { 2 } elseif ($checkLicenses) { 1 } else { 0 }) }
    if ($PlanOnly) {
        Write-Output "Scope: $Scope; fast: $($Fast.IsPresent); licenses: $(if ($willBuild) { 'write' } elseif ($checkLicenses) { 'check' } else { 'skip' }); release build: $willBuild"
        Write-Output 'Real GUI: required only for changed visuals/native integration; see docs/TESTING.md.'
        exit 0
    }
    Invoke-Check 'diff' $gitExe @('diff', '--check', $BaseRef, '--')
    Invoke-ScriptCheck 'selection' {
        & "$PSScriptRoot/scripts/test-verification-plan.ps1"
        & "$PSScriptRoot/scripts/test-prune-target.ps1"
    }
    if ($Scope -ne 'Docs') {
        $shell = (Get-Process -Id $PID).Path
        . "$PSScriptRoot/scripts/toolchain.ps1"
        Use-FavumToolchain | Out-Null
        if ($willBuild) {
            Invoke-Check 'licenses' $shell @('-NoProfile', '-File', "$PSScriptRoot/scripts/write-third-party-licenses.ps1")
        } elseif ($checkLicenses) {
            Invoke-Check 'licenses' $shell @('-NoProfile', '-File', "$PSScriptRoot/scripts/write-third-party-licenses.ps1", '-Check')
        }
        Invoke-Check 'format' 'cargo' @('fmt', '--', '--check')
        $testProfileArgs = if ($Fast) { @() } else { @('--profile', 'release-fast') }
        $buildProfileArgs = if ($ReleaseFast) { @('--profile', 'release-fast') } else { @('--release') }
        $testArgs = @('test') + $testProfileArgs + @('--locked', '--workspace', '--lib', '--tests')
        if ($Scope -eq 'Presentation') {
            $testArgs = @('test') + $testProfileArgs + @('--locked', '-p', 'favum-presentation', '-p', 'favum-domain', '--lib', '--tests')
        }
        if ($Scope -eq 'Infrastructure') {
            $testArgs = @('test') + $testProfileArgs + @('--locked', '-p', 'favum-infrastructure', '-p', 'favum-application', '-p', 'favum-domain', '--lib', '--tests')
        }
        Invoke-Check 'tests' 'cargo' $testArgs -Tests
        Invoke-Check 'clippy' 'cargo' @('clippy', '--locked', '--workspace', '--all-targets', '--no-deps', '--', '-D', 'warnings')
        if (-not $SkipBuild -and -not $Fast) {
            Invoke-Check 'release' 'cargo' (@('build') + $buildProfileArgs + @('--locked', '--manifest-path', "$PSScriptRoot/Cargo.toml"))
        }
    }
    $buildSkipped = ($SkipBuild.IsPresent -or $Fast.IsPresent -or $Scope -eq 'Docs')
    @{ status = 'passed'; scope = $Scope; fast = $Fast.IsPresent; testsPassed = $passed; buildSkipped = $buildSkipped; seconds = [math]::Round($timer.Elapsed.TotalSeconds, 2); steps = $steps } |
        ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$logDir/summary.json" -Encoding utf8
    Write-Output "PASS: scope=$Scope; fast=$($Fast.IsPresent); Rust tests=$passed; release=$(-not $buildSkipped); elapsed=$([math]::Round($timer.Elapsed.TotalSeconds, 1))s"
    Write-Output "Logs: $logDir"
    try {
        & "$PSScriptRoot/scripts/prune-target.ps1" -Quiet
    } catch {
        Write-Warning "Prune target skipped: $($_.Exception.Message)"
    }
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
