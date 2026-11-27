# Look Ahead — come è fatto il codice

Riferimento da consultare quando serve, non da leggere tutto. Regole di lavoro: `CLAUDE.md`.
Stato e prossimi passi: `docs/STATO.md`. Interfaccia: `lookahead/DESIGN.md`.

Tre app nella stessa repository:

- **`lookahead/native/`**: la nuova app (Rust + Slint). È quella su cui si lavora.
- **`lookahead/app/`**: la nuova app con Tauri 2 + SvelteKit. Riferimento per schermata
  principale e impostazioni finché la nativa non ha tutto; poi si toglie.
- **`cstimerpro/` + `main.py`**: l'app Python (PyQt6). Riferimento di comportamento e, per
  Profilo, dell'aspetto. Non si corregge e non si toglie; i suoi bug noti sono in `STATO.md`.

## Rust: il workspace `lookahead/`

| Crate | Contenuto |
|---|---|
| `crates/la-core` | tempi (`value`, `timefmt`), statistiche incrementali (`stats`), eventi e sessioni (`events`, `model`), ricerca, annulla, analisi, streak e notifiche dei record (`progress`), obiettivi (`goals`), frasi del Riepilogo (`insights`), gara, calendario, macchina a stati del timer (`timer`), impostazioni (`settings`, schema in `assets/settings.json`) |
| `crates/la-puzzles` | geometria, notazione, modelli, Square-1, Clock, ricostruzioni (`recon`), cubie del 3x3, casi del trainer (`cases`, `cases_data`), orientamenti, numeri casuali ripetibili (`rng`) |
| `crates/la-scramble` | two-phase del 3x3 (`cube3`), 2x2 / Pyraminx / Skewb (`small`), Square-1, random-move (4x4, Megaminx, Clock), eventi non WCA, scramble dei casi (`training`) |
| `crates/la-stackmat` | decoder del segnale dello Stackmat (riceve campioni, niente audio) |
| `crates/la-store` | SQLite (`db`: migrazioni numerate, UUID, segnaposto delle eliminazioni, `meta` = valori del dispositivo), lettura dei file dell'app Python (`legacy`) e di csTimer |
| `crates/la-sync` | vuoto: Supabase |
| `crates/la-app` | stato dell'app senza interfaccia, usato da Tauri e dalla nativa: `core.rs` (sessioni, solve, scramble, timer, record, ricerca, notifiche, import, impostazioni), `core/` (`training`, `competition`, `goals`, `space`, `profile` e `profile/`, `profile_v1`, `chart`, `personal`, `images`, `backup`), `preview.rs` (forme e giri dei puzzle), `audio.rs` (Stackmat con `cpal`), `scrambles.rs` (scorta in un thread), `avvio.rs` (tappe dell'avvio) |
| `native` | l'app nativa (sotto) |
| `prototipo-slint/` | workspace a parte, prototipo delle misure; non entra in `cargo test --workspace` |

Dati: `%APPDATA%\it.lookahead.app\lookahead.db` (o `LOOKAHEAD_DATA_DIR`), immagini come file
accanto. La cartella dell'app Python si legge soltanto. Le due nuove app usano lo stesso database.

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
  `ao5 pb`, `pb3 ao12`, `mo3 pb`), trovano tutte le solve di quella media record (richiesta
  dell'utente del 19 novembre); nell'app Python valevano come il PB del singolo più la parola
  "ao5" nel commento. `ao5:pb` resta com'era: la sola solve con cui la media finisce. Le due
  parole devono stare vicine; la classifica è la stessa delle etichette PB della lista.

### Regole del core che non cambiano

- Scramble come TNoodle/WCA (random-state, distanze minime 2/4/6/7); random-move solo per 4x4
  (40 mosse) e Megaminx (Pochmann); Clock random-state per costruzione. Gli scramble del trainer
  non sono mai l'algoritmo al contrario (16-25 mosse, risolti su un altro asse).
- Il cubie del 3x3 coincide con la geometria (c'è un test).
- Una sessione non mescola eventi; cambiare evento apre la sessione di quell'evento usata più di
  recente (dello stesso tipo). Tipi: normale (record, statistiche, Profilo) e Algorithm trainer
  (niente record, fuori dal Profilo, contano per streak e attività). Le gare non sono sessioni.
- aoN con esclusione: fino ad ao12 una per lato, poi il 5% per eccesso; moN media semplice;
  DNF = infinito; singoli troncati, medie arrotondate al centesimo. Le medie stanno dentro una
  sessione; lo storico PB di un evento unisce le sessioni per data. Classifica PB, PB2...: a
  parità di valore il più vecchio sta davanti.
- Penalità: 0, +2 (2000 ms), DNF. Una solve con tempo 0 resta DNF (DNF senza tempo).
- Gara (WCA): valori troncati al centesimo (oltre 10 minuti al secondo), ao5 o mo3 / bo3, cutoff
  e tempo limite (il +2 conta per il limite), riserve E1/E2 mai prese da scramble rimessi.
- Algorithm trainer: OLL 57, PLL 21, COLL 42, ZBLS 302, ZBLL 493, CLL 42, EG 128 (EG-0 = CLL,
  EG-1, EG-2, PBL). COLL, ZBLS, ZBLL, EG-1, EG-2 e PBL vengono da Alg-Trainer di Tao Yu (MIT):
  `tools/import_algsets.py` li scrive in `cstimerpro/assets/algsets/` (mai a mano). Riferimento
  della tabella dei casi = media delle medie dei casi misurati; DNF esclusi e contati a parte;
  scarto = `(media_caso / riferimento - 1) * 100`, negativo = più veloce. Lo strato del caso è
  sempre sopra; `training_top` / `training_front` cambiano i colori, non le mosse.
- Eventi non WCA: Corners / Edges blind (metà cubo mescolata, niente ispezione, bo3), LSLL
  (identificativo `333lsls`, croce e tre slot risolti), 2x2 senza barre. Cross e F2L sono stati
  tolti (`REMOVED_EVENTS`).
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
  la sessione aperta se scelto). Pareggi, DNF e primi valori non notificano. PB2...PBn per i tipi
  scelti, con almeno 4 valori precedenti per posizione.

### Profilo della persona (comportamento)

- **Profilo e Statistiche sono separati** (scelta dell'utente del 20 novembre): le Statistiche
  sono il Profilo dell'app Python (record, andamento, confronto, attività); il Profilo dice chi è
  la persona. Dati in `Core::profile_page` (`la-app/src/core/profile_page.rs`).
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
| `src/app/tempo.rs` | tempo grande: ridisegna solo se cambia qualcosa |
| `src/app/andamento.rs` | grafico piccolo: dati e tooltip |
| `src/app/spazio.rs` | "Il tuo spazio": fiamma, confronto, attività, obiettivi |
| `src/app/obiettivi.rs` | finestra degli obiettivi: la frase un pezzo alla volta e ciò che resta coerente cambiando una parte, in corso, archivio |
| `src/app/grafico_grande.rs` | grafico grande: stato, gesti, confronto tra sessioni |
| `src/app/statistiche.rs` | Statistiche (il Profilo dell'app Python): stato, dati, disegni, tooltip, righe adattive (`colonne`) |
| `src/app/profilo.rs` | Profilo della persona: dati di `profile_page`, puzzle della vetrina che girano, riquadri delle matite, esporta in PNG |
| `src/app/impostazioni.rs` | finestra delle impostazioni: tabella `GRUPPI`, ricerca, temi, colori, file |
| `src/app/trainer.rs` | Algorithm trainer: set, finestra dei casi, tabella dei casi |
| `src/app/riproduzione.rs` | riproduzione della ricostruzione: passi, giri a tempo (`ripro_timer`), play, velocità, mosse disposte su righe |
| `src/app/gara.rs` | gara: preparazione (modulo), turno in corso, conferma dei tentativi, riserve, abbandono, foglio, storico |
| `src/foglio.rs` | foglio della gara (come `scorecard.ts`): segni comuni, disegnati in PNG (tiny-skia + glifi di `tempo.rs`) o in PDF |
| `src/pdf.rs` | piccolo generatore di PDF (una pagina A4, Helvetica WinAnsi, linee e testo) |
| `src/tema.rs` | impostazioni dell'aspetto → globali `Stile` e `Tema` (come `lib/theme.ts`); opacità della foto secondo tema e luce della foto (`opacita_foto`), velo delle finestre |
| `src/testi.rs`, `src/i18n.rs` | testi; `i18n.rs` è generato da `tools/i18n_nativa.py` da `app/src/lib/i18n.ts` (mai a mano) |
| `src/tempo.rs` | disegno del tempo: glifi del carattere (skrifa + fontique), sette segmenti, alone |
| `src/puzzle.rs` | disegno dei puzzle con tiny-skia (3D, 2D, Square-1, Clock); strati a metà giro (`Anteprima::mossa`, come `turnFrame` / `sq1TurnFrame` di `lib/puzzle.ts`) |
| `src/casi.rs` | disegni dei casi del trainer |
| `src/compatto.rs` | grafico piccolo |
| `src/grafico_grande.rs`, `src/grafico.rs`, `src/grafici.rs` | grafico grande; pezzi comuni; grafici delle Statistiche |
| `src/sfondo.rs` | immagine di sfondo e vetro dei pannelli (sfocati una volta in un thread) e quanto è chiara la foto (`Luce`) |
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
| `ui/componenti.slint` | mattoni con i valori dell'app Python, usati da Statistiche e grafico grande |
| `ui/simboli.slint` | icone Lucide dell'app Tauri (`tools/icone_tauri_slint.py`) |
| `ui/icone.slint`, `ui/immagini.slint` | icone e immagini degli eventi dell'app Python (`tools/icone_slint.py`) |
| `ui/icone_wca.slint` | icone WCA degli eventi (cubing/icons, MIT: SVG e licenza in `tools/icone_wca/`, `tools/icone_wca_slint.py`) |

- Grafico grande, Statistiche e Profilo sono viste (`Dati.vista`: `grafico`, `statistiche`,
  `profilo`): Ctrl+G apre il grafico, Ctrl+P il Profilo, F11 schermo intero, Esc chiude il
  riquadro aperto o torna al timer; `large_view_fullscreen` le apre sempre a schermo intero.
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

## L'app Tauri: `lookahead/app/`

SvelteKit in modalità SPA, guscio Rust in `app/src-tauri` (`lib.rs`: comandi, tick del timer,
ascolto dello Stackmat; riesporta `la_app`). Stato condiviso in `src/lib/app.svelte.ts`,
componenti in `src/lib/components` (`Dialog`, `Menu`, `Select`, `Segmented`, `Icon`, `Toast`),
token in `src/app.css`, aspetto in `src/lib/theme.ts`, testi in `src/lib/i18n.ts`.

- I comandi girano su più thread: quelli del timer vanno in fila (`app.timerCall`).
- Menu e avvisi con la Popover API; finché `app.menus` > 0 i tasti non arrivano al timer.
- Profilo: in uso la finestra vecchia (`core/profile_v1.rs`, comandi `profile`,
  `profile_compare`); `core/profile.rs` e `core/profile/` servono alla nativa.
- Chiudendo la finestra di `pnpm tauri dev` si ferma anche il server (porta 1420): `pnpm dev`.

## Sincronizzazione (Supabase, da fare)

- SQLite resta la fonte di verità; il cloud è una copia. Account facoltativo.
- Tabelle: `profiles`, `sessions`, `solves`, `settings` (una riga per chiave), `goals`,
  `competitions`, Storage per le immagini. Row Level Security su tutto (`user_id = auth.uid()`),
  nell'app solo la chiave pubblica.
- L'app non scrive nelle tabelle: chiama `sync_push_v1` / `sync_pull_v1` (contratto versionato;
  un `_v2` nasce accanto). Invio a blocchi e idempotente, ricezione dal cursore; vince la riga più
  recente, un'eliminazione vince su una modifica. Primo accesso: unione per UUID.
- Accesso: email con conferma e Google, PKCE con ritorno `lookahead://`, token nel portachiavi
  del sistema. Restano sul dispositivo scala, microfono, percorsi, geometria della finestra
  (`Settings::is_device_key`).
- Schema del cloud: migrazioni in `supabase/migrations/`, prima si aggiunge, poi si migra, solo
  dopo si toglie. Il cloud dichiara la versione minima dell'app.

## Telefono (da fare)

Slint su Android con lo stesso core. Navigazione in basso (Timer · Tempi · Statistiche · Altro);
timer a tutto schermo con il tocco, ultima solve con OK / +2 / DNF sotto; evento, sessione e
modalità in un pannello dal basso; Gara, trainer, obiettivi, impostazioni e account in "Altro".
Bersagli da almeno 44 px, nessun ritardo al tocco, schermo acceso durante la solve, vibrazione.

## L'app Python (riferimento)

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
