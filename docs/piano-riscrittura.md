# Look Ahead — piano di riscrittura

Stato al 15 novembre 2026: piano approvato, **fase 0 completata**, **fase 1 completata** (tutta
la logica senza interfaccia è in Rust e coincide con l'app Python) e **fase 3 cominciata**: la
nuova app ha database, impostazioni, timer con la barra, inserimento manuale, scramble di ogni
evento, sessioni, lista, statistiche, penalità, annulla e import dei dati dell'app Python. Tutto
sul branch `riscrittura-rust`; l'app Python non è stata modificata. Per continuare: punto 11,
"Da dove riprendere".

## 1. Decisioni prese

| Tema | Scelta | Perché |
|---|---|---|
| Core | **Rust**, in una libreria senza interfaccia | Avvio e calcoli veloci anche su hardware lento; lo stesso codice gira su PC e Android |
| GUI | **Tauri 2 + Svelte 5 + TypeScript** | Svelte è compilato (niente virtual DOM), Tauri usa la WebView2 già presente su Windows 11; le skill di Emil Kowalski sono scritte per interfacce web |
| Android | **Tauri Android**, dopo il PC | Stesso core e stessa base di interfaccia; il progetto Android generato si apre e si compila con Android Studio; la skill `mobile-native` è fatta proprio per questo caso |
| Dati | **SQLite in locale + Supabase** | L'app funziona tutta offline; il cloud è una copia sincronizzata |
| Account | **Facoltativo** | Senza login tutto resta in locale; accedendo si attiva la sincronizzazione |
| Bug attuali | **Corretti solo nella nuova app** | L'app Python resta com'è e diventa il riferimento di comportamento |

## 2. Da dove si parte

- App attuale: Python 3.14 + PyQt6 + numpy. 6.700 righe di logica senza interfaccia, 16.800 di
  interfaccia, 6.100 di test. I 307 test passano tutti (verificato oggi, 42 s).
- La logica è già separata da Qt (`stats.py`, `analysis.py`, `progress.py`, `competition.py`,
  `cases.py`, `stackmat.py`, `puzzles/`, `scramblers/`): è la parte che si porta in Rust quasi
  uno a uno. L'interfaccia invece si riscrive, non si traduce.
- Dati reali di riferimento: 15 sessioni, 7.660 solve, 10 eventi, `sessions.json` da 511 KB,
  89 impostazioni salvate su 152 disponibili, 9,6 MB di tabelle dei risolutori.
- Schermate dell'interfaccia vera in `docs/ui-attuale/` (catturate su una copia dei dati con
  `tools/schermate.py`). I due file in `docs/ui-previews/` sono vecchi bozzetti, non l'app.

### Limiti del modello dati attuale che la sincronizzazione non regge

1. Una solve non ha un identificativo: è una lista `[tempo, penalità, scramble, data, commento]`
   riconosciuta dalla posizione. Due dispositivi non possono dire "questa è la stessa solve".
2. Eliminare una solve la toglie dal file: un altro dispositivo non saprebbe che è stata eliminata.
3. Ogni salvataggio riscrive l'intera sessione (centinaia di KB per una solve in più).
4. Impostazioni del dispositivo (scala, microfono dello Stackmat, percorso dell'immagine di sfondo)
   e preferenze personali stanno nello stesso file.

## 3. Architettura

```
lookahead/
  crates/
    la-core/       tempi, penalità, statistiche, analisi, obiettivi, gara, ricerca, annulla
    la-puzzles/    modelli, geometria, notazione, casi dell'Algorithm trainer
    la-scramble/   scrambler di tutti gli eventi e dei casi
    la-stackmat/   decoder del segnale (senza audio: riceve campioni)
    la-store/      SQLite, migrazioni, import dei dati vecchi, backup
    la-sync/       accesso a Supabase e sincronizzazione
  app/
    src-tauri/     guscio Tauri: comandi, audio, aggiornamenti, portachiavi
    src/           interfaccia Svelte (desktop e telefono)
  supabase/        migrazioni SQL, politiche, test
```

Regole che tengono veloce l'app:

- **Il tempo si misura sugli eventi, non sul disegno.** Partenza e stop usano il timestamp
  dell'evento tastiera o tocco; le cifre a schermo si aggiornano a parte. Un ridisegno lento non
  allunga più il tempo (oggi è un vincolo scritto in `CLAUDE.md`).
- **Statistiche incrementali** come adesso (`append` / `update` / `remove` ricalcolano solo le
  finestre toccate), ma in Rust e su colonne compatte.
- **Liste virtualizzate**: a schermo esistono solo le righe visibili, anche con 100.000 solve.
- **Lavoro pesante fuori dall'interfaccia**: scramble, analisi del Profilo, decoder Stackmat e
  sincronizzazione girano in thread Rust; all'interfaccia arrivano solo risultati pronti.
- **Grafici**: la decimazione (M4) si fa in Rust, l'interfaccia disegna pochi punti su canvas.

Obiettivi misurabili, da verificare su un PC lento prima di ogni rilascio (prima colonna: la base di confronto):

| Misura | App Python oggi | Obiettivo |
|---|---|---|
| Avvio fino al primo disegno | 1,20 s | meno di 1 s su un PC lento |
| Memoria a riposo | 279 MB in 4 processi | meno di 150 MB |
| Dopo una solve | 20,8 ms con 4.100 solve nella sessione | meno di 5 ms con 100.000 |
| Installer | 27 MB | meno di 15 MB |

I valori dell'app Python sono mediane misurate il 15 novembre 2026 su questo PC (che non è lento)
con `tools/misura_python.py`, a disco già caldo. La finestra vuota della nuova app occupa 39 MB nel
processo principale, senza contare i processi della WebView: il confronto vero si fa a parità di
funzioni e contando tutti i processi.

## 4. Fasi

Le fasi 1 e 2 procedono in parallelo: non dipendono l'una dall'altra.

### Fase 0 — Preparazione
- Installare Rust (rustup), i Build Tools di Visual Studio, pnpm. Oggi su questo PC mancano
  `rustc`, `cargo`, `pnpm`, `gh` e la CLI di Supabase; Node e Python 3.14 ci sono.
- Installare nel progetto le skill di Emil Kowalski che servono (`npx skills@latest add
  emilkowalski/skills`, licenza MIT): `emil-design-eng`, `apple-design`, `prototype`, `break-ui`,
  `pick-ui-library`, `animate`, `review-animations`, `gestures`, `mobile-native`, `learn-taste`.
- Stessa repository, nuova cartella `lookahead/`: l'app Python resta eseguibile fino alla fine.
- Misurare l'app Python (avvio, memoria, tempo dopo una solve) per avere il confronto.
- **Fatto quando:** `cargo test` e `pnpm tauri dev` aprono una finestra vuota.
- **Esito:** fatto. Rust 1.100, Build Tools 2022, pnpm 12 e le 10 skill installati; `cargo test
  --workspace` e `pnpm check` passano; la finestra mostra nome e versione letti da `la-core`.
  Restano da installare più avanti la CLI di Supabase (fase 4) e Android Studio (fase 6).

### Fase 1 — Core in Rust
Ordine: `timefmt` → `stats` → `model` → `search`, `undo` → `analysis`, `progress`, `insights`
→ `competition`, `recon` → `puzzles` → `scramblers` → `cases` → `stackmat`.

- **Parità garantita da dati d'oro.** Uno script Python esporta in JSON ingressi e risultati di
  ogni funzione (medie, PB, obiettivi, frasi del Riepilogo, pacchetti Stackmat da registrazioni
  vere); i test Rust devono dare gli stessi valori. I test Python senza interfaccia diventano
  test Rust.
- Scrambler: prima di portare a mano il two-phase e lo Square-1, valutare le librerie Rust
  esistenti (per esempio il risolutore di cubing.js). Licenza, qualità degli scramble e velocità
  sono da verificare; in ogni caso restano le regole TNoodle/WCA di oggi e gli scramble del
  trainer che non sono mai l'algoritmo al contrario.
- **Fatto quando:** tutti i dati d'oro coincidono e uno scramble 3x3 esce in media sotto 50 ms.
- **Avanzamento** (aggiornare a ogni modulo):

  | Modulo | Stato | Verifica |
  |---|---|---|
  | `value` (millisecondi, penalità, valore) | fatto | test propri |
  | `timefmt` | fatto | 3.684 casi d'oro: formati, arrotondamenti, percentuali, lettura dei tempi |
  | `stats` | fatto | 54 sessioni e 78.000 medie d'oro, 120 finestre, 360 modifiche una alla volta, classifica dei PB |
  | `events`, `model`, `undo` | fatto | nomi predefiniti, 240 operazioni sull'elenco delle sessioni in italiano e inglese |
  | `search` | fatto | 464 ricerche lette, 116 ricerche su tre sessioni (anche con la classifica comune) |
  | file dell'app Python e csTimer (`la-store`) | fatto | 24 documenti buoni e rovinati, 12 export, più i dati veri: 15.320 solve dell'app e 28.388 importate da csTimer |
  | `analysis` | fatto | statistiche descrittive, tendenze, istogrammi, ora locale con i cambi d'ora, record, 186 righe per periodo, 20 riepiloghi |
  | `progress` | fatto | 92 obiettivi creati o rifiutati, 420 avanzamenti, scadenze, stato e conto alla rovescia, 1.300 notifiche di record |
  | `insights` | fatto | 242 frasi in italiano e inglese su sessioni con abitudini vere, al contrario e assenti |
  | `competition` | fatto | 960 tentativi, 330 medie, 400 turni, BPA/WPA, righe dei risultati, 24 storici buoni e rovinati |
  | `puzzles`: geometria, notazione, Square-1, Clock, modelli, `recon` (`la-puzzles`) | fatto | 372 adesivi e 316 permutazioni di sei puzzle, 92 testi di notazione, 60 scramble di Square-1, 57 di Clock, 52 stati, 80 ricostruzioni |
  | `cases` (`la-puzzles`: `cubie`, `cases`, `orientation`, `rng`) | fatto | 1.085 casi con stato, chiave, numero di stati e probabilità; gruppi e sottogruppi in italiano e inglese; 38 algoritmi (rotazioni, errori); 300 stati casuali e 105 estrazioni con le stesse estrazioni dell'app Python |
  | frasi sui casi dalle sessioni di allenamento (`insights::special_insights`, `case_means`) | fatto | 7 sessioni di Algorithm trainer, 4 eventi, italiano e inglese |
  | `scramblers` (`la-scramble`) | fatto | tabelle del 3x3 (5 istogrammi, 120 stati), 2x2 / Pyraminx / Skewb (istogrammi, 120 percorsi, 120 scramble identici), Square-1 (30 stati con soluzione, 40 scramble identici), random-move (78), eventi non WCA (100 stati, 80 scramble), trainer del 2x2 (80); 3x3: 50 scramble che portano allo stesso stato; più le regole WCA/TNoodle controllate sui modelli (`tests/regole.rs`) |
  | `stackmat` (`la-stackmat`) | fatto | 40 segnali audio (onda quadra, picchi con salti di ampiezza, rumore e ronzio, condensatore, disturbi, MoYu), 394 stati identici |
  | macchina a stati del timer (`la-core::timer`) | fatto | 111 scenari, 9.826 passi, 4.482 eventi identici (barra, ispezione, manuale, Stackmat, 75 scenari a caso) |
  | impostazioni (`la-core::settings`) | fatto | 115 file di impostazioni buoni, vecchi e rovinati; medie e tipi di record |

  I dati d'oro stanno in `lookahead/golden/` e si rigenerano con `tools/esporta_dati_oro.py`
  (un modulo per blocco in `tools/dati_oro/`; semi fissi: i file devono uscire identici). Quelli
  di `analysis`, `progress` e `insights` dipendono dall'ora locale: vanno esportati con il fuso
  dell'Italia, e i test li rileggono con `Europe/Rome` su qualunque PC. Ogni blocco è stato
  provato anche al contrario: errori introdotti apposta nel codice Rust devono far fallire i test. Velocità delle statistiche con 100.000 solve
  (`cargo run --release -p la-core --example velocita`, su questo PC): caricamento 20 ms, otto
  medie da capo fino ad ao10000 37 ms, solve nuova con valori attuali e migliori 0,9 ms, +2 su
  una solve 0,4 ms, eliminare una solve a metà sessione 28 ms.

  Velocità degli scrambler (`cargo run --release -p la-scramble --example velocita_scramble`, su questo
  PC): tabelle costruite in memoria in 0,41 s (3x3), 0,27 s (2x2), 0,07 s (Pyraminx), 0,50 s
  (Skewb), 0,03 s (Square-1), solo la prima volta che servono; scramble 3x3 in 26 ms di media
  con 20,2 mosse (l'app Python: 305 ms, 19,8 mosse); Square-1 7,5 ms; tutti gli altri sotto
  4 ms; casi del trainer 2 ms. Il criterio "3x3 in media sotto 50 ms" è rispettato. Per
  accorciare gli scramble del 3x3 a parità di tempo servono tabelle migliori (simmetrie, come
  min2phase): non è urgente.

  Prova al contrario: `tools/prova_al_contrario.py <blocco>` applica uno alla volta gli errori
  elencati in `tools/mutazioni/<blocco>.json` e controlla che i test falliscano (Stackmat 21,
  casi 25, scrambler 41, timer 48). Gli errori non scoperti hanno portato scenari nuovi nei
  dati d'oro (segnali con disturbi per lo Stackmat, sette scenari per il timer).

  Scelte diverse dall'app Python, volute:
  - le medie si arrotondano con conti interi (stesso risultato, verificato sui casi al confine);
  - le medie che scorrono usano un albero per rango invece di riordinare ogni finestra: il costo
    non dipende più dalla lunghezza della media;
  - le date sono millisecondi interi, non secondi con la virgola;
  - le percentuali ricevono il numero di decimali come argomento, non da uno stato globale;
  - l'inserimento manuale accetta solo cifre ASCII (Python accettava anche cifre di altri alfabeti).
  - solve, sessioni, obiettivi e turni di gara hanno un UUID; quelli letti dai file dell'app Python
    nascono dal contenuto, così un secondo import non crea doppioni;
  - il fuso orario è sempre un parametro (l'app passa quello del dispositivo), mai lo stato del PC;
  - i testi che nascono nel core (nomi delle sessioni, obiettivi, notifiche, frasi) ricevono la
    lingua come parametro e si scrivono al momento, non all'importazione;
  - le sessioni tengono le statistiche sempre allineate: non esiste più `ensure_stats`;
  - gli obiettivi sono tipi con i soli campi che servono a ogni regola, non dizionari;
  - la lettura delle gare vecchie rifiuta anche i campi del tipo sbagliato, non solo quelli che mancano.
  - le tabelle dei risolutori si costruiscono in memoria al primo uso (meno di mezzo secondo):
    niente più file `tables\*.npz`;
  - il risolutore del 3x3 visita un nodo alla volta invece dei blocchi di numpy: la prima
    soluzione trovata è diversa (stesso stato, altra sequenza) e la ricerca di una più corta
    dura 25 ms invece di 200;
  - gli scramble dei casi del 3x3 devono stare su almeno quattro facce oltre che avere almeno
    16 mosse: un caso con tutti i pezzi orientati (PLL H, Z, U) visto da un altro asse dava una
    fila di mezzi giri su tre facce;
  - i numeri casuali arrivano da un parametro (`la_puzzles::rng::Rng`): l'app usa quelli del
    sistema operativo (`la_scramble::SystemRng`), i test ripetono le estrazioni dell'app Python;
  - gruppi, sottogruppi e nomi dei casi si traducono quando si mostrano, non all'avvio;
  - il timer riceve l'istante di ogni evento (tasto, tick, pacchetto) e restituisce cosa
    mostrare: non legge l'orologio e non ha un suo tick;
  - `Stackmat`: il decoder riceve campioni a 32 bit e l'istante dell'ultimo; l'audio lo apre l'app.

### Fase 2 — Redesign (dettagli al punto 5)
- Analisi con le skill sulle schermate reali, poi 2-3 varianti della schermata principale
  costruite con `prototype` e i tuoi dati veri, da confrontare con un selettore.
- Tu scegli la direzione; le regole scelte finiscono in `DESIGN.md` (colori, spazi, tipografia,
  durate e curve delle animazioni) e valgono per tutte le schermate successive.
- `break-ui` su ogni schermata: nomi lunghissimi, zero solve, 100.000 solve, tempi oltre l'ora.
- **Fatto quando:** hai approvato la schermata principale, il trainer, la gara e la versione telefono.

### Fase 3 — App per PC
1. Timer (barra, manuale, ispezione con voce), scramble, anteprima 2D/3D, sessioni, lista, statistiche.
2. Dettaglio solve, penalità, commenti, ricostruzione e riproduzione, ricerca, annulla/ripeti.
3. Stackmat (audio in Rust), Algorithm trainer, Gara con foglio PDF/PNG e storico.
4. Grafici, Profilo (5 pagine), "Il tuo spazio", obiettivi e archivio, notifiche dei record.
5. Impostazioni con ricerca, temi, sfondo, scala, italiano e inglese, primo avvio.
6. Import dall'app Python, import csTimer, backup e ripristino (anche dei backup `cstimerpro` v1).

- **Fatto quando:** l'elenco delle funzioni al punto 9 è spuntato per intero e gli obiettivi di
  velocità sono rispettati.
- **Avanzamento:** vedi il punto 11.

### Fase 4 — Supabase (dettagli al punto 6)
- **Fatto quando:** due dispositivi con lo stesso account convergono agli stessi dati dopo
  modifiche fatte offline su entrambi, e un secondo account non riesce a leggere nulla del primo.

### Fase 5 — Rilascio per PC
- Installer firmato, aggiornamento automatico, import guidato dei dati di `%APPDATA%\LookAhead`
  (la cartella vecchia non viene mai modificata).
- Periodo di prova con le due app affiancate; l'app Python si ritira dopo.

### Fase 6 — Android (dettagli al punto 7)

## 5. Redesign

### Cosa resta dov'è
Scramble in alto al centro, tempo grande al centro, lista dei tempi a sinistra, barra spaziatrice
per partire: chi viene da csTimer li cerca lì.

### Problemi osservati sulle schermate reali
Analisi preliminare mia; quella con le skill si fa nella fase 2.

1. **Nessuna gerarchia tra i riquadri.** Una dozzina di pannelli traslucidi con lo stesso peso
   sopra una fotografia: titoli in maiuscoletto ovunque, contrasto basso, l'occhio non sa dove andare.
2. **Il cubo compete con il tempo.** L'anteprima è grande quasi quanto le cifre e ha un suo
   selettore 2D/3D sempre visibile.
3. **Tempo scritto due volte.** Accanto a `31.85` c'è un secondo `31.85` (il tempo grezzo) anche
   quando non c'è penalità.
4. **Le stesse medie in tre posti:** colonne della lista, pillole sotto il tempo, tabella delle statistiche.
5. **Il dettaglio dell'ultima solve occupa il posto migliore a destra** con campi quasi sempre
   vuoti (commento, ricostruzione). Nel trainer senza solve restano riquadri vuoti.
6. **Le modalità stanno in due posti:** pulsanti Gara / Algorithm trainer a sinistra, più una
   barra in alto che compare solo dentro la modalità.
7. **Due pulsanti DNF** con significati diversi (in alto a sinistra e nel dettaglio).
8. **Grafico piccolo illeggibile:** 3.356 solve in 380 pixel sono rumore.
9. Icone senza etichetta accanto allo scramble e un suggerimento fisso in fondo anche per chi usa
   l'app da anni.

### Direzione proposta
Uno strumento, non una vetrina: superfici piene, un solo colore d'accento, numeri a larghezza
fissa, sfondo fotografico facoltativo e spento all'inizio.

- **Barra in alto:** evento · sessione · selettore Timer / Trainer / Gara · profilo · impostazioni.
  Le modalità stanno in un posto solo.
- **Centro:** scramble, tempo, e sotto il tempo le azioni sull'ultima solve (OK, +2, DNF, elimina)
  con ao5 e ao12. Cubo più piccolo, di lato.
- **Sinistra:** lista dei tempi con ricerca; in testa una riga di riepilogo (numero di solve, media).
- **Destra, un solo pannello a schede:** Statistiche · Solve · Il tuo spazio. Il dettaglio si apre
  quando scegli una solve dalla lista, invece di restare sempre aperto.
- **Tempo grezzo** mostrato solo quando è diverso dal tempo finale. Oggi "sempre visibile" è una
  regola del progetto: questa è una modifica da confermare.
- **Animazioni** secondo le regole di Emil: niente su ciò che si fa cento volte al giorno (partenza,
  stop, nuova solve, scorciatoie); transizioni brevi in uscita rapida per cambi di modalità e
  pannelli; tutto fermo durante la solve; rispetto di "riduci animazioni" del sistema.

## 6. Dati, Supabase e aggiornamenti

### Locale
SQLite è la fonte di verità dell'interfaccia. Ogni riga ha un UUID generato sul dispositivo,
`updated_at` e `deleted_at` (le eliminazioni restano come segnaposto finché non sono sincronizzate).

### Cloud
| Tabella | Contenuto |
|---|---|
| `profiles` | nome, bio, percorso dell'immagine |
| `sessions` | nome, evento, tipo, dati del trainer, ordine |
| `solves` | tempo in ms, penalità, scramble, data, commento, caso, ricostruzione |
| `settings` | una riga per chiave, con valore JSON |
| `goals`, `competitions` | obiettivi e archivio; gare con i tentativi |
| Storage | immagine del profilo e di sfondo |

- **Sicurezza:** Row Level Security su ogni tabella (`user_id = auth.uid()`); nell'app c'è solo
  la chiave pubblica, mai la `service_role`; test automatici che un account non veda i dati di un altro.
- **Accesso:** email e password con conferma, più Google; flusso PKCE con ritorno all'app tramite
  collegamento `lookahead://`; il token di aggiornamento sta nel portachiavi del sistema
  (Gestione credenziali di Windows, Keystore su Android), mai in un file.
- **Sincronizzazione:** coda locale delle modifiche; invio a blocchi e idempotente (ripetere un
  invio non duplica nulla); ricezione di ciò che è cambiato dall'ultimo cursore. Parte all'avvio,
  dopo una solve, al ritorno della rete. Conflitti: vince la modifica più recente sulla singola
  riga, un'eliminazione vince su una modifica. Le solve si aggiungono quasi sempre, quindi i
  conflitti veri sono rari.
- **Impostazioni:** si sincronizzano le preferenze; restano sul dispositivo scala, microfono,
  percorsi dei file, geometria della finestra.
- **Primo accesso:** i dati locali si caricano sul cloud; se il cloud ha già dati si uniscono per UUID.
- **Account:** esportazione completa ed eliminazione dell'account dall'app.

### Poter aggiornare l'app dopo il collegamento
- **Schema del cloud:** ogni modifica è un file in `supabase/migrations/`, provato prima su un
  progetto di prova. Regola fissa: prima si aggiunge, poi si migra, solo dopo si toglie, così la
  versione precedente dell'app continua a funzionare.
- **Contratto versionato:** l'app non scrive direttamente nelle tabelle ma chiama funzioni
  (`sync_push_v1`, `sync_pull_v1`). Cambiare le tabelle non rompe le app già installate; quando
  serve un contratto nuovo nasce `_v2` e `_v1` resta finché serve.
- **Versione minima:** il cloud dichiara la versione minima dell'app. Un'app troppo vecchia
  continua a funzionare in locale e chiede di aggiornare per sincronizzare.
- **Database locale:** migrazioni numerate all'avvio, con copia del file prima di ogni migrazione.
- **Distribuzione:** aggiornamento automatico di Tauri con pacchetti firmati; su Android dal
  Play Store o da APK firmato.

Da fare tu: creare l'account e il progetto Supabase (io non creo account). Il piano gratuito basta
all'inizio: una solve occupa circa 200 byte.

## 7. Android

Stesse funzioni, una cosa per schermata.

- **Navigazione in basso:** Timer · Tempi · Statistiche · Altro.
- **Timer:** scramble in alto, tutto lo schermo è il tasto (tieni premuto e rilascia), ultima solve
  con OK / +2 / DNF subito sotto. Evento, sessione e modalità in un pannello che sale dal basso.
- **Tempi:** lista a tutta altezza; toccare una solve apre il dettaglio in un pannello.
- **Statistiche:** tabella, grafico, poi Profilo e "Il tuo spazio" in pagine separate.
- **Altro:** Gara, Algorithm trainer, obiettivi, impostazioni, account.
- Con `mobile-native`: aree sicure, bersagli da almeno 44 px, nessun ritardo al tocco, schermo
  sempre acceso durante la solve, vibrazione a partenza e stop.
- Da verificare su un telefono vero: precisione del tempo al tocco e Stackmat dall'ingresso audio.

## 8. Bug e problemi trovati

Tutti diventano requisiti della nuova app.

| # | Problema | Dove | Nella nuova app |
|---|---|---|---|
| 1 | Il pulsante "DNF senza tempo" è sempre visibile, anche con barra o inserimento manuale | `ui/main_window.py:321`, `:843` (spento solo se manca lo scramble) | Visibile solo mentre arriva il segnale di uno Stackmat, anche in gara |
| 2 | Algorithm trainer parte con bianco sopra e verde davanti | `settings.py:184`, e `settings.py:395` lo reimposta a bianco per chi aggiorna | Predefinito giallo sopra e verde davanti; restano scelti liberamente tutti e 24 gli orientamenti |
| 3 | In inglese restano testi italiani: "3356 solve", riga "Solve" nelle statistiche | grafico grande e sue statistiche | Plurali gestiti e controllo automatico delle chiavi mancanti |
| 4 | 14 testi sono tradotti all'importazione del modulo: se un modulo viene caricato prima della lingua restano in italiano | `orientation.py`, `analysis.py`, `insights.py` e altri 6 file | Traduzione sempre al momento della visualizzazione |
| 5 | Nel trainer senza solve la colonna destra mostra campi vuoti e spenti | schermata `04-algorithm-trainer.png` | Stato vuoto con un invito all'azione |
| 6 | Tempo grezzo duplicato senza penalità; medie ripetute tre volte; grafico piccolo illeggibile | vedi punto 5 | Risolti dal redesign |
| 7 | Il "migliore" di una media fatta solo di DNF indica la solve 0, dove quella media non esiste ancora | `stats.py`, `SessionStats.best` | Indica la prima media vera (già così in `la-core`) |
| 8 | In inglese il giorno della settimana a inizio frase perde la maiuscola ("On mondays") | `insights.py`, `.capitalize()` | Solo la prima lettera cambia (già così in `la-core`) |
| 9 | In inglese resta in italiano "un **PB**" nella frase sulle solve dopo un record | `insights.py`, testo non passato alla traduzione | Tradotto (già così in `la-core`) |

Il punto 2 contraddice una nota di `CLAUDE.md` ("bianco sopra: scelta confermata dall'utente"):
vale la richiesta di oggi. Il problema 4 l'ho incontrato scrivendo lo script delle schermate;
nell'app avviata normalmente non si vede perché `main.py` imposta la lingua per prima cosa.

Non ho ancora fatto una revisione riga per riga delle 23.000 righe: i test passano tutti, quindi i
difetti rimasti sono di comportamento e di interfaccia, e si cercano funzione per funzione durante
la fase 3, quando ogni funzione viene riletta per essere riscritta.

## 9. Funzioni da conservare

- Eventi: 10 WCA e 4 non WCA (Corners blind, Edges blind, LSLL, 2x2 senza barre).
- Timer: barra, manuale, Stackmat rilevato da solo, ispezione con voce e penalità, tasto di stop.
- Scramble: scorta, precedente, nuovo, copia; anteprima 2D/3D di ogni puzzle con rotazione.
- Sessioni: crea, rinomina, riordina, filtra per evento; tipi normale e Algorithm trainer.
- Lista: ricerca (testo, tempi, date, dnf, +2), etichette PB, PB2…, annulla e ripeti.
- Solve: +2, DNF, elimina, commento, ricostruzione con controllo e riproduzione animata.
- Statistiche: singolo, mo3, medie aoN personalizzabili, tempi di una media, medie per caso.
- Grafici: piccolo e grande, zoom, confronto tra sessioni, linea di tendenza, distribuzione.
- Profilo: Riepilogo con le frasi sui dati, Record, Andamento, Confronto, Attività.
- Il tuo spazio: streak, rispetto al solito, attività, obiettivi misurabili e archivio.
- Notifiche di record (anche PB2…) e di obiettivi raggiunti.
- Gara: turni, cutoff e tempo limite, BPA/WPA, scramble di riserva, foglio PDF/PNG, storico.
- Algorithm trainer: OLL, PLL, COLL, ZBLS, ZBLL, CLL, EG; scelta dei casi, ordine dei casi, orientamento.
- Modalità concentrazione, temi, colori, sfondo, scala, lingua, animazioni regolabili.
- Backup e ripristino, import da csTimer, benvenuto del primo avvio.

## 10. Rischi

- **Dimensione del lavoro:** 23.000 righe da rifare. La fase 3 è la più lunga; l'ordine dei suoi
  punti permette di usare l'app nuova per il timer già dopo il primo.
- **Scrambler in Rust:** il two-phase vettorizzato con numpy non si traduce riga per riga; va
  riscritto o sostituito con una libreria verificata.
- **Stackmat:** il decoder è tarato sul tuo adattatore (picchi invece di onda quadra, ronzio a
  50 Hz). Le registrazioni vere diventano dati d'oro; l'audio su Android è da provare.
- **WebView su PC molto vecchi:** più memoria di una GUI nativa. Se le misure della fase 0 e del
  primo prototipo non rispettano gli obiettivi, l'alternativa è Slint con lo stesso core.

## 11. Da dove riprendere

Aggiornato il 16 novembre 2026. Branch `riscrittura-rust`: il commit `2efb3df` contiene il core,
il database e la prima schermata, `912d37c` il resto della fase 3 con l'interfaccia provvisoria.
La nuova grafica e le funzioni aggiunte il 16 novembre non sono ancora in un commit (i commit si
fanno solo su richiesta).

**Decisione del 15 novembre:** prima le funzioni, poi la grafica (fase 2), poi Supabase, per
ultimo il telefono. **16 novembre:** la grafica è rifatta tenendo la disposizione dell'app
Python (richiesta dell'utente: sistemare spaziature, animazioni e affollamento, soprattutto in
menu e profilo); le regole sono in `lookahead/DESIGN.md`. Resta da rifinirla con l'utente.

### Cosa c'è

- **Core** (`lookahead/crates`): completo e verificato contro l'app Python (punto 4, fase 1).
  In più rispetto al piano: `la-core::timer` (macchina a stati) e `la-core::settings`.
- **Database** (`la-store::db`): SQLite con migrazioni numerate, sessioni e solve con UUID,
  segnaposto delle eliminazioni, impostazioni, documenti JSON (`records`: `goal` = obiettivi,
  `round` = gare), valori del dispositivo (`meta`). Test in `crates/la-store/tests/db.rs`.
- **Guscio** (`lookahead/app/src-tauri/src`), tutto senza Tauri tranne `lib.rs`:
  - `core.rs`: sessioni, solve, scramble, timer, classifica dei record, ricerca, tempi di una
    media, notifiche, ricostruzioni, Stackmat, import (app Python, csTimer), impostazioni;
  - `core/training.rs` (Algorithm trainer), `core/competition.rs` (gara), `core/goals.rs`
    (obiettivi), `core/space.rs` ("Il tuo spazio"), `core/profile.rs` (Profilo),
    `core/backup.rs` (backup e ripristino);
  - `preview.rs` (forme dei puzzle e disegni di Square-1 e Clock), `audio.rs` (ingresso audio
    dello Stackmat, `cpal` 0.18), `scrambles.rs` (scorta di scramble in un thread);
  - `lib.rs`: comandi, tick del timer, ascolto dello Stackmat.
  - In più dal 16 novembre: `core/chart.rs` (confronto tra sessioni, statistiche dell'intervallo
    visibile, distribuzione dei tempi), `core/personal.rs` (nome, bio, immagine del profilo e di
    sfondo), `core/images.rs` (le immagini sono file accanto al database: dati del dispositivo),
    giri delle mosse in `preview.rs` (`recon_turns`).
  - Si provano con `cargo test -p lookahead-app`: 28 test in `tests/core.rs`, 3 in
    `tests/giri.rs`, più quelli dei moduli.
  - Dati in `%APPDATA%\it.lookahead.app\lookahead.db` (o nella cartella di
    `LOOKAHEAD_DATA_DIR`); la cartella dell'app Python si legge soltanto.
- **Interfaccia** (`lookahead/app/src`): stato condiviso in `lib/app.svelte.ts`, componenti in
  `lib/components`, disegno dei puzzle in `lib/puzzle.ts`, foglio della gara in
  `lib/scorecard.ts` (SVG, PNG e PDF con `lib/pdf.ts`), colori delle serie in `lib/chart.ts`,
  suoni in `lib/sounds.ts`, testi in `lib/i18n.ts`, aspetto in `lib/theme.ts` (impostazioni →
  variabili CSS) e `app.css` (token). Componenti comuni: `Dialog`, `Menu`, `Select`,
  `Segmented`, `Icon`, `Toast`.
- **Per provarla senza toccare i dati veri:** `tools\prova_app.cmd [-Dati <cartella>] [-Python
  <copia dei dati dell'app Python>]` (il `.cmd` serve perché Windows blocca gli script
  PowerShell; senza `-Dati` usa `%TEMP%\lookahead-prova`). Apre anche la porta di debug della
  WebView: `node tools/guarda_app.mjs` scatta schermate e manda tasti e clic veri alla finestra
  (`foto`, `js`, `tasto`, `clic`, `scrivi`, `misura`, `ricarica`). Se si cancella e si ricrea
  `routes/+page.svelte` il server di sviluppo va riavviato.

### Fase 3: cosa è fatto e cosa manca

| Punto | Fatto | Manca |
|---|---|---|
| 1. Timer, scramble, sessioni, lista, statistiche | barra, manuale, ispezione (conto, penalità, avviso a 8 e 12 secondi a schermo, con suono o con voce), scramble (precedente, prossimo, copia, clic configurabile), anteprima 2D e 3D di ogni puzzle (trascinamento, rotazione automatica, doppio clic, frecce ← → ↑ ↓), sessioni (crea, rinomina, elimina, riordina, filtro per evento), lista con ordine scelto, etichette PB / PB2…, record colorati, tabella delle statistiche con + e ×, "tempi di una media", modalità concentrazione, dimensione dell'anteprima, vista che torna dritta dopo una solve, "nascondi tutto durante la solve" come scelta, menu del tasto destro sullo scramble, colonne che si allargano trascinando | — |
| 2. Dettaglio, penalità, commenti, ricerca, annulla | penalità, commento, elimina, annulla / ripeti, ricerca, ricostruzione con controllo (mosse, TPS, fasi, risolve lo scramble) e riproduzione con i giri animati (play, passo, cursore, velocità), "Annulla" nell'avviso dopo un'eliminazione | l'animazione va guardata nell'app (provata con test e disegni a metà giro) |
| 3. Stackmat, trainer, gara | Stackmat (ascolto, passaggio automatico, indicatore, "DNF senza tempo" solo con il segnale, impostazioni con livello); trainer completo (scelta dei casi con disegni, ordine, 24 orientamenti, medie per caso); gara completa (preparazione, ispezione obbligatoria, tentativi da confermare, riserve, BPA / WPA, foglio PNG, PDF diretto e stampa, storico; il nome del profilo proposto come concorrente) | lo Stackmat va provato con il timer vero: i test usano pacchetti simulati |
| 4. Grafici, Profilo, "Il tuo spazio", obiettivi, notifiche | notifiche di record e obiettivi; grafico della sessione (serie, zoom, record, DNF, tendenza, intervallo visibile); "Il tuo spazio" (streak, rispetto al solito, attività, obiettivi con barra); obiettivi (sette tipi misurabili e testo libero, archivio, riprova); Profilo (riepilogo del periodo con le frasi, record con storico, andamento per periodi con grafico, confronto tra due intervalli, attività per giorno, per giorno della settimana e per ora; nome, bio e immagine); confronto tra sessioni e distribuzione nel grafico grande; scelta dei riquadri de "Il tuo spazio"; conto alla rovescia degli obiettivi che scorre | grafico e Profilo in finestre separate |
| 5. Impostazioni, temi, primo avvio | impostazioni con ricerca (timer, formato, scramble e anteprima, statistiche, notifiche, trainer, Stackmat, dati), ripristino dei valori predefiniti, lingua del primo avvio presa dal PC, benvenuto del primo avvio; i cinque temi, colori, sfondo con immagine, pannelli, caratteri, scala, animazioni, colori dei puzzle | cifre a sette segmenti, animazione d'avvio, animazione dello streak, grandezza del testo del dettaglio, geometria della finestra |
| 6. Import, backup | import di sessioni, impostazioni e gare dell'app Python; import da csTimer; backup in un file e ripristino (anche dei backup dell'app Python), con copia di sicurezza automatica; profilo, immagini e obiettivi nel backup e nell'import dall'app Python (`personal.json`) | — |

### Corretto strada facendo

- Pressione e rilascio ravvicinati di un tasto potevano arrivare al timer in ordine inverso (i
  comandi girano su più thread): l'interfaccia ora li manda uno alla volta, in ordine.
- L'ispezione valeva anche negli eventi blind: ora no, come nell'app Python.
- Le azioni sotto il tempo valgono sempre per l'ultima solve; quella scelta nella lista ha le
  sue nel dettaglio.
- Cambiare un'impostazione rimandava tutta la lista: ora solo se cambiano formati, medie o
  classifica.
- Dopo l'import dall'app Python le impostazioni uguali al predefinito non venivano scritte:
  al riavvio tornava la lingua del primo avvio. Ora si scrivono tutte.

### Ordine deciso (15 novembre 2026)

1. **Grafica** (fase 2) — in una sessione nuova.
2. **Supabase** (fase 4).
3. **Telefono** (fase 6).

Le funzioni che mancano e le verifiche qui sotto non bloccano la grafica: si fanno insieme o
subito dopo. Il rilascio per PC (fase 5) viene quando l'app è pronta a sostituire quella Python.

### Tutto ciò che manca

#### A. Funzioni dell'app Python non ancora portate

Portate il 16 novembre: giri animati nella riproduzione, confronto tra sessioni e distribuzione
nel grafico grande, nome / bio / immagine del profilo, scelta dei riquadri de "Il tuo spazio",
conto alla rovescia degli obiettivi, dimensione dell'anteprima e vista che torna dritta,
"nascondi tutto durante la solve", foglio della gara in PDF, menu del tasto destro sullo
scramble, "Annulla" nell'avviso, import di obiettivi e profilo dell'app Python, immagine di sfondo.

| Cosa | Dove sta la logica | Note |
|---|---|---|
| Grafico e Profilo in finestre separate | impostazione `large_view_mode` | Oggi sono finestre dentro l'app. In Tauri: una seconda `WebviewWindow` che carica la stessa pagina con un parametro. Nelle impostazioni la voce non c'è finché non funziona. |
| Cifre a sette segmenti per il tempo | impostazione `timer_seven_segment`, riferimento `ui/widgets.py` (`TimerDisplay`) | Oggi il tempo usa sempre il carattere scelto. |
| Animazione d'avvio e dello streak | `startup_animation`, `streak_animation`, riferimento `ui/intro.py` | Solo disegno; devono avere uno stato finale giusto anche se saltate. |
| Grandezza del testo del dettaglio | `detail_font_size` | Oggi il dettaglio segue la grandezza del testo dell'interfaccia. |
| Posizione e misura della finestra | `window_geometry` (impostazione del dispositivo) | In Tauri: `tauri-plugin-window-state`, oppure salvare alla chiusura. |
| Scramble del 3x3 più corti | `la-scramble::cube3` | 20,2 mosse di media contro 19,8 dell'app Python, in 26 ms. Servono tabelle con le simmetrie (come min2phase). Non urgente. |

Differenze volute dall'app Python nelle funzioni del 16 novembre:

- Nel confronto tra sessioni lo stesso intervallo di posizioni taglia tutte le sessioni (come
  nell'app Python); i bordi della distribuzione usano il separatore decimale scelto.
- L'immagine del profilo ha un limite di 2 MB anche nell'import e nel ripristino (una più
  grande non si porta e l'avviso lo dice); lo sfondo fino a 25 MB.
- Nella riproduzione la pausa a metà giro lo porta alla fine (nell'app Python tornava all'inizio).
- Nel Megaminx il piano del taglio dei giri sta dove gli adesivi si toccano davvero.

#### B. Verifiche non fatte

- **Stackmat con il timer vero.** I test usano pacchetti simulati; il decoder è verificato sulle
  registrazioni. Da controllare: che il dispositivo giusto si scelga da Impostazioni → Stackmat
  (dopo l'import vale il microfono predefinito), partenza e stop, segnale perso, "DNF senza tempo".
- **Pulsanti che scrivono o leggono file**: "Esporta un backup", "Ripristina un backup…", "Importa da
  csTimer…", "Scarica PNG", "Scarica PDF" e "Stampa" della gara, scelta dell'immagine di sfondo
  e del profilo. I comandi dietro sono testati (`tests/core.rs`), i pulsanti non sono mai stati
  premuti (aprono la finestra dei file di Windows). Uno sfondo da 25 MB passa come data URL da
  33 MB: mai provato nell'app.
- **Riproduzione con i giri animati** dentro l'app: fluidità, interruzioni con tasti e clic veri,
  "riduci animazioni". Provata con test (`tests/giri.rs`, `app/tests/prova_giri.mjs`) e con 24
  disegni a metà giro.
- **Scala dell'interfaccia** diversa dal 100 %: provata a 60 % e 100 %, non a 150 % e oltre.
- **Avvisi dell'ispezione** a 8 e 12 secondi con suono e con voce: scritti (`lib/sounds.ts`), mai ascoltati.
- **Casi limite** (`break-ui`): 100.000 solve, nomi lunghissimi, zero solve, tempi oltre l'ora,
  finestra alla misura minima (1000×640). La lista è virtualizzata; il resto non è stato provato.
- **Misure contro l'app Python**: avvio, memoria, tempo dopo una solve (`tools/misura_python.py`
  per l'app Python; per la nuova servono le stesse misure). Il piano le chiede per chiudere la fase 3.
- **Prova al contrario** sul guscio: i blocchi del core l'hanno avuta (`tools/prova_al_contrario.py`),
  `core.rs` e `core/*.rs` no.
- **Uso reale** accanto all'app Python per qualche giorno: i difetti di comportamento si trovano così.
- **Build di rilascio**: `pnpm tauri build` non è mai stato lanciato dopo la fase 0.

#### C. Grafica (fase 2) — fatta il 16 novembre 2026, da rifinire

- **Linguaggio:** resta Svelte 5 + TypeScript con CSS semplice e variabili (token), senza
  librerie di componenti: è già nello stack, pesa poco nella WebView e lascia il pieno controllo
  di movimento e tastiera. Scartati: interfacce native in Rust (Slint, egui: si rifarebbe tutto
  e non varrebbero per il telefono), React (nessun vantaggio qui), librerie di componenti (stile
  da combattere).
- **Cosa è stato fatto:** token e stili di base (`app.css`), aspetto dalle impostazioni
  (`lib/theme.ts`: temi, colori, sfondo, pannelli, caratteri, scala, animazioni), componenti
  comuni (`Dialog`, `Menu`, `Select`, `Segmented`, `Icon`, `Toast`), schermata principale con la
  disposizione dell'app Python (`Controls`, `Stage`, `SolveDetail`, `SidePanel`, `TimesList`),
  impostazioni (navigazione a gruppi, ricerca, una pagina alla volta, temi, colori, sfondo,
  colori dei puzzle, "Ripristina questa pagina"), Profilo (nome, bio, immagine; numeri senza
  riquadri), grafico grande (confronto, distribuzione, statistiche a lato), finestre rimaste
  portate al guscio comune.
- **Regole:** `lookahead/DESIGN.md`. Da non rompere: niente animazioni tra la pressione della
  barra e la fine della solve; il tempo non si sposta tra fermo e in corsa; la barra non parte se
  si scrive in un campo o se un menu è aperto (`app.menus`); i comandi del timer vanno in fila
  (`app.timerCall`); testi in `lib/i18n.ts` in italiano e inglese; nei grafici il colore è la
  serie, il tratteggio la sessione, il giallo i record, il rosso i DNF.
- **Cosa resta della grafica:** le voci della tabella A (sette segmenti, animazioni d'avvio e
  dello streak, testo del dettaglio, geometria della finestra, finestre separate); le
  animazioni dopo la solve dell'app Python (riga nuova e statistiche che si accendono, grafico
  che pulsa) non ci sono; il foglio della gara è ancora essenziale; il benvenuto è breve.
- **Più spazio al centro** (richiesta dell'utente del 16 novembre): le colonne laterali sono
  strette (272 e 296 px, trascinabili entro 232–340 e 248–380) e il centro ha sempre almeno metà
  finestra. Le larghezze stanno nella memoria locale della WebView (`la.left-width`,
  `la.right-width`): quelle dell'app Python (`sidebar_width`, `detail_width`, pixel di Qt) non
  si usano.
- **Versione alternativa in prova** ("Piatta", `app/src/look-b.css`, chiesta dall'utente per
  confrontarla): stessi componenti, sfondo pieno senza pannelli, controlli in una barra in
  alto, binari laterali separati da un filo, tavolozza propria con un solo accento arancio. Si
  sceglie da Impostazioni → Tema e colori → "Disposizione (in prova)" (memoria locale
  `la.look`). **Deve scegliere l'utente:** se vince, la tavolozza diventa un tema vero e le
  regole entrano in `app.css`; se perde, si cancellano `look-b.css`, l'interruttore e i testi
  `look*` / `layoutHint`. Anteprime di entrambe in `docs/ui-nuova/`.
- **Da controllare** (`break-ui`): nomi lunghissimi, zero solve, 100.000 solve, tempi oltre
  l'ora, scala 150 %, tema "csTimer classico" con i suoi colori vivaci, italiano (le prove sono
  state fatte in inglese). Fatto: 1280 × 800 al 60 % e al 100 %, finestra minima 1000 × 640,
  tema grafite con immagine di sfondo e tema chiaro, sessione da 3357 solve, stato in corsa
  (resta solo il tempo, nello stesso punto).
- **Da decidere con l'utente** (scelte fatte per togliere affollamento, tutte reversibili):
  tempo del timer nascosto senza penalità (nell'app Python era sempre visibile); niente
  didascalie sopra evento e sessione; pulsante "OK" tolto (+2 e DNF si tolgono con un altro
  clic); stato dello Stackmat visibile solo se collegato o in errore; grafico piccolo sulle
  ultime 100 solve; ricostruzione dietro "Aggiungi una ricostruzione".

**Secondo giro, 16 novembre 2026 (pomeriggio), dopo la prova dell'utente.**

Fatto e guardato a schermo (dati di prova, finestra 2560 × 1369, schermo a 144 Hz):

- **Grafico veloce.** Il ritardo non veniva da Rust né dalla quantità di dati: a ogni movimento
  del mouse si ridisegnavano tutte le linee, e la WebView disegna lente le spezzate lunghe
  (40 ms a fotogramma con 3.357 solve). Ora 7 ms (il limite dello schermo) per mouse, rotella
  e trascinamento, anche con 100.000 solve finte. Regole e misure in `lookahead/DESIGN.md`,
  sezione "Grafici"; gli script stanno in `tools/misure/`.
- **Grafico grande come nell'app Python**: niente scheda "Distribuzione"; statistiche
  dell'intervallo in alto a destra, distribuzione in basso a destra; singoli a punti, record
  anche sulle medie, media della sessione e tendenza con il valore, scala che ignora i tempi
  fuori dal comune, data e +2 nel riquadro del mouse, "Mostra tutto / Ultime 100 / Ultime
  1000", serie scelte per ogni sessione a confronto.
- **Schermata principale**: il tempo sta al centro della finestra e non si sposta tra fermo e
  in corsa (misurato a 2560 × 1369, 1920 × 1080, 1280 × 800 e 1000 × 640), il puzzle alla sua
  sinistra; l'avviso dei record sta sotto il testo dello scramble e sfuma in uscita, come
  l'avviso in basso; le statistiche sono tornate nella colonna sinistra sopra la lista quando
  la finestra è abbastanza alta (altrimenti sotto il dettaglio, come nell'app Python);
  nella lista dei tempi le etichette dei record non si accavallano più.
- **Avvio**: l'eseguibile ottimizzato (`pnpm tauri build --no-bundle`, mai fatto prima) arriva al
  primo contenuto in circa 1,0 s a disco caldo (1,7 s la prima volta), contro 1,5-1,7 s di
  quello di sviluppo e 1,20 s dell'app Python. Dove va il tempo: 0,4 s processo e WebView,
  0,36 s il primo caricamento di pagina della WebView, 0,2 s l'app; caricare i dati non si
  misura. Finestra e pagina nascono del colore del tema (`backgroundColor` in
  `tauri.conf.json`, `app.html`, `la.bg` scritto da `applyLook`): **non ancora visto a
  schermo**, serve un altro eseguibile ottimizzato. Misura: `tools/misure/misura_avvio.ps1`.

**Profilo completo: cominciato e fermato dall'utente (crediti finiti). Da qui si riprende.**

- La finestra di oggi (`ProfileDialog.svelte`) è quella di prima e funziona: usa i comandi
  `profile` e `profile_compare`, cioè `core/profile_v1.rs` (il file di prima, con i metodi
  privati rinominati `v1_`).
- Già scritto per la finestra completa, compilato ma **non usato da nessuna schermata**:
  - i dati pagina per pagina: `core/profile.rs` e `core/profile/{summary,records,trend,
    compare,activity}.rs`, comandi `profile_head`, `profile_summary`, `profile_records`,
    `profile_trend`, `profile_compare_view`, `profile_activity`, con le prove in
    `app/src-tauri/tests/profilo.rs` (passano); tipi e chiamate in `api.ts` (`profileHead`...);
  - i mattoni dell'interfaccia in `app/src/lib/components/profile/`: `BarChart`, `TimeChart`,
    `HistChart`, `Heatmap`, `DatePicker`, `DataTable`, `Tiles`, `Block`, `Tip`, `axis.ts`.
    Scritti ma mai guardati a schermo né misurati.
- Mancano: le cinque pagine e l'intestazione costruite su quei dati e su quei mattoni; il
  confronto dei numeri con l'app Python pagina per pagina; le schermate. L'elenco di ciò che
  l'app Python mostra e la nuova no (da `cstimerpro/ui/profile_pages.py`): intestazione con
  "cubi dal" e quattro numeri di sempre; Riepilogo con selettore di data, riquadri con il
  confronto colorato, "Da notare", tabella per evento, grafico dell'attività, distribuzione
  "periodo e solito", tabella dei record battuti; Record con i sette riquadri, grafico e tabella
  dello storico, record di tutti gli eventi; Andamento con quattro riquadri, grafico di media,
  mediana e miglior singolo per periodo, solve per periodo, distribuzione per anno, tabella
  completa; Confronto con i periodi predefiniti, sei riquadri, tabella con la differenza,
  distribuzione dei due periodi; Attività con scelta dell'anno, calendario con dettaglio per
  evento e clic sul giorno, fiamma della serie, giorni e ore del periodo, rendimento per
  giorno e per ora.
- Quando la finestra completa c'è: togliere `core/profile_v1.rs`, i comandi `profile` /
  `profile_compare`, i loro tipi in `api.ts`, e rinominare `profile_compare_view`.

Non controllato in questo giro: trascinare con il mouse i bordi delle colonne, tema chiaro e
scala dell'interfaccia con la nuova disposizione, versione "Piatta" dopo le ultime modifiche
al grafico. La scelta tra versione A e B resta da fare.

#### D. Supabase (fase 4) — dettagli al punto 6

Niente è cominciato; `la-sync` è vuoto.

- **Lo fa l'utente:** creare account e progetto Supabase (il piano gratuito basta).
- **Già pronto in locale:** ogni sessione, solve, obiettivo e gara ha un UUID; `updated_at` e
  `deleted_at` (segnaposto delle eliminazioni) nelle tabelle; impostazioni una riga per chiave,
  con quelle del dispositivo distinte (`Settings::is_device_key`); migrazioni numerate con copia
  del file.
- **Da fare:** schema del cloud in `supabase/migrations/` con Row Level Security su ogni
  tabella; funzioni `sync_push_v1` / `sync_pull_v1` (l'app non scrive nelle tabelle); accesso
  (email e password con conferma, Google, PKCE con ritorno `lookahead://`, token nel portachiavi
  del sistema); coda locale delle modifiche e cursore; conflitti (vince la riga più recente,
  l'eliminazione vince sulla modifica); primo accesso (unione per UUID); versione minima
  dichiarata dal cloud; esportazione ed eliminazione dell'account; test che un account non veda
  i dati di un altro; CLI di Supabase da installare.
- **Da controllare prima:** che le solve eliminate insieme alla loro sessione diventino
  segnaposto (`Db::save_session_list`), e che il ripristino di un backup generi le modifiche
  giuste per la sincronizzazione.

#### E. Rilascio per PC (fase 5)

- Installer firmato e aggiornamento automatico di Tauri (pacchetti firmati).
- Import guidato dei dati veri al primo avvio: oggi c'è il banner che legge
  `%APPDATA%\LookAhead` senza modificarla; va provato sui dati veri e non su una copia.
- Icona dell'app e nome del prodotto definitivi (`tauri.conf.json`), niente porta di debug.
- Periodo di prova con le due app affiancate; l'app Python si ritira dopo.

#### F. Telefono (fase 6) — dettagli al punto 7

Niente è cominciato. Android Studio non è installato.

- Il core e il guscio (`core.rs`) non dipendono dal PC: servono l'interfaccia per schermi
  piccoli (navigazione in basso, timer a tutto schermo con il tocco) e le parti del sistema.
- Da verificare su un telefono vero: precisione del tempo al tocco, Stackmat dall'ingresso
  audio (`cpal` su Android), schermo acceso durante la solve, vibrazione.
- `save_download`, la stampa del foglio e la cartella dei dati vanno adattate ad Android.

### Da decidere con te

- **Scelte della nuova grafica**: elencate alla fine della sezione C qui sopra.
- **Dispositivo dello Stackmat**: l'app Python salvava un identificativo di Qt che la nuova non
  può usare; dopo l'import vale il dispositivo predefinito del sistema, e si sceglie dalle
  impostazioni.
- **Lingua**: l'app Python era impostata in inglese; l'import porta con sé quella scelta.
