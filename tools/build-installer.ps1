<#
 Hex Launcher for Windows, two files in dist\, both for all users (Windows asks for administrator rights) and unsigned:
   HexLauncher-Setup-<version>.exe              what people download: crates\hex-setup with the NSIS installer inside
   HexLauncher-<version>-windows-x64-plain.exe  the NSIS installer itself: the updater, winget and scripts use it
 Needs: cargo on PATH, tauri-cli in target\tools (cargo install tauri-cli --version "2.13.1" --root target\tools --locked).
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
  $tgt = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
  # the picture of an update goes into the NSIS installer (crates\hex-app\installer\hooks.nsh looks for it here)
  $setup = Join-Path $tgt 'release\hex-setup.exe'
  $env:HEX_SETUP_PAYLOAD = ''; $env:HEX_SETUP_INSTALLED_BYTES = ''
  & cargo build --release --locked -p hex-setup; if ($LASTEXITCODE -ne 0) { throw "hex-setup failed ($LASTEXITCODE)" }
  New-Item -ItemType Directory -Path (Join-Path $root 'target\installer') -Force | Out-Null
  Copy-Item -LiteralPath $setup -Destination (Join-Path $root 'target\installer\hex-setup-view.exe') -Force
  Push-Location (Join-Path $root 'crates\hex-app')
  try { & cargo tauri build --bundles nsis --config $cfgFile; if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" } } finally { Pop-Location }
  $ver = (Get-Content (Join-Path $root 'crates\hex-app\tauri.conf.json') -Raw | ConvertFrom-Json).version
  $built = Get-ChildItem -Path (Join-Path $tgt 'release\bundle\nsis') -Filter '*-setup.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $built) { throw 'no installer produced' }
  $dist = Join-Path $root 'dist'
  New-Item -ItemType Directory -Path $dist -Force | Out-Null
  $plain = Join-Path $dist "HexLauncher-$ver-windows-x64-plain.exe"
  Copy-Item -LiteralPath $built.FullName -Destination $plain -Force
  # now the setup people see, with exactly that file inside
  $env:HEX_SETUP_PAYLOAD = $plain
  $env:HEX_SETUP_INSTALLED_BYTES = (Get-Item (Join-Path $tgt 'release\hex-launcher.exe')).Length
  try { & cargo build --release --locked -p hex-setup; if ($LASTEXITCODE -ne 0) { throw "hex-setup failed ($LASTEXITCODE)" } }
  finally { $env:HEX_SETUP_PAYLOAD = ''; $env:HEX_SETUP_INSTALLED_BYTES = '' }
  $out = Join-Path $dist "HexLauncher-Setup-$ver.exe"
  Copy-Item -LiteralPath $setup -Destination $out -Force
  $sums = foreach ($f in $out, $plain) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $f).Hash.ToLower()
    Write-Host ("{0}  {1} ({2:N1} MB)" -f $hash, $f, ((Get-Item $f).Length / 1MB))
    "$hash  $(Split-Path $f -Leaf)"
  }
  Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -Value $sums -Encoding ascii
} finally { Pop-Location }
