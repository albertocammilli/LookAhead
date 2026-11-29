//! I testi dell'interfaccia nativa, in italiano e in inglese: le stesse frasi dell'app Python
//! (`tr(...)` nei file di `cstimerpro/ui`, traduzioni da `en.json`), così le due app dicono le
//! stesse cose con le stesse parole.

use la_core::model::Lang;
use slint::ComponentHandle;

use crate::{AppWindow, Parole, Profilo, Testi};

/// Una frase nelle due lingue.
pub fn t(lang: Lang, it: &str, en: &str) -> String {
    if lang == Lang::It { it.to_owned() } else { en.to_owned() }
}

pub fn applica(ui: &AppWindow, lang: Lang) {
    let g = ui.global::<Testi>();
    let s = |it: &str, en: &str| -> slint::SharedString { t(lang, it, en).into() };
    g.set_evento(s("EVENTO", "EVENT"));
    g.set_sessione(s("SESSIONE", "SESSION"));
    g.set_tempi(s("TEMPI", "TIMES"));
    g.set_statistiche(s("STATISTICHE", "STATISTICS"));
    g.set_statistiche_scheda(s("Statistiche", "Statistics"));
    g.set_tempi_scheda(s("Tempi", "Times"));
    g.set_spazio_scheda(s("Il tuo spazio", "Your space"));
    g.set_tuo_spazio(s("IL TUO SPAZIO", "YOUR SPACE"));
    g.set_personalizza(s("Personalizza", "Customise"));
    g.set_carta_streak(s("STREAK", "STREAK"));
    g.set_carta_solito(s("RISPETTO AL SOLITO", "COMPARED WITH USUAL"));
    g.set_carta_attivita(s("ATTIVITÀ", "ACTIVITY"));
    g.set_carta_obiettivi(s("OBIETTIVI", "GOALS"));
    g.set_gestisci_obiettivi(s("Gestisci", "Manage"));
    g.set_solve_scheda(s("Solve", "Solve"));
    g.set_attuale(s("attuale", "current"));
    g.set_migliore(s("migliore", "best"));
    g.set_colonna_tempo(s("tempo", "time"));
    g.set_andamento(s("ANDAMENTO", "TRENDS"));
    g.set_nessuna_solve(s("NESSUNA SOLVE", "NO SOLVES"));
    g.set_nessun_tempo(s("Nessun tempo in questa sessione", "No times in this session"));
    g.set_nessun_tempo_ancora(s("Ancora nessun tempo in questa sessione", "No times in this session yet"));
    g.set_come_partire(s(
        "Tieni premuta la barra spaziatrice, rilascia e risolvi: la prima solve comparirà qui.",
        "Hold the spacebar, release and solve: your first solve will show up here.",
    ));
    g.set_come_scrivere(s(
        "Invio per registrare · 1234 = 12.34 · '+' finale = +2 già compreso · 'dnf' = DNF",
        "Enter to record · 1234 = 12.34 · trailing '+' = +2 included · 'dnf' = DNF",
    ));
    g.set_nessun_risultato(s("Nessun tempo trovato", "No times found"));
    g.set_data_ora(s("DATA E ORA", "DATE AND TIME"));
    g.set_commento_titolo(s("COMMENTO", "COMMENT"));
    g.set_ricostruzione(s("RICOSTRUZIONE", "RECONSTRUCTION"));
    g.set_riproduci(s("Riproduci", "Play"));
    g.set_commento(s("Aggiungi un commento...", "Add a comment..."));
    g.set_ricostruzione_segnaposto(s(
        "Le mosse della solve, una riga per fase: \"R U R' U' // F2L 1\"",
        "Solve moves, one line per phase: \"R U R' U' // F2L 1\"",
    ));
    g.set_mosse(s("mosse (STM)", "moves (STM)"));
    g.set_non_risolve(s("non risolve lo scramble", "does not solve the scramble"));
    g.set_gara(s("Gara", "Competition"));
    g.set_trainer(s("Algorithm trainer", "Algorithm trainer"));
    g.set_cerca(s("Cerca: pb, pb2, *, <12, dnf...", "Search: pb, pb2, *, <12, dnf..."));
    g.set_tempo_non_valido(s("Tempo non valido", "Invalid time"));
    g.set_attesa_scramble(s("Generazione scramble...", "Generating scramble..."));
    g.set_scramble_prima(s("Scramble precedente (Ctrl+←)", "Previous scramble (Ctrl+←)"));
    g.set_scramble_dopo(s("Nuovo scramble (Ctrl+→)", "New scramble (Ctrl+→)"));
    g.set_copia_scramble(s("Copia scramble", "Copy scramble"));
    g.set_elimina(s("Elimina questa solve (Ctrl+Canc; Ctrl+Z la rimette)", "Delete this solve (Ctrl+Delete; Ctrl+Z restores it)"));
    g.set_profilo(s(
        "Profilo: riepilogo, record, andamento, confronti tra periodi, attività (Ctrl+P; Ctrl+D apre il riepilogo)",
        "Profile: summary, records, trends, period comparisons and activity (Ctrl+P; Ctrl+D opens summary)",
    ));
    g.set_impostazioni(s("Impostazioni (Ctrl+,)", "Settings (Ctrl+,)"));
    g.set_azioni_sessione(s("Gestisci sessioni", "Manage sessions"));
    g.set_concentrazione(s("Modalità concentrazione: solo scramble e tempo (F)", "Focus mode: only scramble and time (F)"));
    g.set_dnf_senza_tempo(s(
        "Registra un DNF senza tempo su questo scramble (per esempio se il timer non è partito)",
        "Record a DNF with no time for this scramble (for example if the timer did not start)",
    ));
    g.set_schermo_intero(s(
        "Schermo intero: medie ao5-ao100, statistiche e confronto tra sessioni (anche doppio clic sul grafico, Ctrl+G)",
        "Full screen: ao5-ao100 averages, statistics and session comparisons (also double-click the chart, Ctrl+G)",
    ));
    g.set_chiudi(s("Annulla", "Cancel"));
    g.set_togli_record(s("Chiudi l'avviso", "Dismiss"));
    g.set_vista_2d(s("2D", "2D"));
    g.set_vista_3d(s("3D", "3D"));
}

/// Classifica dei record: "PB", "PB2"...
pub fn posto(n: u32) -> String {
    if n == 1 { "PB".to_owned() } else { format!("PB{n}") }
}

/// La media sopra le statistiche: "media 12.34", con i DNF se ce ne sono.
pub fn media(lang: Lang, media: &str, dnf: usize) -> String {
    let testo = match lang {
        Lang::It => format!("media {media}"),
        _ => format!("mean {media}"),
    };
    if dnf > 0 { format!("{testo}  ·  {dnf} DNF") } else { testo }
}

/// Sopra la lista: "5 solve  ·  1 min 02 s", oppure "3 di 5" con la ricerca.
pub fn conto(lang: Lang, totale: usize, trovate: Option<usize>, span: &str) -> String {
    if let Some(n) = trovate {
        return match lang {
            Lang::It => format!("{n} di {totale}"),
            _ => format!("{n} of {totale}"),
        };
    }
    let solve = match (lang, totale) {
        (_, 1) => "1 solve".to_owned(),
        (Lang::It, n) => format!("{n} solve"),
        (_, n) => format!("{n} solves"),
    };
    if totale > 0 { format!("{solve}  ·  {span}") } else { solve }
}

/// Le etichette fisse del Profilo della persona (solo della nativa): globale `Profilo`.
pub fn profilo(ui: &AppWindow, lang: Lang) {
    let g = ui.global::<Profilo>();
    let s = |it: &str, en: &str| -> slint::SharedString { t(lang, it, en).into() };
    g.set_t_titolo(s("Profilo", "Profile"));
    g.set_t_torna(s("Torna al timer (Esc)", "Back to the timer (Esc)"));
    g.set_t_esporta(s("Esporta", "Export"));
    g.set_t_dal(s("CUBA DAL", "CUBING SINCE"));
    g.set_t_solve(s("SOLVE TOTALI", "TOTAL SOLVES"));
    g.set_t_senza(s("senza algoritmi", "no algs"));
    g.set_t_tempo(s("TEMPO DI CUBO", "CUBING TIME"));
    g.set_t_con(s("con gli algoritmi", "with algs"));
    g.set_t_principale(s("EVENTO PRINCIPALE", "MAIN EVENT"));
    g.set_t_principale_titolo(s("Evento principale", "Main event"));
    g.set_t_cubo_tuo(s("Il tuo cubo, per esempio GAN 14", "Your cube, e.g. GAN 14"));
    g.set_t_auto(s("il più usato", "most played"));
    g.set_t_wca(s("Profilo WCA", "WCA profile"));
    g.set_t_wca_collega(s("Collega il profilo WCA", "Link your WCA profile"));
    g.set_t_attivita(s("ATTIVITÀ", "ACTIVITY"));
    g.set_t_serie(s("SERIE", "STREAK"));
    g.set_t_piu_lunga(s("SERIE PIÙ LUNGA", "LONGEST STREAK"));
    g.set_t_obiettivi(s("ULTIMI OBIETTIVI RAGGIUNTI", "LAST GOALS COMPLETED"));
    g.set_t_nuovo_obiettivo(s("Crea un nuovo obiettivo", "Create a new goal"));
    g.set_t_gestisci(s("Gestisci gli obiettivi", "Manage goals"));
    g.set_t_alg(s("ALGORITMI", "ALGORITHMS"));
    g.set_t_alg_aggiungi(s("Aggiungi un set", "Add a set"));
    g.set_t_record_aggiungi(s("Aggiungi un record", "Add a record"));
    g.set_t_modifica(s("Modifica", "Edit"));
    g.set_t_evento(s("Evento", "Event"));
    g.set_t_statistica(s("Statistica", "Statistic"));
    g.set_t_cubo(s("Cubo", "Cube"));
    g.set_t_cubo_aiuto(s("Il cubo usato, per esempio GAN 14", "The cube you used, e.g. GAN 14"));
    g.set_t_togli(s("Togli", "Remove"));
    g.set_t_piu_usati(s("Torna ai più usati", "Back to most played"));
    g.set_t_salva(s("Salva", "Save"));
    g.set_t_nome(s("Nome", "Name"));
    g.set_t_nome_vuoto(s("Il tuo nome", "Your name"));
    g.set_t_bio(s("Presentazione", "Bio"));
    g.set_t_bio_aiuto(s("Due parole su di te", "A few words about you"));
    g.set_t_wca_aiuto(s("2019ROSS01 o l'indirizzo della pagina", "2019ROSS01 or the page address"));
    g.set_t_alg_titolo(s("Set di algoritmi", "Algorithm sets"));
}

/// I testi della schermata principale copiata dall'app Tauri (`lib/i18n.ts`): globale `Parole`.
pub fn casa(ui: &AppWindow, lang: Lang) {
    let g = ui.global::<Parole>();
    let s = |it: &str, en: &str| -> slint::SharedString { t(lang, it, en).into() };
    g.set_tempi(s("Tempi", "Times"));
    g.set_solve(s("Solve", "Solve"));
    g.set_statistiche(s("Statistiche", "Statistics"));
    g.set_spazio(s("Il tuo spazio", "Your space"));
    g.set_profilo(s("Profilo", "Profile"));
    g.set_impostazioni(s("Impostazioni", "Settings"));
    g.set_evento(s("Evento", "Event"));
    g.set_sessione(s("Sessione", "Session"));
    g.set_azioni_sessione(s("Azioni sulla sessione", "Session actions"));
    g.set_timer(s("Timer", "Timer"));
    g.set_manuale(s("Manuale", "Manual"));
    g.set_gara(s("Gara", "Competition"));
    g.set_trainer(s("Trainer", "Trainer"));
    g.set_attuale(s("Attuale", "Current"));
    g.set_migliore(s("Migliore", "Best"));
    g.set_aggiungi_media(s("Aggiungi una media", "Add an average"));
    g.set_togli_media(s("Togli dalla tabella", "Remove from the table"));
    g.set_annulla(s("Annulla l'eliminazione", "Undo the deletion"));
    g.set_ripeti(s("Ripeti l'eliminazione", "Redo the deletion"));
    g.set_cerca(s("Cerca nella lista", "Search the list"));
    g.set_nessuna_trovata(s("Nessuna solve trovata", "No solves found"));
    g.set_aiuto_ricerca(s(
        "Cerca: <12, 10-12, dnf, +2, oggi, 21/09, parole del commento",
        "Search: <12, 10-12, dnf, +2, today, 21/09, words in the comment",
    ));
    g.set_togli_ricerca(s("Togli la ricerca", "Clear the search"));
    g.set_colonna_tempo(s("tempo", "time"));
    g.set_colonna_mosse(s("mosse", "moves"));
    g.set_salva(s("Salva", "Save"));
    g.set_fmc_segnaposto(s("Scrivi la soluzione (es. R U' F2 … // F2L)", "Write your solution (e.g. R U' F2 … // F2L)"));
    g.set_fmc_aiuto(s("OBTM · max 80 mosse", "OBTM · max 80 moves"));
    g.set_fmc_come_fare(s(
        "Scrivi la soluzione completa qui sopra e premi Salva (Ctrl+Invio).",
        "Write your full solution above and press Save (Ctrl+Enter).",
    ));
    g.set_fmc_orologio_avvia(s("Avvia o metti in pausa il conto alla rovescia di 60 minuti", "Start or pause the 60-minute countdown"));
    g.set_fmc_orologio_azzera(s("Riporta il conto alla rovescia a 60:00", "Reset the countdown to 60:00"));
    g.set_nessuna_solve(s("Ancora nessuna solve", "No solves yet"));
    g.set_come_partire(s(
        "Tieni premuta la barra spaziatrice, poi rilasciala per partire.",
        "Hold the space bar, then release it to start.",
    ));
    g.set_come_scrivere(s("Scrivi il tempo e premi Invio (1234 = 12.34)", "Type the time and press Enter (1234 = 12.34)"));
    g.set_andamento(s("Andamento", "Trend"));
    g.set_ultime(s("ultime 100", "last 100"));
    g.set_ingrandisci(s("Ingrandisci", "Enlarge"));
    g.set_grafico_vuoto(s("Servono almeno due solve per disegnare il grafico.", "At least two solves are needed to draw the chart."));
    g.set_ultima_solve(s("Ultima solve", "Latest solve"));
    g.set_torna_ultima(s("Torna all'ultima solve", "Back to the latest solve"));
    g.set_elimina(s("Elimina", "Delete"));
    g.set_copia_scramble(s("Copia lo scramble", "Copy the scramble"));
    g.set_commento(s("Aggiungi un commento…", "Add a comment…"));
    g.set_ricostruzione(s("Ricostruzione", "Reconstruction"));
    g.set_aggiungi_ricostruzione(s("Aggiungi la ricostruzione", "Add the reconstruction"));
    g.set_aiuto_ricostruzione(s(
        "Le mosse della solve, una riga per fase: R U R' U' // F2L 1",
        "The moves of the solve, one line per step: R U R' U' // F2L 1",
    ));
    g.set_riproduci(s("Riproduci", "Replay"));
    g.set_scramble_prima(s("Scramble precedente", "Previous scramble"));
    g.set_scramble_dopo(s("Prossimo scramble", "Next scramble"));
    g.set_concentrazione(s(
        "Modalità concentrazione: solo scramble e tempo (tasto F)",
        "Focus mode: only scramble and time (F key)",
    ));
    g.set_dnf_senza_tempo(s(
        "Registra un DNF su questo scramble: per quando il timer non è partito",
        "Record a DNF on this scramble: for when the timer did not start",
    ));
    g.set_attesa_scramble(s("Generazione scramble…", "Generating scramble…"));
    g.set_tempo_non_valido(s("Tempo non valido", "Invalid time"));
    g.set_mostra_2d(s("Mostra il disegno piano", "Show the flat drawing"));
    g.set_mostra_3d(s("Mostra in 3D", "Show in 3D"));
    g.set_togli_avviso(s("Chiudi l'avviso", "Dismiss"));
    g.set_solito(s("Rispetto al solito", "Compared with usual"));
    g.set_attivita(s("Attività", "Activity"));
    g.set_obiettivi(s("Obiettivi", "Goals"));
    g.set_gestisci(s("Gestisci", "Manage"));
    g.set_record(s("Record", "Records"));
    g.set_attuale_min(s("attuale", "current"));
    g.set_migliore_min(s("migliore", "best"));
    g.set_scrivi_scramble(s("Scrivi uno scramble", "Enter a scramble"));
    g.set_cambia_sessione(s("Cambia sessione", "Change session"));
    g.set_copia(s("Copia", "Copy"));
    g.set_chiudi(s("Chiudi", "Close"));
    g.set_deviazione(s("Deviazione", "Deviation"));
    g.set_peggiore(s("Peggiore", "Worst"));
    g.set_apri_solve(s("Apri la solve", "Open the solve"));
    g.set_personalizza(s("Personalizza", "Customise"));
    g.set_giorni(s("giorni", "days"));
    g.set_fatto(s("Fatto", "Done"));
}

/// Il nome di una statistica nella tabella dell'app Tauri (`kindLabel`): "Singolo", poi `mo3`...
pub fn tipo(lang: Lang, kind: &str) -> String {
    match kind {
        "single" => t(lang, "Singolo", "Single"),
        _ => kind.to_owned(),
    }
}

/// La classifica accanto al tempo del dettaglio: "PB4" per il singolo, "PB2 ao5" per le medie;
/// "sess. PB4" se è un record della sola sessione (uguale nelle due lingue).
pub fn pastiglia(posto_: u32, kind: &str, sessione: bool) -> String {
    let posto_ = if sessione { format!("sess. {}", posto(posto_)) } else { posto(posto_) };
    if kind == "single" { posto_ } else { format!("{posto_} {kind}") }
}

/// "Tempo del timer 12.34" (`rawTime`).
pub fn tempo_del_timer(lang: Lang, grezzo: &str) -> String {
    format!("{} {grezzo}", t(lang, "Tempo del timer", "Timer time"))
}

/// Il riepilogo sopra la lista: "5/6 · media 12.34".
/// "3.309 / 3.364" (in inglese "3,309 / 3,364"): solve riuscite e totali.
pub fn riepilogo(lang: Lang, risolte: usize, totale: usize) -> String {
    format!("{} / {}", migliaia(lang, risolte), migliaia(lang, totale))
}

/// "media 18.83", il suggerimento del riepilogo.
pub fn media_breve(lang: Lang, media: &str) -> String {
    format!("{} {media}", t(lang, "media", "mean"))
}

/// Le fonti che ha solo la nativa, dopo quelle comuni (`aboutSources`) in Impostazioni →
/// Informazioni: le icone WCA del Profilo (licenza MIT, l'avviso va tenuto con l'app).
pub fn fonti_nativa(lang: Lang) -> String {
    t(
        lang,
        "Le icone WCA degli eventi vengono da cubing/icons di Devin Corr-Robinett (licenza MIT).",
        "The WCA event icons come from cubing/icons by Devin Corr-Robinett (MIT licence).",
    )
}

/// Un numero con il separatore delle migliaia della lingua.
pub fn migliaia(lang: Lang, n: usize) -> String {
    let cifre = n.to_string();
    let sep = if lang == Lang::It { '.' } else { ',' };
    let mut testo = String::new();
    for (i, c) in cifre.chars().enumerate() {
        if i > 0 && (cifre.len() - i) % 3 == 0 {
            testo.push(sep);
        }
        testo.push(c);
    }
    testo
}

/// "3 di 5" durante la ricerca (`found`).
pub fn trovate(lang: Lang, n: usize, totale: usize) -> String {
    format!("{n} {} {totale}", t(lang, "di", "of"))
}

/// Data e ora come `dateText` dell'app Tauri: "21/09/2026, 18:05".
pub fn data_breve(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms).single().map_or_else(String::new, |d| d.format("%d/%m/%Y, %H:%M").to_string())
}

/// Titolo del dettaglio (`latestSolve` / `solve` e il numero).
pub fn titolo_solve(lang: Lang, scelta: bool) -> String {
    if scelta { "Solve".to_owned() } else { t(lang, "Ultima solve", "Latest solve") }
}

/// La riga della ricostruzione: "42 mosse · 3.10 al secondo · ".
pub fn ricostruzione_info(lang: Lang, mosse: usize, tps: &str) -> String {
    let mut testo = format!("{mosse} {}", t(lang, "mosse", "moves"));
    if !tps.is_empty() {
        testo += &format!(" · {tps} {}", t(lang, "al secondo", "per second"));
    }
    testo
}

pub fn ricostruzione_esito(lang: Lang, risolve: bool) -> String {
    if risolve { t(lang, "risolve lo scramble", "solves the scramble") } else { t(lang, "non risolve lo scramble", "does not solve the scramble") }
}

/// Timer / Manuale, per la scelta del metodo.
pub fn metodo(lang: Lang, manuale: bool) -> String {
    if manuale { t(lang, "Manuale", "Manual") } else { t(lang, "Timer", "Timer") }
}

pub fn non_wca(lang: Lang) -> String {
    t(lang, "Non WCA events", "Non WCA events")
}

/// La riga sotto le medie (`_update_status_line`): come partire, l'ispezione, come fermare.
/// `stato`: "idle", "inspect"..., "running".
pub fn riga_stato(lang: Lang, stato: &str, manuale: bool, stackmat: Option<&str>, ispezione: bool, pressione: f64, qualsiasi: bool) -> String {
    let ispezione_in_corso = stato.starts_with("inspect");
    if let Some(s) = stackmat {
        return format!("Stackmat: {s}");
    }
    if manuale && ispezione && stato == "idle" {
        return t(lang, "SPAZIO per l'ispezione, SPAZIO di nuovo quando parti, poi scrivi il tempo", "SPACE to inspect, SPACE again to start, then enter your time");
    }
    if !manuale && stato == "idle" {
        return if ispezione {
            t(lang, "SPAZIO per iniziare l'ispezione", "SPACE to start inspection")
        } else if pressione > 0.0 {
            let s = format!("{pressione}");
            match lang {
                Lang::It => format!("Tieni premuto SPAZIO finché il tempo diventa verde ({s} s), poi rilascia"),
                _ => format!("Hold SPACE until the timer turns green ({s} s), then release"),
            }
        } else {
            t(lang, "Premi e rilascia SPAZIO per partire", "Press and release SPACE to start")
        };
    }
    if ispezione_in_corso {
        return if manuale {
            t(lang, "Ispezione: SPAZIO quando parti  ·  Esc annulla", "Inspection: SPACE to start  ·  Esc to cancel")
        } else {
            t(lang, "Ispezione: tieni premuto SPAZIO e rilascia per partire  ·  Esc annulla", "Inspection: hold and release SPACE to start  ·  Esc to cancel")
        };
    }
    if stato == "running" && !manuale {
        let tasto = if qualsiasi { t(lang, "un tasto qualsiasi", "any key") } else { t(lang, "SPAZIO", "SPACE") };
        return match lang {
            Lang::It => format!("Premi {tasto} per fermare"),
            _ => format!("Press {tasto} to stop"),
        };
    }
    String::new()
}

/// Le frasi che Rust mette negli avvisi e nelle domande.
pub struct Frasi(pub Lang);

impl Frasi {
    fn t(&self, it: &str, en: &str) -> String {
        t(self.0, it, en)
    }

    pub fn rinomina(&self) -> String {
        self.t("Rinomina", "Rename")
    }
    pub fn rinomina_sessione(&self) -> String {
        self.t("Rinomina sessione", "Rename session")
    }
    pub fn elimina_sessione(&self) -> String {
        self.t("Elimina sessione", "Delete session")
    }
    pub fn elimina_sessione_chiedi(&self, nome: &str, solve: usize) -> String {
        match self.0 {
            Lang::It => format!("Eliminare la sessione “{nome}” con le sue {solve} solve?"),
            _ => format!("Delete the session “{nome}” with its {solve} solves?"),
        }
    }
    pub fn elimina(&self) -> String {
        self.t("Elimina", "Delete")
    }
    pub fn annulla(&self) -> String {
        self.t("Annulla", "Cancel")
    }
    pub fn annulla_breve(&self) -> String {
        self.t("Annulla", "Undo")
    }
    pub fn copiato(&self) -> String {
        self.t("Copiato", "Copied")
    }
    pub fn non_ancora(&self) -> String {
        self.t("Non ancora disponibile nell'app nativa", "Not available in the native app yet")
    }
    pub fn solve_eliminata(&self, tempo: &str) -> String {
        match self.0 {
            Lang::It => format!("Solve {tempo} eliminata"),
            _ => format!("Solve {tempo} deleted"),
        }
    }
    pub fn concentrazione_attiva(&self) -> String {
        self.t("Modalità concentrazione · F o il pulsante in alto per uscire", "Focus mode · F or the button at the top to leave")
    }
    pub fn stackmat_vivo(&self, vivo: bool) -> String {
        if vivo {
            self.t("Stackmat collegato: i tempi arrivano dal timer", "Stackmat connected: times come from the timer")
        } else {
            self.t("Stackmat scollegato: di nuovo la barra spaziatrice", "Stackmat disconnected: back to the space bar")
        }
    }
    pub fn stackmat_perso(&self) -> String {
        self.t("Segnale dello Stackmat perso: solve annullata", "Stackmat signal lost: solve cancelled")
    }
    pub fn stackmat_rifiutato(&self, tempo: &str) -> String {
        match self.0 {
            Lang::It => format!("Tempo dello Stackmat non registrato ({tempo})"),
            _ => format!("Stackmat time not recorded ({tempo})"),
        }
    }
    pub fn secondi(&self, n: u8) -> String {
        match self.0 {
            Lang::It => format!("{n} secondi!"),
            _ => format!("{n} seconds!"),
        }
    }
    /// Lo stato dell'ascolto (suggerimento del pallino e riga di stato).
    pub fn ascolto(&self, codice: &str, dettaglio: &str) -> Option<String> {
        Some(match (codice, self.0) {
            ("ok", Lang::It) => format!("Timer collegato su “{dettaglio}”"),
            ("ok", _) => format!("Timer connected on “{dettaglio}”"),
            ("error", Lang::It) => format!("Ingresso audio: {dettaglio}. Controlla i permessi di Windows (Privacy > Microfono) e il dispositivo scelto"),
            ("error", _) => format!("Audio input: {dettaglio}. Check the Windows permissions (Privacy > Microphone) and the chosen device"),
            ("nodevice", _) => self.t("Nessun dispositivo di ingresso audio", "No audio input device"),
            _ => return None,
        })
    }
}

/// A capo bilanciato dello scramble (`ScrambleText._relayout` e `_balanced`): il minimo numero
/// di righe, poi righe di lunghezza simile. Le larghezze si contano in caratteri (il carattere
/// dello scramble è a larghezza fissa); `quota` = spazio / larghezza dello scramble intero.
pub fn a_capo(testo: &str, quota: f32) -> Vec<String> {
    // scramble a righe fisse (Megaminx): le righe restano quelle
    if testo.contains('\n') {
        return testo.lines().map(str::to_string).collect();
    }
    let parole: Vec<&str> = testo.split_whitespace().collect();
    let totale = parole.join(" ").chars().count() as f32;
    if parole.is_empty() || quota >= 1.0 {
        return vec![testo.to_string()];
    }
    let spazio = quota * totale;
    let larghezza = |s: &str| s.chars().count() as f32;
    for n in 2..=parole.len() + 1 {
        let obiettivo = totale / n as f32;
        let mut righe: Vec<String> = Vec::new();
        let mut riga: Vec<&str> = Vec::new();
        for p in &parole {
            let prova = if riga.is_empty() { p.to_string() } else { format!("{} {}", riga.join(" "), p) };
            let w = larghezza(&prova);
            if !riga.is_empty() && ((w > obiettivo * 1.08 && righe.len() < n - 1) || w > spazio) {
                righe.push(riga.join(" "));
                riga = vec![p];
            } else {
                riga.push(p);
            }
        }
        if !riga.is_empty() {
            righe.push(riga.join(" "));
        }
        if righe.len() <= n && righe.iter().all(|r| larghezza(r) <= spazio) {
            return righe;
        }
    }
    vec![testo.to_string()]
}

#[cfg(test)]
mod prove {
    use super::a_capo;

    #[test]
    fn a_capo_bilanciato_come_scramble_text() {
        let s = "R U R' U' F2 D L2 B' R2 U2 F";
        // ci sta su una riga: resta com'è
        assert_eq!(a_capo(s, 1.2), vec![s.to_string()]);
        // lo spazio per poco più di metà: due righe di lunghezza simile, ognuna entro lo spazio
        let righe = a_capo(s, 0.6);
        assert_eq!(righe.len(), 2);
        let n = s.chars().count() as f32;
        assert!(righe.iter().all(|r| r.chars().count() as f32 <= 0.6 * n));
        assert_eq!(righe.join(" "), s);
        // più stretto: più righe, nessuna parola persa
        let righe = a_capo(s, 0.3);
        assert!(righe.len() >= 4);
        assert_eq!(righe.join(" "), s);
    }
}
