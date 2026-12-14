<#
.SYNOPSIS
  Publish a GPUI 3.x GitHub prerelease with the signed setup assets.

.DESCRIPTION
  Creates a NON-latest release (prerelease by default - the Electron 1.x line
  still polls /releases/latest) and uploads
    git-cano-<version>-setup.exe[.sig]
  from gpui/release/. Token: GH_TOKEN env, else %TEMP%\opencode\gh-token.txt,
  else the credential Git stored for github.com. The token is never echoed.
#>
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$NotesFile = '',
    [switch]$Draft,
    [switch]$MakeLatest
)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "Version must be x.y.z[-suffix] (got '$Version')" }
if ($MakeLatest) { throw 'Refusing: GPUI releases must never be marked latest (Electron 1.x polls /releases/latest).' }

$gpuiRoot = Split-Path $PSScriptRoot -Parent
$releaseDir = Join-Path $gpuiRoot 'release'
$setupName = "git-cano-$Version-setup.exe"
$setupPath = Join-Path $releaseDir $setupName
$sigPath = "$setupPath.sig"
foreach ($f in @($setupPath, $sigPath)) {
    if (-not (Test-Path $f)) { throw "Missing asset: $f (run build-win.ps1 first)" }
}
$body = if ($NotesFile) { Get-Content $NotesFile -Raw } else { "Git Cano v$Version (GPUI shell, preview).`n`nSee docs/gpui-progress.md for the Phase 8 notes." }

# --- token -------------------------------------------------------------------
$token = $env:GH_TOKEN
if (-not $token) {
    $tokenFile = Join-Path $env:TEMP 'opencode\gh-token.txt'
    if (Test-Path $tokenFile) { $token = (Get-Content $tokenFile -Raw).Trim() }
}
if (-not $token) {
    $token = "protocol=https`nhost=github.com`n" | git credential fill 2>$null |
        Where-Object { $_ -like 'password=*' } | ForEach-Object { $_.Substring(9) } | Select-Object -First 1
}
if (-not $token) { throw 'No GitHub token (GH_TOKEN / %TEMP%\opencode\gh-token.txt / git credential)' }
$headers = @{ Authorization = "Bearer $token"; Accept = 'application/vnd.github+json'; 'X-GitHub-Api-Version' = '2022-11-28' }

$tag = "v$Version"
$payload = @{
    tag_name   = $tag
    name       = $tag
    draft      = [bool]$Draft
    prerelease = -not $Draft
    body       = $body
} | ConvertTo-Json
$splat = @{
    Uri         = 'https://api.github.com/repos/Jutipong/git-cano/releases'
    Method      = 'Post'
    Headers     = $headers
    ContentType = 'application/json'
    Body        = $payload
}
Write-Host "Creating release $tag (draft=$Draft, prerelease=$(-not $Draft))..."
try {
    $release = Invoke-RestMethod @splat
}
catch {
    # Idempotent re-runs: reuse the release a failed upload left behind.
    try {
        $release = Invoke-RestMethod -Uri "https://api.github.com/repos/Jutipong/git-cano/releases/tags/$tag" -Headers $headers
        Write-Host "Release $tag already exists - uploading assets to it."
    }
    catch { throw }
}
$uploadUrl = $release.upload_url -replace '\{\?name,label\}$', ''

function Upload-Asset([string]$path) {
    $name = Split-Path $path -Leaf
    $uri = "${uploadUrl}?name=$([uri]::EscapeDataString($name))"
    $tmp = Join-Path $env:TEMP "opencode\curl-$PID.cfg"
    # curl config files treat backslash as an escape - forward slashes only.
    $slashed = $path.Replace('\', '/')
    try {
        @(
            "header = `"Authorization: Bearer $token`""
            "header = `"Accept: application/vnd.github+json`""
            "header = `"Content-Type: application/octet-stream`""
            "url = `"$uri`""
            "request = `"POST`""
            "data-binary = `"@$slashed`""
        ) | Set-Content $tmp -Encoding ascii
        $out = & curl.exe --config $tmp --fail --silent --show-error
        if ($LASTEXITCODE -ne 0) { throw "upload failed for $name" }
        Write-Host "  uploaded $name"
        return ($out | ConvertFrom-Json)
    }
    finally { Remove-Item $tmp -Force -ErrorAction SilentlyContinue }
}

Upload-Asset $setupPath | Out-Null
Upload-Asset $sigPath | Out-Null

# --- verify ------------------------------------------------------------------
$check = Invoke-RestMethod -Uri "https://api.github.com/repos/Jutipong/git-cano/releases/tags/$tag" -Headers $headers
$names = $check.assets | ForEach-Object name
Write-Host "`nRelease $tag assets:"
$names | ForEach-Object { Write-Host "  $_" }
if ($setupName -notin $names -or "$setupName.sig" -notin $names) { throw 'Asset verification failed' }
Write-Host "Published: $($check.html_url)"
