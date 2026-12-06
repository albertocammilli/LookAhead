# Look Ahead — regole per Claude

Timer per speedcubing (nato come clone di csTimer). Si sta riscrivendo in Rust: il lavoro di adesso
è l'**app nativa** (Rust + Slint) in `lookahead/native`. Windows 11, branch `riscrittura-rust`.

## Dove sta cosa

| File | Cosa contiene | Quando leggerlo |
|---|---|---|
| `CLAUDE.md` (questo) | regole valide per ogni lavoro, comandi | sempre |
| `docs/STATO.md` | dove siamo, prossimi passi in ordine, verifiche mancanti, domande aperte | all'inizio di ogni lavoro nuovo |
| `docs/ARCHITETTURA.md` | mappa del codice, regole del core, Stackmat, insidie di Slint, app Python | quando tocchi una parte che non conosci |
| `lookahead/DESIGN.md` | regole dell'interfaccia (aspetto, misure, colori, movimento, grafici) | prima di ogni lavoro sull'interfaccia |
| `lookahead/mobile/README.md` | app Android: stack deciso (Kotlin, Compose, M3 Expressive, UniFFI), da dove attingere, comandi | prima di ogni lavoro sull'app per telefono |
| `.claude/skills/` | skill di Emil Kowalski (design, animazioni, `break-ui`...) | lavori sull'interfaccia |

Quando chiudi un pezzo di lavoro aggiorna `docs/STATO.md` (togli ciò che è fatto, aggiungi ciò
che resta). Una regola nuova sul codice va in `ARCHITETTURA.md`, una sull'aspetto in `DESIGN.md`,
una sul modo di lavorare qui. Niente note datate in cima ai file: la regola va nella sua sezione.

## Le tre app e quale è il riferimento

- **`lookahead/native/`** (Slint): la nuova app. Si lavora qui.
- **`lookahead/app/`** (Tauri + Svelte): riferimento per schermata principale e impostazioni
  finché la nativa non ha tutto; poi si toglie. Non ci si aggiungono funzioni.
- **`cstimerpro/` + `main.py`** (Python, PyQt6): riferimento di comportamento e dell'aspetto del
  suo Profilo (nella nativa le Statistiche). **Non si corregge e non si toglie**; i suoi bug noti
  sono requisiti della nuova app.

A quale app somiglia ogni schermata della nativa:
- **schermata principale e impostazioni:** l'app Tauri fin nei dettagli, con sopra i ridisegni
  del 18 novembre (`DESIGN.md`); carattere del tempo ed etichette PB come l'app Python;
- **Statistiche** (il Profilo dell'app Python): l'app Python (`docs/ui-attuale/`), senza la
  pagina Riepilogo (da ripensare);
- **Profilo** della persona: il bozzetto del 20 novembre (`DESIGN.md`, "Profilo");
- **grafico grande:** il bozzetto "Session trends – improved" (`DESIGN.md`);
- **schermate non ancora portate:** si chiede all'utente, altrimenti l'app Tauri dove esiste.
- Sempre ammessi: sfocatura delle superfici semitrasparenti (preferita), animazioni, piccoli
  ritocchi che tolgono affollamento. Mai stravolgere la disposizione.

## Regole di lavoro

- **Lingua:** interfaccia, commenti, documenti e messaggi di commit in italiano con gli accenti
  veri (è, più, perché), mai apostrofi al posto degli accenti.
- **Git:** si committa solo quando l'utente lo chiede. Branch `riscrittura-rust`.
- **Rilasci:** il tag è `vX.Y.Z`, sempre tre numeri, uguale a `version` in `lookahead/Cargo.toml`
  (e ai due numeri in `installer/`). Cargo non accetta un quarto numero: una `v0.2.5.1` si compila
  come 0.2.5 e chi ha la 0.2.5 non la vede. Anche una correzione piccola sale di un numero (0.2.6).
- **Mai aprire finestre o fotografare lo schermo mentre l'utente usa il PC.** Le schermate della
  nativa si fanno senza finestra (`LOOKAHEAD_FOTO`, sotto); le misure a schermo solo quando lo
  dice l'utente.
- **Ogni schermata nuova o cambiata si guarda** con una schermata senza finestra, a più misure e
  scale, oltre ai test.
- **Dati veri intoccabili:** nei test e nelle prove `APPDATA` / `LOOKAHEAD_DATA_DIR` puntano a
  una cartella temporanea o a una copia.
- **Testi lunghi con apostrofi** (italiano): mai dentro un heredoc della shell, si rompe; usare lo
  strumento di scrittura o uno script Python su file.
- **Testi dell'interfaccia:** in `lookahead/app/src/lib/i18n.ts` (italiano e inglese, stessa
  chiave), poi `tools/i18n_nativa.py` rigenera `native/src/i18n.rs` (mai modificarlo a mano). I
  pochi testi solo della nativa stanno in `native/src/testi.rs` o `impostazioni::testo`.
- **File generati, mai a mano:** `native/src/i18n.rs`, `native/ui/simboli.slint`,
  `native/ui/icone_wca.slint` (`tools/icone_wca_slint.py`),
  `native/ui/icone.slint`, `native/ui/immagini.slint`, `lookahead/golden/*.json`,
  `crates/la-core/assets/settings.json`, `cstimerpro/assets/algsets/*.json`,
  `mobile/app/src/main/java/app/lookahead/timer/ui/theme/Color.kt` (`mobile/tools/genera_colori.mjs`),
  `mobile/app/src/main/res/drawable/ic_evento_*.xml` (`mobile/tools/icone_eventi.py`),
  `mobile/app/src/main/res/mipmap-*/ic_launcher*` (`mobile/tools/icona_app.py`, dal logo del PC),
  `mobile/app/src/main/res/raw/avvio.webp` e `drawable-nodpi/logo_avvio.png`
  (`mobile/animazione-avvio/`).
- **Licenza di Slint** (royalty-free 2.0): il widget `AboutSlint` in Impostazioni → Informazioni
  non si toglie, gli avvisi di licenza di Slint non si toccano; al rilascio il marchio "Made with
  Slint" sulla pagina di download. Il codice di Look Ahead resta MIT.
- **Thread dell'interfaccia sempre libero durante la solve:** niente animazioni né ridisegni
  pesanti tra la pressione della barra e la fine della solve; un ridisegno lento ritarda lo stop.
- **Il mouse non ridisegna mai un grafico** (segni sotto il mouse = elementi sopra l'immagine).
- Nel core: tempi come `Val` (tempo, DNF o niente), penalità `Penalty`, date in millisecondi
  interi, niente `f64` per i tempi; fuso, lingua, "adesso" e numeri casuali sempre parametri.
- Nel dubbio su un comportamento: com'è nell'app Python, poi nell'app Tauri, poi si chiede.

## Comandi

`cargo` sta in `%USERPROFILE%\.cargo\bin`, `pnpm` in `%APPDATA%\npm` (nelle shell già aperte vanno
aggiunti al `PATH`; `pnpm` da PowerShell, non da Git Bash). Il comando `python` non funziona: `py`.

| Cosa | Comando |
|---|---|
| Test di tutto il workspace (da `lookahead/`) | `cargo test --workspace` |
| Test della nativa / dello stato dell'app | `cargo test -p lookahead-native`, `cargo test -p la-app` |
| Compilare la nativa senza toccare l'eseguibile in uso | `CARGO_TARGET_DIR=lookahead/target-agenti cargo build -p lookahead-native` |
| App Tauri (da `lookahead/app`) | `pnpm check`, `pnpm tauri dev`, `pnpm tauri build` |
| App Python | `py main.py`; test `py -m unittest discover -s tests` con `CSTIMERPRO_LANGUAGE=it` |
| Prototipo Slint (da `lookahead/prototipo-slint`) | `CARGO_TARGET_DIR=../target-agenti cargo build` |
| Core per il telefono (da `lookahead/`) | `CARGO_TARGET_DIR=target-agenti cargo test -p la-mobile` |
| App Android (da `lookahead/mobile`, `JAVA_HOME` = `jbr` di Android Studio) | `.\gradlew assembleDebug testDebugUnitTest`; con l'emulatore acceso `connectedDebugAndroidTest` |

`la-scramble`, `la-puzzles` e `la-stackmat` si compilano ottimizzati anche in debug (`Cargo.toml`
della radice, l'unico con i profili). Dopo una compilazione l'antivirus controlla l'eseguibile:
le misure di avvio fatte subito vengono a caso.

### Schermate della nativa senza finestra

`LOOKAHEAD_FOTO=<png>` lancia la nativa senza aprire finestre e salva la schermata. Con:
- `LOOKAHEAD_FOTO_MISURA=1280x800`, `LOOKAHEAD_FOTO_SCALA=1.25` (fa da monitor);
- `LOOKAHEAD_FOTO_SOLVE=<ms>`: prima una solve con i tasti veri della finestra;
- `LOOKAHEAD_FOTO_PASSI=tasto:f;evento:sq1;scheda:spazio;grafico;impostazioni:theme;clic:x,y;...`
  (elenco completo in `native/src/foto.rs`).

Sempre con `LOOKAHEAD_DATA_DIR` su una copia dei dati. Per confrontare con l'app Python:
`2000x1125` a scala 1,25 contro `docs/ui-attuale/` (rigenerate con `tools/schermate.py`).

### Provare le app sui dati di prova

- Nativa: `target-agenti\debug\lookahead.exe` con `LOOKAHEAD_DATA_DIR=<copia>`.
- Tauri: `tools\prova_app.cmd [-Dati <cartella>] [-Python <copia dei dati Python>]`, poi
  `node tools/guarda_app.mjs foto|js|tasto|clic|scrivi|misura|ricarica` per guardarla e pilotarla
  senza usare mouse e tastiera. In sviluppo `window.app` è lo stato dell'interfaccia.
- Misure: `tools/misure/` (`misura_schermo.ps1` avvio a schermo, `misura_avvio.ps1` tappe
  dell'avvio con `LOOKAHEAD_AVVIO=<file>`); app Python: `tools/misura_python.py`.

## Parità con l'app Python (dati d'oro)

- `tools/esporta_dati_oro.py [blocco ...]` scrive `lookahead/golden/*.json` con ingressi e
  risultati dell'app Python (semi fissi: rilanciato dà file identici); un modulo per blocco in
  `tools/dati_oro/`. I test `lookahead/crates/*/tests/golden_*.rs` li confrontano.
- `analisi`, `progressi` e `intuizioni` usano l'ora locale: si esportano solo con il fuso
  dell'Italia; i test usano `chrono_tz::Europe::Rome`. Le estrazioni casuali si registrano con
  `tools/dati_oro/casuale.py` e si ripetono con `la_puzzles::rng::ReplayRng`.
- Ogni modulo portato aggiunge i suoi dati d'oro. Dove la nuova app è diversa apposta, il test lo
  dice in un commento e `ARCHITETTURA.md` lo elenca.
- **Prova al contrario** dopo ogni blocco: `tools/prova_al_contrario.py <blocco>` applica gli
  errori di `tools/mutazioni/*.json` e controlla che i test falliscano. Mentre gira modifica i
  sorgenti: non compilare né provare altro nello stesso momento. Un errore che passa = manca uno
  scenario nell'esportatore.
- Sui dati veri dell'utente (esportati fuori dal progetto): `tools/esporta_dati_oro.py veri`,
  poi `cargo test -p la-store --test golden_import -- --ignored`.
