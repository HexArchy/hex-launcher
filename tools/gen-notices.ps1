<#
 Hex Launcher: generate THIRD-PARTY-NOTICES.txt from the licences of every crate that ends up in the Windows, macOS and
 Linux builds (cargo tree, normal dependencies of hex-app: one file ships everywhere) plus the components downloaded on demand.
 Needs cargo on PATH and a populated cargo registry (run `cargo build` once). Usage:
   powershell -NoProfile -ExecutionPolicy Bypass -File tools\gen-notices.ps1 [-Out THIRD-PARTY-NOTICES.txt]
#>
param([string]$Out = (Join-Path (Split-Path $PSScriptRoot -Parent) 'THIRD-PARTY-NOTICES.txt'))
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
  # the crates that ship: "name vX.Y.Z|licence"
  $tree = foreach ($target in 'x86_64-pc-windows-msvc', 'aarch64-apple-darwin', 'x86_64-apple-darwin', 'x86_64-unknown-linux-gnu') {
    & cargo tree --locked -e normal --target $target -p hex-app --prefix none --format '{p}|{l}' 2>$null
    if ($LASTEXITCODE -ne 0) { throw "cargo tree failed for $target" }
  }
  $shipped = @{}
  foreach ($line in $tree) {
    $l = ($line -replace '\s*\(\*\)\s*$', '')
    if ($l -match '^(?<n>[^ ]+) v(?<v>[^ ]+)(?: \([^)]*\))?\|(?<lic>.*)$') {
      $shipped["$($Matches.n) $($Matches.v)"] = $Matches.lic.Trim()
    }
  }
  $metaJson = & cargo metadata --format-version 1 --locked 2>$null | Out-String
  $meta = $metaJson | ConvertFrom-Json
  $pkgs = @{}
  foreach ($p in $meta.packages) { $pkgs["$($p.name) $($p.version)"] = $p }

  $rows = New-Object System.Collections.Generic.List[object]
  $texts = @{}   # hash -> @{ text; crates }
  foreach ($key in ($shipped.Keys | Sort-Object)) {
    $p = $pkgs[$key]
    if ($null -eq $p) { continue }
    if ($null -eq $p.source) { continue }   # our own workspace crates
    $lic = if ($p.license) { $p.license } elseif ($shipped[$key]) { $shipped[$key] } else { 'see repository' }
    $rows.Add([pscustomobject]@{ Name = $p.name; Version = $p.version; License = $lic; Repo = $p.repository }) | Out-Null
    $dir = Split-Path $p.manifest_path -Parent
    $files = Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|UNLICENSE)([-_. ].*)?$' }
    foreach ($f in $files) {
      $t = ([IO.File]::ReadAllText($f.FullName) -replace "`r`n", "`n").Trim()
      if ($t.Length -lt 40) { continue }
      $h = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($t))).Replace('-', '')
      if (-not $texts.ContainsKey($h)) { $texts[$h] = @{ text = $t; crates = New-Object System.Collections.Generic.List[string] } }
      $label = "$($p.name) $($p.version)"
      if (-not $texts[$h].crates.Contains($label)) { $texts[$h].crates.Add($label) | Out-Null }
    }
  }

  $sb = New-Object System.Text.StringBuilder
  [void]$sb.AppendLine('THIRD-PARTY NOTICES - Hex Launcher')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Hex Launcher is built from the open-source components listed below. Their licences are reproduced in part 3.')
  [void]$sb.AppendLine('Launcher logos are from Simple Icons v16.40.0 (https://simpleicons.org, CC0 1.0); they only name each store, and the')
  [void]$sb.AppendLine('trademarks belong to their owners. Game pictures it shows are fetched on your PC from the')
  [void]$sb.AppendLine('image servers of the stores you already use (or taken from your own launchers) and stay on your PC.')
  [void]$sb.AppendLine('Facts about games are fetched on your PC and are not part of this package: Wikidata (CC0 1.0), Wikipedia (CC BY-SA 4.0),')
  [void]$sb.AppendLine('PCGamingWiki (CC BY-NC-SA 3.0). Hex Launcher is not affiliated with Valve or any other store.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('The Microsoft Edge WebView2 runtime is not part of this package; it is a Windows component installed by Microsoft.')
  [void]$sb.AppendLine('Only if it does not start on a PC, Hex Launcher offers to download Microsoft''s "WebView2 Runtime (Fixed Version)" 159.0.4402.55')
  [void]$sb.AppendLine('from Microsoft''s server (checked against a fixed SHA-256), under the Microsoft Software License Terms for that runtime.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('=== 1. Optional components (downloaded only when you ask for them) ===')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Hex Launcher can, only when you ask for it, download "Real-ESRGAN ncnn Vulkan" v0.2.5.0 from')
  [void]$sb.AppendLine('https://github.com/xinntao/Real-ESRGAN (a ~45 MB file, checked against a fixed SHA-256 before use) and run it on your own')
  [void]$sb.AppendLine('graphics card to enlarge low-resolution background pictures. It is not included in the installer.')
  [void]$sb.AppendLine('The package carries its own licence files (ncnn and the Vulkan port); Real-ESRGAN itself is under the BSD 3-Clause licence:')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('BSD 3-Clause License')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Copyright (c) 2021, Xintao Wang')
  [void]$sb.AppendLine('All rights reserved.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.')
  [void]$sb.AppendLine('2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.')
  [void]$sb.AppendLine('3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('butler 15.32.0 (https://github.com/itchio/butler, MIT licence, Copyright (c) 2018 Leaf Corcoran and Amos Wenger, https://itch.io)')
  [void]$sb.AppendLine('is itch.io''s own tool. Hex Launcher downloads it from itch.io when you sign in to itch.io, checks it against a fixed SHA-256 and')
  [void]$sb.AppendLine('runs it unchanged. It is not included in the installer.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('noble-curves 2.5.2, noble-ciphers 2.5.0, noble-hashes 2.5.1 (https://paulmillr.com/noble/, MIT licence) are part of the phone page:')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine(([IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\crates\hex-phone\web\vendor\LICENSE')) -replace "`r", '').Trim())
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('AreWeAntiCheatYet (https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet, MIT licence): on Linux Hex Launcher names games whose anti-cheat')
  [void]$sb.AppendLine('blocks them, from a shortened copy of this community list of 3 December 2026 (app numbers, status, month of the last change).')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('MIT License')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Copyright (c) 2021 Starz0r, Curve')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Permission is hereby granted, free of charge, to any person obtaining a copy')
  [void]$sb.AppendLine('of this software and associated documentation files (the "Software"), to deal')
  [void]$sb.AppendLine('in the Software without restriction, including without limitation the rights')
  [void]$sb.AppendLine('to use, copy, modify, merge, publish, distribute, sublicense, and/or sell')
  [void]$sb.AppendLine('copies of the Software, and to permit persons to whom the Software is')
  [void]$sb.AppendLine('furnished to do so, subject to the following conditions:')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('The above copyright notice and this permission notice shall be included in all')
  [void]$sb.AppendLine('copies or substantial portions of the Software.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR')
  [void]$sb.AppendLine('IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,')
  [void]$sb.AppendLine('FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE')
  [void]$sb.AppendLine('AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER')
  [void]$sb.AppendLine('LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,')
  [void]$sb.AppendLine('OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE')
  [void]$sb.AppendLine('SOFTWARE.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine("=== 2. Rust crates in the Windows, macOS and Linux builds ($($rows.Count)) ===")
  [void]$sb.AppendLine('')
  foreach ($r in $rows) {
    $repo = if ($r.Repo) { $r.Repo } else { 'https://crates.io/crates/' + $r.Name }
    [void]$sb.AppendLine(("{0} {1} | {2} | {3}" -f $r.Name, $r.Version, $r.License, $repo))
  }
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('Crates under the MPL-2.0 are used unmodified; their source is available at the addresses above and on https://crates.io.')
  [void]$sb.AppendLine('Where a crate offers a choice ("MIT OR Apache-2.0"), Hex Launcher uses it under either licence.')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('=== 3. Licence texts (as shipped with the crates) ===')
  foreach ($h in ($texts.Keys | Sort-Object { $texts[$_].crates[0] })) {
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('-----------------------------------------------------------------------------')
    [void]$sb.AppendLine('Applies to: ' + (($texts[$h].crates | Sort-Object) -join ', '))
    [void]$sb.AppendLine('-----------------------------------------------------------------------------')
    [void]$sb.AppendLine($texts[$h].text)
  }
  [IO.File]::WriteAllText($Out, $sb.ToString(), (New-Object Text.UTF8Encoding($false)))
  Write-Host ("crates: {0}, distinct licence texts: {1}, file: {2} ({3} KB)" -f $rows.Count, $texts.Count, $Out, [int]((Get-Item $Out).Length / 1024))
} finally { Pop-Location }
