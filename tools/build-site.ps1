<#
 Hex Launcher: build the public site (GitHub Pages, https://hexarchy.github.io/hex-launcher/) into a folder of static files.

 What it does
  1. copies the landing page (site/src) to the output;
  2. stages the launcher's own interface (crates/hex-app/ui) into <out>/app as a live demo: the plain-browser mock backend
     (mock.js) becomes mock-core.js and the demo backend from site/demo answers in its place (open-source games that really
     run, inside the page); design-time files with personal data (mock-real.json, mock-local.js) are never copied;
  3. fetches the open-source games at pinned versions (git commits, or files checked by SHA-256), keeps only what they need
     to run, strips their analytics and remote fonts, and adds the art and the small launch pages from site/games.

 The desktop app is not touched. Third-party downloads are cached in site/.cache (git-ignored).
 Usage:  powershell -NoProfile -File tools\build-site.ps1 [-Out <folder>] [-Cache <folder>] [-Offline]
 Licenses of everything fetched here: site/src/credits.html (the "Games and licenses" page of the site).
#>
param(
  [string]$Out = '',
  [string]$Cache = '',
  [switch]$Offline
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$root = Split-Path $PSScriptRoot -Parent
if (-not $Out) { $Out = Join-Path $root 'site\dist' }
if (-not $Cache) { $Cache = Join-Path $root 'site\.cache' }
$Out = [IO.Path]::GetFullPath($Out); $Cache = [IO.Path]::GetFullPath($Cache)
$utf8 = New-Object Text.UTF8Encoding($false)

function Write-Step([string]$m) { Write-Host "== $m" }
function New-Dir([string]$p) { New-Item -ItemType Directory -Path $p -Force | Out-Null }

# Copies a folder tree; $Skip holds file names, $Only (when given) relative paths (prefixes) to keep.
function Copy-Tree([string]$From, [string]$To, [string[]]$Skip = @(), [string[]]$Only = @()) {
  $From = (Resolve-Path -LiteralPath $From).Path.TrimEnd('\')
  New-Dir $To
  Get-ChildItem -LiteralPath $From -Recurse -File -Force | ForEach-Object {
    $rel = $_.FullName.Substring($From.Length).TrimStart('\')
    if ($Skip -contains $_.Name) { return }
    if ($rel -match '(^|\\)\.git(\\|$)') { return }
    if ($Only.Count -and -not ($Only | Where-Object { $rel -eq $_ -or $rel.StartsWith($_ + '\') })) { return }
    $dst = Join-Path $To $rel
    New-Dir (Split-Path $dst -Parent)
    Copy-Item -LiteralPath $_.FullName -Destination $dst -Force
  }
}

function Read-Text([string]$p) { [IO.File]::ReadAllText($p, $utf8) }
function Write-Text([string]$p, [string]$s) { [IO.File]::WriteAllText($p, $s, $utf8) }

# Replaces an exact piece of a text file; fails when it is not there (a pinned version changed under us).
function Edit-Text([string]$p, [string]$old, [string]$new, [switch]$Regex) {
  $s = Read-Text $p
  if ($Regex) {
    if (-not [Text.RegularExpressions.Regex]::IsMatch($s, $old)) { throw "patch: pattern not found in ${p}: $old" }
    $s = [Text.RegularExpressions.Regex]::Replace($s, $old, $new)
  } else {
    if (-not $s.Contains($old)) { throw "patch: text not found in ${p}: $old" }
    $s = $s.Replace($old, $new)
  }
  Write-Text $p $s
}

# A git repository at an exact commit (the commit id is the integrity check).
function Get-Repo([string]$Name, [string]$Url, [string]$Commit) {
  $dir = Join-Path $Cache "git\$Name"
  if (Test-Path -LiteralPath (Join-Path $dir '.git')) {
    $have = (& git -C $dir rev-parse HEAD).Trim()
    if ($have -eq $Commit) { return $dir }
    Remove-Item -LiteralPath $dir -Recurse -Force
  }
  if ($Offline) { throw "offline: $Name is not cached" }
  New-Dir $dir
  & git -C $dir init -q
  & git -C $dir -c advice.detachedHead=false fetch -q --depth 1 $Url $Commit
  if ($LASTEXITCODE) { throw "git fetch failed: $Url $Commit" }
  & git -C $dir -c advice.detachedHead=false -c core.autocrlf=false checkout -q FETCH_HEAD
  if ($LASTEXITCODE) { throw "git checkout failed: $Name" }
  return $dir
}

# A single file checked by SHA-256.
function Get-File([string]$Name, [string]$Url, [string]$Sha256) {
  $dir = Join-Path $Cache 'files'
  New-Dir $dir
  $f = Join-Path $dir $Name
  $ok = { param($x) (Test-Path -LiteralPath $x) -and ((Get-FileHash -LiteralPath $x -Algorithm SHA256).Hash -eq $Sha256.ToUpper()) }
  if (& $ok $f) { return $f }
  if ($Offline) { throw "offline: $Name is not cached" }
  Invoke-WebRequest -Uri $Url -OutFile "$f.part" -UseBasicParsing -Headers @{ 'Accept-Encoding' = 'identity' }
  Move-Item -LiteralPath "$f.part" -Destination $f -Force
  if (-not (& $ok $f)) { $h = (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash; Remove-Item -LiteralPath $f; throw "checksum mismatch for $Name ($h)" }
  return $f
}

function Compress-Gzip([string]$From, [string]$To) {
  $in = [IO.File]::OpenRead($From)
  try {
    $out = [IO.File]::Create($To)
    try { $gz = New-Object IO.Compression.GZipStream($out, [IO.Compression.CompressionLevel]::Optimal); $in.CopyTo($gz); $gz.Dispose() } finally { $out.Dispose() }
  } finally { $in.Dispose() }
}

# ---------------------------------------------------------------------------------------------------------------------
Write-Step "output: $Out"
if (Test-Path -LiteralPath $Out) {
  # only a folder this script built (it has the .nojekyll marker) is emptied, and a git checkout's .git is never touched
  $items = @(Get-ChildItem -LiteralPath $Out -Force)
  if ($items.Count -and -not (Test-Path -LiteralPath (Join-Path $Out '.nojekyll'))) { throw "refusing to empty ${Out}: it is not a folder this script built (no .nojekyll)" }
  $items | Where-Object { $_.Name -ne '.git' } | Remove-Item -Recurse -Force
}
New-Dir $Out
New-Dir $Cache

# 1. the landing page
Write-Step 'landing page'
Copy-Tree (Join-Path $root 'site\src') $Out
Copy-Item -LiteralPath (Join-Path $root 'docs\media\social-preview.png') -Destination (Join-Path $Out 'assets\og.png')   # one file for both
# GitHub Pages: serve the files as they are (no Jekyll; folders starting with "_" stay)
Write-Text (Join-Path $Out '.nojekyll') ''

# 2. the launcher interface as the demo
Write-Step 'launcher interface (demo)'
$ui = Join-Path $root 'crates\hex-app\ui'
$app = Join-Path $Out 'app'
Copy-Tree $ui $app -Skip @('mock-real.json', 'mock-local.js')
Move-Item -LiteralPath (Join-Path $app 'mock.js') -Destination (Join-Path $app 'mock-core.js')
Copy-Tree (Join-Path $root 'site\demo') $app
# the plain-browser mock looks for optional local art next to the UI folder; the demo has none (no 404 on every start)
New-Dir (Join-Path $Out 'ui-dev')
Write-Text (Join-Path $Out 'ui-dev\mock-local.js') "// The demo has no local art (see crates/hex-app/ui/mock.js).`nexport const art = [];`n"
$index = Join-Path $app 'index.html'
Edit-Text $index '<link rel="stylesheet" href="css/theme.css">' "<link rel=`"stylesheet`" href=`"css/theme.css`">`n<link rel=`"stylesheet`" href=`"demo/demo.css`">"
Edit-Text $index '<title>Hex Launcher</title>' "<title>Hex Launcher demo</title>`n<meta name=`"robots`" content=`"noindex`">"
Edit-Text $index '<script src="js/guard.js"></script>' "<script src=`"js/guard.js`"></script>`n<script src=`"demo/boot.js`"></script>"
Edit-Text $index '<html lang="ru">' '<html lang="en">'
# the version the demo's About page and notes show: the workspace version (the release the Download button gets)
$version = ([regex]::Match((Read-Text (Join-Path $root 'Cargo.toml')), '(?m)^version\s*=\s*"([^"]+)"')).Groups[1].Value
if (-not $version) { throw 'no version in Cargo.toml' }
Edit-Text (Join-Path $app 'mock.js') '__HEX_VERSION__' $version

# The scripts the start needs, named up front: without it the browser finds them one import after another, a round trip each time
# (a third of the wait on a slow line). The launcher itself has them on its own disk and gains nothing from it.
$importRe = [regex]'(?m)^\s*(?:import|export)\s(?:[^''"();]*?\sfrom\s*)?[''"](\.[^''"]+)[''"]'   # as in tools/start-files.mjs
$starts = New-Object Collections.Generic.List[string]
function Add-Start([string]$rel) {
  if ($starts.Contains($rel)) { return }
  $starts.Add($rel)
  foreach ($m in $importRe.Matches((Read-Text (Join-Path $app $rel)))) {
    $full = [IO.Path]::GetFullPath((Join-Path (Join-Path $app (Split-Path $rel -Parent)) $m.Groups[1].Value))
    if ($full.StartsWith($app + '\')) { Add-Start $full.Substring($app.Length + 1) }
  }
}
Add-Start 'js\main.js'
Add-Start 'mock.js'
if ($starts.Count -lt 50) { throw "only $($starts.Count) scripts found for the start of the demo" }
$links = ($starts | ForEach-Object { '<link rel="modulepreload" href="' + $_.Replace('\', '/') + '">' }) -join "`n"
Edit-Text $index '</head>' "$links`n</head>"

# the demo's own words in the languages the launcher loads one by one (site/demo/demo/texts.js)
foreach ($f in Get-ChildItem (Join-Path $app 'js\lang') -Filter *.js) {
    $s = [IO.File]::ReadAllText($f.FullName)
    [IO.File]::WriteAllText($f.FullName, $s + "`nimport { demoTexts } from '../../demo/texts.js';`ndemoTexts(texts, '$($f.BaseName)');`n")
}

# "Hex on the phone": the page the launcher serves to a phone, with a link to the demo around it instead of the encrypted one
$phone = Join-Path $Out 'phone'
Copy-Tree (Join-Path $root 'crates\hex-phone\web') $phone -Skip @('link.js', 'secure.js', 'noble.js', 'LICENSE', 'README.md', 'icon.png')
Copy-Tree (Join-Path $root 'site\phone') $phone
$p = Join-Path $phone 'index.html'
Edit-Text $p '<link rel="icon" href="/icon.png">' '<meta name="robots" content="noindex">'
Edit-Text $p '<link rel="apple-touch-icon" href="/icon.png">' ''
Edit-Text $p 'href="/app.css"' 'href="app.css"'
Edit-Text $p 'src="/app.js"' 'src="app.js"'

# 3. the games
$games = Join-Path $Out 'games'
New-Dir $games
$site = Join-Path $root 'site\games'

# --- Freedoom (BSD-3-Clause data) on Dwasm (PrBoom+ / PrBoomX for WebAssembly, GPL-2.0)
Write-Step 'Freedoom on Dwasm'
$g = Join-Path $games 'freedoom'
New-Dir $g
# Dwasm v2.2.0 (commit ddf0347a4fc115b11ffb1c5710768b7c47c46698), the build its author publishes; source: https://github.com/GMH-Code/Dwasm
$dw = 'https://dwasm.m-h.org.uk'
Copy-Item -LiteralPath (Get-File 'dwasm-2.2.0-index.js' "$dw/index.js" 'e12d2b83171e92818c3b74f707d531abf57cb7a1a670923aee3a681da87491a9') -Destination (Join-Path $g 'index.js')
Copy-Item -LiteralPath (Get-File 'dwasm-2.2.0-index.wasm' "$dw/index.wasm" 'c694887087efae4f7d969da80fad89608cb9dbad5c06e2953448fa49635b2a05') -Destination (Join-Path $g 'index.wasm')
Copy-Item -LiteralPath (Get-File 'dwasm-2.2.0-index.data' "$dw/index.data" '5643fb92207c8c10721293dddd29f7b50e7c531d6d3463f278419e830f137946') -Destination (Join-Path $g 'index.data')
$fdZip = Get-File 'freedoom-0.13.0.zip' 'https://github.com/freedoom/freedoom/releases/download/v0.13.0/freedoom-0.13.0.zip' '3f9b264f3e3ce503b4fb7f6bdcb1f419d93c7b546f4df3e874dd878db9688f59'
$fdDir = Join-Path $Cache 'freedoom-0.13.0'
if (-not (Test-Path -LiteralPath (Join-Path $fdDir 'freedoom-0.13.0\freedoom1.wad'))) {
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  if (Test-Path -LiteralPath $fdDir) { Remove-Item -LiteralPath $fdDir -Recurse -Force }
  [IO.Compression.ZipFile]::ExtractToDirectory($fdZip, $fdDir)
}
$fdGz = Join-Path $Cache 'freedoom1.wad.gz'
if (-not (Test-Path -LiteralPath $fdGz)) { Compress-Gzip (Join-Path $fdDir 'freedoom-0.13.0\freedoom1.wad') $fdGz }
Copy-Item -LiteralPath $fdGz -Destination (Join-Path $g 'freedoom1.wad.gz')
foreach ($f in 'COPYING.txt', 'CREDITS.txt') { Copy-Item -LiteralPath (Join-Path $fdDir "freedoom-0.13.0\$f") -Destination (Join-Path $g "FREEDOOM-$f") }
$dwRepo = Get-Repo 'dwasm' 'https://github.com/GMH-Code/Dwasm.git' 'ddf0347a4fc115b11ffb1c5710768b7c47c46698'
Copy-Item -LiteralPath (Join-Path $dwRepo 'COPYING') -Destination (Join-Path $g 'DWASM-COPYING.txt')

# --- Hextris (GPL-3.0)
Write-Step 'Hextris'
$src = Get-Repo 'hextris' 'https://github.com/Hextris/hextris.git' '3f4847dc8fd7dab3d1c87e6324b9159d92fbd396'
$g = Join-Path $games 'hextris'
Copy-Tree $src $g -Only @('index.html', 'LICENSE.md', 'README.md', 'favicon.ico', 'images', 'js', 'style', 'vendor')
$p = Join-Path $g 'index.html'
Edit-Text $p "<link href='http://fonts.googleapis.com/css?family=Exo+2' rel='stylesheet' type='text/css'>" ''
Edit-Text $p '<script data-ad-client="ca-pub-9107422120987163" async src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"></script>' ''
Edit-Text $p '(?s)<script> \(function\(i,s,o,g,r,a,m\).*?</script>' '' -Regex
Edit-Text $p '<link rel="manifest" href="manifest.webmanifest">' ''
# tracking in the game's own scripts: Google Analytics, a remote script, a score report to a server
$js = Join-Path $g 'js'
Edit-Text (Join-Path $js 'initialization.js') "(?s)\(function\(i, s, o, g, r, a, m\) \{.*?'ga'\);\s*ga\('create'[^\n]*\n\s*ga\('send', 'pageview'\);" '' -Regex
Edit-Text (Join-Path $js 'main.js') "(?s)\(function\(\)\{\s*var script = document.createElement\('script'\);\s*script.src = 'http://hextris.io/a.js';.*?\}\)\(\)" '' -Regex
Edit-Text (Join-Path $js 'main.js') '$.get(''http://54.183.184.126/'' + String(score))' ''
# a "visited" cookie nothing reads: gone (the site sets no cookies)
Edit-Text (Join-Path $js 'view.js') 'Cookies.set("visited",true);' ''
# the licence texts of the fonts it keeps: Exo 2 (SIL OFL 1.1, google/fonts) and Font Awesome 4.1 (font SIL OFL 1.1, CSS MIT)
$ofl = Get-File 'exo2-OFL.txt' 'https://raw.githubusercontent.com/google/fonts/8445cfa2e5f80a6c91ccc1a86726761421791476/ofl/exo2/OFL.txt' '7f95a8eeecc6904ffc81cd10cc8ebc7fcee72a67922924bf45f02dff03b88127'
Copy-Item -LiteralPath $ofl -Destination (Join-Path $g 'style\fonts\Exo2-OFL.txt')
$oflBody = ((Read-Text $ofl) -split "`n", 2)[1]
Write-Text (Join-Path $g 'style\fa\LICENSE.txt') ("Font Awesome 4.1.0 by Dave Gandy, http://fontawesome.io`nThe font files (fonts/) are under the SIL Open Font License 1.1 (below); the CSS (css/) is under the MIT License.`n" + $oflBody)
# its storage keys under its own name: the site's origin is shared with the other games and every Pages site of the account
$n = 0
foreach ($f in Get-ChildItem -LiteralPath (Join-Path $g 'js') -Filter '*.js') {
  $s = Read-Text $f.FullName
  $m = [Text.RegularExpressions.Regex]::Matches($s, '(["''])(saveState|highscores)\1').Count
  if ($m) { $n += $m; Write-Text $f.FullName ([Text.RegularExpressions.Regex]::Replace($s, '(["''])(saveState|highscores)\1', '$1hextris.$2$1')) }
}
if ($n -ne 15) { throw "patch: Hextris storage keys: $n found, 15 expected" }
# the store badges in it (Google's and Apple's marks) are not shipped at all
Edit-Text $p "<a href=`"https://play.google.com/store/apps/details?id=com.hextris.hextris`" ><img id='androidBadge' src='images/android.png'/></a>" ''
Edit-Text $p "<a href =`"https://itunes.apple.com/us/app/hextris/id903769553?mt=8`"><img id='iOSBadge'  src='images/appstore.svg'/></a>" ''
Remove-Item -LiteralPath (Join-Path $g 'images\android.png'), (Join-Path $g 'images\appstore.svg')
# the share buttons and the app-store badges of the start screen lead out of the demo: hidden
Edit-Text $p '</head>' "<style>#buttonCont { display: none !important; }</style>`n</head>"
# fonts the game does not use (and whose licences the repo does not state): only Exo 2 (OFL) and Font Awesome stay
foreach ($f in 'Lovelo.otf', 'QuattrocentoSans-Regular.ttf', 'roboto.woff') { Remove-Item -LiteralPath (Join-Path $g "style\fonts\$f") }

# --- 2048 (MIT; Clear Sans font: Apache-2.0)
Write-Step '2048'
$src = Get-Repo '2048' 'https://github.com/gabrielecirulli/2048.git' '478b6ec346e3787f589e4af751378d06ded4cbbc'
$g = Join-Path $games '2048'
Copy-Tree $src $g -Only @('index.html', 'LICENSE.txt', 'README.md', 'favicon.ico', 'js', 'style', 'meta')
# Clear Sans (style/fonts) is under the Apache License 2.0, which wants its text next to the font
Copy-Item -LiteralPath (Get-File 'apache-LICENSE-2.0.txt' 'https://www.apache.org/licenses/LICENSE-2.0.txt' 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30') -Destination (Join-Path $g 'style\fonts\CLEAR-SANS-LICENSE.txt')
# the "official version" note is not true of a copy: it says where the original is
Edit-Text (Join-Path $g 'index.html') 'This site is the official version of 2048. You can play it on your phone via <a href="http://git.io/2048">http://git.io/2048.</a> All other apps or sites are derivatives or fakes, and should be used with caution.' 'This is a copy of 2048 by Gabriele Cirulli, served by the Hex Launcher demo; the original is at <a href="https://play2048.co/">play2048.co</a>.'
# its storage keys under its own name (the origin is shared, see Hextris)
Edit-Text (Join-Path $g 'js\local_storage_manager.js') '"bestScore";' '"2048.bestScore";'
Edit-Text (Join-Path $g 'js\local_storage_manager.js') '"gameState";' '"2048.gameState";'

# --- A Dark Room (MPL-2.0)
Write-Step 'A Dark Room'
$src = Get-Repo 'adarkroom' 'https://github.com/doublespeakgames/adarkroom.git' '1fada4620b6c66bd07bf15a3f1eb8223df8bc1d7'
$g = Join-Path $games 'adarkroom'
Copy-Tree $src $g -Only @('index.html', 'LICENSE.md', 'README.md', 'favicon.ico', 'audio', 'css', 'img', 'lang', 'lib', 'script')
$p = Join-Path $g 'index.html'
Edit-Text $p '(?s)<script src="https://ajax.googleapis.com/ajax/libs/jquery/1.10.1/jquery.min.js"></script>\s*<script>.*?</script>' '<script src="lib/jquery.min.js"></script>' -Regex
Edit-Text $p '(?s)<!-- Google tag \(gtag.js\) -->.*?</script>\s*<script>.*?</script>' '' -Regex
# the language comes from the address into a document.write: only a language folder's name gets through
Edit-Text $p "if(lang && lang != 'en'){" "if(lang && !/^[a-z]{2,3}(_[a-z]{2,4})?$/i.test(lang)) lang = null;`n`t`tif(lang && lang != 'en'){"
# its language choice under its own name too
Edit-Text $p 'lang = localStorage.lang;' "lang = localStorage['adarkroom.lang'];"
Edit-Text (Join-Path $g 'script\engine.js') 'localStorage.lang = lang;' "localStorage['adarkroom.lang'] = lang;"
# its save under its own name (2048 used "gameState" too: the games share this site's storage), and "restart" clears
# only that, not the storage of the whole site (the other games' saves, the demo's library)
$e = Join-Path $g 'script\engine.js'
Edit-Text $e 'localStorage.gameState' "localStorage['adarkroom.gameState']"
Edit-Text $e 'localStorage.clear();' "localStorage.removeItem('adarkroom.gameState');"
# it leaves the page's colour to the browser: white here, the demo's frame is black. Larger on a big screen. Before its own dark.css
Edit-Text $p '<link rel="stylesheet" type="text/css" href="css/main.css" />' '<style>body { background: #fff; } @media (min-width: 1500px) { body { zoom: 1.5; } }</style><link rel="stylesheet" type="text/css" href="css/main.css" />'

# --- HexGL (MIT; three sounds CC BY 3.0, two public domain)
Write-Step 'HexGL'
$src = Get-Repo 'hexgl' 'https://github.com/BKcore/HexGL.git' '6addc95a2fce3bf05f4d751823cc054c61a16d68'
$g = Join-Path $games 'hexgl'
Copy-Tree $src $g -Only @('index.html', 'launch.js', 'LICENSE', 'README.md', 'favicon.png', 'audio', 'bkcore', 'bkcore.coffee', 'css', 'geometries', 'libs', 'textures', 'textures.full', 'replays') -Skip @('cache.appcache')
$p = Join-Path $g 'index.html'
Edit-Text $p '(?s)<script type="text/javascript">\s*//analytics\s*var _gaq.*?</script>' '' -Regex
Edit-Text $p 'href="http://hexgl.bkcore.com/favicon.png"' 'href="favicon.png"'   # both icon links
# its storage keys under its own name (the origin is shared, see Hextris)
Edit-Text (Join-Path $g 'bkcore\hexgl\HexGL.js') "localStorage['score-'" "localStorage['hexgl.score-'"
Edit-Text (Join-Path $g 'bkcore\hexgl\HexGL.js') "localStorage['race-'" "localStorage['hexgl.race-'"
Edit-Text (Join-Path $g 'bkcore\hexgl\Gameplay.js') "localStorage['race-'" "localStorage['hexgl.race-'"
# libs/ also holds a saved web page of an editor and an older three.js that the game never loads: left out
foreach ($x in 'Editor.html', 'Editor_files', 'Three.r53.js') { Remove-Item -LiteralPath (Join-Path $g "libs\$x") -Recurse -Force }
# a typo upstream (JSON.Stringify) throws on a new best time before the results panel shows
Edit-Text (Join-Path $g 'bkcore\hexgl\HexGL.js') 'JSON.Stringify(' 'JSON.stringify('
# with no WebGL its start button would take the game's frame to get.webgl.org: a new tab instead
Edit-Text (Join-Path $g 'launch.js') "return window.location.href = 'http://get.webgl.org/';" "return window.open('https://get.webgl.org/', '_blank', 'noopener');"
# its menu only knew the mouse: hex.js (site/games/hexgl) adds the keyboard and a gamepad
Edit-Text $p '<script src="launch.js"></script>' '<script src="launch.js"></script><script src="hex.js"></script>'
# the 2012 Font Squirrel kit of Bebas Neue gives no licence; the same font is now under the SIL OFL 1.1 (google/fonts)
Get-ChildItem -LiteralPath (Join-Path $g 'css') -Filter 'BebasNeue-webfont.*' | Remove-Item
$bb = 'https://raw.githubusercontent.com/google/fonts/1e42f687f08eac15a39bde41db3d32198d269067/ofl/bebasneue'
Copy-Item -LiteralPath (Get-File 'bebas-BebasNeue-Regular.ttf' "$bb/BebasNeue-Regular.ttf" '08e4623805102d819f58601e46e345648846075e363b2ceb23313c2d1c83ec73') -Destination (Join-Path $g 'css\BebasNeue-Regular.ttf')
Copy-Item -LiteralPath (Get-File 'bebas-OFL.txt' "$bb/OFL.txt" '72082f6cb4d04be2ecf7cc7d9e1e7d73787f0af8a5a278a47cade70c16b78341') -Destination (Join-Path $g 'css\BebasNeue-OFL.txt')
Write-Text (Join-Path $g 'css\fonts.css') "/* Bebas Neue, (c) 2010 Dharma Type, SIL Open Font License 1.1 (BebasNeue-OFL.txt) */`n@font-face { font-family: 'BebasNeueRegular'; src: url('BebasNeue-Regular.ttf') format('truetype'); font-weight: normal; font-style: normal; }`n"

# --- Underrun (MIT; the sound generator Sonant-X: zlib)
Write-Step 'Underrun'
$src = Get-Repo 'underrun' 'https://github.com/phoboslab/underrun.git' 'f933e29152d7fc1ca61d4b3eaa8b29551d7d7a62'
$g = Join-Path $games 'underrun'
Copy-Tree $src $g -Only @('index-debug.html', 'LICENSE.md', 'README.md', 'm', 'source') -Skip @('html-template.html')
Move-Item -LiteralPath (Join-Path $g 'index-debug.html') -Destination (Join-Path $g 'index.html')
$p = Join-Path $g 'index.html'
# the picture is 16:9: it fits the window's height too; hex.js (site/games/underrun) adds a key start and stick aiming
Edit-Text $p '#c{width:100%;' '#c{position:absolute;inset:0;margin:auto;width:min(100vw,177.78vh);'
Edit-Text (Join-Path $g 'source\game.js') '(ev.clientX / c' '((ev.clientX - c.offsetLeft) / c'
Edit-Text (Join-Path $g 'source\game.js') '(ev.clientY / c' '((ev.clientY - c.offsetTop) / c'
Edit-Text $p '</body>' '<script src="hex.js"></script></body>'
Edit-Text $p '<head>' "<head>`n<meta name=`"viewport`" content=`"width=device-width,initial-scale=1`">"

# --- Radius Raid (MIT)
Write-Step 'Radius Raid'
$src = Get-Repo 'radiusraid' 'https://github.com/jackrugile/radius-raid-js13k.git' '361ab5166570cfc8a29a4fc15c9afba566117b66'
$g = Join-Path $games 'radiusraid'
Copy-Tree $src $g -Only @('index.html', 'LICENSE.md', 'README.md', 'js')
$p = Join-Path $g 'index.html'
Edit-Text $p '</body>' '<script src="hex.js"></script></body>'
Edit-Text $p '<head>' "<head>`n<meta name=`"viewport`" content=`"width=device-width,initial-scale=1`">"
$js = Join-Path $g 'js\game.js'
# a fixed 800x600 board: hex.js scales it to the window, so the mouse position is scaled back
Edit-Text $js '$.mouse.sx = $.mouse.ax - $.cOffset.left;' '$.mouse.sx = ( $.mouse.ax - $.cOffset.left ) / ( $.hexScale || 1 );'
Edit-Text $js '$.mouse.sy = $.mouse.ay - $.cOffset.top;' '$.mouse.sy = ( $.mouse.ay - $.cOffset.top ) / ( $.hexScale || 1 );'
# a browser dialog cannot be answered with a gamepad, and a link would take the game's frame to another site
Edit-Text $js "window.confirm( 'Are you sure you want to end this game and return to the menu?')" 'true'
Edit-Text $js "location.href = 'http://js13kgames.com';" "window.open( 'https://js13kgames.com' );"

# --- Space Huggers (GPL-3.0)
Write-Step 'Space Huggers'
$src = Get-Repo 'spacehuggers' 'https://github.com/KilledByAPixel/SpaceHuggers.git' 'c31a5aaa116842bed4b7385921eaef54dea9681d'
$g = Join-Path $games 'spacehuggers'
Copy-Tree $src $g -Only @('index.html', 'LICENSE', 'README.md', 'favicon.ico', 'tiles.png', 'app.js', 'appCharacters.js', 'appEffects.js', 'appLevel.js', 'appObjects.js', 'engine') -Skip @('build.bat', 'setupBuild.bat', 'build.html', 'engineDebug.js')
Remove-Item -LiteralPath (Join-Path $g 'engine\build\index.html') -ErrorAction SilentlyContinue
# the author's release settings instead of the debug ones (no watermark, no cheat keys)
Edit-Text (Join-Path $g 'index.html') 'engine/engineDebug.js' 'engine/build/engineBuild.js'

# --- ONOFF (MIT)
Write-Step 'ONOFF'
$src = Get-Repo 'onoff' 'https://github.com/starzonmyarmz/js13k-2018.git' 'cb1e2e4615af6195aeb0dade06c08738511dd3b6'
$g = Join-Path $games 'onoff'
Copy-Tree $src $g -Only @('index.html', 'LICENSE', 'README.md', 'index.js', 'styles.css', 'src')
Edit-Text (Join-Path $g 'index.html') '<meta charset="utf-8">' "<meta charset=`"utf-8`">`n  <title>ONOFF</title>`n  <meta name=`"viewport`" content=`"width=device-width,initial-scale=1`">"
# the demo's host turns the gamepad into keys (the game's own reader stops for good when no pad is there at the start)
Edit-Text (Join-Path $g 'src\keys.js') 'const pad = navigator.getGamepads()[0]' 'const pad = null'
# the level editor needs a mouse and has no way back to the menu: not in the demo
Edit-Text (Join-Path $g 'src\title.js') 'const ITEMS = [START, CONTROLS, EDITOR]' 'const ITEMS = [START, CONTROLS]'
Edit-Text (Join-Path $g 'styles.css') '[hidden] {' "#title .menu .item:nth-child(3) { display: none; }`n`n[hidden] {"

# --- Mah (MIT; tiles CC BY 4.0 / public domain, backgrounds CC BY-SA 4.0, patterns MIT, font OFL): the author's web build
Write-Step 'Mah'
$mahZip = Get-File 'mah-2.1.3-webapp.zip' 'https://github.com/ffalt/mah/releases/download/v2.1.3/webapp-mah-2_1_3.zip' '939c6b43b85a37a2ac215eb1d3f364c26f706da81c414c4cffe07a1eed5a0987'
$mahDir = Join-Path $Cache 'mah-2.1.3'
if (-not (Test-Path -LiteralPath (Join-Path $mahDir 'index.html'))) {
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  if (Test-Path -LiteralPath $mahDir) { Remove-Item -LiteralPath $mahDir -Recurse -Force }
  [IO.Compression.ZipFile]::ExtractToDirectory($mahZip, $mahDir)
}
$g = Join-Path $games 'mah'
Copy-Tree $mahDir $g
$mahSrc = Get-Repo 'mah' 'https://github.com/ffalt/mah.git' '89044b55a97b18803e9561bea1a32e088fdcea57'
Copy-Item -LiteralPath (Join-Path $mahSrc 'LICENSE') -Destination (Join-Path $g 'LICENSE.txt')
$main = @(Get-ChildItem -LiteralPath $g -Filter 'main-*.js')
if ($main.Count -ne 1) { throw 'patch: Mah has no single main script' }
# only the tile sets and backgrounds whose licence clearly allows passing them on (the author's list: assets/svg, assets/img README)
foreach ($k in 'picasso', 'modern', 'animals', 'open-fruits', 'cheshire137', 'recri2', 'classic') {
  Edit-Text $main[0].FullName ",?\{id:``$k``,type:``(SVG|PNG)``,name:``[^``]*``,license:``[a-z]+``\}" '' -Regex
  Get-ChildItem -LiteralPath (Join-Path $g 'assets\svg') -Filter "$k*" | Remove-Item
}
Get-ChildItem -LiteralPath (Join-Path $g 'assets\svg') -Filter 'kyodai*' | Remove-Item
foreach ($k in 'grass-1', 'stones-1', 'wood', 'wood-grain-1', 'space') {
  Edit-Text $main[0].FullName ",?\{img:``$k``,name:``[A-Z_]+``,license:``free``\}" '' -Regex
  Remove-Item -LiteralPath (Join-Path $g "assets\img\$k.jpg")
}
# the language the visitor picked in the demo, not only the browser's
Edit-Text $main[0].FullName 'navigator.language.split(' '(new URLSearchParams(location.search).get("lang")||navigator.language).split('

# our own files per game: the launch page / bridge, the art (cover, square tile, hero, logo, screenshots)
# the games' own pages are copies of their authors' sites: kept out of search results
foreach ($k in 'hextris', '2048', 'adarkroom', 'hexgl', 'underrun', 'radiusraid', 'spacehuggers', 'onoff', 'mah') {
  Edit-Text (Join-Path $games "$k\index.html") '(?i)<head(\s[^>]*)?>' ('$0' + "`n<meta name=`"robots`" content=`"noindex`">") -Regex
}

Write-Step 'game art and launch pages'
Copy-Tree $site $games

$n = (Get-ChildItem -LiteralPath $Out -Recurse -File).Count
$mb = [math]::Round(((Get-ChildItem -LiteralPath $Out -Recurse -File | Measure-Object Length -Sum).Sum) / 1MB, 1)
Write-Host "built $n files, $mb MB, into $Out"
