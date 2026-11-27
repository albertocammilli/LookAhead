# Look Ahead — stato del lavoro e prossimi passi

Aggiornato il 20 novembre 2026, branch `riscrittura-rust`. Qui c'è solo ciò che è vero adesso e
ciò che resta da fare, in ordine. Come funziona il codice: `docs/ARCHITETTURA.md`. Regole:
`CLAUDE.md`. Interfaccia: `lookahead/DESIGN.md`. **Chi chiude un pezzo di lavoro aggiorna questo
file**: toglie ciò che è fatto (la storia sta nei commit), aggiunge ciò che ha scoperto.

## Dove siamo

| Fase | Stato |
|---|---|
| 0. Preparazione (Rust, pnpm, skill) | fatta |
| 1. Core in Rust (`lookahead/crates`) | **fatta**: ogni modulo coincide con l'app Python sui dati d'oro ed è passato dalla prova al contrario |
| 2. Grafica | fatta per l'app Tauri il 16 novembre; per la nativa valgono le scelte di `DESIGN.md` |
| 3. App per PC con Tauri (`lookahead/app`) | quasi completa: è il riferimento della nativa per schermata principale e impostazioni |
| 3b. App nativa Slint (`lookahead/native`) | **in corso**: è il lavoro di adesso |
| 4. Supabase | **in corso**: schema/migrazione (`supabase/migrations/`), Edge Function `delete-account`, tracciamento SQLite v2 (`dirty`), `la-sync` (email + OTP a 6 cifre, portachiavi, `sync_push_v1` / `sync_pull_v1`, avatar) e pagina Account in Impostazioni fatti; restano il collegamento/push sul progetto Supabase, i test tra due account e Google OAuth |
| 5. Rilascio per PC | non cominciata |
| 6. Telefono (Android, Slint) | non cominciata; Android Studio non è installato |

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
impostazioni complete (ricerca, temi, colori, sfondo, scala subito
senza riavvio, backup, import da csTimer, `AboutSlint`), grafico grande (ridisegno del 18
novembre), **Statistiche** (ridisegno con barra laterale a due sezioni: Panoramica — Riepilogo,
Attività senza serie, Tutti i record — ed evento scelto — Record con storico per categoria,
Andamento con progressione leggibile e distribuzione per anno solo con più anni, Confronto
ridisegnato con barre sub-X, Analisi con rendimento per giorno/ora e quattro quadranti),
**Profilo** della persona (nome, foto, presentazione e WCA, quattro record in vetrina con il
puzzle che gira o icona WCA, attività, serie, ultimi obiettivi raggiunti, algoritmi conosciuti; matite sotto
il mouse invece di una modalità di modifica, esporta in PNG), **Algorithm trainer** (set e
"Casi" nell'intestazione dei risultati, tabella dei casi, finestra dei casi), **gara**
(preparazione, tentativi da confermare, riserve, BPA / WPA e tempo che serve, foglio PNG / PDF,
storico), "Il tuo spazio" sotto la solve o in fondo alla finestra (`dashboard_position`),
**obiettivi** (solo misurabili, fatti come una frase; finestra con in corso, nuovo e archivio).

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
Lo script è `misura_schermo.ps1` adattato (finestra cercata per titolo, perché la `python.exe`
della `.venv` lancia un processo figlio).

## Prossimi passi, in ordine

1. **Funzioni che nella nativa portano all'avviso "non ancora"** (`App::non_ancora`): gestione
   delle sessioni (ordine con trascinamento) e storico, dal menu della sessione.
2. **Funzioni che mancano del tutto nella nativa:** import automatico dei dati dell'app Python;
   voce dell'ispezione (oggi un beep); grandezza dello scramble che si adatta a tre righe;
   posizione e misura della finestra (`window_geometry`); grandezza del testo del dettaglio
   (`detail_font_size`). (Animazione d'avvio `startup_animation`, benvenuto del primo avvio con
   richiesta di backup + creazione account e icona dell'eseguibile fatti.)
3. **Rifiniture rimaste della nativa:** sfumatura delle carte di "Il tuo spazio"; barra di
   scorrimento sottile nelle schede a destra; grafico piccolo che entra da sinistra, dissolvenza
   tra due disegni e cerchio che pulsa sulla solve nuova; misure della ricostruzione come testo
   ricco che va a capo; zoom del grafico dello storico nelle Statistiche e riga dello scarto in
   grassetto nei riquadri; animazione dello zoom e della comparsa del grafico grande.
4. **Misure della nativa** (a PC libero, solo quando lo dice l'utente: aprono finestre): avvio
   fatto (129 ms al primo disegno, obiettivo < 0,25 s: vedi sopra); mancano memoria, tempo dopo
   una solve con 100.000 solve, ridisegno a tutta finestra a 2560 × 1440. Obiettivi: memoria
   < 100 MB (tutti i processi), dopo una solve < 5 ms, installer < 15 MB. Da valutare: i ~50 ms
   di finestra vuota prima del primo disegno (l'app Python non li ha).
5. **Quando la nativa ha tutto:** togliere `lookahead/app` (Tauri), `core/profile_v1.rs` e i
   comandi `profile` / `profile_compare`; aggiornare `CLAUDE.md`, `ARCHITETTURA.md` e questo file.
   Intanto la finestra degli obiettivi dell'app Tauri è rimasta indietro: manda ancora i campi
   di prima (`kind`, testo libero) e `set_goal_done`, che non c'è più; non si corregge.
6. **Supabase** (progetto descritto in `ARCHITETTURA.md`, "Sincronizzazione"). Fatti: CLI
   installata, schema in `supabase/migrations/20261126000001_init_sync.sql` con RLS e
   `sync_push_v1` / `sync_pull_v1`, Edge Function `supabase/functions/delete-account/`, migrazione
   SQLite v2 (`dirty` + `busy_timeout`), `la-sync` (email + password + codice a 6 cifre,
   portachiavi Windows, sync a blocchi + avatar, cambio/unione account sicuri) e pagina Account
   nelle Impostazioni della nativa. Restano: `supabase login` / `link` / `db push` + deploy di
   `delete-account`, configurazione dei template email con `{{ .Token }}`, prova reale con due
   account (isolamento RLS) e accesso con Google (OAuth PKCE).
7. **Rilascio per PC:** installer firmato e aggiornamento automatico; import guidato dei dati
   veri da `%APPDATA%\LookAhead` (mai modificata), provato sui dati veri; icona e nome
   definitivi; marchio "Made with Slint" sulla pagina di download (licenza); avviso MIT delle
   icone WCA (`tools/icone_wca/LICENSE`) tra i file installati; qualche giorno con
   le due app affiancate, poi si ritira l'app Python.
8. **Telefono:** vedi `ARCHITETTURA.md`, "Telefono". Da verificare su un telefono vero:
   precisione del tocco, Stackmat dall'ingresso audio (`cpal`), schermo acceso, vibrazione.
   `save_download`, stampa del foglio e cartella dei dati vanno adattate.

Non urgente: scramble del 3x3 più corti (20,2 mosse di media contro 19,8 dell'app Python, serve
una tabella con le simmetrie come min2phase). Il test `obiettivi` di `la-app/tests/core.rs`
fallisce circa una volta su sei: due obiettivi creati nello stesso millisecondo cambiano ordine.

## Verifiche mai fatte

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
  monitor vero il velo della foto (`tema::opacita_foto`) con altre foto, chiare e scure.
- **Casi limite** (`break-ui`): nomi lunghissimi, zero solve, 100.000 solve, tempi oltre l'ora,
  scala 150 % e oltre, inglese.
- **Prova al contrario** sullo stato dell'app (`la-app`: `core.rs`, `core/*.rs`): fatta solo sui
  blocchi del core.
- **Uso reale** accanto all'app Python per qualche giorno.
- **Istante dei tasti** con la barra vera (misurato solo con `SendInput`).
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

- **Dispositivo dello Stackmat** dopo l'import: l'app Python salvava un identificativo di Qt che
  la nuova non può usare; oggi vale il dispositivo predefinito, scelto poi dalle impostazioni.
- **Lingua**: l'app Python dell'utente è in inglese e l'import porta con sé quella scelta.
- **Schermate non ancora portate** (benvenuto): prima
  di farle si chiede come devono essere; senza indicazioni vale l'app Tauri dove esiste, con le
  regole di `DESIGN.md`.
- **App Tauri, versione "Piatta"** (`app/src/look-b.css`): mai scelta. Non si porta nella
  nativa; sparisce con l'app Tauri.
