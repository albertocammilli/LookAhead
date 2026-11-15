//! `insights` contro i risultati dell'app Python (`golden/insights.json`), con il fuso dell'Italia.
//!
//! In inglese due frasi sono volutamente diverse da quelle dell'app Python, che lì sbaglia:
//! mette in minuscolo il giorno ("On mondays") e lascia in italiano "un **PB**".

use chrono::{NaiveDate, NaiveDateTime};
use chrono_tz::Europe::Rome;
use la_core::analysis::{self, Period, SessionRef};
use la_core::insights::{self, CaseMean, Family, Insight, Style};
use la_core::model::{Lang, Session, SessionKind, SessionView, Solve, Training};
use la_core::Penalty;
use serde::Deserialize;

/// famiglia, testo, tono, peso
type Row = (String, String, String, f64);

#[derive(Deserialize)]
struct Golden {
    periods: Vec<(String, NaiveDate, NaiveDateTime)>,
    datasets: Vec<Dataset>,
    compare: Vec<CompareCase>,
    milestones: Vec<(f64, f64, String)>,
    labels: Vec<(f64, String)>,
    cases: Vec<CasesCase>,
    families: Families,
    special: Special,
}

/// Sessioni di Algorithm trainer e frasi sui casi di ogni evento.
#[derive(Deserialize)]
struct Special {
    sessions: Vec<TrainingSession>,
    it: std::collections::BTreeMap<String, Vec<Row>>,
    en: std::collections::BTreeMap<String, Vec<Row>>,
}

#[derive(Deserialize)]
struct TrainingSession {
    name: String,
    event: String,
    kind: String,
    set: String,
    chosen: Vec<String>,
    /// tempo, penalità, data, caso
    solves: Vec<(i64, i64, i64, String)>,
}

#[derive(Deserialize)]
struct Dataset {
    name: String,
    /// tempo, penalità, data
    solves: Vec<(i64, i64, i64)>,
    it: Found,
    it_2_decimals: Found,
    en: Found,
}

#[derive(Deserialize)]
struct Found {
    habits: Vec<Row>,
    progress: Vec<Vec<Row>>,
}

#[derive(Deserialize)]
struct CompareCase {
    group: Vec<Option<f64>>,
    rest: Vec<f64>,
    min_n: usize,
    out: Option<f64>,
}

#[derive(Deserialize)]
struct CasesCase {
    label: String,
    selected: usize,
    /// caso, nome, media, numero di solve
    cases: Vec<(String, String, Option<f64>, usize)>,
    out: Vec<Row>,
    out_en: Vec<Row>,
}

#[derive(Deserialize)]
struct Families {
    it: std::collections::BTreeMap<String, String>,
    en: std::collections::BTreeMap<String, String>,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/insights.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn style(lang: Lang, pct_decimals: usize) -> Style<'static> {
    Style { lang, millis: false, sep: ".", pct_decimals }
}

/// Le frasi inglesi dell'app Python con i due errori corretti.
fn fixed_english(text: &str) -> String {
    let mut text = text.replace("After un **PB**", "After a **PB**");
    for day in ["Mondays", "Tuesdays", "Wednesdays", "Thursdays", "Fridays", "Saturdays", "Sundays"] {
        text = text.replace(&format!("On {}", day.to_lowercase()), &format!("On {day}"));
    }
    text
}

#[track_caller]
fn check(got: &[Insight], want: &[Row], english: bool, label: &str) {
    let texts = |rows: &[Row]| rows.iter().map(|r| if english { fixed_english(&r.1) } else { r.1.clone() }).collect::<Vec<_>>();
    assert_eq!(got.iter().map(|i| i.text.clone()).collect::<Vec<_>>(), texts(want), "frasi, {label}");
    for (i, w) in got.iter().zip(want) {
        assert_eq!((i.family.as_str(), i.tone.as_str()), (w.0.as_str(), w.2.as_str()), "{label}: {}", i.text);
        assert!((i.weight - w.3).abs() <= 1e-6 * w.3.abs().max(1.0), "peso {} invece di {}, {label}: {}", i.weight, w.3, i.text);
    }
}

#[test]
fn frasi_dalle_sessioni() {
    let g = golden();
    assert_eq!(g.datasets.len(), 4);
    let mut sentences = 0;
    for d in &g.datasets {
        let solves = d.solves.iter().map(|&(raw, pen, date)| Solve::new(raw, Penalty::from_code(pen), "", date)).collect();
        let session = Session::new(d.name.as_str(), "333", 0, false).with_solves(solves);
        let data = analysis::collect(&[SessionRef::from(&session)], &Rome);
        let ed = data.event("333").unwrap();
        for (want, lang, decimals) in [(&d.it, Lang::It, 0), (&d.it_2_decimals, Lang::It, 2), (&d.en, Lang::En, 0)] {
            let s = style(lang, decimals);
            let label = format!("{} ({lang:?}, {decimals} decimali)", d.name);
            let english = lang == Lang::En;
            check(&insights::habits(ed, &s), &want.habits, english, &format!("abitudini di {label}"));
            assert_eq!(want.progress.len(), g.periods.len());
            for ((kind, start, now), rows) in g.periods.iter().zip(&want.progress) {
                let got = insights::progress_insights(ed, Period::from_name(kind).unwrap(), *start, &s, &Rome, *now);
                check(&got, rows, english, &format!("progressi di {label}, {kind} dal {start}"));
                sentences += got.len();
            }
            sentences += want.habits.len();
        }
    }
    assert!(sentences > 200, "confrontate solo {sentences} frasi");
    // senza abitudini nei dati non devono nascere frasi sulle abitudini
    assert!(g.datasets[2].it.habits.is_empty() && g.datasets[3].it.habits.is_empty());
}

#[test]
fn confronto_tra_gruppi() {
    let g = golden();
    let mut found = 0;
    for (i, c) in g.compare.iter().enumerate() {
        let group: Vec<f64> = c.group.iter().flatten().copied().collect();
        match (insights::compare(&group, &c.rest, c.min_n), c.out) {
            (Some(a), Some(b)) => {
                assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "caso {i}: {a} invece di {b}");
                found += 1;
            }
            (None, None) => {}
            other => panic!("caso {i}: {other:?}"),
        }
    }
    assert!(found >= 3 && found < g.compare.len());
}

#[test]
fn traguardi_ed_etichette() {
    let g = golden();
    let s = style(Lang::It, 0);
    for (mean, want, label) in &g.milestones {
        assert_eq!(insights::milestone(*mean), *want, "traguardo sotto {mean}");
        assert_eq!(&insights::sub_label(*want, &s), label);
    }
    for (x, label) in &g.labels {
        assert_eq!(&insights::sub_label(*x, &s), label);
    }
    for (family, name) in [(Family::When, "when"), (Family::Fatigue, "fatigue"), (Family::Progress, "progress"), (Family::Cases, "cases")] {
        assert_eq!(family.as_str(), name);
        assert_eq!(family.label(Lang::It), g.families.it[name]);
        assert_eq!(family.label(Lang::En), g.families.en[name]);
    }
}

#[test]
fn frasi_sui_casi() {
    let g = golden();
    assert_eq!(g.cases.len(), 6);
    for c in &g.cases {
        let cases: Vec<CaseMean> =
            c.cases.iter().map(|(case, name, mean, count)| CaseMean { case: case.clone(), name: name.clone(), mean: *mean, count: *count }).collect();
        check(&insights::case_insights("PLL", &cases, c.selected, &style(Lang::It, 0)), &c.out, false, &c.label);
        check(&insights::case_insights("PLL", &cases, c.selected, &style(Lang::En, 0)), &c.out_en, true, &c.label);
    }
}

#[test]
fn frasi_sui_casi_dalle_sessioni_di_allenamento() {
    let g = golden().special;
    let views: Vec<SessionView> = g
        .sessions
        .iter()
        .map(|row| {
            let training = Training { set: row.set.clone(), cases: row.chosen.clone() };
            let mut s = Session::new(row.name.as_str(), &row.event, 0, false);
            if row.kind == "training" {
                s.kind = SessionKind::Training;
                s.training = training.clone();
            }
            for (raw, pen, date, case) in &row.solves {
                let mut solve = Solve::new(*raw, Penalty::from_code(*pen), "", *date);
                solve.case = case.clone();
                s.add_solve(solve);
            }
            let mut view = s.view();
            if row.kind != "training" {
                // una sessione normale non porta i casi: qui li ha lo stesso, e non devono contare
                assert!(view.cases.is_empty() && view.training.is_none());
                view.cases = row.solves.iter().map(|x| x.3.clone()).collect();
                view.training = Some(training);
            }
            view
        })
        .collect();
    assert_eq!(views.len(), 7);
    let mut sentences = 0;
    for (event, want) in &g.it {
        check(&insights::special_insights(&views, event, &style(Lang::It, 0)), want, false, event);
        check(&insights::special_insights(&views, event, &style(Lang::En, 0)), &g.en[event], true, event);
        sentences += want.len();
    }
    assert!(sentences >= 8 && g.it.len() == 4);
    // medie per caso: nell'ordine in cui i casi compaiono, DNF fuori dalla media ma contati
    let first = &views[0];
    let means = insights::case_means(&first.cases, first.stats.vals(), Lang::It);
    assert_eq!(means.len(), 6);
    let t = means.iter().find(|m| m.case == "pll_T").unwrap();
    assert_eq!((t.mean, t.count, t.name.as_str()), (None, 3, "T"));
    assert!(means.iter().all(|m| m.case != "boh" && !m.case.is_empty()));
    let seen: Vec<&str> = first.cases.iter().map(String::as_str).filter(|c| c.starts_with("pll_")).fold(Vec::new(), |mut v, c| {
        if !v.contains(&c) {
            v.push(c);
        }
        v
    });
    assert_eq!(means.iter().map(|m| m.case.as_str()).collect::<Vec<_>>(), seen);
}
