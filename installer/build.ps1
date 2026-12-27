# Builds the app and its installer: dist\VRTalk-Setup-<version>.msi
# Needs Rust and WiX 5 with its UI extension:
#   dotnet tool install --global wix --version 5.0.2
#   wix extension add --global WixToolset.UI.wixext/5.0.2
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'The app did not build. If VRTalk is open, close it and try again.' }
    New-Item -ItemType Directory -Force dist | Out-Null
    $msi = "dist\VRTalk-Setup-$version.msi"
    wix build installer\vrtalk.wxs -arch x64 -ext WixToolset.UI.wixext -d "Version=$version" -pdbtype none -o $msi
    if ($LASTEXITCODE -ne 0) { throw 'The installer did not build.' }
    Write-Host "Ready: $((Resolve-Path $msi).Path)"
} finally {
    Pop-Location
}
