# Look Ahead — regole dell'interfaccia

Valgono per ogni schermata della nuova app (`lookahead/app/src`). Nascono dalla direzione
proposta nel piano (`docs/piano-riscrittura.md`, punto 5) e dalle skill di Emil Kowalski in
`.claude/skills/`. Non sono ancora state approvate schermata per schermata: quando una regola
cambia, si cambia qui e in `app/src/app.css`.

## Principi

- **Uno strumento, non una vetrina.** Superfici piene, niente vetro né fotografie sotto i
  pannelli (lo sfondo fotografico, se tornerà, è facoltativo e spento all'inizio).
- **Il tempo comanda.** Al centro c'è solo ciò che serve alla prossima solve: scramble, tempo,
  azioni sull'ultima solve, ao5 e ao12. Durante ispezione e solve tutto il resto si spegne
  (opacità 25%, niente clic).
- **Ogni cosa in un posto solo.** Le medie complete stanno nella tabella delle statistiche; sotto
  il tempo solo ao5 e ao12. Le modalità (Timer / Algorithm trainer / Gara) stanno nella barra in
  alto. Il tempo del timer (senza penalità) si mostra solo quando è diverso da quello finale.
- **Il dettaglio si apre quando serve.** Il pannello di destra ha due schede, Statistiche e
  Solve: scegliere una solve dalla lista apre la seconda; senza una solve scelta c'è un invito,
  non campi vuoti.
- **Stati vuoti con un invito all'azione**, mai riquadri spenti.

## Disposizione

- Barra in alto: nome, evento, sessione (prima quelle dell'evento), nuova / rinomina / elimina,
  poi a destra modalità e impostazioni.
- Sinistra (300 px): riepilogo (solve riuscite / totali, media) e lista dei tempi, la più
  recente in alto. La lista è virtualizzata: esistono solo le righe visibili.
- Centro: scramble (un clic lo copia; ‹ › per precedente e prossimo), tempo, azioni
  (OK, +2, DNF, Elimina: valgono per la solve scelta, o per l'ultima), ao5 e ao12.
- Destra (320 px): schede Statistiche · Solve, e in alto annulla / ripeti.
- Sotto i 1100 px di larghezza il pannello di destra va sotto la lista.

## Colori

Variabili in `app.css` (`--bg`, `--surface`, `--surface-2`, `--line`, `--text`, `--muted`,
`--faint`, `--accent`). Tema scuro predefinito e tema chiaro (`data-theme="light"`).

- **Un solo colore d'accento** (`--accent`): selezione, pulsante principale, fuoco.
- **Giallo solo per i PB** (`--pb`), **rosso solo per DNF e azioni distruttive** (`--danger`).
- Colori del tempo: `--timer-idle`, `--timer-hold` (rosso: non ancora pronto), `--timer-ready`
  (verde: al rilascio parte), `--timer-running`, `--timer-inspect`, `--timer-inspect-late`. Le
  chiavi sono quelle che manda il core (`timer_idle` → `--timer-idle`).

## Tipografia

- Interfaccia: Segoe UI Variable Text, 14 px. Tempo e numeri grandi: Segoe UI Variable Display,
  peso 600. Scramble: Cascadia Mono.
- **Numeri sempre a larghezza fissa** (`font-variant-numeric: tabular-nums`, classe `num`): le
  cifre non devono ballare mentre il tempo scorre o la lista si aggiorna.
- Niente maiuscoletto nei titoli dei pannelli: testo normale, colore attenuato.

## Movimento

- **Niente animazioni su ciò che si fa cento volte al giorno**: partenza, stop, solve nuova,
  scorciatoie da tastiera, scorrimento della lista, cambio di scheda.
- Tutto fermo durante la solve, a parte le cifre.
- Transizioni brevi dove qualcosa compare di rado: finestre (200 ms, da scala 0,96 e opacità 0,
  mai da zero), avvisi in basso (200 ms, salgono di 8 px), pannelli che si spengono (200 ms).
- Curve: `--ease-out` (`cubic-bezier(0.23, 1, 0.32, 1)`) per ciò che entra o esce,
  `--ease-in-out` (`cubic-bezier(0.77, 0, 0.175, 1)`) per ciò che si sposta; mai `ease-in`.
- Si anima solo `transform` e `opacity`, mai `all`.
- I pulsanti rispondono alla pressione (`scale(0.97)`, 120 ms).
- Con "riduci animazioni" del sistema le durate vanno a zero.

## Testi

- Italiano e inglese in `app/src/lib/i18n.ts`: le due tabelle hanno lo stesso tipo, quindi una
  chiave che manca non compila. La traduzione avviene quando il testo si mostra.
- I tempi, le medie e le etichette arrivano già formattati dal core: l'interfaccia non fa conti.

## Da controllare su ogni schermata (skill `break-ui`)

Nomi lunghissimi, zero solve, 100.000 solve, tempi oltre l'ora, finestra alla larghezza minima
(1000 × 640), testi inglesi più lunghi di quelli italiani.
