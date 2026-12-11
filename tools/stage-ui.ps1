<#
 Hex Launcher: copy the UI into target\ui-dist for the installer, WITHOUT the design-time files that hold personal data
 (mock-real.json is a dump of a real library, mock-local.js points at art on the developer's disk).
 Usage: powershell -NoProfile -File tools\stage-ui.ps1
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$src = Join-Path $root 'crates\hex-app\ui'
$dst = Join-Path $root 'target\ui-dist'
if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Recurse -Force }
New-Item -ItemType Directory -Path $dst | Out-Null
$skip = @('mock-real.json', 'mock-local.js')
Get-ChildItem -LiteralPath $src -Recurse -File | Where-Object { $skip -notcontains $_.Name } | ForEach-Object {
  $rel = $_.FullName.Substring($src.Length).TrimStart('\')
  $to = Join-Path $dst $rel
  New-Item -ItemType Directory -Path (Split-Path $to -Parent) -Force | Out-Null
  Copy-Item -LiteralPath $_.FullName -Destination $to
}
Write-Host ("staged {0} files into {1}" -f (Get-ChildItem -LiteralPath $dst -Recurse -File).Count, $dst)
