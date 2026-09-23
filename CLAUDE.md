# csTimer Pro — guida rapida per Claude

Clone desktop di csTimer (timer per speedcubing) in Python 3.14 + PyQt6 + numpy. Interfaccia e
commenti in italiano, con accenti veri (è, più, perché), non apostrofi. Windows 11.

## Avvio e test
- Avvio: `py main.py`. Il comando `python` non funziona su questa macchina; l'utente usa `.venv` da PyCharm.
- Test: `py -m unittest discover -s tests` (parsing tempi, medie/DNF, statistiche aggiornate a pezzi (+2, eliminazione),
  salvataggio incrementale, formattatori, scramble, Stackmat, coerenza modelli;
  `test_analysis.py`: nomi delle sessioni, import csTimer, statistiche, PB, periodi;
  `test_chart_pan.py`: grafico grande dal vivo o con anteprima, decimazione; `test_ui_speed.py`: alone,
  cubo, impostazioni applicate solo dove servono, +2 manuale, con uno scrambler finto al posto del processo;
  `test_features.py`: medie aoN/mo3 e tabella con + e ×, riquadro "Rispetto al solito", scala e riavvio,
  linee di tendenza, scritta "solve", pagine e ricerca delle impostazioni, finestre separate).
- Nei test imposta `APPDATA` su una cartella temporanea, altrimenti tocchi i dati reali dell'utente.
- Dati utente in `%APPDATA%\CsTimerPro\`: `sessions.json` (+ `.bak`), `settings.json`,
  `scrambles.json` (scorte e storico), `tables\*.npz` (tabelle dei risolutori, rigenerate se mancano).

## Mappa del codice (`cstimerpro/`)
| File | Ruolo |
|---|---|
| `events.py` | 6 eventi (333, 222, pyram, skewb, 333bf, 333oh) → modello e scrambler; mappa tipi csTimer per l'import |
| `timefmt.py` | ms interi; penalità 0 / 2000 (+2) / -1 (DNF); parsing dell'inserimento manuale (1234 = 12.34; `16.48+` = 16.48 con 14.48 sul timer: il tempo scritto comprende già il +2); formattatori comuni `format_value` (nan "-", inf "DNF"), `format_span`, `format_pct` |
| `stats.py` | aoN con esclusione (fino ad ao12: 1 per lato, poi il 5% per eccesso: ao25 2, ao50 3, ao100 5, ao1000 50); moN media semplice; DNF = inf; singoli troncati, medie arrotondate al centesimo; `SessionStats` tiene gli array di ogni solve (`raws`, `pens`, `dates`, `vals`) e le medie: ao5/ao12 subito (`EAGER_KINDS`), le altre alla prima `series(kind)`; `append`/`update`(+2, DNF)/`remove` ricalcolano solo le finestre toccate; gli array non si modificano mai sul posto (le copie dei thread restano valide); `pb_indices`/`pb_set` = record progressivi |
| `analysis.py` | analisi senza Qt: `describe` (media, mediana, σ, sub-X...), `collect` (solve di un evento in ordine di data, dagli array delle statistiche), `pb_history`, periodi giorno/settimana/mese/anno, `baseline_mask` ("il solito"), `best_avgs`, `period_report` (riepilogo; accetta i PB già calcolati), streak, `linear_trend` (retta delle linee di tendenza, x centrate, pesi facoltativi) |
| `progress.py` | senza Qt: obiettivi e conto alla rovescia (ognuno con `event`/`session`, `goal_applies`), streak (`streak_color`), notifiche dei record (`record_hits`: singolo, moN, aoN; periodi giorno/settimana/mese e `ever` = PB; le statistiche delle altre sessioni restano in cache), `improvement_summary` (media di oggi contro giorno precedente / 7 / 30 / 365 giorni / sempre) |
| `model.py` | `Solve`, `Session` (legata a un evento, campo `used`; `ensure_stats`, `add_solve`/`set_penalty`/`delete_solve` tengono allineate le statistiche), `SessionView` (copia leggera per i thread di analisi), `Store` (JSON atomico e incrementale: `mark_dirty`, `snapshot` sul thread dell'interfaccia, `write_snapshot` nel thread; import csTimer, backup, `reorder`); nomi predefiniti "Sessione N (cubo)" |
| `settings.py` | `DEFAULTS`, `THEMES`, `SECTIONS` (chiavi di ogni pagina delle impostazioni; `"colors.x"` = un solo colore, ripristinato dal tema attuale); `stats_averages` ripulite da `clean_averages`; `puzzle_face_colors(kind)`, `icon_colors()`; `read_ui_scale` per `main.py`; migrazione con `SETTINGS_VERSION` (azzera solo le chiavi estetiche) |
| `stackmat.py` | decoder audio → `StackmatState` (1200 baud, pacchetti da 9/10 byte, anche il protocollo MoYu), senza Qt |
| `puzzles/geometry.py` | modelli geometrici (adesivi 3D + net 2D); le mosse sono rotazioni → permutazioni. Unica fonte di verità per anteprima e risolutori piccoli |
| `scramblers/cube3.py` | two-phase di Kociemba con tabelle numpy e ricerca vettorizzata; ≤21 mosse; 3BLD con mosse wide |
| `scramblers/common.py` + `small.py` | tabella di distanza completa (BFS numpy) per 2x2 / Pyraminx / Skewb, 11 mosse come TNoodle |
| `scramblers/worker.py` | processo separato (multiprocessing spawn) che genera scramble; nessun import Qt |
| `ui/main_window.py` | finestra: 3 colonne in `QSplitter`, filtro tastiera globale, sessioni, solve, salvataggi (`_schedule_store_save(sid)`: solo la sessione cambiata); metodo "Timer" = barra o Stackmat rilevato (`effective_method`, cambio solo a timer fermo); notifiche dei record sotto lo scramble, cliccabili; `show_average_at` (tempi di una media, anche dalla lista); `apply_settings` diviso in `_apply_*`; `STYLE_KEYS` / `QUIET_KEYS` decidono cosa riapplicare |
| `ui/background.py` | `Central`: sfondo sfumato (ed eventuale immagine) tenuto in un'immagine; `BACKGROUND_KEYS` |
| `ui/notices.py` | `Toast` (avvisi brevi) e `RecordBanner` (riquadro dei record sotto lo scramble) |
| `ui/sounds.py` | beep e voce dell'ispezione, caricati alla prima richiesta |
| `ui/queue_reader.py` | `QueueReader`: thread che legge la coda di un processo figlio e consegna i messaggi con un segnale (niente polling) |
| `ui/loading.py` | analisi in un thread: `snapshot` (SessionView), `profile_data`, `LatestJob` (conta solo l'ultima richiesta; risultato con un segnale), `Skeleton` |
| `ui/timer_controller.py` | macchina a stati: IDLE/HOLD/READY/RUNNING/STOPPED + ispezione + Stackmat |
| `ui/stage.py` | `TimerStage`: impagina cubo + tempo (o casella manuale); `Segmented` (controllo a pillola) |
| `ui/widgets.py` | `polygon_xy` (QPolygonF da numpy), `TimerDisplay` (celle a larghezza fissa, 7 segmenti ma le parole come "solve" con il font, `fixed_px` e `pad` impostati dallo stage, alone con `exp_blur` a un quarto della risoluzione, in cache; se cambiano solo cifre ridisegna soltanto quelle), `ScrambleText`, `AutoTextBox`, `show_full_screen`, `show_maximized` e `separate_window_flags` (finestre separate) |
| `ui/session_panel.py` | colonna sinistra: evento, sessione (solo quelle dell'evento corrente), metodo, statistiche (`StatsTable`: singolo, mo3 e le aoN di `stats_averages`; + nell'intestazione, × al passaggio del mouse), lista tempi, grafico piccolo |
| `ui/personal.py` | riquadri "Il tuo spazio" (streak, rispetto al solito con clic destro per il riferimento, attività, obiettivi), profilo e obiettivi |
| `ui/charts.py` | grafici disegnati con QPainter (griglia comune `draw_y_grid`): `SessionChart` (zoom/trascina/tooltip, PB e DNF; immagine in cache e mouse disegnato sopra; linee a pezzi con `_polyline`, tratto sottile per le dense, decimazione M4; anteprima leggera solo se un disegno supera `PREVIEW_AFTER_MS`; retta di tendenza dei singoli visibili con `set_trend`), istogramma, barre, linee nel tempo (`TimeSeries.pen_style` per la tendenza tratteggiata), calendario attività |
| `ui/session_chart.py` | `ChartPanel` (sotto la lista: solo la linea dei tempi con PB e DNF) e `ChartWindow` (schermo intero: confronto tra sessioni, statistiche dell'intervallo visibile) |
| `ui/profile.py` | finestra Profilo (dati caricati in un thread, in cache in `MainWindow.profile_cache`); le pagine (Riepilogo del periodo, Record, Andamento, Confronto tra periodi, Attività) in `profile_pages.py`, i loro mattoni (`StatTile`, tabelle, `ResponsiveRow`...) in `profile_widgets.py` |
| `ui/session_manager.py` | ordine delle sessioni con trascinamento, rinomina |
| `ui/solve_detail.py` | colonna destra: dettaglio solve (+2, DNF, elimina, data, scramble, commento) |
| `ui/theme.py` | foglio di stile QSS generato dalle impostazioni (proprietà: `panel`, `ghost`, `seg`, `chip`, `heading`...) |
| `ui/scramble_manager.py` | scorta di 10 scramble per evento, storico per "Ultimo", persistenza; gli scramble arrivano con `QueueReader` |
| `ui/audio_input.py` | cattura con QtMultimedia → `StackmatDecoder` in un processo a parte (spawn, `QCoreApplication`); stati e livello tornano su una coda letta da `QueueReader`; `STACKMAT_STATUS_COLORS` |
| `ui/puzzle_view.py` | anteprima 2D/3D (adesivi trasformati in blocco con numpy); orientamento come matrice (trackball senza limiti), rotazione automatica sull'asse U-D, in pausa mentre si tiene premuta la barra; frecce ← → ↑ ↓ = la faccia successiva perfettamente davanti e dritta (`facing_target`, giro più corto, sine out), poi rotazione automatica ferma per `preview_arrow_pause` s |
| `ui/settings_dialog.py` | finestra impostazioni modale: pagine raggruppate in `GROUPS` (Cronometro, Schermata principale, Aspetto, Altro), navigazione `NavList`, ricerca su tutti i testi delle pagine, sezioni con `_section`, colonne allineate da `_align_forms`; modifiche applicate subito |

## Invarianti e scelte da non rompere
- Gli scramble seguono TNoodle/WCA (random-state, distanze minime 2/4/6/7). Niente random-move. Il 4x4 è stato escluso di proposito.
- Il modello cubie del 3x3 deve coincidere con `geometry.py` (c'è un test apposito).
- Una sessione non mescola eventi: cambiare evento apre la sessione di quell'evento usata più di recente.
- La barra spaziatrice non deve avviare il timer se il focus è in un campo di testo (vedi `eventFilter`).
- Il tempo grezzo (senza penalità) è sempre visibile accanto al timer o alla casella manuale.
- Le modifiche alle impostazioni sono raggruppate (`_apply_timer`, 35 ms). `apply_settings` rigenera tutto il QSS,
  ma solo se cambia una chiave di `STYLE_KEYS` (ripassa ogni widget: ~0,8 s); con sole chiavi di `QUIET_KEYS`
  lista, statistiche e riquadri non si ricalcolano. Una chiave nuova, se non è in `QUIET_KEYS`, li ricalcola.
- Durante la solve il thread dell'interfaccia deve restare libero: un ridisegno lento ritarda la lettura dello
  stop (tempo più lungo). Sfondo, grafici e alone sono immagini in cache; il cubo non ruota mentre si tiene la barra.
- Il cubo accanto al tempo si nasconde durante ispezione e solve (`NO_CUBE_STATES`).
- Grafico grande e Profilo "in finestre separate": finestre senza genitore (pulsante nella barra delle applicazioni),
  aperte ingrandite con la normale barra del titolo di Windows (`show_maximized`); F11 per lo schermo intero.
- La scala dell'interfaccia (`ui_scale`) diventa `QT_SCALE_FACTOR` in `main.py`, prima della `QApplication`:
  cambiarla richiede il riavvio (`MainWindow.restart_app`, che salva e rilancia `sys.executable main.py`).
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
  per questo `test_embedded_view_preserves_the_main_window_state` fallisce nei test fuori schermo.
- Una `QLabel` che va a capo accanto a uno spazio elastico viene ristretta alla larghezza minima: darle lo stretch.
- Un'eccezione Python in uno slot fa terminare PyQt (codice 0xC0000409, spesso senza traceback visibile). Nei test
  con `MainWindow`: `processEvents()` prima di chiudere i pool (`loading.POOL`), poi le cancellazioni rimandate con
  `sendPostedEvents(None, QEvent.Type.DeferredDelete)`.
- Git: branch `main`, commit solo su richiesta, messaggi in italiano.
