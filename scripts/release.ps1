# Builds a signed release into C:\DokiLauncher\release\<version>\ for the GitHub Releases updater.
# Publishes nothing: upload the printed files to a new release of Dokiskos/sovereign-client yourself.
#   scripts/release.ps1 -Notes "What changed"
param([Parameter(Mandatory = $true)][string]$Notes)
$ErrorActionPreference = 'Stop'
$aurum = Split-Path $PSScriptRoot -Parent
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = 'C:/t/aurum' }
$key = Join-Path $env:USERPROFILE '.doki-release\update-signing.key'
if (-not (Test-Path $key)) { throw "signing key not found: $key" }

$version = (Get-Content "$aurum/app/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
# The app compares against its Cargo version; the setup and file names use tauri.conf.json's.
$cargo = (Select-String -Path "$aurum/app/src-tauri/Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if ($cargo -ne $version) { throw "version mismatch: Cargo.toml $cargo, tauri.conf.json $version" }

& "$PSScriptRoot/build-installer.ps1"

$built = Join-Path (Split-Path $aurum -Parent) "kurulum/Sovereign Client Setup $version.exe"
$out = Join-Path (Split-Path $aurum -Parent) "release/$version"
New-Item -ItemType Directory -Force $out | Out-Null
$name = "Sovereign-Client-Setup-$version.exe"
$exe = Join-Path $out $name
Copy-Item $built $exe -Force

$sha = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
Push-Location $aurum
try {
    # Signs version + file name + sha256; also checks it against app/src-tauri/update_pubkey.txt.
    $sig = cargo run -q -p aurum-app --example doki-sign -- sign $key $exe $version
    if ($LASTEXITCODE) { throw 'signing failed' }
} finally { Pop-Location }

$latest = [ordered]@{ version = $version; notes = $Notes; setup = $name; sha256 = $sha; signature = "$sig".Trim() }
$json = Join-Path $out 'latest.json'
# UTF-8 without a BOM (PowerShell 5's -Encoding utf8 writes one).
[IO.File]::WriteAllText($json, ($latest | ConvertTo-Json), (New-Object Text.UTF8Encoding $false))

"Upload these to a new (non-prerelease) release of Dokiskos/sovereign-client, tag v${version}:"
"  $exe  ({0:N1} MB)" -f ((Get-Item $exe).Length / 1MB)
"  $json"
