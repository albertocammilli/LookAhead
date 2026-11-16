# Tempo di avvio della nuova app (eseguibile ottimizzato: prima `pnpm tauri build --no-bundle`)
# su una COPIA di una cartella di dati, mai sui dati veri: dal lancio del processo all'inizio
# della pagina (`origin - start`) e da lì al primo disegno e al primo contenuto (`paints`).
# Il primo giro è a disco freddo; contano i successivi.
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\misure\misura_avvio.ps1 -Dati <cartella> [-Runs 4]
param([Parameter(Mandatory = $true)][string]$Dati, [int]$Runs = 4)
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$exe = Join-Path $repo "lookahead\target\release\lookahead-app.exe"
$s = Join-Path $env:TEMP "lookahead-misure"
New-Item -ItemType Directory -Force $s | Out-Null
# una porta e una cartella della WebView tutte sue: non disturba un'app già avviata
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9226"
$env:LOOKAHEAD_DEBUG_PORT = "9226"
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $s "webview"
Remove-Item Env:LOOKAHEAD_LEGACY_DIR -ErrorAction SilentlyContinue

function Measure-Start($name, $dir) {
    $env:LOOKAHEAD_DATA_DIR = $dir
    $start = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $p = Start-Process -FilePath $exe -PassThru
    $page = $null
    for ($i = 0; $i -lt 40 -and -not $page; $i++) {
        Start-Sleep -Milliseconds 100
        try { $page = (Invoke-RestMethod "http://127.0.0.1:9226/json" -TimeoutSec 1) | Where-Object { $_.type -eq "page" } | Select-Object -First 1 } catch {}
    }
    if (-not $page) {
        Write-Output "$name niente pagina"
        if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force }
        return
    }
    Start-Sleep -Milliseconds 2500
    $js = "JSON.stringify({origin: Math.round(performance.timeOrigin), paints: performance.getEntriesByType('paint').map(p => [p.name, Math.round(p.startTime)]), time: !!document.querySelector('.time')})"
    $out = node (Join-Path $repo "tools\guarda_app.mjs") js $js
    Write-Output "$name start=$start $out"
    Stop-Process -Id $p.Id -Force
    Start-Sleep -Milliseconds 1200
}

$copy = Join-Path $s "dati"
if (Test-Path $copy) { Remove-Item -Recurse -Force $copy }
Copy-Item -Recurse $Dati $copy
$empty = Join-Path $s "vuoti"
if (Test-Path $empty) { Remove-Item -Recurse -Force $empty }
New-Item -ItemType Directory -Force $empty | Out-Null

for ($r = 1; $r -le $Runs; $r++) { Measure-Start "dati$r" $copy }
Measure-Start "vuoto" $empty
