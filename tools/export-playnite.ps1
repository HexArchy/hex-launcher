<#
 Hex Launcher: export the Playnite library to JSON (read-only).
 Copies library\*.db to a temp folder, opens the COPIES with the LiteDB.dll shipped with Playnite
 and writes a JSON export. Never touches Playnite's own files, never starts Playnite.
 Usage: powershell -NoProfile -File tools\export-playnite.ps1 [-Out export.json] [-PlayniteData path] [-PlayniteApp path]
#>
param(
  [string]$Out = (Join-Path $PSScriptRoot 'playnite-export.json'),
  [string]$PlayniteData = (Join-Path $env:APPDATA 'Playnite'),
  [string]$PlayniteApp = (Join-Path $env:LOCALAPPDATA 'Playnite')
)
$ErrorActionPreference = 'Stop'
$lib = Join-Path $PlayniteData 'library'
$dll = Join-Path $PlayniteApp 'LiteDB.dll'
if (-not (Test-Path $dll)) { throw "LiteDB.dll not found: $dll" }
if (-not (Test-Path (Join-Path $lib 'games.db'))) { throw "games.db not found in $lib" }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("hex-playnite-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  foreach ($n in 'games.db','sources.db','platforms.db') {
    $p = Join-Path $lib $n
    if (Test-Path $p) {
      # shared read: Playnite may hold the file open
      $in = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite,Delete')
      try { $o = [IO.File]::Create((Join-Path $tmp $n)); try { $in.CopyTo($o) } finally { $o.Dispose() } } finally { $in.Dispose() }
    }
  }
  Add-Type -Path $dll   # LiteDB 4.x (MSIL)

  function Open-Db([string]$file) {
    $cs = "Filename=$file;Mode=Exclusive"
    return New-Object LiteDB.LiteDatabase($cs)
  }
  function Str($v) { if ($null -eq $v -or $v.IsNull) { return $null } if ($v.IsString) { return $v.AsString } return $v.ToString() }
  function Num($v) { if ($null -eq $v -or $v.IsNull) { return 0 } try { return [int64]$v.RawValue } catch { return 0 } }
  function Bool($v) { if ($null -eq $v -or $v.IsNull) { return $false } try { return [bool]$v.AsBoolean } catch { return $false } }
  function IdStr($v) { if ($null -eq $v -or $v.IsNull) { return $null } if ($v.IsGuid) { return $v.AsGuid.ToString() } return $v.ToString() }

  $sources = @{}
  $sdb = Open-Db (Join-Path $tmp 'sources.db')
  try {
    foreach ($d in $sdb.GetCollection('Source').FindAll()) { $sources[(IdStr $d['_id'])] = (Str $d['Name']) }
  } finally { $sdb.Dispose() }

  $filesDir = Join-Path $lib 'files'
  function FilePath($rel) {
    if ([string]::IsNullOrWhiteSpace($rel)) { return $null }
    if ($rel -match '^https?://') { return $null }
    $p = Join-Path $filesDir ($rel -replace '/', '\')
    if (Test-Path -LiteralPath $p) { return $p }
    return $null
  }
  function ToUnix($v) {
    if ($null -eq $v -or $v.IsNull -or -not $v.IsDateTime) { return $null }
    $dt = $v.AsDateTime
    return [int64]([DateTimeOffset]::new($dt.ToUniversalTime())).ToUnixTimeSeconds()
  }

  $games = New-Object System.Collections.Generic.List[object]
  $gdb = Open-Db (Join-Path $tmp 'games.db')
  try {
    foreach ($d in $gdb.GetCollection('Game').FindAll()) {
      $games.Add([ordered]@{
        id          = IdStr $d['_id']
        title       = Str $d['Name']
        pluginId    = IdStr $d['PluginId']
        gameId      = Str $d['GameId']
        source      = Str $sources[(IdStr $d['SourceId'])] 
        playtimeSecs= Num $d['Playtime']
        lastPlayed  = ToUnix $d['LastActivity']
        installed   = Bool $d['IsInstalled']
        installDir  = Str $d['InstallDirectory']
        favorite    = Bool $d['Favorite']
        hidden      = Bool $d['Hidden']
        cover       = FilePath (Str $d['CoverImage'])
        background  = FilePath (Str $d['BackgroundImage'])
        icon        = FilePath (Str $d['Icon'])
      })
    }
  } finally { $gdb.Dispose() }

  $json = [ordered]@{ version = 1; exportedAt = [int64]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds()); games = $games } | ConvertTo-Json -Depth 5
  [IO.File]::WriteAllText($Out, $json, (New-Object Text.UTF8Encoding($false)))
  Write-Host "Exported $($games.Count) games -> $Out"
} finally {
  Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
