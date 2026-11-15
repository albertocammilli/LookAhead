//! Attività e traguardi: streak, "rispetto al solito", obiettivi e notifiche dei record.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chrono::{Datelike, Days, NaiveDate, TimeZone};
use uuid::Uuid;

use crate::analysis::{SessionRef, local_days, streaks};
use crate::calendar::{local_date, midnight_ms};
use crate::model::{Lang, SessionId};
use crate::stats::{Kind, SessionStats};
use crate::timefmt::round_avg;
use crate::value::{Ms, Val};

/// Colore della fiamma secondo la lunghezza della serie (giorni, colore).
pub const STREAK_LEVELS: [(usize, &str); 6] =
    [(1, "#ffd54f"), (3, "#ff963b"), (7, "#ff4b55"), (14, "#b56aff"), (27, "#478cff"), (50, "#58e4ef")];
/// Colore della fiamma finché oggi non c'è una solve.
pub const STREAK_OFF: &str = "#858991";
/// PBn si segnala solo con almeno questi valori precedenti per posizione (PB3: 12): all'inizio
/// di una sessione ogni tempo finirebbe nei primi posti.
pub const RANK_HISTORY: usize = 4;
/// PB e valore tipico: quanti valori recenti guardare per il valore tipico.
pub const BASELINE_WINDOW: usize = 50;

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

// ============================================================================ obiettivi

/// Periodo di un obiettivo: di calendario, oppure una durata da quando nasce.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GoalPeriod {
    Day,
    Week,
    Month,
    #[default]
    Duration,
}

impl GoalPeriod {
    pub fn as_str(self) -> &'static str {
        match self {
            GoalPeriod::Day => "day",
            GoalPeriod::Week => "week",
            GoalPeriod::Month => "month",
            GoalPeriod::Duration => "duration",
        }
    }

    pub fn from_name(name: &str) -> Option<GoalPeriod> {
        [GoalPeriod::Day, GoalPeriod::Week, GoalPeriod::Month, GoalPeriod::Duration].into_iter().find(|p| p.as_str() == name)
    }
}

/// La regola di un obiettivo misurabile. Vale sulle solve fatte tra la creazione e la
/// scadenza; i tempi sono sempre "sotto" in senso stretto.
#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    /// Il miglior `metric` scende sotto `target`, una volta. La barra parte da `start`.
    Record { metric: Kind, target: Ms, start: Option<f64> },
    /// `count` volte `metric` sotto `target` (senza `target`: basta farle). Le medie non si
    /// sovrappongono: dopo una ao5 valida ne servono cinque nuove.
    Count { metric: Kind, target: Option<Ms>, count: usize },
    /// `count` solve di fila sotto `target` (senza: senza DNF), anche tra sessioni diverse.
    Streak { target: Option<Ms>, count: usize },
    /// `count` solve al giorno (sotto `target`, se c'è) per `days` giorni, di fila se `consecutive`.
    Daily { target: Option<Ms>, count: usize, days: usize, consecutive: bool },
    /// Battere il PB di `metric` che c'era alla creazione (`target`); la barra parte da
    /// `start`, il valore tipico di allora.
    Pb { metric: Kind, target: Ms, start: Option<f64> },
    /// Media di una giornata (DNF esclusi) sotto `target` con almeno `count` solve, per `days` giorni.
    DayMean { target: Ms, count: usize, days: usize, consecutive: bool },
    /// Almeno `pct`% di solve riuscite (senza DNF, o sotto `target`) in `count` tentativi di fila.
    Success { target: Option<Ms>, count: usize, pct: usize },
}

/// Tipo di obiettivo misurabile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Record,
    Count,
    Streak,
    Daily,
    Pb,
    DayMean,
    Success,
}

impl RuleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleKind::Record => "record",
            RuleKind::Count => "count",
            RuleKind::Streak => "streak",
            RuleKind::Daily => "daily",
            RuleKind::Pb => "pb",
            RuleKind::DayMean => "daymean",
            RuleKind::Success => "success",
        }
    }

    pub fn from_name(name: &str) -> Option<RuleKind> {
        use RuleKind::*;
        [Record, Count, Streak, Daily, Pb, DayMean, Success].into_iter().find(|k| k.as_str() == name)
    }
}

impl Rule {
    pub fn kind(&self) -> RuleKind {
        match self {
            Rule::Record { .. } => RuleKind::Record,
            Rule::Count { .. } => RuleKind::Count,
            Rule::Streak { .. } => RuleKind::Streak,
            Rule::Daily { .. } => RuleKind::Daily,
            Rule::Pb { .. } => RuleKind::Pb,
            Rule::DayMean { .. } => RuleKind::DayMean,
            Rule::Success { .. } => RuleKind::Success,
        }
    }

    /// Il tempo da battere, se la regola ne ha uno.
    pub fn target(&self) -> Option<Ms> {
        match *self {
            Rule::Record { target, .. } | Rule::Pb { target, .. } | Rule::DayMean { target, .. } => Some(target),
            Rule::Count { target, .. } | Rule::Streak { target, .. } | Rule::Daily { target, .. } | Rule::Success { target, .. } => target,
        }
    }
}

/// Un obiettivo con scadenza: un testo libero, oppure una regola misurabile.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub id: Uuid,
    /// Il testo degli obiettivi liberi; per quelli misurabili la frase viene da [`goal_text`].
    pub text: String,
    /// Creazione e scadenza, in millisecondi dall'epoca Unix.
    pub created: i64,
    pub deadline: i64,
    pub done: bool,
    /// Quando è stato completato.
    pub completed: Option<i64>,
    /// Scaduto e chiuso dall'utente: sta nell'archivio.
    pub archived: bool,
    /// Evento a cui appartiene (`None`: tutti gli eventi).
    pub event: Option<String>,
    /// Sessione, se vale solo lì.
    pub session: Option<SessionId>,
    /// `None` per gli obiettivi di solo testo.
    pub rule: Option<Rule>,
    pub period: GoalPeriod,
}

/// Perché un obiettivo non si può creare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalError {
    TextOrDuration,
    Record,
    Count,
    Streak,
    Daily,
    Pb,
    DayMean,
    Success,
    Target,
    Average,
    Duration,
    /// Nel periodo scelto ci sono solo questi giorni.
    NotEnoughDays(i64),
}

impl GoalError {
    pub fn message(self, lang: Lang) -> String {
        let (it, en) = match self {
            GoalError::TextOrDuration => {
                ("Scrivi un obiettivo e scegli una durata positiva.", "Enter a goal and choose a positive duration.")
            }
            GoalError::Record => ("Scegli un evento e un tempo da battere.", "Choose an event and a target time."),
            GoalError::Count => (
                "Scegli quante volte serve (con un tempo, anche l'evento).",
                "Choose how many repetitions are required (and an event if using a target time).",
            ),
            GoalError::Streak => {
                ("Scegli un evento e almeno 2 solve di fila.", "Choose an event and at least 2 consecutive solves.")
            }
            GoalError::Daily => (
                "Scegli quante solve al giorno e per quanti giorni (con un tempo, anche l'evento).",
                "Choose the daily solve count and number of days (and an event if using a target time).",
            ),
            GoalError::Pb => (
                "Scegli un evento con almeno un PB da battere per questa media.",
                "Choose an event with an existing PB for this average.",
            ),
            GoalError::DayMean => (
                "Scegli un evento, il tempo e quante solve servono almeno nella giornata.",
                "Choose an event, target time and minimum daily solve count.",
            ),
            GoalError::Success => (
                "Scegli un evento, almeno 2 tentativi e una percentuale da 1 a 100.",
                "Choose an event, at least 2 attempts and a percentage from 1 to 100.",
            ),
            GoalError::Target => ("Il tempo deve essere positivo.", "The time must be positive."),
            GoalError::Average => ("Media non valida (almeno 3 solve).", "Invalid average (at least 3 solves)."),
            GoalError::Duration => ("Scegli una durata positiva.", "Choose a positive duration."),
            GoalError::NotEnoughDays(days) => {
                return match lang {
                    Lang::It => format!("Nel periodo scelto ci sono solo {days} giorni."),
                    Lang::En => format!("There are only {days} days in the selected period."),
                };
            }
        };
        match lang {
            Lang::It => it.to_owned(),
            Lang::En => en.to_owned(),
        }
    }
}

impl fmt::Display for GoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(Lang::It))
    }
}

impl std::error::Error for GoalError {}

/// Obiettivo di solo testo con scadenza tra `duration` millisecondi. La sessione conta solo
/// se c'è anche l'evento.
pub fn new_goal(
    text: &str,
    duration: i64,
    now: i64,
    event: Option<&str>,
    session: Option<SessionId>,
) -> Result<Goal, GoalError> {
    let text = text.trim();
    if text.is_empty() || duration <= 0 {
        return Err(GoalError::TextOrDuration);
    }
    Ok(Goal {
        id: Uuid::now_v7(),
        text: text.to_owned(),
        created: now,
        deadline: now + duration,
        done: false,
        completed: None,
        archived: false,
        event: event.map(str::to_owned),
        session: session.filter(|_| event.is_some()),
        rule: None,
        period: GoalPeriod::Duration,
    })
}

/// Fine del periodo: la prossima mezzanotte, la fine della settimana (domenica) o del mese,
/// oppure `now + duration`.
pub fn period_deadline<Tz: TimeZone>(period: GoalPeriod, now: i64, duration: i64, tz: &Tz) -> i64 {
    let today = local_date(tz, now);
    let end = match period {
        GoalPeriod::Duration => return now + duration,
        GoalPeriod::Day => today + Days::new(1),
        GoalPeriod::Week => today + Days::new(7 - u64::from(today.weekday().num_days_from_monday())),
        GoalPeriod::Month => {
            let m = today.year() * 12 + today.month0() as i32 + 1;
            NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).expect("data valida")
        }
    };
    midnight_ms(tz, end)
}

/// Giorni di calendario toccati dal periodo, compreso quello di partenza.
pub fn goal_days_available<Tz: TimeZone>(now: i64, deadline: i64, tz: &Tz) -> i64 {
    let first = local_date(tz, now).num_days_from_ce();
    let last = local_date(tz, now.max(deadline - 1)).num_days_from_ce();
    i64::from(last - first) + 1
}

/// Sessioni in cui si misura l'obiettivo: quella indicata, o le sessioni normali dell'evento
/// (di tutti gli eventi se non ne ha uno).
pub fn goal_sessions<'a>(goal: &Goal, sessions: &[SessionRef<'a>]) -> Vec<SessionRef<'a>> {
    match goal.session {
        Some(id) => sessions.iter().filter(|s| s.id == id).copied().collect(),
        None => sessions
            .iter()
            .filter(|s| s.is_normal && goal.event.as_deref().is_none_or(|event| event == s.event))
            .copied()
            .collect(),
    }
}

/// Indici delle solve di una sessione fatte tra `since` e `until` (compresi).
fn bounds(st: &SessionStats, since: i64, until: i64) -> (usize, usize) {
    (st.dates().partition_point(|&d| d < since), st.dates().partition_point(|&d| d <= until))
}

/// Miglior `kind` tra le medie fatte tutte tra `since` e `until`; DNF se non ce n'è.
pub fn best_since(sessions: &[SessionRef<'_>], kind: Kind, since: i64, until: i64) -> Val {
    let mut best = Val::DNF;
    for s in sessions {
        let (first, last) = bounds(s.stats, since, until);
        let series = s.stats.series_or_compute(kind);
        let from = first + kind.size() - 1;
        if from < last {
            best = series[from..last].iter().copied().filter(|v| v.is_time()).fold(best, Val::min);
        }
    }
    best
}

/// "singolo" o il nome della media.
pub fn metric_label(metric: Kind, lang: Lang) -> String {
    match (metric, lang) {
        (Kind::Single, Lang::It) => "singolo".to_owned(),
        (Kind::Single, Lang::En) => "single".to_owned(),
        _ => metric.to_string(),
    }
}

/// " per 5 giorni di fila"; vuoto per un giorno solo, se non `always`.
fn days_text(days: usize, consecutive: bool, always: bool, lang: Lang) -> String {
    if days == 1 && !always {
        return String::new();
    }
    let (prefix, day, many, row) = match lang {
        Lang::It => (" per ", "giorno", "giorni", " di fila"),
        Lang::En => (" for ", "day", "days", " in a row"),
    };
    format!("{prefix}{days} {}{}", if days == 1 { day } else { many }, if consecutive && days > 1 { row } else { "" })
}

/// La frase di un obiettivo: "ao12 sotto 15.00", "10 ao5 sotto 12.00", "20 solve di fila senza
/// DNF"... `fmt` scrive i tempi. Per gli obiettivi di solo testo è il loro testo.
pub fn goal_text(goal: &Goal, fmt: &dyn Fn(Ms) -> String, lang: Lang) -> String {
    let Some(rule) = &goal.rule else { return goal.text.clone() };
    let it = lang == Lang::It;
    let under = match rule.target() {
        Some(target) if it => format!(" sotto {}", fmt(target)),
        Some(target) => format!(" under {}", fmt(target)),
        None => String::new(),
    };
    let mut text = match *rule {
        Rule::Record { metric, .. } => format!("{}{under}", metric_label(metric, lang)),
        Rule::Count { metric, count, .. } => {
            let what = if metric == Kind::Single { "solve".to_owned() } else { metric.to_string() };
            format!("{count} {what}{under}")
        }
        Rule::Streak { count, .. } => {
            let tail = if !under.is_empty() { under.as_str() } else if it { " senza DNF" } else { " without a DNF" };
            if it { format!("{count} solve di fila{tail}") } else { format!("{count} consecutive solves{tail}") }
        }
        Rule::Pb { metric, target, .. } => {
            let label = metric_label(metric, lang);
            if it { format!("Battere il PB {label} ({})", fmt(target)) } else { format!("Beat the {label} PB ({})", fmt(target)) }
        }
        Rule::Success { count, pct, .. } => {
            let how = if !under.is_empty() { under.trim() } else if it { "riuscite" } else { "successful" };
            if it {
                format!("{pct}% di solve {how} su {count} tentativi")
            } else {
                format!("{pct}% of solves {how} over {count} attempts")
            }
        }
        Rule::DayMean { count, days, consecutive, .. } => {
            let head = if it {
                format!("media della giornata{under} (almeno {count} solve)")
            } else {
                format!("daily mean{under} (at least {count} solves)")
            };
            head + &days_text(days, consecutive, false, lang)
        }
        Rule::Daily { count, days, consecutive, .. } => {
            let head = if it { format!("{count} solve{under} al giorno") } else { format!("{count} solves{under} per day") };
            head + &days_text(days, consecutive, true, lang)
        }
    };
    let period = match (goal.period, lang) {
        (GoalPeriod::Duration, _) => return text,
        (GoalPeriod::Day, Lang::It) => "oggi",
        (GoalPeriod::Week, Lang::It) => "questa settimana",
        (GoalPeriod::Month, Lang::It) => "questo mese",
        (GoalPeriod::Day, Lang::En) => "today",
        (GoalPeriod::Week, Lang::En) => "this week",
        (GoalPeriod::Month, Lang::En) => "this month",
    };
    text.push_str(&format!(" ({period})"));
    text
}

/// Quello che l'utente sceglie per un obiettivo misurabile.
#[derive(Clone, Debug, PartialEq)]
pub struct GoalSpec {
    pub kind: RuleKind,
    pub event: Option<String>,
    pub session: Option<SessionId>,
    pub period: GoalPeriod,
    /// Durata in millisecondi, per [`GoalPeriod::Duration`].
    pub duration: i64,
    pub metric: Kind,
    pub target: Option<Ms>,
    pub count: i64,
    /// Valore all'inizio, da cui parte la barra di record e PB.
    pub start: Option<f64>,
    pub days: i64,
    pub consecutive: bool,
    pub pct: i64,
}

impl GoalSpec {
    /// Le scelte predefinite: singolo, una volta, un giorno, 80%.
    pub fn new(kind: RuleKind, event: Option<&str>, period: GoalPeriod, duration: i64) -> GoalSpec {
        GoalSpec {
            kind,
            event: event.map(str::to_owned),
            session: None,
            period,
            duration,
            metric: Kind::Single,
            target: None,
            count: 1,
            start: None,
            days: 1,
            consecutive: false,
            pct: 80,
        }
    }
}

/// Crea un obiettivo misurabile, controllando che le scelte abbiano senso. Per "battere il PB"
/// `target` è il PB attuale (vedi [`pb_and_baseline`]).
pub fn new_measurable_goal<Tz: TimeZone>(spec: &GoalSpec, now: i64, tz: &Tz) -> Result<Goal, GoalError> {
    let GoalSpec { kind, target, count, days, pct, metric, .. } = *spec;
    let no_event = spec.event.as_deref().is_none_or(str::is_empty);
    let fail = |bad: bool, error: GoalError| if bad { Err(error) } else { Ok(()) };
    fail(kind == RuleKind::Record && (no_event || target.is_none_or(|t| t <= 0)), GoalError::Record)?;
    fail(kind == RuleKind::Count && (count < 1 || (target.is_some() && no_event)), GoalError::Count)?;
    fail(kind == RuleKind::Streak && (count < 2 || no_event), GoalError::Streak)?;
    fail(kind == RuleKind::Daily && (count < 1 || days < 1 || (target.is_some() && no_event)), GoalError::Daily)?;
    fail(kind == RuleKind::Pb && (no_event || target.is_none()), GoalError::Pb)?;
    fail(kind == RuleKind::DayMean && (no_event || target.is_none() || count < 1 || days < 1), GoalError::DayMean)?;
    fail(kind == RuleKind::Success && (no_event || count < 2 || !(1..=100).contains(&pct)), GoalError::Success)?;
    fail(target.is_some_and(|t| t <= 0), GoalError::Target)?;
    fail(metric != Kind::Single && metric.size() < 3, GoalError::Average)?;
    let deadline = period_deadline(spec.period, now, spec.duration, tz);
    fail(deadline <= now, GoalError::Duration)?;
    let by_day = matches!(kind, RuleKind::Daily | RuleKind::DayMean);
    let available = goal_days_available(now, deadline, tz);
    fail(by_day && days > available, GoalError::NotEnoughDays(available))?;

    let start = spec.start.filter(|s| s.is_finite());
    let (count, days, pct) = (count as usize, days as usize, pct as usize);
    let consecutive = spec.consecutive && days > 1;
    let rule = match kind {
        RuleKind::Record => Rule::Record { metric, target: target.expect("controllato"), start },
        RuleKind::Count => Rule::Count { metric, target, count },
        RuleKind::Streak => Rule::Streak { target, count },
        RuleKind::Daily => Rule::Daily { target, count, days, consecutive },
        RuleKind::Pb => Rule::Pb { metric, target: target.expect("controllato"), start },
        RuleKind::DayMean => Rule::DayMean { target: target.expect("controllato"), count, days, consecutive },
        RuleKind::Success => Rule::Success { target, count, pct },
    };
    Ok(Goal {
        id: Uuid::now_v7(),
        text: String::new(),
        created: now,
        deadline,
        done: false,
        completed: None,
        archived: false,
        event: spec.event.clone().filter(|e| !e.is_empty()),
        session: spec.session.filter(|_| !no_event),
        rule: Some(rule),
        period: spec.period,
    })
}

/// A che punto è un obiettivo misurabile.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// Da 0 a 1, per la barra.
    pub fraction: f64,
    pub reached: bool,
    pub detail: Detail,
}

/// Il valore raggiunto, secondo il tipo di obiettivo.
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    /// Record e PB: il migliore dalla creazione (DNF se non c'è ancora).
    Best(Val),
    /// Quante volte finora.
    Count(usize),
    /// La serie più lunga e quella ancora aperta.
    Streak { best: usize, current: usize },
    /// Giorni buoni che contano, giorni di fila ancora aperti, solve valide di oggi.
    Days { value: usize, current: usize, today: usize },
    /// Come `Days`, con la giornata migliore e la media e le solve di oggi (media: niente
    /// senza solve oggi, DNF con soli DNF).
    DayMean { value: usize, current: usize, best: Val, today_mean: Val, today_count: usize },
    /// Riuscite nella finestra migliore e nelle ultime, quante ne servono, tentativi fatti.
    Success { best: usize, current: usize, needed: usize, attempts: usize },
}

/// Tempi e date delle solve del periodo in tutte le sessioni, in ordine di data.
fn merged(scope: &[SessionRef<'_>], since: i64, until: i64) -> (Vec<Val>, Vec<i64>) {
    let mut all: Vec<(i64, Val)> = Vec::new();
    for s in scope {
        let (a, b) = bounds(s.stats, since, until);
        all.extend(s.stats.dates()[a..b].iter().copied().zip(s.stats.vals()[a..b].iter().copied()));
    }
    all.sort_by_key(|&(date, _)| date);
    (all.iter().map(|&(_, v)| v).collect(), all.iter().map(|&(d, _)| d).collect())
}

/// Va bene? Sotto il tempo, o (senza tempo) non DNF.
fn good(v: Val, target: Option<Ms>) -> bool {
    match target {
        Some(target) => v.ms().is_some_and(|ms| ms < target),
        None => v.is_time(),
    }
}

/// Quante finestre di `n` solve valide senza sovrapposizioni: `ok[i]` dice se la media che
/// finisce alla solve i va bene. Prendere sempre la prima disponibile dà il massimo.
fn separate_hits(ok: impl Iterator<Item = bool>, n: usize) -> usize {
    let (mut hits, mut free) = (0, 0);
    for (i, good) in ok.enumerate() {
        if good && i >= free {
            hits += 1;
            free = i + n;
        }
    }
    hits
}

/// Serie più lunga di valori veri e serie ancora aperta alla fine.
fn runs(ok: impl Iterator<Item = bool>) -> (usize, usize) {
    let (mut best, mut run) = (0, 0);
    for good in ok {
        run = if good { run + 1 } else { 0 };
        best = best.max(run);
    }
    (best, run)
}

fn ratio(value: usize, need: usize) -> f64 {
    (value as f64 / need as f64).min(1.0)
}

/// Avanzamento di un obiettivo misurabile (`None` per quelli di solo testo). Contano solo le
/// solve fatte tra la creazione e la scadenza. `today` è il giorno locale di oggi.
pub fn goal_progress<Tz: TimeZone>(
    goal: &Goal,
    sessions: &[SessionRef<'_>],
    millis: bool,
    today: i32,
    tz: &Tz,
) -> Option<Progress> {
    let rule = goal.rule.as_ref()?;
    let scope = goal_sessions(goal, sessions);
    let (since, until) = (goal.created, goal.deadline);
    let progress = match *rule {
        Rule::Record { metric, target, start } | Rule::Pb { metric, target, start } => {
            let best = best_since(&scope, metric, since, until);
            let reached = best.ms().is_some_and(|b| b < target);
            let fraction = match (reached, start, best.ms()) {
                (true, _, _) => 1.0,
                (false, Some(start), Some(best)) if start > target as f64 => {
                    ((start - best as f64) / (start - target as f64)).clamp(0.0, 1.0)
                }
                _ => 0.0,
            };
            Progress { fraction, reached, detail: Detail::Best(best) }
        }
        Rule::Count { metric, target, count } => {
            let mut done = 0;
            for s in &scope {
                let (a, b) = bounds(s.stats, since, until);
                if metric == Kind::Single {
                    // senza tempo contano tutte, anche i DNF
                    let vals = &s.stats.vals()[a..b];
                    done += if target.is_some() { vals.iter().filter(|&&v| good(v, target)).count() } else { vals.len() };
                } else {
                    let n = metric.size();
                    if b - a >= n {
                        let series = s.stats.series_or_compute(metric);
                        done += separate_hits(series[a + n - 1..b].iter().map(|&v| good(v, target)), n);
                    }
                }
            }
            Progress { fraction: ratio(done, count), reached: done >= count, detail: Detail::Count(done) }
        }
        Rule::Streak { target, count } => {
            let (vals, _) = merged(&scope, since, until);
            let (best, current) = runs(vals.iter().map(|&v| good(v, target)));
            Progress { fraction: ratio(best, count), reached: best >= count, detail: Detail::Streak { best, current } }
        }
        Rule::Success { target, count, pct } => {
            let (vals, _) = merged(&scope, since, until);
            let ok: Vec<bool> = vals.iter().map(|&v| good(v, target)).collect();
            success_progress(&ok, count, pct)
        }
        Rule::DayMean { target, count, days, consecutive } => {
            let (vals, dates) = merged(&scope, since, until);
            day_mean_progress(&vals, &local_days(&dates, tz), target, count, days, consecutive, millis, today)
        }
        Rule::Daily { target, count, days, consecutive } => {
            let (vals, dates) = merged(&scope, since, until);
            // senza tempo contano tutte le solve, anche i DNF
            let kept: Vec<i64> =
                vals.iter().zip(&dates).filter(|&(&v, _)| target.is_none() || good(v, target)).map(|(_, &d)| d).collect();
            let mut per_day: BTreeMap<i32, usize> = BTreeMap::new();
            for day in local_days(&kept, tz) {
                *per_day.entry(day).or_insert(0) += 1;
            }
            let good_days: Vec<i32> = per_day.iter().filter(|&(_, &n)| n >= count).map(|(&d, _)| d).collect();
            let (value, current) = day_progress(&good_days, consecutive, today);
            let today_count = per_day.get(&today).copied().unwrap_or(0);
            Progress {
                fraction: ratio(value, days),
                reached: value >= days,
                detail: Detail::Days { value, current, today: today_count },
            }
        }
    };
    Some(progress)
}

/// Giorni buoni che contano (tutti, o la serie di fila più lunga) e serie ancora aperta.
fn day_progress(good_days: &[i32], consecutive: bool, today: i32) -> (usize, usize) {
    if !consecutive {
        return (good_days.len(), 0);
    }
    let (mut run, mut best) = (0, 0);
    for (i, &day) in good_days.iter().enumerate() {
        run = if i > 0 && day == good_days[i - 1] + 1 { run + 1 } else { 1 };
        best = best.max(run);
    }
    // la serie è ancora viva se l'ultimo giorno buono è oggi o ieri
    let alive = good_days.last().is_some_and(|&last| last >= today - 1);
    (best, if alive { run } else { 0 })
}

/// Media di ogni giornata (DNF esclusi, arrotondata come le altre medie) con almeno `count` solve.
#[allow(clippy::too_many_arguments)] // i campi della regola, già separati
fn day_mean_progress(
    vals: &[Val],
    days_of: &[i32],
    target: Ms,
    count: usize,
    days: usize,
    consecutive: bool,
    millis: bool,
    today: i32,
) -> Progress {
    // per giorno: solve in tutto, somma e numero di quelle valide
    let mut per_day: BTreeMap<i32, (usize, i64, i64)> = BTreeMap::new();
    for (&v, &day) in vals.iter().zip(days_of) {
        let entry = per_day.entry(day).or_insert((0, 0, 0));
        entry.0 += 1;
        if let Some(ms) = v.ms() {
            entry.1 += ms;
            entry.2 += 1;
        }
    }
    let mean = |&(_, sum, ok): &(usize, i64, i64)| if ok > 0 { Val::time(round_avg(sum, ok, millis)) } else { Val::DNF };
    let full: Vec<(i32, Val)> = per_day.iter().filter(|(_, e)| e.0 >= count).map(|(&d, e)| (d, mean(e))).collect();
    let good_days: Vec<i32> = full.iter().filter(|(_, m)| m.ms().is_some_and(|ms| ms < target)).map(|&(d, _)| d).collect();
    let (value, current) = day_progress(&good_days, consecutive, today);
    Progress {
        fraction: ratio(value, days),
        reached: value >= days,
        detail: Detail::DayMean {
            value,
            current,
            best: full.iter().map(|&(_, m)| m).min().unwrap_or(Val::DNF),
            today_mean: per_day.get(&today).map_or(Val::NONE, mean),
            today_count: per_day.get(&today).map_or(0, |e| e.0),
        },
    }
}

/// Riuscite nella finestra migliore di `n` tentativi di fila e nelle ultime `n`, contro quelle
/// che servono per arrivare a `pct`%. Finché i tentativi sono meno di `n` conta tutto quello
/// che c'è, ma il traguardo vuole una finestra completa.
fn success_progress(ok: &[bool], n: usize, pct: usize) -> Progress {
    let needed = (pct * n).div_ceil(100);
    let (best, current, reached) = if ok.len() >= n {
        let mut window = ok[..n].iter().filter(|&&x| x).count();
        let mut best = window;
        for i in n..ok.len() {
            window = window + usize::from(ok[i]) - usize::from(ok[i - n]);
            best = best.max(window);
        }
        (best, window, best >= needed)
    } else {
        let all = ok.iter().filter(|&&x| x).count();
        (all, all, false)
    };
    let fraction = (best as f64 / needed as f64).min(if reached { 1.0 } else { 0.99 });
    Progress { fraction, reached, detail: Detail::Success { best, current, needed, attempts: ok.len() } }
}

/// PB di `metric` nelle sessioni e valore tipico recente (mediana degli ultimi
/// [`BASELINE_WINDOW`] valori validi, in ordine di data), da cui parte la barra di "battere il
/// PB". `None` se non c'è ancora nessun valore.
pub fn pb_and_baseline(sessions: &[SessionRef<'_>], metric: Kind) -> Option<(Ms, f64)> {
    let mut best: Option<Ms> = None;
    let mut recent: Vec<(i64, Ms)> = Vec::new();
    for s in sessions {
        let series = s.stats.series_or_compute(metric);
        let ok: Vec<(i64, Ms)> = s.stats.dates().iter().zip(series.iter()).filter_map(|(&d, v)| Some((d, v.ms()?))).collect();
        if let Some(min) = ok.iter().map(|&(_, v)| v).min() {
            best = Some(best.map_or(min, |b| b.min(min)));
            recent.extend_from_slice(&ok[ok.len().saturating_sub(BASELINE_WINDOW)..]);
        }
    }
    let best = best?;
    recent.sort_by_key(|&(date, _)| date);
    let mut last: Vec<Ms> = recent[recent.len().saturating_sub(BASELINE_WINDOW)..].iter().map(|&(_, v)| v).collect();
    last.sort_unstable();
    let m = last.len();
    let median = if m % 2 == 1 { last[m / 2] as f64 } else { (last[m / 2 - 1] + last[m / 2]) as f64 / 2.0 };
    Some((best, median))
}

/// Stato di un obiettivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalStatus {
    Active,
    Done,
    Expired,
}

/// In corso, completato o scaduto.
pub fn goal_status(goal: &Goal, now: i64) -> GoalStatus {
    if goal.done {
        GoalStatus::Done
    } else if now > goal.deadline {
        GoalStatus::Expired
    } else {
        GoalStatus::Active
    }
}

/// Dove si mostra un obiettivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalPlace {
    /// In corso.
    Active,
    /// Scaduto senza riuscirci: resta al suo posto con la scritta "Obiettivo non raggiunto"
    /// finché non lo si chiude.
    Missed,
    /// Completato, oppure scaduto e chiuso.
    Archive,
}

pub fn goal_place(goal: &Goal, now: i64) -> GoalPlace {
    match goal_status(goal, now) {
        GoalStatus::Active => GoalPlace::Active,
        GoalStatus::Expired if !goal.archived => GoalPlace::Missed,
        _ => GoalPlace::Archive,
    }
}

/// Versione dei dati degli obiettivi nei file dell'app Python.
pub const GOALS_VERSION: i64 = 2;

/// Dati di prima che gli obiettivi scaduti restassero al loro posto (`version` minore di
/// [`GOALS_VERSION`]): quelli già scaduti erano nell'archivio e ci restano.
pub fn migrate_goals(goals: &mut [Goal], version: i64, now: i64) {
    if version < GOALS_VERSION {
        for goal in goals.iter_mut().filter(|g| goal_status(g, now) == GoalStatus::Expired) {
            goal.archived = true;
        }
    }
}

/// Per l'archivio: quanto è durato un obiettivo completato (millisecondi) e che parte del
/// tempo a disposizione è avanzata (da 0 a 1). `None` se non si sa.
pub fn goal_archive_info(goal: &Goal) -> Option<(i64, f64)> {
    let done_at = goal.completed.filter(|_| goal.done)?;
    let total = goal.deadline - goal.created;
    let elapsed = (done_at - goal.created).max(0);
    let left = if total > 0 { (1.0 - elapsed as f64 / total as f64).max(0.0) } else { 0.0 };
    Some((elapsed, left))
}

/// L'obiettivo vale per questo evento e questa sessione?
pub fn goal_applies(goal: &Goal, event: &str, session: SessionId) -> bool {
    goal.event.as_deref().is_none_or(|e| e == event) && goal.session.is_none_or(|s| s == session)
}

/// Il conto alla rovescia: "2 g 03:04:05", "Completato", "Scaduto".
pub fn countdown(goal: &Goal, now: i64, lang: Lang) -> String {
    let it = lang == Lang::It;
    if goal.done {
        return if it { "Completato" } else { "Completed" }.to_owned();
    }
    let seconds = (goal.deadline - now + 999).div_euclid(1000).max(0);
    if seconds == 0 {
        return if it { "Scaduto" } else { "Expired" }.to_owned();
    }
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let clock = format!("{:02}:{:02}:{:02}", rest / 3600, rest % 3600 / 60, rest % 60);
    match days {
        0 => clock,
        _ if it => format!("{days} g {clock}"),
        _ => format!("{days} d {clock}"),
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
    /// " della sessione").
    pub fn message(&self, ever_label: &str, lang: Lang) -> String {
        let label = metric_label(self.kind, lang);
        match (&self.hit, lang) {
            (Hit::Pb, Lang::It) => format!("Nuovo PB {label}{ever_label}!"),
            (Hit::Pb, Lang::En) => format!("New {label} PB{ever_label}!"),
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
/// pareggio con il PB è PB2, mai un altro PB. La prima osservazione non produce notifiche.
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
        let hits: Vec<HitPeriod> =
            periods.iter().copied().filter(|&p| earlier(start_of(p)).min().is_some_and(|best| value < best)).collect();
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
