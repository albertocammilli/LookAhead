# Testi legali di Look Ahead

Documenti pronti per la revisione finale di un legale prima del rilascio pubblico.

| File | Cosa |
|---|---|
| `privacy.it.md` / `privacy.en.md` | informativa sulla privacy (GDPR, Google Sign-In, archiviazione locale, Supabase) |
| `termini.it.md` / `terms.en.md` | termini d'uso dell'app e del servizio di sincronizzazione |
| `licenze.it.md` / `licenses.en.md` | licenze open source e avvisi di terze parti |

Fa fede la versione italiana; quella inglese lo dice in cima.

## Segnaposto da completare

Cercare `[DA COMPLETARE` e `[TO COMPLETE` nei file `privacy.*` e `termini.*`/`terms.*`:

- nome, città e indirizzo email di contatto (meglio un indirizzo dedicato, non quello personale);
- data di pubblicazione;
- regione del progetto Supabase (dashboard → Project Settings → General);
- servizio SMTP usato per i codici via email;
- tempi di conservazione delle copie di sicurezza, dei registri tecnici e delle email di contatto.

Su Supabase va accettato il DPA (dashboard → Organization → Legal Documents).

## Stato dei punti pre-rilascio

1. **Registrazione (fatto su Windows e Android):** nella schermata `Crea account` è presente la
   casella obbligatoria (non spuntata in partenza) «Ho almeno 14 anni e accetto i Termini d'uso.
   Ho letto l'Informativa sulla privacy.» / «I'm at least 14 and accept the Terms of Use. I've
   read the Privacy Policy.»; il pulsante di creazione account e l'avvio della registrazione con
   Google richiedono la spunta.
2. **Link in-app (fatto su Windows e Android) e sito/rilascio (da fare al rilascio):** informativa,
   termini e licenze sono apribili direttamente nelle app (Impostazioni → Informazioni /
   Informazioni e note legali, oltre che dalla schermata Account). Al rilascio vanno aggiunti i
   link anche sulla pagina di download (sito / README del rilascio).
3. **Solve e sessioni cancellate (migrazione scritta; da applicare su Supabase):**
   `supabase/migrations/20261201000001_scrub_deleted_solves.sql` svuota subito i campi di
   contenuto delle solve (`scramble`, `comment`, `recon`, `case_id`, `raw`) e delle sessioni
   (`name`, `training_cases`) quando `deleted_at IS NOT NULL`, sia nelle nuove chiamate a
   `sync_push_v1` sia sulle righe già esistenti. Il paragrafo 6 di `privacy.it.md` /
   `privacy.en.md` è già aggiornato di conseguenza; resta da eseguire `supabase db push`.
4. **Telefono (Google Play — da fare prima della pubblicazione):** URL pubblico dell'informativa,
   compilazione del modulo «Sicurezza dei dati» (email, profilo, dati dell'app, identificativo
   OAuth Google; tutto cifrato in transito; eliminazione possibile) e una pagina web da cui
   chiedere l'eliminazione dell'account senza l'app.
5. **Audit licenza TNoodle (GPL-3.0) in `lookahead/crates/la-scramble/` (verificato file per file):**
   - **File con porting diretto da TNoodle (GPL-3.0):**
     - `src/square1.rs`: porting diretto di `sq12phase` (Chen Shuang / TNoodle: rappresentazione
       `FullCube` a 4 semistrati da 24 bit, `Shape`, `layer_move`, ricerca a due fasi).
     - `src/small.rs` (righe 25–109): porting diretto di `TwoByTwoSolver.computeCost` di TNoodle
       (stessi pesi ergonomici `COST_*` e macchina a stati del `grip`).
   - **File riscritti in modo autonomo (nessun porting diretto di codice TNoodle):**
     - `src/cube3.rs`: implementazione autonoma in Rust dell'algoritmo a due fasi di Kociemba e
       delle specifiche WCA/TNoodle (orientazioni 3BLD, cornice FMC `R' U' F`), allineata alle
       coordinate dell'app Python.
     - `src/piece_solver.rs`: risolutore BFS generico basato sul modello geometrico `GeoPuzzle`
       proprietario di `la-puzzles`.
     - `src/random_move.rs`, `src/non_wca.rs`, `src/training.rs`, `src/lib.rs` (e le definizioni
       di stato in `la-puzzles/src/clock.rs` e `la-puzzles/src/square1.rs`): implementazioni
       autonome secondo le regole WCA pubbliche.
   - **Azione richiesta prima del rilascio pubblico:** `Cargo.toml` dichiara `license = "MIT"`,
     che è incompatibile con la distribuzione di codice portato da TNoodle (GPL-3.0) in
     `square1.rs` e `small.rs`. Prima del rilascio pubblico occorre scegliere una delle due
     strade: **(a)** riscrivere da zero `square1.rs` e la funzione di costo del 2×2 dalla sola
     specifica matematica (mantenendo Look Ahead MIT), oppure **(b)** rilasciare lo scrambler /
     l'app sotto licenza compatibile GPL-3.0 (verificando prima la compatibilità con la licenza
     Slint Royalty-Free 2.0 per i binari distribuiti).

## Quando aggiornare i testi

Ogni volta che cambia ciò che si raccoglie o chi lo vede: nuovi campi sincronizzati, profili
visibili ad altri, nuovi provider di accesso, statistiche d'uso, segnalazione automatica dei
crash, un nuovo fornitore. Per i cambiamenti importanti va avvisato chi ha già un account (lo
promettono i testi stessi).
