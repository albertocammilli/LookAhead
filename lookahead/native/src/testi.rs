//! I testi dell'interfaccia nativa, in italiano e in inglese: le stesse frasi dell'app Python
//! (`tr(...)` nei file di `cstimerpro/ui`, traduzioni da `en.json`), così le due app dicono le
//! stesse cose con le stesse parole.

use la_core::model::Lang;
use slint::ComponentHandle;

use crate::{AppWindow, Testi};

/// Una frase nelle due lingue.
fn t(lang: Lang, it: &str, en: &str) -> String {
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

/// Il nome di una statistica nella tabella: "singolo", poi `mo3`, `ao5`...
pub fn statistica(lang: Lang, kind: &str) -> String {
    match kind {
        "single" => t(lang, "singolo", "single"),
        _ => kind.to_owned(),
    }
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

/// Titolo del dettaglio: "ULTIMA SOLVE  ·  #5" o "SOLVE #3".
pub fn titolo_dettaglio(lang: Lang, n: usize, ultima: bool) -> String {
    match (ultima, lang) {
        (true, Lang::It) => format!("ULTIMA SOLVE  ·  #{n}"),
        (true, _) => format!("LATEST SOLVE  ·  #{n}"),
        (false, _) => format!("SOLVE #{n}"),
    }
}

pub fn nessuna_solve(lang: Lang) -> String {
    t(lang, "NESSUNA SOLVE", "NO SOLVES")
}

pub fn nessun_tempo_ancora(lang: Lang) -> String {
    t(lang, "Ancora nessun tempo in questa sessione", "No times in this session yet")
}

/// Sotto il tempo del dettaglio: il tempo del timer e la penalità.
pub fn grezzo(lang: Lang, grezzo: &str, pen: i64) -> String {
    if grezzo.is_empty() {
        return t(lang, "DNF senza tempo", "DNF with no time");
    }
    let penalita = match pen {
        2000 => t(lang, "penalità +2", "+2 penalty"),
        -1 => "DNF".to_owned(),
        _ => t(lang, "nessuna penalità", "no penalty"),
    };
    match lang {
        Lang::It => format!("tempo del timer {grezzo}  ·  {penalita}"),
        _ => format!("timer time {grezzo}  ·  {penalita}"),
    }
}

/// Etichetta della classifica nel dettaglio: "PB4 singolo", "PB ao5".
pub fn etichetta(lang: Lang, posto_: u32, kind: &str) -> String {
    format!("{} {}", posto(posto_), statistica(lang, kind))
}

pub fn nessuno_scramble(lang: Lang) -> String {
    t(lang, "(nessuno scramble)", "(no scramble)")
}

pub fn riga(lang: Lang) -> String {
    t(lang, "riga", "line")
}

/// Data e ora come `QLocale::toString(dt, "dddd d MMMM yyyy, HH:mm:ss")`.
pub fn data_lunga(lang: Lang, ms: i64) -> String {
    use chrono::{Datelike, TimeZone, Timelike};
    let Some(d) = chrono::Local.timestamp_millis_opt(ms).single() else { return String::new() };
    const GIORNI_IT: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];
    const GIORNI_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    const MESI_IT: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
    const MESI_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (giorni, mesi) = if lang == Lang::It { (GIORNI_IT, MESI_IT) } else { (GIORNI_EN, MESI_EN) };
    format!(
        "{} {} {} {}, {:02}:{:02}:{:02}",
        giorni[d.weekday().num_days_from_monday() as usize],
        d.day(),
        mesi[d.month0() as usize],
        d.year(),
        d.hour(),
        d.minute(),
        d.second()
    )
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

    pub fn nuova_sessione(&self) -> String {
        self.t("Nuova sessione...", "New session...")
    }
    pub fn rinomina(&self) -> String {
        self.t("Rinomina", "Rename")
    }
    pub fn rinomina_menu(&self) -> String {
        self.t("Rinomina sessione...", "Rename session...")
    }
    pub fn rinomina_sessione(&self) -> String {
        self.t("Rinomina sessione", "Rename session")
    }
    pub fn elimina_sessione(&self) -> String {
        self.t("Elimina sessione", "Delete session")
    }
    pub fn gestisci(&self) -> String {
        self.t("Ordina e gestisci sessioni...", "Order and manage sessions...")
    }
    pub fn storico_gare(&self) -> String {
        self.t("Storico delle gare...", "Competition history...")
    }
    pub fn elimina_menu(&self) -> String {
        self.t("Elimina sessione...", "Delete session...")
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
