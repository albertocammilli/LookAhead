# Testi legali di Look Ahead

Bozze scritte il 29 novembre 2026, da far rivedere a un legale prima del rilascio pubblico.

| File | Cosa |
|---|---|
| `privacy.it.md` / `privacy.en.md` | informativa sulla privacy (GDPR) |
| `termini.it.md` / `terms.en.md` | termini d'uso dell'app e del servizio di sincronizzazione |

Fa fede la versione italiana; quella inglese lo dice in cima.

## Segnaposto da completare

Cercare `[DA COMPLETARE` e `[TO COMPLETE` nei quattro file:

- nome, città e indirizzo email di contatto (meglio un indirizzo dedicato, non quello personale);
- data di pubblicazione;
- regione del progetto Supabase (dashboard → Project Settings → General);
- servizio SMTP usato per i codici via email;
- tempi di conservazione delle copie di sicurezza e dei registri (dipendono dal piano Supabase).

Su Supabase va accettato il DPA (dashboard → Organization → Legal Documents).

## Punti aperti nell'app

1. **Registrazione:** sotto il modulo, la casella obbligatoria (non spuntata in partenza)
   "Ho almeno 14 anni e accetto i [Termini d'uso]. Ho letto l'[Informativa sulla privacy]." /
   "I'm at least 14 and accept the [Terms of Use]. I've read the [Privacy Policy]." Il pulsante
   per creare l'account resta spento finché non è spuntata. L'informativa si legge, non si
   accetta: per questo il verbo è diverso.
2. **Link fissi:** informativa e termini raggiungibili da Impostazioni → Informazioni, dalla
   pagina dell'account e dalla pagina di download (sito o README del rilascio).
3. **Solve cancellate:** oggi `deleted_at` lascia sul server scramble, commento e ricostruzione
   della solve. Quando si cancella una riga andrebbero svuotati i campi con il contenuto
   (`scramble`, `comment`, `recon`, `raw`), tenendo solo identificativo e date. Fatto questo, si
   sostituisce il segnaposto del paragrafo 6 dell'informativa.
4. **Telefono (Google Play):** URL pubblico dell'informativa, modulo "Sicurezza dei dati"
   (email, profilo, dati dell'app; tutto cifrato in transito; eliminazione possibile) e una
   pagina web da cui chiedere l'eliminazione dell'account senza l'app.
5. **Licenza degli scrambler:** `la-scramble` riprende da vicino TNoodle (GPL-3.0). Se parti
   del codice sono state tradotte dai suoi sorgenti, e non riscritte dall'algoritmo, possono
   essere un'opera derivata: in quel caso non possono uscire con licenza MIT. Da verificare file
   per file. Leggere i file esportati da csTimer (formato dati) non pone problemi.

## Quando aggiornare i testi

Ogni volta che cambia ciò che si raccoglie o chi lo vede: nuovi campi sincronizzati, profili
visibili ad altri, accesso con Google, statistiche d'uso, segnalazione automatica dei crash, un
nuovo fornitore. Per i cambiamenti importanti va avvisato chi ha già un account (lo promettono
i testi stessi).
