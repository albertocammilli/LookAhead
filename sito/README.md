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
scritto in `pagine.ts` (`SITO`) e in `public/robots.txt`: se cambia, va cambiato anche lì.

Il sito si carica a mano: un push su GitHub non lo aggiorna. Da `sito/`, dopo `pnpm build`:

```powershell
npx.cmd --yes wrangler@4.177.0 pages deploy dist --project-name lookahead-timer --branch main
```

Se l'accesso è scaduto: `npx.cmd --yes wrangler@4.177.0 login --scopes account:read user:read pages:write`.

## Lingue e motori di ricerca

- Da `index.html` escono due pagine: `/` in inglese e `/it/` in italiano. I testi si scrivono in
  coppia (`class="it"` e `class="en"`, in `src/main.ts` con `due(it, en)`); `pagine.ts` lascia in ogni
  pagina solo la sua lingua e aggiunge titolo, descrizione, collegamenti tra le due e dati dell'app.
- Chi ha il browser in italiano e apre `/` passa a `/it/`, a meno che non abbia scelto l'inglese.
- `sitemap.xml` si genera con la compilazione. `public/404.html` serve anche a questo: senza, Pages
  risponde con la home a qualunque indirizzo sbagliato.
- `public/google71a6a66fc733856e.html` è la verifica di Google Search Console: non si toglie, o la
  verifica decade. `public/_redirects` lo fa rispondere con `.html`, senza il rinvio di Pages.
- Il nome scritto per intero è "LookAhead Timer": "Lookahead+" è un altro timer, per iPhone.
- Trainer, modalità gara e Stackmat ci sono solo su PC: la descrizione non li promette su Android.
- L'icona accanto al risultato è `public/favicon.ico` (con `icona-192.png`): Google non accetta gli SVG.
- `public/anteprima.jpg` e `anteprima-en.jpg`: l'immagine che compare quando si condivide il link.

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
