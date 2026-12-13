<#
 Hex Launcher: build dist\HexLauncher-Setup-<version>.exe (per-machine NSIS installer, asks for administrator rights, unsigned).
 Needs: cargo on PATH, tauri-cli in target\tools (cargo install tauri-cli --root target\tools --locked).
 Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
  & (Join-Path $PSScriptRoot 'stage-ui.ps1')
  if (-not (Test-Path (Join-Path $root 'THIRD-PARTY-NOTICES.txt'))) { & (Join-Path $PSScriptRoot 'gen-notices.ps1') }
  $env:PATH = (Join-Path $root 'target\tools\bin') + ';' + $env:PATH
  # keep the build machine's user folder out of the binary (panic messages carry source paths)
  if ($env:USERPROFILE) { $env:RUSTFLAGS = "--remap-path-prefix=$($env:USERPROFILE)=~" }
  $cfgFile = Join-Path $root 'target\installer-config.json'
  [IO.File]::WriteAllText($cfgFile, '{"build":{"frontendDist":"../../target/ui-dist"}}', (New-Object Text.UTF8Encoding($false)))
  Push-Location (Join-Path $root 'crates\hex-app')
  try { & cargo tauri build --bundles nsis --config $cfgFile; if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" } } finally { Pop-Location }
  $ver = (Get-Content (Join-Path $root 'crates\hex-app\tauri.conf.json') -Raw | ConvertFrom-Json).version
  $tgt = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
  $built = Get-ChildItem -Path (Join-Path $tgt 'release\bundle\nsis') -Filter '*-setup.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $built) { throw 'no installer produced' }
  $dist = Join-Path $root 'dist'
  New-Item -ItemType Directory -Path $dist -Force | Out-Null
  $out = Join-Path $dist "HexLauncher-Setup-$ver.exe"
  Copy-Item -LiteralPath $built.FullName -Destination $out -Force
  $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $out).Hash.ToLower()
  Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -Value "$hash  HexLauncher-Setup-$ver.exe" -Encoding ascii
  Write-Host ("{0}  {1} ({2:N1} MB)" -f $hash, $out, ((Get-Item $out).Length / 1MB))
} finally { Pop-Location }
