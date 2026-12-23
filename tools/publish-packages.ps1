# Publishes a released version to the package managers: the Homebrew tap (HexArchy/homebrew-tap) and winget
# (microsoft/winget-pkgs through the HexArchy fork). Run after the GitHub release vX.Y.Z is published with its
# SHA256SUMS.txt. Uses the signed-in gh CLI only (no tokens handled here).
#   pwsh tools/publish-packages.ps1 -Version 0.4.9 [-DryRun]
param(
    [Parameter(Mandatory)][string]$Version,
    [switch]$DryRun,
    [string]$Gh = $(if (Get-Command gh -ErrorAction SilentlyContinue) { 'gh' } else { "$env:USERPROFILE\.local\gh\bin\gh.exe" })
)
$ErrorActionPreference = 'Continue'   # gh writes to stderr; failures are checked by exit code
$repo = 'HexArchy/hex-launcher'
$tag = "v$Version"
$id = 'HexArchy.HexLauncher'
$dir = "manifests/h/HexArchy/HexLauncher"

function Invoke-Gh { $out = & $Gh @args; if ($LASTEXITCODE -ne 0) { throw "gh $($args -join ' ') failed" }; $out }
function Get-File($r, $path, $ref) {
    $q = if ($ref) { "?ref=$ref" } else { '' }
    $j = & $Gh api "repos/$r/contents/$path$q" 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    $o = $j | ConvertFrom-Json
    [pscustomobject]@{ sha = $o.sha; text = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String(($o.content -replace '\s', ''))) }
}
function Set-File($r, $path, $branch, $text, $sha, $msg) {
    $body = @{ message = $msg; branch = $branch; content = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($text)) }
    if ($sha) { $body.sha = $sha }
    if ($DryRun) { Write-Host "[dry] write $r/$path@$branch"; return }
    $tmp = New-TemporaryFile
    [IO.File]::WriteAllText($tmp, ($body | ConvertTo-Json -Compress), (New-Object Text.UTF8Encoding($false)))
    # the contents API sometimes answers 502 after the write went through: check before retrying
    & $Gh api -X PUT "repos/$r/contents/$path" --input $tmp *> $null
    if ($LASTEXITCODE -ne 0) {
        Start-Sleep 8
        $now = Get-File $r $path $branch
        if (-not $now -or $now.text -ne $text) { & $Gh api -X PUT "repos/$r/contents/$path" --input $tmp *> $null; if ($LASTEXITCODE -ne 0) { throw "write $path failed" } }
    }
    Remove-Item $tmp
}
function Remove-File($r, $path, $branch, $sha, $msg) {
    if ($DryRun) { Write-Host "[dry] delete $r/$path@$branch"; return }
    Invoke-Gh api -X DELETE "repos/$r/contents/$path" -f message=$msg -f branch=$branch -f sha=$sha | Out-Null
}

# ---- hashes from the release
$sums = @{}
$t = New-TemporaryFile
Invoke-Gh release download $tag --repo $repo --pattern SHA256SUMS.txt --output $t --clobber | Out-Null
Get-Content $t | ForEach-Object { if ($_ -match '^([0-9a-f]{64})\s+\*?(\S+)$') { $sums[$Matches[2]] = $Matches[1] } }
Remove-Item $t
# winget runs its installer silently and knows NSIS: it gets the plain file, not the one with the picture around it
$exe = "HexLauncher-$Version-windows-x64-plain.exe"; $arm = "HexLauncher-$Version-darwin-aarch64.dmg"; $intel = "HexLauncher-$Version-darwin-x86_64.dmg"
foreach ($n in $exe, $arm, $intel) { if (-not $sums[$n]) { throw "no sha256 for $n in SHA256SUMS.txt of $tag" } }
$date = (Invoke-Gh release view $tag --repo $repo --json publishedAt --jq .publishedAt).Substring(0, 10)

# ---- Homebrew tap
$cask = Get-File 'HexArchy/homebrew-tap' 'Casks/hex-launcher.rb' $null
$new = $cask.text -replace '(?m)^(\s*version\s+)"[^"]+"', "`$1`"$Version`"" `
    -replace '(sha256 arm:\s+)"[0-9a-f]{64}"', "`$1`"$($sums[$arm])`"" `
    -replace '(intel:\s+)"[0-9a-f]{64}"', "`$1`"$($sums[$intel])`""
if ($new -eq $cask.text) { Write-Host "tap: already $Version" }
else { Set-File 'HexArchy/homebrew-tap' 'Casks/hex-launcher.rb' 'main' $new $cask.sha "hex-launcher $Version"; Write-Host "tap: $Version" }

# ---- winget
function Convert-Manifest($text, $from) {
    $text -replace [regex]::Escape($from), $Version `
        -replace [regex]::Escape("HexLauncher-Setup-$Version.exe"), $exe `
        -replace '(?m)^(\s*InstallerSha256:\s*)\S+', "`${1}$($sums[$exe].ToUpper())" `
        -replace '(?m)^(ReleaseDate:\s*)\S+', "`${1}$date"
}
$files = @("$id.yaml", "$id.installer.yaml", "$id.locale.en-US.yaml")
if (-not $DryRun) { Invoke-Gh repo sync HexArchy/winget-pkgs --source microsoft/winget-pkgs --branch master | Out-Null }
$upstream = (& $Gh api "repos/microsoft/winget-pkgs/contents/$dir" --jq '[.[] | select(.type=="dir") | .name]' 2>$null)
$merged = if ($LASTEXITCODE -eq 0) { @($upstream | ConvertFrom-Json) } else { @() }
$prs = Invoke-Gh pr list --repo microsoft/winget-pkgs --author HexArchy --state open --json 'number,headRefName,title' | ConvertFrom-Json
$pending = $prs | Where-Object { $_.headRefName -like "$id-*" } | Select-Object -First 1

if ($merged -contains $Version -or ($pending -and $pending.headRefName -eq "$id-$Version")) { Write-Host "winget: $Version already submitted"; exit 0 }
if ($pending -and $merged.Count -eq 0) {
    # the package is not in winget yet: move the open "new package" PR to this version
    $branch = $pending.headRefName; $from = $branch.Substring($id.Length + 1)
    foreach ($f in $files) {
        $old = Get-File 'HexArchy/winget-pkgs' "$dir/$from/$f" $branch
        Set-File 'HexArchy/winget-pkgs' "$dir/$Version/$f" $branch (Convert-Manifest $old.text $from) $null "$id $Version"
        Remove-File 'HexArchy/winget-pkgs' "$dir/$from/$f" $branch $old.sha "$id $Version"
    }
    if (-not $DryRun) { Invoke-Gh pr edit $pending.number --repo microsoft/winget-pkgs --title "New package: $id version $Version" | Out-Null }
    Write-Host "winget: PR #$($pending.number) moved to $Version"
    exit 0
}
if ($merged.Count -eq 0) { throw 'winget: the package is neither in winget nor in an open PR; submit the first version by hand' }
# a new version of a package that is in winget: a branch from master with the latest merged version's files
$from = ($merged | Sort-Object { [version]$_ } | Select-Object -Last 1)
$branch = "$id-$Version"
$base = Invoke-Gh api repos/HexArchy/winget-pkgs/git/ref/heads/master --jq .object.sha
if (-not $DryRun) { Invoke-Gh api repos/HexArchy/winget-pkgs/git/refs -f ref="refs/heads/$branch" -f sha=$base | Out-Null }
foreach ($f in $files) {
    $old = Get-File 'microsoft/winget-pkgs' "$dir/$from/$f" $null
    Set-File 'HexArchy/winget-pkgs' "$dir/$Version/$f" $branch (Convert-Manifest $old.text $from) $null "$id $Version"
}
if (-not $DryRun) {
    $url = Invoke-Gh pr create --repo microsoft/winget-pkgs --head "HexArchy:$branch" --base master --title "New version: $id version $Version" --body "Automated update of $id to $Version (release https://github.com/$repo/releases/tag/$tag)."
    Write-Host "winget: $url"
}
