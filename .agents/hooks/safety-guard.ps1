$ErrorActionPreference = 'Stop'

try {
    $raw = [Console]::In.ReadToEnd()
    if ([string]::IsNullOrWhiteSpace($raw)) {
        '{"decision":"allow"}'
        exit 0
    }
    $payload = $raw | ConvertFrom-Json
    $cmd = [string]$payload.toolCall.args.CommandLine
    if ([string]::IsNullOrWhiteSpace($cmd)) {
        '{"decision":"allow"}'
        exit 0
    }

    # 引用符（'...' / "..."）の外側だけで複合コマンドを区切る
    function Split-CommandSegments([string]$text) {
        $result = New-Object System.Collections.Generic.List[string]
        $sb = New-Object System.Text.StringBuilder
        $inSingle = $false
        $inDouble = $false
        for ($i = 0; $i -lt $text.Length; $i++) {
            $ch = $text[$i]
            if ($inSingle) {
                if ($ch -eq '''') { $inSingle = $false }
                [void]$sb.Append($ch)
                continue
            }
            if ($inDouble) {
                if ($ch -eq '`') {
                    [void]$sb.Append($ch)
                    if ($i + 1 -lt $text.Length) {
                        $i++
                        [void]$sb.Append($text[$i])
                    }
                    continue
                }
                if ($ch -eq '"') { $inDouble = $false }
                [void]$sb.Append($ch)
                continue
            }
            if ($ch -eq '''') {
                $inSingle = $true
                [void]$sb.Append($ch)
                continue
            }
            if ($ch -eq '"') {
                $inDouble = $true
                [void]$sb.Append($ch)
                continue
            }
            if ($ch -eq ';' -or $ch -eq "`r" -or $ch -eq "`n") {
                $result.Add($sb.ToString())
                [void]$sb.Clear()
                continue
            }
            if (($ch -eq '&' -or $ch -eq '|') -and ($i + 1 -lt $text.Length) -and ($text[$i + 1] -eq $ch)) {
                $result.Add($sb.ToString())
                [void]$sb.Clear()
                $i++
                continue
            }
            [void]$sb.Append($ch)
        }
        if ($sb.Length -gt 0) { $result.Add($sb.ToString()) }
        return $result
    }

    function Remove-QuotedText([string]$text) {
        return ($text -replace '"(?:`.|[^"])*"|''[^'']*''', '')
    }

    $gitPrefix = '(?i)^\s*(?:&\s*)?(?:[''"](?:[^''"]*[/\\])?git(?:\.exe)?[''"]|(?:[^\s''"]*[/\\])?git(?:\.exe)?)'
    $segments = Split-CommandSegments $cmd
    foreach ($seg in $segments) {
        if ($seg -match "$gitPrefix(?:\s+(?:-[Cc]\s+(?:""[^""]*""|'[^']*'|\S+)|-[^\s]+|--[^\s=]+=\S+))*\s+tag(?:\s|$)") {
            $out = @{
                decision = 'deny'
                reason   = 'タグ作成・削除は禁止です（AGENTS.md）。'
            } | ConvertTo-Json -Compress
            Write-Output $out
            exit 0
        }

        if ($seg -match "$gitPrefix(?:\s+(?:-[Cc]\s+(?:""[^""]*""|'[^']*'|\S+)|-[^\s]+|--[^\s=]+=\S+))*\s+push(?:\s+(?<rest>.*))?$") {
            $unquoted = Remove-QuotedText ([string]$Matches['rest'])
            $denyReason = $null
            if ($unquoted -match '(?:^|\s)(--force-with-lease|--force|-f)(?:\s|$)') {
                $denyReason = 'force push は禁止です（AGENTS.md）。'
            } elseif ($unquoted -match '(?:^|\s)(--tags|--follow-tags)(?:\s|$)' -or $unquoted -match 'refs/tags/') {
                $denyReason = 'タグの push は禁止です（AGENTS.md）。'
            } else {
                foreach ($token in ($unquoted -split '\s+')) {
                    if ([string]::IsNullOrWhiteSpace($token) -or $token.StartsWith('-')) { continue }
                    $dest = if ($token.Contains(':')) { ($token -split ':')[-1] } else { $token }
                    if ($dest -match '^(refs/heads/)?main$') {
                        $denyReason = 'main への push は禁止です（AGENTS.md）。'
                        break
                    }
                }
            }
            if ($denyReason) {
                $out = @{
                    decision = 'deny'
                    reason   = $denyReason
                } | ConvertTo-Json -Compress
                Write-Output $out
                exit 0
            }
        }

        if ($seg -match "$gitPrefix(?<opts>(?:\s+(?:-[Cc]\s+(?:""[^""]*""|'[^']*'|\S+)|-[^\s]+|--[^\s=]+=\S+))*)\s+commit(?:\s|$)") {
            $opts = [string]$Matches['opts']
            $gitDir = $null
            if ($opts -match '-C\s+(?:"([^"]+)"|''([^'']+)''|(\S+))') {
                $gitDir = if ($Matches[1]) { $Matches[1] } elseif ($Matches[2]) { $Matches[2] } else { $Matches[3] }
            }
            if (-not $gitDir -and $payload.cwd) {
                $gitDir = [string]$payload.cwd
            }
            $gitExe = if (Test-Path 'C:\Program Files\Git\cmd\git.exe') { 'C:\Program Files\Git\cmd\git.exe' } else { 'git' }
            $gitArgs = if ($gitDir) { @('-C', $gitDir, 'branch', '--show-current') } else { @('branch', '--show-current') }
            $branchLines = @(& $gitExe @gitArgs 2>$null)
            $gitExit = $LASTEXITCODE
            $branch = if ($branchLines.Count -gt 0) { [string]$branchLines[0] } else { '' }
            if ($gitExit -eq 0 -and $branch.Trim() -eq 'main') {
                $out = @{
                    decision = 'deny'
                    reason   = 'main への直接コミットは禁止です（AGENTS.md）。'
                } | ConvertTo-Json -Compress
                Write-Output $out
                exit 0
            }
        }
    }

    if ((Remove-QuotedText $cmd) -match '\b(rustup|cargo\s+install)\b') {
        $out = @{
            decision = 'deny'
            reason   = '開発ツールは PATH や ~/.cargo へ入れず toolchain/ を使います（AGENTS.md / toolchain.md）。'
        } | ConvertTo-Json -Compress
        Write-Output $out
        exit 0
    }

    '{"decision":"allow"}'
} catch {
    '{"decision":"allow"}'
}
