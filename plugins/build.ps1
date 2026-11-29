$ErrorActionPreference = "Stop"

$root = $PSScriptRoot
Push-Location $root
try {
    cargo build --release --locked
    $dist = Join-Path $root "dist"
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    Copy-Item (Join-Path $root "target\release\sonora_plugins.dll") (Join-Path $dist "sonora_plugins.dll") -Force
    Write-Host "Built: $dist\sonora_plugins.dll"
} finally {
    Pop-Location
}
