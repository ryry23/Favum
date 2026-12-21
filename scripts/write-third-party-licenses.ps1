# Writes THIRD_PARTY_LICENSES.txt from locked Windows normal and build dependencies.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot/toolchain.ps1"
if (-not (Use-PixHiveToolchain)) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'cargo is required to write third-party licenses'
    }
}

function Get-TreePackages([string]$Target) {
    $lines = & cargo tree --locked --manifest-path (Join-Path $root 'Cargo.toml') --target $Target -e normal,build --prefix none
    if ($LASTEXITCODE -ne 0) { throw "cargo tree failed for $Target" }
    $packages = [System.Collections.Generic.List[string]]::new()
    foreach ($line in $lines) {
        if ($line -match '^([A-Za-z0-9_-]+) v([0-9][^ ]*)') {
            $packages.Add("$($Matches[1]) $($Matches[2])")
        }
    }
    return $packages
}

$timer = [Diagnostics.Stopwatch]::StartNew()
function Invoke-LicenseStep([int]$Index, [int]$Total, [string]$Name, [scriptblock]$Action) {
    $stepTimer = [Diagnostics.Stopwatch]::StartNew()
    Write-Host "[$Index/$Total] $Name ..."
    try {
        $result = & $Action
    } catch {
        $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
        Write-Host "[$Index/$Total] $Name failed (${elapsed}s)"
        throw
    }
    $elapsed = [math]::Round($stepTimer.Elapsed.TotalSeconds, 2)
    Write-Host "[$Index/$Total] $Name ok (${elapsed}s)"
    return $result
}

$wanted = [System.Collections.Generic.HashSet[string]]::new()
Invoke-LicenseStep 1 3 'cargo-tree' {
    foreach ($item in @(Get-TreePackages 'x86_64-pc-windows-msvc')) { [void]$wanted.Add($item) }
    foreach ($item in @(Get-TreePackages 'x86_64-pc-windows-gnu')) { [void]$wanted.Add($item) }
    @($wanted) | Where-Object { $_ -like 'pixhive *' } | ForEach-Object { [void]$wanted.Remove($_) }
}

$metadata = Invoke-LicenseStep 2 3 'cargo-metadata' {
    $json = & cargo metadata --locked --format-version 1 --manifest-path (Join-Path $root 'Cargo.toml') | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    $json
}

$stepTimer = [Diagnostics.Stopwatch]::StartNew()
Write-Host '[3/3] write-licenses ...'

$out = [System.Collections.Generic.List[string]]::new()
$out.Add('PixHive third-party licenses')
$out.Add('')
$out.Add('PixHive itself is licensed under Apache-2.0. See LICENSE.')
$out.Add('This file lists crates linked into the Windows build, including build dependencies.')
$out.Add('Each crate keeps its own license. Dual-licensed crates may be used under any listed option.')
$out.Add('')

$omitted = [System.Collections.Generic.List[string]]::new()
foreach ($package in ($metadata.packages | Sort-Object name, version)) {
    $key = "$($package.name) $($package.version)"
    if (-not $wanted.Contains($key)) { continue }
    $dir = Split-Path $package.manifest_path -Parent
    $license = if ($package.license) { $package.license } elseif ($package.license_file) { $package.license_file } else { '(unspecified)' }
    $out.Add(('=' * 72))
    $out.Add("$($package.name) $($package.version)")
    $out.Add("License: $license")
    if ($package.authors -and $package.authors.Count -gt 0) {
        $out.Add('Authors: ' + ($package.authors -join '; '))
    }
    if ($package.repository) { $out.Add("Repository: $($package.repository)") }
    $out.Add('')

    $files = @()
    if ($package.license_file) {
        $explicit = Join-Path $dir $package.license_file
        if (Test-Path -LiteralPath $explicit) { $files += Get-Item -LiteralPath $explicit }
    }
    $files += @(Get-ChildItem -LiteralPath $dir -File | Where-Object {
        $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|UNLICENSE)(\.|$|-)'
    })
    $files = @($files | Sort-Object FullName -Unique)
    if ($files.Count -eq 0) {
        $omitted.Add("$key ($license)")
        $out.Add('The published crate did not include a license file. The SPDX expression and authors above apply. Standard license texts are at the end of this file.')
        $out.Add('')
        continue
    }
    foreach ($file in $files) {
        $out.Add("--- $($file.Name) ---")
        $text = [System.IO.File]::ReadAllText($file.FullName).TrimEnd()
        $out.Add($text)
        $out.Add('')
    }
}

if ($omitted.Count -gt 0) {
    $out.Add(('=' * 72))
    $out.Add('Standard texts for crates that omitted license files')
    $out.Add('')
    $out.Add('Crates:')
    foreach ($item in $omitted) { $out.Add("- $item") }
    $out.Add('')
    $out.Add('Apache-2.0: see LICENSE in this distribution.')
    $out.Add('')
    $out.Add('--- MIT ---')
    $out.Add(@'
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
'@)
    $out.Add('')
    $out.Add('--- BSD-3-Clause ---')
    $out.Add(@'
Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
'@)
    $out.Add('')
    $out.Add('--- Zlib ---')
    $out.Add(@'
This software is provided 'as-is', without any express or implied
warranty. In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
'@)
    $out.Add('')
}

$path = Join-Path $root 'THIRD_PARTY_LICENSES.txt'
[System.IO.File]::WriteAllLines($path, $out)
Write-Host "[3/3] write-licenses ok ($([math]::Round($stepTimer.Elapsed.TotalSeconds, 2))s)"
Write-Host "PASS: licenses ($($wanted.Count) crates); elapsed=$([math]::Round($timer.Elapsed.TotalSeconds, 1))s"
Write-Output $path
