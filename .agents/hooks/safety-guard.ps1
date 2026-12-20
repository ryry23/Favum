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

    if ($cmd -match '\bgit(\.exe)?\b.*\bpush\b') {
        $out = @{
            decision = 'ask'
            reason   = 'git push はユーザーから明示的に依頼されたときだけ実行します（AGENTS.md）。'
        } | ConvertTo-Json -Compress
        Write-Output $out
        exit 0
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
