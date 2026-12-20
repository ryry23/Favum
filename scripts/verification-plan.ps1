function Get-VerificationScope([string[]]$Paths) {
    # Unknown/shared changes and a clean checkout get the conservative full suite.
    if (-not $Paths.Count) { return 'All' }
    $code = @($Paths | Where-Object { $_ -notmatch '(^docs/|\.md$)' })
    if (-not $code.Count) { return 'Docs' }
    if (@($code | Where-Object { $_ -notmatch '^crates/pixhive-presentation/' }).Count -eq 0) { return 'Presentation' }
    if (@($code | Where-Object { $_ -notmatch '^crates/pixhive-infrastructure/' }).Count -eq 0) { return 'Infrastructure' }
    return 'All'
}
