# Builds the app, then the setup with the app exe embedded, into <repo>/kurulum/.
$ErrorActionPreference = 'Stop'
$aurum = Split-Path $PSScriptRoot -Parent
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = 'C:/t/aurum' }
$version = (Get-Content "$aurum/app/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version

Push-Location "$aurum/app"
try { npm run tauri build -- --no-bundle; if ($LASTEXITCODE) { throw 'uygulama derlenemedi' } } finally { Pop-Location }

$env:DOKI_PAYLOAD = "$env:CARGO_TARGET_DIR/release/aurum-app.exe"
Push-Location "$aurum/setup"
try { npm run build; if ($LASTEXITCODE) { throw 'setup arayüzü derlenemedi' } } finally { Pop-Location }
Push-Location $aurum
try { cargo build --release -p doki-setup --features custom-protocol; if ($LASTEXITCODE) { throw 'setup derlenemedi' } } finally { Pop-Location }

$out = Join-Path (Split-Path $aurum -Parent) 'kurulum'
New-Item -ItemType Directory -Force $out | Out-Null
$dest = "$out/Sovereign Client Setup $version.exe"
Copy-Item "$env:CARGO_TARGET_DIR/release/doki-setup.exe" $dest -Force
"{0}  ({1:N1} MB)" -f $dest, ((Get-Item $dest).Length / 1MB)
