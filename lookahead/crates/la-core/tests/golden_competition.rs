//! `competition` contro i risultati dell'app Python (`golden/competition.json`).

use la_core::competition::{
    self, Attempt, Needed, bpa_wpa, cutoff_passed, format_result, limits_for, needed_for, result_line, round_finished,
    round_result, typical_limits, wca_average, wca_mean,
};
use la_core::events::CompFormat;
use la_core::model::Lang;
use la_core::{Penalty, Val};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Golden {
    attempts: Vec<AttemptCase>,
    averages: Vec<AverageCase>,
    means: Vec<MeanCase>,
    rounds: Vec<RoundCase>,
    needed: Vec<NeededCase>,
    formats: Vec<FormatCase>,
    lines: Vec<LineCase>,
    typical: Vec<(String, (i64, i64))>,
    limits_for: Vec<(String, (i64, i64))>,
    saved_limits: std::collections::BTreeMap<String, (i64, i64)>,
}

#[derive(Deserialize)]
struct AttemptCase {
    raw: i64,
    penalty: i64,
    limit: i64,
    value: Val,
    over_limit: bool,
}

#[derive(Deserialize)]
struct AverageCase {
    values: Vec<Val>,
    average: Val,
}

#[derive(Deserialize)]
struct MeanCase {
    values: Vec<Val>,
    mean: Val,
}

#[derive(Deserialize)]
struct RoundCase {
    fmt: String,
    values: Vec<Val>,
    cutoff: i64,
    passed: Option<bool>,
    finished: bool,
    best: Val,
    /// `null` se la media non si può calcolare, altrimenti una lista con la media.
    average: Option<(Val,)>,
    made_cutoff: bool,
}

#[derive(Deserialize)]
struct NeededCase {
    values: Vec<Val>,
    bpa: Val,
    wpa: Val,
    /// tempo da battere e risposta: `null` impossibile, "any" qualsiasi, un numero
    needed: Vec<(i64, Value)>,
}

#[derive(Deserialize)]
struct FormatCase {
    value: Val,
    sep: String,
    out: String,
}

#[derive(Deserialize)]
struct LineCase {
    fmt: String,
    cutoff: i64,
    sep: String,
    /// tempo, penalità, tempo limite
    attempts: Vec<(i64, i64, i64)>,
    it: String,
    en: String,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/competition.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn attempt(raw: i64, penalty: i64, limit: i64) -> Attempt {
    Attempt { raw, penalty: Penalty::from_code(penalty), scramble: "R U".to_owned(), date: 0, extra: String::new(), limit }
}

fn format(name: &str) -> CompFormat {
    CompFormat::from_name(name).unwrap()
}

#[test]
fn risultato_di_un_tentativo() {
    let g = golden();
    assert!(g.attempts.len() > 900);
    for c in &g.attempts {
        let a = attempt(c.raw, c.penalty, c.limit);
        assert_eq!((a.value(), a.over_limit()), (c.value, c.over_limit), "{} con penalità {} e limite {}", c.raw, c.penalty, c.limit);
    }
}

#[test]
fn medie_wca() {
    let g = golden();
    assert!(g.averages.len() > 200 && g.means.len() > 100);
    for c in &g.averages {
        assert_eq!(wca_average(&c.values), c.average, "media di {:?}", c.values);
    }
    for c in &g.means {
        assert_eq!(wca_mean(&c.values), c.mean, "media semplice di {:?}", c.values);
    }
}

#[test]
fn turni_e_cutoff() {
    let g = golden();
    assert_eq!(g.rounds.len(), 400);
    let mut stopped = 0;
    for c in &g.rounds {
        let f = format(&c.fmt);
        let label = format!("{} {:?} con cutoff {}", c.fmt, c.values, c.cutoff);
        assert_eq!(cutoff_passed(f, &c.values, c.cutoff), c.passed, "cutoff, {label}");
        assert_eq!(round_finished(f, &c.values, c.cutoff), c.finished, "finito, {label}");
        let r = round_result(f, &c.values, c.cutoff);
        assert_eq!((r.best, r.average, r.made_cutoff), (c.best, c.average.map(|a| a.0), c.made_cutoff), "risultato, {label}");
        stopped += usize::from(!r.made_cutoff);
    }
    assert!(stopped > 10, "solo {stopped} turni fermati dal cutoff");
}

#[test]
fn migliore_e_peggiore_media_possibile() {
    let g = golden();
    assert_eq!(g.needed.len(), 300);
    let mut kinds = [0; 3];
    for c in &g.needed {
        assert_eq!(bpa_wpa(&c.values), (c.bpa, c.wpa), "BPA e WPA di {:?}", c.values);
        for (target, want) in &c.needed {
            let got = needed_for(&c.values, *target);
            let expected = match want {
                Value::Null => Needed::Impossible,
                Value::String(_) => Needed::Anything,
                number => Needed::Below(number.as_i64().unwrap()),
            };
            assert_eq!(got, expected, "per stare sotto {target} con {:?}", c.values);
            kinds[match got {
                Needed::Impossible => 0,
                Needed::Anything => 1,
                Needed::Below(_) => 2,
            }] += 1;
        }
    }
    assert!(kinds.iter().all(|&n| n > 50), "casi per tipo: {kinds:?}");
}

#[test]
fn testi_dei_risultati() {
    let g = golden();
    for c in &g.formats {
        assert_eq!(format_result(c.value, &c.sep), c.out, "{:?}", c.value);
    }
    assert_eq!(g.lines.len(), 140);
    for c in &g.lines {
        let attempts: Vec<Attempt> = c.attempts.iter().map(|&(raw, pen, limit)| attempt(raw, pen, limit)).collect();
        assert_eq!(result_line("3x3", format(&c.fmt), &attempts, c.cutoff, &c.sep, Lang::It), c.it);
        assert_eq!(result_line("3x3", format(&c.fmt), &attempts, c.cutoff, &c.sep, Lang::En), c.en);
    }
}

#[test]
fn cutoff_e_tempi_limite_proposti() {
    let g = golden();
    for (event, limits) in &g.typical {
        assert_eq!(typical_limits(event), *limits, "{event}");
    }
    for (event, limits) in &g.limits_for {
        let saved = g.saved_limits.get(event).copied();
        assert_eq!(limits_for(saved, event), *limits, "{event}");
    }
    assert_eq!(competition::EXTRAS, 2);
}
