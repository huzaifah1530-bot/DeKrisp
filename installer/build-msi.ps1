# Builds the unsigned DeKrisp MSI: release build -> WiX -> dist\DeKrisp-<version>.msi
# Needs: Rust (as for the app), and the WiX Toolset v5 (dotnet tool install --global wix --version 5.0.2)
# plus its UI extension (wix extension add -g WixToolset.UI.wixext/5.0.2).
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$app = Join-Path $root 'app'
$assets = Join-Path $app 'assets'
$dist = Join-Path $root 'dist'
$env:PATH += ";$env:USERPROFILE\.dotnet\tools"

$version = (Select-String -Path (Join-Path $app 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
"DeKrisp version $version"

if (-not $SkipBuild) {
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $app 'build.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
}
$exe = Join-Path $app 'target\release\dekrisp.exe'
if (-not (Test-Path $exe)) { throw "missing $exe" }

# The icons and the app icon are Discord's artwork and are not committed; the installer needs them to look right.
$need = @('app-icon.ico', 'app-icon.png') + @('Microphone', 'Home', 'Settings', 'CircleInformation', 'PanelOpen', 'PanelClosed', 'ChevronSmallDown' | ForEach-Object { "icons\$_.svg" })
$missing = $need | Where-Object { -not (Test-Path (Join-Path $assets $_)) }
if ($missing) { throw "missing asset files in $assets : $($missing -join ', ')" }

New-Item -ItemType Directory -Force $dist | Out-Null
$msi = Join-Path $dist "DeKrisp-$version.msi"
wix build (Join-Path $PSScriptRoot 'Package.wxs') `
    -ext WixToolset.UI.wixext `
    -arch x64 `
    -d "Version=$version" `
    -d "BuildDir=$(Join-Path $app 'target\release')" `
    -d "AssetsDir=$assets" `
    -d "InstallerDir=$PSScriptRoot" `
    -o $msi
if ($LASTEXITCODE -ne 0) { throw 'wix build failed' }
"{0}  ({1:N1} MB)" -f $msi, ((Get-Item $msi).Length / 1MB)
