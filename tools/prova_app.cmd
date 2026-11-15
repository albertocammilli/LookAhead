@echo off
rem Avvia la nuova app in prova senza toccare i dati veri: vedi prova_app.ps1.
rem Il criterio di esecuzione viene scavalcato solo per questo avvio, non per il PC.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0prova_app.ps1" %*
