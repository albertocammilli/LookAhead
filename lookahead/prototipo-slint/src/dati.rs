//! Le solve da mostrare: la sessione aperta di una copia dei dati (`LOOKAHEAD_DATA_DIR`), oppure
//! solve finte (`LOOKAHEAD_PROTO_SOLVE=<quante>`, e sempre se manca la cartella dei dati).
//! Il prototipo legge soltanto: nessuna solve nuova finisce nel database.

use std::path::PathBuf;

use la_core::model::{Lang, Session, Solve};
use la_core::stats::{Kind, pb_indices};
use la_core::timefmt::{format_ms, format_solve, format_value};
use la_core::{Penalty, Val};
use la_store::db::Db;

use crate::Riga;

pub struct Dati {
    pub session: Session,
    pb: Vec<bool>,
    /// Lo scramble lasciato dall'app alla chiusura, se è della sessione aperta.
    pub scramble: Option<String>,
    pub sfondo: Option<PathBuf>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn carica() -> Dati {
    let finte = std::env::var("LOOKAHEAD_PROTO_SOLVE").ok().and_then(|n| n.parse().ok());
    let dir = std::env::var_os("LOOKAHEAD_DATA_DIR").map(PathBuf::from);
    let mut dati = match (finte, &dir) {
        (None, Some(dir)) => da_cartella(dir.clone()).unwrap_or_else(|| finte_solve(3357)),
        (n, _) => finte_solve(n.unwrap_or(3357)),
    };
    // lo sfondo della cartella vale anche con le solve finte (misure con l'immagine)
    dati.sfondo = dir.map(|d| d.join("sfondo.jpg")).filter(|p| p.exists());
    dati
}

fn da_cartella(dir: PathBuf) -> Option<Dati> {
    let db = Db::open(&dir.join("lookahead.db")).ok()?;
    let sessions = db.load_sessions(Lang::It, false, now_ms()).ok()?;
    let session = sessions.current().clone();
    // lo stesso salvataggio dell'app (`Core::save_scrambles`)
    let scramble = db
        .meta("scrambles")
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .filter(|v| v["session"].as_str() == Some(&session.id.to_string()))
        .and_then(|v| v["shown"]["text"].as_str().map(str::to_owned))
        .filter(|t| !t.is_empty());
    let sfondo = Some(dir.join("sfondo.jpg")).filter(|p| p.exists());
    Some(Dati::new(session, scramble, sfondo))
}

/// Solve finte ma credibili: media che scende piano, rumore, qualche +2 e DNF.
fn finte_solve(n: usize) -> Dati {
    let mut seme: u64 = 0x2545_f491_4f6c_dd1d;
    let mut caso = move || {
        seme ^= seme << 13;
        seme ^= seme >> 7;
        seme ^= seme << 17;
        (seme >> 11) as f64 / (1u64 << 53) as f64
    };
    let now = now_ms();
    let solves = (0..n)
        .map(|i| {
            let media = 24_000.0 - 8_000.0 * i as f64 / n.max(1) as f64;
            let rumore = (caso() + caso() + caso() - 1.5) * 4_000.0;
            let raw = (media + rumore).max(6_000.0) as i64;
            let x = caso();
            let penalty = if x < 0.02 { Penalty::Dnf } else if x < 0.06 { Penalty::Plus2 } else { Penalty::Ok };
            Solve::new(raw, penalty, "", now - (n - i) as i64 * 60_000)
        })
        .collect();
    let session = Session::new("Prova", "333", now, false).with_solves(solves);
    Dati::new(session, None, None)
}

impl Dati {
    fn new(session: Session, scramble: Option<String>, sfondo: Option<PathBuf>) -> Dati {
        let mut dati = Dati { session, pb: Vec::new(), scramble, sfondo };
        dati.ricalcola_pb();
        dati
    }

    fn ricalcola_pb(&mut self) {
        let mut pb = vec![false; self.len()];
        for i in pb_indices(self.session.stats().vals()) {
            pb[i] = true;
        }
        self.pb = pb;
    }

    pub fn len(&self) -> usize {
        self.session.solves().len()
    }

    pub fn valori(&self) -> &[Val] {
        self.session.stats().vals()
    }

    pub fn ao12(&self) -> Vec<Val> {
        self.session.stats().series_or_compute(Kind::Ao(12)).into_owned()
    }

    pub fn pb(&self) -> &[bool] {
        &self.pb
    }

    /// La riga `row` della lista, dalla più recente.
    pub fn riga(&self, row: usize) -> Option<Riga> {
        let i = self.len().checked_sub(row + 1)?;
        let solve = &self.session.solves()[i];
        let stats = self.session.stats();
        let testo = |v: Val| if v.is_none() { String::new() } else { format_value(v, false, ".") };
        Some(Riga {
            n: i as i32 + 1,
            tempo: format_solve(solve.raw, solve.penalty, false, ".").into(),
            ao5: testo(stats.series_or_compute(Kind::Ao(5))[i]).into(),
            ao12: testo(stats.series_or_compute(Kind::Ao(12))[i]).into(),
            pb: self.pb[i],
            dnf: solve.penalty == Penalty::Dnf,
        })
    }

    pub fn riepilogo(&self) -> String {
        let fatti: Vec<i64> = self.valori().iter().filter_map(|v| v.ms()).collect();
        let media = if fatti.is_empty() { "-".to_owned() } else { format_ms(fatti.iter().sum::<i64>() / fatti.len() as i64, false, ".", false) };
        format!("{}/{} · media {}", fatti.len(), self.len(), media)
    }

    pub fn aggiungi(&mut self, raw: i64, penalty: Penalty, scramble: &str) {
        self.session.add_solve(Solve::new(raw, penalty, scramble, now_ms()));
        self.ricalcola_pb();
    }
}
