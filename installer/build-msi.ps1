# Builds the RustPinyin M1 MSI (design.md B.8, C-84 to C-88). Run from the repository root after
#   cargo build --release --workspace
#   cargo run --release -p rpy-dictc -- rime ... ; cargo run --release -p rpy-dictc -- opencc ...   (see sdlc-ci.yml)
# Requires the WiX toolset pinned in .config\dotnet-tools.json (7.0.1): dotnet tool restore.
# Signing (C-88) is optional: it runs only when RPY_SIGN_CERT_THUMBPRINT is set (a CI secret, never in the session).

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $root

$cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
$version = [regex]::Match($cargoToml, '(?m)^version = "([^"]+)"').Groups[1].Value
if (-not $version) { throw 'The workspace version was not found in Cargo.toml.' }

$binDir = Join-Path $root 'target\release'
$dataDir = Join-Path $root 'target\rpy-data'
$outDir = Join-Path $root 'target\installer'

# Every input must exist before WiX runs (no partial installer).
$required = @(
    (Join-Path $binDir 'rpy_tip.dll'),
    (Join-Path $binDir 'rpy-broker.exe'),
    (Join-Path $binDir 'rpy-ctl.exe'),
    (Join-Path $dataDir 'system.rpylex'),
    (Join-Path $dataDir 's2t.rpyconv'),
    (Join-Path $dataDir 't2s.rpyconv'),
    (Join-Path $root 'licenses\LICENSE-MIT'),
    (Join-Path $root 'licenses\LICENSE-APACHE'),
    (Join-Path $root 'licenses\NOTICE'),
    (Join-Path $root 'licenses\GPL-3.0.txt'),
    (Join-Path $root 'licenses\rime\LICENSE-LGPL-3.0'),
    (Join-Path $root 'licenses\opencc\LICENSE-APACHE-2.0'),
    (Join-Path $root 'data\sources\SOURCES.toml'),
    (Join-Path $root 'data\sources\rime-luna-pinyin\luna_pinyin.dict.yaml'),
    (Join-Path $root 'data\sources\rime-essay\essay.txt')
)
$missing = $required | Where-Object { -not (Test-Path $_) }
if ($missing) { throw "Missing installer inputs:`n$($missing -join "`n")" }

New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$msi = Join-Path $outDir "RustPinyin-$version-x64.msi"

& dotnet tool restore
if ($LASTEXITCODE -ne 0) { throw 'dotnet tool restore failed.' }

# WiX 7 asks for its licence acceptance once per machine. The project is non-commercial open source (B.9, Q-04).
# A failure here is not fatal: if acceptance is still required, `wix build` below stops with the reason.
& dotnet tool run wix -- eula accept wix7
if ($LASTEXITCODE -ne 0) { Write-Warning 'WiX EULA acceptance returned a non-zero exit code; continuing.' }

# The Util extension (the Wix4UtilCA_X64 binary used by the custom actions) is pinned to the
# same version as the toolset. WiX 4 and later resolve `-ext Name/version` only from the global extension
# cache, so the extension is added there first. `extension add` is idempotent: it succeeds at once when the
# package is already cached (a developer PC) and downloads it from NuGet otherwise (CI).
& dotnet tool run wix -- extension add -g "WixToolset.Util.wixext/7.0.1"
if ($LASTEXITCODE -ne 0) { throw 'wix extension add failed for WixToolset.Util.wixext/7.0.1.' }

& dotnet tool run wix -- build -arch x64 `
    -ext "WixToolset.Util.wixext/7.0.1" `
    -d "Version=$version" -d "BinDir=$binDir" -d "DataDir=$dataDir" -d "RepoDir=$root" `
    -o $msi (Join-Path $root 'installer\RustPinyin.wxs')
if ($LASTEXITCODE -ne 0) { throw 'wix build failed.' }

# C-88: optional signing with SHA-256 and an RFC 3161 timestamp. Skipped when no certificate is configured.
if ($env:RPY_SIGN_CERT_THUMBPRINT) {
    $timestamp = if ($env:RPY_TIMESTAMP_URL) { $env:RPY_TIMESTAMP_URL } else { 'https://timestamp.digicert.com' }
    & signtool sign /sha1 $env:RPY_SIGN_CERT_THUMBPRINT /fd SHA256 /tr $timestamp /td SHA256 $msi
    if ($LASTEXITCODE -ne 0) { throw 'signtool failed.' }
} else {
    Write-Host 'No signing certificate configured: the MSI stays unsigned (C-88).'
}

# GitHub release checksum (B.8).
$hash = (Get-FileHash -Algorithm SHA256 $msi).Hash.ToLowerInvariant()
# C-99: one LF-terminated ASCII line (Set-Content would write CRLF on Windows PowerShell).
[System.IO.File]::WriteAllText("$msi.sha256", "$hash  $(Split-Path $msi -Leaf)`n", [System.Text.Encoding]::ASCII)
Write-Host "Built $msi"
