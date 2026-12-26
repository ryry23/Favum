# Generate the exact text embedded by include_str! before compiling Favum.
param([switch]$Check)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot/toolchain.ps1"
Use-FavumToolchain | Out-Null
# Local builds use GNU and release CI uses MSVC. Keep one reproducible notice for both.
$targets = 'x86_64-pc-windows-msvc','x86_64-pc-windows-gnu'
$platforms = foreach ($target in $targets) { '--filter-platform'; $target }
$treeTargets = foreach ($target in $targets) { '--target'; $target }
$manifest = Join-Path $root 'Cargo.toml'
$tree = cargo tree --locked --manifest-path $manifest @treeTargets -e normal --prefix none
if ($LASTEXITCODE) { throw 'cargo tree failed' }
$wanted = @{}
foreach ($line in $tree) {
    if (!$line.Trim()) { continue }
    if ($line -notmatch '^(\S+) v(\S+)') { throw "Unexpected cargo tree entry: $line" }
    $wanted["$($Matches[1]) $($Matches[2])"] = $true
}
$metadata = cargo metadata --locked --manifest-path $manifest --format-version 1 @platforms | ConvertFrom-Json
if ($LASTEXITCODE -or !$metadata) { throw 'cargo metadata failed' }

function Read-Notice($path) {
    $text = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false,$true))
    return ($text -replace '\r\n?', "`n" -replace '(?m)[ \t]+$', '').Trim()
}

# Number complete texts by exact content, including all upstream attributions.
$texts = [Collections.Generic.List[string]]::new()
function Add-Text([string]$text) {
    if (!$text.Trim()) { throw "Empty license or notice for $key" }
    $index = $texts.IndexOf($text)
    if ($index -lt 0) {
        $index = $texts.Count
        $texts.Add($text)
    }
    return "#$($index + 1)"
}

$apache = Read-Notice (Join-Path $root 'LICENSE')
if ($apache -notmatch '(?s)^(.*?END OF TERMS AND CONDITIONS)\b') { throw 'Incomplete Favum LICENSE' }
# Reuse only the license terms (without Favum's appendix) for reviewed Apache-2.0-only fallbacks.
$apacheTerms = $Matches[1].Trim()
$main = Add-Text $apache
$apacheFallback = Add-Text $apacheTerms
$rows = [Collections.Generic.List[string]]::new()
# Reviewed exceptions declaring Apache-2.0 without a separate Apache license file.
$apacheOnly = @(
    'accesskit 0.24.1', 'accesskit_consumer 0.38.0', 'accesskit_windows 0.34.0',
    'lofty 0.26.0', 'lofty_attr 0.14.0', 'profiling-procmacros 1.0.18', 'ogg_pager 0.8.0', 'lyon_geom 1.0.20', 'lyon_path 1.0.19',
    'profiling 1.0.18', 'svg_fmt 0.4.5', 'dunce 1.0.5'
)
$patterns = @{
    'MIT' = 'permission\s+is\s+hereby\s+granted'
    'BSD-2-Clause' = 'redistribution\s+and\s+use'
    'BSD-3-Clause' = 'redistribution\s+and\s+use'
    'Unicode-3.0' = 'UNICODE LICENSE V3'
    'Zlib' = 'origin\s+of\s+this\s+software'
    'Apache-2.0' = 'Apache License'
}
function Select-Terms([string]$expression) {
    # Recognize the conjunctions in Cargo.lock explicitly. Never flatten unknown groups.
    if ($expression -eq '(MIT OR Apache-2.0) AND Unicode-3.0') { return 'MIT','Unicode-3.0' }
    if ($expression -eq 'BSD-3-Clause AND MIT') { return 'BSD-3-Clause','MIT' }
    if ($expression -notmatch '^[\w.-]+(?:(?: OR |/)[\w.-]+)*$') { throw "Review $key license: $expression" }
    $options = $expression -split ' OR |/'
    if ($key -in $apacheOnly -and 'Apache-2.0' -in $options) { return 'Apache-2.0' }
    foreach ($id in 'BSD-3-Clause','MIT','Apache-2.0','Unicode-3.0','BSD-2-Clause','Zlib') {
        if ($id -in $options) { return $id }
    }
    throw "Unsupported license for $key ($expression)"
}

$packages = @{}
foreach ($p in $metadata.packages) {
    $key = "$($p.name) $($p.version)"
    if (!$wanted.ContainsKey($key)) { continue }
    if ($packages.ContainsKey($key)) { throw "Ambiguous source: $key" }
    $packages[$key] = $p
}
if (!$wanted.Count -or $packages.Count -ne $wanted.Count) { throw 'Incomplete Cargo dependency metadata' }
$keys = [string[]]$packages.Keys
[array]::Sort($keys, [StringComparer]::Ordinal)
foreach ($key in $keys) {
    $p = $packages[$key]
    if ($p.id -in $metadata.workspace_members) { continue }
    $dir = Split-Path $p.manifest_path -Parent
    $files = @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(LICEN[CS]E|COPYING|NOTICE)([.-]|$)' | Sort-Object Name)
    $terms = @(Select-Terms $p.license)
    $refs = @()
    $credit = ''
    foreach ($id in $terms) {
        if ($key -in $apacheOnly -and $id -eq 'Apache-2.0') {
            $refs += $apacheFallback
            $credit = 'Authors: ' + ($p.authors -join ', ')
            continue
        }
        $body = $null
        if ($key -eq 'alloc-stdlib 0.2.4' -and $id -eq 'BSD-3-Clause') {
            # Both packages are from dropbox/rust-alloc-no-stdlib. Only the root ships LICENSE.
            $parent = $packages['alloc-no-stdlib 2.0.4']
            if (!$parent -or $parent.repository -ne $p.repository) { throw 'Review alloc-stdlib license' }
            $body = Read-Notice (Join-Path (Split-Path $parent.manifest_path) 'LICENSE')
        } elseif ($key -in 'taffy 0.16.1','seahash 4.1.0' -and $id -eq 'MIT') {
            # Neither crate ships LICENSE. Use MIT terms without inventing copyright holders.
            $body = Read-Notice "$PSScriptRoot/licenses/MIT.txt"
            if ($key -eq 'taffy 0.16.1') {
                # https://github.com/DioxusLabs/taffy/blob/d0ab9cf7344d702d2d24774d31e5237bde989c14/LICENSE
                $credit = "Copyright (c) 2018 Visly Inc.`nCopyright (c) 2026 Taffy Authors"
            } else {
                $credit = 'Authors: ' + ($p.authors -join ', ')
            }
        } else {
            foreach ($file in $files) {
                if ($file.Name -match '^NOTICE|THIRD-PARTY') { continue }
                if ($file.Name -eq 'COPYING' -and $files.Count -gt 1) { continue }
                $candidate = Read-Notice $file.FullName
                if ($candidate -match $patterns[$id] -and ($id -ne 'MIT' -or $candidate -notmatch '^UNICODE LICENSE')) {
                    $body = $candidate
                    break
                }
            }
        }
        if (!$body -or $body -notmatch $patterns[$id] -or $body.Length -lt 500) { throw "Missing $id text for $key" }
        # Keep MIT headers verbatim with each crate and share only identical grant/remainder.
        if ($id -eq 'MIT' -and $body -cmatch '(?s)^(.{1,400}?)\n(Permission is hereby granted,.*)$' -and $Matches[1] -notmatch '----') {
            $credit = $Matches[1].Trim()
            $body = $Matches[2]
        }
        $refs += Add-Text $body
    }
    foreach ($file in $files) {
        if ($file.Name -match '^NOTICE|THIRD-PARTY' -or ($file.Name -eq 'COPYING' -and $files.Count -gt 1)) {
            $refs += Add-Text (Read-Notice $file.FullName)
        }
    }
    $rows.Add("$key [$($terms -join ' AND ')] $($refs -join ', ')")
    if ($credit) { $rows.Add('  ' + ($credit -replace "`n(?=.)", "`n  ")) }
}
$out = @('Favum Third-Party Licenses', '', "Favum | Copyright 2026 ryry23 | Apache-2.0 $main",
    "Windows x64 normal dependencies (MSVC and GNU combined). Numbers refer to license texts and notices below.",
    'For alternative licenses the selected option is shown.', '') + $rows.ToArray()
for ($i = 0; $i -lt $texts.Count; $i++) {
    $out += '', "--- #$($i + 1) ---", $texts[$i]
}
$content = ($out -join "`n") + "`n"
$path = Join-Path $root 'THIRD_PARTY_LICENSES.txt'
if (!(Test-Path $path) -or [IO.File]::ReadAllText($path).Replace("`r`n","`n") -cne $content) {
    if ($Check) { throw 'Stale THIRD_PARTY_LICENSES.txt. Run scripts/write-third-party-licenses.ps1' }
    [IO.File]::WriteAllText($path, $content, [Text.UTF8Encoding]::new($false))
}
Write-Host "PASS: $($texts.Count) distinct license texts and notices"
