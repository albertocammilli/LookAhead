# Tempo di avvio della nuova app (eseguibile ottimizzato: prima `pnpm tauri build --no-bundle`)
# su una COPIA di una cartella di dati, mai sui dati veri. L'app scrive le sue tappe nel file di
# `LOOKAHEAD_AVVIO` (vedi `app/src-tauri/src/avvio.rs`); qui si stampano in millisecondi dal
# lancio, con le mediane alla fine:
#   main        il processo è partito ed esegue `run()`
#   setup       finestra e WebView create (Tauri le crea prima di `setup`)
#   core        dati aperti (in un thread, in parallelo alla pagina)
#   pagina      la WebView comincia a caricare la pagina (`performance.timeOrigin`)
#   script      parte lo script della pagina (e chiede `boot`)
#   chiesto     la richiesta di `boot` arriva al guscio
#   boot        il guscio ha risposto a `boot`
#   fcp         primo disegno con contenuto (secondo la WebView)
#   contenuto   due fotogrammi dopo `boot`: il primo contenuto è a schermo
# Il primo giro è a disco freddo; contano i successivi. Senza porta di debug: si misura l'app
# come la usa l'utente.
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\misure\misura_avvio.ps1 -Dati <cartella> [-Runs 5]
param([Parameter(Mandatory = $true)][string]$Dati, [int]$Runs = 5, [string]$Exe = "")
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $Exe) { $Exe = Join-Path $repo "lookahead\target\release\lookahead-app.exe" }
$s = Join-Path $env:TEMP "lookahead-misure"
New-Item -ItemType Directory -Force $s | Out-Null
# una cartella della WebView tutta sua: non disturba un'app già avviata
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $s "webview"
Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
# la cartella dell'app Python non si legge: l'import non c'entra con l'avvio
$env:LOOKAHEAD_LEGACY_DIR = Join-Path $s "nessuna-app-python"
$tappe = @("main", "setup", "core_fine", "pagina_origine", "script", "boot_chiesto", "boot", "fcp", "contenuto")
$nomi = @("main", "setup", "core", "pagina", "script", "chiesto", "boot", "fcp", "contenuto")

function Measure-Start($name, $dir) {
    $env:LOOKAHEAD_DATA_DIR = $dir
    $file = Join-Path $s "avvio.txt"
    Remove-Item $file -ErrorAction SilentlyContinue
    $env:LOOKAHEAD_AVVIO = $file
    $start = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $p = Start-Process -FilePath $Exe -PassThru
    for ($i = 0; $i -lt 100; $i++) {
        Start-Sleep -Milliseconds 100
        if ((Test-Path $file) -and (Select-String -Path $file -Pattern "^contenuto " -Quiet)) { break }
    }
    Start-Sleep -Milliseconds 300
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    Start-Sleep -Milliseconds 1200
    $valori = @{}
    if (Test-Path $file) {
        foreach ($riga in Get-Content $file) {
            $parti = $riga -split " "
            if ($parti.Count -eq 2 -and -not $valori.ContainsKey($parti[0])) {
                $valori[$parti[0]] = [int]([double]::Parse($parti[1], [Globalization.CultureInfo]::InvariantCulture) - $start)
            }
        }
    }
    $testo = for ($k = 0; $k -lt $tappe.Count; $k++) {
        $v = if ($valori.ContainsKey($tappe[$k])) { $valori[$tappe[$k]] } else { "-" }
        "{0} {1,5}" -f $nomi[$k], $v
    }
    $scramble = if ($valori.ContainsKey("scramble_salvato")) { "salvato" } elseif ($valori.ContainsKey("scramble_atteso")) { "atteso" } else { "pronto" }
    Write-Output ("{0,-7} {1}  scramble {2}" -f $name, ($testo -join "  "), $scramble)
    return $valori
}

$copy = Join-Path $s "dati"
if (Test-Path $copy) { Remove-Item -Recurse -Force $copy }
Copy-Item -Recurse $Dati $copy
$empty = Join-Path $s "vuoti"
if (Test-Path $empty) { Remove-Item -Recurse -Force $empty }
New-Item -ItemType Directory -Force $empty | Out-Null

$giri = @()
for ($r = 1; $r -le $Runs; $r++) {
    $out = Measure-Start "dati$r" $copy
    Write-Output $out[0]
    if ($r -gt 1) { $giri += , $out[1] }
}
$vuoto = Measure-Start "vuoto" $empty
Write-Output $vuoto[0]
if ($giri.Count) {
    $mediane = for ($k = 0; $k -lt $tappe.Count; $k++) {
        $xs = @($giri | ForEach-Object { $_[$tappe[$k]] } | Where-Object { $_ -ne $null } | Sort-Object)
        $m = if ($xs.Count) { $xs[[int][Math]::Floor(($xs.Count - 1) / 2)] } else { "-" }
        "{0} {1,5}" -f $nomi[$k], $m
    }
    Write-Output ("mediana {0}   (giri dal secondo)" -f ($mediane -join "  "))
}
