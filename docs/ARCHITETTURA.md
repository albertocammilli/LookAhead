# Look Ahead — come è fatto il codice

Riferimento da consultare quando serve, non da leggere tutto. Regole di lavoro: `CLAUDE.md`.
Stato e prossimi passi: `docs/STATO.md`. Interfaccia: `lookahead/DESIGN.md`.

Nella repository c'è una sola app per PC, **`lookahead/native/`** (Rust + Slint), più quella per
telefono (`lookahead/mobile`). Le due app da cui viene sono state tolte il 26 novembre (`6c84b52`)
e restano come riferimento in `..\cstimerpro-archivio` (accanto al progetto, solo su questo PC),
con gli stessi percorsi di prima, insieme agli script di `tools/` e a `docs/ui-attuale/`:

- **`lookahead/app/`**: l'app con Tauri 2 + SvelteKit. Riferimento per schermata principale e
  impostazioni.
- **`cstimerpro/` + `main.py`**: l'app Python (PyQt6). Riferimento di comportamento e, per
  Profilo, dell'aspetto. Non si corregge; i suoi bug noti sono in `STATO.md`.

Più sotto, "nell'archivio" vuol dire in quella cartella.

## Rust: il workspace `lookahead/`

| Crate | Contenuto |
|---|---|
| `crates/la-core` | tempi (`value`, `timefmt`), statistiche incrementali (`stats`), eventi e sessioni (`events`, `model`), ricerca, annulla, analisi, streak e notifiche dei record (`progress`), obiettivi (`goals`), frasi del Riepilogo (`insights`), gara, calendario, macchina a stati del timer (`timer`), impostazioni (`settings`, schema in `assets/settings.json`) |
| `crates/la-puzzles` | geometria, notazione, modelli, Square-1, Clock, ricostruzioni (`recon`), cubie del 3x3, casi del trainer (`cases`, `cases_data`), orientamenti, numeri casuali ripetibili (`rng`) |
| `crates/la-scramble` | two-phase del 3x3 (`cube3`), 2x2 / Pyraminx / Skewb (`small`), Square-1, random-move (4x4, 5x5, 6x6, 7x7, 4BLD, 5BLD, Megaminx, Clock, FTO), eventi non WCA, scramble dei casi (`training`) |
| `crates/la-stackmat` | decoder del segnale dello Stackmat (riceve campioni, niente audio) |
| `crates/la-store` | SQLite (`db`: migrazioni numerate, UUID, segnaposto delle eliminazioni, `meta` = valori del dispositivo), lettura dei file dell'app Python (`legacy`) e di csTimer |
| `crates/la-sync` | Supabase: accesso (`auth`, `google`, `token`), sincronizzazione (`engine`, `rpc`), configurazione (`config`); aggiornamenti dell'app da GitHub (`updates`: `Package` dice se serve l'exe o l'APK; una release senza APK sul telefono non si propone) |
| `crates/la-app` | stato dell'app senza interfaccia, usato dalla nativa e dal telefono: `core.rs` (sessioni, solve, scramble, timer, record, ricerca, notifiche, import, impostazioni), `core/` (`training`, `competition`, `goals`, `space`, `profile` e `profile/`, `profile_v1`, `chart`, `personal`, `images`, `backup`), `preview.rs` (forme e giri dei puzzle), `audio.rs` (Stackmat con `cpal`, feature `audio`, predefinita; il telefono compila senza), `scrambles.rs` (scorta in un thread), `avvio.rs` (tappe dell'avvio) |
| `native` | l'app nativa (sotto) |

Dati: `%APPDATA%\it.lookahead.app\lookahead.db` (o `LOOKAHEAD_DATA_DIR`), immagini come file
accanto. La cartella dell'app Python si legge soltanto.

### Scelte del core diverse dall'app Python (volute)

- Medie arrotondate con conti interi; medie che scorrono con un albero per rango; date in
  millisecondi interi; niente `ensure_stats` (statistiche sempre allineate).
- Percentuali, fuso, lingua, "adesso" e numeri casuali arrivano come parametri: nessuna funzione
  legge orologio, impostazioni o stato del PC. Testi del core scritti al momento, nella lingua
  passata; gruppi e nomi dei casi tradotti quando si mostrano.
- Solve, sessioni, obiettivi e turni hanno un UUID; quelli letti dai file dell'app Python nascono
  dal contenuto, così un secondo import non crea doppioni.
- Obiettivi come tipi con i soli campi che servono; le gare vecchie rifiutano anche i campi del
  tipo sbagliato; l'inserimento manuale accetta solo cifre ASCII.
- Tabelle dei risolutori costruite in memoria al primo uso (3x3 ~300 ms, Skewb ~500 ms, 2x2
  ~195 ms): niente file `tables\*.npz`. Lo scramble mostrato e la scorta si salvano in `meta`
  (`scrambles`); al primo avvio lo scramble arriva dopo, senza bloccare.
- Il risolutore del 3x3 visita un nodo alla volta: prima soluzione diversa (stesso stato), 26 ms
  di media. Gli scramble dei casi del 3x3 stanno su almeno quattro facce e 16 mosse.
- Il timer riceve l'istante di ogni evento (tasto, tick, pacchetto) e dice cosa mostrare; il
  decoder dello Stackmat riceve campioni a 32 bit e l'istante dell'ultimo.
- Nel confronto tra sessioni lo stesso intervallo di posizioni taglia tutte le sessioni;
  immagine del profilo fino a 2 MB, sfondo fino a 25 MB; nella riproduzione la pausa a metà
  giro porta il giro alla fine.
- Ricerca (`search.rs`): una media e un record vicini, in tutti e due gli ordini (`pb ao5`,
  `ao5 pb`, `pb3 ao12`, `mo3 pb`), trovano tutte le solve di quella media record; allo stesso
  modo `pb2 single` / `single pb2` trovano il PB2 singolo. Un `pb` / `pbN` nudo senza `:` e senza
  `single`/`aoN`/`moN` accanto vale come classifica solo se non ci sono parole libere nella query
  (così `tps pb2` cerca il commento `"tps pb2"`, mentre `pb2`, `pb2 +2` e `pb2 single` cercano il
  record). `ao5:pb` resta la sola solve con cui la media finisce. Un numero intero positivo (`42`)
  trova anche la solve numero 42 della sessione (1-based) oltre ai tempi `42.xx`; `#42` trova solo
  la solve numero 42. La classifica è la stessa delle etichette PB della lista.
- Nuovi eventi rispetto all'app Python (28 novembre): aggiunti `555`, `666`, `777`, `444bf`,
  `555bf`, `333fm` (WCA, 16 in tutto; `666` e `777` con formato `Mo3` in gara; `333fm` con
  `EventScoring::Moves`, mosse OBTM salvate in `Solve::raw`, testo della soluzione in
  `Solve::recon`, nessuna penalità `+2`, nessun contributo al tempo totale di cubo e valori
  interni scalati ×1000 in `SessionStats` per medie a due decimali, grafici, ricerca e obiettivi)
  e `fto` (non WCA, 21 eventi in tutto). Di conseguenza, nei test d'oro
  (`la-store/tests/golden_import.rs`) gli export csTimer con `555wca`/`666wca`/`333fm` vengono
  importati invece che saltati e l'evento `777` dei vecchi file resta `777` invece di tornare a
  `333`; `puzzle_colors` (`la-core/tests/golden_settings.rs`) include gli otto colori predefiniti
  dell'FTO (`settings::NATIVE_PUZZLE_COLORS`).

### Regole del core che non cambiano

- Scramble come TNoodle/WCA (random-state, distanze minime 2/4/6/7; `333fm` nella forma
  ufficiale `R' U' F <core> R' U' F` senza cancellazioni d'asse agli estremi); random-move per 4x4
  (40 mosse), 5x5 (60), 6x6 (80, `3Uw/3Rw/3Fw`), 7x7 (100, tutti i `3Xw`), 4BLD (40 + orientamento
  uniforme `x/y/z`), 5BLD (60 + orientamento uniforme `3Rw/3Fw/3Uw` senza scontro con l'ultima
  mossa), Megaminx (Pochmann) e FTO (30 mosse in notazione Gottlieb); Clock random-state per
  costruzione. Gli scramble del trainer non sono mai l'algoritmo al contrario (16-25 mosse, risolti
  su un altro asse).
- Il cubie del 3x3 coincide con la geometria (c'è un test).
- Una sessione non mescola eventi; cambiare evento apre la sessione di quell'evento usata più di
  recente (dello stesso tipo). Tipi: normale (record, statistiche, Profilo) e Algorithm trainer
  (niente record, fuori dal Profilo, contano per streak e attività). Le gare non sono sessioni.
- aoN con esclusione: fino ad ao12 una per lato, poi il 5% per eccesso; moN media semplice;
  DNF = infinito; singoli troncati, medie arrotondate al centesimo. Le medie stanno dentro una
  sessione; lo storico PB di un evento unisce le sessioni per data. Classifica PB, PB2...: a
  parità di valore il più vecchio sta davanti. `Ranks` (`la-app`) dà i posti tra le sessioni
  normali dell'evento, o della sola sessione con `notify_session_only` (`session_only`), e a
  parte `ever`: la solve della sessione che ha il record di sempre dell'evento per singolo, ao5
  e ao12 (le pastiglie d'oro pieno).
- Penalità: 0, +2 (2000 ms), DNF. Una solve con tempo 0 resta DNF (DNF senza tempo).
  `Core::set_penalty_with(.., plus2_included)` (telefono, "+2 già nei tempi scritti"): in una
  solve `Input::Manual` il numero scritto (`raw` più il +2 se c'è) resta quello quando la
  penalità cambia, e cambia `raw`; se sotto i 2 secondi il +2 si aggiunge come sempre. Le solve
  cronometrate prendono sempre i 2 secondi.
- Gara (WCA): valori troncati al centesimo (oltre 10 minuti al secondo), ao5 o mo3 / bo3, cutoff
  e tempo limite (il +2 conta per il limite), riserve E1/E2 mai prese da scramble rimessi.
- Algorithm trainer: OLL 57, PLL 21, COLL 42, ZBLS 302, ZBLL 493, CLL 42, EG 128 (EG-0 = CLL,
  EG-1, EG-2, PBL). COLL, ZBLS, ZBLL, EG-1, EG-2 e PBL vengono da Alg-Trainer di Tao Yu (MIT) e
  stanno in `la-puzzles/assets/algsets/` (mai a mano: li generava `tools/import_algsets.py`,
  nell'archivio). Riferimento
  della tabella dei casi = media delle medie dei casi misurati; DNF esclusi e contati a parte;
  scarto = `(media_caso / riferimento - 1) * 100`, negativo = più veloce. Lo strato del caso è
  sempre sopra; `training_top` / `training_front` cambiano i colori, non le mosse, e valgono
  solo per 3x3 e 2x2 (`TrainingInfo.colors`).
- Set dell'Algorithm trainer che l'app Python non aveva: WV 27, TCLL 86 (+ e −), LS 486, L4E 35,
  Megaminx OLL 259 e PLL 151, Skewb NS 134. Gli algoritmi di WV vengono da Alg-Trainer di Tao Yu
  (MIT), gli altri da una ricerca al computer: risolvono il caso, ma non sono per forza quelli usati
  dai cuber. I json si rifanno con `lookahead/genera-casi` (workspace a parte), mai a mano.
  I casi si contano a meno di AUF e rotazioni, quelli speculari restano distinti; in NS i casi con
  tutti gli angoli a posto si uniscono anche fra strati risolti diversi (134, non 136). I set dei
  cubi usano `CubieCube`; Pyraminx, Megaminx e Skewb lo stato ad adesivi di `cases_geo.rs`, che dà
  anche la vista dall'alto per i disegni. Ogni set si carica la prima volta che serve
  (`cases::catalog`): mai `all_cases()` all'avvio. I dati d'oro coprono solo i 7 set di prima, gli
  altri stanno in `la-puzzles/tests/set_nuovi.rs`.
- Scramble dei casi: Pyraminx e Skewb con un percorso a caso di 9-11 mosse, mai con dentro
  l'inverso dell'algoritmo; Megaminx con gli inversi di altri due casi e AUF a caso (nella OLL la
  permutazione non è uniforme). Nello Skewb lo strato risolto sta sempre sotto, ma il suo colore può
  cambiare.
- Eventi non WCA: FTO (`fto`, ottaedro a facce rotanti), Corners / Edges blind (metà cubo
  mescolata, niente ispezione, bo3), LSLL (identificativo `333lsls`, croce e tre slot risolti),
  2x2 senza barre. Cross e F2L sono stati tolti (`REMOVED_EVENTS`).
- Obiettivi dell'app Python (`GOAL_KINDS`): record, count, streak, daily, pb, daymean, success,
  più quelli di solo testo. La nuova app tiene solo record, pb, count e streak (vedi
  "Obiettivi" sotto); gli altri si saltano all'import, con le date di prima.

### Stackmat

- Adattatore dell'utente: ampiezza ±0,02, ronzio a 50 Hz, un picco di 1-2 campioni per fronte
  invece dell'onda quadra, ampiezza che cambia fino a 5 volte con le mani sui sensori. Il decoder
  riconosce i fronti, non i livelli (vale anche con l'onda quadra), 1200 baud, pacchetti da 9/10
  byte, anche MoYu. Segnale perso dopo 1 s senza pacchetti.
- Il timer dell'utente fermo manda `I` con il tempo, in corsa ` `; non manda mai lo stato delle
  mani. Le mani valgono solo dal secondo pacchetto uguale di fila (un bit sbagliato fa di `I` una
  `A`). Senza intestazione conta il tempo che cresce, mai dal primo pacchetto dopo un segnale perso.
- Il timer parte con un tempo sotto 1 s o con due pacchetti in corsa che crescono quanto
  l'orologio; `sm_ref` (istante dello zero) scende soltanto; stop registrato solo se coerente,
  due stop incoerenti di fila = nessuna solve. Segnale perso durante la solve: 5 s di margine,
  poi reset senza registrare. Gli avvisi "collegato / scollegato" solo a timer fermo.
- `perf_counter` / l'istante del pacchetto è lo stesso orologio in tutti i processi di Windows.

### "Il tuo spazio", record e obiettivi (comportamento)

- **Streak:** basta una solve al giorno, in qualsiasi evento, anche DNF, storico importato
  compreso. Prima della prima solve di oggi la fiamma è grigia e tiene il conto di ieri; un
  giorno saltato interrompe la serie. Colori a 1, 3, 7, 14, 27 e 50 giorni. La prima solve del
  giorno avvia la fiamma (sprite a 30 fps, `assets/flame.png`); un clic la ripete.
- **Rispetto al solito:** media di oggi contro un riferimento (giorno precedente con solve,
  7 giorni, 30 giorni predefinito, 12 mesi, sempre), per l'evento e tutte le sue sessioni, DNF
  esclusi. Clic destro per cambiare riferimento; il riquadro dice sempre con cosa confronta.
- **Attività:** solve al giorno di tutti gli eventi.
- **Obiettivi** (`la_core::goals`, diversi apposta dall'app Python, scelta dell'utente del 20
  novembre): solo quelli che l'app controlla da sé, fatti come una frase. Regola = che cosa
  (`Aim`: solve, solve senza DNF, sotto un tempo, nuovo PB) × singolo o media × quante volte ×
  di fila; ambito = tutti gli eventi (solo per le solve), un evento, o un set dell'Algorithm
  trainer con un caso (allora contano solo le solve di quel caso, singoli uniti e ordinati per
  data, medie su quelle); tempo = senza scadenza, entro N giorni / settimane / mesi (da adesso,
  alla stessa ora), oppure ogni giorno / settimana (da lunedì) / mese per N periodi di fila (un
  periodo mancato chiude l'obiettivo). Contano solo le solve fatte dopo la partenza; le medie
  contate più volte non si sovrappongono; "nuovo PB" vuol dire meglio del migliore di prima del
  periodo, in senso stretto. Niente testo libero, niente "percentuale di successo".
- **Barra di un obiettivo**, due strati: chiaro il meglio fatto finora (non torna indietro),
  pieno dove si è adesso. Per "sotto un tempo" e "nuovo PB" una volta sola, adesso = la forma
  (mediana degli ultimi 12 valori) messa tra il valore tipico della creazione (mediana degli
  ultimi 50) e il tempo da battere: si muove a ogni solve anche prima del record. Per "di fila",
  adesso = la serie aperta. Periodici: un segmento per periodo (fino a 31). Non raggiunto, la
  barra si ferma al 96%.
- **Posto:** in corso; raggiunto (resta dorato finché non si archivia); non raggiunto (scaduto,
  o un periodo mancato: resta finché non si archivia); archivio (da lì "Riprova" riparte da
  adesso con lo stesso tempo). "Il tuo spazio" mostra quelli non archiviati che valgono per la
  sessione aperta (un obiettivo di un caso solo se la sessione allena quel caso). Dopo ogni solve
  e ogni penalità cambiata, quelli raggiunti si segnano (`completed`) e si notificano una volta.
- **Documento `goal` versione 3** (`la-app/src/core/goals.rs`): i documenti di prima (tipo,
  regola, scadenza) si convertono come i dati dell'app Python (`goals::from_old`).
- **Notifiche dei record:** singolo, mo3 e le medie della tabella contro quelli di sempre, del
  giorno, della settimana e del mese nello stesso evento (anche le altre sessioni normali, o solo
  la sessione aperta se scelto). Pareggi, DNF e il primo singolo non notificano; la prima media
  valida (mo3, ao5, ao100...) è subito PB, alla solve che la fa nascere (diverso apposta
  dall'app Python, che la segnalava alla solve dopo). PB2...PBn per i tipi
  scelti, con almeno 4 valori precedenti per posizione. Il testo dice solo il record ("PB singolo
  della sessione!", "Single PB!", "ao5 PB!"): diverso apposta dall'app Python, che metteva
  "Nuovo" / "New" davanti (`golden_progress.rs` lo toglie dai dati d'oro prima di confrontare).

### Profilo della persona (comportamento)

- **Profilo e Statistiche sono separati** (scelta dell'utente del 20 novembre): le Statistiche
  sono il Profilo dell'app Python (record, andamento, confronto, attività); il Profilo dice chi è
  la persona. Dati in `Core::profile_page` (`la-app/src/core/profile_page.rs`).
- **Andamento in un periodo** (richiesta dell'utente del 28 novembre, in più rispetto all'app
  Python): `Core::profile_trend_in` con un `RangeSpec` come i periodi del Confronto (in più
  `last365`; `all` o vuoto = tutto lo storico, uguale a `profile_trend`). Grafici,
  distribuzione per anno, tabella e periodo migliore guardano solo quei giorni; le medie
  restano quelle calcolate nelle sessioni intere e i record sono quelli veri (la prima solve
  del periodo non è un record per forza); i riquadri degli ultimi 30 giorni, dei 6 mesi e dei
  12 mesi restano contati da adesso. Il grafico solve dopo solve conta dal numero vero della
  solve (`TrendView::first_solve`, `Opzioni::primo`). Nella nativa la pillola del periodo e il
  suo riquadro sono quelli del Confronto (`cmp-aperto` = `t`).
- **Documento `profile`** (`personal.rs`, `ProfileDoc`): nome, bio, `wca` (l'ID: quattro cifre,
  quattro lettere, due cifre; si accetta anche l'indirizzo della pagina), `main_event` (vuoto =
  il più usato), `main_cube` (il cubo dell'evento principale, testo libero come quello dei
  record), `showcase` (`None` = la sceglie l'app; una lista vuota resta vuota),
  `showcase_icons` (icone WCA degli eventi invece dei puzzle 3D), `algs` (set e casi conosciuti,
  entro i casi del set, niente doppioni). Il backup lo porta tutto; l'immagine
  sta a parte (`Slot::Profile`).
- **Solve** = sessioni normali ("senza algoritmi"); **tempo di cubo**, attività e streak anche
  l'Algorithm trainer. "Cuba dal" è il giorno della prima solve.
- **Vetrina dei record**: al massimo quattro; finché la persona non ne cambia una sono il singolo
  dei quattro eventi con più solve; un record scelto senza tempi vale "-". Il cubo è testo libero.
- **Attività**: 53 settimane da lunedì (l'ultima è quella di oggi); casella accesa per quartili
  dei giorni con solve, come GitHub; il riquadro del giorno dice solve, tempo e i tre eventi più
  usati.
- **Algoritmi**: li dichiara la persona (quanti casi sa di ogni set); il riquadro propone i casi
  allenati nell'Algorithm trainer (almeno una solve del caso) e li dice nel suggerimento.
- **Obiettivi**: gli ultimi tre raggiunti (`completed`), anche archiviati.

## L'app nativa: `lookahead/native/`

Chiama `la_app::core::Core` sul thread dell'interfaccia, senza IPC. Solo il disegnatore software
di Slint (`SLINT_BACKEND=winit-software`: FemtoVG avvia più lento, usa 5 volte la memoria e
aspetta il refresh). Il core si apre nel thread `apertura` mentre nasce la finestra; scorta,
tabelle, Stackmat e sfondo partono dopo il primo giro del ciclo degli eventi.

| File | Ruolo |
|---|---|
| `src/main.rs` | avvio, collegamento delle callback dei globali allo stato (`App`) |
| `src/app.rs` | stato dell'interfaccia e risposte ai gesti: sessioni, solve, timer, tasti, avvisi, `non_ancora` |
| `src/app/cubo.rs` | anteprima del puzzle: colori, rotazione automatica, frecce, trascinamento |
| `src/app/fmc.rs` | spazio FMC (`333fm`): verifica OBTM live, anteprima sullo stato dopo la soluzione, salvataggio / DNF e cronometro facoltativo da 60 minuti |
| `src/app/tempo.rs` | tempo grande: ridisegna solo se cambia qualcosa |
| `src/app/andamento.rs` | grafico piccolo: dati e tooltip |
| `src/app/spazio.rs` | "Il tuo spazio": fiamma, confronto, attività, obiettivi |
| `src/app/obiettivi.rs` | finestra degli obiettivi: la frase un pezzo alla volta e ciò che resta coerente cambiando una parte, in corso, archivio |
| `src/app/grafico_grande.rs` | grafico grande: stato, gesti; "Confronta" apre il Confronto per sessione delle Statistiche |
| `src/app/statistiche.rs` | Statistiche (il Profilo dell'app Python): stato, dati, disegni, tooltip, righe adattive (`colonne`) |
| `src/app/profilo.rs` | Profilo della persona: dati di `profile_page`, puzzle della vetrina che girano, riquadri delle matite, esporta in PNG |
| `src/app/impostazioni.rs` | finestra delle impostazioni: tabella `GRUPPI`, ricerca, temi, colori, file |
| `src/app/scorciatoie.rs`, `src/scorciatoie.rs` | scorciatoie da tastiera: le azioni sulla schermata del timer, la registrazione nella pagina delle impostazioni; combinazioni, nomi e lettura di un tasto |
| `src/fuoco.rs` | a chi vanno i tasti: controllo prima di ogni tasto e di ogni clic |
| `src/app/trainer.rs` | Algorithm trainer: set, finestra dei casi, tabella dei casi |
| `src/app/riproduzione.rs` | riproduzione della ricostruzione: passi, giri a tempo (`ripro_timer`), play, velocità, mosse disposte su righe |
| `src/app/gara.rs` | gara: preparazione (modulo), turno in corso, conferma dei tentativi, riserve, abbandono, foglio, storico |
| `src/foglio.rs` | foglio della gara (come `scorecard.ts`): segni comuni, disegnati in PNG (tiny-skia + glifi di `tempo.rs`) o in PDF |
| `src/pdf.rs` | piccolo generatore di PDF (una pagina A4, Helvetica WinAnsi, linee e testo) |
| `src/tema.rs` | impostazioni dell'aspetto → globali `Stile` e `Tema` (come `lib/theme.ts`); opacità della foto, velo delle finestre |
| `src/testi.rs`, `src/i18n.rs` | testi, sempre in italiano e inglese; `i18n.rs` è nato dall'`i18n.ts` dell'app Tauri e ora si modifica a mano |
| `src/tempo.rs` | disegno del tempo: glifi del carattere (skrifa + fontique), sette segmenti, alone |
| `src/puzzle.rs` | disegno dei puzzle con tiny-skia (3D, 2D, Square-1, Clock); strati a metà giro (`Anteprima::mossa`, come `turnFrame` / `sq1TurnFrame` di `lib/puzzle.ts`) |
| `src/casi.rs` | disegni dei casi del trainer |
| `src/compatto.rs` | grafico piccolo |
| `src/grafico_grande.rs`, `src/grafico.rs`, `src/grafici.rs` | grafico grande; pezzi comuni; grafici delle Statistiche |
| `src/sfondo.rs` | immagine di sfondo e vetro dei pannelli (sfocati una volta in un thread) |
| `src/scala.rs` | scala dell'interfaccia (monitor × `ui_scale`, subito, filtro sugli eventi di winit); finché il Profilo è aperto, il fattore che lo fa grande come sullo schermo principale (`fattore_profilo`, `PROFILO_LARGO` × `PROFILO_ALTO`, mai sotto `PROFILO_FATTORE`), rifatto a ogni cambio di misura della finestra |
| `src/sistema.rs` | Windows: appunti, beep, finestre per aprire e salvare file, link nel browser (in un thread) |
| `src/foto.rs` | schermate senza finestra (`LOOKAHEAD_FOTO*`) e i passi che le precedono |
| `ui/app.slint` | finestra e disposizione delle colonne |
| `ui/casa.slint` | token (`Stile`) e mattoni della schermata principale (`Riquadro`, `Tasto`, menu...) |
| `ui/dati.slint` | globale `Dati`: dati e gesti della schermata principale |
| `ui/sinistra.slint`, `ui/centro.slint`, `ui/dettaglio.slint` | riquadro dei risultati; scramble, puzzle e tempo; scheda della solve |
| `ui/spazio.slint`, `ui/media.slint`, `ui/trainer.slint` | "Il tuo spazio"; tempi di una media; trainer (globale `Trainer`) |
| `ui/impostazioni.slint` | impostazioni (globale `Imp`) |
| `ui/riproduzione.slint` | finestra della riproduzione (globale `Ripro`) |
| `ui/gara.slint` | finestre della gara e blocco sotto il tempo (globale `Gara`) |
| `ui/grafico_grande.slint`, `ui/statistiche.slint`, `ui/profilo.slint` | viste che prendono il posto delle colonne (globali `Grande`, `Statistiche`, `Profilo`) |
| `ui/simboli.slint` | icone Lucide dell'app Tauri (generato: `tools/icone_tauri_slint.py`, nell'archivio) |
| `ui/immagini.slint` | icone a colori degli eventi e logo dell'app Python (generato: `tools/icone_slint.py`, nell'archivio) |
| `ui/icone_wca.slint` | icone WCA degli eventi (cubing/icons, MIT: licenza in `native/LICENSE-icone-wca.txt`; generato: `tools/icone_wca_slint.py` dagli SVG di `tools/icone_wca/`, nell'archivio) |

- Grafico grande, Statistiche e Profilo sono viste (`Dati.vista`: `grafico`, `statistiche`,
  `profilo`): le loro scorciatoie le aprono, anche passando da una all'altra; da lì valgono pure
  impostazioni e aiuto, mai quelle che toccano le solve (`scorciatoia_tra_viste`). F11 cambia lo
  schermo intero, Esc chiude il riquadro aperto o torna al timer; `large_view_fullscreen` le apre sempre a schermo
  intero.
- Scorciatoie da tastiera: impostazione `shortcuts` (azione → fino a `SHORTCUT_MAX` combinazioni),
  con le azioni e le combinazioni predefinite in `la_core::settings::SHORTCUTS` (ogni azione deve
  esserci, anche senza combinazioni: le chiavi sconosciute si perdono alla lettura). Una
  combinazione è "Ctrl+Alt+Shift+Tasto" (`scorciatoie::da_tasto`): Shift solo con lettere e tasti
  con un nome, Ctrl+Alt mai (è AltGr: `[`, `@`, `#` sulla tastiera italiana), barra ed Esc mai
  (sono del timer). Slint dà solo il carattere logico: le combinazioni seguono la disposizione
  della tastiera. Valgono a timer fermo, fuori dalla gara, senza finestre aperte; in FMC e con
  l'inserimento manuale quelle senza Ctrl / Alt / F non valgono (servono a scrivere); tenendo
  premuto si ripetono solo annulla / ripeti, scramble e sessione vicini. Quello che solo
  l'interfaccia sa fare (fuoco a ricerca e commento, menu di evento e trainer, scheda della solve)
  passa da `Dati.richiesta` + `Dati.richiesta-n`: con la finestra stretta `app.slint` cambia prima
  la scheda, poi il campo che nasce prende la richiesta (`init`) e la svuota; nella modalità
  concentrazione le richieste non partono (un campo nascosto a fuoco terrebbe i tasti lontani dal
  timer). I suggerimenti dei pulsanti aggiungono la prima combinazione (`Parole.con-tasti`).
  Registrando, una combinazione già usata passa all'azione nuova e la pagina lo dice.
- **Fuoco della tastiera:** Slint butta i tasti se nessuno ha il fuoco, e un campo che sparisce lo
  perde senza avvisare. `fuoco.rs` guarda un attimo prima di ogni tasto e di ogni clic (mai
  durante la solve) e, se nessuno ascolta, chiama `riprendi-tasti` di `app.slint`; un clic fuori da
  un campo lascia i tasti al timer (non dalla soluzione FMC né dal tempo a mano). Una finestra
  nuova va aggiunta a `riprendi-tasti` e a `finestra-aperta`, e il suo velo sta dentro il suo
  `FocusScope` (altrimenti il primo clic fuori toglie solo il fuoco). Con un menu aperto una
  scorciatoia lo chiude e agisce. Usa `slint::private_unstable_api`: da ricontrollare a ogni
  aggiornamento di Slint.
- Grafico grande (`app/grafico_grande.rs`): i gesti non disegnano. Rotellina, trascinamento,
  pulsanti dell'intervallo e misura cambiano il traguardo (`vista`) e chiedono un passo
  (`grande_chiedi`); il passo (`passo`, un timer da 10 ms acceso solo finché qualcosa si muove)
  porta la vista mostrata (`mostrata`) e la scala dei tempi (`y_mostrata`, verso
  `grafico_grande::scala_y`) verso il traguardo con una costante di tempo (`TAU_*`, × la velocità
  delle animazioni; spente = subito) e disegna una volta sola, anche con cento movimenti del mouse
  in mezzo. Il trascinamento sposta traguardo e vista insieme (nessun ritardo sotto il mouse);
  lasciato andare in corsa (`SPINTA_MINIMA`) il traguardo diventa velocità × `TAU_SPINTA` più in
  là (dentro le solve) e la vista ci scivola con quella costante: parte alla velocità del mouse e
  rallenta. Il clic afferra il grafico dov'è. Statistiche e distribuzione seguono il traguardo:
  `STAT_DOPO_MS` dopo l'ultimo cambio (mai a metà di un trascinamento), anche se la vista sta
  ancora scivolando (costano 1-5 ms). Le scritte si aggiornano riga per riga nel modello che Slint
  ha già (`aggiorna_scritte`), le immagini dei grafici sono ad alfa premoltiplicato
  (`grafico::buffer` + `grafico::immagine`: una copia, nessuna conversione).
- Disegnatore software di Slint, misurato sul grafico grande (1920×1080 al 125%, `misura-trascina`
  di `foto.rs`): ridisegnare l'area del grafico costa ~11,5 ms a fotogramma, quasi tutto per gli
  strati sotto (bagliori e vetro della vista e del riquadro, veli). La finestra vera usa
  `SoftwareRenderer::render` (per elementi, non per righe): **non salta gli strati coperti** da
  un'immagine opaca (lo fa solo `render_by_line`), quindi un grafico opaco con lo sfondo già
  composto non serve (provato: −0,4 ms). Un velo a gradiente in un rettangolo arrotondato al posto
  delle due immagini del riquadro costa di più (provato: +3,6 ms).
- Profilo (`profilo.rs`): una `Anteprima` per record in vetrina, rifatta solo se cambiano gli
  eventi, ridisegnata ogni 40 ms mentre gira (`preview_spin_speed`, ferma con le animazioni
  spente, mai durante una solve). Le matite chiamano `Profilo.apri(tipo, x, y, w, h)` con la loro
  posizione nella finestra: il riquadro (menu o campi) nasce accanto a lei, sotto o sopra secondo
  il posto. "Esporta" accende `Profilo.in-foto` (spariscono comandi e matite), fa
  `Window::take_snapshot` e lo salva in PNG dove si sceglie. La fiamma della serie è quella di "Il
  tuo spazio" (`fiamma_streak`); chiudendo il Profilo `spazio()` la rimette com'era.
- Riproduzione: a 1× dura quanto la solve (`ReconView::ms`, tempo senza penalità), cioè va ai
  TPS mostrati; il tempo si divide tra le mosse secondo `puzzle::peso_giro` e i giri di seguito
  partono dalla fine del precedente. Diverso apposta dall'app Tauri (1× = un quarto di giro in
  320 ms, il passo che resta per le solve senza tempo).
- Scegliere un tema cambia solo `theme` e `colors` (`impostazioni.rs`, `coppie_tema`): il
  `gradient` e il `panel_opacity` dei temi in `settings.json` la nativa non li usa più.
- `preview_size` nella nativa è la grandezza del puzzle *rispetto al tempo* (`centro.slint`,
  `rapporto`), nell'app Tauri un moltiplicatore della sua formula: stessa chiave e stesso valore
  predefinito, diverso apposta (vedi `DESIGN.md`, "Grandezze di tempo e puzzle").
- Attività di "Il tuo spazio": la griglia dell'app Tauri (`space_weeks` con 17 settimane), ma la
  carta mostra solo le settimane che le entrano e le accende rispetto al giorno più pieno di
  quelle (`Dati.attivita-massimi`, il massimo da ogni settimana in poi, da `spazio.rs`), non di
  tutte e 17 come `busiest`.
- Impostazioni solo della nativa: `la_core::settings::NATIVE_DEFAULTS` (il test d'oro le conosce),
  con le scelte ammesse in `NATIVE_CHOICES` e la sezione (per "Ripristina questa pagina") da
  `native_section_of`. `left_column_width` / `right_column_width` (0 = automatiche) sono stato
  della finestra; `dashboard_position` (`solve` / `bottom`) mette "Il tuo spazio" sotto la solve o
  in fondo alla colonna destra (`Dati.spazio-in-fondo`, `app.slint`).
- Gara: il core ingoia gli eventi del timer quando conferma o annulla (`round_confirm`,
  `cancel_round` chiamano `take_events`), quindi il tempo a riposo lo scrive `gara.rs`. Una solve
  finita col timer lascia un tentativo in sospeso: la finestra di conferma si apre quando il timer
  torna a riposo (tasto rilasciato, `gara_dopo_timer`); inserimento manuale e DNF senza tempo la
  aprono subito. Finito il turno la sessione torna quella di prima (`sessione(session_state())`).
  `Gara.aperta` (la finestra) è separato da `Gara.finestra` (quale): il contenuto resta mentre
  sfuma via. Diverso apposta dall'app Tauri: niente barra in alto (blocco sotto il tempo e ×);
  Esc a riposo abbandona; abbandonare chiede solo se ci sono tentativi fatti; "Scramble
  sbagliato" spento a 0 riserve invece che nascosto; foglio PNG / PDF salvato dove si sceglie
  (finestra dei file di Windows) invece che in Download; niente voce "Stampa".

### Slint: insidie

- Una riga che si divide in colonne secondo la propria larghezza va in un `Rectangle` con
  `min-width` / `preferred-width` 0 e il layout dentro largo quanto lui (altrimenti ciclo di misure).
- Larghezze uguali in una riga: figli con `preferred-width: 0px; min-width: 0px`. Aree che
  mostrano un'immagine disegnata: `preferred-*` 0, altrimenti l'immagine allarga il layout.
- Un'altezza che dipende dalla misura del genitore crea un ciclo: passarla come `in property`
  calcolata dalla finestra.
- Un elemento dentro `if` non dà misura a un genitore che non è un layout: i contenuti
  condizionali vanno dentro un layout sempre presente.
- I pulsanti hanno `horizontal-stretch: 0`, altrimenti si dividono la riga con il testo.
- Testi o misure nascosti che servono solo a misurare stanno in un `Rectangle` largo e alto 0.
- `drop-shadow` richiede uno sfondo o un bordo (`background: #00000001` basta).
- Una carta che calcola i suoi pezzi dalla propria larghezza (le tessere degli obiettivi del
  Profilo) ha il figlio con `x`, `y`, `width` e `height` scritti: altrimenti il figlio le dà la
  misura minima e la misura si rincorre.
- Gli `id` dentro un `if` non si leggono da fuori: un menu condizionale che serve alla misura del
  genitore si conta (voci × altezza della voce) invece di leggerne l'altezza.
- Linee di 1 px a scale frazionarie (75 %, 125 %) possono cadere tra due pixel e sparire: metterle
  a una distanza che sia un numero intero di pixel a quelle scale.
- Spaziature come Qt dove si copia l'app Python: `addSpacing(n)` aggiunge n una volta sola, quindi
  layout con spaziatura 0 e spazi scritti uno per uno.
- Slint e winit non danno l'istante dell'evento tastiera: il timer usa l'istante di arrivo.
- Il disegno a software colora un testo di un colore solo: con una sfumatura usa il primo. Un
  testo sfumato (il tempo d'oro dei record, `TempoOro` in `ui/profilo.slint`) si ripete in
  strisce orizzontali ritagliate, ognuna col suo tono, sul tratto che le cifre occupano davvero.
- Finché una `PopupWindow` è aperta, Slint toglie il mouse al resto della finestra (a chi sta
  sotto arriva "uscito"). Per questo i suggerimenti non sono finestre a comparsa:
  `ConSuggerimento` scrive testo e posto nel globale `Suggerimento`, e un'unica `Bolla`, l'ultimo
  figlio di `app.slint`, li disegna. Un elemento sparito sotto il mouse non riceve più eventi:
  chi mostra il suggerimento lo tiene vivo con un battito, e senza battito si chiude.
- Un figlio con `x` o `y` scritte non conta nella misura del genitore. Per una `PopupWindow` è
  grave: misura zero e ogni clic sulle voci cade "fuori" (il menu si chiude e il clic passa a ciò
  che sta sotto), anche se il menu si vede intero. Per questo l'entrata di `Elenco` (`casa.slint`)
  muove uno strato interno, e un rettangolo vuoto senza posizione dà al menu la sua altezza. Le
  voci dei menu stanno in un `Flickable`, che trattiene la pressione: nelle foto senza finestra
  si provano con `clic-lento`, non con `clic`.

## L'app Tauri: `lookahead/app/` (nell'archivio)

SvelteKit in modalità SPA, guscio Rust in `app/src-tauri` (`lib.rs`: comandi, tick del timer,
ascolto dello Stackmat; riesporta `la_app`). Stato condiviso in `src/lib/app.svelte.ts`,
componenti in `src/lib/components` (`Dialog`, `Menu`, `Select`, `Segmented`, `Icon`, `Toast`),
token in `src/app.css`, aspetto in `src/lib/theme.ts`, testi in `src/lib/i18n.ts`.

- I comandi girano su più thread: quelli del timer vanno in fila (`app.timerCall`).
- Menu e avvisi con la Popover API; finché `app.menus` > 0 i tasti non arrivano al timer.
- Il suo Profilo usava `la-app/src/core/profile_v1.rs`, che nel core c'è ancora ma non serve più a
  nessuna app; `core/profile.rs` e `core/profile/` sono quelli della nativa.

## Sincronizzazione (Supabase)

- SQLite resta la fonte di verità; il cloud è una copia. Account facoltativo.
- Tabelle: `profiles`, `sessions`, `solves`, `settings` (una riga per chiave), `goals`,
  `competitions`, Storage per le immagini. Row Level Security su tutto (`user_id = auth.uid()`),
  nell'app solo la chiave pubblica.
- L'app non scrive nelle tabelle: chiama `sync_push_v1` / `sync_pull_v1` (contratto versionato;
  un `_v2` nasce accanto). Invio a blocchi e idempotente, ricezione dal cursore; vince la riga più
  recente, un'eliminazione vince su una modifica. Primo accesso: unione per UUID.
- Accesso: email con conferma e Google, token nel portachiavi del sistema. Google sul PC
  (`la-sync/src/google.rs`): PKCE nel browser di sistema con ritorno su un server HTTP
  dell'app in `127.0.0.1` a porta libera (RFC 8252), niente protocollo `lookahead://` da
  registrare; prima si chiede a `/auth/v1/settings` se il provider è acceso. Sul telefono
  (`la-mobile/src/account.rs`, Custom Tabs in `SchermataAccount.kt`): stessa sfida PKCE
  (`google_pkce` / `exchange_pkce_code`) con ritorno su `lookahead://callback` (`MainActivity`
  `singleTask` + verificatore cifrato nel portachiavi per reggere la chiusura in background).
  Restano sul dispositivo scala, microfono, percorsi, geometria della finestra
  (`Settings::is_device_key`).
- Schema del cloud: migrazioni in `supabase/migrations/`, prima si aggiunge, poi si migra, solo
  dopo si toglie. Il cloud dichiara la versione minima dell'app.

## Telefono

App Android in Kotlin + Jetpack Compose con Material 3 Expressive (`lookahead/mobile`, stack e
comandi nel suo `README.md`). La logica è il core, attraverso UniFFI: il crate `la-mobile` adatta
i tipi e non ha regole sue. Barra in basso con cinque schede (Timer · Tempi · Statistiche ·
Profilo · Impostazioni).

- **Le solve sono quelle del PC:** `la-mobile/src/archivio.rs` (`Archivio`) tiene il `Core` di
  `la-app` (senza la feature `audio`, cioè senza `cpal`) sul database `lookahead.db` nella
  cartella dell'app. Sessioni, righe della lista, medie, record, posti (PB, PB2...), scramble da
  fare, penalità, commenti, eliminazione e annulla sono le sue; `Sessione` e `Modifica` sono
  `SessionState` e `Patch` con i nomi italiani (le righe da `da` in poi sostituiscono la coda).
  Il tempo arriva già misurato da `TimerTocco` e si registra con `Core::add_timed_solve`,
  origine `Input::Touch`. **Una sessione del telefono per evento**, "3x3 mobile", "2x2 mobile"
  (`nome_mobile`): così le solve del telefono restano separate da quelle del PC. Cambiare evento
  sul telefono non è `Core::select_event` (la sessione usata più di recente, che può essere del
  PC): si apre l'ultima sessione che il telefono ha aperto per quell'evento (meta
  `mobile_last_session_<evento>`, che resta sul dispositivo e si scrive a ogni sessione aperta dal
  telefono), se no "<evento> mobile", che nasce se manca. Al primo avvio senza solve la sessione
  vuota diventa "3x3 mobile". Chi aveva la prima versione (una sola sessione "mobile" del 3x3,
  meta `mobile_session`) la ritrova come "3x3 mobile", e se era aperta una sessione del PC passa a
  quella del telefono dello stesso evento (una volta, meta `mobile_sessions_per_event`).
- **Un solo thread per il core** (`StatoSessione.kt`): le chiamate scrivono su disco e a volte
  aspettano uno scramble, quindi vanno in fila su `Dispatchers.IO.limitedParallelism(1)`; il
  database si apre lì e le chiamate che arrivano prima aspettano (una solve fermata nel primo
  secondo non si perde). Lo scramble mostrato è sempre quello del core, che lo salva con la solve.
- **Tempo a timer fermo = l'ultima solve**, come sul PC: all'avvio e dopo ogni modifica
  (`Modifica::testo_fermo` → `TimerTocco::testo_fermo`). +2 e DNF sotto il tempo cambiano
  quella solve; ci sono solo a timer fermo, e un dito sopra di loro non arma il timer (il gestore
  dei tocchi ignora i tocchi già consumati).

- **Account = `la-sync`**, lo stesso del PC (`la-mobile/src/account.rs`): accesso, registrazione e
  recupero con il codice a 6 cifre, `sync_once` con una connessione sua al database (mai nella
  fila del core), controllo dell'account (`check_account_match`: unire i dati del telefono,
  cambiare account con la copia di sicurezza). I token li tiene il telefono, cifrati con una chiave
  del portachiavi di Android in `noBackupFilesDir` (`account/Portachiavi.kt`); un file che non si
  decifra vale come nessun accesso. Il giro (`StatoAccount.attiva`) c'è solo con l'app in primo
  piano: ogni 5 secondi invia se ci sono modifiche, ogni minuto riceve, dopo un errore aspetta il
  minuto. Le modifiche dal cloud rileggono il core solo a timer fermo.
- **Impostazioni:** quelle del timer stanno nel core con le chiavi del PC e si sincronizzano
  (`hold_time`, `inspection`, `timer_update`, `millis`, `la-mobile/src/impostazioni.rs`);
  `TimerTocco::configura` le applica, a timer in uso alla fine della solve. Anteprima (2D, 3D,
  nascosta), tema, tavolozza e vibrazione sono solo del telefono (`Preferenze`,
  SharedPreferences), perché il PC vuole l'anteprima in 3D.
- **Tavolozze:** sette, generate con l'algoritmo di Material Theme Builder (`tools/genera_colori.mjs`
  → `ui/theme/Color.kt`): il blu di Look Ahead (predefinito), viola, rosa, arancio, verde, acqua e
  grafite (monocromo, come il tema grafite del PC); niente rosso né giallo, che sono del timer e
  dei record. Ognuna ha i sei schemi (chiaro e scuro, contrasto normale, medio e alto del
  sistema). Da Android 12 c'è anche "colori dello sfondo" (Material You). Si scelgono con dei
  campioni tondi in Impostazioni → Aspetto; lo scelto si trasforma nel biscotto a nove lobi di
  `MaterialShapes`. Rosso e verde del timer e giallo dei record non cambiano.
- **Statistiche = `la_app::core::profile`** (`la-mobile/src/statistiche.rs`, una chiamata sola):
  eventi con solve, totale, media degli ultimi 30 giorni, medie per mese (grafico Vico, solo con
  almeno due mesi), record che esistono (niente trattini), attività degli ultimi 12 mesi con le
  settimane che stanno nella larghezza e la serie di giorni. Si rifanno quando cambiano le solve
  (`StatoSessione.versione`); le ultime di ogni evento restano in memoria, così tornando alla
  scheda ci sono già. **I nomi dei mesi del grafico viaggiano con i dati di Vico** (`extras`), mai
  con la composizione: il modello di Vico si aggiorna un attimo dopo, e un nome vuoto (asse con i
  mesi del nuovo evento sui punti del vecchio) fa cadere l'app. Niente entrata animata della linea
  (`initialAnimationSpec = null`): arriva insieme alla scheda.
- **Ispezione:** fasi e colori del core; durante l'ispezione, come durante la solve, spariscono
  barra, scramble e anteprima; a 8 e 12 secondi una vibrazione doppia (`Quadro::avviso`); il
  tasto indietro la annulla (`TimerTocco::annulla`, Esc sul PC).
- **Timer a tocco = `la_core::timer`** con il dito al posto della barra spaziatrice
  (`la-mobile/src/timer.rs`, `TimerTocco`): primo dito giù = barra premuta, ultimo dito su =
  barra rilasciata. Rosso, verde dopo `hold_time`, partenza al rilascio, stop al tocco, ispezione
  e modi di aggiornamento sono quelli del PC; i colori vengono dal `Tono` del core. L'interfaccia
  chiama `tick` a ogni fotogramma finché il `Quadro` lo chiede. Il tasto indietro ferma la solve
  (tocco + rilascio); app in secondo piano → `release_keys`.
- **Istanti dei tocchi, in millisecondi interi** (`PointerInputChange.uptimeMillis`, stesso
  orologio di `SystemClock.uptimeMillis`), non quelli in cui l'interfaccia li guarda. Il timer del
  core lavora in secondi `f64` e tronca: con istanti interi `(b/1000 - a/1000) * 1000` perde un
  millisecondo circa una volta su due. `la-mobile` calcola quindi il tempo della solve come
  differenza intera tra rilascio e tocco; il core decide solo *quando* si ferma. Chi collega
  altri ingressi a istanti interi fa lo stesso.
- **Scramble e anteprima dal core:** `la_scramble` (fuori dal thread dell'interfaccia: il primo
  del 3x3 costruisce le tabelle, intanto si vede un `LoadingIndicator`), forma e colori da
  `la_puzzles`. L'anteprima sta in basso a sinistra, in piano (net) per impostazione
  (`preview_mode`, predefinito `"2d"` sul telefono), oppure in 3D con `default_view`, che sta in
  `la_puzzles::geometry` ed è la stessa del PC. In 3D non gira da solo (il PC sì): lo si gira con
  il dito come una trackball (quaternione sopra la vista iniziale, 0,8° per dp, inerzia al
  rilascio) e dopo 5 secondi senza toccarlo torna alla vista iniziale con la molla del tema.
  Grandezza e posto si misurano sulla vista iniziale (girando non cresce né si sposta). Il dito lo
  prende solo a timer fermo; a timer in uso le animazioni si fermano e uno scramble nuovo riparte
  dalla vista iniziale.
- **Vibrazioni** (`Vibrazione.kt`, il vibratore e non il feedback della vista, spesso spento):
  leggera al rosso, decisa al verde, un clic allo stop. Rosso e stop partono nel gestore dei
  tocchi, il verde al cambio di fase.
- **Niente suggerimento sotto il tempo** ("tieni premuto..."): l'utente l'ha trovato inutile
  e l'ha fatto togliere. Non rimetterlo.
- **Durante la solve** spariscono barra, scramble e anteprima, senza transizione e senza spostare
  il tempo (restano nel layout con opacità 0, la barra esce dalla composizione); schermo acceso.
- **Architetture:** il core si compila per arm64-v8a e x86_64 e l'APK contiene solo quelle
  (`abiFilters`): JNA porterebbe anche armeabi, x86 e mips, dove l'app partirebbe senza core.
- **Scheda Tempi:** nome della sessione ed evento, i migliori di singolo, ao5, ao12 e ao100
  come tessere unite (solo quelli che esistono; un tocco apre il foglio con tutte le statistiche,
  attuali e migliori, e la media), poi le solve dalla più recente **raggruppate per giorno** in
  liste segmentate di Material 3 Expressive (`SegmentedListItem`: ogni solve è un elemento a sé
  su `surfaceContainer`, angoli grandi ai bordi del gruppo e piccoli tra un elemento e l'altro),
  e il dettaglio dal basso (`DettaglioSolve.kt`, con il numero della solve).
- **Poco testo, niente simboli** (l'utente ha trovato la prima versione affollata e senza
  separazione tra le solve): nelle righe solo il tempo e le medie che esistono, mai trattini al
  posto dei valori che mancano (nemmeno sotto il tempo del timer e nel dettaglio), i nomi delle
  colonne una volta sola in cima, niente numero della solve né stelle. I record si vedono dal
  colore: giallo (`pb` dei temi del PC, in `ColoriLookAhead.kt`) il tempo o la media che era PB,
  pillole "PB2", "ao5 PB" solo nel dettaglio e sopra il tempo fermo (d'oro pieno con la scritta
  nera il record di sempre, `oro`; nel dettaglio "sess. PB" quelli della sola sessione); rosso
  solo per i DNF.
- **Evento dal timer:** pulsante tondo in basso a destra, sopra la barra (`eventi/MenuEventi.kt`),
  con l'icona WCA dell'evento aperto; un tocco apre dal basso gli eventi in griglia, tre per riga
  (icona sopra, nome breve sotto, l'aperto acceso). Ci sono gli eventi della WCA e gli altri solo
  se hanno già una sessione. Prima era il FAB menu di Material 3 Expressive: con dieci voci non
  stava negli schermi più bassi e le ultime finivano sotto il pulsante; il foglio scorre. Cambiare
  evento è `Core::select_event`, come sul PC (la sessione dell'evento usata più di recente, o
  una nuova). Durante la solve il pulsante non c'è.
- **Sessione dalla scheda Tempi:** un tocco sul nome apre le sessioni dell'evento aperto (lista
  segmentata, la aperta scelta, accanto il numero di solve) e "Nuova sessione" (`new_session`,
  con il nome che dà il core). Mentre si cambia sessione o evento lo scramble lascia il posto
  all'indicatore: il primo di un puzzle nuovo può costruire le sue tabelle. Il tempo a riposo
  viene da `Core::idle_text` (l'ultima solve o lo zero).
- **Rinominare, eliminare, riordinare le sessioni** (`tempi/FoglioSessioni.kt`): tenuta premuta
  350 ms una sessione si solleva (una copia sopra un velo che scurisce il resto del foglio, con il
  trascinamento di Material 3: angoli tutti tondi e ombra) e accanto nasce con la molla il menu
  Rinomina / Elimina con le icone; spostando il dito invece di lasciarlo il menu si chiude e la
  sessione segue il dito, le altre si scostano, al rilascio scende nel posto nuovo. Le conferme in
  un `AlertDialog`. Nel core: `rename_session`, `delete_session` e `reorder_sessions`; l'ordine è
  quello di tutte le sessioni del PC e si spostano solo i posti dell'evento
  (`Archivio::riordina_sessioni`). Eliminando la sessione aperta il telefono resta sull'evento
  (`Archivio::elimina_sessione`: la sua sessione usata più di recente, o una nuova se era l'unica),
  mentre il PC apre l'ultima dell'elenco. Le stesse azioni per TalkBack (azioni personalizzate,
  con Sposta su / Sposta giù).
- **Barra in basso:** le larghezze si animano solo nella misura (un `Layout` che legge le molle),
  non nella composizione: con il `ButtonGroup` di Material il peso passava dalla composizione e i
  pulsanti si ricomponevano a ogni fotogramma, insieme alla schermata che entra. Barra e cambio di
  scheda chiedono la frequenza più alta dello schermo (`preferredFrameRate`), che Android 15 e
  dopo abbassa per le animazioni piccole.
- **Schede tenute in vita** (`navigazione/Schermate.kt`, al posto del `NavDisplay` di Navigation 3,
  che buttava via la scheda che usciva e componeva da capo quella che entrava, tutto nel primo
  fotogramma del cambio): una scheda aperta resta composta e misurata, e si dispone (si vede e
  riceve i tocchi) solo quella in cima, più quella che sfuma via. Dopo l'avvio, a timer fermo,
  le schede non ancora aperte si preparano una alla volta senza vedersi. Le pagine dentro una
  scheda (l'account) si buttano via quando si chiudono. Della Navigation 3 resta solo la pila
  (`rememberNavBackStack`, che sopravvive alla chiusura dell'app); il tasto indietro, anche
  predittivo, la accorcia con la stessa dissolvenza (la schermata di sotto compare seguendo il
  dito). Le schede nascoste non leggono niente che cambi durante la solve (la sincronizzazione
  non parte a timer in uso), quindi non lavorano mentre il timer corre.
- **Scramble:** sempre almeno tre righe di spazio (il tempo non si sposta tra uno scramble di
  due righe e uno di tre); quelli lunghi (Megaminx) rimpiccioliscono il carattere (`autoSize`)
  invece di spingere giù il tempo. Anteprima solo per i puzzle che `la_puzzles` sa disegnare.
- Icone degli eventi: le icone WCA di cubing/icons (MIT), le stesse della nativa, convertite
  in vector drawable da `mobile/tools/icone_eventi.py`.
- Bersagli da almeno 48 dp, nessun ritardo al tocco.

## L'app Python (riferimento, nell'archivio)

Python 3.14 + PyQt6 + numpy, pacchetto `cstimerpro/`, avvio `py main.py`, dati in
`%APPDATA%\LookAhead\` (`sessions.json` + `.bak`, `settings.json`, `personal.json`,
`competitions.json`, `scrambles.json`). Test: `py -m unittest discover -s tests` (con `APPDATA`
su una cartella temporanea e `CSTIMERPRO_LANGUAGE=it`). Eseguibile: `tools/build_exe.py`.

| Dove guardare | Per |
|---|---|
| `stats.py`, `analysis.py`, `progress.py`, `insights.py`, `competition.py`, `cases.py`, `search.py`, `timefmt.py`, `stackmat.py` | logica (già portata nel core) |
| `puzzles/`, `scramblers/` | modelli e scrambler (già portati) |
| `ui/main_window.py`, `ui/timer_controller.py` | comportamento della schermata principale e del timer |
| `ui/profile.py`, `ui/profile_pages.py`, `ui/profile_widgets.py`, `ui/charts.py` | Profilo e grafici (riferimento dell'aspetto del Profilo) |
| `ui/session_chart.py`, `ui/personal.py`, `ui/training.py`, `ui/competition.py`, `ui/replay.py`, `ui/onboarding.py` | grafico grande, "Il tuo spazio" e obiettivi, trainer, gara, riproduzione, benvenuto |
| `ui/theme.py`, `ui/widgets.py`, `ui/stage.py`, `ui/responsive.py` | QSS, tempo grande, disposizione |
| `docs/ui-attuale/` | schermate dell'app Python (`tools/schermate.py`) |

Insidie dell'app Python, utili solo se si lancia o si fotografa:
- qualsiasi script che crea `MainWindow` avvia il worker: serve `if __name__ == "__main__":`;
- schermate con `QWidget.grab()` e `WA_DontShowOnScreen`; offscreen serve
  `QT_QPA_FONTDIR=C:/Windows/Fonts`; i tasti simulati falliscono se l'utente usa il PC
  (chiamare `win.timer.key_press/key_release`);
- un'eccezione Python in uno slot fa terminare PyQt (0xC0000409).
