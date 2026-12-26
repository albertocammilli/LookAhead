# Sito di LookAhead

Una pagina statica (Vite, TypeScript, three.js, nessun framework) per scaricare l'app. I file da
scaricare restano su GitHub: i pulsanti puntano a `releases/latest/download/...`, quindi un rilascio
nuovo non richiede di toccare il sito.

## Comandi (da `sito/`, `pnpm` da PowerShell)

| Cosa | Comando |
|---|---|
| Lavorare in locale | `pnpm dev` |
| Compilare in `dist/` | `pnpm build` |
| Test del cubo mescolato | `pnpm test` |

## Cloudflare Pages

Indirizzo: <https://lookahead-timer.pages.dev> (progetto `lookahead-timer`). Lo stesso indirizzo è
scritto in `index.html` (`canonical`, `og:url`, `og:image`): se cambia, va cambiato anche lì.

## Dove sta cosa

- `src/mosse.ts`: lo scramble simulato mossa per mossa; il test lo confronta con il cubo disegnato
  dall'app. Lo stesso scramble (`SCRAMBLE` in `src/main.ts`) si legge nella schermata principale che sbuca sotto il cubo: se si rifà `home`, va aggiornato.
- `src/pezzi.ts`: la forma dei pezzi dello speedcube (raggi del centro, degli spigoli, delle fessure).
- `src/cubo.ts`: luci, posizione e volo del cubo. Da fermo non disegna niente.
- `src/fondo.webp`: il mesh gradient; `src/grana.webp`: la grana sopra.
- Popup per chi è su Android: in `src/main.ts`, con `public/schermate/android.webp`.
- `src/stile.css`: tutto l'aspetto. `html[data-cima]` dice se si è in cima alla pagina: titolo e
  schermate stanno più in basso, e al primo scroll salgono.
- `src/paragone.ts`: il confronto tra tema scuro e chiaro.
- `src/attesa.ts`: l'icona dell'app con le righe che scorrono; compare solo oltre 0,3 s di attesa.
- `public/schermate/`: WebP a 1920 e 960 px. `scuro` e `chiaro` devono restare identiche (stessa
  solve, stesso scramble, cubo fermo con "The 3D preview spins by itself" spento).
- `public/cubo.webp`: il cubo fermo per chi non ha WebGL. `public/made-with-slint.svg`: marchio
  ufficiale, non si modifica.
