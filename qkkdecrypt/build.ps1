$ErrorActionPreference = "Stop"

$root = $PSScriptRoot
$venv = Join-Path $root ".venv"
$python = Join-Path $venv "Scripts\python.exe"

if (-not (Test-Path $python)) {
    python -m venv $venv
}
& $python -m pip install -r (Join-Path $root "requirements.txt")
if ($LASTEXITCODE -ne 0) { throw "pip install failed" }

& $python -m PyInstaller --noconfirm --clean --onedir --console --name qkkdecrypt `
    --distpath (Join-Path $root "dist") `
    --workpath (Join-Path $root "build") `
    --specpath (Join-Path $root "build") `
    --paths (Join-Path $root "vendor") `
    --collect-submodules src.Infrastructure `
    --collect-all ncmdump `
    --add-data "$(Join-Path $root 'vendor\assets');assets" `
    --add-data "$(Join-Path $root 'vendor\src\Infrastructure\platforms\kuwo\runtime_m');src/Infrastructure/platforms/kuwo/runtime_m" `
    --exclude-module PySide6 `
    --exclude-module numpy `
    (Join-Path $root "bridge.py")
if ($LASTEXITCODE -ne 0) { throw "PyInstaller failed" }

& (Join-Path $root "dist\qkkdecrypt\qkkdecrypt.exe") --health
