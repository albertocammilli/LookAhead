# LookAhead

[![Made with Slint](https://img.shields.io/badge/Made%20with-Slint-1d1d1d?style=flat&logo=Slint&logoColor=2379F4)](https://slint.dev)

Timer nativo per speedcubing scritto in **Rust** e **Slint**, progettato per essere veloce all'avvio e reattivo durante ogni solve.

![Schermata principale di LookAhead](docs/screenshots/timer.png)

| | |
|---|---|
| ![Andamento della sessione](docs/screenshots/grafico.png)<br>**Andamento della sessione** — grafico interattivo, medie mobili, tendenza e distribuzione | ![Statistiche](docs/screenshots/statistiche.png)<br>**Statistiche** — progressione nel tempo, distribuzione per anno e dettaglio per periodo |
| ![Confronto tra periodi](docs/screenshots/confronto.png)<br>**Confronto tra periodi** — distribuzioni sovrapposte e soglie sub-X | ![Profilo personale](docs/screenshots/profilo.png)<br>**Profilo personale** — record in vetrina in 3D, attività annuale, streak, obiettivi e algoritmi |
| ![Algorithm trainer](docs/screenshots/trainer.png)<br>**Algorithm trainer** — tempi per caso, scarto dalla media e anteprima dell'ultimo strato | ![Riproduzione 3D](docs/screenshots/riproduzione.png)<br>**Riproduzione 3D** — ricostruzione animata mossa per mossa con TPS e velocità regolabile |
| ![Modalità gara](docs/screenshots/gara.png)<br>**Modalità gara** — simulazione di turni WCA con BPA/WPA, obiettivo e riserve | ![Impostazioni e temi](docs/screenshots/impostazioni.png)<br>**Impostazioni** — temi, tavolozze personalizzabili, sfondo, Stackmat e scala dell'interfaccia |

**Sito e download: [lookahead-timer.pages.dev](https://lookahead-timer.pages.dev/it/)**

## Download (Windows)

Scarica l'installatore dalla sezione **Releases** di GitHub:

- [**Scarica LookAhead-Setup.exe (ultima versione)**](https://github.com/albertocammilli/LookAhead/releases/latest/download/LookAhead-Setup.exe)
- [Checksum SHA-256 (`LookAhead-Setup.exe.sha256`)](https://github.com/albertocammilli/LookAhead/releases/latest/download/LookAhead-Setup.exe.sha256)
- [Tutte le release](https://github.com/albertocammilli/LookAhead/releases)

Requisiti: Windows 10/11 a 64 bit.  
L'installatore installa LookAhead in `%LOCALAPPDATA%\Programs\LookAhead` senza richiedere permessi di amministratore. I dati locali vengono salvati in `%APPDATA%\it.lookahead.app` e non vengono mai toccati durante aggiornamenti o disinstallazione.

## Download (Android)

- [**Scarica LookAhead.apk (ultima versione)**](https://github.com/albertocammilli/LookAhead/releases/latest/download/LookAhead.apk)
- [Checksum SHA-256 (`LookAhead.apk.sha256`)](https://github.com/albertocammilli/LookAhead/releases/latest/download/LookAhead.apk.sha256)

Requisiti: Android 7.0 o successivo. L'app non è sul Play Store: Android chiede di permettere l'installazione dal browser, poi gli aggiornamenti si installano dall'app.

## Caratteristiche principali

- **Timer reattivo**: avvio da tastiera con ispezione WCA, inserimento manuale dei tempi e supporto **Stackmat** (inclusi timer MoYu) tramite ingresso audio.
- **Scramble WCA e anteprima 2D/3D**: generatori random-state (stile TNoodle) per 3×3, 2×2, Pyraminx, Skewb, Square-1 e Clock, random-move per 4×4–7×7 e Megaminx, più eventi non WCA.
- **Statistiche e grafici**: medie mobili (mo3, ao5, ao12, ao100 e personalizzate), record personali con storico, grafico della sessione, confronto tra sessioni, ricerca avanzata (es. `pb ao5`, penalità, commenti), annulla/ripeti e riproduzione 3D animata delle ricostruzioni.
- **Il tuo spazio, Profilo e Obiettivi**: griglia dell'attività giornaliera, serie (streak), obiettivi misurabili e profilo personale con record in vetrina esportabile in PNG.
- **Algorithm trainer e modalità gara**: allenamento per set di casi (OLL, PLL, COLL, ZBLS, ZBLL e Winter Variation; CLL, EG, TCLL e LS del 2×2; L4E del Pyraminx; OLL e PLL del Megaminx; NS dello Skewb) e simulazione di turni WCA con cutoff, limiti di tempo, BPA/WPA, riserve ed esportazione del foglio in PNG/PDF.
- **Import, backup e sincronizzazione**: import da csTimer, backup locali e sincronizzazione dell'account nel cloud (Supabase).
- **Personalizzazione**: temi chiari e scuri, colori, immagine di sfondo e scala dell'interfaccia applicata in tempo reale.

## Compilazione dal codice sorgente

Prerequisiti:

- [Rust](https://www.rust-lang.org/) (toolchain stable, edition 2024)
- [Inno Setup 6](https://jrsoftware.org/isinfo.php) (solo per generare l'installatore Windows)

Comandi principali:

```powershell
# Esegue tutti i test del workspace
cd lookahead
cargo test --workspace

# Compila l'eseguibile release (lookahead\target\release\lookahead.exe)
cargo build --release -p lookahead-native
```

Per generare l'installatore in `dist\LookAhead-Setup.exe`:

```powershell
powershell -ExecutionPolicy Bypass -File installer\build_setup.ps1
```

## Licenze e crediti

- **LookAhead**: codice sorgente rilasciato con licenza MIT.
- **Interfaccia**: [Made with Slint](https://slint.dev) (licenza Slint Royalty-Free 2.0).
- **Icone WCA**: licenza MIT ([LICENSE-icone-wca.txt](lookahead/native/LICENSE-icone-wca.txt)).
- **Set di algoritmi** (COLL, ZBLS, ZBLL, WV, EG): derivati da Alg-Trainer di Tao Yu (licenza MIT).
