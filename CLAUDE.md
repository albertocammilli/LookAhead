# Look Ahead — guida rapida per Claude

Clone desktop di csTimer (timer per speedcubing) in Python 3.14 + PyQt6 + numpy. Interfaccia e
commenti in italiano, con accenti veri (è, più, perché), non apostrofi. Windows 11.

## Avvio e test
- Avvio: `py main.py` (dal sandbox Codex il launcher può non essere disponibile: usare `.venv\Scripts\python.exe` con accesso al runtime locale). Il comando `python` non funziona su questa macchina; l'utente usa `.venv` da PyCharm.
- Test: `py -m unittest discover -s tests` (parsing tempi, medie/DNF, statistiche aggiornate a pezzi (+2, eliminazione),
  salvataggio incrementale, formattatori, scramble, Stackmat (onda quadra e segnale a picchi con salti di
  ampiezza, rumore e ronzio; istanti dei pacchetti; partenza, stop e segnale perso nel controllo del timer),
  coerenza modelli, generatore orfano che si ferma;
  `test_analysis.py`: nomi delle sessioni, import csTimer, statistiche, PB, periodi;
  `test_chart_pan.py`: grafico grande dal vivo o con anteprima, decimazione; `test_ui_speed.py`: alone,
  cubo, impostazioni applicate solo dove servono, +2 manuale, con uno scrambler finto al posto del processo;
  `test_features.py`: medie aoN/mo3 e tabella con + e ×, riquadro "Rispetto al solito", scala e riavvio,
  linee di tendenza, scritta "solve", pagine e ricerca delle impostazioni, finestre separate;
  `test_puzzles.py`: notazione, modelli (4x4, Megaminx, Square-1, Clock), ordine di disegno dello Square-1,
  scramble random-move e Square-1, casi di tutti i set (completi e senza doppioni), rotazioni negli
  algoritmi, scramble dei casi con il bianco e con il giallo sopra; `test_competition.py`: regole WCA,
  storico delle gare e migrazione delle vecchie sfide; `test_modes_core.py`: compatibilità dei dati, sessioni di allenamento, ricerca, annulla,
  classifica dei PB, obiettivi misurabili, ricostruzioni, frasi del Riepilogo; `test_modes_ui.py`: le stesse
  funzioni nella finestra, gara, filtro delle sessioni, medie per caso, riproduzione e anteprime, orientamento
  degli scramble dei casi, finestra dei casi con i set grandi, disegni dei casi;
  `test_reorganized_events.py`: migrazione dei dati rimossi (fasi, Cross, F2L), vincoli e scramble di LSLL,
  Corners / Edges blind e No bars 2x2).
- Eseguibile: `.venv\Scripts\python.exe tools\build_exe.py` → `dist\LookAhead-Setup.exe` (Inno Setup 6,
  `installer/LookAhead.iss`: cartella PyInstaller in `%LOCALAPPDATA%\Programs\Look Ahead`, senza amministratore,
  collegamenti, dati in `%APPDATA%` mai toccati; `--onedir` solo cartella, `--onefile` un file ma avvio lento). `LookAhead.spec` tiene solo i pezzi usati: esclusi OpenSSL, FFmpeg, OpenGL software,
  plugin e traduzioni Qt superflui, numpy random/fft/polynomial. Servono comunque `numpy.ma` (lo usa `np.unique`)
  e `QtNetwork` (lo importa QtMultimedia). Il riavvio dall'exe passa da `start_detached` (`PYINSTALLER_RESET_ENVIRONMENT`).
- Logo dell'app: `cstimerpro/assets/logo.svg` (`icons.logo_pixmap`, `app_icon`); l'icona .ico la genera la build.
- Nei test imposta `APPDATA` su una cartella temporanea, altrimenti tocchi i dati reali dell'utente.
- Dati utente in `%APPDATA%\LookAhead\`: `sessions.json` (+ `.bak`), `settings.json`, `personal.json`
  (profilo e obiettivi), `competitions.json` (solo gare; vecchie sfide e codici rimossi al caricamento), `scrambles.json` (scorte e storico),
  `tables\*.npz` (tabelle dei risolutori, rigenerate se mancano; anche Square-1).

## Mappa del codice (`cstimerpro/`)
| File | Ruolo |
|---|---|
| `events.py` | 10 eventi WCA (`WCA_EVENT_ORDER`) e 4 Non WCA (`NON_WCA_EVENT_ORDER`), tutti in `EVENT_ORDER` (333, 222, 444, 333bf, 333oh, clock, minx, pyram, skewb, sq1) → modello, scrambler, gruppi di casi allenabili, formato di gara (`comp_format`: ao5, bo3 per il 3BLD); mappa tipi csTimer per l'import |
| `timefmt.py` | ms interi; penalità 0 / 2000 (+2) / -1 (DNF); parsing dell'inserimento manuale (1234 = 12.34; `16.48+` = 16.48 con 14.48 sul timer: il tempo scritto comprende già il +2); formattatori comuni `format_value` (nan "-", inf "DNF"), `format_span`, `format_pct` (decimali di tutta l'app da `set_pct_decimals`: 0 o 2) |
| `stats.py` | aoN con esclusione (fino ad ao12: 1 per lato, poi il 5% per eccesso: ao25 2, ao50 3, ao100 5, ao1000 50); moN media semplice; DNF = inf; singoli troncati, medie arrotondate al centesimo; `SessionStats` tiene gli array di ogni solve (`raws`, `pens`, `dates`, `vals`) e le medie: ao5/ao12 subito (`EAGER_KINDS`), le altre alla prima `series(kind)`; `append`/`update`(+2, DNF)/`remove` ricalcolano solo le finestre toccate; gli array non si modificano mai sul posto (le copie dei thread restano valide); `pb_indices`/`pb_set` = record progressivi; `insert` (annulla); `best_values`/`ranks_of` = classifica PB, PB2... (valori e date: a parità di valore il più vecchio sta davanti, il secondo è PB2) |
| `analysis.py` | analisi senza Qt: `describe` (media, mediana, σ, sub-X...), `collect` (solve di un evento in ordine di data, dagli array delle statistiche), `pb_history`, periodi giorno/settimana/mese/anno, `baseline_mask` ("il solito"), `best_avgs`, `period_report` (riepilogo; accetta i PB già calcolati), streak, `linear_trend` (retta delle linee di tendenza, x centrate, pesi facoltativi) |
| `progress.py` | senza Qt: obiettivi e conto alla rovescia (ognuno con `event`/`session`, `goal_applies`), obiettivi misurabili (`GOAL_KINDS`: record, count = N volte singolo/moN/aoN sotto un tempo con medie che non si sovrappongono, streak = solve di fila, daily = N solve al giorno per D giorni, anche di fila; pb = battere il PB della creazione (`pb_and_baseline`: PB e mediana recente da cui parte la barra, ricalcolati con "Ricomincia"); daymean = media della giornata (DNF esclusi) sotto X con almeno N solve, per D giorni; success = almeno P% di riuscite (senza DNF o sotto X) in N tentativi di fila; `new_measurable_goal`, `goal_text`, `goal_progress`: solo solve tra creazione e scadenza, tempi "sotto" in senso stretto; `goal_status` active/done/expired e `goal_archive_info` per l'archivio), streak (`streak_color`), notifiche dei record (`record_hits`: singolo, moN, aoN; periodi giorno/settimana/mese e `ever` = PB, più PB2...PBn con `rank_max` e almeno `RANK_HISTORY` valori per posizione; le statistiche delle altre sessioni restano in cache), `improvement_summary` (media di oggi contro giorno precedente / 7 / 30 / 365 giorni / sempre) |
| `model.py` | `Solve` (`case` dell'allenamento, `recon`: nel JSON un sesto elemento facoltativo; `splits` dei vecchi file ignorato), `Session` (legata a un evento, campo `used`, `kind` normal / training (con `training` = gruppo e casi); `ensure_stats`, `add_solve`/`set_penalty`/`delete_solve`/`insert_solve` tengono allineate le statistiche), `SessionView` (copia leggera per i thread di analisi, con i casi), `Store` (JSON atomico e incrementale: `mark_dirty`, `snapshot` sul thread dell'interfaccia, `write_snapshot` nel thread; import csTimer, backup, `reorder`; `session_for_event(evento, tipo, gruppo)`); nomi predefiniti "Sessione N (cubo)" e "Algorithm trainer PLL (cubo)"; `Store.load` prova il file e poi il `.bak`, scartando sessioni e solve non validi |
| `settings.py` | `DEFAULTS`, `THEMES`, `SECTIONS` (chiavi di ogni pagina delle impostazioni; `"colors.x"` = un solo colore, ripristinato dal tema attuale); `stats_averages` ripulite da `clean_averages`; `puzzle_face_colors(kind)`, `icon_colors()`; `read_ui_scale` per `main.py`; migrazione con `SETTINGS_VERSION` (azzera solo le chiavi estetiche) |
| `stackmat.py` | decoder audio → `StackmatState` (1200 baud, pacchetti da 9/10 byte, anche il protocollo MoYu), senza Qt; mani (`L`/`R`/`C`/`A`) confermate da due pacchetti; riconosce i fronti (campione meno la media dei `lag` precedenti), non i livelli: va sia con l'onda quadra sia con gli adattatori che danno solo un picco per fronte; soglia sull'ampiezza locale (±6 bit, ~5 ms di ritardo) e recente, fronti sulla griglia dei bit; `stamp` = istante della fine del pacchetto contato all'indietro in campioni da `process(x, now)`; segnale perso dopo `OFF_AFTER_S` (1 s) senza pacchetti |
| `cases.py` | casi dell'Algorithm trainer: 3x3 OLL 57, PLL 21, COLL 42, ZBLS 302, ZBLL 493; 2x2 CLL 42, EG 128 (EG-0 = CLL, EG-1, EG-2, PBL). OLL/PLL/CLL scritti qui, gli altri da `assets/algsets/*.json`; `Case.group`/`sub` (sottogruppo: T1, F2L 3...), `label`. `alg_cube`: stato dall'algoritmo inverso, girato *prima* perché finisca dritto (rotazioni iniziali valide; 2x2: angolo DBL fermo); `valid_state`; `_variants` = lo stato con le mosse libere (AUF; ZBLS solo prima; EG anche D): chiave = minima, probabilità = quante; stato casuale del caso; `case_channel`/`parse_case_channel`; `next_case` (mazzo, casuale, probabilità reale, adattiva), `values_by_case`/`case_means` |
| `competition.py` | gara senza Qt: tentativi e valori WCA (troncati al centesimo, oltre 10 minuti al secondo), ao5/mo3, cutoff e tempo limite, BPA/WPA e tempo necessario, `CompetitionStore` (`competitions.json`; `to_data` / `replace_with` per il backup: gare rovinate nel backup lasciano quelle attuali); al caricamento elimina definitivamente i dati delle sfide |
| `search.py` | ricerca nella lista: parole e frasi del commento, tempi (<12, 10-12, 12.3), date (21/09, oggi, ieri), dnf, +2; `matching` con gli array delle statistiche |
| `undo.py` | pila di annulla/ripeti delle solve eliminate |
| `insights.py` | frasi del Riepilogo in quattro famiglie (quando vai meglio, fatica, progressi, casi): confronto con il livello del momento, solo differenze grandi (MIN_EFFECT) e significative (MAX_P) |
| `recon.py` | ricostruzione: mosse in STM, TPS, mosse per riga (commento `//`), controllo che risolva lo scramble |
| `puzzles/geometry.py` | modelli geometrici (adesivi 3D + net 2D) di cubi 2-4, Pyraminx, Skewb, Megaminx (mosse di Pochmann come TNoodle); le mosse sono rotazioni → permutazioni (`turn_rotation` per i giri a metà). Unica fonte di verità per anteprima e risolutori piccoli |
| `puzzles/notation.py` | lettura di algoritmi e ricostruzioni per ogni modello (varianti comuni, gruppi ripetuti o invertiti, commenti "//" = nome della riga) |
| `puzzles/square1.py`, `puzzles/clock.py` | stato e mosse di Square-1 e Clock come TNoodle (`square1.norm_turn`: giri da -5 a 6) |
| `puzzles/models.py` | stessa interfaccia per tutti i puzzle: stato risolto, mosse, scramble, "risolto in qualsiasi orientamento" |
| `scramblers/cube3.py` | two-phase di Kociemba con tabelle numpy e ricerca vettorizzata; ≤21 mosse; 3BLD con mosse wide |
| `scramblers/common.py` + `small.py` | tabella di distanza completa (BFS numpy) per 2x2 / Pyraminx / Skewb, 11 mosse come TNoodle |
| `scramblers/random_move.py` | 4x4 (40 mosse random-move in notazione WCA), Megaminx (Pochmann), Clock (14 mosse WCA: già random-state) |
| `scramblers/square1.py` | Square-1 random-state: porting di sq12phase (forma e parità, poi permutazione), tabelle npz in cache |
| `scramblers/training.py` | scramble di un caso: stato casuale del caso risolto dal two-phase (3x3) o dalla tabella del 2x2; i colori scelti (`training_top` / `training_front`) non cambiano le mosse |
| `scramblers/worker.py` | processo separato (multiprocessing spawn) che genera scramble per canale (evento o "case:pll_Ua"); si ferma da solo se la finestra muore; nessun import Qt |
| `ui/main_window.py` | finestra: 3 colonne in `QSplitter`, filtro tastiera globale, sessioni, solve, salvataggi (`_schedule_store_save(sid)`: solo la sessione cambiata); metodo "Timer" = barra o Stackmat rilevato (`effective_method`, cambio solo a timer fermo); pulsanti Gara e Algorithm trainer (`change_mode`, `current_mode`, `current_channel`: evento o caso), gara (`round`, `_reserve_scrambles` con attesa modale), annulla/ripeti (`undo_delete`/`redo_delete`), notifiche dei record e degli obiettivi in un solo riquadro sotto lo scramble, cliccabile; `show_average_at` (tempi di una media, anche dalla lista e dalle medie sotto il tempo); `apply_settings` diviso in `_apply_*`; `STYLE_KEYS` / `QUIET_KEYS` decidono cosa riapplicare |
| `ui/responsive.py` | colonne laterali adattive: `plan_side` (senza Qt) decide dove vanno statistiche, lista, grafico piccolo, dettaglio e "Il tuo spazio" dalle altezze misurate (`MainWindow._side_heights`); `SideTabs` (schede), `ContentScroll` (alta quanto il contenuto: QScrollArea limita il sizeHint a 24 righe), `FillScroll` (pagina delle schede che chiede poco), `CenterColumn` (timer entro `CENTER_MAX`) |
| `ui/motion.py` | animazioni: `tween` (valore 0→1 con `QVariantAnimation`, una per chiave e oggetto: la precedente va alla fine), `enter`/`leave` (sfumatura con `QGraphicsOpacityEffect` tolto alla fine, niente effetti annidati, spostamento che segue il layout), `fade_window`, `switch_page`; `SlidingIndicator` (pillola accesa di `Segmented` e della navigazione delle impostazioni: nel QSS i pulsanti accesi non hanno sfondo); filtro dell'app: velo del mouse e onda del clic sui pulsanti (`_StateLayer`, nel QSS niente sfondo `:hover`), dialoghi che sfumano; `set_busy` (stati `MOTION_BUSY_STATES`); impostazioni `animations` / `animation_speed`; `CSTIMERPRO_ANIMATIONS=0` le spegne |
| `ui/dialogs.py` | finestre nello stile dell'app: `StyledDialog` (pastiglia con icona e tono, titolo, sottotitolo, `head_right`, `body`, piè di pagina con `add_button` primary/danger/normal/ghost), `card`, `confirm`, `ask`, `message`, `get_text`, `get_int`, `pick_date` (+ `style_calendar`), `BusyDialog`, `AverageDialog` (tempi di una media), `TextDialog`. Niente QMessageBox / QInputDialog / QProgressDialog / QDialogButtonBox nelle altre finestre (c'è un test) |
| `backup.py` | parti extra del backup (senza Qt): profilo e obiettivi, immagine del profilo e di sfondo in base64, gare (`pack_extras`, `restore_files`, `restored_personal`, `competition_count`, `backup_counts`); immagini oltre `MAX_IMAGE_BYTES` (25 MB) restano fuori e l'export lo dice (`oversized_images`). Ogni parte è facoltativa: i backup di prima (solo sessioni, poi senza gare) si ripristinano ancora e quello che non contengono resta com'è (test in `test_lookahead`) |
| `ui/onboarding.py` | benvenuto del primo avvio (evento, come si usa il timer, import da csTimer): solo da `main.py` (`offer_onboarding`), senza solve e con `onboarding_done` falso |
| `ui/intro.py` | animazione d'avvio: logo al centro che vola nell'intestazione |
| `ui/background.py` | `Central`: sfondo sfumato (ed eventuale immagine) tenuto in un'immagine; `BACKGROUND_KEYS` |
| `ui/notices.py` | `Toast` (avvisi brevi) e `RecordBanner` (riquadro dei record sotto lo scramble) |
| `ui/sounds.py` | beep e voce dell'ispezione, caricati alla prima richiesta |
| `ui/queue_reader.py` | `QueueReader`: thread che legge la coda di un processo figlio e consegna i messaggi con un segnale (niente polling) |
| `ui/modes.py` | Timer, Algorithm trainer e Gara; `ModeBar` sopra lo scramble, con pulsanti sotto il testo quando la colonna è stretta |
| `ui/training.py` | disegno dei casi (dall'alto; COLL: spigoli con il solo giallo; EG: anche lo strato sotto; ZBLS: facce U, F, R con lo slot), `CasePickerDialog` (gruppi e sottogruppi con caselle; oltre `BIG_SET` casi gruppi chiusi e disegni all'apertura; la scelta sta in `_selected`, non nei pulsanti), `CaseTable` espandibile (righe fatte solo a tabella aperta), `CaseQueue` (caso corrente e prossimi, per chiederne gli scramble in anticipo) |
| `ui/competition.py` | `RoundController` (tentativi, riserve E1/E2, testo della barra con BPA/WPA), finestre di preparazione, conferma, risultato (foglio PDF/PNG) e storico |
| `ui/puzzle_draw.py` | disegno di Square-1 (3D con ordine per piani separatori, 2D come TNoodle) e Clock, poligoni tagliati e calotte per i giri a metà |
| `ui/replay.py` | `ReplayWindow`: riproduzione della ricostruzione con i giri animati |
| `ui/loading.py` | analisi in un thread: `snapshot` (SessionView), `profile_data`, `LatestJob` (conta solo l'ultima richiesta; risultato con un segnale), `Skeleton` |
| `ui/timer_controller.py` | macchina a stati: IDLE/HOLD/READY/RUNNING/STOPPED + ispezione + Stackmat (`sm_ref` = istante dello zero dello Stackmat, minimo di `stamp - tempo`; partenza, stop coerente e margine del segnale perso: vedi "Stackmat") |
| `ui/stage.py` | `TimerStage`: impagina cubo + tempo (o casella manuale); `Segmented` (controllo a pillola) |
| `ui/widgets.py` | `polygon_xy` (QPolygonF da numpy), `load_oriented` / `circle_pixmap` (immagine del profilo), `ClickChip`, `TimerDisplay` (celle a larghezza fissa, 7 segmenti ma le parole come "solve" con il font, `fixed_px` e `pad` impostati dallo stage, alone con `exp_blur` a un quarto della risoluzione, in cache; se cambiano solo cifre ridisegna soltanto quelle), `ScrambleText`, `AutoTextBox`, `show_full_screen`, `show_maximized` e `separate_window_flags` (finestre separate) |
| `ui/session_panel.py` | colonna sinistra: evento, tutte le sessioni (filtro evento opzionale), metodo, pulsanti Gara / Algorithm trainer, statistiche (`StatsTable`: singolo, mo3 e le aoN di `stats_averages`; + nell'intestazione, × al passaggio del mouse), medie dei casi, ricerca, lista tempi (`SolveListModel` con filtro ed etichette PB, PB2... di `RankDelegate`), grafico piccolo |
| `ui/personal.py` | riquadri "Il tuo spazio" (streak, rispetto al solito con clic destro per il riferimento, attività, obiettivi attivi), profilo, obiettivi (righe `GoalRow` con barra: `paint_goal_bar` sfuma dall'accento a `timer_ready` verso il traguardo; altezza della voce = riga + `ITEM_PAD` del QSS) e archivio (completati con tempo impiegato e % di tempo avanzata, scaduti con l'avanzamento; "Riprova" con la stessa durata) |
| `ui/charts.py` | grafici disegnati con QPainter (griglia comune `draw_y_grid`): `SessionChart` (zoom/trascina/tooltip, PB e DNF; immagine in cache e mouse disegnato sopra; linee a pezzi con `_polyline`, tratto sottile per le dense, decimazione M4; anteprima leggera solo se un disegno supera `PREVIEW_AFTER_MS`; retta di tendenza dei singoli visibili con `set_trend`), istogramma, barre, linee nel tempo (`TimeSeries.pen_style` per la tendenza tratteggiata), calendario attività |
| `ui/session_chart.py` | `ChartPanel` (sotto la lista: solo la linea dei tempi con PB e DNF) e `ChartWindow` (schermo intero: confronto tra sessioni, statistiche dell'intervallo visibile) |
| `ui/profile.py` | finestra Profilo (dati caricati in un thread, in cache in `MainWindow.profile_cache`); le pagine (Riepilogo del periodo, Record, Andamento, Confronto tra periodi, Attività) in `profile_pages.py`, i loro mattoni (`StatTile`, tabelle, `ResponsiveRow`...) in `profile_widgets.py` |
| `ui/session_manager.py` | ordine delle sessioni con trascinamento, rinomina |
| `ui/solve_detail.py` | colonna destra: dettaglio solve (+2 e DNF che si tolgono con un altro clic, elimina, etichette PB e caso, data, scramble, commento, ricostruzione con "Riproduci") |
| `ui/theme.py` | foglio di stile QSS generato dalle impostazioni (proprietà: `panel`, `ghost`, `seg`, `chip`, `heading`...) |
| `ui/scramble_manager.py` | scorta di 10 scramble per evento, storico per "Ultimo", persistenza; gli scramble arrivano con `QueueReader` |
| `ui/audio_input.py` | cattura con QtMultimedia → `StackmatDecoder` in un processo a parte (spawn, `QCoreApplication`); stati e livello tornano su una coda letta da `QueueReader`; `STACKMAT_STATUS_COLORS` |
| `ui/puzzle_view.py` | anteprima 2D/3D (adesivi trasformati in blocco con numpy); orientamento come matrice (trackball senza limiti), rotazione automatica sull'asse U-D, in pausa mentre si tiene premuta la barra; frecce ← → ↑ ↓ = la faccia successiva perfettamente davanti e dritta (`facing_target`, giro più corto, sine out), poi rotazione automatica ferma per `preview_arrow_pause` s |
| `ui/settings_dialog.py` | finestra impostazioni modale: pagine raggruppate in `GROUPS` (Cronometro, Schermata principale, Aspetto, Altro), navigazione `NavList`, ricerca su tutti i testi delle pagine, sezioni con `_section`, colonne allineate da `_align_forms`; modifiche applicate subito |

## Invarianti e scelte da non rompere
- Gli scramble seguono TNoodle/WCA (random-state, distanze minime 2/4/6/7). Random-move solo dove lo decide la WCA o
  dove il random-state è troppo pesante: 4x4 (40 mosse), Megaminx (Pochmann); il Clock è random-state per costruzione.
- Il modello cubie del 3x3 deve coincidere con `geometry.py` (c'è un test apposito).
- Una sessione non mescola eventi: cambiare evento apre la sessione di quell'evento usata più di recente (dello stesso tipo).
- Tipi di sessione utilizzabili: le normali (record, statistiche, Profilo) e quelle di Algorithm trainer (niente record, escluse dal Profilo, contano per streak e attività). Le gare non sono
  sessioni: finiscono in `competitions.json`. Gli scramble vanno per canale: l'evento o
  "case:<caso>@v2-<sopra>-<davanti>" (`cases.case_channel`).
- La barra spaziatrice non deve avviare il timer se il focus è in un campo di testo (vedi `eventFilter`).
- Il tempo grezzo (senza penalità) è sempre visibile accanto al timer o alla casella manuale.
- Le modifiche alle impostazioni sono raggruppate (`_apply_timer`, 35 ms). `apply_settings` rigenera tutto il QSS,
  ma solo se cambia una chiave di `STYLE_KEYS` (ripassa ogni widget: ~0,8 s); con sole chiavi di `QUIET_KEYS`
  lista, statistiche e riquadri non si ricalcolano. Una chiave nuova, se non è in `QUIET_KEYS`, li ricalcola.
- Durante la solve il thread dell'interfaccia deve restare libero: un ridisegno lento ritarda la lettura dello
  stop (tempo più lungo). Sfondo, grafici e alone sono immagini in cache; il cubo non ruota mentre si tiene la barra.
- Il cubo accanto al tempo si nasconde durante ispezione e solve (`NO_CUBE_STATES`).
- Nome dell'app: "Look Ahead" (`APP_NAME`); il pacchetto Python resta `cstimerpro`. Cartella dei dati
  `%APPDATA%\LookAhead`: al primo avvio `paths.data_dir` copia quella vecchia (`CsTimerPro`, lasciata intatta)
  e corregge i percorsi delle immagini in `settings.json` e `personal.json`.
- Scramble dell'Algorithm trainer 3x3 (`scramblers/training.py`): mai la soluzione più corta (sarebbe
  l'algoritmo al contrario). Lo stato si risolve su un altro asse (prima soluzione, come min2phase) e, se
  resta corto, con un'apertura casuale di 4 mosse: 16-25 mosse su tutte le facce (test in `test_puzzles`).
- Modalità concentrazione (`focus_mode`, tasto F a timer fermo o pulsante accanto allo scramble): colonne
  laterali e medie nascoste anche da fermo. PB2... nelle notifiche solo per `notify_rank_kinds`.
- Animazioni (`ui/motion.py`): dalla pressione della barra alla fine della solve (`MOTION_BUSY_STATES`)
  `motion.set_busy(True)` porta alla fine quelle in corso, salta le nuove e toglie il filtro dei pulsanti;
  `_on_timer_state` lo chiama per primo. Ogni animazione deve avere uno stato finale corretto anche se
  saltata (animazioni spente o solve). Mai collegare `destroyed` a codice Python (crash nella garbage collection).
  Avvio (`_reveal`): con `startup_animation` il logo compare al centro e vola nell'intestazione
  (`ui/intro.py`, solo disegno, niente al riavvio con passaggio di consegne), poi le colonne salgono in sequenza.
  Cambi di vista (Timer / Gara / Algorithm trainer in `change_mode`, `_set_round_ui`, sessione di tipo diverso):
  `motion.morph` fotografa `central`, applica il cambio e fa sfumare la foto sopra le colonne che entrano;
  annidato esegue solo il cambio; dopo la solve riga nuova e
  statistiche cambiate si accendono, il grafico sfuma e pulsa sulla solve, il cubo e le colonne tornano sfumando.
- Colonne laterali (`responsive.plan_side`, ricontrollato a ogni ridimensionamento e quando il dettaglio cambia
  altezza): a sinistra sempre i controlli, la lista dei tempi e il grafico piccolo sotto la lista; il dettaglio
  della solve non si taglia mai (altezza misurata sul riquadro, senza le righe che dipendono dalla singola solve;
  se non sta intero va in una scheda); statistiche sopra la lista se ci stanno, altrimenti a destra; "Il tuo
  spazio" in fondo a destra se ci sta, altrimenti scheda (`TAB_MIN` = scheda utile sotto il dettaglio). Sotto
  `COMPACT_BELOW` (760 px): didascalie nascoste, grafico piccolo 100 px, lista da 4 righe. Con una colonna sola
  alla finestra minima il grafico va nella scheda Statistiche (unica eccezione).
- Grafico grande e Profilo "in finestre separate": finestre senza genitore (pulsante nella barra delle applicazioni),
  aperte ingrandite con la normale barra del titolo di Windows (`show_maximized`); F11 per lo schermo intero.
- La scala dell'interfaccia (`ui_scale`) diventa `QT_SCALE_FACTOR` in `main.py`, prima della `QApplication`:
  cambiarla (come la lingua) richiede il riavvio. `MainWindow.restart_app` lo fa senza far sparire la finestra:
  salva tutto e ferma i processi figli (`_flush_all`), da lì non scrive più (`_frozen`), avvia la nuova istanza
  con `--ready-file=<file>` (`_spawn`: `QProcess.startDetached` come sempre, mai un processo senza console,
  altrimenti i suoi figli aprono terminali neri; `DetachedProcess.poll` dice se è ancora vivo) e mostra una
  finestrella d'attesa; la
  nuova istanza crea il file al primo disegno (`_reveal`, `ready_file` impostato da `main.py`) e solo allora la
  vecchia si chiude (`_handed_over`: `closeEvent` non salva e non rilancia). Se la nuova muore prima, riavvio
  classico (chiudi, salva, rilancia). Test in `test_restart.py`.
- Metodi di inserimento: solo `space` ("Timer") e `manual`. Con `stackmat_auto` il processo dell'audio ascolta sempre
  e il timer passa a Stackmat finché c'è il segnale; nei test l'ingresso audio va sostituito (`FakeStackmat`).
- Tabella delle statistiche: singolo e mo3 sempre presenti; le aoN vengono da `stats_averages` (ordinate, 3-100000).
- Nome predefinito delle sessioni: "Sessione N (cubo)" con N = massimo esistente + 1 (`Store.default_name`);
  l'import da csTimer trasforma i nomi numerici nello stesso formato e lascia quelli scelti dall'utente.
- Le medie (ao5...) si calcolano dentro una sessione; lo storico PB di un evento unisce le sessioni per data.
- Le solve si modificano con `Session.add_solve` / `set_penalty` / `delete_solve` (statistiche allineate senza
  ricalcolo), poi `_schedule_store_save(sessione.id)`; senza argomento si riscrivono tutte le sessioni (ordine,
  nomi, import). Le statistiche si ottengono con `ensure_stats(millis)`, mai con un `recompute` diretto.
- I thread di analisi lavorano su `SessionView` (array immutabili); i risultati tornano con `LatestJob`.
- I processi figli (scramble, audio) controllano `multiprocessing.parent_process()`: se la finestra muore si fermano.
- Nei grafici il colore identifica la serie (tempi, ao5, ao12, ao50, ao100), il tratteggio la sessione;
  il giallo è riservato ai PB, il rosso ai DNF.

## Insidie note
- Schermate: `QWidget.grab()` con `WA_DontShowOnScreen` sulla piattaforma reale funziona. Offscreen richiede
  `QT_QPA_FONTDIR=C:/Windows/Fonts` e sostituisce i font. I tasti simulati falliscono se l'utente usa il PC
  (la finestra perde l'attivazione): per le schermate chiama direttamente `win.timer.key_press/key_release`.
- Qualsiasi script che crea `MainWindow` avvia il worker: serve `if __name__ == "__main__":`.
- Il QSS sovrascrive `setFont` se imposta `font-size` su `*`: il font dell'app si imposta con `QApplication.setFont`.
- Heredoc bash con apostrofi italiani a volte si rompono: per modifiche lunghe scrivi uno script su file.
- `grab()` di un widget figlio (es. il contenuto di una QScrollArea) viene su sfondo grigio: i pannelli sono
  trasparenti. Per schermate fedeli cattura la finestra intera.
- QtMultimedia tiene il GIL mentre apre il microfono (0,1-2 s): per questo l'audio sta in un processo a parte;
  un thread non basta. Il figlio importa `cstimerpro.ui.audio_input`: niente QtWidgets lì.
- Caratteri assenti dal font dell'interfaccia (es. ★) costano ~0,4 s alla prima ricerca di un font di ripiego:
  disegnarli come icona (`ui_icon("star", ...)`).
- Linee spesse con antialiasing: mai una spezzata unica di migliaia di punti (3000 punti: ~750 ms); `_polyline`
  la disegna a pezzi con lo stesso aspetto.
- Il primo disegno di testo del processo carica i font (~0,4 s): nelle misure e nei test di velocità si conta
  dal secondo disegno.
- `showFullScreen()` su una finestra figlia la lascia spostata di 8 px e sotto la barra delle applicazioni:
  usare `show_full_screen`, che parte dalla geometria esatta del monitor.
- `showFullScreen()` e poi `showMaximized()` su una finestra `WA_DontShowOnScreen` torna "normale" dopo gli eventi:
  per questo `test_embedded_view_preserves_the_main_window_state` simula lo stato della finestra (metodi
  `windowState`, `isFullScreen`, `show*` sostituiti sull'istanza) invece di leggerlo da Qt.
- Una `QLabel` che va a capo accanto a uno spazio elastico viene ristretta alla larghezza minima: darle lo stretch.
- Un'eccezione Python in uno slot fa terminare PyQt (codice 0xC0000409, spesso senza traceback visibile). Nei test
  con `MainWindow`: `processEvents()` prima di chiudere `_save_pool`, poi le cancellazioni rimandate con
  `sendPostedEvents(None, QEvent.Type.DeferredDelete)`. `loading.POOL` non si chiude mai nei test (è condiviso tra
  i moduli: un calcolo chiesto a pool chiuso fa cadere PyQt); per aspettare i calcoli in corso
  `test_ui_speed.drain_analysis_pool()`.
- `deleteLater()` su un widget ancora visibile lo lascia a schermo fino al giro successivo dell'event loop (e con la
  geometria predefinita 640×480 se non era mai stato disposto): nasconderlo prima. Negli script senza `exec()` le
  cancellazioni rimandate non avvengono mai: `sendPostedEvents(None, QEvent.Type.DeferredDelete)`.
- Un figlio aggiunto a un layout di un widget già visibile si mostra con una chiamata in coda: nei test
  `processEvents()` prima di controllare `isHidden()`.
- Git: branch `main`, commit solo su richiesta, messaggi in italiano.

## Eventi e viste (settembre 2026)
- Tempi divisi e Sfida sono rimossi. `Store.load` elimina le sessioni `kind=phases` e i dati `splits`
  da `sessions.json` e dal `.bak` (`purge_removed_sessions`, idempotente, persiste subito); `KIND_PHASES`
  resta solo per questo. `Solve.from_json` ignora un eventuale `splits`. `CompetitionStore` scarta i turni con
  `challenge` e i dizionari `received` / `challenges`. Nel codice non resta altro delle due funzioni.
- `ui/event_selector.py`: selettore con sottomenu “Non WCA events”. Eventi: `333corners` e `333edges`
  (Corners / Edges blind: metà solve, `blind=True`, niente ispezione, bo3 in gara), `333lsls` (si chiama
  "Last slot last layer (LSLL)"; l'identificativo resta quello vecchio perché è nei dati) e `222nobar`.
  Sessioni, statistiche e scorte hanno canali distinti. Cross e F2L sono stati tolti (novembre 2026):
  `events.REMOVED_EVENTS`; `Store.load` copia `sessions.json` in `sessions.prima-rimozione-cross-f2l.json`
  (`REMOVED_COPY`, mai sovrascritta) e poi elimina le loro sessioni da file e `.bak` (un evento
  sconosciuto, altrimenti, diventerebbe una sessione 3x3).
- `scramblers/non_wca.py`: LSLL (`partial_cube`) conserva croce e tre slot,
  mescolando DLF/FL e l'ultimo strato; `half_cube` mescola solo gli angoli o solo gli spigoli (tutti
  gli stati con la stessa probabilità, permutazione sempre pari: l'altra metà è risolta). Giallo sopra e verde davanti (`DLFURB` nei colori del modello):
  il bianco è sotto e lo slot verde-rosso è davanti a sinistra (angolo 5 e spigolo 9).
  Il 2x2 senza barre non ha adesivi adiacenti dello stesso colore su nessuna faccia; il campionamento
  fissa DLB per il risolutore U/R/F. I test applicano davvero gli scramble ai modelli geometrici.
- Nessuna combobox Modalità. Pulsanti separati Gara e Algorithm trainer, con indicazione della vista
  attiva e ritorno al timer. `_competition_mode` è distinto da `round`: la pagina Gara resta attiva tra
  i turni e ha un evento proprio, senza creare sessioni. `_apply_context_visibility` nasconde sessioni,
  statistiche, grafici e dettagli ordinari in gara. Tra i turni il timer non registra solve.
- Tutte le sessioni sono visibili per default, anche quelle di Algorithm trainer. Sceglierne una
  aggiorna evento e vista. `sessions_filter_event=True` limita l'elenco all'evento attivo; toggle in
  Impostazioni → Statistiche e grafici → Sessioni. Vale anche per il filtro iniziale del gestore.
- Algorithm trainer: tabella espandibile di tutti i casi del set nella sessione corrente. Riferimento =
  media delle medie dei casi misurati (ogni caso pesa allo stesso modo); DNF esclusi e contati a parte,
  +2 incluso. Scarto = `(media_caso / riferimento - 1) * 100`: negativo indica un caso più veloce.
  Nessuna ao5/ao12 del miscuglio di casi nella vista trainer.

## Set dell'Algorithm trainer (settembre 2026)
- COLL, ZBLS, ZBLL, EG-1, EG-2 e PBL vengono da Alg-Trainer di Tao Yu (MIT, commit fissato): li importa
  `tools/import_algsets.py` (serve la rete; la prima variante valida di ogni caso, controlli di gruppo e
  doppioni) in `cstimerpro/assets/algsets/` con la licenza. Non modificare i JSON a mano: rilancia lo script.
  I PLL dello ZBLL, i due COLL con gli angoli orientati (PLL T e Y) e l'EG-0 si generano da OLL/PLL/CLL.
  I nomi di gruppi e sottogruppi scritti in italiano nei JSON (ZBLS, "Angoli orientati") passano da
  `tr` in `cases._load`: le loro traduzioni stanno in `en.json` (c'è un test).
- Le fonti stanno in Impostazioni → Informazioni, non nell'interfaccia del trainer. LEG-1 non è un set a parte:
  stessi casi e scramble dell'EG-1.
- `training_top` / `training_front` (predefiniti "white" e "green", qualsiasi coppia di colori adiacenti:
  `orientation.py`): i colori con cui si tiene il cubo. Lo strato del caso è sempre sopra, quindi con il
  bianco sopra l'ultimo strato è quello bianco (scelta confermata dall'utente). Le mosse non cambiano:
  cambiano i colori dell'anteprima e il testo della barra. `training_orientation_version` 3 porta una
  volta sola le impostazioni vecchie al nuovo predefinito.

## Robustezza e regole aggiunte (ottobre 2026)
- File dei dati rovinati non fermano l'avvio: `Store.load` controlla forma e contenuto di ogni candidato
  (file, poi `.bak`) e salta solve e sessioni non valide; impostazioni, gare e `scrambles.json` ignorano i
  valori del tipo sbagliato. La ricerca non solleva mai eccezioni su date strane (prima del 1970, 29/02).
- `MainWindow._ui_free()` (timer IDLE): ogni finestra, menu, cambio di sessione/evento/modalità e scorciatoia
  passa da lì; una finestra aperta durante la solve si prenderebbe il tasto di stop. Con la finestra che perde
  l'attivazione `timer.release_keys()` annulla HOLD/READY. Segnale dello Stackmat perso durante la solve:
  vedi "Stackmat" (margine, poi IDLE senza registrare). `TIMER_KEYS`: solo quelle chiavi riconfigurano il
  timer, e mai mentre non è IDLE (si applica al ritorno a IDLE).
- Gara: `Attempt.limit` e `over_limit` come proprietà: il +2 conta per il tempo limite (WCA).
- `analysis.describe(..., averages=False)` sui dati di più sessioni insieme (le medie restano nella sessione);
  `analysis.local_parts` / `local_days` convertono le date in giorni locali in blocco (ora legale compresa).
- `settings.RESTART_KEYS` (lingua, scala): "Ripristina tutto" non li tocca.
- Scramble: il worker rimanda `("drop", canale, n)` quando non può generare, `ScrambleManager` riavvia il
  worker morto (al massimo 3 volte al minuto); gli scramble rimessi da "Ultimo" stanno in `returned` e le
  riserve della gara non li usano mai. Scramble del trainer e di F2L/LSLS: prima soluzione (pochi ms).
- Grafici del Profilo (`TimeLineChart`, `BarChart`): disegno in cache come `SessionChart` (`PlotBase._layer`),
  il passaggio del mouse ridisegna solo il tooltip.
- I test si lanciano con `CSTIMERPRO_LANGUAGE=it` (controllano le frasi italiane); in inglese devono fallire
  solo sui testi, mai far cadere il processo.

## Stackmat (ottobre 2026)
- Adattatore dell'utente ("Microfono (USB Audio Device)"): ampiezza bassissima (±0,02), ronzio a 50 Hz e, invece
  dell'onda quadra, un picco di 1-2 campioni per fronte (positivo in salita, negativo in discesa). Con le mani
  sui sensori l'ampiezza cambia fino a 5 volte (rampe di 17-33 ms, anche dentro un pacchetto) e il rumore arriva
  al 30-40% dei picchi. Fermato, il timer manda 'I' con il tempo (non 'S'); in corsa ' '. Con l'intestazione
  `running = head == " "` già dal primo pacchetto; senza intestazione (o MoYu) conta il tempo che cresce, ma
  mai dal primo pacchetto dopo un segnale perso (un tempo fermo riletto sembrava una corsa: solve fantasma).
- Questo timer non manda mai lo stato delle mani (`L`/`R`/`C`/`A`): con lui il tempo prima della solve resta
  del colore normale. L'intestazione non è nel checksum e un bit sbagliato fa di `I` una `A` (`S` una `C`/`R`):
  le mani valgono solo dal secondo pacchetto uguale di fila (`_prev_raw`), prima c'erano lampi rossi e verdi.
- Su una registrazione vera (170 s, 8 solve) il decoder legge quasi tutti i pacchetti (1453; 10 persi uno alla
  volta, 3 di questi sono il primo pacchetto di stop: lo stop si vede ~0,1 s dopo, il tempo resta giusto).
- `StackmatState.stamp` viene dal `perf_counter` del processo dell'audio: su Windows è lo stesso orologio in
  tutti i processi (verificato, scarto sotto il millisecondo), quindi il controllo lo confronta con il suo.
- `TimerController`: partenza solo con un tempo sotto `SM_START_MS` (1 s) o con due pacchetti in corsa di fila
  che crescono quanto l'orologio. `sm_ref` scende soltanto; un salto all'indietro oltre `SM_SLACK_MS` vale se lo
  conferma il pacchetto dopo. Stop registrato se `ultimo_in_corsa - SM_BACK_MS <= tempo <= (stamp - sm_ref) +
  SM_SLACK_MS`, altrimenti si aspetta il pacchetto dopo; due stop incoerenti di fila: IDLE senza registrare
  (`stackmat_rejected`, avviso). Tempo 0 durante la corsa: IDLE. La penalità dell'ispezione si calcola a
  `sm_ref` (partenza vera, anche se vista in ritardo).
- Segnale perso durante ispezione o solve (`stackmat_gone`, dallo stato spento o dallo stato del processo):
  il timer continua per `STACKMAT_GRACE_S` (5 s, controllato dal tick); se torna si prosegue, altrimenti reset,
  `sm_ignore` (la corsa ripresa non si registra) e `stackmat_lost`. Gli avvisi "Stackmat collegato/scollegato"
  escono solo a timer fermo e solo se diversi dall'ultimo (`_announce_stackmat`).

## Modifiche di novembre 2026
- Gara: lo scramble sbagliato si cambia prima di partire, con il pulsante "Scramble sbagliato (riserva N)"
  nella barra della gara (`MainWindow.use_extra_scramble`: solo a timer fermo, con conferma, finché restano
  riserve). `AttemptDialog` conferma solo tempo e penalità.
- DNF senza tempo (`MainWindow.add_dnf`, pulsante "DNF" a sinistra dello scramble): solve con `raw` 0 e
  DNF, per quando il timer (Stackmat) non parte; in gara è il tentativo. Una solve con `raw` 0 resta DNF
  (`set_penalty` rifiuta il resto, nella gara i pulsanti sono spenti): senza, sarebbe uno 0.00 e un record
  finto. Accanto al tempo e nel dettaglio non si mostra lo 0.00.
- Obiettivi: `progress.goal_place` dice dove sta un obiettivo: "active", "missed" (scaduto senza riuscirci:
  resta nella lista e nel riquadro con la scritta "Obiettivo non raggiunto" e una × in alto a destra) o
  "archive" (completato, oppure scaduto e chiuso con la ×, che mette `archived`; "Riprova" lo toglie).
  `migrate_goals` (`goals_version` in `personal.json` e nei backup): gli obiettivi già scaduti prima di
  questa modifica restano nell'archivio.
- Profilo → Record: "oggi / ieri / N giorni fa" conta i giorni di calendario (`profile_pages.ago_text`),
  non blocchi di 24 ore.
- `test_summary_page_shows_what_the_data_say` non dipende più dalla data: con le 80 solve di prova (a
  partire da 30 giorni fa) le frasi sui progressi (quota di sub-X, mese migliore) in certi giorni del mese
  compaiono davvero; il test controlla che non nascano abitudini inventate e che senza frasi ci sia l'avviso.

## Riscrittura in Rust (da novembre 2026, branch `riscrittura-rust`)
- Piano completo in `docs/piano-riscrittura.md`; schermate dell'app Python in `docs/ui-attuale/`
  (rigenerabili con `tools/schermate.py`). `docs/ui-previews/` sono vecchi bozzetti, non l'app.
- `lookahead/`: workspace Cargo. `crates/la-*` = core senza interfaccia (core, puzzles, scramble,
  stackmat, store, sync); `app/` = Tauri 2 + SvelteKit (Svelte 5, TypeScript) in modalità SPA,
  guscio Rust in `app/src-tauri`. I profili di compilazione stanno solo nel `Cargo.toml` della radice.
- Comandi (da `lookahead/`): `cargo test --workspace`; da `lookahead/app`: `pnpm check`,
  `pnpm tauri dev`, `pnpm tauri build`. `cargo` è in `%USERPROFILE%\.cargo\bin`, `pnpm` in
  `%APPDATA%\npm`: nelle shell già aperte vanno aggiunti al `PATH`. `pnpm` da PowerShell, non da
  Git Bash (lo script di avvio lì sbaglia il percorso).
- L'app Python resta il riferimento di comportamento finché la nuova non ha tutte le funzioni: non
  si corregge e non si toglie. I suoi bug noti sono requisiti della nuova app (piano, punto 8).
- Skill di Emil Kowalski in `.claude/skills/` (design, animazioni, prototipi, telefono): si usano
  per ogni lavoro sull'interfaccia nuova; le regole scelte vanno in `DESIGN.md`.
- Parità con l'app Python: `tools/esporta_dati_oro.py [blocco ...]` scrive `lookahead/golden/*.json`
  (ingressi e risultati dell'app Python, semi fissi: rilanciato deve dare file identici). Un modulo
  per blocco in `tools/dati_oro/` (`tempi`, `modello`, `analisi`, `progressi`, `intuizioni`, `gara`, `puzzle`);
  i test in `lookahead/crates/*/tests/golden_*.rs` li confrontano. Ogni modulo portato aggiunge i
  suoi dati d'oro e aggiorna la tabella di avanzamento della fase 1 nel piano. Dove la nuova app si
  comporta apposta in modo diverso, il test lo dice in un commento e il piano lo elenca.
- Dopo ogni blocco: introdurre apposta qualche errore nel codice Rust e controllare che i test
  d'oro falliscano (poi ripristinare). Se un errore passa, i dati d'oro non coprono quel caso: si
  aggiunge uno scenario all'esportatore.
- I dati d'oro di `analisi`, `progressi` e `intuizioni` usano l'ora locale: si esportano solo con il
  fuso dell'Italia (lo script lo controlla); i test usano `chrono_tz::Europe::Rome`.
- `tools/esporta_dati_oro.py veri` (vedi `tools/dati_oro/veri.py`) confronta Rust e Python sui dati
  veri dell'utente, esportati fuori dal progetto: `cargo test -p la-store --test golden_import -- --ignored`.
- Testi lunghi con apostrofi: mai dentro un heredoc della shell (si rompe); scrivere il file con lo
  strumento di scrittura o uno script Python su file.
- Nel core i valori sono `Val` (tempo, DNF o niente: in JSON numero, `"DNF"`, `null`), le penalità
  `Penalty`, le date millisecondi interi; niente `f64` per i tempi.
- Nel core il fuso (`Tz: chrono::TimeZone`), la lingua (`model::Lang`) e "adesso" sono sempre
  parametri: nessuna funzione legge l'orologio o le impostazioni del PC. I giorni locali sono
  `i32` come `date.toordinal()` di Python (`NaiveDate::num_days_from_ce`).
- `tools/misura_python.py <copia di APPDATA>`: avvio, memoria e tempo dopo una solve dell'app
  Python, per il confronto con la nuova.
- Stato e prossimi passi della riscrittura: `docs/piano-riscrittura.md`, punto 11 ("Da dove riprendere").
  Fase 1 (core) completa; fase 3 quasi completa: stato dell'app in `lookahead/crates/la-app/src`
  (spostato lì da `app/src-tauri/src` il 16 novembre 2026; l'app Tauri lo riesporta in `lib.rs`;
  test con `cargo test -p la-app`) (`core.rs` e `core/*.rs`: training, competition, goals, space,
  profile, backup, chart (confronto tra sessioni, statistiche dell'intervallo, distribuzione),
  personal (nome, bio, immagini), images (file accanto al database); `preview.rs` = disegni e
  giri dei puzzle, `audio.rs` = Stackmat con `cpal`, `scrambles.rs`, `lib.rs` = comandi),
  interfaccia in `lookahead/app/src` (`lib/app.svelte.ts` = stato condiviso, componenti in
  `lib/components`).
- Grafica (fase 2) rifatta il 16 novembre 2026: disposizione dell'app Python, con spaziature,
  movimento e affollamento rivisti. Le regole stanno in `lookahead/DESIGN.md` e valgono per ogni
  schermata: solo token di `app.css` (colori, `--s-*` senza `--s-7`, `--fs-*`), icone di
  `Icon.svelte` e mai caratteri, finestre sempre dentro `Dialog.svelte`, `Select` / `Menu` /
  `Segmented` al posto dei controlli nativi. `lib/theme.ts` traduce le impostazioni dell'aspetto
  in variabili CSS (i temi vengono da `crates/la-core/assets/settings.json`); `ui_scale` è lo
  zoom della WebView (permesso `core:webview:allow-set-webview-zoom`). Menu e avvisi usano la
  Popover API: finché `app.menus` > 0 i tasti non arrivano al timer.
- Grafici della nuova app: il mouse non ridisegna mai (segni sotto il mouse = elementi della
  pagina), sul canvas niente `stroke()` di spezzate lunghe (colonnine con `fillRect` e
  immaginette con `drawImage`): vedi `DESIGN.md`, "Grafici", e `tools/misure/` (fotogrammi di
  rotella, trascinamento e mouse; 100.000 solve finte; tempo di avvio dell'eseguibile ottimizzato).
- Profilo: la finestra in uso è quella vecchia (`core/profile_v1.rs`, comandi `profile` e
  `profile_compare`); dati e mattoni della finestra completa sono già scritti ma non usati
  (`core/profile.rs`, `core/profile/`, `components/profile/`). Stato esatto nel piano, punto 11 C.
- Se si chiude la finestra avviata da `pnpm tauri dev` si ferma anche il server delle pagine
  (porta 1420): `pnpm dev` da `lookahead/app` lo riavvia, e `target\debug\lookahead-app.exe`
  con `LOOKAHEAD_DATA_DIR` apre una finestra che lo usa. Per una seconda finestra insieme alla
  prima servono un'altra porta di debug e `WEBVIEW2_USER_DATA_FOLDER` diverso.
- Ordine aggiornato il 16 novembre 2026: avvio sistemato nel core, prototipo Slint, interfaccia
  nativa in Rust (Slint) al posto di Tauri, poi Supabase, poi telefono (piano, punto 11 G: avvio
  misurato a ~1 s, quasi metà per le tabelle del 3x3 costruite sul thread principale). Finché la
  nativa non ha tutte le funzioni l'app Tauri resta il riferimento e non si toglie; i passi solo
  per la WebView elencati in G non si fanno. Tutto ciò che manca è nel punto 11 del piano,
  sezioni A-G. Chi riprende parte da lì e tiene aggiornato l'elenco.
- Prototipo Slint in `lookahead/prototipo-slint/` (workspace Cargo a parte, Slint 1.19.0):
  si compila da quella cartella con `CARGO_TARGET_DIR=../target-agenti`; variabili d'ambiente
  delle misure in `src/main.rs`. Scelto il disegnatore software (`SLINT_BACKEND=winit-software`):
  FemtoVG avvia più lento, usa 5 volte la memoria e aspetta il refresh dello schermo. Avvio
  misurato da fuori, uguale per ogni interfaccia: `tools/misure/misura_schermo.ps1`; schermata
  di una finestra nativa: `prototipo-slint/foto.ps1` (non c'è la porta di debug).
- **Aspetto dell'app nativa, schermata per schermata** (scelte dell'utente, 16 e 17 novembre 2026):
  - **schermata principale e impostazioni: come l'app Tauri**, "fin nei minimi dettagli"
    (`app/src/app.css`, componenti Svelte, `DESIGN.md`; riferimento: la schermata Tauri allegata
    dall'utente il 16 novembre). Due eccezioni prese dall'app Python: il carattere del tempo e le
    etichette PB come pastiglie a destra del tempo;
  - **Profilo: come l'app Python** (`cstimerpro/ui/*.py`, `py main.py`, schermate in
    `docs/ui-attuale/` da `tools/schermate.py`);
  - **ridisegni del 18 novembre** (bozzetti HTML dell'utente: barra in alto, statistiche e lista
    in un riquadro, scheda dell'ultima solve, "Il tuo spazio", grafico grande "Session trends –
    improved"): valgono sopra le due regole precedenti. Meno = più veloce ovunque, Manrope, testi
    di almeno 12 px, statistiche e lista sempre insieme (se manca altezza si sposta il grafico
    piccolo). Elenco nel piano, punto 11 G, passo 6; regole in `DESIGN.md`;
  - schermate non ancora portate: si chiede, oppure vale l'app Tauri dove esiste.
  Le differenze rimaste vanno nel piano, punto 11 G, passo 6. Sempre ammessi: sfocatura delle
  superfici semitrasparenti (frosted, preferita), animazioni (il tempo che cresce in corsa,
  l'alone), piccoli ritocchi che tolgono affollamento. Profilo senza la pagina Riepilogo
  (vuota, da ripensare) e senza testi inutili; Profilo e grafico grande con un pulsante
  "Schermo intero" e l'impostazione `large_view_fullscreen` per aprirli sempre così.
- App nativa in `lookahead/native/` (membro del workspace, eseguibile `lookahead.exe`, solo il
  disegnatore software): chiama `la_app::core::Core` sul thread dell'interfaccia, senza IPC;
  stessa cartella dei dati dell'app Tauri. Interfaccia in `native/ui/app.slint` (token in
  `Tema`, testi in `Testi`, scritti da `src/tema.rs` e `src/testi.rs`; dati e gesti nel globale
  `Dati` di `ui/dati.slint` (ogni riquadro è un componente a sé). Schermata principale e
  impostazioni copiate dall'app Tauri: mattoni e token di `app.css` in `ui/casa.slint` (globale
  `Stile`, scritto da `tema.rs` come `lib/theme.ts`), colonna sinistra in `ui/sinistra.slint`,
  centro (`Stage.svelte`) in `ui/centro.slint`, dettaglio in `ui/dettaglio.slint`, icone Lucide
  dell'app Tauri in `ui/simboli.slint` (generate da `tools/icone_tauri_slint.py`); Profilo e
  grafico grande con i mattoni dell'app Python in `ui/componenti.slint` e le icone e immagini
  degli eventi in `ui/icone.slint` e `ui/immagini.slint` (`tools/icone_slint.py`); logica in
  `src/app.rs`; finestra delle impostazioni in `ui/impostazioni.slint` (globale `Imp`) e
  `src/app/impostazioni.rs` (tabella `GRUPPI` come `SettingsDialog.svelte`, ricerca, temi,
  colori con il loro selettore, sfondo, backup, import da csTimer, `AboutSlint`), testi
  dell'app Tauri in `src/i18n.rs` (generato da `tools/i18n_nativa.py` da `lib/i18n.ts`: non
  modificarlo a mano; i pochi testi solo della nativa in `impostazioni::testo`), finestre di
  Windows per aprire e salvare file in `src/sistema.rs` (`scegli_file`, in un thread); scala
  dell'interfaccia in `src/scala.rs` (fattore del monitor × `ui_scale`, subito e senza
  riavvio, con un filtro sugli eventi di winit: feature `unstable-winit-030`);
  anteprima del puzzle disegnata con tiny-skia in `src/puzzle.rs`, collegata in `src/app/cubo.rs`;
  "Il tuo spazio" in `ui/spazio.slint` e `src/app/spazio.rs`; Algorithm trainer in
  `ui/trainer.slint` (globale `Trainer`: set e "Casi" nell'intestazione dei risultati, tabella dei
  casi al posto dei record, pillola del caso al centro, finestra dei casi) e `src/app/trainer.rs`,
  disegni dei casi con tiny-skia in `src/casi.rs` (passi delle foto `set:`, `casi`, `apri-gruppo:`,
  `gruppo-casi:`); grafico piccolo come
  `SessionChart.svelte` compatto in `src/compatto.rs` (tiny-skia) e `src/app/andamento.rs`,
  scritte e tooltip in Slint (`src/grafico.rs` resta per grafico grande e Profilo); tempo grande (cifre, sette
  segmenti, alone) disegnato in `src/tempo.rs` con i contorni dei glifi (skrifa + fontique,
  feature `unstable-fontique-012`) e collegato in `src/app/tempo.rs`; grafico grande come vista
  che prende il posto delle colonne (`Dati.vista`): disegno in `src/grafico_grande.rs`, stato e
  gesti in `src/app/grafico_grande.rs`, interfaccia in `ui/grafico_grande.slint` (globale
  `Grande`); Ctrl+G lo apre, F11 schermo intero, Esc torna al timer; Profilo come vista allo
  stesso modo: stato, dati, disegni e tooltip in `src/app/profilo.rs`, interfaccia in
  `ui/profilo.slint` (globale `Profilo`), grafici del Profilo con tiny-skia in `src/grafici.rs`,
  immagine del profilo da `Core::profile_image_bytes`; righe adattive come `ResponsiveRow` con
  `profilo::colonne`). In Slint una riga che si divide in colonne secondo la propria
  larghezza va in un `Rectangle` con `min-width`/`preferred-width` 0 e il layout dentro largo
  quanto lui (altrimenti ciclo di misure); per larghezze uguali in una riga i figli hanno
  `preferred-width: 0px; min-width: 0px`; le aree dei grafici `preferred-*` 0, altrimenti
  l'immagine disegnata allarga il layout.
  Impostazioni che esistono solo nella nativa: `la_core::settings::NATIVE_DEFAULTS` (aggiunte
  dopo lo schema esportato dall'app Python; il test d'oro delle impostazioni le conosce).
  Spaziature come Qt: `addSpacing(n)` aggiunge n una volta sola, quindi dove l'app Python usa
  spazi aggiunti il layout Slint ha spaziatura 0 e gli spazi scritti uno per uno. Testi e
  misure nascosti che servono solo a misurare stanno in un `Rectangle` largo e alto 0 (altrimenti
  allargano il layout o creano cicli di misure). Cosa c'è e cosa manca:
  piano, punto 11 G, passo 6. Schermate senza aprire finestre (anche a PC in uso):
  `LOOKAHEAD_FOTO=<png>` (`LOOKAHEAD_FOTO_SOLVE=<ms>` fa prima una solve con tasti veri della
  finestra; `LOOKAHEAD_FOTO_MISURA=1280x800`; `LOOKAHEAD_FOTO_SCALA=1.25` con
  `2000x1125` per il confronto con `docs/ui-attuale/`; `LOOKAHEAD_FOTO_PASSI=tasto:f;evento:sq1;cubo:2d;scheda:spazio;grafico;impostazioni:theme;clic:x,y;trascina:x1,y1,x2,y2...`, elenco
  in `src/foto.rs`): ogni schermata nuova si guarda così. Mai aprire finestre o scattare lo
  schermo mentre l'utente usa il PC (misure a schermo solo quando lo dice lui).
  In Slint un elemento dentro `if` non dà misura al genitore che non è un layout: i contenuti
  condizionali vanno dentro un layout sempre presente. I pulsanti hanno `horizontal-stretch: 0`,
  altrimenti si dividono la riga con il testo.
- Licenza di Slint: royalty-free 2.0 (scelta dell'utente). Il codice resta MIT; l'app nativa deve
  mostrare il widget `AboutSlint` in Impostazioni → Informazioni (non toglierlo), e al rilascio la
  pagina di download ha il marchio "Made with Slint". Mai togliere gli avvisi di licenza di Slint.
- Provare la nuova app senza toccare i dati veri: `tools\prova_app.cmd [-Dati <cartella>] [-Python
  <copia dei dati dell'app Python>]` (Windows blocca gli script PowerShell: il `.cmd` li avvia
  solo per quella volta; imposta `LOOKAHEAD_DATA_DIR`, `LOOKAHEAD_LEGACY_DIR` e la porta di debug
  della WebView); `node tools/guarda_app.mjs foto|js|tasto|clic|scrivi|misura|ricarica` la guarda
  e la pilota senza usare mouse e tastiera del PC. Ogni funzione nuova si guarda così, oltre ai test.
  In sviluppo `window.app` è lo stato dell'interfaccia (aprire finestre, cambiare impostazioni
  dei dati di prova). Gli agenti compilano in `lookahead/target-agenti` (`CARGO_TARGET_DIR`),
  così non toccano l'eseguibile dell'app avviata.
- I comandi Tauri girano su più thread: quelli del timer partono dall'interfaccia uno alla volta
  (`app.timerCall`), altrimenti un rilascio può superare la sua pressione.
- Avvio (0,51 s al primo contenuto): niente di lento sul thread principale, che serve anche i file
  della pagina alla WebView. Il core si apre nel thread `apertura` (`open_core`) e i comandi lo
  aspettano (`with`); il primo scramble è quello salvato in `meta` (`scrambles`: scramble
  mostrato e scorta, salvati dopo ogni cambio), altrimenti arriva con l'evento `scramble`; scorta,
  riscaldamento dei risolutori e Stackmat partono con `app_ready`. `LOOKAHEAD_AVVIO=<file>` scrive
  le tappe (`avvio.rs`); `tools/misure/misura_avvio.ps1` le stampa. Dopo una compilazione
  aspettare che l'antivirus finisca, altrimenti le misure vengono a caso.
- Testi dell'interfaccia: sempre in `lib/i18n.ts` (italiano e inglese, stessa chiave); niente
  `window.prompt` / `confirm` (in WebView2 non sono affidabili): `app.ask`.
- Blocchi dei dati d'oro aggiunti: `stackmat` (con `stackmat.bin`), `casi`, `scramble`, `timer`,
  `personale` (profilo, obiettivi e backup dell'app Python: `golden/personal.json`),
  `impostazioni` (scrive anche `crates/la-core/assets/settings.json`). Le estrazioni casuali
  dell'app Python si registrano con `tools/dati_oro/casuale.py` e si ripetono in Rust con
  `la_puzzles::rng::ReplayRng`. Nei test `serde_json` ha `float_roundtrip` (senza, i numeri con la
  virgola si leggono con un bit di errore).
- Prova al contrario: `tools/prova_al_contrario.py <blocco>` con gli errori di `tools/mutazioni/*.json`.
  Mentre gira modifica i sorgenti Rust: non compilare né provare altro nello stesso momento.
- `la-scramble`, `la-puzzles` e `la-stackmat` si compilano ottimizzati anche in debug (`Cargo.toml`
  della radice): senza, i loro test durano minuti.
