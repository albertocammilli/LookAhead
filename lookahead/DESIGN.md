# Look Ahead — regole dell'interfaccia

Valgono per ogni schermata dell'app nativa (`lookahead/native`, Slint) e per quelle che verranno.
L'app Tauri (`lookahead/app`, `app.css` e componenti Svelte) è il modello di partenza di
schermata principale e impostazioni; le scelte dell'utente del 18 novembre 2026 (bozzetti della
cartella `fixes`) stanno sopra di lei e sono già scritte qui sotto. Le Statistiche seguono l'app
Python (sono il suo Profilo): dove una regola di questo file si scosta dall'app Python, lì vince
l'app Python. Il Profilo della persona segue il bozzetto dell'utente del 20 novembre (sezione
"Profilo"). Quale app
copia ogni schermata: `CLAUDE.md`. Quando una regola cambia, si cambia qui.

Sempre ammessi: sfocatura delle superfici semitrasparenti (vetro, preferita), animazioni,
piccoli ritocchi che tolgono affollamento. Non si stravolge la disposizione.

## Principi

- **Uno strumento, non una vetrina.** Al centro c'è solo ciò che serve alla prossima solve:
  scramble, puzzle, tempo e le medie scelte sotto (`timer_averages`, ao5 e ao12 finché non si
  cambia). Durante ispezione e solve le colonne spariscono subito.
- **Ogni cosa in un posto solo.** Le medie complete stanno nella tabella delle statistiche; il
  dettaglio della solve nella sua scheda; le impostazioni nelle impostazioni.
- **Meno riquadri.** Un bordo sta solo attorno a ciò che è davvero un gruppo. I numeri stanno in
  righe: etichetta piccola attenuata, valore grande. Niente riquadri dentro riquadri, niente
  strisce colorate sul bordo sinistro.
- **Si mostra ciò che serve adesso:**
  - niente didascalie sopra evento e sessione;
  - lo stato dello Stackmat è un pallino, e solo se collegato o in errore;
  - il tempo del timer (senza penalità) compare solo quando è diverso da quello finale: sempre nella scheda della solve e, se scelto nelle impostazioni (`timer_show_raw`), più piccolo a destra del tempo al centro come su csTimer (mai sotto al tempo);
  - la ricostruzione è dietro "Aggiungi una ricostruzione" finché è vuota;
  - il suggerimento su come partire c'è solo con meno di 5 solve;
  - +2 e DNF si tolgono con un altro clic: il pulsante "OK" non esiste;
  - i comandi di gestione (matita degli obiettivi, matite del profilo, "Personalizza") restano
    leggermente visibili anche a riposo e si accendono sotto il mouse; la gestione delle medie e
    del profilo sta anche nelle Impostazioni; annulla / ripeti non hanno pulsanti (frecce tolte
    il 30 novembre): solo Ctrl+Z / Ctrl+Y.
- **Stati vuoti con un invito all'azione**, mai riquadri spenti.
- **Meno = più veloce** in tutta l'app (scarti, tendenze, "rispetto al solito"); il colore lo
  conferma (verde più veloce, rosso più lento).

## Disposizione della schermata principale

- **Barra in alto**: marchio, statistiche, profilo e impostazioni.
- **Sinistra**: pannello dei controlli (evento, Timer / Manuale, Gara e Algorithm trainer come
  pulsanti senza stato acceso); sotto, **un solo riquadro dei risultati**: intestazione con la
  sessione (menu "altro" a tre puntini), statistiche, lista dei tempi (ogni cella — tempo, `ao5`,
  `ao12` — si evidenzia con la propria pillola e suggerimento al passaggio del mouse), e i record
  della sessione in fondo solo finché ci sono righe con dati (le medie senza abbastanza solve si
  nascondono). La scelta delle medie in tabella (`+`/`×`) sta in Impostazioni → Statistiche.
- **Statistiche e lista stanno sempre insieme.** Quando manca altezza si sposta il grafico
  piccolo, non le statistiche.
- **Destra**, dall'alto: scheda dell'ultima solve (o di quella scelta: tempo grande, +2 e DNF
  piccoli, record a pastiglie, scramble nel suo riquadro), sempre ferma in cima e sempre intera:
  non ha più il limite del 62% della colonna (fino al 27 novembre tagliava la ricostruzione e il
  cestino), scorre dentro solo se è più alta di tutta la colonna. Sotto, un'unica
  area scorrevole che contiene "Il tuo spazio" (alto quanto il contenuto) e il grafico piccolo
  (quando a sinistra non ci sta). Quando ci stanno tutti e due l'area non scorre e il grafico
  prende lo spazio che resta (tra 140 e 210 px, limitato in proporzione alla larghezza della colonna); quando non ci stanno più scorrono insieme in
  quell'unica area (niente passaggio alle due schede "Andamento | Il tuo spazio"), con una
  sfumatura morbida sui bordi dove c'è altro contenuto oltre e una barra di scorrimento sottile
  sotto il mouse; se sotto la solve restano meno di 64 px l'area non si mostra. Con la colonna larga almeno 440 px le prime due carte di "Il tuo spazio"
  ("rispetto al solito" e attività) stanno affiancate con la stessa altezza. In fondo a "rispetto al solito", se scelte
  nelle impostazioni (`dashboard_day_mean`, `dashboard_period_mean`), la media di oggi e quella
  del periodo del confronto, con quante solve. Finché oggi non c'è una solve dell'evento aperto
  "rispetto al solito" non si mostra (vuota non dice niente e affolla): l'attività resta da
  sola, larga, e la carta compare dopo la prima solve. Con "Posizione: In fondo"
  (`dashboard_position`, richiesta dell'utente del 19 novembre) l'ordine si inverte (prima il
  grafico piccolo, poi "Il tuo spazio") e, finché c'è spazio, "Il tuo spazio" sta sul bordo basso
  della finestra con il vuoto tra i due.
- **Attività** (in "Il tuo spazio"): a sinistra la streak con la fiamma, a destra la griglia
  dell'app Tauri (richiesta dell'utente del 19 novembre, al posto delle colonne dei giorni): una
  colonna per settimana, da lunedì in alto a domenica, caselle quadrate con angoli di 3 px e 3 px
  tra l'una e l'altra, larghe quanto serve per riempire la carta. Entrano le settimane più
  recenti che ci stanno con caselle di almeno 10 px, fino a 17; le caselle non superano i 18 px.
  Colore: l'accento del tema sopra il grigio delle caselle vuote, acceso da 0,25 a 1 rispetto al
  giorno più pieno delle settimane mostrate; i giorni dopo oggi sono vuoti. Al passaggio del
  mouse "17 nov: 34 solve"; un clic apre le Statistiche su Attività.
- **Colonne laterali**: crescono con la finestra (sinistra fino a 300 px, destra fino a 480, al
  centro almeno il 45%); si allargano trascinando lo spazio tra le colonne (sotto il mouse una
  barretta al centro), doppio clic = di nuovo automatiche. Con una colonna sola (finestra stretta)
  le cose vanno in schede e i record restano nella loro scheda.
- **Centro**: scramble con i suoi pulsanti in alto, tempo con il puzzle alla sua sinistra, le
  medie scelte sotto (`timer_averages`: ao5 e ao12 predefinite). Con `timer_bpa_wpa` (`"always"`
  predefinito, `"pb"`, `"off"`), il passaggio del mouse su una pillola mostra `BPA · WPA` (e la
  soglia PB se raggiungibile), e sopra le pillole compaiono la riga `BPA · WPA` (sempre presente,
  `fs-base`, colore neutro non giallo) e i tempi necessari per i record delle medie scelte in
  `timer_bpa_records` (`fs-md`, colore neutro) quando sono raggiungibili; mai la soglia del
  singolo. Con `"pb"` la riga `BPA · WPA` compare solo quando una media può diventare PB. Le
  notifiche dello Stackmat (collegato / scollegato / segnale perso) compaiono sopra questo blocco
  senza mai sovrapporsi alle medie in basso. Quando la sessione aperta è dell'altro dispositivo e
  in sola lettura, sotto al tempo sta solo il pulsante per passare alla propria sessione (senza
  didascalia sopra). I pulsanti sotto lo scramble sono tutti quieti, senza bordo: icone e, per il
  DNF senza tempo, solo testo; "nuovo" è la freccia di "prima" girata. Lo scramble tiene sempre lo
  spazio di tre righe. I record dell'ultima solve stanno subito sotto l'ultima riga dello
  scramble, senza spostare niente.
- **Il tempo è il centro.** In orizzontale sta al centro della finestra (lo scarto dal centro
  della colonna si misura); in verticale a metà della colonna, e scende se il blocco in alto è più
  alto della sua parte. **Non si sposta di un pixel** tra fermo, barra premuta, ispezione, corsa
  e fermato, con o senza puzzle, né con la casella manuale: il puzzle e ciò che sta sotto il tempo
  non partecipano alla centratura. Scramble e medie hanno lo stesso centro del tempo.
- **Grandezze di tempo e puzzle** dipendono dalla *sagoma* del tempo (almeno `00.00`), non dalle
  cifre: non cambiano da una solve all'altra. **Il puzzle è in proporzione al tempo** (340 : 280,
  come sui monitor grandi, per "Grandezza rispetto al tempo" al 100%): la proporzione resta la
  stessa su ogni schermo e a ogni misura della finestra, e quando manca spazio calano tutti e due
  insieme (richiesta dell'utente del 19 novembre; nell'app Tauri il puzzle calava prima del
  tempo). Il puzzle non supera il 62% dell'altezza della finestra. Con la casella manuale il
  puzzle prende lo spazio che resta accanto alla casella.
- **Algorithm trainer**: il pannello dei controlli resta com'è. In una sessione di allenamento
  l'intestazione del riquadro dei risultati mostra il set al posto della sessione ("PLL" con il
  menu dei set e "Torna al timer") e il pulsante "Casi 21/21"; la tabella dei casi (media del set
  con una riga sotto, più veloce e più lento staccati dal resto, poi Caso · Media · Δ · n · DNF)
  sta in fondo al riquadro al posto dei record e scorre. Nella lista la colonna del caso prende il
  posto di ao5 / ao12; sotto il tempo, al posto delle medie, la pillola con il disegno e il nome
  del caso. La finestra dei casi non ha testi di spiegazione sotto il titolo; è alta quanto i
  gruppi che mostra (fino a 820 px, poi scorre) e, cresciuta aprendo un gruppo, non torna giù. Le
  colonne (6-8) le decide la grandezza dei gruppi, così le righe restano piene; i gruppi piccoli
  vicini stanno affiancati, ognuno con la sua linea; la riga di solve e media c'è solo dove c'è
  almeno una solve.
- **Grafico grande, Statistiche e Profilo** prendono il posto delle colonne; hanno un pulsante
  "Schermo intero" e il ritorno al timer ("Torna al timer"; nel Profilo la freccia accanto al
  titolo).
- **Gara** (scelte dell'utente del 19 novembre): niente barra in alto. Durante il turno le
  colonne laterali spariscono come nella concentrazione; in alto a destra solo una × che
  abbandona il turno e torna al timer (come "Abbandona"). Sotto il tempo, al posto di ao5 / ao12,
  una riga quieta con i 5 (o 3) tentativi in una pillola di vetro e quello di adesso acceso;
  BPA / WPA e il tempo che serve per l'obiettivo solo prima dell'ultimo tentativo; evento,
  cutoff e limite in una riga piccola; in fondo "Scramble sbagliato · 2" e "Abbandona" (rosso).
  Preparazione, conferma del tentativo, foglio e storico sono finestre di vetro al centro; la
  conferma non si chiude né con Esc né fuori: si conferma (Invio o barra).

## Colori

Vengono dalle impostazioni (stesse chiavi dei temi dell'app Python): `native/src/tema.rs` li
scrive nel globale `Stile` di `native/ui/casa.slint` come `lib/theme.ts` li scrive in `app.css`.
**Solo token, mai colori scritti a mano.**

| Token (`Stile` / `app.css`) | Uso |
| --- | --- |
| `bg`, `superficie`, `superficie-piena`, `superficie2` (`--bg`, `--surface`, `--surface-solid`, `--surface-2`) | sfondo, pannelli (con l'opacità scelta), pannelli pieni, riquadri interni |
| `linea`, `linea-forte` | bordi e separatori |
| `testo`, `attenuato`, `debole` | testo, testo secondario, etichette e assi |
| `accento`, `inchiostro`, `selezione` | accento del tema, il suo inchiostro, selezione |
| `sopra`, `premuto`, `campo`, `campo-linea` | stati del mouse e campi |
| `pb`, `pericolo`, `ok` | **giallo solo per i record e gli obiettivi raggiunti, rosso solo per DNF, azioni distruttive e "non raggiunto"**, verde per "meglio" |
| `velo` (`Stile` e `Tema`) | il velo dietro le finestre: nero al 50% sui temi scuri, `testo` al 30% sui chiari |
| colori del timer (`--timer-idle`, `-hold`, `-ready`, `-running`, `-inspect`, `-inspect-late`) | colori del tempo, dalle chiavi che manda il core |

- **Record generali e record della sessione non si confondono.** Le pastiglie dei record che si
  riferiscono alla classifica generale dell'evento (non alla sola sessione: PB, PB2… generali
  nella lista, nella scheda della solve, sul telefono sopra il tempo fermo e nel dettaglio) sono
  sempre d'oro pieno con la scritta nera; quelle della sola sessione (`sess. PB`, e nella lista
  quando è attivo "solo i record della sessione" tranne il PB di sempre) sono d'oro tenue. Con
  "solo i record della sessione", la scheda della solve, gli avvisi dei record e il telefono (sopra
  il tempo fermo e nel dettaglio) confrontano il posto in sessione con quello generale dell'evento:
  a parità di posto (o per un PB generale di sempre) mostrano solo il PB generale; se il posto della
  sessione è migliore del generale (per esempio `sess. PB` e `PB3`) li mostrano entrambi; la lista
  resta "PB" perché è stretta. Il grafico grande della sessione segna i record della sessione e li
  chiama "PB sessione" (legenda e fumetto).
- **Controlli accesi coerenti con la schermata principale.** Ciò che è acceso o principale nelle
  schermate e nelle finestre della schermata principale (pulsante principale di una finestra,
  caselle spuntate, tessere scelte, pillola scelta di Timer / Manuale) usa **`testo` come fondo e
  `bg` come inchiostro**, mai l'accento del tema: con il tema grafite tutto è bianco, e un pulsante
  viola in fondo a una finestra stona. In `casa.slint` è `Tasto { acceso: true; chiaro: true; }`;
  le tessere scelte hanno il bordo `testo` al 35% e il fondo `testo` al 9% (14% sotto il mouse).
- Nei grafici il colore identifica la serie (tempi, ao5, ao12...), il tratteggio la sessione,
  anche nelle barre della distribuzione.
- Pannelli di vetro sopra lo sfondo; menu, finestre e avvisi quasi pieni: si leggono sopra
  qualsiasi cosa. Le finestre sono di vetro sfocato come i riquadri, ma quasi piene (~80-92%),
  anche quella dei tempi di una media. Il bordo dei pannelli (`linea-vetro`) è trasparente quanto
  il pannello: si vede il vetro sotto, non una riga piena; pieno solo con i pannelli al 100%.
- Pastiglie accanto a un tempo nella lista: se non ci stanno tutte vince quella del record, poi
  il +2, per ultimo l'asterisco della nota.
- Campi su un pannello (ricerca, evento, sessione): vetro chiaro senza bordo (10% di bianco, 12%
  sotto il mouse, 14% con il fuoco); il menu della sessione ha lo stesso vetro della ricerca.
- Tema chiaro e "csTimer classico" usano gli stessi token: niente regole per tema nei componenti.
  Dove un tema chiaro ha bisogno d'altro lo decide `tema.rs` nel token (chiaro = luminanza del
  fondo sopra 0,4): `pericolo`, `ok` e `velo`.
- **L'opacità della foto è quella scelta** (`bg_image_opacity`), con qualsiasi tema, come
  nell'app Python. Dal 19 al 27 novembre era un massimo che `tema::opacita_foto` abbassava per
  la leggibilità (7:1 sui temi chiari): con il tema chiaro e la foto scura dell'utente il 100%
  diventava 36%, un velo bianco che il cursore non toglieva. L'utente l'ha chiamato bug: la
  leggibilità sopra una foto la regola chi sceglie l'opacità.
- **Niente aloni sotto i testi sulla foto.** Il 27 novembre c'era un `Alone` (il colore di fondo
  sfumato a pillole dietro marchio, scramble, tempo e suggerimenti, più un fondo sotto le schede
  delle colonne): l'utente l'ha trovato brutto ed è stato tolto ovunque. Non rimetterlo.
- **Velo delle finestre** sempre `velo`, mai nero scritto a mano: sui temi chiari il nero al 50%
  rendeva grigio sporco tutto intorno alla finestra; il colore del testo al 30% abbassa lo sfondo
  senza spegnerlo. Le ombre delle finestre restano nere.
- **Un colore che viene da una chiave del tema si ricalcola al cambio di tema**: il tempo grande
  ricorda la sua chiave (`timer_idle`, `timer_ready`...), non il colore; prima, passando dallo
  scuro al chiaro, il tempo fermo restava bianco sulla foto chiara fino alla solve dopo.

## Misure e tipografia

- Spazi: solo 4, 8, 12, 16, 20, 24, 32 (`--s-1`...`--s-8`, `--s-7` non esiste). Tra i pannelli
  `gap`, dentro i pannelli `pad`. Raggi: `raggio` (pannelli e finestre, dall'impostazione),
  `raggio-carta` (pannelli e carte più tondi: `raggio + 4`, ma `0` se `raggio = 0`),
  `raggio-c` (controlli), `raggio-p` (piccoli). **Raggi concentrici** dove un elemento sta stretto
  negli angoli del suo contenitore (pannello dei controlli, interruttori, pillole, menu a comparsa,
  campioni dei temi, selettore del colore, bordo dorato degli obiettivi raggiunti, pulsante copia
  dello scramble): raggio esterno = raggio interno + imbottitura, tutti legati a `raggio` così a
  `corner_radius = 0` diventano dritti insieme. Sui riquadri con margine ampio (20 px, come il
  dettaglio e le finestre) i blocchi interni nel flusso restano con `raggio-c` senza gonfiare il
  bordo esterno.
- Caratteri: solo `fs-xs` 11, `fs-sm` 12, `fs-md` 13, `fs-base` 14, `fs-lg` 16, `fs-xl` 20,
  `fs-2xl` 28. **Nella nativa nessun testo sotto i 12 px**, con un contrasto che si legga sopra la
  fotografia sfocata.
- La scala dell'interfaccia (`ui_scale`) la applica la finestra (`native/src/scala.rs`): non si
  moltiplica niente a mano. Il Profilo ha una scala sua, uguale su ogni schermo (sezione
  "Profilo"). Linee di 1 px vanno messe dove cadono su pixel interi anche a 75% e
  125%, altrimenti spariscono.
- Carattere dell'interfaccia: Manrope. Scramble: monospazio (Cascadia Mono). Tempo: il carattere
  dell'app Python (`native/src/tempo.rs`). **Numeri sempre a larghezza fissa.**
- Titoletti dei riquadri in maiuscolo ("IL TUO SPAZIO", "TEMPI"), testo attenuato.
- **Icone, non caratteri**: tutte della stessa famiglia (Lucide, `native/ui/simboli.slint`). I
  simboli presi dal font (★ ‹ › ×) cambiano aspetto da un PC all'altro.

## Movimento

- **Niente animazioni tra la pressione della barra e la fine della solve**, e niente su ciò che
  si fa cento volte al giorno: partenza, stop, solve nuova, scorciatoie, scorrimento della lista.
  Eccezioni volute: il tempo che cresce in corsa e il passaggio del tempo alla grandezza piena.
- Si animano solo posizione, scala e opacità. Curve: uscita rapida (`cubic-bezier(0.23, 1, 0.32,
  1)`) per ciò che entra o esce, `cubic-bezier(0.77, 0, 0.175, 1)` per ciò che si sposta; mai
  `ease-in`.
- Durate `veloce` (120 ms), `normale` (200), `lento` (280) e `scivola` (500, solo pannelli che
  entrano ed escono dalla finestra) moltiplicate dalla velocità scelta; zero con le animazioni
  spente.
- Finestre: al centro, salgono di 8 px e schiariscono (il disegnatore software non scala);
  **l'uscita è più veloce dell'entrata**.
- **Modalità concentrazione** (e gara): le colonne scivolano fuori dai lati della finestra
  sfumando, le medie in basso escono dal bordo di sotto e il centro si allarga con lo stesso
  passo, così non si sovrappongono e il tempo resta fermo. Durata `scivola` (500 ms) con la curva
  del movimento sullo schermo, uguale nei due versi: con l'uscita rapida a 200 ms sembrava che i
  pannelli sparissero di colpo (detto dall'utente il 5 dicembre). La barra sola in alto a destra
  e le penalità sotto il tempo sfumano con lo stesso passo. Niente durante l'animazione d'avvio.
- **Grafico grande, Statistiche, Profilo:** la vista che nasce sale di 8 px e schiarisce
  (`normale`, uscita rapida); tornando al timer le colonne schiariscono sul posto; quella che
  lascia il posto sparisce subito.
- **Suggerimenti:** sfumano dentro allontanandosi di 3 px dall'elemento (`veloce`); passando a
  un vicino (chiuso da meno di 400 ms) cambiano sul posto; si chiudono sempre subito.
- Avvisi dei record sotto lo scramble (niente notifiche in basso nell'app nativa): entrano spostandosi di poco, **escono
  sfumando**, anche quando si chiudono con un clic. Durante ispezione e solve compaiono e
  spariscono senza transizione.
- **Avvisi dei record:** uno per record, riquadri con gli angoli arrotondati (12 px, non
  pillole) sul vetro sfocato dei pannelli con un velo d'oro e il bordo d'oro, senza icona; tutto
  l'avviso (testo, margini, raggio, spazio tra due) è grande 1,55 volte la misura di base
  (`scala` della pila in `centro.slint`, richiesta dell'utente del 5 dicembre); il
  testo è solo il record ("PB singolo della sessione!", niente "Nuovo"). Entrano a mezzo secondo
  l'uno dall'altro: il più nuovo arriva dall'alto in cima alla pila e spinge giù gli altri, con un
  piccolo rimbalzo (curva che supera di poco la fine e torna); restano il tempo delle
  impostazioni dopo l'ultimo; un clic su uno li toglie tutti.
- Menu e tendine nascono dal pulsante che li apre: l'`Elenco` scivola di 6 px via dal pulsante
  (in giù, o in su se sta sopra: `in-su`) e schiarisce, `normale` con l'uscita rapida; scelta
  una voce si chiude subito. Aperti da una scorciatoia (`subito`) compaiono senza entrata.
  Pulsanti: alla pressione scala 0,97. La pillola
  di un controllo segmentato scorre sotto la voce scelta.
- Ogni animazione ha uno stato finale giusto anche se viene saltata.
- **Frase di un obiettivo nuovo** (20 novembre): ogni pezzo che compare sale di 10 px e schiarisce
  insieme, `lento` con l'uscita rapida; un pezzo comparso non sparisce più finché la frase non
  ricomincia. Nelle schermate senza finestra la foto aspetta la fine dell'entrata.

## Profilo

Scelte dell'utente del 20 novembre (bozzetto: vale la disposizione, non le misure).

- **Disposizione:** a sinistra una colonna alta (20% della larghezza, tra 248 e 320 px) con la
  foto o le iniziali, nome, presentazione, poi "Cuba dal", solve (senza algoritmi), tempo di cubo
  (con gli algoritmi), serie più lunga ed evento principale; in fondo il tasto del profilo WCA. A
  destra: in alto i quattro record; in mezzo l'attività larga e la serie in una colonna stretta
  (30% della parte destra, tra 240 e 340 px); in basso gli ultimi obiettivi raggiunti e, nella
  colonna stretta, gli algoritmi. In alto a destra il tasto piccolo "3D | WCA", "Esporta" e
  schermo intero. La pagina scorre solo se la finestra è troppo bassa.
- **Prima record e attività** (l'utente, su uno schermo grande): obiettivi e algoritmi sono alti
  quanto una fila di traguardi (22% dell'altezza, tra 240 e 260 px); tutto il resto va al lato
  dei puzzle, al tempo dei record e alle caselle dell'attività. Quello che avanza quando sono al
  massimo si divide in parti uguali sopra e sotto l'attività, mai un buco solo.
- **Senza carta** (l'utente non vuole i riquadri): record, attività, serie, ultimi obiettivi
  raggiunti e algoritmi stanno sopra lo sfondo, allineati a sinistra con l'attività; ha il vetro
  solo la colonna della persona. Restano le tessere d'oro dei singoli traguardi.
- **Lo stesso aspetto su ogni schermo** (l'utente, 21 novembre): il Profilo è quello dello
  schermo principale dell'utente (1920 × 1080 al 125 %, scala al 70 %: 2194 × 1120 pixel
  logici, finestra ingrandita). Su un altro schermo e con un'altra scala (`ui_scale` o quella di
  Windows) si ingrandisce o rimpicciolisce come un'immagine; la forma diversa dello schermo dà
  solo un po' di spazio in più in una direzione. In una finestra più piccola i testi non calano
  sotto quelli dello schermo principale: si stringe la disposizione. Lo fa la finestra
  (`native/src/scala.rs`), non il layout.
- **Vetro e sfondo più pieni** delle altre schermate: sopra la sfocatura il colore pieno della
  superficie al 90% nei pannelli; sullo sfondo della vista un velo del colore di fondo dal 55% in
  alto al 72% in basso, così quello che sta senza carta si legge su qualunque foto.
- **Record:** il puzzle che gira o, col tasto "3D | WCA", l'icona WCA dell'evento (piatta, nel
  colore del testo, 64% del lato del puzzle); la scelta resta nel profilo. Il lato del puzzle
  prende lo spazio che resta (almeno 96 px, al massimo l'80% della sua colonna e 420 px). Sotto
  il tempo grande (peso 800, dal 4,2% dell'altezza, tra 28 e 52 px) in oro sfumato: chiaro in
  alto, l'oro del tema (`Stile.pb`) a metà, più scuro in basso; sul tema chiaro una cima piena e
  un fondo più profondo. Poi "evento · statistica" e il cubo attenuato. Se il nome intero non
  ci sta, il nome corto dell'evento ("3x3 OH"). Un clic apre le Statistiche sui record di
  quell'evento. Il primo posto libero è un invito (il più in un cerchio), gli altri restano
  vuoti.
- **Token e controlli unificati (`casa.slint`, `Stile`, `Simbolo`):** tutta l'app nativa usa un
  solo sistema di token e componenti (`Scelta`, `Pillole`, `Interruttore`, `Levetta`,
  `CasellaSpunta`, `Cursore`, `PastigliaScelta`, `AreaScorrevole`, `Finestra`, `Avviso`) e icone
  Lucide (`Simbolo`), senza fogli di compatibilità separati. I temi chiari e "csTimer classico"
  calcolano varianti dedicate dei badge PB (`pb-oro-*`, `pb-tenue-*`) in `tema.rs`.
- **Niente modalità di modifica:** ogni cosa che si cambia ha una matita di 28 px in alto a destra
  (nel tasto WCA sopra il suo bordo destro, con il testo che resta al centro), leggermente
  visibile a riposo e accesa sotto il mouse o finché il suo riquadro è aperto, oltre al pulsante
  esplicito "Modifica" in testa che porta alla pagina Profilo delle Impostazioni. Il riquadro
  (menu o campi) nasce accanto alla matita, sotto o sopra secondo il posto; Esc lo chiude.
- **Sotto il mouse:** un record sale di 2 px (180 ms in entrata, 120 in uscita, ease-out
  forte), premuto di 1 px, e la matita compare accanto all'angolo del puzzle. La casella di un
  giorno cresce di 3 px e apre il riquadro con data, solve, tempo e i tre eventi più usati.
- **Vuoti:** i record si riempiono da soli con il singolo dei quattro eventi più usati; gli
  obiettivi dicono "Ancora nessun obiettivo" con sotto il pulsante per crearne uno; gli
  algoritmi invitano ad aggiungere un set; il WCA non collegato è un tasto con il più.
- **Serie:** solo la fiamma grande (104 px) di "Il tuo spazio" nel suo colore (grigia a zero), il
  numero (64 px) e accanto "giorni" sulla stessa linea di base; la più lunga sta nella colonna a
  sinistra.
- **Attività:** solo la griglia di GitHub con i mesi, senza titolo né totale: caselle da 9 a
  30 px (stacco di 4 px da 22 px in su), le settimane più recenti che ci stanno (al più le 53
  dell'anno), i mesi sopra il loro primo lunedì.
- **Evento principale:** l'icona, il nome e accanto, attenuato, il cubo (se non c'è, "il più
  usato" quando l'ha scelto l'app). La matita apre un riquadro con l'evento (menu, "Il più usato"
  in cima), il cubo (testo libero) e "Salva": l'evento scelto si scrive solo col cubo.
- **Algoritmi:** una barra per set ("21/21"); il set completo è verde con la spunta.
- **Esporta:** l'immagine della pagina com'è, senza comandi né matite.

## Obiettivi

- **Una frase, un pezzo alla volta** (scelta dell'utente del 20 novembre): "Voglio [che cosa]",
  poi quante volte / singolo o media / il tempo, poi "in [evento]" (con set e caso se l'evento
  ne ha), poi "[entro / ogni …]". Una riga compare solo quando quella di sopra è scelta. Le
  scelte sono selettori grandi da 44 px (vetro chiaro, testo in grassetto, attenuato con un
  invito come "che cosa?" finché non si sceglie); i numeri campi di vetro della stessa altezza;
  "senza DNF" e "di fila" pezzi che si accendono (contorno e più, accesi fondo chiaro e spunta)
  e compaiono solo dove hanno senso. Le parole fisse sono attenuate, così la frase si legge
  dalle scelte. In fondo la frase intera, o il perché non si può (attenuato, mai rosso), e
  "Crea obiettivo".
- Cambiando una parte già scelta le altre restano finché hanno senso; "tutti gli eventi" (solo
  per le solve) diventa l'evento aperto, "di fila" si spegne dove non vale.
- **Raggiunto:** barra dorata e un bordo sottile dorato attorno all'obiettivo, che resta al suo
  posto finché non si archivia; sotto il mouse il pulsante per archiviarlo al posto del tempo
  che resta (anche per i non raggiunti). Nella finestra, sotto il mouse, anche Elimina (con la
  domanda) e, nell'archivio, Riprova.
- Barra a due strati (chiaro il meglio finora, pieno adesso), a segmenti per i periodici; piena
  solo se raggiunto.
- Nella carta di "Il tuo spazio" il suggerimento di una riga dice a che punto è.
- **Tutti gli obiettivi a schermo se c'è posto, mai tagliati** (regola dell'utente del 20
  novembre). La carta di "Il tuo spazio" non ha un'altezza massima: è alta quanto tutti gli
  obiettivi, e scorre il riquadro intero solo se la colonna non ha posto. La finestra degli
  obiettivi ha un'altezza compatta quando è vuota e cresce con gli obiettivi in corso (fino a 24 px
  dal bordo della finestra) per mostrarli senza tagli.

## Grafici

- **Il mouse non ridisegna mai un grafico.** Il disegno (tiny-skia in un'immagine) si fa una volta
  per dati, intervallo e misura; riga sotto il mouse, pallini, scritte e riquadro sono elementi di
  Slint sopra l'immagine.
- **Niente spezzate lunghe**: le linee sono colonnine, una per pixel, dal minimo al massimo dei
  valori che ci cadono; punti, anelli e croci sono timbri preparati una volta. (Misurato nella
  WebView: una spezzata per serie con 3.357 solve = 51 ms a fotogramma, a colonnine 7 ms anche con
  100.000 solve. Nel grafico grande della nativa, 20.000 solve con tre medie frastagliate: 274 ms
  a spezzate da un pixel, 25 ms a colonnine; la vista intera tipica 42 → 10 ms.)
- **Zoom e trascinamento si muovono, non saltano**: la rotellina e i pulsanti dell'intervallo
  fanno scivolare la vista (costante di tempo 75 ms, il punto sotto il mouse resta fermo), la
  scala dei tempi la segue un po' più piano (90 ms) invece di saltare quando entrano tempi nuovi;
  il trascinamento segue il mouse senza ritardo e lasciato andare in corsa rallenta come lo
  scorrimento di un telefono. Tutto segue `animations` / `animation_speed`.
- Scala: un tempo lontanissimo dagli altri non schiaccia il resto (fino al 98,5° percentile); chi
  sta fuori è un triangolo sul bordo.
- Singoli a punti, medie a linee, record pieni sui singoli e ad anello sulle medie, DNF come croci
  rosse, tendenza tratteggiata.
- Grafico grande: la legenda è anche l'interruttore delle serie (spenta al 35%), l'intervallo è
  una scelta sola ("Ultime 100 / Ultime 1000 / Tutte"), i gesti stanno in un "?"; niente scritta
  dell'intervallo intero, niente legenda nell'immagine, niente riga di pulsanti sotto; al massimo
  7 tacche sull'asse x. I riquadri della vista (grafico, statistiche, distribuzione) sono quasi
  pieni e uguali, non seguono l'opacità dei pannelli; dietro la vista la fotografia è tutta
  sfocata. Statistiche e distribuzione a lato da 1100 px, sotto più in stretto.
- Le aree che mostrano un'immagine disegnata hanno misura preferita 0: altrimenti l'immagine
  allarga il layout e disegno e misure si rincorrono.

## Finestre e tastiera

- Ogni finestra ha lo stesso guscio (icona incorniciata, titolo, divisore, corpo con
  `AreaScorrevole`, piè di pagina separato). Un solo pulsante principale, in basso a destra;
  chiudi / annulla attenuati; le azioni distruttive in rosso. Esc chiude. Impostazioni e
  Statistiche: stessa navigazione laterale pulita (`236 px`, pillola attiva senza striscia a
  sinistra) o in alto, una pagina alla volta, righe "etichetta a sinistra, controllo a destra".
- **Scala dell'interfaccia** (scelta dell'utente del 20 novembre, al posto del menu): ‹ [125%] ›,
  frecce di 5% sulla griglia del 5 e un campo dove si scrive un intero tra 50 e 200 (fuori misura
  diventa il limite, un testo non valido torna quello di prima). Le frecce applicano la scala
  quando si smette di premere (600 ms) o il mouse esce dal controllo: la scala ridisegna la
  finestra e sposterebbe la freccia sotto il mouse a ogni clic.
- Finché una finestra o un menu è aperto i tasti non arrivano al timer; la barra non parte se si
  scrive in un campo.
- Scorciatoie da tastiera: una pagina delle Impostazioni (gruppo App), una riga per azione divisa
  in carte (ultima solve, scramble, sessioni, eventi, medie attuali, finestre e viste). Le
  combinazioni sono tasti disegnati (fondo appena chiaro, bordo, filo più spesso in basso, testo
  `fs-sm` 600, "Ctrl + Maiusc + D", frecce come ←); un clic registra ("Premi i tasti…" in
  colore d'accento, Esc annulla), la × al passaggio toglie. Accanto a una combinazione solo un
  "+" quieto; "+ Aggiungi" con il testo solo dove non ce n'è nessuna. Una combinazione presa a
  un'altra azione si dice in una riga d'accento sotto la descrizione della pagina. I
  suggerimenti dei pulsanti finiscono con la combinazione tra parentesi.
- Domande all'utente sempre con la finestra dell'app, mai con quelle del sistema.

## Testi

- Italiano e inglese con la stessa chiave in `app/src/lib/i18n.ts`, rigenerati nella nativa con
  `tools/i18n_nativa.py`. Le chiavi nuove vanno accanto a quelle dello stesso argomento.
- Tempi, medie ed etichette arrivano già formattati dal core: l'interfaccia non fa conti.

## Da controllare su ogni schermata (skill `break-ui`)

Nomi lunghissimi, zero solve, 100.000 solve, tempi oltre l'ora, finestra alla misura minima
(1000 × 640), testi inglesi più lunghi di quelli italiani, tema chiaro e "csTimer classico" (con e
senza la foto di sfondo, e passando a quel tema con l'app già aperta: `tema:light` nei passi delle
schermate senza finestra), scala 75 %, 100 %, 125 % e 150 %.
