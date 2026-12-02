# Compila l'eseguibile release (Rust + Slint) e crea dist\LookAhead-Setup.exe con Inno Setup 6.
$ErrorActionPreference = "Stop"
$env:PATH += ";$env:USERPROFILE\.cargo\bin"

$root = Split-Path -Parent $PSScriptRoot
$cargoDir = Join-Path $root "lookahead"

# Recupera logo.ico dall'archivio se non presente ancora in installer\
$ico = Join-Path $PSScriptRoot "logo.ico"
$oldIco = Join-Path (Split-Path -Parent $root) "cstimerpro-archivio\build\logo.ico"
if (-not (Test-Path $ico) -and (Test-Path $oldIco)) {
    Copy-Item $oldIco $ico -Force
}

Write-Host "==> Compilazione release di lookahead-native..."
Push-Location $cargoDir
try {
    cargo build --release -p lookahead-native
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

$exe = Join-Path $cargoDir "target\release\lookahead.exe"
$exeMb = [math]::Round((Get-Item $exe).Length / 1MB, 2)
Write-Host "==> Eseguibile pronto: $exe ($exeMb MB)"

# Trova Inno Setup 6 (ISCC.exe)
$iscc = @(
    (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

if (-not $iscc) {
    throw "Inno Setup 6 (ISCC.exe) non trovato. Installalo con: winget install JRSoftware.InnoSetup"
}

Write-Host "==> Creazione installer con $iscc..."
& $iscc "/DAppVersion=0.2.4" (Join-Path $PSScriptRoot "LookAhead.iss")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$setup = Join-Path $root "dist\LookAhead-Setup.exe"
$setupMb = [math]::Round((Get-Item $setup).Length / 1MB, 2)
Write-Host "==> Installer pronto: $setup ($setupMb MB)"
