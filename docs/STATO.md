# Look Ahead — stato del lavoro e prossimi passi

Aggiornato il 23 dicembre 2026, branch `main`. Qui c'è solo ciò che è vero adesso e
ciò che resta da fare, in ordine. Come funziona il codice: `docs/ARCHITETTURA.md`. Regole:
`CLAUDE.md`. Interfaccia: `lookahead/DESIGN.md`. **Chi chiude un pezzo di lavoro aggiorna questo
file**: toglie ciò che è fatto (la storia sta nei commit), aggiunge ciò che ha scoperto.

## Dove siamo

| Fase | Stato |
|---|---|
| 0. Preparazione (Rust, pnpm, skill) | fatta |
| 1. Core in Rust (`lookahead/crates`) | **fatta**: ogni modulo coincide con l'app Python sui dati d'oro ed è passato dalla prova al contrario |
| 2. Grafica | fatta per l'app Tauri il 16 novembre; per la nativa valgono le scelte di `DESIGN.md` |
| 3. App per PC con Tauri (`lookahead/app`) | **chiusa**: tolta dal repository il 26 novembre, resta in `..\cstimerpro-archivio` come riferimento della nativa per schermata principale e impostazioni |
| 3b. App nativa Slint (`lookahead/native`) | **in corso**: è il lavoro di adesso |
| 4. Supabase | **in corso**: schema/migrazione (`supabase/migrations/`, inclusa `20261202155446_add_session_mobile_flag.sql` per `sessions.mobile`), Edge Function `delete-account`, tracciamento SQLite v4 (`dirty`, `input`, `sessions.mobile`), `la-sync` (email + OTP a 6 cifre, accesso con Google nel browser con `prompt=select_account`, portachiavi, `sync_push_v1` / `sync_pull_v1`, avatar) e pagina Account in cima alle Impostazioni fatti; restano il collegamento/push sul progetto Supabase, la configurazione di Google e i test tra due account |
| 5. Rilascio per PC | **in corso**: installer Inno Setup, rilasci su GitHub (ultimo v0.3.0, con il workflow `release.yml`) e aggiornamento dall'app; resta ciò che è al passo 7 |
| 6. Telefono (Android, Kotlin + Jetpack Compose) | **in corso**: app in `lookahead/mobile` (pacchetto `app.lookahead.timer`) con tema Material 3 Expressive dai colori di Look Ahead, barra in basso a pulsanti collegati su una pillola con ombra (Timer, Tempi, Statistiche, Profilo, Impostazioni) e timer a tocco con vibrazioni. **Collegata al core** con UniFFI (crate `la-mobile`): timer (`la_core::timer`), anteprima 2D/3D del puzzle in basso a sinistra (3D predefinito) e **solve salvate** con il `Core` del PC (`la_app::core`, SQLite nella cartella dell'app): una sessione del telefono per evento ("3x3 mobile", "2x2 mobile"), ao5 e ao12 e +2/DNF sotto il tempo, scheda Tempi con record, icona WCA dell'evento nell'intestazione della sessione, lista per giorno sempre tutta aperta sotto una barra in alto che si riduce, con "torna su", e dettaglio della solve (penalità, tempo senza il +2, commento, elimina con annulla), scelta della sessione (scheda Tempi) e dell'evento (pulsante tondo sul timer). **Account** come sul PC (`la-sync` nel core: accesso, registrazione e recupero con il codice a 6 cifre, accesso con Google nel browser tramite Custom Tabs e ritorno `lookahead://callback`, unione dei dati al primo accesso, sincronizzazione ogni minuto e dopo ogni solve con l'app davanti; token e verificatore PKCE cifrati nel portachiavi di Android), **Impostazioni** essenziali (ispezione, attesa, aggiornamento, millesimi dal core; anteprima, tema, tavolozza tra undici colori, anche vivaci, o quelli dello sfondo, vibrazione e "+2 già nei tempi scritti" solo del telefono), **Statistiche** di un evento in una colonna (card dedicata con solve, tempo e sessioni; media dei 30 giorni e andamento con intervallo a scelta tra 30 giorni, 3 mesi, 6 mesi, 1 anno e sempre con Vico; record, Storico), **Profilo** della persona in Material 3 Expressive (foto con Photo Picker, nome, presentazione, statistiche di tutto lo storico come sul PC — da quando cuba, solve totali, tempo di cubo, serie più lunga, evento principale con cubo —, fino a 4 record in vetrina con i modelli 3D del telefono o icone WCA, attività dell'ultimo anno con serie e dettaglio del giorno al tocco, collegamento WCA, e pulsante Salva immagine in PNG nella galleria; niente obiettivi né algoritmi), **ispezione** sul timer (mai nei blindfolded), **tutti gli eventi del PC** (5x5, 6x6, 7x7, 4BLD, 5BLD, FTO con le sue icone e anteprime; Square-1 e Clock nell'anteprima, Square-1 anche in 3D; **FMC** con la soluzione scritta e verificata dal core al posto del timer e il conto alla rovescia di 60 minuti; foglio degli eventi diviso in WCA e non WCA), **inserimento manuale** con il tastierino (impostazione del telefono), **pillole dei record** (PB…PB5, ao5 / ao12 PB, regola parità/prevalenza tra sessione e generale) sopra il tempo fermo (senza ritaglio anche in sola lettura) e nel dettaglio, solo il pulsante di cambio nella sessione bloccata, **record dei Tempi** che aprono la solve del singolo o il foglio della media con le sue solve; **Statistiche** con record che si aprono (anche di altre sessioni, in sola lettura) e lo **Storico** di una statistica (grafico a gradini e record su due righe); **vibrazioni** in tutta l'app, una sensazione per tipo di azione (`ui/Tatto.kt`). Medie del formato dell'evento sotto il tempo (mo3 per 6x6, 7x7 e FMC). Revisione del 3 dicembre fatta: suggerimento "tieni premuto fino al verde", nome nella scheda scelta della barra, un solo colore per "scelto" (`primary`), testata unica dei fogli, Manrope (con l'impostazione per Roboto Flex o il carattere del sistema), etichette in maiuscolo, numeri grandi nel carattere del tempo, adesivi del logo (caricamento, foto, stati vuoti), scramble precedente / successivo con i pulsanti e lo scorrimento (`prossimo_scramble` / `scramble_precedente` in `la-mobile`), PB generale in oro con la vibrazione dei fuochi (subito anche sulla prima solve valida), periodo del grafico Statistiche salvato tra un avvio e l'altro (`stats_trend_range`), palette categorica ad alto contrasto per il confronto tra anni e titoli dei gruppi Statistiche tutti esterni sopra le card/tabelle. Revisione dell'interfaccia in `docs/revisione-mobile/`. Stack, struttura e comandi in `lookahead/mobile/README.md` |
| 7. Sito di download (`sito/`) | **in corso**: **online** dal 26 dicembre (cubo 3D, schermate della 0.3.0, confronto chiaro/scuro, italiano e inglese, marchio "Made with Slint"); <https://lookahead-timer.pages.dev> su Cloudflare Pages, si ripubblica a mano. Provato su un telefono vero. Per Google: una pagina per lingua (`/` inglese, `/it/` italiano), sitemap e dati dell'app. Restano la verifica in Google Search Console (la fa l'utente) e i link a privacy e termini quando i segnaposto sono compilati. Vedi `sito/README.md` |

Ordine deciso: app nativa completa → Supabase (così le schermate di accesso si fanno una volta
sola) → rilascio per PC → telefono.

### App nativa: cosa c'è

Schermata principale (ridisegno del 18 novembre: barra in alto, statistiche e lista in un
riquadro con i record in fondo, scheda dell'ultima solve, "Il tuo spazio" con la griglia
dell'attività dell'app Tauri nel colore del tema, grafico piccolo,
colonne trascinabili), tempo grande con alone e sette segmenti, anteprima 2D/3D di ogni puzzle,
scramble con precedente / prossimo / DNF senza tempo, inserimento manuale, Stackmat, tempi di
una media, "+" e × delle medie, ricerca, annulla / ripeti, sessioni (nuova, rinomina, elimina),
dettaglio con ricostruzione e riproduzione 3D (giri animati, play, cursore, velocità, TPS),
impostazioni complete (ridisegno a carte raggruppate con ricerca, temi, colori, sfondo, scala subito
senza riavvio, backup, import da csTimer, scelta rapida delle medie in tabella, pagina **Profilo**,
`FinestraLegali` con Privacy/Termini/Licenze, `AboutSlint`, sistema di componenti e token unificato in
`casa.slint` — ritirati `componenti.slint`, `icone.slint`, `Tema` e `Testi`: `Levetta`,
`CasellaSpunta`, `Cursore`, `PastigliaScelta`, `Scelta`/`Elenco`, `Pillole`/`Interruttore`,
`AreaScorrevole`, `Finestra`, `Avviso`), grafico grande (ridisegno del 18
novembre; "Confronta" apre il Confronto per sessione delle Statistiche), **Statistiche** (ridisegno con barra laterale
allineata alle Impostazioni a due sezioni: Panoramica — Riepilogo,
Attività senza serie, Tutti i record — ed evento scelto — Record con classifica (PB, PB2...) e storico per categoria,
Andamento con periodo a scelta (scelte rapide o date dal / al), progressione leggibile e
distribuzione per anno solo con più anni, Confronto
ridisegnato con barre sub-X, Analisi con rendimento per giorno/ora e quattro quadranti),
**Profilo** della persona (nome, foto, presentazione e WCA, quattro record in vetrina con il
puzzle che gira o icona WCA, attività, serie, ultimi obiettivi raggiunti, algoritmi conosciuti; matite sotto
il mouse invece di una modalità di modifica, esporta in PNG), **Algorithm trainer** (set e
"Casi" nell'intestazione dei risultati, tabella dei casi, finestra dei casi), **gara**
(preparazione, tentativi da confermare, riserve, BPA / WPA e tempo che serve, foglio PNG / PDF,
storico; supporto anche a `Mo3` per 6x6 e 7x7), 21 eventi (aggiunti 5x5, 6x6, 7x7, 4BLD, 5BLD,
FTO e **FMC** `333fm` con scramble WCA `R' U' F ... R' U' F`, verifica OBTM in tempo reale,
anteprima 2D/3D che segue la soluzione, cronometro facoltativo da 60 minuti, salvataggio della
ricostruzione per la riproduzione 3D, `EventScoring::Moves`, icone WCA e colori FTO nelle
Impostazioni), "Il tuo spazio" sotto la solve o in fondo alla finestra (`dashboard_position`),
**obiettivi** (solo misurabili, fatti come una frase; finestra con in corso, nuovo e archivio).
Colori dello Square-1 a sé (`sq1_*` in `puzzle_colors`, predefiniti uguali a prima); medie sotto
il tempo a scelta (`timer_averages`, Statistiche e grafici); media di oggi e del periodo dentro
"rispetto al solito" (`dashboard_day_mean` / `dashboard_period_mean`, Il tuo spazio); opzione
sincronizzata **Tieni separate le sessioni mobile** (`separate_mobile_sessions`, Statistiche e
grafici e sul telefono) basata sul campo `sessions.mobile` (SQLite v4 + Supabase): impedisce di
fare solve sul dispositivo opposto (sola lettura con pulsante rapido per passare alla sessione
del dispositivo) e sul telefono riusa una sessione `mobile` esistente dell'evento alla prima
apertura / all'accesso invece di crearne una nuova ogni volta. **Scorciatoie da tastiera**
(richiesta dell'utente del 4 dicembre, come csTimer dove csTimer ne ha): penalità, elimina,
dettagli, commento e DNF senza tempo dell'ultima solve (o di quella scelta), scramble
precedente / successivo / copia / scrivi, sessioni vicine e nuova, scelta dell'evento e un tasto
per ogni evento, finestre delle medie attuali (5, 2, 0, 3 = ao5, ao12, ao100, mo3), viste e
finestre, ricerca, metodo, schermo intero, concentrazione, annulla / ripeti, "?" / F1 per la
pagina **Scorciatoie da tastiera** delle Impostazioni, dove si cambiano (fino a due per azione,
registrate premendo i tasti).

Misure del prototipo con il disegnatore software (16 novembre): cifre a schermo in 157 ms,
43 MB, barra → stop in 0,6 ms di mediana.

Avvio dell'app nativa (eseguibile ottimizzato, ancora senza tutte le funzioni) contro l'app
Python, 19 novembre, misurati da fuori allo stesso modo sulle copie dei dati veri (lancio →
finestra → primo disegno a metà finestra; mediana di 6 avvii, il primo a freddo escluso): nativa
finestra 76 ms, primo disegno **129 ms**; app Python finestra 1010 ms, primo disegno **1021 ms**
(8 volte di più). A freddo, primo avvio: nativa 1,04 s (subito dopo la compilazione: c'entra
l'antivirus), Python 3,39 s. Su un PC vecchio e debole (i3, 8 GB) l'utente ha visto aprirsi
l'eseguibile, copiato da solo, in circa mezzo secondo (a occhio). La nativa mostra la finestra circa 50 ms prima del primo disegno;
l'app Python la mostra già disegnata (`show_when_painted`). "Tutto disegnato" (immagine ferma
per 1 s) non si è misurato: a metà finestra qualcosa continua a muoversi in tutte e due le app.
Lo script è `tools/misure/misura_schermo.ps1` dell'archivio, adattato (finestra
cercata per titolo, perché la `python.exe` della `.venv` lancia un processo figlio).

## Prossimi passi, in ordine

0. **Pianificato:** solve dello Stackmat separate o unite, su PC e telefono (sezione
   "Cambiamento pianificato" più sotto). Prima si decidono i punti aperti con l'utente.
   **Eventi mancanti (passo 3):** aggiunti 5x5, 6x6, 7x7, 4BLD, 5BLD, FTO e FMC (`333fm`);
   resta solo **Multi-BLD** (`333mbf`, punti + tempo, solo singolo/PB su scelta dell'utente,
   schema SQLite v5 e selettore multi-cubo).
1. **Funzioni che nella nativa portano all'avviso "non ancora"** (`App::non_ancora`): gestione
   delle sessioni (ordine con trascinamento) e storico, dal menu della sessione.
2. **Funzioni che mancano del tutto nella nativa:** import automatico dei dati dell'app Python;
   voce dell'ispezione (oggi un beep); grandezza dello scramble che si adatta a tre righe;
   posizione e misura della finestra (`window_geometry`); grandezza del testo del dettaglio
   (`detail_font_size`). (Animazione d'avvio `startup_animation`, benvenuto del primo avvio con
   richiesta di backup + creazione account e icona dell'eseguibile fatti.)
3. **Rifiniture rimaste della nativa:** grafico piccolo che entra da sinistra, dissolvenza
   tra due disegni e cerchio che pulsa sulla solve nuova; misure della ricostruzione come testo
   ricco che va a capo; zoom del grafico dello storico nelle Statistiche e riga dello scarto in
   grassetto nei riquadri; animazione dello zoom e della comparsa del grafico grande.
4. **Misure della nativa** (a PC libero, solo quando lo dice l'utente: aprono finestre): avvio
   fatto (129 ms al primo disegno, obiettivo < 0,25 s: vedi sopra); mancano memoria, tempo dopo
   una solve con 100.000 solve, ridisegno a tutta finestra a 2560 × 1440. Obiettivi: memoria
   < 100 MB (tutti i processi), dopo una solve < 5 ms, installer < 15 MB. Da valutare: i ~50 ms
   di finestra vuota prima del primo disegno (l'app Python non li ha).
5. **Resti dell'app Tauri nel core:** togliere `la-app/src/core/profile_v1.rs` (`Core::profile`,
   `v1_profile_compare`), che non serve più a nessuna app.
6. **Supabase** (progetto descritto in `ARCHITETTURA.md`, "Sincronizzazione"). Fatti: CLI
   installata, schema in `supabase/migrations/20261126000001_init_sync.sql` con RLS e
   `sync_push_v1` / `sync_pull_v1`, Edge Function `supabase/functions/delete-account/`, migrazione
   SQLite v2 (`dirty` + `busy_timeout`), `la-sync` (email + password + codice a 6 cifre,
   accesso con Google, portachiavi Windows, sync a blocchi + avatar, cambio/unione account
   sicuri) e pagina Account, prima voce delle Impostazioni della nativa. Restano: `supabase
   login` / `link` / `db push` + deploy di `delete-account`, configurazione dei template email
   con `{{ .Token }}`, prova reale con due account (isolamento RLS). **Google:** il codice c'è
   (`la-sync/src/google.rs`, provato solo con un browser finto nei test); sul progetto vanno
   accesi il provider Google (client OAuth "Applicazione web" su Google Cloud, con
   `https://<progetto>.supabase.co/auth/v1/callback` come URI di reindirizzamento) e aggiunti
   `http://127.0.0.1:*/**` (PC) e `lookahead://callback` (telefono) agli URL di reindirizzamento;
   poi una prova vera, controllando che il carattere jolly della porta sia accettato. Finché il
   provider è spento il pulsante dice che l'accesso con Google non è ancora attivo. Telefono:
   fatto (`la-mobile`: `prepara_google` / `completa_google`, Custom Tabs + ritorno `lookahead://callback`).
7. **Rilascio per PC:** firma dell'installer (installer e aggiornamento dall'app ci sono); import
   guidato dei dati veri da `%APPDATA%\LookAhead` (mai modificata), provato sui dati veri; icona e
   nome definitivi; marchio "Made with Slint" sulla pagina di download (licenza); qualche giorno di
   uso accanto all'app Python. **Testi legali:** informativa privacy, termini
   d'uso e licenze (`docs/legali/`, IT/EN) aggiornati (Google OAuth + PKCE, portachiavi, Photo
   Picker, aggiornamenti GitHub), migrazione Supabase `20261201000001_scrub_deleted_solves.sql` per
   svuotare i contenuti delle solve/sessioni eliminate, finestra `FinestraLegali` / `FoglioLegali` e
   casella obbligatoria 14+ alla registrazione integrate su PC e telefono. Restano: completare i
   segnaposto personali/fornitori in `docs/legali/`, pubblicarli online, collegarli dalla pagina di
   download/Google Play (Data Safety + pagina web eliminazione account) e decidere sulla licenza
   degli scrambler portati da TNoodle GPL-3.0 (`la-scramble/src/square1.rs` e `small.rs` righe
   25–109).
   L'APK si carica a mano sulla release (`lookahead/mobile/README.md`), perché i sorgenti del
   telefono sono fuori da git e il workflow non lo può compilare. È firmato con la chiave di debug:
   per il Play Store serve una chiave vera, e cambiarla obbliga a reinstallare l'app.
8. **Telefono:** vedi `ARCHITETTURA.md`, "Telefono", e `lookahead/mobile/README.md`, "Da fare"
   (i punti aperti della revisione in `docs/revisione-mobile/REVISIONE.md`). Sessioni: rinomina, elimina e riordino con la pressione lunga fatti (28 novembre). Profilo fatto (29 novembre: identità e foto, statistiche, record 3D/WCA, attività e serie, WCA, esporta PNG; da provare dal vivo il Photo Picker e la fluidità della rotazione dei 4 puzzle 3D su un telefono vero).
   Introduzione del primo avvio fatta (1 dicembre: cubo 3D di Blender che diventa l'icona, poi
   logo e nome, `IntroAvvio.kt`); provata sull'emulatore, da guardare su un telefono vero
   (fluidità della WebP a 60 fps) e da valutare il peso (circa 11 MB nell'APK). Vibrazioni
   dell'introduzione fatte (4 dicembre: una per mossa del cubo, un'onda sul nome): da sentire su
   un telefono vero, soprattutto se cadono sulle mosse e non in anticipo (il composto parte al
   primo fotogramma e poi va per conto suo: se la WebP rallenta restano indietro le mosse;
   sull'emulatore la WebP gira a 0,6–0,8×). Ingresso dell'app dopo l'introduzione fatto (4
   dicembre: finestra che si apre dal logo, parti che si sistemano, `ui/Ingresso.kt`); registrato
   sull'emulatore (`animazione-avvio/uscita/intro_app_emulatore.mp4`), da guardare a 60 fps sul telefono.
   Account mai provato con un account vero
   (solo l'errore di credenziali sbagliate, che arriva tradotto). Da verificare su un
   telefono vero:
   precisione del tocco, Stackmat dall'ingresso audio (`cpal`), schermo acceso, vibrazione, il
   rimbalzo della barra in basso sotto il dito e se ora va a 120 Hz, la sessione sollevata e
   trascinata, il cubo 3D girato con il dito (velocità, inerzia, ritorno dopo 5 secondi), la soluzione FMC scritta con la tastiera vera (niente suggerimenti, apostrofo a portata), le vibrazioni dell'interfaccia (sull'emulatore si vedono solo nel registro), le pillole dei record (d'oro pieno il record di sempre, "sess. PB" nel dettaglio: compilate e provate solo nel core, mai guardate a schermo).
   Barra misurata solo sull'emulatore (28 novembre, `dumpsys gfxinfo framestats`, lavoro del
   thread dell'interfaccia per fotogramma durante un cambio di scheda, APK ottimizzato): mediana
   1,1-1,3 ms per ogni scheda; il fotogramma peggiore di un cambio è sceso da 15-71 ms (la scheda
   che arrivava si ricostruiva) a 3-9 ms con le schede tenute in vita, tranne la prima volta che
   si disegnano le Statistiche (20 ms: grafico e calendario). La pressione sola della barra, nella
   versione di prova, da 4,8 a 0,7 ms. La versione di prova è molto più lenta di quella
   ottimizzata: la fluidità si giudica sull'APK di rilascio.
   `save_download`, stampa del foglio e cartella dei dati vanno adattate.

Non urgente: scramble del 3x3 più corti (20,2 mosse di media contro 19,8 dell'app Python, serve
una tabella con le simmetrie come min2phase). Il test `obiettivi` di `la-app/tests/core.rs`
fallisce circa una volta su sei: due obiettivi creati nello stesso millisecondo cambiano ordine.

## Cambiamento pianificato: solve dello Stackmat separate o unite

Chiesto dall'utente il 27 novembre 2026. Alcuni cuber vogliono tenere le solve fatte con lo
Stackmat separate da quelle fatte sul telefono (e con la barra), altri le vogliono insieme. Serve
un'impostazione **unite / separate**, la stessa sull'app per PC e sul telefono: è un'impostazione
che si sincronizza (non va in `Settings::is_device_key`).

Cosa serve, nell'ordine:
1. **Origine di ogni solve** nel core: **fatto.** `Solve::input` (`la_core::model::Input`:
   sconosciuta, `keyboard`, `stackmat`, `touch`, `manual`). Il `Core` la scrive dal metodo del
   timer (`timer_input`), le solve a mano e i DNF senza tempo sono `manual`, il telefono `touch`
   (`add_timed_solve`); le solve vecchie e quelle importate restano sconosciute. Va anche nel
   backup (nono campo di ogni solve; i backup vecchi si leggono ancora).
2. **Salvataggio e cloud:** in SQLite **fatto** (schema 3, colonna `input`, in `dirty_batch`;
   `apply_remote` non cancella il valore locale quando arriva vuoto). **Manca il cloud**:
   colonna in `supabase/migrations/` (prima si aggiunge, poi la si usa; le app vecchie la
   ignorano) e `sync_push_v1` / `sync_pull_v1` che la portano. Fino ad allora l'origine resta sul
   dispositivo che ha fatto la solve.
3. **Impostazione** in `la-core/src/settings.rs` (chiave proposta `stackmat_separate`,
   predefinita: unite) con i testi in italiano e inglese, nelle Impostazioni di tutte e due le app.
4. **Cosa cambia quando sono separate** (da decidere, sotto): statistiche, medie, record,
   grafici e lista dei tempi.
5. Test per la parte nuova del core; prova tra PC e telefono con lo stesso account.

Da decidere con l'utente prima di cominciare:
- "Separate" vuol dire **sessioni diverse** (le solve dello Stackmat vanno in una sessione loro,
  creata da sola) oppure **la stessa sessione con un filtro** (lista e statistiche mostrano solo
  un tipo alla volta, con un selettore)? La prima è più semplice e funziona anche nelle app che
  non conoscono il campo; la seconda tiene insieme lo scramble e la storia.
- I **record** (PB) sono separati anche loro? E gli obiettivi?
- Le solve **manuali** e quelle **senza origine** (vecchie, importate) con chi stanno?
- Passando da separate a unite (e indietro) non si perde niente: è solo un modo di guardare i
  dati, oppure sposta solve tra sessioni?

## Verifiche mai fatte

- **Fuoco dei tasti nella finestra vera** (23 dicembre, `fuoco.rs`): provato solo senza finestra.
  Da provare a mano: una scorciatoia appena avviata l'app, dopo Alt+Tab, dopo il ripristino da
  ridotta a icona, dopo F11 e dopo aver chiuso ogni finestra con la ×.
- **Pulsante di ao5 / ao12 nella lista dei tempi del telefono** (23 dicembre): ora centrato sul
  numero; compilato, mai guardato a schermo (tempi lunghi, righe con commento, selezione,
  carattere di sistema ingrandito, date lunghe su schermi da 360 dp).
- **Aggiornamento dell'app Android** (23 dicembre): provato sull'emulatore fino all'installatore
  di Android (controllo su GitHub, download, SHA-256 nei test, permesso, conferma); Play Protect lì
  chiede una scansione e ci si è fermati. Mai provato un aggiornamento vero tra due release.
- **Set nuovi del trainer** (23 dicembre: WV, TCLL, LS, L4E, Megaminx OLL / PLL, NS): casi e
  algoritmi verificati nei test, schermate solo senza finestra. Da sentire a mano: se gli algoritmi
  trovati al computer sono comodi da eseguire (chi ha un foglio migliore lo può sostituire).
- **Aggiornamento dalla v0.2.8 con il nome nuovo:** l'installer toglie i collegamenti
  "Look Ahead" e mette "LookAhead"; script controllato, mai provato un aggiornamento vero.

- **Voci dei menu a tendina con il mouse vero** (dopo la correzione del 5 dicembre: in v0.2.5
  l'entrata di `Elenco` faceva misurare zero ogni menu e i clic sulle voci cadevano fuori).
  Provate senza finestra con `clic-lento` (evento, sessioni, menu "altro"); da provare a mano
  anche i menu dello scramble, del trainer, del salvataggio in gara e del grafico grande.
- **Zoom, trascinamento e inerzia del grafico grande con il mouse vero** (26-27 novembre): provati
  solo senza finestra (`rotella:`, `grafico-trascina:`, `misura-trascina:` di `foto.rs`) e con i
  test. Da sentire a mano: velocità dello zoom (`TAU_VISTA`), quanto scivola l'inerzia
  (`TAU_SPINTA`), la rotellina di un touchpad. Misure senza finestra a 1920 × 1080 al 125%: disegno
  del grafico 3-5 ms (prima 10-17 ms; vista intera di 20.000 solve 10 ms, prima 42), fotogramma
  intero ~17 ms, di cui ~11,5 di Slint per gli strati sotto il grafico (`ARCHITETTURA.md`).
- **Stackmat con il timer vero** nella nativa: scelta del dispositivo da Impostazioni →
  Stackmat, partenza, stop, segnale perso, DNF senza tempo. I test usano pacchetti simulati.
- **Pulsanti con le finestre dei file di Windows** (esporta / ripristina backup, import da
  csTimer, immagine di sfondo e del profilo, "Esporta" del Profilo in PNG): testati i comandi del
  core, mai premuti i pulsanti. Mai premuto nemmeno il link al profilo WCA (si apre nel browser).
- **Temi chiaro e "csTimer classico" a schermo:** guardati il 19 novembre solo senza finestra
  (schermata principale, menu, impostazioni, grafico grande, trainer, gara, riproduzione), con e
  senza la foto di sfondo; le Statistiche non si sono guardate. Da vedere sul
  monitor vero la leggibilità con la foto all'opacità scelta (non più abbassata), chiara e scura.
- **Casi limite** (`break-ui`): nomi lunghissimi, zero solve, 100.000 solve, tempi oltre l'ora,
  scala 150 % e oltre, inglese.
- **Prova al contrario** sullo stato dell'app (`la-app`: `core.rs`, `core/*.rs`): fatta solo sui
  blocchi del core. Lo script (`tools/prova_al_contrario.py`) è nell'archivio.
- **Uso reale** accanto all'app Python per qualche giorno.
- **Istante dei tasti** con la barra vera (misurato solo con `SendInput`).
- **Scorciatoie da tastiera con la tastiera vera** (4 dicembre): provate solo senza finestra
  (tasti di Slint simulati, `giu:ctrl;tasto:g;su:ctrl` di `foto.rs`) e con i test. Da provare a
  mano: Alt+lettera su Windows (niente "ding", il menu di sistema non si apre), Ctrl+cifra e
  Ctrl+Maiusc+lettera (Slint dà la lettera o il carattere di controllo: gestiti entrambi), AltGr
  che non fa partire niente, "?" sulla tastiera italiana, i suggerimenti dei pulsanti con la
  combinazione (non si vedono nelle schermate senza finestra), la registrazione nella pagina
  delle impostazioni con tasti veri.
- **Animazioni nuove a schermo** (5 dicembre: concentrazione che fa scivolare via le colonne,
  menu che escono dal pulsante, entrata di grafico grande / Statistiche / Profilo e ritorno al
  timer, suggerimenti che sfumano): guardate solo senza finestra, rallentate di 40 volte
  (`SLINT_SLOW_ANIMATIONS=40` e `scatto:` di `foto.rs`). Da sentire a mano la durata e la curva;
  i suggerimenti non si vedono nelle schermate senza finestra, quindi la loro entrata non è mai
  stata guardata. Misure senza finestra (eseguibile ottimizzato, 1920 × 1080 al 125%,
  `misura-anima:`): concentrazione 4 ms a fotogramma andando, 10 tornando; entrata delle
  Statistiche ~21 ms (velo d'opacità su tutta la vista).
- **Puzzle in proporzione al tempo** sui due monitor veri (1920 × 1080 al 125% e 2560 × 1440 al
  100%), spostando la finestra dall'uno all'altro: guardato solo senza finestra.
- **Riproduzione della ricostruzione** a schermo: mouse vero (cursore, trascinamento, clic sulle
  mosse) e fluidità dei giri nell'eseguibile ottimizzato. Guardata solo senza finestra.
- **Avvisi dell'ispezione** a 8 e 12 secondi: mai ascoltati.
- **Profilo a schermo:** guardato il 20 novembre solo senza finestra (vuoto e pieno, da
  1000 × 640 a 2560 × 1440, 2000 × 1125 al 125 %, scala 150 %, tema chiaro, riquadri delle
  matite, riquadro del giorno, mouse sopra carte e matite, un traguardo raggiunto); l'utente l'ha
  aperto su uno schermo grande (da lì record e attività prima di tutto). Il 21 novembre, sempre
  senza finestra, la scala del Profilo uguale su ogni schermo: 1920 × 980 al 125 % con la scala
  al 70 % e al 100 % (identiche, pixel per pixel), 2560 × 1392 e 2560 × 1552 al 100 %, 3440 × 1392,
  1400 × 850, 1000 × 640, tema chiaro, un traguardo. Mai visti con la finestra vera: il cambio di
  fattore quando si apre e si chiude il Profilo, quando si ridimensiona la finestra e quando la
  si sposta da un monitor all'altro con il Profilo aperto (il filtro su `Resized` di winit non
  gira senza finestra). Mai visti: i puzzle che
  girano a velocità vera e quanto pesa il loro ridisegno ogni 40 ms nell'eseguibile ottimizzato
  (ora fino a 420 px di lato su uno schermo grande), il sollevarsi delle carte col
  mouse vero, l'immagine del profilo appena scelta, l'immagine esportata aperta fuori dall'app.
- **Obiettivi a schermo:** guardati il 20 novembre solo senza finestra (frase a ogni passo, in
  corso con raggiunto, periodico e "di fila", archivio, carta di "Il tuo spazio", tema chiaro,
  1000 × 640). Mai visti: l'entrata dei pezzi della frase a velocità vera, i menu lunghi dei casi
  (ZBLL) dentro la finestra, un obiettivo che scade mentre la finestra è aperta, un obiettivo
  raggiunto con la notifica dopo una solve col timer.
- **Gara a schermo:** guardate senza finestra solo preparazione, turno a riposo e foglio finito.
  Mancano: finestra di conferma dopo una solve col timer, riga di BPA / WPA prima dell'ultimo
  tentativo, storico, domande di riserva e abbandono, finestra grande e piccola. Da vedere se il
  suggerimento dell'inserimento manuale si sovrappone alla riga delle regole sotto i tentativi
  (visto passando da manuale a timer appena prima della schermata). Mai premuti: "Salva il
  foglio" (finestra dei file di Windows) e la stampa del PDF.
- **Nuovi eventi (5x5, 6x6, 7x7, 4BLD, 5BLD, FTO, FMC) e `Mo3` in gara:** guardati il 28
  novembre solo senza finestra (`LOOKAHEAD_FOTO`: 7x7 da 1000 × 640 al 100 % e 150 % fino a
  1920 × 1080 al 125 % in 2D e 3D, FTO 3D/2D scuro e chiaro, 5BLD, menu degli eventi, colori FTO
  nelle Impostazioni, preparazione gara 6x6 `Mo3` in italiano e inglese; FMC vuoto, risolto,
  parziale, errore di notazione, chiaro/2D con conto alla rovescia da 60:00, colonna `mosse` e
  dettaglio senza `+2`). Da provare dal vivo: scorrimento dello scramble del 7x7 su finestre
  molto piccole ad alta scala, digitazione prolungata della soluzione FMC (incolla, commenti `//`,
  Ctrl+Invio) e animazioni 3D dei cubi grandi e dell'FTO.

## Bug dell'app Python da non ripetere

Valgono come requisiti della nuova app (l'app Python non si corregge).

| # | Problema nell'app Python | Nella nuova app |
|---|---|---|
| 1 | "DNF senza tempo" sempre visibile | Visibile solo con il timer che lo usa (nella nativa sotto lo scramble, anche con la tastiera: scelta dell'utente del 18 novembre) |
| 2 | Trainer predefinito con il bianco sopra | Predefinito giallo sopra, verde davanti; liberi tutti i 24 orientamenti |
| 3 | Testi italiani rimasti in inglese ("3356 solve") | Plurali gestiti, controllo delle chiavi mancanti |
| 4 | Testi tradotti all'importazione del modulo | Traduzione al momento della visualizzazione |
| 5 | Trainer senza solve: campi vuoti e spenti | Stato vuoto con un invito all'azione |
| 7 | "Migliore" di una media di soli DNF = solve 0 | Prima media vera (già nel core) |
| 8 | "On mondays" senza maiuscola | Solo la prima lettera cambia (già nel core) |
| 9 | "un **PB**" non tradotto | Tradotto (già nel core) |
| 10 | Cambiare tema riporta trasparenza dei pannelli e sfumatura dello sfondo a quelle del tema (anche nell'app Tauri) | Il tema cambia solo i colori; "Sfondo e pannelli" resta com'è (`coppie_tema` nella nativa) |

## Da decidere con l'utente

- **`preview_mode` tra PC e telefono:** sia il PC sia il telefono partono in 3D, ma il
  telefono tiene anteprima, tema e vibrazione nelle sue preferenze (non si sincronizzano).
  Va bene così, o l'anteprima deve seguire l'account?
- **Millisecondi persi dal timer del core con istanti interi:** `timer::to_ms` tronca
  `(now - t_start) * 1000` in `f64`. Sul PC gli istanti sono continui e non si vede; con istanti
  in millisecondi interi (telefono, e qualsiasi istante arrotondato) perde 1 ms circa una volta
  su due. `la-mobile` lo evita da sé; correggerlo nel core (per esempio arrotondando al
  microsecondo prima di troncare) va confrontato con i dati d'oro di `timer.json`.
- **Dispositivo dello Stackmat** dopo l'import: l'app Python salvava un identificativo di Qt che
  la nuova non può usare; oggi vale il dispositivo predefinito, scelto poi dalle impostazioni.
- **Lingua**: l'app Python dell'utente è in inglese e l'import porta con sé quella scelta.
- **Schermate non ancora portate:** prima
  di farle si chiede come devono essere; senza indicazioni vale l'app Tauri dove esiste, con le
  regole di `DESIGN.md`.
