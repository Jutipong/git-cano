<#
.SYNOPSIS
  Build the signed Windows installer for the GPUI shell:
  release exe -> NSIS setup -> detached minisign signature.

.DESCRIPTION
  Outputs (gpui/release/):
    git-cano-<version>-setup.exe
    git-cano-<version>-setup.exe.sig

  The app-side updater verifies that .sig against the public key baked into
  the build (CANO_UPDATER_PUBKEY env var, read at compile time from
  <SigningDir>/minisign.pub). Generate the keypair once with:
    cargo run -p cano-app --example sign_update -- gen <SigningDir>
  (password via CANO_SIGN_PASSWORD env var).

  Honors CARGO_TARGET_DIR when set (the release exe is picked up from there).
#>
param(
    [string]$Version = '',
    [string]$SigningDir = (Join-Path $env:TEMP 'opencode\gpui-signing'),
    [switch]$SkipSign
)
$ErrorActionPreference = 'Stop'

$gpuiRoot = Split-Path $PSScriptRoot -Parent
$repoRoot = Split-Path $gpuiRoot -Parent
$releaseDir = Join-Path $gpuiRoot 'release'
$stageDir = Join-Path $releaseDir 'stage'

if (-not $Version) {
    $toml = Get-Content (Join-Path $gpuiRoot 'crates\cano-app\Cargo.toml') -Raw
    if ($toml -match '(?m)^version\s*=\s*"([^"]+)"') { $Version = $Matches[1] }
    else { throw 'Could not read version from cano-app Cargo.toml' }
}
# VIProductVersion needs 4 numeric parts; prerelease suffixes (3.0.0-beta.1) don't fit.
$versionBase = ($Version -split '-')[0]
$parts = $VersionBase -split '\.'
while ($parts.Count -lt 4) { $parts += '0' }
$version4 = ($parts | Select-Object -First 4) -join '.'

# --- signing public key -> build env ---------------------------------------
$pubkeyFile = Join-Path $SigningDir 'minisign.pub'
if (-not $SkipSign) {
    if (-not (Test-Path $pubkeyFile)) {
        throw "Signing public key not found at $pubkeyFile. Generate one first:`n  cargo run --manifest-path gpui/Cargo.toml -p cano-app --example sign_update -- gen $SigningDir"
    }
    $pubLines = Get-Content $pubkeyFile
    $pubkey = ($pubLines | Where-Object { $_ -match '^[A-Za-z0-9+/=]+$' } | Select-Object -First 1)
    if (-not $pubkey) { throw "No base64 key line in $pubkeyFile" }
    $env:CANO_UPDATER_PUBKEY = $pubkey.Trim()
    Write-Host "Updater public key: $($env:CANO_UPDATER_PUBKEY)"
}

# --- release build ----------------------------------------------------------
Write-Host "Building cano-app $Version (release)..."
& cargo build --release -j 4 --manifest-path (Join-Path $gpuiRoot 'Cargo.toml') -p cano-app
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $gpuiRoot 'target' }
$builtExe = Join-Path $targetDir 'release\git-cano.exe'
if (-not (Test-Path $builtExe)) { throw "Built exe not found: $builtExe" }

New-Item -ItemType Directory $stageDir -Force | Out-Null
Copy-Item $builtExe (Join-Path $stageDir 'git-cano.exe') -Force

# --- NSIS -------------------------------------------------------------------
$makensisCmd = Get-Command makensis -ErrorAction SilentlyContinue
$makensis = if ($makensisCmd) { $makensisCmd.Source } else { $null }
if (-not $makensis) {
    foreach ($candidate in @(
        "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
        "$env:LOCALAPPDATA\Programs\NSIS\makensis.exe",
        "$env:ProgramFiles\NSIS\makensis.exe"
    )) {
        if (Test-Path $candidate) { $makensis = $candidate; break }
    }
}
if (-not $makensis) { throw 'makensis not found (install NSIS: winget install --id NSIS.NSIS -e)' }

$setupName = "git-cano-$Version-setup.exe"
$setupPath = Join-Path $releaseDir $setupName
$iconPath = Join-Path $repoRoot 'build\icons\cano.ico'
Write-Host "Running NSIS -> $setupPath"
& $makensis /NOCD "/DAPP_VERSION=$Version" "/DAPP_VERSION4=$version4" `
    "/DSTAGE_DIR=$stageDir" "/DOUTFILE_PATH=$setupPath" "/DICON_PATH=$iconPath" `
    (Join-Path $gpuiRoot 'packaging\git-cano.nsi')
if ($LASTEXITCODE -ne 0) { throw 'makensis failed' }

# --- sign -------------------------------------------------------------------
if (-not $SkipSign) {
    $keyFile = Join-Path $SigningDir 'minisign.key'
    if (-not (Test-Path $keyFile)) { throw "Signing key not found: $keyFile" }
    if (-not $env:CANO_SIGN_PASSWORD) {
        $pwFile = Join-Path $SigningDir 'sign-password.txt'
        if (Test-Path $pwFile) { $env:CANO_SIGN_PASSWORD = (Get-Content $pwFile -Raw).Trim() }
    }
    if (-not $env:CANO_SIGN_PASSWORD) { throw 'Set CANO_SIGN_PASSWORD (or keep sign-password.txt next to the key)' }
    $exampleExe = Join-Path $targetDir 'debug\examples\sign_update.exe'
    if (-not (Test-Path $exampleExe)) {
        & cargo build -j 4 --manifest-path (Join-Path $gpuiRoot 'Cargo.toml') -p cano-app --example sign_update
        if ($LASTEXITCODE -ne 0) { throw 'sign_update example build failed' }
    }
    $sigPath = "$setupPath.sig"
    & $exampleExe sign $keyFile $setupPath $sigPath
    if ($LASTEXITCODE -ne 0) { throw 'signing failed' }
    Write-Host "Signature: $sigPath"
}

$hash = (Get-FileHash $setupPath -Algorithm SHA256).Hash
Write-Host "`nDone:"
Write-Host "  $setupPath"
Write-Host "  SHA256 $hash"
