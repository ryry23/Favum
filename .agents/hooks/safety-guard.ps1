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

    # 複合コマンドを区切りで分割し、各コマンドの git サブコマンドを判定する
    $segments = $cmd -split '(?:;|&&|\|\||\r?\n)'
    foreach ($seg in $segments) {
        if ($seg -match '(?i)(?:^|\s|&)\s*[''"]?(?:[^\s''"]*[/\\])?git(?:\.exe)?[''"]?(?:\s+(?:-[Cc]\s+\S+|-[^\s]+|--[^\s=]+=\S+))*\s+tag(?:\s|$)') {
            $out = @{
                decision = 'deny'
                reason   = 'タグ作成・削除は禁止です（AGENTS.md）。'
            } | ConvertTo-Json -Compress
            Write-Output $out
            exit 0
        }

        if ($seg -match '(?i)(?:^|\s|&)\s*[''"]?(?:[^\s''"]*[/\\])?git(?:\.exe)?[''"]?(?:\s+(?:-[Cc]\s+\S+|-[^\s]+|--[^\s=]+=\S+))*\s+push(?:\s+(?<rest>.*))?$') {
            $rest = [string]$Matches['rest']
            # 引用符内を除外してオプションや refspec を判定する
            $unquoted = $rest -replace '"[^"]*"|''[^'']*''', ''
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

        if ($seg -match '(?i)(?:^|\s|&)\s*[''"]?(?:[^\s''"]*[/\\])?git(?:\.exe)?[''"]?(?<opts>(?:\s+(?:-[Cc]\s+(?:"[^"]*"|''[^'']*''|\S+)|-[^\s]+|--[^\s=]+=\S+))*)\s+commit(?:\s|$)') {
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

    if ($cmd -match '\b(rustup|cargo\s+install)\b') {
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
