# Look Ahead — regole dell'interfaccia

> **Aspetto dell'app nativa (17 novembre 2026), schermata per schermata.** **Schermata principale e impostazioni seguono questo file e l'app Tauri** (`app/src/app.css`, componenti Svelte) fin nei minimi dettagli, con due eccezioni prese dall'app Python: il carattere del tempo e le etichette PB a destra del tempo. **Profilo e grafico grande seguono l'app Python** (`cstimerpro/ui/*.py`, `docs/ui-attuale/`): lì, dove una scelta di questo file si scosta dall'app Python, vince l'app Python. Schermate non ancora portate: si chiede, oppure vale l'app Tauri dove esiste. NOTA UTENTE: blur e piccole modifiche di decluttering sono ben accette. Si chiede di non stravolgere il layout originale. Le regole di comportamento qui sotto (tasti, niente animazioni durante la solve, il tempo che non si sposta, grafici che il mouse non ridisegna) valgono ovunque.

> Sempre ammessi: **sfocatura delle superfici semitrasparenti** (pannelli "di vetro", frosted: quella dei pannelli dell'app Tauri, `--panel-blur`, calcolata una volta sola nella nativa) e **animazioni** ("Movimento" qui sotto; nella nativa anche il tempo che cresce in corsa). Nella nativa i token di `app.css` stanno nel globale `Stile` di `native/ui/casa.slint`, scritto da `native/src/tema.rs` come `lib/theme.ts`; le icone dell'app Tauri in `native/ui/simboli.slint` (`tools/icone_tauri_slint.py`), i testi in `native/src/i18n.rs` (`tools/i18n_nativa.py`). Cambiando `app.css`, `Icon.svelte` o `i18n.ts` si aggiorna anche la nativa.

Valgono per ogni schermata della nuova app (`lookahead/app/src`). La disposizione è quella dell'app Python, che andava già bene: si sono rifatti spaziature, movimento e affollamento (novembre 2026). Quando una regola cambia, si cambia qui e in `app/src/app.css`.

Linguaggio dell'interfaccia: **Svelte 5 + TypeScript + CSS semplice con variabili**, senza librerie di componenti. I componenti comuni sono pochi e stanno in `app/src/lib/components`: `Dialog` (guscio di ogni finestra), `Menu`, `Select`, `Segmented`, `Icon`, `Toast`.\
\
Nota utente: ci stiamo trasferendo su slint, per migliorare la performance scarsa della web interface

## Principi

- **Uno strumento, non una vetrina.** Al centro c'è solo ciò che serve alla prossima solve: scramble, puzzle, tempo, ao5 e ao12. Durante ispezione e solve le colonne spariscono subito.
- **Ogni cosa in un posto solo.** Le medie complete stanno nella tabella delle statistiche; il dettaglio della solve sta a destra in alto; le impostazioni stanno nelle impostazioni.
- **Meno riquadri.** Un bordo sta solo attorno a ciò che è davvero un gruppo (un pannello, un evento, una tabella). I numeri stanno in righe: etichetta piccola attenuata, valore grande. Niente riquadri dentro riquadri, niente strisce colorate sul bordo sinistro.
- **Si mostra ciò che serve adesso.** Una riga che dice una cosa ovvia non c'è:
    - niente didascalie sopra evento e sessione (lo dicono icona e contenuto);
    - lo stato dello Stackmat compare solo se è collegato o in errore;
    - il tempo del timer (senza penalità) compare solo quando è diverso da quello finale;
    - la ricostruzione è dietro "Aggiungi una ricostruzione" finché è vuota;
    - il suggerimento su come partire c'è solo con meno di 5 solve;
    - +2 e DNF si tolgono con un altro clic: il pulsante "OK" non esiste;
    - il grafico piccolo mostra le ultime 100 solve (migliaia in 300 pixel sono rumore).
- **Stati vuoti con un invito all'azione**, mai riquadri spenti.

## Disposizione

- **Sinistra** (`--left-w`, 272 px, si trascina il bordo: 232–340), dall'alto: logo, profilo e impostazioni; pannello dei controlli (evento, sessione con menu "altro", Timer / Manuale, Gara, Algorithm trainer); **statistiche** (`StatsPanel`: singolo, mo3 e le medie scelte, oppure le medie per caso nell'Algorithm trainer); lista dei tempi con riepilogo, annulla / ripeti e ricerca; grafico piccolo sotto la lista.
- **Destra** (`--right-w`, 296 px, 248–380): dettaglio della solve scelta (o dell'ultima), poi "Il tuo spazio" (`SpacePanel`), senza schede.
- **Dove stanno le statistiche** (come `plan_side` dell'app Python): a sinistra se sotto i controlli c'è posto per loro, per una lista dei tempi di almeno 250 px e per il grafico piccolo; altrimenti a destra sotto il dettaglio, in una scheda accanto a "Il tuo spazio" (`SidePanel`). Decidono le altezze misurate (il binario `.rail` sotto i controlli, il grafico, l'altezza che le statistiche vorrebbero), ricontrollate a ogni cambio di misura; per tornare a sinistra servono 24 px di margine, così non fanno avanti e indietro. Nell'Algorithm trainer si conta già lo spazio dei casi scelti e non ancora misurati: la tabella non cambia colonna a metà allenamento. Le righe della tabella non vanno mai a capo: si legge anche a 232 px e la sua altezza non dipende dalla colonna in cui sta.
- **Centro** (`Stage.svelte`): tre righe, `1fr auto 1fr`. In alto la barra della gara (solo in gara), lo scramble con i suoi pulsanti e il caso; in mezzo il tempo con il puzzle alla sua sinistra; in basso ao5 e ao12. Lo scramble tiene sempre lo spazio di tre righe.
- **Il tempo è il centro.** In orizzontale sta al centro della finestra quando ci sono le due colonne (sono larghe diversamente: lo scarto dal centro della colonna si misura, `--shift`) e in concentrazione o in gara; con una colonna sola (finestra stretta) al centro della sua. In verticale sta a metà della colonna; se il blocco in alto è più alto della sua parte (Megaminx in una finestra piccola) il tempo scende invece di finirci sotto. Non si sposta di un pixel tra fermo, barra premuta, ispezione, in corsa e fermato, con o senza puzzle, né con la casella manuale: il puzzle e ciò che sta sotto il tempo (tempo del timer, penalità in concentrazione) non partecipano alla centratura. Scramble, caso e medie hanno lo stesso centro del tempo.
- **Grandezze di tempo e puzzle**: dipendono dalla *sagoma* del tempo (le cifre diventano zeri, almeno `00.00`; la sua larghezza in em si misura con il carattere scelto), non dal testo: non cambiano da una solve all'altra. Il tempo è grande quanto può (`min(25cqw, 30vh)`, al massimo 280 px); il puzzle prende ciò che resta sul suo lato (al massimo 340 px) e nelle finestre piccole **si rimpicciolisce prima lui**, fino a `max(120px, 19cqw)`; solo dopo si riduce il tempo. In 3D il riquadro del puzzle entra di poco nello spazio del tempo (il disegno ha un margine dentro il riquadro), in 2D resta staccato. Sotto i 480 px di colonna il puzzle va sotto il tempo.
- **Il centro ha sempre almeno metà finestra**: tempo e puzzle crescono con lui, le colonne laterali sono le prime a cedere spazio (griglia di `.app` in `app.css`).
- Sotto i 1180 px la colonna destra entra nella sinistra come schede (tempi, solve, statistiche con dentro "Il tuo spazio"); lì le statistiche stanno sempre nella loro scheda.
- Record dell'ultima solve: appesi subito sotto l'ultima riga vera dello scramble, sopra il resto e senza spostare niente, nello stesso punto anche quando lo scramble non si vede.
- Finestre: sempre il guscio `Dialog` (icona, titolo, sottotitolo, corpo che scorre, piè di pagina). Un solo pulsante principale, in basso a destra; chiudi / annulla attenuati; le azioni distruttive in rosso. Impostazioni e Profilo: navigazione a sinistra o in alto, una pagina alla volta, righe "etichetta a sinistra, controllo a destra".

## Versione alternativa in prova

`app/src/look-b.css` ("Piatta", `<html data-look="b">`): stessi componenti e stessi token, ma sfondo pieno senza pannelli, controlli in una barra in alto, binari laterali separati da un filo e una tavolozza propria con un solo accento. Si accende da Impostazioni → Tema e colori. È un confronto chiesto dall'utente: una delle due versioni va tolta dopo la scelta.

## Colori

I colori vengono dalle impostazioni (`settings.colors`, le stesse chiavi dei temi dell'app Python): `lib/theme.ts` li scrive come `--c-<chiave>` e `app.css` ne ricava i token. Nei componenti si usano **solo i token**, mai colori scritti a mano:

| Token | Uso |
| --- | --- |
| `--bg`, `--surface`, `--surface-solid`, `--surface-2` | sfondo, pannelli (con l'opacità scelta), pannelli pieni (menu, finestre), riquadri interni |
| `--line`, `--line-strong` | bordi e separatori |
| `--text`, `--muted`, `--faint` | testo, testo secondario, etichette e assi |
| `--accent`, `--accent-ink`, `--selection` | un solo accento: pulsante principale, fuoco, selezione |
| `--hover`, `--pressed`, `--input`, `--input-line` | stati e campi |
| `--pb`, `--danger`, `--ok` | **giallo solo per i record, rosso solo per DNF e azioni distruttive**, verde per "meglio" |
| `--timer-idle`, `-hold`, `-ready`, `-running`, `-inspect`, `-inspect-late` | colori del tempo (le chiavi che manda il core) |

- Nei grafici il colore identifica la serie (tempi, ao5, ao12...), il tratteggio la sessione (`chart.ts`: `SERIES_COLORS`, `SESSION_DASHES`), anche nelle barre della distribuzione.
- Pannelli traslucidi sopra lo sfondo (sfumatura, aloni, immagine facoltativa); menu, finestre e avvisi sono pieni: si devono leggere sopra qualsiasi cosa.
- Tema chiaro e "csTimer classico" usano gli stessi token: niente regole per tema nei componenti.

## Misure

- Spazi: solo `--s-1` 4, `--s-2` 8, `--s-3` 12, `--s-4` 16, `--s-5` 20, `--s-6` 24, `--s-8` 32 (`--s-7` non esiste). Tra i pannelli `--gap`, dentro i pannelli `--pad`.
- Raggi: `--radius` (pannelli e finestre, dall'impostazione), `--radius-control`, `--radius-small`.
- Caratteri: solo `--fs-xs` 11, `--fs-sm` 12, `--fs-md` 13, `--fs-base` 14, `--fs-lg` 16, `--fs-xl` 20, `--fs-2xl` 28 (in rem: seguono la grandezza del testo scelta).
- La scala dell'interfaccia (`ui_scale`) è lo zoom della WebView: non si moltiplica niente a mano.

## Tipografia

- Interfaccia: il carattere scelto (`--font`, Segoe UI Variable Text). Titoli e numeri grandi: `--font-display`. Tempo: `--font-timer`. Scramble: `--font-scramble` (Cascadia Mono).
- **Numeri sempre a larghezza fissa** (classe `num`): le cifre non ballano.
- Il tempo sta al centro della finestra e non si sposta tra fermo e in corsa: la sua misura dipende dalla forma del testo (quante cifre), non dalle cifre; il puzzle sta alla sua sinistra senza entrare nel conto del centro (`Stage.svelte`, vedi "Disposizione").
- Niente maiuscoletto nei titoli dei pannelli: testo normale, colore attenuato.
- **Icone, non caratteri**: `Icon.svelte` (tratto, griglia 24, stile Lucide). I simboli presi dal font (★ ‹ › ×) cambiano aspetto da un PC all'altro.

## Movimento

- **Niente animazioni tra la pressione della barra e la fine della solve**, e niente su ciò che si fa cento volte al giorno: partenza, stop, solve nuova, scorciatoie, scorrimento della lista.
- Si anima solo `transform` e `opacity`, mai `all`. Curve: `--ease-out` (`cubic-bezier(0.23, 1, 0.32, 1)`) per ciò che entra o esce, `--ease-in-out` (`cubic-bezier(0.77, 0, 0.175, 1)`) per ciò che si sposta; mai `ease-in`.
- Durate: `--fast`, `--normal`, `--slow`, moltiplicate dalla velocità scelta (`--motion`); con le animazioni spente o "riduci animazioni" del sistema valgono zero (`theme.motionMs`).
- Finestre: al centro, da scala 0,96 e opacità 0; **l'uscita è più veloce dell'entrata**.
- Avvisi (record sotto lo scramble, avviso in basso): entrano in `--slow` spostandosi di poco, **escono sfumando** in `--normal` con la curva `ease`, anche quando si chiudono con un clic (classe `leaving`, poi `motionMs(200)` prima di toglierli). Con `--ease-out` e 150 ms l'avviso era quasi invisibile dopo tre fotogrammi: sembrava sparire di colpo. Durante ispezione e solve compaiono e spariscono senza transizione (`.busy`, `.still`).
- Le statistiche cambiano colonna senza animazione: succede solo quando cambia la misura della finestra o il numero di medie, mai durante la solve.
- Menu e tendine: nascono dal pulsante che li apre (`transform-origin` dal lato giusto).
- Pulsanti: alla pressione `scale(0.97)`. Il passaggio del mouse vale solo dentro `@media (hover: hover) and (pointer: fine)`.
- `Segmented`: la pillola scorre sotto la voce scelta.
- Ogni animazione ha uno stato finale giusto anche se viene saltata.

## Grafici

- **Il mouse non ridisegna mai un grafico.** Il disegno si fa una volta per dati, intervallo e misura (al massimo una volta a fotogramma); la riga sotto il mouse, i pallini e il riquadro sono elementi della pagina sopra il disegno, spostati con `translate`.
- **Sul canvas niente** **`stroke()`** **di spezzate lunghe.** Misurato nella WebView (novembre 2026, 3.357 solve, sette serie): una spezzata unica per serie = 51 ms a fotogramma; a pezzi corti il disegno si blocca per decimi di secondo; rettangoli (`fillRect`) e immaginette pronte (`drawImage`) = 7 ms, cioè il limite dello schermo a 144 Hz, anche con 100.000 solve. Le linee sono colonnine, una per pixel, dal minimo al massimo dei valori che ci cadono (`SessionChart.svelte`); punti, anelli e croci sono immaginette fatte una volta per colore.
- I numeri arrivano in elenchi non reattivi (`$state.raw`) e diventano vettori (`Float64Array`) una volta sola: leggere a ogni disegno migliaia di valori da un elenco reattivo costa di più del disegno.
- Scala: un tempo lontanissimo dagli altri non schiaccia il resto (dal 1,5° al 98,5° percentile dei singoli); chi sta fuori è un triangolo sul bordo.
- Grafico grande (`ChartDialog.svelte`), come nell'app Python: in alto le sessioni mostrate, ognuna con le sue serie; a sinistra il grafico con sotto legenda, tendenza e "Mostra tutto / Ultime 100 / Ultime 1000"; a destra, sopra le statistiche dell'intervallo visibile e sotto la distribuzione dei suoi tempi. Singoli a punti, medie a linee, record pieni sui singoli e ad anello sulle medie, media della sessione e retta di tendenza con il loro valore.
- Da ricontrollare dopo ogni modifica a un grafico, con `node tools/guarda_app.mjs js "$(cat tools/misure/misura_pan.js)"` (e prima `centomila.js`, che mette a schermo 100.000 solve finte): ingrandire, trascinare e passare il mouse devono costare quanto un fotogramma a riposo.

## Ridisegno del 18 novembre (app nativa)

Scelte dell'utente sui bozzetti della cartella `fixes` (schermata principale e grafico grande dell'app nativa); valgono anche per le schermate che verranno.

- **Meno = più veloce** in tutta l'app (scarti, tendenze, "rispetto al solito"); il colore lo conferma (verde più veloce, rosso più lento).
- Carattere dell'interfaccia: Manrope. **Testi di almeno 12 px**, con un contrasto che si legga sopra la fotografia sfocata. I titoletti in maiuscolo dei bozzetti ("IL TUO SPAZIO", "TEMPI") valgono per la nativa, al posto della regola "niente maiuscoletto" sopra.
- Icone tutte della stessa famiglia (Lucide, `simboli.slint`), mai caratteri al posto delle icone.
- Campi su un pannello (ricerca, evento, sessione): vetro chiaro senza bordo (10% di bianco, 12% sotto il mouse, 14% con il fuoco).
- Comandi che servono di rado (matita degli obiettivi, "Personalizza") compaiono solo sotto il mouse; annulla / ripeti solo quando si possono usare.
- Statistiche e lista dei tempi stanno sempre insieme, con i record in fondo sotto la lista: quando manca altezza si sposta il grafico piccolo, non le statistiche. A destra l'ordine è scheda della solve, "Il tuo spazio" (alto quanto il contenuto), grafico piccolo; le schede solo quando non ci stanno nemmeno accorciati.
- Le colonne laterali si allargano trascinando lo spazio tra le colonne (sotto il mouse una barretta al centro); da sole crescono con la finestra. "Il tuo spazio" affianca le prime due carte quando la colonna è abbastanza larga.
- I pulsanti sotto lo scramble sono tutti quieti, senza bordo: icone e, per il DNF, solo testo.
- Grafico grande: la legenda è anche l'interruttore delle serie (spenta al 35%), l'intervallo è una scelta sola, i gesti stanno in un "?"; niente scritta dell'intervallo intero, niente legenda nell'immagine, niente riga di pulsanti sotto. I riquadri della vista (grafico, statistiche, distribuzione) sono quasi pieni e uguali, non seguono l'opacità dei pannelli delle impostazioni; dietro la vista la fotografia è tutta sfocata. Le aree che mostrano un'immagine disegnata hanno misura preferita 0: altrimenti l'immagine allarga il layout e disegno e misure si rincorrono.
- **Algorithm trainer** (scelta del 18 novembre): il pannello dei controlli resta com'è (Gara e Trainer senza stato acceso). In una sessione di allenamento l'intestazione del pannello dei risultati mostra il set al posto della sessione ("PLL" con il menu dei set e "Torna al timer") e il pulsante "Casi 21/21"; la tabella dei casi (media del set, più veloce e più lento, Caso · Media · Δ · n · DNF) sta in fondo al pannello al posto dei record e scorre. Nella lista la colonna del caso prende il posto di ao5 / ao12; niente medie ao5 / ao12 sotto il tempo: al loro posto la pillola con il disegno e il nome del caso. La finestra dei casi è di vetro sfocato come i riquadri, ma quasi pieno (circa 92%).

## Strati

Menu e avvisi usano la Popover API (`popover="auto"` i menu, `popover="manual"` l'avviso): stanno sopra le finestre modali senza `z-index`. `app.menus` conta i menu aperti: finché ce n'è uno i tasti non arrivano al timer.

## Testi

- Italiano e inglese in `app/src/lib/i18n.ts`: le due tabelle hanno lo stesso tipo, quindi una chiave che manca non compila. Le chiavi nuove vanno accanto a quelle dello stesso argomento.
- I tempi, le medie e le etichette arrivano già formattati dal core: l'interfaccia non fa conti.
- Domande all'utente con `app.ask`, mai `window.prompt` / `confirm`.

## Da controllare su ogni schermata (skill `break-ui`)

Nomi lunghissimi, zero solve, 100.000 solve, tempi oltre l'ora, finestra alla larghezza minima (1000 × 640), testi inglesi più lunghi di quelli italiani, tema chiaro e "csTimer classico", scala 60 % e 150 %.
