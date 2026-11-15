# Look Ahead — piano di riscrittura

Stato al 15 novembre 2026: piano approvato, **fase 0 completata** e **fase 1 avviata** (tempi e
statistiche) sul branch `riscrittura-rust`.
L'app Python non è stata modificata.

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
  | `model`, `search`, `undo` | da fare | |
  | `analysis`, `progress`, `insights` | da fare | |
  | `competition`, `recon` | da fare | |
  | `puzzles`, `scramblers`, `cases` | da fare | |
  | `stackmat` | da fare | |

  I dati d'oro stanno in `lookahead/golden/` e si rigenerano con `tools/esporta_dati_oro.py`
  (semi fissi: i file devono uscire identici). Velocità delle statistiche con 100.000 solve
  (`cargo run --release -p la-core --example velocita`, su questo PC): caricamento 20 ms, otto
  medie da capo fino ad ao10000 37 ms, solve nuova con valori attuali e migliori 0,9 ms, +2 su
  una solve 0,4 ms, eliminare una solve a metà sessione 28 ms.

  Scelte diverse dall'app Python, volute:
  - le medie si arrotondano con conti interi (stesso risultato, verificato sui casi al confine);
  - le medie che scorrono usano un albero per rango invece di riordinare ogni finestra: il costo
    non dipende più dalla lunghezza della media;
  - le date sono millisecondi interi, non secondi con la virgola;
  - le percentuali ricevono il numero di decimali come argomento, non da uno stato globale;
  - l'inserimento manuale accetta solo cifre ASCII (Python accettava anche cifre di altri alfabeti).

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
