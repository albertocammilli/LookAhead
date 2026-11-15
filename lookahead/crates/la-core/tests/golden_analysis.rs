//! `analysis` contro i risultati dell'app Python (`golden/analysis.json`), con il fuso
//! dell'Italia. I conti con la virgola (percentili, deviazioni, pendenze) si confrontano con
//! una piccola tolleranza; tutto il resto deve coincidere.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use chrono_tz::Europe::Rome;
use la_core::analysis::{
    self, AVG_KINDS, BEST_AVG_KINDS, Collected, Describe, EventData, GroupRow, Pb, Period, SessionRef, Streaks,
};
use la_core::model::{Lang, Session, SessionKind, Solve};
use la_core::stats::{Kind, solve_value};
use la_core::{Penalty, Val};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    sessions: Vec<SessionRow>,
    describe: Vec<DescribeCase>,
    trend: Vec<TrendCase>,
    hist: Vec<HistCase>,
    local_parts: LocalParts,
    events: Vec<EventRow>,
    all: EventRow,
    pb_history: BTreeMap<String, BTreeMap<String, Vec<PbRow>>>,
    periods: Vec<PeriodCase>,
    keys: Keys,
    groups: BTreeMap<String, BTreeMap<String, Groups>>,
    daily_counts: Vec<(i32, usize)>,
    streaks: Vec<StreakCase>,
    relative_speed: BTreeMap<String, Vec<Option<f64>>>,
    relative_performance: Vec<PerformanceCase>,
    reports: Vec<ReportCase>,
}

#[derive(Deserialize)]
struct SessionRow {
    name: String,
    event: String,
    kind: String,
    /// tempo, penalità, data
    solves: Vec<(i64, i64, i64)>,
}

#[derive(Deserialize)]
struct DescribeCase {
    millis: bool,
    full: bool,
    raws: Vec<i64>,
    pens: Vec<i64>,
    dates: Vec<i64>,
    out: DescribeRow,
}

#[derive(Deserialize)]
struct DescribeRow {
    n: usize,
    ok: usize,
    dnf: usize,
    plus2: usize,
    mean: Val,
    avg: Val,
    median: Val,
    best: Val,
    worst: Val,
    success: Option<f64>,
    sd: Option<f64>,
    cv: Option<f64>,
    p10: Option<f64>,
    q1: Option<f64>,
    q3: Option<f64>,
    p90: Option<f64>,
    consistency: Option<f64>,
    trend: Option<f64>,
    first_half: Option<f64>,
    second_half: Option<f64>,
    subx: Vec<(f64, usize)>,
    total_time: Option<i64>,
    start: Option<i64>,
    end: Option<i64>,
    avgs: BTreeMap<String, (Val, Val)>,
}

#[derive(Deserialize)]
struct TrendCase {
    x: Vec<f64>,
    y: Vec<Val>,
    w: Option<Vec<f64>>,
    min_points: usize,
    out: Option<(f64, f64)>,
}

#[derive(Deserialize)]
struct HistCase {
    arrays: Vec<Vec<Val>>,
    target: usize,
    edges: Vec<f64>,
    counts: Vec<Vec<u64>>,
}

#[derive(Deserialize)]
struct LocalParts {
    dates: Vec<i64>,
    days: Vec<i32>,
    hours: Vec<u8>,
    weekdays: Vec<u8>,
}

#[derive(Deserialize)]
struct EventRow {
    event: String,
    sessions: Vec<String>,
    dates: Vec<i64>,
    vals: Vec<Val>,
    raws: Vec<i64>,
    pens: Vec<i64>,
    sess: Vec<usize>,
    pos: Vec<usize>,
    days: Vec<i32>,
    hours: Vec<u8>,
    weekdays: Vec<u8>,
    avgs: BTreeMap<String, Vec<Val>>,
}

/// statistica, data, valore, record precedente, sessione, posizione
type PbRow = (String, i64, i64, Option<i64>, usize, usize);

#[derive(Deserialize)]
struct PeriodCase {
    date: NaiveDate,
    kind: String,
    start: NaiveDate,
    shifts: Vec<(i32, NaiveDate)>,
    label: String,
}

#[derive(Deserialize)]
struct Keys {
    values: BTreeMap<String, Vec<i64>>,
    starts: BTreeMap<String, Vec<(i64, NaiveDate)>>,
}

#[derive(Deserialize)]
struct Groups {
    rows: Vec<GroupRowJson>,
    slopes: Vec<(usize, Option<f64>)>,
}

#[derive(Deserialize)]
struct GroupRowJson {
    key: i64,
    start: NaiveDate,
    ts: i64,
    mid: f64,
    n: usize,
    ok: usize,
    dnf: usize,
    mean: Val,
    median: Option<f64>,
    sd: Option<f64>,
    best: Val,
    time: i64,
    best_avgs: Vec<Val>,
}

#[derive(Deserialize)]
struct StreakCase {
    today: i32,
    out: StreakRow,
    #[serde(default)]
    empty: bool,
}

#[derive(Deserialize)]
struct StreakRow {
    current: usize,
    longest: usize,
    longest_end: Option<i32>,
}

#[derive(Deserialize)]
struct PerformanceCase {
    event: String,
    by: String,
    min_count: usize,
    out: Vec<(Option<f64>, usize)>,
}

#[derive(Deserialize)]
struct ReportCase {
    kind: String,
    start: NaiveDate,
    now: NaiveDateTime,
    report: ReportRow,
}

#[derive(Deserialize)]
struct ReportRow {
    kind: String,
    start: NaiveDate,
    end: NaiveDate,
    prev_start: NaiveDate,
    label: String,
    prev_label: String,
    n: usize,
    prev_n: usize,
    time: i64,
    prev_time: i64,
    days_active: usize,
    sessions: usize,
    events: Vec<(String, EventPeriodRow)>,
    activity_labels: Vec<String>,
    activity: Vec<usize>,
    busiest_day: Option<(i32, usize)>,
    streak: usize,
    is_current: bool,
    in_future: bool,
    main_event: Option<String>,
}

#[derive(Deserialize)]
struct EventPeriodRow {
    describe: DescribeRow,
    n: usize,
    prev_n: usize,
    prev_mean: Option<f64>,
    base_mean: Option<f64>,
    base_sd: Option<f64>,
    base_n: usize,
    below_base: usize,
    vs_base: Option<f64>,
    sd_vs_base: Option<f64>,
    pbs: Vec<PbRow>,
    best_avgs: Vec<Val>,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/analysis.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn close(got: f64, want: f64, tolerance: f64) -> bool {
    (got - want).abs() <= 1e-6_f64.max(tolerance * want.abs())
}

#[track_caller]
fn same(got: Option<f64>, want: Option<f64>, what: &str) {
    let ok = match (got, want) {
        (Some(a), Some(b)) => close(a, b, 1e-9),
        (None, None) => true,
        _ => false,
    };
    assert!(ok, "{what}: {got:?} invece di {want:?}");
}

fn penalties(codes: &[i64]) -> Vec<Penalty> {
    codes.iter().map(|&c| Penalty::from_code(c)).collect()
}

fn kind(name: &str) -> Kind {
    name.parse().unwrap()
}

fn period(name: &str) -> Period {
    Period::from_name(name).unwrap()
}

fn sessions_of(g: &Golden) -> Vec<Session> {
    g.sessions
        .iter()
        .map(|row| {
            let solves = row.solves.iter().map(|&(raw, pen, date)| Solve::new(raw, Penalty::from_code(pen), "", date)).collect();
            let mut s = Session::new(row.name.as_str(), &row.event, 0, false);
            s.kind = SessionKind::from_name(&row.kind).unwrap();
            s.with_solves(solves)
        })
        .collect()
}

fn collected(sessions: &[Session]) -> Collected {
    let refs: Vec<SessionRef<'_>> = sessions.iter().map(SessionRef::from).collect();
    analysis::collect(&refs, &Rome)
}

#[track_caller]
fn check_describe(got: &Describe, want: &DescribeRow, label: &str) {
    assert_eq!((got.n, got.ok, got.dnf, got.plus2), (want.n, want.ok, want.dnf, want.plus2), "conteggi, {label}");
    assert_eq!(
        (got.mean, got.avg, got.median, got.best, got.worst),
        (want.mean, want.avg, want.median, want.best, want.worst),
        "tempi, {label}"
    );
    for (name, a, b) in [
        ("success", got.success, want.success),
        ("sd", got.sd, want.sd),
        ("cv", got.cv, want.cv),
        ("p10", got.p10, want.p10),
        ("q1", got.q1, want.q1),
        ("q3", got.q3, want.q3),
        ("p90", got.p90, want.p90),
        ("consistency", got.consistency, want.consistency),
        ("trend", got.trend.map(|t| t / 1e3), want.trend.map(|t| t / 1e3)),
        ("first_half", got.first_half, want.first_half),
        ("second_half", got.second_half, want.second_half),
    ] {
        same(a, b, &format!("{name}, {label}"));
    }
    assert_eq!(got.subx.len(), want.subx.len(), "soglie, {label}");
    for (a, b) in got.subx.iter().zip(&want.subx) {
        assert!(close(a.0, b.0, 1e-12) && a.1 == b.1, "soglie, {label}: {a:?} invece di {b:?}");
    }
    assert_eq!((got.total_time, got.start, got.end), (want.total_time, want.start, want.end), "tempo e date, {label}");
    assert_eq!(got.avgs.len(), AVG_KINDS.len());
    for &(k, best, current) in &got.avgs {
        assert_eq!((best, current), want.avgs[&k.to_string()], "{k}, {label}");
    }
}

#[test]
fn statistiche_descrittive() {
    let g = golden();
    assert!(g.describe.len() > 40);
    for (i, c) in g.describe.iter().enumerate() {
        let pens = penalties(&c.pens);
        let vals: Vec<Val> = c.raws.iter().zip(&pens).map(|(&r, &p)| solve_value(r, p, c.millis)).collect();
        let d = if c.full {
            analysis::describe(&vals, c.millis, Some(&c.raws), Some(&pens), Some(&c.dates), true)
        } else {
            analysis::describe(&vals, c.millis, None, None, None, false)
        };
        check_describe(&d, &c.out, &format!("caso {i} ({} solve)", vals.len()));
    }
}

#[test]
fn rette_di_tendenza() {
    let g = golden();
    assert!(g.trend.len() > 10);
    for (i, c) in g.trend.iter().enumerate() {
        let y: Vec<f64> = c.y.iter().map(|&v| analysis::val_f64(v)).collect();
        let got = analysis::linear_trend(&c.x, &y, c.w.as_deref(), c.min_points);
        match (got, c.out) {
            (Some(a), Some(b)) => assert!(close(a.0, b.0, 1e-7) && close(a.1, b.1, 1e-7), "caso {i}: {a:?} invece di {b:?}"),
            (None, None) => {}
            other => panic!("caso {i}: {other:?}"),
        }
    }
}

#[test]
fn istogrammi() {
    let g = golden();
    assert!(g.hist.len() > 20);
    for (i, c) in g.hist.iter().enumerate() {
        let arrays: Vec<&[Val]> = c.arrays.iter().map(Vec::as_slice).collect();
        let edges = analysis::hist_bins(&arrays, c.target);
        assert_eq!(edges.len(), c.edges.len(), "classi del caso {i}");
        for (a, b) in edges.iter().zip(&c.edges) {
            assert!(close(*a, *b, 1e-12), "bordi del caso {i}: {edges:?} invece di {:?}", c.edges);
        }
        for (array, counts) in c.arrays.iter().zip(&c.counts) {
            assert_eq!(&analysis::histogram(array, &c.edges), counts, "conteggi del caso {i}");
        }
    }
}

#[test]
fn ora_locale() {
    let g = golden();
    let (days, hours, weekdays) = analysis::local_parts(&g.local_parts.dates, &Rome);
    assert_eq!(days, g.local_parts.days);
    assert_eq!(hours, g.local_parts.hours);
    assert_eq!(weekdays, g.local_parts.weekdays);
    assert_eq!(analysis::local_days(&g.local_parts.dates, &Rome), g.local_parts.days);
}

#[track_caller]
fn check_event(ed: &EventData, row: &EventRow, names: &HashMap<la_core::model::SessionId, String>) {
    let label = &row.event;
    assert_eq!(ed.event, row.event);
    assert_eq!(ed.sessions.iter().map(|id| names[id].clone()).collect::<Vec<_>>(), row.sessions, "sessioni di {label}");
    assert_eq!(ed.dates, row.dates, "date di {label}");
    assert_eq!(ed.vals, row.vals, "valori di {label}");
    assert_eq!(ed.raws, row.raws, "tempi di {label}");
    assert_eq!(ed.pens, penalties(&row.pens), "penalità di {label}");
    assert_eq!(ed.sess, row.sess, "sessione di ogni solve di {label}");
    assert_eq!(ed.pos, row.pos, "posizioni di {label}");
    assert_eq!(ed.days, row.days, "giorni di {label}");
    assert_eq!(ed.hours, row.hours, "ore di {label}");
    assert_eq!(ed.weekdays, row.weekdays, "giorni della settimana di {label}");
    assert_eq!(ed.avgs.len(), row.avgs.len(), "medie di {label}");
    for (name, values) in &row.avgs {
        assert_eq!(ed.series(kind(name)), values, "{name} di {label}");
    }
}

#[test]
fn dati_per_evento_e_record() {
    let g = golden();
    let sessions = sessions_of(&g);
    let names: HashMap<_, _> = sessions.iter().map(|s| (s.id, s.name.clone())).collect();
    let data = collected(&sessions);
    assert_eq!(data.events.len(), g.events.len());
    assert!(data.events.len() >= 5);
    for (ed, row) in data.events.iter().zip(&g.events) {
        check_event(ed, row, &names);
        let history = analysis::pb_history(ed);
        let want = &g.pb_history[&ed.event];
        assert_eq!(history.len(), want.len());
        for (k, records) in &history {
            assert_eq!(&records.iter().map(pb_row).collect::<Vec<_>>(), &want[&k.to_string()], "record {k} di {}", ed.event);
        }
    }
    check_event(&data.all, &g.all, &names);
    assert!(data.all.n() > 1400);
}

fn pb_row(p: &Pb) -> PbRow {
    (p.kind.to_string(), p.date, p.value, p.prev, p.session, p.pos)
}

#[test]
fn periodi_di_calendario() {
    let g = golden();
    assert_eq!(g.periods.len(), 48);
    for c in &g.periods {
        let k = period(&c.kind);
        let start = analysis::period_start(k, c.date);
        assert_eq!(start, c.start, "inizio del periodo {} di {}", c.kind, c.date);
        for &(shift, want) in &c.shifts {
            assert_eq!(analysis::shift_period(k, start, shift), want, "{} {shift:+} da {start}", c.kind);
        }
        assert_eq!(analysis::period_label(k, start, Lang::It), c.label);
    }
    let monday = NaiveDate::from_ymd_opt(2025, 12, 29).unwrap();
    assert_eq!(analysis::period_label(Period::Week, monday, Lang::En), "29 Dec 2025 \u{2013} 4 Jan 2026");
    assert_eq!(analysis::period_label(Period::Day, monday, Lang::En), "Monday 29 December 2025");
    assert_eq!(analysis::weekday_short(1, Lang::It), "mar");
}

#[track_caller]
fn check_group(got: &GroupRow, want: &GroupRowJson, label: &str) {
    assert_eq!((got.key, got.start, got.ts), (want.key, want.start, want.ts), "periodo, {label}");
    assert!(close(got.mid, want.mid, 1e-12), "metà, {label}");
    assert_eq!((got.n, got.ok, got.dnf, got.time), (want.n, want.ok, want.dnf, want.time), "conteggi, {label}");
    assert_eq!((got.mean, got.best), (want.mean, want.best), "tempi, {label}");
    same(got.median, want.median, &format!("mediana, {label}"));
    same(got.sd, want.sd, &format!("deviazione, {label}"));
    assert_eq!(got.best_avgs.iter().map(|&(_, v)| v).collect::<Vec<_>>(), want.best_avgs, "medie migliori, {label}");
    assert_eq!(got.best_avgs.iter().map(|&(k, _)| k).collect::<Vec<_>>(), BEST_AVG_KINDS);
}

#[test]
fn statistiche_per_periodo() {
    let g = golden();
    let sessions = sessions_of(&g);
    let data = collected(&sessions);
    let main = data.event("333").unwrap();
    for (name, want) in &g.keys.values {
        assert_eq!(&analysis::bucket_keys(main, period(name)), want, "chiavi {name}");
        for &(key, start) in &g.keys.starts[name] {
            assert_eq!(analysis::key_start(period(name), key), start, "inizio della chiave {key} ({name})");
        }
    }
    let mut rows = 0;
    for (event, by_kind) in &g.groups {
        let ed = data.event(event).unwrap();
        for (name, want) in by_kind {
            let got = analysis::group_stats(ed, period(name), false, &Rome);
            assert_eq!(got.len(), want.rows.len(), "righe {name} di {event}");
            for (a, b) in got.iter().zip(&want.rows) {
                check_group(a, b, &format!("{event}, {name}, {}", b.start));
            }
            for &(last, slope) in &want.slopes {
                let got_slope = analysis::monthly_slope(&got, last);
                let ok = match (got_slope, slope) {
                    (Some(a), Some(b)) => close(a, b, 1e-6),
                    (None, None) => true,
                    _ => false,
                };
                assert!(ok, "pendenza {name} di {event} sugli ultimi {last}: {got_slope:?} invece di {slope:?}");
            }
            rows += got.len();
        }
    }
    assert!(rows > 150, "confrontate solo {rows} righe");
}

#[test]
fn attività_e_confronto_con_il_solito() {
    let g = golden();
    let sessions = sessions_of(&g);
    let data = collected(&sessions);
    let counts: Vec<(i32, usize)> = analysis::daily_counts(&data.all).into_iter().collect();
    assert_eq!(counts, g.daily_counts);
    let days: BTreeSet<i32> = data.all.days.iter().copied().collect();
    for c in &g.streaks {
        let got = if c.empty { analysis::streaks(&BTreeSet::new(), c.today) } else { analysis::streaks(&days, c.today) };
        let want = Streaks { current: c.out.current, longest: c.out.longest, longest_end: c.out.longest_end };
        assert_eq!(got, want, "serie con oggi = {}", c.today);
    }
    for (event, want) in &g.relative_speed {
        let got = analysis::relative_speed(data.event(event).unwrap());
        assert_eq!(got.len(), want.len());
        for (i, (a, b)) in got.iter().zip(want).enumerate() {
            same(*a, *b, &format!("velocità relativa di {event}, solve {i}"));
        }
    }
    for c in &g.relative_performance {
        let ed = data.event(&c.event).unwrap();
        let (group, n) = if c.by == "hours" { (&ed.hours, 24) } else { (&ed.weekdays, 7) };
        let got = analysis::relative_performance(ed, group, n, c.min_count);
        assert_eq!(got.len(), c.out.len());
        for (g, (a, b)) in got.iter().zip(&c.out).enumerate() {
            assert_eq!(a.1, b.1, "{} per {}, gruppo {g}", c.event, c.by);
            same(a.0, b.0, &format!("{} per {}, gruppo {g}", c.event, c.by));
        }
    }
}

#[test]
fn riepiloghi_dei_periodi() {
    let g = golden();
    let sessions = sessions_of(&g);
    let data = collected(&sessions);
    assert_eq!(g.reports.len(), 20);
    let precomputed: HashMap<String, Vec<(Kind, Vec<Pb>)>> =
        data.events.iter().map(|ed| (ed.event.clone(), analysis::pb_history(ed))).collect();
    for c in &g.reports {
        let label = format!("{} dal {} (adesso {})", c.kind, c.start, c.now);
        let got = analysis::period_report(&data, period(&c.kind), c.start, false, Lang::It, &Rome, c.now, None);
        let again = analysis::period_report(&data, period(&c.kind), c.start, false, Lang::It, &Rome, c.now, Some(&precomputed));
        assert_eq!(got, again, "con i record già calcolati, {label}");
        let want = &c.report;
        assert_eq!(got.kind.as_str(), want.kind);
        assert_eq!((got.start, got.end, got.prev_start), (want.start, want.end, want.prev_start), "date, {label}");
        assert_eq!((&got.label, &got.prev_label), (&want.label, &want.prev_label), "nomi, {label}");
        assert_eq!((got.n, got.prev_n, got.time, got.prev_time), (want.n, want.prev_n, want.time, want.prev_time), "totali, {label}");
        assert_eq!((got.days_active, got.sessions, got.streak), (want.days_active, want.sessions, want.streak), "attività, {label}");
        assert_eq!(got.activity_labels, want.activity_labels, "etichette, {label}");
        assert_eq!(got.activity, want.activity, "attività per parte, {label}");
        assert_eq!(got.busiest_day, want.busiest_day, "giorno più pieno, {label}");
        assert_eq!((got.is_current, got.in_future), (want.is_current, want.in_future), "presente e futuro, {label}");
        assert_eq!(analysis::main_event(&got), want.main_event.as_deref(), "evento principale, {label}");
        assert_eq!(got.events.len(), want.events.len(), "eventi, {label}");
        for ((event, p), (want_event, w)) in got.events.iter().zip(&want.events) {
            assert_eq!(event, want_event, "ordine degli eventi, {label}");
            let label = format!("{event}, {label}");
            check_describe(&p.describe, &w.describe, &label);
            assert_eq!((p.n, p.prev_n, p.base_n, p.below_base), (w.n, w.prev_n, w.base_n, w.below_base), "conteggi, {label}");
            same(p.prev_mean, w.prev_mean, &format!("media precedente, {label}"));
            same(p.base_mean, w.base_mean, &format!("media del solito, {label}"));
            same(p.base_sd, w.base_sd, &format!("deviazione del solito, {label}"));
            same(p.vs_base, w.vs_base, &format!("rispetto al solito, {label}"));
            same(p.sd_vs_base, w.sd_vs_base, &format!("regolarità rispetto al solito, {label}"));
            assert_eq!(p.pbs.iter().map(pb_row).collect::<Vec<_>>(), w.pbs, "record, {label}");
            assert_eq!(p.best_avgs.iter().map(|&(_, v)| v).collect::<Vec<_>>(), w.best_avgs, "medie migliori, {label}");
        }
    }
    // l'anno del riepilogo è quello chiesto, non quello delle solve
    assert_eq!(g.reports[15].start.year(), 2026);
}
