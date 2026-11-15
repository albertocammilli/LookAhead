# Avvia la nuova app in sviluppo senza toccare i dati veri: dati in una cartella di prova, la
# cartella dell'app Python sostituita da una copia, porta di debug aperta per tools/guarda_app.mjs.
#
# Si avvia da tools\prova_app.cmd (doppio clic, o dal terminale): Windows di solito non lascia
# eseguire gli script PowerShell direttamente, e il .cmd lo permette solo per questo avvio.
#
#   tools\prova_app.cmd [-Dati <cartella di prova>] [-Python <copia di %APPDATA%\LookAhead>]
#
# Senza -Dati la cartella di prova è %TEMP%\lookahead-prova.
param(
    [string]$Dati = (Join-Path $env:TEMP "lookahead-prova"),
    [string]$Python = "",
    [int]$Porta = 9223
)

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:APPDATA\npm;$env:PATH"
$env:LOOKAHEAD_DATA_DIR = $Dati
# senza una copia si indica una cartella che non esiste: i dati veri non si leggono nemmeno
$env:LOOKAHEAD_LEGACY_DIR = if ($Python) { $Python } else { Join-Path $Dati "nessuna-app-python" }
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Porta"
Set-Location (Join-Path $PSScriptRoot "..\lookahead\app")
pnpm tauri dev
