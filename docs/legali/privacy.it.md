# Informativa sulla privacy di Look Ahead

Ultimo aggiornamento: [DA COMPLETARE: data di pubblicazione]

Questa informativa spiega quali dati raccolgono le app Look Ahead (per Windows e per Android),
perché, dove finiscono e come puoi controllarli. Vale per il Regolamento europeo sulla
protezione dei dati (GDPR, Reg. UE 2016/679) e per il Codice privacy italiano (D.lgs. 196/2003).

In breve:

- Look Ahead funziona **senza account**: le tue solve restano sul tuo dispositivo.
- Se crei un account, i tuoi dati vengono copiati sul nostro server solo per sincronizzarli
  tra i tuoi dispositivi. Nessun altro utente li vede.
- Niente pubblicità, niente statistiche d'uso, niente profilazione, nessuna vendita di dati.
- Puoi esportare i tuoi dati ed eliminare l'account dall'app in qualsiasi momento.

## 1. Chi è il titolare del trattamento

[DA COMPLETARE: nome e cognome], [DA COMPLETARE: città, Italia].
Contatto per tutto ciò che riguarda la privacy: [DA COMPLETARE: indirizzo email dedicato].

Look Ahead è un progetto personale e gratuito. Non c'è un responsabile della protezione dei
dati (DPO) perché la legge non lo richiede per un trattamento di queste dimensioni.

## 2. Senza account: cosa resta sul dispositivo

Se usi Look Ahead senza account, tempi, scramble, sessioni, statistiche, impostazioni e profilo
vengono salvati solo sul tuo dispositivo. Noi non li riceviamo.

Alcune funzioni usano comunque internet o l'hardware del dispositivo:

- **Controllo degli aggiornamenti** (app per Windows): l'app chiede a GitHub qual è l'ultima
  versione pubblicata. GitHub riceve il tuo indirizzo IP e la versione dell'app, come per
  qualsiasi pagina web; non riceve nessun tuo dato di Look Ahead. Si applica
  l'[informativa di GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
- **Microfono / ingresso audio** (solo se attivi lo Stackmat): il segnale del timer arriva come
  audio. Viene decodificato in tempo reale sul dispositivo e scartato subito: non viene
  registrato, salvato né inviato.
- **Link al profilo WCA**: se inserisci il tuo WCA ID e apri il link, si apre il sito della
  World Cube Association nel browser, con la sua informativa.

## 3. Con l'account: quali dati trattiamo

| Categoria | Dati |
|---|---|
| Account | indirizzo email; password, salvata solo come impronta crittografica (hash bcrypt) e mai leggibile, neppure da noi; codici di verifica a 6 cifre mandati per email |
| Profilo | nome visualizzato, biografia, WCA ID, evento e cubo principali, vetrina dei record, algoritmi, immagine del profilo (se la carichi) |
| Allenamento | sessioni, tempi, penalità, scramble, data e ora di ogni solve, commenti, casi dell'Algorithm trainer, ricostruzioni, obiettivi, turni di gara simulati, impostazioni sincronizzate |
| Dati tecnici | indirizzo IP, tipo di client, data e ora degli accessi e delle richieste, raccolti nei registri del server |

Non trattiamo dati particolari (salute, opinioni ecc.) e non ti chiediamo età, telefono o
indirizzo. Nei campi liberi (biografia, commenti) non scrivere dati personali di altre persone.

## 4. Perché li trattiamo e su quale base giuridica

| Scopo | Base giuridica (art. 6 GDPR) |
|---|---|
| Creare e gestire l'account, sincronizzare i dati tra i tuoi dispositivi, recuperare la password | esecuzione del contratto, cioè dei [Termini d'uso](termini.it.md) (art. 6.1.b) |
| Mandarti le email necessarie al servizio (codici, avvisi importanti sull'account) | esecuzione del contratto (art. 6.1.b) |
| Proteggere il servizio da abusi e attacchi, correggere errori (registri tecnici) | legittimo interesse (art. 6.1.f) |
| Rispondere a richieste delle autorità | obbligo di legge (art. 6.1.c) |

Non mandiamo newsletter né email promozionali. Se un giorno lo faremo, sarà solo con il tuo
consenso esplicito, separato e revocabile.

Nessuna decisione che ti riguarda viene presa in modo automatizzato.

## 5. Chi tratta i dati per nostro conto e dove si trovano

- **Supabase Inc.** (database, autenticazione, archiviazione delle immagini). I dati sono
  ospitati nella regione [DA COMPLETARE: regione del progetto Supabase, es. "eu-central-1,
  Francoforte (Germania)"]. Supabase agisce come responsabile del trattamento in base al suo
  accordo sul trattamento dei dati (DPA) e usa a sua volta fornitori di infrastruttura come
  Amazon Web Services.
- **[DA COMPLETARE: servizio di invio email, es. Resend, Brevo, Amazon SES]** per mandare i
  codici di verifica e di recupero.

Supabase è una società statunitense: alcuni dati (per esempio per assistenza tecnica o
sicurezza) possono essere accessibili dagli Stati Uniti. Questi trasferimenti si basano sul
Data Privacy Framework UE-USA, dove il fornitore vi aderisce, e sulle clausole contrattuali
standard approvate dalla Commissione europea (art. 46 GDPR).

Non vendiamo, non affittiamo e non condividiamo i tuoi dati con altri.

## 6. Per quanto tempo li conserviamo

- **Dati dell'account e dell'allenamento:** finché l'account esiste.
- **Solve e sessioni che cancelli:** sul server resta un segno di cancellazione, perché anche
  gli altri tuoi dispositivi sappiano di toglierle. [DA COMPLETARE dopo la correzione segnata in
  STATO.md: "il contenuto della solve cancellata viene tolto subito; resta solo un identificativo
  anonimo con la data della cancellazione".] Tutto sparisce quando elimini l'account.
- **Eliminazione dell'account:** dall'app (pagina dell'account → Elimina account) cancelli
  subito account, profilo, immagine e tutti i dati sincronizzati. Le copie di sicurezza
  automatiche del fornitore si sovrascrivono entro [DA COMPLETARE: es. 7 giorni].
- **Registri tecnici:** per il tempo previsto dal fornitore, di norma [DA COMPLETARE: es. al
  massimo 7 giorni].
- **Email che ci scrivi:** il tempo necessario a risponderti, poi al massimo [DA COMPLETARE:
  es. 12 mesi].

I dati salvati sul tuo dispositivo restano lì finché non li cancelli tu o non disinstalli
l'app; eliminare l'account non li tocca.

## 7. Sicurezza

Le comunicazioni con il server sono cifrate (HTTPS). Ogni account può leggere e scrivere solo
i propri dati (Row Level Security del database). Le password non vengono mai salvate in chiaro.
L'immagine del profilo sta in uno spazio privato, non raggiungibile con un link pubblico.

Nessun sistema è sicuro al cento per cento. Se si verificasse una violazione dei dati che
mette a rischio i tuoi diritti, avviseremo il Garante entro 72 ore e, quando la legge lo
richiede, anche te.

Usa una password che non usi altrove.

## 8. Minori

Per creare un account devi avere almeno **14 anni** (in Italia è l'età minima per i servizi
online, art. 2-quinquies del Codice privacy) o l'età minima prevista dal tuo paese, se più
alta. Se sei più giovane, puoi usare Look Ahead senza account, con tutte le funzioni tranne la
sincronizzazione.

Se sei un genitore e pensi che tuo figlio con meno di 14 anni abbia creato un account,
scrivici: lo elimineremo.

## 9. I tuoi diritti

Puoi chiederci in qualsiasi momento, gratuitamente:

- di **accedere** ai tuoi dati e averne una copia (art. 15);
- di **correggerli** (art. 16): la maggior parte si modifica direttamente dall'app;
- di **cancellarli** (art. 17): puoi farlo da solo eliminando l'account;
- di **limitarne** il trattamento (art. 18);
- di **riceverli in un formato leggibile** da un'altra app (portabilità, art. 20): con "Esporta
  un backup" puoi già farlo da solo;
- di **opporti** al trattamento basato sul legittimo interesse (art. 21).

Scrivi a [DA COMPLETARE: indirizzo email dedicato]. Rispondiamo entro un mese. Potremmo
chiederti di scriverci dall'indirizzo dell'account, per essere sicuri che sia tu.

Hai anche il diritto di presentare un reclamo al **Garante per la protezione dei dati
personali** ([garanteprivacy.it](https://www.garanteprivacy.it)) o all'autorità del paese in
cui vivi.

## 10. Modifiche

Se cambiamo questa informativa aggiorniamo la data in cima. Se il cambiamento è importante (per
esempio nuovi dati raccolti, profili visibili ad altri utenti, un nuovo fornitore), ti avvisiamo
nell'app o per email prima che entri in vigore.
