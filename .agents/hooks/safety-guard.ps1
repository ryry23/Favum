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

    if ($cmd -match '\bgit(\.exe)?\b.*\btag\b') {
        $out = @{
            decision = 'deny'
            reason   = 'タグ作成・削除は禁止です（AGENTS.md）。'
        } | ConvertTo-Json -Compress
        Write-Output $out
        exit 0
    }

    if ($cmd -match '\bgit(\.exe)?\b.*\bpush\b') {
        $denyReason = $null
        if ($cmd -match '(--force-with-lease|--force|(^|\s)-f(\s|$))') {
            $denyReason = 'force push は禁止です（AGENTS.md）。'
        } elseif ($cmd -match '(--tags|--follow-tags|refs/tags/)') {
            $denyReason = 'タグの push は禁止です（AGENTS.md）。'
        } elseif ($cmd -match '(^|[\s:/])main(\s|:|$)') {
            $denyReason = 'main への push は禁止です（AGENTS.md）。'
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
