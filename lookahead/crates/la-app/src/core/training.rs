//! Algorithm trainer: i casi del set con il loro disegno, la scelta dei casi da allenare e le
//! medie per caso della sessione aperta.
//!
//! Il disegno di un caso è una riga di caratteri, uno per adesivo (`0`...`5` = colore della
//! faccia del modello, `g` = grigio, cioè "non conta per questo set"): l'interfaccia li mette
//! al loro posto. Vista dall'alto: prima gli adesivi sopra, riga per riga, poi per ogni giro
//! di lati quelli dietro, a destra, davanti e a sinistra. ZBLS e WV: le facce U, F e R.
//! Pyraminx, Megaminx e Skewb: gli adesivi di `la_puzzles::cases_geo::top_view`, che ne dà anche
//! i contorni.

use la_core::Val;
use la_core::model::{Lang, SessionKind};
use la_core::timefmt::{format_pct, format_value};
use la_puzzles::Puzzle;
use la_puzzles::cases::{self, Case, CaseSet};
use la_puzzles::cases_geo;
use la_puzzles::cubie::{CORNER_FACELET, CubieCube, EDGE_FACELET};
use la_puzzles::orientation;
use serde::Serialize;

use super::{Core, CoreResult, SessionState, db_err, now_ms};

/// Un caso nella finestra di scelta e nella tabella delle medie.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CaseItem {
    pub id: String,
    pub name: String,
    /// Nome corto, per le tabelle.
    pub label: String,
    pub alg: String,
    /// Gli adesivi del disegno (vedi il modulo).
    pub cells: String,
    pub selected: bool,
    /// Solve della sessione con questo caso, e quante sono DNF.
    pub count: usize,
    pub dnf: usize,
    /// Media (DNF esclusi) e scarto dal riferimento del set; `-` senza tempi.
    pub mean: String,
    pub delta: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CaseSub {
    /// Vuoto se il gruppo non ha sottogruppi.
    pub name: String,
    pub cases: Vec<CaseItem>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CaseGroup {
    pub name: String,
    pub subs: Vec<CaseSub>,
}

/// Il caso più veloce o più lento della sessione.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CaseExtreme {
    pub name: String,
    pub mean: String,
    pub delta: String,
}

/// Tutto quello che serve alla vista dell'allenamento.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TrainingInfo {
    pub set: String,
    pub set_name: &'static str,
    /// `top` (dall'alto), `slot` (facce U, F, R: ZBLS e WV) o il nome del modello visto dall'alto
    /// (`pyraminx`, `megaminx`, `skewb`); lato del cubo e giri di lati (0 per gli altri puzzle).
    pub view: &'static str,
    pub size: usize,
    pub rings: usize,
    /// Colori con cui si tiene il cubo, quelli possibili davanti, e le facce del cubo che
    /// colorano le facce del modello (URFDLB).
    pub top: String,
    pub front: String,
    pub fronts: Vec<&'static str>,
    pub faces: String,
    /// I colori sopra e davanti si possono scegliere: solo per i casi di un cubo.
    pub colors: bool,
    /// Come si sceglie il prossimo caso: `deck`, `random`, `real`, `adaptive`.
    pub pick: String,
    pub groups: Vec<CaseGroup>,
    pub selected: usize,
    pub total: usize,
    /// Media delle medie dei casi misurati (ogni caso pesa allo stesso modo) e quanti sono.
    pub baseline: String,
    pub measured: usize,
    pub fastest: Option<CaseExtreme>,
    pub slowest: Option<CaseExtreme>,
}

// facelet (ordine di Kociemba) dello strato sopra e dei lati, come si vedono dall'alto con il
// davanti in basso: dietro (da destra a sinistra), destra (dal davanti), davanti, sinistra;
// nell'EG anche la riga dello strato sotto
const TOP3: [usize; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 8];
const SIDES3: [usize; 12] = [47, 46, 45, 9, 10, 11, 18, 19, 20, 36, 37, 38];
const TOP2: [usize; 4] = [0, 2, 6, 8];
const SIDES2: [usize; 8] = [47, 45, 9, 11, 18, 20, 36, 38];
const SIDES2_DOWN: [usize; 8] = [53, 51, 15, 17, 24, 26, 42, 44];

/// (vista, lato, giri di lati) del disegno dei casi di un set.
pub(super) fn layout(set: CaseSet) -> (&'static str, usize, usize) {
    match set {
        CaseSet::Zbls | CaseSet::Wv => ("slot", 3, 0),
        // TCLL e LS: nel secondo giro si vede l'angolo nello slot
        CaseSet::Eg | CaseSet::Tcll | CaseSet::Ls => ("top", 2, 2),
        CaseSet::Cll => ("top", 2, 1),
        _ if !set.on_cube() => (set.puzzle().as_str(), 0, 0),
        _ => ("top", 3, 1),
    }
}

/// Il carattere di ogni facelet nel disegno: si vede solo quello che conta per il set.
fn colorizer(set: CaseSet, cc: &CubieCube) -> impl Fn(usize) -> char {
    let f = cc.to_facelets();
    let digit = move |i: usize| char::from(b'0' + f[i]);
    // per ogni facelet di angoli e spigoli: (è un angolo, pezzo che c'è)
    let mut pieces = [(false, 99u8); 54];
    for (i, facelets) in CORNER_FACELET.iter().enumerate() {
        for &facelet in facelets {
            pieces[facelet] = (true, cc.cp[i]);
        }
    }
    for (i, facelets) in EDGE_FACELET.iter().enumerate() {
        for &facelet in facelets {
            pieces[facelet] = (false, cc.ep[i]);
        }
    }
    // il posto di ogni facelet d'angolo: 5, 6 e 7 sono gli angoli già risolti sotto
    let solved_corner = |i: usize| CORNER_FACELET[5..].iter().flatten().any(|&c| c == i);
    let is_edge = |i: usize| EDGE_FACELET.iter().flatten().any(|&e| e == i);
    move |i: usize| match set {
        CaseSet::Oll => {
            if f[i] == 0 { '0' } else { 'g' }
        }
        // spigoli orientati: conta solo il giallo sopra
        CaseSet::Coll if is_edge(i) && f[i] != 0 => 'g',
        // coppia e F2L a colori, orientamento degli spigoli sopra
        CaseSet::Zbls => match pieces[i] {
            (_, piece) if piece >= 4 => digit(i),
            (true, _) => 'g',
            (false, _) if f[i] == 0 => '0',
            _ => 'g',
        },
        // la coppia a colori, orientamento dell'ultimo strato
        CaseSet::Wv => match pieces[i] {
            (_, piece) if piece >= 4 => digit(i),
            _ if f[i] == 0 => '0',
            _ => 'g',
        },
        // dello strato sotto conta solo lo slot
        CaseSet::Tcll | CaseSet::Ls if solved_corner(i) => 'g',
        _ => digit(i),
    }
}

/// Gli adesivi del disegno di un caso; vuoto se il caso non esiste.
pub fn case_cells(case: &Case) -> String {
    if let Some(stickers) = cases::case_stickers(&case.id) {
        return cases_geo::cells(case.set, stickers);
    }
    let Some(cc) = cases::case_cube(&case.id) else { return String::new() };
    let color = colorizer(case.set, &cc);
    let facelets: Vec<usize> = match case.set {
        CaseSet::Zbls | CaseSet::Wv => (0..9).chain(18..27).chain(9..18).collect(),
        CaseSet::Eg | CaseSet::Tcll | CaseSet::Ls => TOP2.iter().chain(&SIDES2).chain(&SIDES2_DOWN).copied().collect(),
        CaseSet::Cll => TOP2.iter().chain(&SIDES2).copied().collect(),
        _ => TOP3.iter().chain(&SIDES3).copied().collect(),
    };
    facelets.into_iter().map(color).collect()
}

/// Le facce del cubo (URFDLB) che colorano le facce del modello con questi colori sopra e
/// davanti; con una coppia non valida, giallo sopra e verde davanti.
pub fn face_letters(top: &str, front: &str) -> String {
    orientation::face_order(top, front).or_else(|| orientation::face_order("yellow", "green")).unwrap_or_else(|| "DLFURB".to_owned())
}

impl Core {
    fn training_set(&self) -> Option<CaseSet> {
        let session = self.session();
        (session.kind == SessionKind::Training).then(|| CaseSet::from_name(&session.training.set)).flatten()
    }

    /// Il disegno di un caso, ricordato: gli algoritmi si applicano una volta sola.
    pub(super) fn cells_of(&mut self, case: &Case) -> String {
        if let Some(cells) = self.drawings.get(&case.id) {
            return cells.clone();
        }
        let cells = case_cells(case);
        self.drawings.insert(case.id.clone(), cells.clone());
        cells
    }

    /// La vista dell'allenamento della sessione aperta; `None` se è una sessione normale.
    pub fn training_info(&mut self) -> Option<TrainingInfo> {
        let set = self.training_set()?;
        let italian = self.settings.lang() == Lang::It;
        let (millis, sep) = (self.millis(), self.sep().to_owned());
        let decimals = if self.settings.bool("pct_decimals") { 2 } else { 0 };
        let session = self.session();
        let chosen: Vec<String> = session.training.cases.clone();
        // valori di ogni caso nella sessione: (somma dei tempi, solve con un tempo, solve, DNF)
        let all = cases::cases_of(set);
        let mut per: Vec<(f64, usize, usize, usize)> = vec![(0.0, 0, 0, 0); all.len()];
        for (solve, value) in session.solves().iter().zip(session.stats().vals()) {
            let Some(at) = all.iter().position(|c| c.id == solve.case) else { continue };
            let entry = &mut per[at];
            entry.2 += 1;
            match value.ms() {
                Some(ms) => {
                    entry.0 += ms as f64;
                    entry.1 += 1;
                }
                None => entry.3 += usize::from(value.is_dnf()),
            }
        }
        let means: Vec<Option<f64>> = per.iter().map(|&(sum, timed, ..)| (timed > 0).then(|| sum / timed as f64)).collect();
        let measured: Vec<f64> = means.iter().flatten().copied().collect();
        let baseline = (!measured.is_empty()).then(|| measured.iter().sum::<f64>() / measured.len() as f64);
        let time = |mean: Option<f64>| format_value(mean.map_or(Val::NONE, |m| Val::time(m.round() as i64)), millis, &sep);
        let delta = |mean: Option<f64>| match (mean, baseline) {
            (Some(mean), Some(base)) if base > 0.0 => format_pct(Some(100.0 * (mean / base - 1.0)), true, true, decimals),
            _ => "-".to_owned(),
        };
        let extreme = |at: usize| CaseExtreme { name: all[at].name_text(italian).to_owned(), mean: time(means[at]), delta: delta(means[at]) };
        let order = |a: &usize, b: &usize| means[*a].partial_cmp(&means[*b]).expect("medie finite");
        let timed: Vec<usize> = (0..all.len()).filter(|&i| means[i].is_some()).collect();
        let (fastest, slowest) = if timed.len() > 1 {
            // a parità il primo, come `min` e `max` di Python
            (timed.iter().copied().min_by(order).map(extreme), timed.iter().rev().copied().max_by(order).map(extreme))
        } else {
            (None, None)
        };
        let (view, size, rings) = layout(set);
        let (top, front) = (self.settings.str("training_top").to_owned(), self.settings.str("training_front").to_owned());
        let pick = self.settings.str("training_pick").to_owned();

        let mut groups = Vec::new();
        for (group, group_cases) in cases::groups_of(set) {
            let mut subs = Vec::new();
            for (sub, sub_cases) in cases::subgroups_of(&group_cases) {
                let mut items = Vec::new();
                for case in sub_cases {
                    let at = all.iter().position(|c| std::ptr::eq(*c, case)).expect("caso del set");
                    items.push(CaseItem {
                        id: case.id.clone(),
                        name: case.name_text(italian).to_owned(),
                        label: case.label(italian).to_owned(),
                        alg: case.alg.clone(),
                        cells: self.cells_of(case),
                        selected: chosen.contains(&case.id),
                        count: per[at].2,
                        dnf: per[at].3,
                        mean: time(means[at]),
                        delta: delta(means[at]),
                    });
                }
                subs.push(CaseSub { name: cases::translate(sub, italian).to_owned(), cases: items });
            }
            groups.push(CaseGroup { name: cases::translate(group, italian).to_owned(), subs });
        }
        Some(TrainingInfo {
            set: set.as_str().to_owned(),
            set_name: set.name(),
            view,
            size,
            rings,
            fronts: orientation::fronts(&top),
            faces: face_letters(&top, &front),
            colors: matches!(set.puzzle(), Puzzle::Cube2 | Puzzle::Cube3),
            top,
            front,
            pick,
            selected: all.iter().filter(|c| chosen.contains(&c.id)).count(),
            total: all.len(),
            groups,
            baseline: time(baseline),
            measured: measured.len(),
            fastest,
            slowest,
        })
    }

    /// Cambia i casi da allenare nella sessione aperta (nell'ordine del set; quelli sconosciuti
    /// o di un altro set si ignorano). Almeno un caso deve restare.
    pub fn set_training_cases(&mut self, ids: &[String]) -> CoreResult<SessionState> {
        self.idle()?;
        let set = self.training_set().ok_or("non è una sessione di allenamento")?;
        let chosen: Vec<String> = cases::cases_of(set).into_iter().filter(|c| ids.contains(&c.id)).map(|c| c.id.clone()).collect();
        if chosen.is_empty() {
            return Err(self.tr("Scegli almeno un caso", "Pick at least one case").to_owned());
        }
        let sid = self.sessions.current_id();
        self.sessions.current_mut().training.cases = chosen;
        let position = self.sessions.all().iter().position(|s| s.id == sid).unwrap_or(0);
        self.db.save_session(self.sessions.current(), position, now_ms()).map_err(db_err)?;
        // il caso mostrato potrebbe non essere più tra quelli scelti: si riparte
        self.reset_scrambles();
        self.refresh_idle_text();
        self.timer.take_events();
        Ok(self.session_state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(id: &str) -> String {
        case_cells(cases::find_case(id).expect("caso"))
    }

    #[test]
    fn disegni_dei_casi() {
        // PLL: lo strato sopra è tutto del colore sopra, i lati no
        let ua = cells("pll_Ua");
        assert_eq!(ua.len(), 9 + 12);
        assert_eq!(&ua[..9], "000000000");
        assert!(ua[9..].chars().all(|c| ('1'..='5').contains(&c)) && ua[9..].chars().any(|c| c != ua.as_bytes()[9] as char));
        // OLL: solo il colore sopra o grigio, e mai tutto risolto sopra
        for case in cases::cases_of(CaseSet::Oll) {
            let cells = case_cells(case);
            assert_eq!(cells.len(), 21, "{}", case.id);
            assert!(cells.chars().all(|c| c == '0' || c == 'g'), "{}", case.id);
            assert_eq!(cells.matches('0').count(), 9, "{}: nove adesivi del colore sopra", case.id);
            assert!(&cells[..9] != "000000000", "{}", case.id);
        }
        // 2x2: quattro adesivi sopra e un giro di lati; l'EG ne ha due
        assert_eq!(cells(&cases::cases_of(CaseSet::Cll)[0].id).len(), 4 + 8);
        assert_eq!(cells(&cases::cases_of(CaseSet::Eg)[0].id).len(), 4 + 16);
        // ZBLS: tre facce
        assert_eq!(cells(&cases::cases_of(CaseSet::Zbls)[0].id).len(), 27);
        // WV: la coppia a colori, gli angoli sopra solo orientati
        let wv = cells("wv_3");
        assert_eq!((wv.len(), &wv[6..8], wv.contains('g')), (27, "22", true), "{wv}");
        // TCLL e LS: sopra a colori, sotto si vede solo lo slot (davanti a destra)
        for set in [CaseSet::Tcll, CaseSet::Ls] {
            for case in cases::cases_of(set) {
                let c = case_cells(case);
                assert_eq!(c.len(), 4 + 16, "{}", case.id);
                assert!(!c[..12].contains('g') && c[12..].matches('g').count() == 6, "{}: {c}", case.id);
                assert!(&c[14..15] != "g" && &c[17..18] != "g", "{}: {c}", case.id);
            }
        }
        // gli altri puzzle: gli adesivi che si vedono dall'alto
        for (id, n) in [("l4e_1", 27), ("moll_1", 26), ("mpll_1", 26), ("ns_pi_1", 17)] {
            assert_eq!(cells(id).len(), n, "{id}");
        }
        // nei set nuovi ogni caso ha un disegno diverso
        for set in [CaseSet::Wv, CaseSet::Tcll, CaseSet::Ls] {
            let all: std::collections::BTreeSet<String> = cases::cases_of(set).into_iter().map(case_cells).collect();
            assert_eq!(all.len(), cases::cases_of(set).len(), "{set:?}");
        }
        // ogni caso di ogni set ha un disegno
        assert!(cases::all_cases().iter().all(|c| !case_cells(c).is_empty()));
    }

    #[test]
    fn colori_delle_facce() {
        // giallo sopra e verde davanti: sopra c'è la faccia D del cubo, davanti la F
        let faces = face_letters("yellow", "green");
        assert_eq!((faces.len(), &faces[..1], &faces[2..3]), (6, "D", "F"));
        assert_eq!(&face_letters("white", "green")[..1], "U");
        // coppia impossibile: si torna al predefinito
        assert_eq!(face_letters("white", "yellow"), faces);
        assert_eq!(face_letters("boh", "green"), faces);
        assert_eq!(faces, "DLFURB");
    }

    #[test]
    fn orientamento_predefinito_e_personalizzabile() {
        let mut core = Core::with_db(la_store::db::Db::open_in_memory().unwrap(), None).unwrap();
        let state = core.open_training("pll").unwrap();
        let info = core.training_info().expect("trainer attivo");
        assert_eq!((info.top.as_str(), info.front.as_str(), info.faces.as_str()), ("yellow", "green", "DLFURB"));
        assert_eq!(state.scramble.faces, "DLFURB");
        // personalizzabile su qualunque orientamento valido
        let (_, next) = core.set_setting("training_top", serde_json::json!("white")).unwrap();
        let next = next.expect("stato aggiornato");
        assert_eq!(next.scramble.faces, "URFDLB");
        let info = core.training_info().unwrap();
        assert_eq!((info.top.as_str(), info.front.as_str(), info.faces.as_str()), ("white", "green", "URFDLB"));
        let (_, next) = core.set_setting("training_front", serde_json::json!("red")).unwrap();
        let info = core.training_info().unwrap();
        assert_eq!((info.top.as_str(), info.front.as_str()), ("white", "red"));
        assert_eq!(next.unwrap().scramble.faces, info.faces);
    }

    #[test]
    fn migrazione_orientamento_da_python_lascia_personalizzare() {
        // Un vecchio DB importato dall'app Python aveva ("white", "green") con versione 3:
        // al primo avvio passa a ("yellow", "green").
        let db = la_store::db::Db::open_in_memory().unwrap();
        db.set_setting("training_orientation_version", &serde_json::json!(3), 100).unwrap();
        db.set_setting("training_top", &serde_json::json!("white"), 100).unwrap();
        db.set_setting("training_front", &serde_json::json!("green"), 100).unwrap();
        let mut core = Core::with_db(db, None).unwrap();
        core.open_training("pll").unwrap();
        let info = core.training_info().unwrap();
        assert_eq!((info.top.as_str(), info.front.as_str(), info.faces.as_str()), ("yellow", "green", "DLFURB"));
        // Da `Settings::from_legacy` il vecchio default Python passa a giallo/verde,
        // mentre una scelta personalizzata (es. bianco/rosso) resta intatta.
        let s_def = la_core::settings::Settings::from_legacy(&serde_json::json!({
            "training_orientation_version": 3,
            "training_top": "white",
            "training_front": "green"
        }));
        assert_eq!((s_def.str("training_top"), s_def.str("training_front")), ("yellow", "green"));
        let s_custom = la_core::settings::Settings::from_legacy(&serde_json::json!({
            "training_orientation_version": 3,
            "training_top": "white",
            "training_front": "red"
        }));
        assert_eq!((s_custom.str("training_top"), s_custom.str("training_front")), ("white", "red"));
    }
}
