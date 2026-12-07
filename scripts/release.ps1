<#
.SYNOPSIS
    Builds the portable release zip and prints its SHA-256 hashes.

.DESCRIPTION
    Runs `npx tauri build --no-bundle` (an optimized exe with the front end
    built in, no installer), then zips ScreenGlance.exe with the README,
    LICENSE and DISCLAIMER into release\ScreenGlance-<version>-win-x64.zip.
    The hashes are printed as a Markdown table for the release notes.

.PARAMETER SkipBuild
    Zip the exe that's already built instead of building again.
#>
param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$conf = (Get-Content src-tauri\tauri.conf.json -Raw | ConvertFrom-Json).version
if ($version -ne $conf) {
    throw "package.json says $version but tauri.conf.json says $conf"
}
$name = "ScreenGlance-$version-win-x64"
Write-Host "Building $name"

if (-not $SkipBuild) {
    # The CLI writes progress to stderr, which Windows PowerShell turns into
    # errors when output is redirected; judge it by its exit code instead.
    $ErrorActionPreference = 'Continue'
    npx tauri build --no-bundle
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($code -ne 0) { throw "tauri build failed ($code)" }
}

$exe = Join-Path $root 'src-tauri\target\release\screenglance.exe'
if (-not (Test-Path $exe)) { throw "No release exe at $exe" }

$out = Join-Path $root 'release'
$stage = Join-Path $out $name
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item $exe (Join-Path $stage 'ScreenGlance.exe')
foreach ($file in 'README.md', 'LICENSE', 'DISCLAIMER.md') {
    Copy-Item (Join-Path $root $file) $stage
}

$zip = Join-Path $out "$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip

$zipHash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
$exeHash = (Get-FileHash (Join-Path $stage 'ScreenGlance.exe') -Algorithm SHA256).Hash.ToLower()
$size = '{0:N1} MB' -f ((Get-Item $zip).Length / 1MB)

Write-Host ""
Write-Host "Built $zip ($size)"
Write-Host ""
Write-Host "| File | SHA-256 |"
Write-Host "|---|---|"
Write-Host "| ``$name.zip`` | ``$zipHash`` |"
Write-Host "| ``ScreenGlance.exe`` (inside the zip) | ``$exeHash`` |"
