<#
 Hex Launcher: build, sign the update and publish a GitHub release that the in-app updater picks up.
 Needs: gh (signed in), the update key (default %USERPROFILE%\.tauri\hex-launcher.key, or $env:HEX_UPDATE_KEY; never commit it).
 Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 [-Notes "what changed"] [-Draft]
 LOCAL RELEASE: only for 0.3.0, signed with the OLD key (the one in the owner's profile). From 0.3.1 on, pushing a v* tag runs?
 .github/workflows/release.yml (environment "release", signing secrets, latest.json for all platforms, SHA256SUMS, provenance); do not run this script then.
 The version comes from crates\hex-app\tauri.conf.json (and Cargo.toml [workspace.package]); bump both first.
#>
param([string]$Notes = '', [switch]$Draft)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$repo = 'HexArchy/hex-launcher'
$keyFile = if ($env:HEX_UPDATE_KEY) { $env:HEX_UPDATE_KEY } else { Join-Path $env:USERPROFILE '.tauri\hex-launcher.key' }
if (-not (Test-Path $keyFile)) { throw "update key not found: $keyFile" }
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -LiteralPath $keyFile -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
$ver = (Get-Content (Join-Path $root 'crates\hex-app\tauri.conf.json') -Raw | ConvertFrom-Json).version
# the section of CHANGELOG.md; stops before the build when the news for the update card is missing in a language
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
$section = @(& node (Join-Path $PSScriptRoot 'release-notes.mjs') $ver)
if ($LASTEXITCODE -ne 0) { throw 'CHANGELOG.md is not ready for this release, see the lines above' }
if (-not $Notes) { $Notes = $section -join "`n" }
& (Join-Path $PSScriptRoot 'build-installer.ps1')
$tgt = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$sig = Get-ChildItem -Path (Join-Path $tgt 'release\bundle\nsis') -Filter "*_${ver}_x64-setup.exe.sig" | Select-Object -First 1
if (-not $sig) { throw 'no updater signature (.sig) produced' }
$dist = Join-Path $root 'dist'
$exe = "HexLauncher-Setup-$ver.exe"
$plain = "HexLauncher-$ver-windows-x64-plain.exe"   # what the updater takes
$latest = [ordered]@{
  version  = $ver
  notes    = $Notes
  pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = [ordered]@{ 'windows-x86_64' = [ordered]@{ signature = (Get-Content -LiteralPath $sig.FullName -Raw).Trim(); url = "https://github.com/$repo/releases/download/v$ver/$plain" } }
}
[IO.File]::WriteAllText((Join-Path $dist 'latest.json'), ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding($false)))
$notesFile = Join-Path $dist 'release-notes.md'
[IO.File]::WriteAllText($notesFile, $(if ($Notes) { $Notes } else { "Hex Launcher $ver" }), (New-Object Text.UTF8Encoding($false)))
$ghArgs = @('release', 'create', "v$ver", (Join-Path $dist $exe), (Join-Path $dist $plain), (Join-Path $dist 'latest.json'), (Join-Path $dist 'SHA256SUMS.txt'), '--repo', $repo, '--title', "Hex Launcher $ver", '--notes-file', $notesFile)
if ($Draft) { $ghArgs += '--draft' }
& gh @ghArgs
if ($LASTEXITCODE -ne 0) { throw "gh release create failed ($LASTEXITCODE)" }
Write-Host "released v$ver"
