# Spazio personale

Il pulsante **Personalizza** in basso a destra permette di scegliere quali riquadri
mostrare e di cambiarne l'ordine con le frecce ↑ ↓. Streak e Rispetto al solito
restano affiancati (⇄ li scambia). L'area mantiene la sua altezza e distribuisce lo
spazio fra gli elementi attivi. Si possono nascondere tutti i riquadri oppure l'intera
area in **Impostazioni → Il tuo spazio**.

- **Streak:** basta una solve al giorno, in qualsiasi evento, anche DNF. Conta
  anche lo storico importato. Prima della prima solve di oggi la fiamma è grigia;
  mantiene il conteggio di ieri fino alla fine della giornata. Un giorno saltato
  interrompe la serie. I colori cambiano a 1, 3, 7, 14, 27 e 50 giorni. La prima
  solve di oggi avvia un ciclo; un clic sulla fiamma attiva lo ripete.
- **Rispetto al solito:** media di oggi confrontata con una media di riferimento,
  per l'evento corrente e tutte le sue sessioni (DNF esclusi). Il riferimento si
  sceglie con il clic destro sul riquadro o in **Impostazioni → Il tuo spazio**:
  giorno precedente con solve, ultimi 7 giorni, ultimi 30 giorni (predefinito),
  ultimi 12 mesi o sempre. Il riquadro scrive sempre con cosa sta confrontando.
- **Attività:** conteggio giornaliero di tutti gli eventi; il periodo mostrato si
  adatta allo spazio disponibile. Passare il mouse sulle celle per i dettagli.
- **Obiettivi:** testo libero oppure misurabili. Ogni obiettivo vale per tutti gli
  eventi, per un evento o per una sola sessione: il riquadro mostra quelli dell'evento
  e della sessione aperti. Il countdown usa la scadenza salvata e l'orologio corrente,
  anche dopo una chiusura dell'app. Il menu permette di scegliere quale obiettivo
  mostrare; per quelli misurabili compaiono il valore raggiunto e una barra.
  - **Record sotto un tempo** (es. "ao12 sotto 15.00"): la barra parte dal record che
    avevi quando l'hai creato e si riempie man mano che ti avvicini al tempo.
  - **Solve sotto un tempo** (es. "50 solve sotto 12.00"); senza tempo basta farle
    ("100 solve").
  - Periodo: oggi, questa settimana, questo mese oppure una durata da adesso. Contano
    solo le solve fatte dopo la creazione, nelle sessioni normali (non a fasi né di
    allenamento). Un obiettivo raggiunto si completa da solo e si festeggia nello
    stesso riquadro dei record.

In **Profilo → Modifica profilo · Obiettivi** si possono impostare nome, bio e foto,
oppure creare, modificare, completare ed eliminare obiettivi. Sono disponibili
alcune idee come punto di partenza. **Salva modifiche** conserva la scadenza;
**Ricomincia durata** fa ripartire il countdown da adesso. Gli obiettivi testuali
si completano manualmente con **Completa**.

Le notifiche dopo una solve confrontano i record scelti (singolo, mo3 e le medie
della tabella) con quelli di sempre, del giorno, della settimana e del mese nello
stesso evento, includendo le altre sessioni normali. Le medie rimangono interne alla
sessione e appartengono al periodo della loro ultima solve. Pareggi, DNF e primi
valori senza un record precedente non producono notifiche. Tipi, periodi e durata
si scelgono in **Impostazioni → Notifiche dei record** (o con un clic sul riquadro
della notifica). L'opzione **Solo i record della sessione corrente** limita i
record alla sessione aperta. **Classifica dei PB** (predefinito 5) segnala anche le
posizioni successive ("PB3 singolo!") quando ci sono almeno 4 tempi precedenti per
posizione, e mette l'etichetta PB, PB2... accanto a tempo, ao5 e ao12 nella lista
(posizione di adesso). Le sessioni a fasi hanno record solo interni; quelle di
allenamento dei casi non ne hanno.

Grafico grande e Profilo si aprono nella finestra principale oppure, a scelta, in
finestre separate ingrandite con la normale barra del titolo di Windows
(**Impostazioni → Statistiche e grafici**). **F11** passa allo schermo intero;
**Esc** torna al timer.

La rotazione 3D si regola in **Impostazioni → Anteprima e colori del puzzle**. Si
interrompe quando il cubo è nascosto o trascinato con il mouse, e mentre si tiene
premuta la barra prima della partenza. Il cubo si trascina liberamente in ogni
direzione, anche oltre la verticale; doppio clic per tornare alla vista iniziale;
le frecce ← → ↑ ↓ portano davanti la faccia successiva.

Profilo e obiettivi sono salvati in `%APPDATA%\CsTimerPro\personal.json`; la foto
viene copiata in `avatar.png`. Se `personal.json` è rovinato l'app parte lo stesso
e il file viene lasciato da parte come `personal.json.rovinato`. L'animazione della
fiamma è inclusa localmente come sprite a 30 fps, ricavato dal ciclo originale di tre
secondi: non richiede connessione o nuove librerie durante l'uso dell'app.
