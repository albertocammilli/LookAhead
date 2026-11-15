//! `progress` contro i risultati dell'app Python (`golden/progress.json`), con il fuso dell'Italia.

use std::collections::{BTreeSet, HashMap};

use chrono_tz::Europe::Rome;
use la_core::analysis::SessionRef;
use la_core::model::{Lang, Session, SessionId, SessionKind, Solve};
use la_core::progress::{
    self, Detail, Goal, GoalPeriod, GoalSpec, GoalStatus, GoalPlace, HitPeriod, Reference, Rule, RuleKind,
};
use la_core::stats::Kind;
use la_core::timefmt::format_ms;
use la_core::{Penalty, Val};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct Golden {
    streaks: Vec<StreakCase>,
    improvement: Vec<ImprovementCase>,
    deadlines: Vec<DeadlineCase>,
    create: Vec<CreateCase>,
    text_goals: Vec<TextCase>,
    sessions: Vec<SessionRow>,
    progress: Vec<ProgressCase>,
    best_since: Vec<BestCase>,
    baseline: Vec<BaselineCase>,
    status: Vec<StatusCase>,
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
struct DeadlineCase {
    now: i64,
    period: String,
    duration: i64,
    deadline: i64,
    days: Option<i64>,
}

#[derive(Deserialize)]
struct SpecRow {
    kind: String,
    event: Option<String>,
    session: Option<String>,
    period: String,
    duration: i64,
    metric: String,
    target: Option<i64>,
    count: i64,
    start: Option<f64>,
    #[serde(default)]
    start_infinite: bool,
    days: i64,
    consecutive: bool,
    pct: i64,
    now: i64,
}

#[derive(Deserialize)]
struct CreateCase {
    spec: SpecRow,
    error: Option<String>,
    error_en: Option<String>,
    goal: Option<GoalRow>,
    text: Option<String>,
    text_en: Option<String>,
}

#[derive(Deserialize)]
struct GoalRow {
    created: i64,
    deadline: i64,
    event: Option<String>,
    session: Option<String>,
    kind: String,
    metric: String,
    target: Option<i64>,
    count: usize,
    start: Option<f64>,
    period: String,
    days: Option<usize>,
    consecutive: Option<bool>,
    pct: Option<usize>,
}

#[derive(Deserialize)]
struct TextCase {
    text: String,
    duration: i64,
    event: Option<String>,
    session: Option<String>,
    error: Option<String>,
    goal: Option<TextGoal>,
}

#[derive(Deserialize)]
struct TextGoal {
    text: String,
    created: i64,
    deadline: i64,
    event: Option<String>,
    session: Option<String>,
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
struct ProgressCase {
    kind: String,
    event: Option<String>,
    session: Option<String>,
    metric: String,
    target: Option<i64>,
    count: usize,
    start: Option<f64>,
    days: Option<usize>,
    consecutive: Option<bool>,
    pct: Option<usize>,
    created: i64,
    deadline: i64,
    today: i32,
    out: ProgressRow,
}

#[derive(Deserialize)]
struct ProgressRow {
    fraction: f64,
    reached: bool,
    value: Val,
    current: Option<usize>,
    today: Option<usize>,
    today_count: Option<usize>,
    needed: Option<usize>,
    attempts: Option<usize>,
    best: Option<Val>,
    #[serde(default, deserialize_with = "present")]
    today_mean: Option<Val>,
}

/// Un campo che, se c'è, può valere anche `null` (un valore che manca).
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Val>, D::Error> {
    Val::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct BestCase {
    sessions: Vec<String>,
    kind: String,
    since: i64,
    until: Option<i64>,
    out: Val,
}

#[derive(Deserialize)]
struct BaselineCase {
    sessions: Vec<String>,
    kind: String,
    out: Option<(i64, f64)>,
}

#[derive(Deserialize)]
struct StatusCase {
    goal: StatusGoal,
    now: i64,
    out: StatusRow,
    countdown_en: String,
}

#[derive(Deserialize)]
struct StatusGoal {
    created: i64,
    deadline: i64,
    done: bool,
    archived: bool,
    completed: Option<i64>,
    event: Option<String>,
    session: Option<String>,
}

#[derive(Deserialize)]
struct StatusRow {
    status: String,
    place: String,
    archive: Option<(i64, f64)>,
    countdown: String,
    applies: Vec<bool>,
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

/// Identificativi fissi per i nomi di sessione che compaiono nei dati ("s1", "s2").
fn session_id(name: &str) -> SessionId {
    Uuid::new_v5(&Uuid::NAMESPACE_OID, name.as_bytes())
}

fn fmt(ms: i64) -> String {
    format_ms(ms, false, ".", false)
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

fn blank_goal(created: i64, deadline: i64) -> Goal {
    Goal {
        id: Uuid::now_v7(),
        text: String::new(),
        created,
        deadline,
        done: false,
        completed: None,
        archived: false,
        event: None,
        session: None,
        rule: None,
        period: GoalPeriod::Duration,
    }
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
fn scadenze() {
    let g = golden();
    assert!(g.deadlines.len() > 150);
    for c in &g.deadlines {
        let period = GoalPeriod::from_name(&c.period).unwrap();
        let deadline = progress::period_deadline(period, c.now, c.duration, &Rome);
        assert_eq!(deadline, c.deadline, "scadenza {} da {}", c.period, c.now);
        if let Some(days) = c.days {
            assert_eq!(progress::goal_days_available(c.now, deadline, &Rome), days, "giorni {} da {}", c.period, c.now);
        }
    }
}

fn spec_of(row: &SpecRow) -> GoalSpec {
    GoalSpec {
        kind: RuleKind::from_name(&row.kind).unwrap(),
        event: row.event.clone(),
        session: row.session.as_deref().map(session_id),
        period: GoalPeriod::from_name(&row.period).unwrap(),
        duration: row.duration,
        metric: kind(&row.metric),
        target: row.target,
        count: row.count,
        start: if row.start_infinite { Some(f64::INFINITY) } else { row.start },
        days: row.days,
        consecutive: row.consecutive,
        pct: row.pct,
    }
}

/// I campi di una regola come li tiene l'app Python: statistica, tempo, quante volte, inizio,
/// giorni, di fila, percentuale.
type RuleFields = (Kind, Option<i64>, Option<usize>, Option<f64>, Option<usize>, Option<bool>, Option<usize>);

fn fields(rule: &Rule) -> RuleFields {
    match *rule {
        Rule::Record { metric, target, start } | Rule::Pb { metric, target, start } => {
            (metric, Some(target), None, start, None, None, None)
        }
        Rule::Count { metric, target, count } => (metric, target, Some(count), None, None, None, None),
        Rule::Streak { target, count } => (Kind::Single, target, Some(count), None, None, None, None),
        Rule::Daily { target, count, days, consecutive } => {
            (Kind::Single, target, Some(count), None, Some(days), Some(consecutive), None)
        }
        Rule::DayMean { target, count, days, consecutive } => {
            (Kind::Single, Some(target), Some(count), None, Some(days), Some(consecutive), None)
        }
        Rule::Success { target, count, pct } => (Kind::Single, target, Some(count), None, None, None, Some(pct)),
    }
}

#[test]
fn creazione_degli_obiettivi() {
    let g = golden();
    assert!(g.create.len() > 70);
    let (mut made, mut refused) = (0, 0);
    for (i, c) in g.create.iter().enumerate() {
        let label = format!("caso {i} ({})", c.spec.kind);
        match (progress::new_measurable_goal(&spec_of(&c.spec), c.spec.now, &Rome), &c.goal) {
            (Ok(goal), Some(want)) => {
                let rule = goal.rule.as_ref().unwrap();
                let (metric, target, count, start, days, consecutive, pct) = fields(rule);
                assert_eq!((goal.created, goal.deadline), (want.created, want.deadline), "date, {label}");
                assert_eq!(goal.event, want.event, "evento, {label}");
                assert_eq!(goal.session, want.session.as_deref().map(session_id), "sessione, {label}");
                assert_eq!(rule.kind().as_str(), want.kind, "{label}");
                assert_eq!(metric.to_string(), want.metric, "statistica, {label}");
                assert_eq!(target, want.target, "tempo, {label}");
                if let Some(count) = count {
                    assert_eq!(count, want.count, "quante volte, {label}");
                }
                assert_eq!(start, want.start, "inizio, {label}");
                assert_eq!((days, consecutive, pct), (want.days, want.consecutive, want.pct), "giorni e percentuale, {label}");
                assert_eq!(goal.period.as_str(), want.period, "periodo, {label}");
                assert_eq!(Some(progress::goal_text(&goal, &fmt, Lang::It)), c.text, "{label}");
                assert_eq!(Some(progress::goal_text(&goal, &fmt, Lang::En)), c.text_en, "{label}");
                made += 1;
            }
            (Err(error), None) => {
                assert_eq!(Some(error.message(Lang::It)), c.error, "{label}");
                assert_eq!(Some(error.message(Lang::En)), c.error_en, "{label}");
                refused += 1;
            }
            (got, _) => panic!("{label}: {got:?}, ma l'app Python dà {:?} / {:?}", c.text, c.error),
        }
    }
    assert!(made > 30 && refused > 30, "{made} creati, {refused} rifiutati");

    for c in &g.text_goals {
        let got = progress::new_goal(&c.text, c.duration, g.create[0].spec.now, c.event.as_deref(), c.session.as_deref().map(session_id));
        match (got, &c.goal) {
            (Ok(goal), Some(want)) => {
                assert_eq!((goal.text.as_str(), goal.created, goal.deadline), (want.text.as_str(), want.created, want.deadline));
                assert_eq!((goal.event.clone(), goal.session), (want.event.clone(), want.session.as_deref().map(session_id)));
                assert_eq!(progress::goal_text(&goal, &fmt, Lang::En), want.text);
            }
            (Err(error), None) => assert_eq!(Some(error.message(Lang::It)), c.error),
            (got, _) => panic!("obiettivo di testo {:?}: {got:?}", c.text),
        }
    }
}

fn rule_of(c: &ProgressCase) -> Rule {
    let metric = kind(&c.metric);
    let (days, consecutive) = (c.days.unwrap_or(1), c.consecutive.unwrap_or(false));
    match RuleKind::from_name(&c.kind).unwrap() {
        RuleKind::Record => Rule::Record { metric, target: c.target.unwrap(), start: c.start },
        RuleKind::Pb => Rule::Pb { metric, target: c.target.unwrap(), start: c.start },
        RuleKind::Count => Rule::Count { metric, target: c.target, count: c.count },
        RuleKind::Streak => Rule::Streak { target: c.target, count: c.count },
        RuleKind::Daily => Rule::Daily { target: c.target, count: c.count, days, consecutive },
        RuleKind::DayMean => Rule::DayMean { target: c.target.unwrap(), count: c.count, days, consecutive },
        RuleKind::Success => Rule::Success { target: c.target, count: c.count, pct: c.pct.unwrap() },
    }
}

#[test]
fn avanzamento_degli_obiettivi() {
    let g = golden();
    let sessions: Vec<Session> = g.sessions.iter().map(session_of).collect();
    let refs: Vec<SessionRef<'_>> = sessions.iter().map(SessionRef::from).collect();
    let ids: HashMap<&str, SessionId> = sessions.iter().map(|s| (s.name.as_str(), s.id)).collect();
    assert_eq!(g.progress.len(), 420);
    let mut reached = 0;
    for (i, c) in g.progress.iter().enumerate() {
        let mut goal = blank_goal(c.created, c.deadline);
        goal.event = c.event.clone();
        goal.session = c.session.as_deref().map(|name| ids[name]);
        goal.rule = Some(rule_of(c));
        let label = format!("caso {i} ({} {})", c.kind, c.metric);
        let p = progress::goal_progress(&goal, &refs, false, c.today, &Rome).unwrap();
        let w = &c.out;
        assert!(close(Some(p.fraction), Some(w.fraction)), "frazione, {label}: {} invece di {}", p.fraction, w.fraction);
        assert_eq!(p.reached, w.reached, "raggiunto, {label}");
        let count = |v: Val| v.ms().unwrap() as usize;
        let want = match RuleKind::from_name(&c.kind).unwrap() {
            RuleKind::Record | RuleKind::Pb => Detail::Best(w.value),
            RuleKind::Count => Detail::Count(count(w.value)),
            RuleKind::Streak => Detail::Streak { best: count(w.value), current: w.current.unwrap() },
            RuleKind::Daily => Detail::Days { value: count(w.value), current: w.current.unwrap(), today: w.today.unwrap() },
            RuleKind::DayMean => Detail::DayMean {
                value: count(w.value),
                current: w.current.unwrap(),
                best: w.best.unwrap(),
                today_mean: w.today_mean.unwrap(),
                today_count: w.today_count.unwrap(),
            },
            RuleKind::Success => Detail::Success {
                best: count(w.value),
                current: w.current.unwrap(),
                needed: w.needed.unwrap(),
                attempts: w.attempts.unwrap(),
            },
        };
        assert_eq!(p.detail, want, "{label}");
        reached += usize::from(p.reached);
    }
    assert!(reached > 40 && reached < 380, "{reached} obiettivi raggiunti su 420");
    assert_eq!(progress::goal_progress(&blank_goal(0, 1), &refs, false, 1, &Rome), None);
}

#[test]
fn migliori_e_valore_tipico() {
    let g = golden();
    let sessions: Vec<Session> = g.sessions.iter().map(session_of).collect();
    let pick = |names: &[String]| -> Vec<SessionRef<'_>> {
        names.iter().map(|n| SessionRef::from(sessions.iter().find(|s| &s.name == n).unwrap())).collect()
    };
    assert!(g.best_since.len() > 100);
    for c in &g.best_since {
        let got = progress::best_since(&pick(&c.sessions), kind(&c.kind), c.since, c.until.unwrap_or(i64::MAX));
        assert_eq!(got, c.out, "miglior {} in {:?} da {}", c.kind, c.sessions, c.since);
    }
    for c in &g.baseline {
        let got = progress::pb_and_baseline(&pick(&c.sessions), kind(&c.kind));
        assert_eq!(got, c.out, "PB e valore tipico di {} in {:?}", c.kind, c.sessions);
    }
}

#[test]
fn stato_archivio_e_conto_alla_rovescia() {
    let g = golden();
    assert!(g.status.len() > 100);
    for (i, c) in g.status.iter().enumerate() {
        let mut goal = blank_goal(c.goal.created, c.goal.deadline);
        goal.done = c.goal.done;
        goal.archived = c.goal.archived;
        goal.completed = c.goal.completed;
        goal.event = c.goal.event.clone();
        goal.session = c.goal.session.as_deref().map(session_id);
        let status = match progress::goal_status(&goal, c.now) {
            GoalStatus::Active => "active",
            GoalStatus::Done => "done",
            GoalStatus::Expired => "expired",
        };
        let place = match progress::goal_place(&goal, c.now) {
            GoalPlace::Active => "active",
            GoalPlace::Missed => "missed",
            GoalPlace::Archive => "archive",
        };
        assert_eq!((status, place), (c.out.status.as_str(), c.out.place.as_str()), "caso {i}");
        match (progress::goal_archive_info(&goal), c.out.archive) {
            (Some((elapsed, left)), Some((want_elapsed, want_left))) => {
                assert_eq!(elapsed, want_elapsed, "durata, caso {i}");
                assert!(close(Some(left), Some(want_left)), "tempo avanzato, caso {i}");
            }
            (None, None) => {}
            other => panic!("archivio, caso {i}: {other:?}"),
        }
        assert_eq!(progress::countdown(&goal, c.now, Lang::It), c.out.countdown, "caso {i}");
        assert_eq!(progress::countdown(&goal, c.now, Lang::En), c.countdown_en, "caso {i}");
        let applies: Vec<bool> = [("333", "s1"), ("333", "s2"), ("222", "s1")]
            .iter()
            .map(|(event, session)| progress::goal_applies(&goal, event, session_id(session)))
            .collect();
        assert_eq!(applies, c.out.applies, "caso {i}");
    }
}

#[test]
fn obiettivi_scaduti_di_prima_restano_in_archivio() {
    let mut goals = vec![blank_goal(0, 100), blank_goal(0, 100), blank_goal(0, 900)];
    goals[1].done = true;
    let mut untouched = goals.clone();
    progress::migrate_goals(&mut untouched, progress::GOALS_VERSION, 500);
    assert!(untouched.iter().all(|g| !g.archived));
    progress::migrate_goals(&mut goals, 1, 500);
    assert_eq!(goals.iter().map(|g| g.archived).collect::<Vec<_>>(), [true, false, false]);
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
            for (lang, expected) in [(Lang::It, &want.it), (Lang::En, &want.en)] {
                let got: Vec<(String, String)> =
                    hits.iter().map(|h| (h.kind.to_string(), h.message(&config.ever_label, lang))).collect();
                assert_eq!(&got, expected, "solve {i}, {:?} {:?}", config.pool, config.periods);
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
            assert_eq!(&got, expected, "confini, solve {i} ({raw}) fino a PB{rank_max}");
            positions += hits.iter().filter(|h| matches!(h.hit, progress::Hit::Rank(_))).count();
        }
    }
    assert!(positions >= 8, "solo {positions} posizioni nei confini");

    let empty = Session::new("vuota", "333", 0, false);
    let empty_ref = SessionRef::from(&empty);
    assert!(progress::record_hits(&[empty_ref], empty_ref, &[Kind::Single], &[HitPeriod::Ever], 1, None, &Rome).is_empty());
}
