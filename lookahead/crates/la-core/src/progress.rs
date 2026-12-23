//! Attività e traguardi: streak, "rispetto al solito" e notifiche dei record (gli obiettivi
//! stanno in [`crate::goals`]).

use std::collections::BTreeSet;

use chrono::{Datelike, Days, TimeZone};

use crate::analysis::{SessionRef, streaks};
use crate::calendar::{local_date, midnight_ms};
use crate::model::Lang;
use crate::stats::{Kind, SessionStats};
use crate::value::Val;

/// Colore della fiamma secondo la lunghezza della serie (giorni, colore).
pub const STREAK_LEVELS: [(usize, &str); 6] =
    [(1, "#ffd54f"), (3, "#ff963b"), (7, "#ff4b55"), (14, "#b56aff"), (27, "#478cff"), (50, "#58e4ef")];
/// Colore della fiamma finché oggi non c'è una solve.
pub const STREAK_OFF: &str = "#858991";
/// PBn si segnala solo con almeno questi valori precedenti per posizione (PB3: 12): all'inizio
/// di una sessione ogni tempo finirebbe nei primi posti.
pub const RANK_HISTORY: usize = 4;

/// Colore della fiamma: grigio finché oggi non c'è una solve, poi secondo la lunghezza.
pub fn streak_color(length: usize, active: bool) -> &'static str {
    if !active {
        return STREAK_OFF;
    }
    STREAK_LEVELS.iter().rev().find(|(n, _)| length >= *n).map_or(STREAK_LEVELS[0].1, |(_, color)| color)
}

/// Lunghezza della serie in corso, se oggi c'è già una solve, e colore della fiamma.
pub fn streak_state(days: &BTreeSet<i32>, today: i32) -> (usize, bool, &'static str) {
    let length = streaks(days, today).current;
    let active = days.contains(&today);
    (length, active, streak_color(length, active))
}

/// Con che cosa si confronta la giornata nel riquadro "Rispetto al solito".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    /// L'ultimo giorno con solve prima di oggi.
    PrevDay,
    /// I 7 giorni prima di oggi.
    Week,
    /// I 30 giorni prima di oggi.
    Month,
    /// I 365 giorni prima di oggi.
    Year,
    /// Tutto prima di oggi.
    All,
}

impl Reference {
    /// Dal nome salvato nelle impostazioni; un nome sconosciuto vale "tutto".
    pub fn from_name(name: &str) -> Reference {
        match name {
            "prev_day" => Reference::PrevDay,
            "week" => Reference::Week,
            "month" => Reference::Month,
            "year" => Reference::Year,
            _ => Reference::All,
        }
    }
}

/// La giornata contro il riferimento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Improvement {
    pub today_mean: Option<f64>,
    pub base_mean: Option<f64>,
    /// Positivo quando oggi si va più veloci, in percentuale.
    pub delta: Option<f64>,
    pub today_count: usize,
    pub base_count: usize,
    /// Con [`Reference::PrevDay`]: il giorno di riferimento.
    pub base_day: Option<i32>,
}

/// Media di oggi contro la media di riferimento. `days`: giorno locale di ogni solve
/// dell'evento; `values`: i tempi (i DNF restano fuori dalle medie).
pub fn improvement_summary(days: &[i32], values: &[Val], today: i32, reference: Reference) -> Improvement {
    let ok: Vec<(i32, f64)> = days.iter().zip(values).filter_map(|(&d, v)| Some((d, v.ms()? as f64))).collect();
    let mean = |pick: &dyn Fn(i32) -> bool| {
        let (mut sum, mut n) = (0.0, 0usize);
        for &(_, v) in ok.iter().filter(|(d, _)| pick(*d)) {
            sum += v;
            n += 1;
        }
        ((n > 0).then(|| sum / n as f64), n)
    };
    let base_day = match reference {
        Reference::PrevDay => ok.iter().map(|&(d, _)| d).filter(|&d| d < today).max(),
        _ => None,
    };
    let (today_mean, today_count) = mean(&|d| d == today);
    let (base_mean, base_count) = match reference {
        Reference::PrevDay => mean(&|d| Some(d) == base_day),
        Reference::Week => mean(&|d| d < today && d >= today - 7),
        Reference::Month => mean(&|d| d < today && d >= today - 30),
        Reference::Year => mean(&|d| d < today && d >= today - 365),
        Reference::All => mean(&|d| d < today),
    };
    let delta = today_mean.zip(base_mean).filter(|&(_, base)| base > 0.0).map(|(t, base)| (1.0 - t / base) * 100.0);
    Improvement { today_mean, base_mean, delta, today_count, base_count, base_day }
}

// ============================================================================ etichette

/// "singolo" o il nome della media.
pub fn metric_label(metric: Kind, lang: Lang) -> String {
    match (metric, lang) {
        (Kind::Single, Lang::It) => "singolo".to_owned(),
        (Kind::Single, Lang::En) => "single".to_owned(),
        _ => metric.to_string(),
    }
}

// ============================================================================ notifiche dei record

/// Periodo di un record segnalato.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitPeriod {
    Day,
    Week,
    Month,
    /// Tutto lo storico: è il PB.
    Ever,
}

impl HitPeriod {
    pub fn from_name(name: &str) -> Option<HitPeriod> {
        match name {
            "day" => Some(HitPeriod::Day),
            "week" => Some(HitPeriod::Week),
            "month" => Some(HitPeriod::Month),
            "ever" => Some(HitPeriod::Ever),
            _ => None,
        }
    }

    fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (HitPeriod::Day, Lang::It) => "del giorno",
            (HitPeriod::Week, Lang::It) => "della settimana",
            (HitPeriod::Month, Lang::It) => "del mese",
            (HitPeriod::Ever, Lang::It) => "di sempre",
            (HitPeriod::Day, Lang::En) => "of the day",
            (HitPeriod::Week, Lang::En) => "of the week",
            (HitPeriod::Month, Lang::En) => "of the month",
            (HitPeriod::Ever, Lang::En) => "of all time",
        }
    }
}

/// Che cosa ha fatto l'ultima solve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Nuovo record di sempre.
    Pb,
    /// Posizione nella classifica di sempre (2 = PB2).
    Rank(usize),
    /// Migliore dei periodi indicati, ma non di sempre.
    Best(Vec<HitPeriod>),
}

/// Un record fatto con l'ultima solve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordHit {
    pub kind: Kind,
    pub hit: Hit,
}

impl RecordHit {
    /// Il messaggio della notifica. `ever_label` si aggiunge ai record di sempre (per esempio
    /// " della sessione"). Diverso apposta dall'app Python: solo il record, senza "Nuovo" /
    /// "New" davanti ("PB singolo!", "Single PB!", "ao5 PB!").
    pub fn message(&self, ever_label: &str, lang: Lang) -> String {
        let label = metric_label(self.kind, lang);
        match (&self.hit, lang) {
            (Hit::Pb, Lang::It) => format!("PB {label}{ever_label}!"),
            (Hit::Pb, Lang::En) if self.kind == Kind::Single => format!("Single PB{ever_label}!"),
            (Hit::Pb, Lang::En) => format!("{label} PB{ever_label}!"),
            (Hit::Rank(rank), _) => format!("PB{rank} {label}{ever_label}!"),
            (Hit::Best(periods), _) => {
                let list: Vec<&str> = periods.iter().map(|p| p.label(lang)).collect();
                let head = if lang == Lang::It { "Miglior" } else { "Best" };
                format!("{head} {label} {}!", list.join(", "))
            }
        }
    }
}

/// Confronta l'ultima solve di `current` con i risultati precedenti dello stesso evento.
///
/// Le medie appartengono alla sessione; il periodo è quello della solve finale (giorno,
/// settimana, mese) oppure tutto lo storico passato in `sessions`: quello è il PB. Con
/// `rank_max` maggiore di 1 e lo storico tra i periodi si segnala anche la posizione nella
/// classifica di sempre fino a PB`rank_max`, se i valori precedenti sono almeno
/// [`RANK_HISTORY`] per posizione. Un risultato uguale a uno precedente sta dopo di lui: il
/// pareggio con il PB è PB2, mai un altro PB. Il primo singolo non produce notifiche, mentre la
/// prima media valida (`mo3`, `ao5`, `ao100`...) è subito segnalata come PB.
/// `rank_kinds` (`None`: tutti) limita PB2, PB3... a quelle statistiche.
pub fn record_hits<Tz: TimeZone>(
    sessions: &[SessionRef<'_>],
    current: SessionRef<'_>,
    metrics: &[Kind],
    periods: &[HitPeriod],
    rank_max: usize,
    rank_kinds: Option<&[Kind]>,
    tz: &Tz,
) -> Vec<RecordHit> {
    let own = current.stats;
    let Some(&stamp) = own.dates().last() else { return Vec::new() };
    let today = local_date(tz, stamp);
    let start_of = |period: HitPeriod| match period {
        HitPeriod::Day => midnight_ms(tz, today),
        HitPeriod::Week => midnight_ms(tz, today - Days::new(u64::from(today.weekday().num_days_from_monday()))),
        HitPeriod::Month => midnight_ms(tz, today.with_day(1).expect("il primo esiste")),
        HitPeriod::Ever => i64::MIN,
    };
    // i risultati precedenti: nelle altre sessioni tutto, in questa tutto tranne l'ultima solve
    let before: Vec<(&SessionStats, usize)> = sessions
        .iter()
        .filter(|s| s.event == current.event)
        .map(|s| (s.stats, s.stats.len() - usize::from(s.id == current.id)))
        .collect();
    let mut out = Vec::new();
    for &kind in metrics {
        let Some(value) = own.series_or_compute(kind).last().and_then(|v| v.ms()) else { continue };
        let series: Vec<_> = before.iter().map(|(st, limit)| (st.dates(), st.series_or_compute(kind), *limit)).collect();
        let earlier = |start: i64| {
            series.iter().flat_map(move |(dates, values, limit)| {
                dates[..*limit].iter().zip(&values[..*limit]).filter(move |(d, _)| **d >= start && **d <= stamp).filter_map(|(_, v)| v.ms())
            })
        };
        let hits: Vec<HitPeriod> = periods
            .iter()
            .copied()
            .filter(|&p| match earlier(start_of(p)).min() {
                Some(best) => value < best,
                // appena compare una nuova media valida (mo3, ao5, ao100...) è subito PB
                None => p == HitPeriod::Ever && kind != Kind::Single,
            })
            .collect();
        let ranked = rank_max > 1 && periods.contains(&HitPeriod::Ever) && rank_kinds.is_none_or(|k| k.contains(&kind));
        let rank = if ranked {
            let (mut seen, mut better) = (0, 0);
            for (_, values, limit) in &series {
                for v in values[..*limit].iter().filter_map(|v| v.ms()) {
                    seen += 1;
                    better += usize::from(v <= value);
                }
            }
            if seen >= RANK_HISTORY * (better + 1) { better + 1 } else { 0 }
        } else {
            0
        };
        let hit = if hits.contains(&HitPeriod::Ever) {
            Hit::Pb
        } else if (2..=rank_max).contains(&rank) {
            Hit::Rank(rank)
        } else if !hits.is_empty() {
            Hit::Best(hits)
        } else {
            continue;
        };
        out.push(RecordHit { kind, hit });
    }
    out
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;
    use crate::model::{Session, Solve};
    use crate::value::Penalty;

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    #[test]
    fn prima_media_valida_e_subito_pb() {
        let mut s = Session::new("s", "333", 0, false);
        let base = 1_793_577_600_000i64;
        // 4 solve: nessuna ao5 ancora
        for i in 0..4 {
            s.add_solve(Solve::new(10_000 + i * 100, Penalty::Ok, "", base + i * 60_000));
        }
        let r = SessionRef::from(&s);
        assert!(record_hits(&[r], r, &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc()).is_empty());

        // 5ª solve: nasce la prima ao5 valida -> subito PB ao5!
        s.add_solve(Solve::new(10_400, Penalty::Ok, "", base + 4 * 60_000));
        let r = SessionRef::from(&s);
        let hits = record_hits(&[r], r, &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc());
        assert_eq!(hits, vec![RecordHit { kind: Kind::Ao(5), hit: Hit::Pb }]);
        assert_eq!(hits[0].message("", Lang::It), "PB ao5!");
        assert_eq!(hits[0].message("", Lang::En), "ao5 PB!");

        // 6ª solve più lenta: non notifica
        s.add_solve(Solve::new(20_000, Penalty::Ok, "", base + 5 * 60_000));
        let r = SessionRef::from(&s);
        assert!(record_hits(&[r], r, &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc()).is_empty());

        // 100ª solve: nasce la prima ao100 valida -> subito PB ao100!
        for i in 6..100 {
            s.add_solve(Solve::new(11_000, Penalty::Ok, "", base + i * 60_000));
        }
        let r = SessionRef::from(&s);
        let hits100 = record_hits(&[r], r, &[Kind::Ao(100)], &[HitPeriod::Ever], 1, None, &utc());
        assert_eq!(hits100, vec![RecordHit { kind: Kind::Ao(100), hit: Hit::Pb }]);
    }

    #[test]
    fn prima_media_dnf_non_notifica_poi_la_prima_valida_si() {
        let mut s = Session::new("s", "333", 0, false);
        let base = 1_793_577_600_000i64;
        for (i, (raw, pen)) in [(10_000, Penalty::Dnf), (10_000, Penalty::Dnf), (10_000, Penalty::Ok), (10_000, Penalty::Ok), (10_000, Penalty::Ok)].into_iter().enumerate() {
            s.add_solve(Solve::new(raw, pen, "", base + i as i64 * 60_000));
        }
        // 5ª solve con 2 DNF -> ao5 DNF: nessuna notifica
        let r = SessionRef::from(&s);
        assert!(record_hits(&[r], r, &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc()).is_empty());

        // 6ª solve valida -> prima ao5 valida (1 solo DNF nella finestra): subito PB!
        s.add_solve(Solve::new(10_500, Penalty::Ok, "", base + 5 * 60_000));
        let r = SessionRef::from(&s);
        let hits = record_hits(&[r], r, &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc());
        assert_eq!(hits, vec![RecordHit { kind: Kind::Ao(5), hit: Hit::Pb }]);
    }

    #[test]
    fn prima_media_non_notifica_se_altra_sessione_ha_gia_un_pb_migliore() {
        let base = 1_793_577_600_000i64;
        let mut vecchia = Session::new("old", "333", 0, false);
        for i in 0..5 {
            vecchia.add_solve(Solve::new(8_000, Penalty::Ok, "", base + i * 60_000));
        }
        let mut nuova = Session::new("new", "333", 0, false);
        for i in 0..5 {
            nuova.add_solve(Solve::new(12_000, Penalty::Ok, "", base + (10 + i) * 60_000));
        }
        let all = [SessionRef::from(&vecchia), SessionRef::from(&nuova)];
        // globale: c'è già 8.00 nell'altra sessione -> nessun PB globale
        assert!(record_hits(&all, all[1], &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc()).is_empty());
        // solo sessione: prima ao5 della sessione -> PB della sessione
        assert_eq!(record_hits(&[all[1]], all[1], &[Kind::Ao(5)], &[HitPeriod::Ever], 1, None, &utc()), vec![RecordHit { kind: Kind::Ao(5), hit: Hit::Pb }]);
    }
}
