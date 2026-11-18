# Look Ahead — piano di riscrittura

Stato al 15 novembre 2026: piano approvato, **fase 0 completata**, **fase 1 completata** (tutta
la logica senza interfaccia è in Rust e coincide con l'app Python) e **fase 3 cominciata**: la
nuova app ha database, impostazioni, timer con la barra, inserimento manuale, scramble di ogni
evento, sessioni, lista, statistiche, penalità, annulla e import dei dati dell'app Python. Tutto
sul branch `riscrittura-rust`; l'app Python non è stata modificata. Per continuare: punto 11,
"Da dove riprendere".

**16 novembre 2026:** misurato l'avvio (circa 1 s) e deciso di passare a un'interfaccia nativa in
Rust (Slint) al posto di Tauri, con lo stesso core: misure, cause e passi al punto 11, sezione G.

## 1. Decisioni prese

| Tema | Scelta | Perché |
|---|---|---|
| Core | **Rust**, in una libreria senza interfaccia | Avvio e calcoli veloci anche su hardware lento; lo stesso codice gira su PC e Android |
| GUI | **Interfaccia nativa in Rust con Slint** (decisione del 16 novembre 2026, da confermare con il prototipo del punto 11 G). Prima: Tauri 2 + Svelte 5 + TypeScript, che resta il riferimento finché la nativa non ha tutte le funzioni | Con la WebView2 l'avvio non scende sotto ~0,45 s (misurato); una nativa è stimata a 0,1-0,2 s e con molta meno memoria; il core si chiama senza IPC; Slint ha un linguaggio dichiarativo vicino a Svelte e compila anche per Android |
| Aspetto | Scelte dell'utente, schermata per schermata (16 e 17 novembre 2026): **schermata principale e impostazioni come l'app Tauri**, fin nei minimi dettagli (riferimento: la schermata Tauri allegata dall'utente il 16 novembre), tranne il carattere del tempo e le etichette PB a destra del tempo, che restano come nell'app Python; **Profilo e grafico grande come l'app Python**. Sempre ammessi: sfocatura delle superfici semitrasparenti (frosted), animazioni, piccoli ritocchi che tolgono affollamento | Per schermata principale e impostazioni il riferimento sono i componenti Svelte, `app.css` e `DESIGN.md`; per Profilo e grafico grande l'app Python (`py main.py`) e `docs/ui-attuale/` (`tools/schermate.py`). Le schermate non ancora portate: si chiede, oppure vale l'app Tauri dove esiste. Differenze solo per correggere bug (punto 8) o se l'utente le chiede |
| Android | **Slint su Android**, dopo il PC | Stesso core e stessa interfaccia; da verificare già nel prototipo |
| Licenza di Slint | **Royalty-free 2.0** (scelta dell'utente, 16 novembre 2026) | Gratuita per app desktop, telefono e web (non per dispositivi embedded); il codice di Look Ahead resta MIT. Obbligo: il widget `AboutSlint` in una schermata "Informazioni" raggiungibile dal menu principale, oppure il marchio "Made with Slint" sulla pagina pubblica da cui si scarica l'app. Non si possono togliere gli avvisi di licenza dai sorgenti di Slint né esporre le sue API |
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
    la-app/        stato dell'app senza interfaccia (dal 16 novembre 2026: punto 11 G, passo 5)
  native/          interfaccia Slint (desktop e telefono): chiama la-app direttamente
  app/             app Tauri + Svelte: riferimento finché native/ non ha tutte le funzioni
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
| Avvio fino al primo contenuto | 1,20 s | meno di 0,25 s su questo PC, meno di 1 s su un PC lento |
| Memoria a riposo | 279 MB in 4 processi | meno di 100 MB, contando tutti i processi |
| Dopo una solve | 20,8 ms con 4.100 solve nella sessione | meno di 5 ms con 100.000 |
| Installer | 27 MB | meno di 15 MB |

I valori dell'app Python sono mediane misurate il 15 novembre 2026 su questo PC (che non è lento)
con `tools/misura_python.py`, a disco già caldo. La finestra vuota della nuova app occupa 39 MB nel
processo principale, senza contare i processi della WebView: il confronto vero si fa a parità di
funzioni e contando tutti i processi. L'app Tauri del 16 novembre arriva al primo contenuto in
0,94-1,04 s, dopo i passi 1-3 del punto 11 G in 0,51 s; gli obiettivi di avvio e memoria qui
sopra valgono per l'interfaccia nativa.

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

### Fase 3b — Interfaccia nativa (dettagli al punto 11, sezione G)
- Avvio sistemato nel core (vale per entrambe le interfacce), prototipo Slint che conferma la
  scelta con le misure, stato dell'app spostato in `crates/la-app`, poi le schermate rifatte in
  Slint nello stesso ordine della fase 3.
- **Fatto quando:** l'app nativa ha tutte le funzioni dell'app Tauri, rispetta gli obiettivi di
  velocità del punto 3 e `app/` si può togliere.

### Fase 4 — Supabase (dettagli al punto 6)
- **Fatto quando:** due dispositivi con lo stesso account convergono agli stessi dati dopo
  modifiche fatte offline su entrambi, e un secondo account non riesce a leggere nulla del primo.

### Fase 5 — Rilascio per PC
- Installer firmato, aggiornamento automatico, import guidato dei dati di `%APPDATA%\LookAhead`
  (la cartella vecchia non viene mai modificata).
- Periodo di prova con le due app affiancate; l'app Python si ritira dopo.

### Fase 6 — Android (dettagli al punto 7)

## 5. Redesign

> **Per l'interfaccia nativa (17 novembre 2026).** Schermata principale e impostazioni copiano
> l'app Tauri, cioè questo punto e la sezione C del punto 11, con due eccezioni prese dall'app
> Python: il carattere del tempo e le etichette PB a destra del tempo. Profilo e grafico grande
> copiano invece l'app Python (`docs/ui-attuale/`). Sempre ammessi: sfocatura delle superfici
> semitrasparenti (frosted), animazioni, piccoli ritocchi che tolgono affollamento.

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
  Nota dell'utente: prima di cambiare qualcosa mostrami una preview con 3 proposte, dopo la
  conferma mia cambia.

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
- Con i principi di `mobile-native` (la skill è scritta per il web, i principi valgono anche in
  Slint): aree sicure, bersagli da almeno 44 px, nessun ritardo al tocco, schermo sempre acceso
  durante la solve, vibrazione a partenza e stop.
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
- **WebView:** il rischio si è avverato. L'avvio non scende sotto ~0,45 s (punto 11 G), da qui il
  passaggio a Slint con lo stesso core.
- **Interfaccia nativa:** tutte le schermate da rifare, subito dopo la grafica nuova. Slint non ha
  un canvas né il CSS: grafici, anteprima dei puzzle, sfocature e menu vanno disegnati in Rust o
  costruiti a mano. Slint e winit non danno l'istante dell'evento tastiera, che serve al timer
  (punto 3, prima regola): va misurato nel prototipo. Inserimento del testo, accessibilità e
  caratteri di ripiego sono meno maturi che in un browser. Licenza: royalty-free, con
  l'attribuzione (punto 1).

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
- **Stato dell'app** (`lookahead/crates/la-app/src`, fino al 16 novembre in
  `app/src-tauri/src`), senza interfaccia: lo usano l'app Tauri (`app/src-tauri/src/lib.rs`,
  comandi) e quella nativa (`native/`, chiamate dirette):
  - `core.rs`: sessioni, solve, scramble, timer, classifica dei record, ricerca, tempi di una
    media, notifiche, ricostruzioni, Stackmat, import (app Python, csTimer), impostazioni;
  - `core/training.rs` (Algorithm trainer), `core/competition.rs` (gara), `core/goals.rs`
    (obiettivi), `core/space.rs` ("Il tuo spazio"), `core/profile.rs` (Profilo),
    `core/backup.rs` (backup e ripristino);
  - `preview.rs` (forme dei puzzle e disegni di Square-1 e Clock), `audio.rs` (ingresso audio
    dello Stackmat, `cpal` 0.18), `scrambles.rs` (scorta di scramble in un thread);
  - nell'app Tauri resta solo `lib.rs`: comandi, tick del timer, ascolto dello Stackmat.
  - In più dal 16 novembre: `core/chart.rs` (confronto tra sessioni, statistiche dell'intervallo
    visibile, distribuzione dei tempi), `core/personal.rs` (nome, bio, immagine del profilo e di
    sfondo), `core/images.rs` (le immagini sono file accanto al database: dati del dispositivo),
    giri delle mosse in `preview.rs` (`recon_turns`).
  - Si provano con `cargo test -p la-app`: 29 test in `tests/core.rs`, 3 in `tests/giri.rs`,
    8 in `tests/profilo.rs`, più quelli dei moduli.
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

### Ordine deciso (15 novembre 2026, aggiornato il 16)

Il 15 novembre: grafica, poi Supabase, poi telefono. La grafica è stata fatta il 16. Dal 16
novembre, con il passaggio all'interfaccia nativa (sezione G):

1. **Avvio nel core** (sezione G, passi 1-3): serve con qualsiasi interfaccia. Fatto il 16
   novembre: da ~1 s a 0,51 s.
2. **Prototipo Slint** (sezione G, passo 4): conferma la scelta con le misure. Fatto il 16
   novembre: Slint con il disegnatore software, cifre a schermo in 157 ms e 43 MB. Resta
   Android (licenza scelta: royalty-free).
3. **Interfaccia nativa** (fase 3b; sezione G, passi 5-7). In corso dal 16 novembre: stato
   dell'app in `crates/la-app` (passo 5, fatto) e prima schermata nativa (passo 6, due pezzi).
   Aspetto: schermata principale e impostazioni come l'app Tauri, Profilo e grafico grande come
   l'app Python (scelte dell'utente del 17 novembre, punto 6 della sezione G); poi le funzioni che mancano
   (passo 6, "Prossimo passo").
4. **Supabase** (fase 4): dopo la nativa, così le schermate di accesso si fanno una volta sola.
5. **Telefono** (fase 6), con Slint.

Le funzioni che mancano (sezione A) si portano direttamente nella nativa, dove riguardano
l'interfaccia; le scelte della grafica (sezione C) restano da fare con l'utente e valgono anche
lì. Il rilascio per PC (fase 5) viene quando l'app nativa è pronta a sostituire quella Python.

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

> **Non è il riferimento della nativa.** **L'app nuova (nativa, in Rust) deve essere praticamente identica all'app Python, anche graficamente** (richiesta dell'utente, 16 novembre 2026): quello che segue vale per l'app
> Tauri. Le scelte ancora aperte qui (versione "Piatta", spazio al centro...) non si portano.

- **Linguaggio:** resta Svelte 5 + TypeScript con CSS semplice e variabili (token), senza
  librerie di componenti: è già nello stack, pesa poco nella WebView e lascia il pieno controllo
  di movimento e tastiera. Scartati: interfacce native in Rust (Slint, egui: si rifarebbe tutto
  e non varrebbero per il telefono), React (nessun vantaggio qui), librerie di componenti (stile
  da combattere). **Cambiato il 16 novembre 2026:** si passa a Slint per l'avvio (sezione G);
  Slint compila anche per Android, quindi l'obiezione sul telefono non vale. Le regole di
  `DESIGN.md` restano e si traducono da CSS a Slint.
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
  **Corretto la sera stessa:** i "0,36 s di primo caricamento della pagina" erano il thread
  principale fermo a costruire le tabelle del 3x3; ripartizione vera nella sezione G.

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

- Con l'interfaccia nativa (sezione G) i dati del Profilo in Rust servono ancora; i mattoni
  Svelte non si finiscono: le pagine si costruiscono direttamente in Slint.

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

- Il core e il guscio (`core.rs`, da spostare in `crates/la-app`) non dipendono dal PC: servono
  l'interfaccia Slint per schermi piccoli (navigazione in basso, timer a tutto schermo con il
  tocco) e le parti del sistema.
- Da verificare su un telefono vero: precisione del tempo al tocco, Stackmat dall'ingresso
  audio (`cpal` su Android), schermo acceso durante la solve, vibrazione.
- `save_download`, la stampa del foglio e la cartella dei dati vanno adattate ad Android.

#### G. Avvio e interfaccia nativa (deciso il 16 novembre 2026)

**Misure.** Eseguibile ottimizzato del 16 novembre, su una copia dei dati veri importati (3.357
solve nella sessione aperta, sfondo 3840 × 2160), 15 avvii a disco caldo: dal lancio al primo
contenuto **0,94-1,04 s**. La porta di debug non cambia i numeri (provato con e senza i
parametri che Tauri passa di solito alla WebView2).

| Fase | Tempo | Cosa succede |
|---|---|---|
| Lancio → la WebView comincia a caricare la pagina | ~420 ms | ~100 ms prima che parta il processo della WebView2 (da capire), poi i suoi processi: GPU, rete, pagina |
| Richiesta della pagina → HTML arrivato | **~330 ms** | il thread principale è fermo in `setup` |
| HTML → risposta di `boot` | ~70 ms | script in due giri (JS e CSS della schermata si chiedono solo dopo l'avvio di SvelteKit), poi `boot` in 25 ms |
| `boot` → primo contenuto | ~130 ms | Svelte disegna tutta l'interfaccia; nello stesso momento arriva lo sfondo |

**Causa principale.** `Core::open` dura 530-660 ms, ma il lavoro vero (database, sessioni,
statistiche) è ~40 ms. Il resto: `Core::with_db` → `new_scramble` → `Scrambles::take` trova la
scorta vuota e genera subito uno scramble del 3x3, che costruisce le tabelle del two-phase
(`cube3::tables`, ~500 ms) e cerca per almeno 25 ms (`TIME_MIN`). Tauri esegue `setup` sul
thread principale dopo aver creato la finestra, e la WebView2 chiede ogni file (anche
`index.html`) a quel thread: aspetta tutto.

**Altro trovato.** `boot` pesa 965 KB, quasi tutto le righe della sessione aperta. Lo sfondo da
1,9 MB passa per l'IPC come stringa base64 da 2,5 MB subito dopo `boot`. Ricaricando la pagina
a caldo il primo contenuto arriva in 80-110 ms: la pagina in sé costa poco.

**Strumenti usati** per questa misura di partenza (provvisori, non nel progetto): fasi dai tempi
delle risorse della pagina (anche le chiamate IPC compaiono come risorse), profilo della pagina
con il tracciamento della WebView, banco di prova in Rust che misura `Core::open` e `boot`. Dal
passo 1 le fasi le dà la cronologia dell'avvio.

**Decisione.** Interfaccia nativa in Rust, con lo stesso core. Con la WebView2 il pavimento è
~0,45 s (avvio della WebView più ~80 ms di pagina); un'interfaccia nativa dovrebbe arrivare a
0,1-0,2 s e a 30-60 MB invece di 150-250 MB (stime da confermare con il prototipo). Libreria:
**Slint** (linguaggio dichiarativo vicino a Svelte, compila per Android). Scartati: egui (Android
sperimentale, ridisegna tutto a ogni fotogramma), iced (niente telefono), C# e C++ (guadagno
uguale o minore, più un ponte verso il core in Rust).

**Passi, in ordine.**

1. **Cronologia dell'avvio — fatto il 16 novembre.** Con `LOOKAHEAD_AVVIO=<file>` l'app scrive
   le tappe (`app/src-tauri/src/avvio.rs`): `main`, `setup` (finestra e WebView già create),
   `core_inizio` / `core_fine`, `scramble_salvato` / `scramble_atteso`, `pagina_inizio` /
   `pagina_fine`, `boot_chiesto`, `boot`; la pagina manda le sue con il comando `app_ready`
   (`pagina_origine`, `script`, `fcp`, `contenuto` = due fotogrammi dopo `boot`).
   `tools/misure/misura_avvio.ps1` le stampa in ms dal lancio, con le mediane, senza porta di
   debug. Si tiene anche nell'app nativa.
2. **Tabelle fuori dall'avvio — fatto il 16 novembre.**
   - Lo scramble mostrato (con precedenti e successivi) e la scorta degli eventi si salvano in
     `meta` (chiave `scrambles`, valore del dispositivo, come `scrambles.json` dell'app Python)
     subito dopo ogni cambio, e alla chiusura la scorta generata nel frattempo: uno scramble
     preso dalla scorta non torna mai. All'avvio torna lo scramble lasciato, se è ancora della
     sessione aperta (stesso evento, oppure un caso ancora scelto con gli stessi colori).
   - Senza scramble salvato (primo avvio) `Core::open_with` non genera: lo scramble resta vuoto,
     la pagina scrive "Generazione scramble…", il thread della scorta avvisa appena è pronto
     (`Core::scramble_ready`, evento `scramble`). Il timer funziona lo stesso, come nell'app
     Python; lo scramble non compare mai durante una solve. Misurato: arriva prima del primo
     contenuto (le tabelle si costruiscono mentre nasce la WebView).
   - `Core::open` e `Core::with_db` (test, strumenti) generano ancora subito, come prima.
   - Prima costruzione dei risolutori misurata: 3x3 e derivati (BLD, LSLL, Corners / Edges,
     casi del trainer) ~300 ms, Skewb ~500 ms, 2x2 e 2x2 senza barre ~195 ms, Pyraminx ~50 ms,
     Square-1 ~27 ms, 4x4 / Megaminx / Clock niente. Deciso: niente file delle tabelle; dopo il
     primo disegno il thread della scorta prepara uno scramble per ogni evento
     (`Scrambles::warm`), così anche il primo cambio di evento non fa aspettare.
3. **Core aperto in parallelo alla finestra — fatto il 16 novembre.** Il thread `apertura` parte
   all'inizio di `setup` (non di `run()`: serve il percorso dei dati di Tauri, e il core è
   pronto ~20 ms dopo, molto prima che la pagina chieda `boot`). I comandi aspettano il core
   (`Shared`, `with`). Rifornimento della scorta, riscaldamento dei risolutori e ascolto dello
   Stackmat partono con `app_ready` (o dopo 3 s se la pagina non lo manda). **Non fatto:** lo
   sfondo ridotto alla misura dello schermo (serve anche alla nativa: si fa lì).

   **Esito dei passi 1-3** (eseguibile ottimizzato, copia dei dati veri, mediane di 6 avvii a
   disco caldo, in ms dal lancio): `main` 22, finestra e WebView 309, core 329, pagina 301,
   script 360, `boot` 377, **primo contenuto 509** (prima 940-1.040). Con la porta di debug e
   lo stesso metodo della misura di partenza: 498-546. Con dati vuoti (primo avvio): 497. Il
   primo avvio di un eseguibile appena compilato resta sopra il secondo (1,2 s: l'antivirus lo
   controlla). Ciò che resta è quasi tutto la WebView2: ~300 ms per nascere, ~60 ms per la
   pagina, ~130 ms dal `boot` al primo contenuto.
4. **Prototipo Slint** in una cartella a parte, prima di riscrivere:
   - finestra della misura dell'app con lo sfondo del tema, cifre del timer, lista
     virtualizzata delle 3.357 solve vere lette dal database, barra spaziatrice che avvia e
     ferma il timer del core;
   - misure: avvio a freddo e a caldo fino al primo contenuto (obiettivo meno di 0,25 s su
     questo PC), memoria (meno di 60 MB), lista e grafico con 100.000 solve al ritmo dello
     schermo, ritardo dell'istante del tasto (Slint e winit non danno il timestamp
     dell'evento: confrontarlo con `GetMessageTime` di Windows), compilazione e avvio su
     Android;
   - licenza di Slint: da leggere e scegliere prima di scrivere codice (licenza gratuita per
     app desktop e mobili con attribuzione, GPL o commerciale);
   - se il prototipo non rispetta gli obiettivi si resta su Tauri e si fanno i passi solo per
     la WebView elencati qui sotto.

   **Fatto il 16 novembre** in `lookahead/prototipo-slint/` (workspace Cargo a parte: non entra
   in `cargo test --workspace`; Slint 1.19.0). Usa `la-core`, `la-store` e `la-scramble`
   direttamente, senza Tauri. Contiene:
   - la finestra con le colonne;
   - pannelli "di vetro": lo sfondo è sfocato una volta in Rust e ogni pannello ne mostra la
     sua parte, quindi nessun filtro a ogni fotogramma;
   - lo scramble salvato dall'app;
   - il tempo, con il timer di `la-core` sulla barra;
   - la lista virtualizzata (modello che fa solo le righe visibili);
   - il grafico disegnato in Rust: singoli a punti, ao12 a colonnine M4, record; trascinamento,
     rotella, riquadro sotto il mouse senza ridisegnare.

   Variabili d'ambiente e misure automatiche in `src/main.rs`. Avvio misurato da fuori con
   `tools/misure/misura_schermo.ps1` (dal lancio a quando le cifre del tempo sono sullo
   schermo, uguale per Tauri e Slint), schermata con `prototipo-slint/foto.ps1`.

   | Misura (questo PC, copia dei dati veri) | Tauri dopo i passi 1-3 | Slint + FemtoVG (OpenGL) | **Slint + disegnatore software** | Obiettivo |
   |---|---|---|---|---|
   | Cifre del tempo sullo schermo (mediana di 5 avvii a caldo) | 537 ms | 342 ms | **157 ms** | < 250 ms |
   | Memoria, tutti i processi (working set / privata) | 571 / 350 MB in 8 processi | 213 / 139 MB | **43 / 22 MB** | < 60 MB |
   | Grafico con 100.000 solve, passi da 4 ms, finestra ingrandita | (7 ms, 3.357 solve) | 8,2 ms a passo (aspetta lo schermo) | **6,3 ms** a passo, peggiore 7,4 | ritmo dello schermo |
   | Disegno del grafico in Rust, 100.000 solve | - | 0,33 ms | 0,32 ms | - |
   | Ridisegno di tutta la finestra 1920 × 1080 | - | 8,2 ms | 14,5 ms (~69 al secondo) | - |
   | Barra: da `SendInput` al gestore, stop della solve (12 prove) | non misurato | mediana 0,8, peggiore 4,5 ms | **mediana 0,6, peggiore 2,1 ms** | - |
   | Eseguibile | 8,7 MB | 12,9 MB | 12,9 MB | - |

   Esito e scelta: **Slint con il disegnatore software** rispetta gli obiettivi di avvio e di
   memoria; FemtoVG no.
   - FemtoVG perde ~100 ms tra il primo disegno e lo schermo.
   - Con FemtoVG il thread dell'interfaccia aspetta il refresh dello schermo dopo ogni
     fotogramma: un tasto che arriva in quel momento si vede fino a un refresh dopo.

   **Restano aperti:**
   - **Ridisegni di tutta la finestra** (dissolvenze, ridimensionamento, cambio di tema) a
     ~69 al secondo a 1920 × 1080; a 2560 × 1440 si stimano ~40 (non misurato). Rimedi:
     niente animazioni a tutta finestra (già una regola di `DESIGN.md`), sfondo salvato già
     alla misura della finestra, poi misurare a 2560 × 1440.
   - **Istante dei tasti:** un hook di tastiera a basso livello installato dal processo non
     veniva chiamato per i tasti iniettati con `SendInput`, quindi il ritardo è misurato da
     `SendInput`. Il ritardo della tastiera (USB) viene prima e vale per ogni app. Da
     provare con la barra vera, e da capire se la WebView usa l'istante del sistema.
   - **Android:** né compilato né provato. Android Studio non è installato; serve prima di
     decidere per il telefono.
   - **Licenza di Slint:** scelta il 16 novembre, royalty-free 2.0 (punto 1). Nell'app nativa
     il widget `AboutSlint` va in Impostazioni → Informazioni (con le fonti dei set del
     trainer), raggiungibile dalla schermata principale; al rilascio (fase 5) anche il marchio
     "Made with Slint" sulla pagina da cui si scarica.
   - **Disegnatore Skia:** non provato. Richiede binari precompilati scaricati durante la
     compilazione.
5. **Stato dell'app in un crate** `crates/la-app` — **fatto il 16 novembre.** `core.rs`,
   `core/*.rs`, `preview.rs`, `scrambles.rs`, `audio.rs` e `avvio.rs` sono passati lì con i
   loro test (`tests/core.rs`, `giri.rs`, `profilo.rs`); l'app Tauri li riesporta
   (`pub use la_app::{...}` in `lib.rs`), quindi i suoi comandi non sono cambiati. In più
   `Core::audio_config` (prima in `lib.rs`), che serve a entrambe le interfacce.
6. **Interfaccia nativa** in `lookahead/native/`: stesse schermate e stesse regole di
   `DESIGN.md` (token, spazi, movimento, tastiera, grafici), tradotte da CSS a Slint. Il core si
   chiama direttamente, senza IPC. Ordine come la fase 3: timer e lista; dettaglio; Stackmat,
   trainer e gara; grafici e Profilo; impostazioni; import e backup. Grafici e anteprima dei
   puzzle disegnati in Rust (immagine o percorsi di Slint), con la regola di oggi: il mouse non
   ridisegna i dati. Testi da `lib/i18n.ts` alle traduzioni di Slint o a Rust.

   **Primo pezzo — fatto il 16 novembre** (`native/`, membro del workspace, eseguibile
   `lookahead.exe`, solo il disegnatore software di Slint):
   - core aperto nel thread `apertura` mentre nasce la finestra; scorta degli scramble,
     tabelle dei risolutori, Stackmat e foto di sfondo dopo il primo giro del ciclo degli
     eventi; scramble mancante all'avvio dal listener di `la-app`;
   - stessa cartella dei dati dell'app Tauri (`%APPDATA%\it.lookahead.app`, o
     `LOOKAHEAD_DATA_DIR`): le due app leggono lo stesso database;
   - aspetto dalle impostazioni (`src/tema.rs`: colori del tema e cambiati a mano, bagliori,
     opacità dei pannelli, raggi, caratteri del tempo e dello scramble), foto di sfondo con il
     vetro dei pannelli (`src/sfondo.rs`), testi in italiano e inglese (`src/testi.rs`);
   - schermata: evento (menu con tutti gli eventi), nome della sessione, statistiche, lista dei
     tempi virtualizzata con PB, annulla / ripeti, scramble con precedente / prossimo, tempo con i
     colori del timer al centro della finestra, ao5 e ao12, tempo del timer sotto il tempo,
     dettaglio della solve scelta (o dell'ultima) con +2, DNF ed elimina; colonne nascoste
     durante la solve (`hide_while_timing`), che tornano sfumando;
   - tasti come `+page.svelte`: barra, qualsiasi tasto ferma la solve, Esc (annulla la solve o
     toglie la scelta), Ctrl+Z / Ctrl+Y; la finestra che perde la tastiera chiama `Core::blur`;
     tick ogni 8 ms solo mentre serve; Stackmat con l'istante del pacchetto portato
     sull'orologio del timer anche se la coda verso l'interfaccia ritarda;
   - schermate senza finestra: `LOOKAHEAD_FOTO=<png>` (e `LOOKAHEAD_FOTO_SOLVE=<ms>` per una
     solve con la barra prima della foto, `LOOKAHEAD_FOTO_MISURA=<l>x<a>`), utili anche mentre il
     PC è in uso; provata così una solve completa (riga nuova, PB, statistiche, scramble nuovo).

   **Secondo pezzo — scritto il 16 novembre, compila senza avvisi, NON ancora guardato né
   committato** (interrotto mentre si scattavano le schermate di prova):
   - `ui/componenti.slint`: token (`Tema`), testi (`Testi`), `Bottone`, `Pannello`, `Campo`
     (campo di testo con `valore` iniziale, `svuota`, `ripristina`), `ElencoMenu` (voci con
     icona, nota, gruppi, separatori), `Finestra` (domanda: conferma o testo, Invio / Esc),
     `Avviso` (in basso, con azione);
   - `ui/icone.slint`, generato da `tools/icone_slint.py` dalle icone di `Icon.svelte` (60 icone;
     non si modifica a mano). **Da rifare con le icone dell'app Python** (vedi sotto);
   - `ui/app.slint` rifatto: menu di evento e sessione, menu "altro" (nuova, rinomina, elimina
     con conferma), Timer / Manuale, stato dello Stackmat, ricerca nella lista, grafico piccolo
     (`src/grafico.rs`: ultime 100 solve, PB e DNF), DNF senza tempo (solo con lo Stackmat
     collegato), precedente / prossimo / concentrazione accanto allo scramble, clic sullo
     scramble (copia, prossimo o niente: `scramble_click`), record sotto lo scramble per
     `notification_seconds`, inserimento manuale al posto del tempo, ao5 e ao12 dell'ultima
     solve, suggerimento con meno di 5 solve, commento nel dettaglio, penalità sotto il tempo in
     concentrazione;
   - `src/app.rs`: stato dell'interfaccia e risposte ai gesti (prima in `main.rs`), avvisi
     (errori, ispezione 8 / 12 s con beep, Stackmat, "Solve eliminata" con Annulla, "Copiato");
     `src/sistema.rs`: appunti e beep (Windows); `src/testi.rs`: le frasi di `i18n.ts` usate;
   - `src/foto.rs`: `LOOKAHEAD_FOTO_PASSI` (gesti prima della schermata: `solve:<ms>`,
     `tasto:f`, `sessione:rinomina`, `cerca:<testo>`, `scegli:<riga>`, `elimina`,
     `metodo:manual`...). Lo script di prova usato (non nel progetto) copiava i dati in una
     cartella temporanea e lanciava l'eseguibile con questi passi.

   **Terzo pezzo — 16 novembre (sera): schermata principale rifatta sull'app Python.** Superato
   il 17 novembre: la schermata principale è tornata come l'app Tauri (sotto, "Schermata
   principale come l'app Tauri"); di questo pezzo restano anteprima del puzzle, tempo grande e
   "Il tuo spazio".
   Guardata a fianco della schermata Python (`docs/ui-attuale/01-timer.png`, 2000 × 1125 a
   scala 1,25: `LOOKAHEAD_FOTO_SCALA=1.25`); posizioni di didascalie, campi e righe entro pochi
   pixel. Compila senza avvisi; non committato.
   - Token e componenti ripresi dal QSS di `theme.py` (`ui/componenti.slint`); icone e
     immagini degli eventi generate dall'app Python (`tools/icone_slint.py` scrive anche
     `ui/immagini.slint`); dati e gesti in un globale (`ui/dati.slint`, `Dati`), così ogni
     riquadro è un componente che la disposizione può spostare.
   - Colonne come `responsive.plan_side` (tre colonne): statistiche sopra la lista se ci stanno,
     altrimenti sotto il dettaglio, o in una scheda; il dettaglio si misura senza le righe che
     dipendono dalla solve (misure della ricostruzione, righe in più di commento e
     ricostruzione), come `_side_heights`.
   - Spaziature dei layout come Qt: `addSpacing(n)` aggiunge n una volta sola (la spaziatura non
     si raddoppia attorno allo spazio): nel dettaglio la colonna ha spaziatura 0 e gli spazi
     sono scritti uno per uno.
   - Scramble come `ScrambleText`: il carattere si riduce fino al minimo, poi a capo bilanciato
     (`testi::a_capo`, larghezze contate in caratteri: il carattere dello scramble è a
     larghezza fissa). Intestazioni delle tabelle alte 31 px (`QHeaderView` con il QSS);
     colonne vuote della lista con "-"; dettaglio con data lunga, etichette PB4 singolo su
     fondo giallo, ricostruzione con mosse, TPS e "non risolve lo scramble".
   - Il QSS dell'app Python vince su `set_fonts`: le caselle del dettaglio (scramble e
     ricostruzione) usano il carattere dell'interfaccia, non quello dello scramble. Lo stesso
     nella nativa.

   **Anteprima del puzzle (16 novembre, notte).** `native/src/puzzle.rs` è il porting di
   `PuzzleView` (`ui/puzzle_view.py`) e dei disegni di `ui/puzzle_draw.py`: vista 3D con ombra,
   ombreggiatura delle facce e prospettiva, net 2D, Square-1 in 3D (ordine per piani
   separatori) e dall'alto, Clock; disegnati con tiny-skia (la versione che Slint usa già) in
   un'immagine. Forme e stati da `la_app::preview`. `native/src/app/cubo.rs`: colori come
   `preview_colors` (lettere dell'allenamento, LSLL con il giallo sopra), rotazione automatica
   (33 ms, ferma in `hold` / `ready` / `insp_pending` e mentre si trascina), frecce (giro sine
   out di `preview_arrow_ms`, poi pausa di `preview_arrow_pause`), trascinamento a 0,6°/px,
   doppio clic = vista iniziale, ritorno animato dopo la solve (`preview_reset_after_solve`),
   ombra 110 / 45 secondo lo sfondo. In `app.slint` l'area del tempo segue `TimerStage.relayout`
   (cubo a sinistra, 2D / 3D sotto, casella manuale con il tempo del timer a destra; il cubo
   sparisce in ispezione e solve). Schermate: passi `evento:<id>`, `cubo:<2d|3d>`,
   `tasto:destra` in `LOOKAHEAD_FOTO_PASSI`. A 2000 × 1125 (scala 1,25) cubo, 2D / 3D e tempo
   stanno entro pochi pixel dall'app Python. Manca solo il tooltip sul cubo e la sfumatura con
   cui il cubo torna dopo la solve (animazioni, più avanti).

   **"Il tuo spazio" (16 novembre, notte).** `native/ui/spazio.slint` è il `Dashboard` di
   `ui/personal.py`: didascalia e "Personalizza", righe di riquadri da `dashboard_widgets` (streak
   e "rispetto al solito" affiancati: il confronto largo quanto la sua didascalia, come nella
   griglia di Qt; obiettivi con stretch 2), bordo dell'accento sotto il mouse. Dati e gesti in
   `native/src/app/spazio.rs`: fiamma dalla striscia di `assets/flame.png` (decodificata in un
   thread, colorata come il `Multiply` + `DestinationIn` di Qt, 90 fotogrammi a 30 al secondo,
   al clic e alla prima solve del giorno, solo con `streak_animation`), confronto con il
   riferimento di `improvement_ref` (clic destro: menu dei riferimenti), attività di 53
   settimane (colonne quante ne stanno, intensità sulla giornata più piena di sempre), obiettivi
   dell'evento e della sessione aperti (`Core::space_goals`, conto alla rovescia ogni secondo
   con `Core::goal_countdown`, × per archiviare i non raggiunti). Nel core: `space_weeks` e
   `busiest_ever`, `delta_value`. Colonna destra come `plan_side`: resto (statistiche se non
   stanno a sinistra, poi lo spazio alto 340) in fondo se ci sta, altrimenti in schede sotto il
   dettaglio (pagina utile di almeno 200), altrimenti tutto in schede; nella scheda lo spazio è
   alto tra 300 e 400 e scorre. Schermate: passi `scheda:spazio` e `obiettivo:<GoalForm>`. A
   2000 × 1125 e 2000 × 1625 (scala 1,25) riquadri, fiamma e attività stanno entro pochi pixel
   dall'app Python.

   **Grafico piccolo (16 novembre, notte).** Superato il 17 novembre da `native/src/compatto.rs`
   (sotto); `grafico.rs` resta per i pezzi comuni a grafico grande e Profilo.
   `native/src/grafico.rs` è `_paint_simple` di
   `SessionChart` compatto, disegnato con tiny-skia: tutte le solve (non più le ultime 100), y
   tra minimo e 98,5° percentile con l'8% di margine e al massimo 3 righe (`nice_ticks`,
   `fmt_tick`), numeri delle solve sull'asse x (`fmt_count`), singoli grigi (tratto da un pixel
   del dispositivo se densi), ao12 e ao5 sopra, retta di tendenza con `chart_trend`, DNF
   all'altezza del tempo del timer e PB come pallini con l'anello, decimazione M4. Le scritte
   degli assi e il tooltip della solve sotto il mouse (`_draw_simple_hover`) sono elementi di
   Slint; il margine sinistro viene dalla scritta più larga misurata da Slint
   (`AppWindow.grafico-sinistra`). Dati e tooltip in `native/src/app/andamento.rs`; nel core
   `Core::chart_raws` (tempo del timer e +2). Schermate: passo `mouse:x,y`. A 2000 × 1125
   (scala 1,25) il riquadro coincide con l'app Python entro pochi pixel.

   **Tempo grande (17 novembre).** `native/src/tempo.rs` è `TimerDisplay`: il tempo si disegna
   con tiny-skia in un'immagine (contorni dei glifi letti con skrifa dal file del carattere
   trovato da fontique, la libreria di Slint, con la feature `unstable-fontique-012`), celle a
   larghezza fissa come `_cells`, tempo del timer a 0,30 accanto, cifre a sette segmenti
   (`_digit`, segmenti spenti al 7%) e alone come `_glow_layer` (trasparenza ridotta di 4 volte
   per il fattore di scala, `exp_blur` di raggio 80 e ingrandimento bilineare separabile: 2,4 ms
   a 250 px, una volta per cambio di stato; senza alone 1,2 ms a 400 px, ogni centesimo durante
   la solve). Carattere come Qt su Windows: "Segoe UI Variable Display" ha solo Regular e Bold
   per GDI, quindi il peso 600 diventa 700 (`peso_qt`) e la grandezza ottica è quella
   dell'istanza "Display" (fontique da solo prendeva il file variabile a coordinate predefinite:
   cifre sottili). `native/src/app/tempo.rs` ridisegna solo se cambia qualcosa. In `app.slint`
   la grandezza segue `TimerStage.relayout` (accanto al cubo `min(H × 0,36, 250)`, da solo
   0,72 dell'altezza, 0,62 con i sette segmenti, entro il 96% della larghezza) e il passaggio
   dalla grandezza accanto al cubo a quella piena (solve e ispezione) è animato (260 ms,
   curva che rallenta: miglioria ammessa, nell'app Python era un salto); l'immagine disegnata
   alla grandezza finale si scala durante l'animazione. Durate del movimento come `motion.py`
   in `Tema` (`svelto` 150, `normale` 260, `lento` 460 ms, per `animation_speed`, zero con le
   animazioni spente). Passi `giu:spazio` / `su:spazio` per fotografare barra tenuta e corsa.
   Dettaglio della solve: le etichette (PB singolo, PB2 ao5, caso) stanno a destra del tempo,
   una sotto l'altra, non su una riga a parte (richiesta dell'utente; nella lista erano già a
   destra come `RankDelegate`).

   **Schermata principale come l'app Tauri (17 novembre).** Richiesta dell'utente: la schermata
   "era meglio prima, come il riferimento" (la schermata Tauri allegata il 16 novembre), fin nei
   minimi dettagli, tranne il carattere del tempo (resta quello dell'app Python, `src/tempo.rs`)
   e le etichette PB (pastiglie a destra del tempo, come nell'app Python).
   - Mattoni e token di `app.css` in `native/ui/casa.slint` (globale `Stile`, scritto da
     `src/tema.rs` come `lib/theme.ts`; `.panel`, pulsanti, `.ghost`, `.small`, `.icon-btn`,
     `Select`, `Menu`, `Segmented`, campi); colonna sinistra (`Controls.svelte`,
     `StatsPanel.svelte`, `TimesList.svelte`, grafico piccolo) in `ui/sinistra.slint`; centro
     (`Stage.svelte`: scramble, puzzle a sinistra del tempo, ao5 e ao12 sotto, il tempo sul centro
     della finestra) in `ui/centro.slint`; dettaglio (`SolveDetail.svelte`) in
     `ui/dettaglio.slint`; icone Lucide dell'app Tauri in `ui/simboli.slint`, generate da
     `tools/icone_tauri_slint.py` (corretto: un percorso che comincia con `m` dopo un altro
     percorso si spostava dal punto sbagliato, e le icone "x" e "cerca" uscivano rotte).
   - Disposizione di `+page.svelte`: a sinistra marchio, controlli, statistiche se ci stanno,
     lista e grafico piccolo; a destra dettaglio e "Il tuo spazio", con le statistiche in una
     scheda quando a sinistra non ci stanno (`SidePanel.svelte`); sotto i 1180 px una colonna
     laterale sola con le schede Tempi / Solve / Statistiche.
   - Grafico piccolo come `SessionChart.svelte` compatto in `native/src/compatto.rs`: ultime
     100 solve, singoli grigi, ao5 e ao12 sopra, tendenza tratteggiata, PB gialli, DNF come croci
     rosse; colonnine piene una per pixel, scritte e riquadro sotto il mouse in Slint.
   - Restano dell'interfaccia nativa: il tempo che cresce in corsa (animato), l'alone, la
     sfocatura dei pannelli. Passi delle schermate nuovi: `imposta:<chiave>=<JSON>`,
     `scheda-dx:<stats|space>`.

   **Impostazioni (17 novembre).** Copia di `SettingsDialog.svelte` dentro `Dialog.svelte`
   ("erano praticamente perfette", richiesta dell'utente): `native/ui/impostazioni.slint`
   (globale `Imp`) e `native/src/app/impostazioni.rs`.
   - Finestra larga fino a 940 px con velo, intestazione con pastiglia, navigazione a gruppi
     con la ricerca (Ctrl+F), una pagina alla volta o, cercando, tutte le voci trovate divise per
     pagina; piè di pagina con "Ripristina questa pagina", "Ripristina tutto" (con conferma) e
     "Chiudi"; Esc chiude. Ogni modifica vale subito (`Core::set_setting`), i numeri al
     rilascio del cursore o all'uscita dal campo.
   - Pagine e voci dalla tabella `GRUPPI` (stesse chiavi, stessi tipi e stesso ordine dell'app
     Tauri); i modelli si aggiornano riga per riga solo dove cambia qualcosa (fuoco e
     trascinamento non si perdono). Controlli: interruttore, tendina, pillole, numero, cursore,
     elenco, pastiglie (medie, riquadri di "Il tuo spazio"), carattere, colori con un selettore
     (quadrato saturazione / valore, barra della tinta, esadecimale), cinque temi a schede,
     sfondo con anteprima, dispositivo e livello dello Stackmat dal vivo, backup e import.
   - Testi dell'app Tauri: `native/src/i18n.rs`, generato da `tools/i18n_nativa.py` da
     `lib/i18n.ts` (570 chiavi; non si modifica a mano). Testi solo della nativa in
     `impostazioni::testo`: `large_view_fullscreen` (Statistiche e grafici: Profilo e grafico
     grande sempre a schermo intero) e la spiegazione del backup (qui si sceglie dove salvarlo;
     nell'app Tauri finiva in Download).
   - File: finestre di Windows per aprire e salvare (`sistema::scegli_file`, in un thread; il
     risultato torna con `sull_app`): immagine di sfondo, backup (esporta, ripristina con
     conferma), import da csTimer. Dopo ripristino e import si ricarica tutta la schermata.
   - Informazioni: logo, versione, testi e fonti dei set, `AboutSlint` (obbligatorio per la
     licenza, non si toglie). `Palette.color-scheme` segue la luminosità del tema, così
     `AboutSlint` si legge anche sui temi scuri.
   - Differenze volute: niente voce "Disposizione (in prova)" (solo dell'app Tauri). Passi delle
     schermate: `impostazioni[:<pagina>]`, `cerca-imp:<testo>`, `imp:<chiave>=<valore>`,
     `clic:<x>,<y>`.
   - Scala dell'interfaccia (`ui_scale`): `native/src/scala.rs`. Fattore della finestra =
     fattore del monitor × scelta, e vale subito, senza il riavvio dell'app Python: un filtro
     sugli eventi di winit (feature `unstable-winit-030`, `on_winit_window_event`) impara il
     fattore del monitor al primo evento della finestra (prima del primo disegno) e a ogni
     cambio di monitor, e manda a Slint `ScaleFactorChanged` + `Resized`. Alla creazione la
     finestra cresce o cala con la scala. Nelle schermate senza finestra il "monitor" è
     `LOOKAHEAD_FOTO_SCALA` (`imp:ui_scale=125` vale subito anche lì).
   - Da fare: ripristino del backup e import da csTimer
     provati solo nel codice e nei test del core, non con le finestre dei file; tema chiaro
     della finestra guardato solo nel codice.

   **Grafico grande (17 novembre).** È la vista "nella finestra" di `ChartWindow`
   (`ui/session_chart.py`): prende il posto delle tre colonne (`Dati.vista == "grafico"`),
   si apre con il pulsante del grafico piccolo, il doppio clic o Ctrl+G, si chiude con Esc o
   "Torna al timer"; F11 o il pulsante "Schermo intero" mettono la finestra a schermo intero
   (richiesta dell'utente), e l'impostazione `large_view_fullscreen` (solo della nativa:
   `settings::NATIVE_DEFAULTS`, aggiunta dopo lo schema esportato dall'app Python) la apre
   sempre così (interruttore in Impostazioni → Statistiche e grafici).
   - (Disposizione superata dal ridisegno del 18 novembre, sotto.) Come l'app Python: titolo e sottotitolo, pannello delle sessioni mostrate
     (riga della sessione aperta, fino a 3 confronti con tendina, × e pillole delle serie,
     "+ Confronta con un'altra sessione"), grafico con intervallo, tendenza, "Mostra tutto",
     "Ultime 100 / 1000", statistiche dell'intervallo visibile e distribuzione a destra da
     1300 px in su, sotto il grafico più in stretto; la pagina scorre.
   - Disegno (`native/src/grafico_grande.rs`, porting di `_paint_full`) con tiny-skia: scala
     dal 98,5° percentile, `nice_ticks` a 8 righe, fascia dei DNF, triangoli fuori scala,
     singoli a punti (timbri preparati su 4 × 4 posizioni sotto il pixel), medie a linee (un
     pixel se dense, tratteggio per la sessione confrontata), PB ad anello, media e retta di
     tendenza con il loro valore, legenda; istogramma a barre arrotondate o a linee con più di
     due sessioni. Scritte, tooltip (riga verticale, punti delle serie, valori) e tabelle sono
     elementi di Slint: il mouse non ridisegna mai l'immagine.
   - Gesti come `SessionChart`: rotella = zoom attorno al mouse (0,8 per tacca), trascinare
     oltre 4 px sposta, doppio clic mostra tutto, clic apre la solve nel dettaglio. Le
     statistiche dell'intervallo si ricalcolano dopo una breve pausa del gesto.
   - Nel core: `Core::chart_full` (sessione aperta prima, serie e PB) e `Core::chart_others`
     (sessioni da confrontare). Stato e gesti in `native/src/app/grafico_grande.rs`,
     interfaccia in `native/ui/grafico_grande.slint` (globale `Grande`).
   - Velocità (eseguibile ottimizzato, 3356 solve vere): 20 ms per il disegno intero, 3,6 ms
     sulle ultime 100; test `disegno_veloce` (3000 solve: 9 ms). Passi delle schermate:
     `grafico`, `confronta`, `ultime:<n>`, `tendenza`, `metrica:<riga>,<serie>`.
   - Da fare: animazione dello zoom e comparsa della vista; tema chiaro guardato solo nel
     codice, non in una schermata.

   **Profilo (17 novembre).** Vista che prende il posto delle colonne come il grafico grande
   (`Dati.vista == "profilo"`), aperta dal pulsante dell'intestazione; Esc o "Torna al timer"
   la chiudono, F11 o "Schermo intero" la mettono a schermo intero, e `large_view_fullscreen`
   vale anche qui. I riquadri attività e streak di "Il tuo spazio" lo aprono su Attività (passo
   delle schermate `carta:<chiave>`). Porting di `ui/profile.py`, `profile_pages.py` e `profile_widgets.py`:
   - intestazione 3:5:3 (immagine del profilo decodificata dai byte del core,
     `Core::profile_image_bytes`, nome e bio; fatti; evento, "Modifica profilo · Obiettivi");
   - pagine Record (riquadri cliccabili, storico dei PB con tendenza, medie e progressi,
     conteggi, tabella), Andamento (pillole delle serie, linee nel tempo, istogrammi per
     anno), Confronto tra periodi (due periodi scelti con le preimpostazioni o con un
     calendario, riquadri, tabella e istogramma sovrapposto; colore B = `tavolozza[1]` come
     `palette[1]` dell'app Python) e Attività (calendario, giorni della settimana, ore,
     rendimento); Riepilogo presente ma vuoto (richiesta dell'utente: va ripensato);
   - righe adattive come `ResponsiveRow` (`profilo::colonne`, con test), grafici disegnati con
     tiny-skia (`native/src/grafici.rs`), tooltip in Slint: il mouse non ridisegna.
   - File: `native/src/app/profilo.rs` (stato, dati, disegni, tooltip), `native/ui/profilo.slint`
     (globale `Profilo`). Passi delle schermate: `profilo`, `pagina:<id>`, `record:<tipo>`,
     `gruppo:<id>`, `anno:<id>`, `periodo:<a|b>,<preimpostazione>`,
     `giorno:<a0|a1|b0|b1>,<AAAA-MM-GG>`.
   - Velocità (eseguibile ottimizzato, ~7600 solve): apertura 5,6 ms, dati di una pagina 2-3 ms,
     ogni grafico 0-4 ms.
   - Differenze volute: il giorno del confronto si sceglie in un calendario a tendina sotto il
     pulsante, non in una finestra (`pick_date`); niente scritta "Clicca un giorno per aprirne
     il riepilogo" (affollamento, e il riepilogo è vuoto).
   - Da fare: zoom del grafico dello storico (oggi vista intera e tooltip), "Modifica profilo ·
     Obiettivi" (porta all'avviso "non ancora"), riga dello scarto in grassetto nei riquadri.

   **Correzioni e ridisegno del 18 novembre.** L'utente ha mandato una cartella di correzioni e
   di bozzetti in HTML (`fixes`: bug, funzioni mancanti, ridisegni). Fatto, non committato:
   - bug: DNF piccolo come il suo testo, e anche con il timer da tastiera (non solo con lo
     Stackmat); pulsante per tornare all'ultima solve centrato; 2D / 3D con il suo margine e
     fermo nello stesso posto in tutte e due le viste; tempo in corsa dello Stackmat centrato
     (cresce verso sinistra: `tempo.rs`, ancora `ax = x0`); misure della ricostruzione che vanno
     a capo; vetro dei pannelli liscio (`sfondo.rs`: immagine larga 960 px, `fast_blur` 11);
     grafico piccolo, cubo e tempo ridisegnati quando cambiano scala o monitor
     (`scala::al_cambio` → `App::ridisegna_scala`); grafico grande che non si taglia;
   - funzioni: il clic su ao5 / ao12 sotto il tempo apre i tempi della media; "Il tuo spazio"
     apre il Profilo (la striscia su Attività) e "Personalizza" le impostazioni su "Il tuo spazio";
   - preferenze: stato dello Stackmat come pallino; ultima solve evidenziata nella lista quando
     non ce n'è una scelta;
   - ridisegni dai bozzetti: barra in alto e controlli; statistiche e lista in un riquadro solo;
     scheda dell'ultima solve (tempo grande, +2 e DNF piccoli, record a pastiglie, scramble nel
     suo riquadro); "Il tuo spazio" (attività di 14 giorni con la fiamma del colore della
     striscia, confronto con il solito con il segno disegnato, obiettivi con barra o casella da
     spuntare, matita e "Personalizza" solo sotto il mouse); grafico grande;
   - scelte dell'utente: meno = più veloce in tutta l'app, carattere Manrope, testi di almeno
     12 px, icone unificate, annulla / ripeti nell'intestazione solo quando servono, i tre puntini
     della sessione restano, menu della sessione con lo stesso vetro chiaro della ricerca;
   - disposizione (richiesta esplicita dell'utente): statistiche e lista dei tempi sempre insieme
     a sinistra; se manca altezza il grafico piccolo va a destra, sopra "Il tuo spazio" se restano
     almeno 300 px, altrimenti in una scheda "Andamento | Il tuo spazio"; cubo e tempo con le
     proporzioni di prima. Con una colonna sola (finestra minima) i record restano nella loro
     scheda, come prima;
   - grafico grande come il bozzetto `Session trends – improved`: in alto indietro, titolo e
     schermo intero; la legenda accende e spegne tempi, medie, tendenza, PB e DNF di tutte le
     sessioni insieme (PB e DNF solo finché la vista è aperta, le serie restano in
     `chart_metrics`); a destra "Confronta" (le sessioni a confronto sono pastiglie con ×, il nome
     apre l'elenco delle altre), intervallo "Ultime 100 / Ultime 1000 / Tutte" acceso secondo la
     vista, "?" con i gesti; la scritta "Solve 2.365–3.364" solo con lo zoom; al massimo 7 tacche
     sull'asse x (di 500 in 500 su 3000 solve, di 20 in 20 sulle ultime 100); media a sinistra,
     sopra la sua linea; riquadro del grafico più scuro e fotografia tutta sfocata dietro la
     vista; statistiche e distribuzione a lato da 1100 px, sotto il grafico più in stretto (la
     pagina scorre). Il disegno prende `grafico_grande::Opzioni` (`profilo` = come prima, per il
     Profilo; `grande` = il ridisegno). L'istogramma manda a capo la legenda che non sta su una
     riga (anche nel Profilo);
   - guardato con le schermate a 1000 × 700, 1280 × 800, 1600 × 1000, 1920 × 1080 e
     2560 × 1440, a scala 1, 1,25 e 1,5; test della nativa e di `la-app` passati.

   **Seconda revisione del 18 novembre** (note dell'utente dopo aver provato l'app):
   - "Il tuo spazio" subito sotto la scheda della solve, alto quanto il contenuto; con la colonna
     larga almeno 440 px "rispetto al solito" e attività stanno in una riga (come nel bozzetto),
     gli obiettivi sotto (`Dati.spazio-affiancate`, carta "pair");
   - colonna destra: scheda della solve, "Il tuo spazio", poi il grafico piccolo (quando a
     sinistra non ci sta) con il resto dell'altezza, almeno 120 px; se non ci stanno "Il tuo
     spazio" scorre fino a 160 px, e solo sotto vanno nelle schede "Andamento | Il tuo spazio";
   - riquadro dei risultati: i record in fondo, sotto la lista (bozzetto "Results panel – records
     at the bottom"), separati da una riga;
   - larghezza delle colonne laterali: si trascina lo spazio tra le colonne (doppio clic = di
     nuovo automatica); `left_column_width` / `right_column_width` (0 = automatiche) sono stato
     della finestra solo della nativa. Da sole la sinistra arriva a 300 px e la destra a 480 (al
     centro almeno il 45% della finestra);
   - sotto lo scramble: "nuovo" è la freccia di "prima" girata e il DNF senza tempo è lì, solo
     testo come le icone accanto (non più in alto a sinistra);
   - grafico grande: riquadri quasi pieni (`Stile.bg` all'84% sulla fotografia sfocata), uguali
     per grafico, statistiche e distribuzione e indipendenti dall'opacità dei pannelli delle
     impostazioni; con una sessione sola le statistiche come nel bozzetto: conti in quattro
     piastrelle, tempi (le otto righe del bozzetto: niente percentili), medie migliori in una
     riga, tabella delle medie migliore / attuale, poi progressi, sub-X e tempo; media e mediana
     nel titolo della distribuzione. Con le sessioni a confronto la tabella resta quella di prima.

   **Differenze che restano** (in ordine di importanza):
   - "Il tuo spazio": la matita degli obiettivi apre ancora l'avviso "non ancora"; mancano la
     sfumatura delle carte e la barra di scorrimento sottile delle pagine nelle schede (vale per
     tutte le schede a destra);
   - grafico piccolo: mancano la comparsa da sinistra, la dissolvenza tra due disegni e il
     cerchio che pulsa sulla solve nuova (animazioni, più avanti);
   - le misure della ricostruzione non sono testo ricco su una riga che va a capo;
   - modifica del profilo, gara, trainer, riproduzione, "+" delle medie e gestione delle
     sessioni portano a un avviso "non ancora" (`Dati.non-ancora`).

   **Regola: a quale app somiglia ogni schermata.** Schermata principale e impostazioni: l'app
   Tauri (eccezioni: carattere del tempo ed etichette PB come l'app Python), con i ridisegni del
   18 novembre. Profilo: l'app Python. Grafico grande: il bozzetto del 18 novembre. Schermate non ancora portate: si chiede, oppure l'app Tauri dove esiste.
   Sempre ammessi: sfocatura delle superfici semitrasparenti (frosted, preferita), animazioni,
   piccoli ritocchi che tolgono affollamento (nota dell'utente in `DESIGN.md`, 17 novembre).
   Profilo senza la pagina Riepilogo (resta vuota, va ripensata) e senza i testi inutili.
   Grafico grande e Profilo con un pulsante per lo schermo intero e l'impostazione per aprirli
   sempre così. Per le schermate che seguono l'app Python:
   Metodo, schermata per schermata:
   1. rigenerare le schermate dell'app Python (`tools/schermate.py`, in `docs/ui-attuale/`) alla
      stessa misura delle schermate della nativa (`LOOKAHEAD_FOTO_MISURA`);
   2. leggere da `cstimerpro/ui/theme.py` (QSS), `stage.py`, `widgets.py`, `session_panel.py`,
      `solve_detail.py`, `charts.py`, `responsive.py` i valori veri: colori dei temi (già uguali,
      da `settings.json`), caratteri e grandezze in punti, margini, raggi, altezze delle righe,
      bordi dei pannelli, icone (`ui_icon`), disposizione delle colonne (`plan_side`), cifre a
      sette segmenti e alone del tempo (`TimerDisplay`), grafico piccolo (`ChartPanel`);
   3. portarli in `native/ui/*.slint` e `src/tema.rs`, poi confrontare le due schermate a
      fianco; ogni differenza che resta va scritta qui con il motivo (bug corretto o scelta
      dell'utente);
   4. solo dopo, le funzioni mancanti qui sotto, sempre con l'aspetto dell'app Python.

   **Manca, nell'ordine:**
   - misura dell'avvio a schermo dell'eseguibile ottimizzato (`tools/misure/misura_schermo.ps1`,
     a PC libero: apre finestre) e della memoria;
   - verificare con le schermate il secondo pezzo (sopra); voce dell'ispezione (oggi un beep),
     ricostruzione nel dettaglio, tempi di una media, gestione delle sessioni (ordine);
   - larghezze delle colonne trascinabili (anteprima e disposizione adattiva fatte);
   - grandezza dello scramble che si adatta a tre righe;
   - benvenuto del primo avvio (`first_run`) e import dell'app Python (import da csTimer e
     backup fatti, dalle impostazioni);
   - modifica del profilo e gestione degli obiettivi, Algorithm trainer, gara, riproduzione
     delle ricostruzioni.
7. **L'app Tauri resta il riferimento** di comportamento (come l'app Python) finché quella
   nativa non ha tutte le funzioni; poi si toglie `app/` e si aggiornano `CLAUDE.md` e questo
   piano.

**Passi solo per la WebView, da non fare** se il prototipo conferma Slint (sarebbe lavoro
buttato): pagina in un pacchetto unico (`bundleStrategy` "single" o "inline") e `boot` chiesto
già da `app.html`; `boot` più leggero (righe compatte, o solo la prima schermata); sfondo da un
indirizzo proprio invece del base64; finestre caricate solo quando si aprono; richieste non
urgenti dopo il primo disegno. Dopo i passi 1-3 (0,51 s) varrebbero ancora 60-100 ms.

### Da decidere con te

- **Supabase dopo l'interfaccia nativa** (ordine qui sopra): proposta, per non fare due volte le
  schermate di accesso.

- **Scelte della nuova grafica**: elencate alla fine della sezione C qui sopra.
- **Dispositivo dello Stackmat**: l'app Python salvava un identificativo di Qt che la nuova non
  può usare; dopo l'import vale il dispositivo predefinito del sistema, e si sceglie dalle
  impostazioni.
- **Lingua**: l'app Python era impostata in inglese; l'import porta con sé quella scelta.
