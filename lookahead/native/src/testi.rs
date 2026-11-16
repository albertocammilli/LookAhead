//! I testi dell'interfaccia nativa, in italiano e in inglese: gli stessi di `app/src/lib/i18n.ts`
//! (stesse frasi), finché le schermate non passano tutte qui.

use la_core::model::Lang;
use slint::ComponentHandle;

use crate::{AppWindow, Testi};

pub fn applica(ui: &AppWindow, lang: Lang) {
    let t = ui.global::<Testi>();
    let it = lang == Lang::It;
    let s = |a: &str, b: &str| -> slint::SharedString { if it { a.into() } else { b.into() } };
    t.set_statistiche(s("Statistiche", "Statistics"));
    t.set_attuale(s("Attuale", "Current"));
    t.set_migliore(s("Migliore", "Best"));
    t.set_tempi(s("Tempi", "Times"));
    t.set_colonna_tempo(s("tempo", "time"));
    t.set_nessuna_solve(s("Ancora nessuna solve", "No solves yet"));
    t.set_come_partire(s("Tieni premuta la barra spaziatrice, poi rilasciala per partire.", "Hold the space bar, then release it to start."));
    t.set_attesa_scramble(s("Generazione scramble…", "Generating scramble…"));
    t.set_scramble_prima(s("Scramble precedente", "Previous scramble"));
    t.set_scramble_dopo(s("Prossimo scramble", "Next scramble"));
    t.set_tempo_timer(s("Tempo del timer", "Timer time"));
    t.set_solve(s("Solve", "Solve"));
    t.set_elimina(s("Elimina", "Delete"));
    t.set_annulla(s("Annulla l'eliminazione", "Undo delete"));
    t.set_ripeti(s("Ripeti l'eliminazione", "Redo delete"));
    t.set_scegli_solve(s("Scegli una solve dalla lista per vederne i dettagli.", "Pick a solve from the list to see its details."));
    t.set_non_wca(s("Non WCA", "Non WCA"));
    t.set_evento(s("Evento", "Event"));
}

/// Il nome di una statistica nella tabella: "Singolo", poi `mo3`, `ao5`...
pub fn statistica(lang: Lang, kind: &str) -> String {
    match (kind, lang) {
        ("single", Lang::It) => "Singolo".to_owned(),
        ("single", _) => "Single".to_owned(),
        _ => kind.to_owned(),
    }
}

/// Il riepilogo sopra la lista: solve valide su tutte, e la media.
pub fn riepilogo(lang: Lang, risolte: usize, totale: usize, media: &str) -> String {
    match lang {
        Lang::It => format!("{risolte}/{totale} · media {media}"),
        _ => format!("{risolte}/{totale} · mean {media}"),
    }
}
