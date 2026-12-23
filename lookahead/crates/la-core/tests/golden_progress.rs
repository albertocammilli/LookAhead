//! `progress` contro i risultati dell'app Python (`golden/progress.json`), con il fuso dell'Italia.
//!
//! Diverso apposta: gli obiettivi. L'app Python aveva obiettivi di testo libero, giornalieri,
//! della media della giornata e di percentuale di successo, con scadenza e avanzamento suoi; la
//! nuova app ha solo obiettivi misurabili fatti come una frase (`la_core::goals`, con i suoi
//! test), quindi di quei dati d'oro qui resta solo il valore tipico da cui parte la barra.

use std::collections::BTreeSet;

use chrono_tz::Europe::Rome;
use la_core::analysis::SessionRef;
use la_core::goals;
use la_core::model::{Lang, Session, SessionKind, Solve};
use la_core::progress::{self, HitPeriod, Reference};
use la_core::stats::Kind;
use la_core::{Penalty, Val};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    streaks: Vec<StreakCase>,
    improvement: Vec<ImprovementCase>,
    sessions: Vec<SessionRow>,
    baseline: Vec<BaselineCase>,
    records: Records,
}

#[derive(Deserialize)]
struct StreakCase {
    days: Vec<i32>,
    today: i32,
    out: (usize, bool, String),
}

#[derive(Deserialize)]
struct ImprovementCase {
    days: Vec<i32>,
    values: Vec<Val>,
    today: i32,
    r#ref: String,
    out: ImprovementRow,
}

#[derive(Deserialize)]
struct ImprovementRow {
    today_mean: Option<f64>,
    base_mean: Option<f64>,
    delta: Option<f64>,
    today_count: usize,
    base_count: usize,
    base_day: Option<i32>,
}

#[derive(Deserialize)]
struct SessionRow {
    name: String,
    event: String,
    #[serde(default)]
    kind: Option<String>,
    /// tempo, penalità, data
    solves: Vec<(i64, i64, i64)>,
}

#[derive(Deserialize)]
struct BaselineCase {
    sessions: Vec<String>,
    kind: String,
    out: Option<(i64, f64)>,
}

#[derive(Deserialize)]
struct Records {
    configs: Vec<RecordConfig>,
    start: Vec<SessionRow>,
    steps: Vec<RecordStep>,
    edges: RankEdges,
}

#[derive(Deserialize)]
struct RankEdges {
    raws: Vec<i64>,
    start: i64,
    rank_max: Vec<usize>,
    /// per ogni solve e per ogni `rank_max`: i messaggi
    steps: Vec<Vec<Vec<String>>>,
}

#[derive(Deserialize)]
struct RecordConfig {
    pool: String,
    metrics: Vec<String>,
    periods: Vec<String>,
    ever_label: String,
    rank_max: usize,
    rank_kinds: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct RecordStep {
    solve: (i64, i64, i64),
    hits: Vec<HitsRow>,
}

#[derive(Deserialize)]
struct HitsRow {
    it: Vec<(String, String)>,
    en: Vec<(String, String)>,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/progress.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn kind(name: &str) -> Kind {
    name.parse().unwrap()
}

fn close(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * b.abs().max(1.0),
        (None, None) => true,
        _ => false,
    }
}

fn session_of(row: &SessionRow) -> Session {
    let solves = row.solves.iter().map(|&(raw, pen, date)| Solve::new(raw, Penalty::from_code(pen), "", date)).collect();
    let mut s = Session::new(row.name.as_str(), &row.event, 0, false);
    s.kind = row.kind.as_deref().map_or(SessionKind::Normal, |k| SessionKind::from_name(k).unwrap());
    s.with_solves(solves)
}

#[test]
fn streak_e_rispetto_al_solito() {
    let g = golden();
    assert!(g.streaks.len() > 30);
    for c in &g.streaks {
        let days: BTreeSet<i32> = c.days.iter().copied().collect();
        let (length, active, color) = progress::streak_state(&days, c.today);
        assert_eq!((length, active, color.to_owned()), c.out, "serie con oggi = {}", c.today);
    }
    assert!(g.improvement.len() > 80);
    for (i, c) in g.improvement.iter().enumerate() {
        let got = progress::improvement_summary(&c.days, &c.values, c.today, Reference::from_name(&c.r#ref));
        let label = format!("caso {i} ({})", c.r#ref);
        assert!(close(got.today_mean, c.out.today_mean), "media di oggi, {label}");
        assert!(close(got.base_mean, c.out.base_mean), "media di riferimento, {label}");
        assert!(close(got.delta, c.out.delta), "differenza, {label}: {:?} invece di {:?}", got.delta, c.out.delta);
        assert_eq!((got.today_count, got.base_count, got.base_day), (c.out.today_count, c.out.base_count, c.out.base_day), "{label}");
    }
}

#[test]
fn valore_tipico() {
    let g = golden();
    let sessions: Vec<Session> = g.sessions.iter().map(session_of).collect();
    for c in &g.baseline {
        let picked: Vec<&Session> = c.sessions.iter().map(|n| sessions.iter().find(|s| &s.name == n).unwrap()).collect();
        let series: Vec<_> = picked.iter().map(|s| s.stats().series_or_compute(kind(&c.kind))).collect();
        let rows: Vec<(&[i64], &[Val])> = picked.iter().zip(&series).map(|(s, v)| (s.stats().dates(), v.as_ref())).collect();
        assert_eq!(goals::pb_and_typical_of(&rows), c.out, "PB e valore tipico di {} in {:?}", c.kind, c.sessions);
    }
}

#[test]
fn notifiche_dei_record() {
    let g = golden();
    let mut sessions: Vec<Session> = g.records.start.iter().map(session_of).collect();
    assert_eq!(g.records.steps.len(), 260);
    let (mut notified, mut ranked) = (0, 0);
    for (i, step) in g.records.steps.iter().enumerate() {
        let (raw, pen, date) = step.solve;
        sessions[2].add_solve(Solve::new(raw, Penalty::from_code(pen), "", date));
        let all: Vec<SessionRef<'_>> = sessions.iter().map(SessionRef::from).collect();
        let current = all[2];
        for (config, want) in g.records.configs.iter().zip(&step.hits) {
            let pool = if config.pool == "own" { &all[2..] } else { &all[..] };
            let metrics: Vec<Kind> = config.metrics.iter().map(|m| kind(m)).collect();
            let periods: Vec<HitPeriod> = config.periods.iter().filter_map(|p| HitPeriod::from_name(p)).collect();
            let rank_kinds: Option<Vec<Kind>> = config.rank_kinds.as_ref().map(|k| k.iter().map(|m| kind(m)).collect());
            let hits = progress::record_hits(pool, current, &metrics, &periods, config.rank_max, rank_kinds.as_deref(), &Rome);
            // Diverso apposta dall'app Python: la prima media valida (mo3, ao5, ao12, ao100...)
            // è subito segnalata come PB appena compare, e non alla solve dopo.
            let is_first_avg = |k: Kind| {
                k != Kind::Single
                    && periods.contains(&HitPeriod::Ever)
                    && current.stats.series_or_compute(k).last().and_then(|v| v.ms()).is_some()
                    && !pool
                        .iter()
                        .filter(|s| s.event == current.event)
                        .any(|s| {
                            let limit = s.stats.len() - usize::from(s.id == current.id);
                            s.stats.series_or_compute(k)[..limit].iter().any(|v| v.ms().is_some())
                        })
            };
            for (lang, expected) in [(Lang::It, &want.it), (Lang::En, &want.en)] {
                let got: Vec<(String, String)> = hits
                    .iter()
                    .filter(|h| !(matches!(h.hit, progress::Hit::Pb) && is_first_avg(h.kind)))
                    .map(|h| (h.kind.to_string(), h.message(&config.ever_label, lang)))
                    .collect();
                let expected: Vec<(String, String)> = expected.iter().map(|(k, m)| (k.clone(), senza_nuovo(m))).collect();
                assert_eq!(got, expected, "solve {i}, {:?} {:?}", config.pool, config.periods);
            }
            notified += hits.len();
            ranked += hits.iter().filter(|h| matches!(h.hit, progress::Hit::Rank(_))).count();
        }
    }
    assert!(notified > 200 && ranked > 20, "{notified} notifiche, {ranked} di posizione");
    // i confini della classifica: storico minimo per posizione e pareggi con il PB
    let edges = &g.records.edges;
    let mut session = Session::new("bordi", "444", 0, false);
    let mut positions = 0;
    for (i, (&raw, want)) in edges.raws.iter().zip(&edges.steps).enumerate() {
        session.add_solve(Solve::new(raw, Penalty::Ok, "", edges.start + 60_000 * i as i64));
        let own = SessionRef::from(&session);
        for (&rank_max, expected) in edges.rank_max.iter().zip(want) {
            let hits = progress::record_hits(&[own], own, &[Kind::Single], &[HitPeriod::Ever], rank_max, None, &Rome);
            let got: Vec<String> = hits.iter().map(|h| h.message("", Lang::It)).collect();
            let expected: Vec<String> = expected.iter().map(|m| senza_nuovo(m)).collect();
            assert_eq!(got, expected, "confini, solve {i} ({raw}) fino a PB{rank_max}");
            positions += hits.iter().filter(|h| matches!(h.hit, progress::Hit::Rank(_))).count();
        }
    }
    assert!(positions >= 8, "solo {positions} posizioni nei confini");

    let empty = Session::new("vuota", "333", 0, false);
    let empty_ref = SessionRef::from(&empty);
    assert!(progress::record_hits(&[empty_ref], empty_ref, &[Kind::Single], &[HitPeriod::Ever], 1, None, &Rome).is_empty());
}

/// Diverso apposta dall'app Python: le notifiche dei record dicono solo il record, senza "Nuovo"
/// / "New" davanti ("Nuovo PB singolo!" → "PB singolo!", "New single PB!" → "Single PB!",
/// "New ao5 PB!" → "ao5 PB!").
fn senza_nuovo(messaggio: &str) -> String {
    if let Some(resto) = messaggio.strip_prefix("Nuovo ") {
        return resto.to_owned();
    }
    match messaggio.strip_prefix("New ") {
        Some(resto) => resto.strip_prefix("single ").map_or_else(|| resto.to_owned(), |r| format!("Single {r}")),
        None => messaggio.to_owned(),
    }
}
