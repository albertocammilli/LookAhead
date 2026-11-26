//! Obiettivi misurabili, fatti come una frase da completare in tre parti indipendenti: che
//! cosa conta ([`Rule`]: fare solve, scendere sotto un tempo, battere il PB, una o più volte,
//! anche di fila), dove ([`Scope`]: tutti gli eventi, un evento, un set o un caso
//! dell'Algorithm trainer) e quando ([`When`]: una volta entro una scadenza o senza, oppure in
//! ogni giorno, settimana o mese per un numero di periodi di fila).
//!
//! Tutto il resto sono regole fisse, uguali per ogni obiettivo:
//!
//! - contano le solve fatte dal via: la creazione, oppure l'inizio del giorno, della settimana
//!   (da lunedì) o del mese di calendario in cui nasce un obiettivo periodico, che conta per
//!   intero;
//! - una media vale quando finisce (alla sua ultima solve) e conta solo se tutte le sue solve
//!   sono dal via in poi; contando più medie, due medie contate non hanno solve in comune;
//! - "sotto" è in senso stretto; un PB batte tutti i valori precedenti dello stesso posto, anche
//!   quelli di prima del via (il pari non è un PB, e il primo valore in assoluto non batte niente);
//! - di fila vuol dire solve consecutive nel posto scelto, anche tra sessioni diverse;
//! - un periodo è perso solo quando finisce: da lì l'obiettivo non si può più raggiungere;
//! - un obiettivo raggiunto resta raggiunto ([`Goal::completed`] lo segna chi chiama).
//!
//! I tempi sono `Val` e `Ms`; fuso e "adesso" arrivano sempre da fuori.

use std::borrow::Cow;
use std::fmt;

use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, TimeZone};
use uuid::Uuid;

use crate::calendar::{local_date, local_datetime, local_ms, midnight_ms};
use crate::model::{Lang, Session};
use crate::stats::{Kind, rolling_stat};
use crate::value::{Ms, Val};

/// Quanti valori recenti fanno la "forma" (la mediana), quella che muove la barra a ogni solve.
pub const FORM_WINDOW: usize = 12;
/// Quanti valori recenti fanno il valore tipico alla creazione, da cui parte la barra.
pub const TYPICAL_WINDOW: usize = 50;
/// Al massimo quante volte, e quanti periodi o unità di tempo.
pub const MAX_COUNT: usize = 100_000;
pub const MAX_SPAN: u32 = 1000;

/// Che cosa conta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Fare solve: tutte (`dnf`: anche i DNF) o solo quelle senza DNF.
    Solves { dnf: bool },
    /// La statistica sotto un tempo.
    Under(Ms),
    /// Un nuovo PB della statistica.
    Pb,
}

/// La regola di un obiettivo: in ogni periodo `count` volte `aim` con `stat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub aim: Aim,
    /// Il singolo, o una media (per "fare solve" sempre il singolo).
    pub stat: Kind,
    /// Quante volte in ogni periodo (almeno una).
    pub count: usize,
    /// Di fila: solo con il singolo, sotto un tempo o senza DNF.
    pub in_a_row: bool,
}

/// Dove contano le solve.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// Le sessioni normali di tutti gli eventi (solo per "fare solve").
    All,
    /// Le sessioni normali di un evento.
    Event(String),
    /// Le sessioni di allenamento di un set: tutti i suoi casi, o uno solo.
    Training { set: String, case: Option<String> },
}

/// Unità di tempo di scadenze e periodi.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Day,
    Week,
    Month,
}

impl Unit {
    pub fn as_str(self) -> &'static str {
        match self {
            Unit::Day => "day",
            Unit::Week => "week",
            Unit::Month => "month",
        }
    }

    pub fn from_name(name: &str) -> Option<Unit> {
        [Unit::Day, Unit::Week, Unit::Month].into_iter().find(|u| u.as_str() == name)
    }
}

/// Quando: il tempo che ci si dà.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Una volta sola, entro `n` unità da adesso (alla stessa ora); `None`: senza scadenza.
    Within(Option<(u32, Unit)>),
    /// In ognuno di `n` periodi di calendario di fila, a cominciare da quello di adesso.
    Every(Unit, u32),
}

/// Un obiettivo.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub id: Uuid,
    pub rule: Rule,
    pub scope: Scope,
    pub when: When,
    /// Creazione (millisecondi dall'epoca Unix).
    pub created: i64,
    /// Il via: le solve contano da qui.
    pub start: i64,
    /// La fine, esclusa; `None` senza scadenza.
    pub end: Option<i64>,
    /// Sotto un tempo e PB: il valore tipico della statistica alla creazione, da cui parte la
    /// barra (senza: il primo valore dopo il via).
    pub baseline: Option<f64>,
    /// Quando è stato raggiunto.
    pub completed: Option<i64>,
    /// Concluso (raggiunto o perso) e tolto dalla vista: sta nell'archivio.
    pub archived: bool,
}

/// Perché un obiettivo non si può creare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalError {
    /// Le volte vanno da 1 a [`MAX_COUNT`] (di fila almeno 2).
    Count,
    /// Il tempo deve essere positivo.
    Target,
    /// Una media vuole almeno 3 solve; "fare solve" vuole il singolo.
    Stat,
    /// Di fila solo con il singolo, sotto un tempo o senza DNF.
    InARow,
    /// Tutti gli eventi solo per "fare solve".
    AllEvents,
    /// Durata o periodi da 1 a [`MAX_SPAN`].
    Span,
    /// Per battere il PB serve un PB.
    NoPb,
}

impl GoalError {
    pub fn message(self, lang: Lang) -> &'static str {
        let (it, en) = match self {
            GoalError::Count => ("Scegli quante volte: da 1 in su (di fila, da 2).", "Choose how many times: 1 or more (in a row, 2 or more)."),
            GoalError::Target => ("Il tempo deve essere positivo.", "The time must be positive."),
            GoalError::Stat => ("Media non valida (almeno 3 solve).", "Invalid average (at least 3 solves)."),
            GoalError::InARow => ("Di fila vale solo per i singoli.", "In a row only works with singles."),
            GoalError::AllEvents => ("Scegli un evento: un tempo vale per un evento solo.", "Choose an event: a time belongs to one event."),
            GoalError::Span => ("Scegli una durata da 1 a 1000.", "Choose a duration from 1 to 1000."),
            GoalError::NoPb => ("Qui non c'è ancora un PB da battere.", "There is no PB to beat here yet."),
        };
        if lang == Lang::It { it } else { en }
    }
}

impl fmt::Display for GoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message(Lang::It))
    }
}

impl std::error::Error for GoalError {}

// ---------------------------------------------------------------------------------- calendario

/// Il primo giorno del periodo che contiene `date`: lo stesso giorno, il lunedì, il primo del mese.
fn period_first(date: NaiveDate, unit: Unit) -> NaiveDate {
    match unit {
        Unit::Day => date,
        Unit::Week => date - Days::new(u64::from(date.weekday().num_days_from_monday())),
        Unit::Month => date.with_day(1).expect("il primo del mese esiste"),
    }
}

fn add_date(date: NaiveDate, unit: Unit, n: u32) -> NaiveDate {
    let n64 = u64::from(n);
    match unit {
        Unit::Day => date.checked_add_days(Days::new(n64)),
        Unit::Week => date.checked_add_days(Days::new(7 * n64)),
        Unit::Month => date.checked_add_months(Months::new(n)),
    }
    .unwrap_or(NaiveDate::MAX)
}

fn add_datetime(at: NaiveDateTime, unit: Unit, n: u32) -> NaiveDateTime {
    let n64 = u64::from(n);
    match unit {
        Unit::Day => at.checked_add_days(Days::new(n64)),
        Unit::Week => at.checked_add_days(Days::new(7 * n64)),
        Unit::Month => at.checked_add_months(Months::new(n)),
    }
    .unwrap_or(NaiveDateTime::MAX)
}

/// Via e fine di un obiettivo creato `now`.
pub fn bounds<Tz: TimeZone>(when: When, now: i64, tz: &Tz) -> (i64, Option<i64>) {
    match when {
        When::Within(None) => (now, None),
        When::Within(Some((n, unit))) => (now, Some(local_ms(tz, add_datetime(local_datetime(tz, now), unit, n)))),
        When::Every(unit, n) => {
            let first = period_first(local_date(tz, now), unit);
            (midnight_ms(tz, first), Some(midnight_ms(tz, add_date(first, unit, n))))
        }
    }
}

/// I periodi di un obiettivo: uno solo (dal via alla fine) o uno per giorno, settimana, mese.
pub fn windows<Tz: TimeZone>(goal: &Goal, tz: &Tz) -> Vec<(i64, i64)> {
    match goal.when {
        When::Within(_) => vec![(goal.start, goal.end.unwrap_or(i64::MAX))],
        When::Every(unit, n) => {
            let first = local_date(tz, goal.start);
            (0..n).map(|i| (midnight_ms(tz, add_date(first, unit, i)), midnight_ms(tz, add_date(first, unit, i + 1)))).collect()
        }
    }
}

// ---------------------------------------------------------------------------------- valori

/// I valori di una statistica in una fila di solve (una sessione, o le solve di un set o di un
/// caso del trainer in ordine di data): un valore per solve, `NONE` finché la media non è piena.
struct Stream<'a> {
    dates: Cow<'a, [i64]>,
    vals: Cow<'a, [Val]>,
    size: usize,
}

impl Stream<'_> {
    /// Data della prima solve del valore `i`.
    fn first(&self, i: usize) -> i64 {
        self.dates[i + 1 - self.size]
    }

    /// Indici dei valori fatti tra `from` (compreso) e `to` (escluso).
    fn range(&self, from: i64, to: i64) -> std::ops::Range<usize> {
        let a = self.dates.partition_point(|&d| d < from).max(self.size - 1);
        let b = self.dates.partition_point(|&d| d < to);
        a..b.max(a)
    }
}

/// La sessione conta per il posto scelto?
pub fn in_scope(scope: &Scope, session: &Session) -> bool {
    match scope {
        Scope::All => session.is_normal(),
        Scope::Event(event) => session.is_normal() && session.event == *event,
        Scope::Training { set, .. } => !session.is_normal() && session.training.set == *set,
    }
}

/// Le file di valori di `stat` nel posto scelto.
fn streams<'a>(scope: &Scope, stat: Kind, sessions: &'a [Session], millis: bool) -> Vec<Stream<'a>> {
    let size = stat.size();
    match scope {
        Scope::All | Scope::Event(_) => sessions
            .iter()
            .filter(|s| in_scope(scope, s) && s.stats().len() >= size)
            .map(|s| Stream { dates: Cow::Borrowed(s.stats().dates()), vals: s.stats().series_or_compute(stat), size })
            .collect(),
        Scope::Training { case, .. } => {
            // le solve del set (o del caso) di tutte le sue sessioni, in ordine di data: le medie
            // di un caso sono fatte delle sole solve di quel caso
            let mut all: Vec<(i64, Val)> = Vec::new();
            for s in sessions.iter().filter(|s| in_scope(scope, s)) {
                for (solve, &value) in s.solves().iter().zip(s.stats().vals()) {
                    if case.as_deref().is_none_or(|c| c == solve.case) {
                        all.push((solve.date, value));
                    }
                }
            }
            if all.len() < size {
                return Vec::new();
            }
            all.sort_by_key(|&(date, _)| date);
            let singles: Vec<Val> = all.iter().map(|&(_, v)| v).collect();
            let vals = rolling_stat(&singles, stat, millis);
            vec![Stream { dates: Cow::Owned(all.into_iter().map(|(d, _)| d).collect()), vals: Cow::Owned(vals), size }]
        }
    }
}

fn median(values: &mut [Ms]) -> Option<f64> {
    values.sort_unstable();
    let m = values.len();
    match m {
        0 => None,
        _ if m % 2 == 1 => Some(values[m / 2] as f64),
        _ => Some((values[m / 2 - 1] + values[m / 2]) as f64 / 2.0),
    }
}

/// Mediana degli ultimi `window` valori validi in ordine di data, da tutte le file.
fn recent_median(streams: &[Stream<'_>], window: usize) -> Option<f64> {
    let mut recent: Vec<(i64, Ms)> = Vec::new();
    for s in streams {
        let ok = s.dates.iter().zip(s.vals.iter()).rev().filter_map(|(&d, v)| Some((d, v.ms()?))).take(window);
        recent.extend(ok);
    }
    recent.sort_by_key(|&(date, _)| date);
    let mut last: Vec<Ms> = recent[recent.len().saturating_sub(window)..].iter().map(|&(_, v)| v).collect();
    median(&mut last)
}

/// Il miglior valore valido fatto prima di `before`.
fn best_before(streams: &[Stream<'_>], before: i64) -> Option<Ms> {
    streams.iter().filter_map(|s| s.vals[..s.dates.partition_point(|&d| d < before)].iter().filter_map(|v| v.ms()).min()).min()
}

/// PB e valore tipico (mediana degli ultimi [`TYPICAL_WINDOW`] valori validi) di `stat` nel
/// posto scelto; `None` se non c'è ancora un valore.
pub fn pb_and_typical(scope: &Scope, stat: Kind, sessions: &[Session], millis: bool) -> Option<(Ms, f64)> {
    let streams = streams(scope, stat, sessions, millis);
    Some((best_before(&streams, i64::MAX)?, recent_median(&streams, TYPICAL_WINDOW)?))
}

/// Lo stesso di [`pb_and_typical`] su valori già calcolati: per ogni fila date e valori.
pub fn pb_and_typical_of(rows: &[(&[i64], &[Val])]) -> Option<(Ms, f64)> {
    let streams: Vec<Stream<'_>> =
        rows.iter().map(|&(dates, vals)| Stream { dates: Cow::Borrowed(dates), vals: Cow::Borrowed(vals), size: 1 }).collect();
    Some((best_before(&streams, i64::MAX)?, recent_median(&streams, TYPICAL_WINDOW)?))
}

// ---------------------------------------------------------------------------------- creazione

/// Crea un obiettivo controllando che la frase abbia senso; il valore tipico per la barra lo
/// calcola qui dalle solve.
pub fn new_goal<Tz: TimeZone>(
    rule: Rule,
    scope: Scope,
    when: When,
    sessions: &[Session],
    millis: bool,
    now: i64,
    tz: &Tz,
) -> Result<Goal, GoalError> {
    let Rule { aim, stat, count, in_a_row } = rule;
    let fail = |bad: bool, error: GoalError| if bad { Err(error) } else { Ok(()) };
    fail(!(1..=MAX_COUNT).contains(&count) || (in_a_row && count < 2), GoalError::Count)?;
    fail(matches!(aim, Aim::Under(t) if t <= 0), GoalError::Target)?;
    fail(stat != Kind::Single && (stat.size() < 3 || matches!(aim, Aim::Solves { .. })), GoalError::Stat)?;
    fail(in_a_row && (stat != Kind::Single || matches!(aim, Aim::Pb | Aim::Solves { dnf: true })), GoalError::InARow)?;
    fail(scope == Scope::All && !matches!(aim, Aim::Solves { .. }), GoalError::AllEvents)?;
    let span = match when {
        When::Within(None) => 1,
        When::Within(Some((n, _))) | When::Every(_, n) => n,
    };
    fail(!(1..=MAX_SPAN).contains(&span), GoalError::Span)?;
    let (start, end) = bounds(when, now, tz);
    let baseline = match aim {
        Aim::Solves { .. } => None,
        Aim::Under(_) | Aim::Pb => {
            let streams = streams(&scope, stat, sessions, millis);
            fail(aim == Aim::Pb && best_before(&streams, start).is_none(), GoalError::NoPb)?;
            recent_median(&streams, TYPICAL_WINDOW)
        }
    };
    Ok(Goal { id: Uuid::now_v7(), rule, scope, when, created: now, start, end, baseline, completed: None, archived: false })
}

/// Lo stesso obiettivo di nuovo da adesso ("Riprova"), con il valore tipico di adesso.
pub fn restarted<Tz: TimeZone>(goal: &Goal, sessions: &[Session], millis: bool, now: i64, tz: &Tz) -> Goal {
    let (start, end) = bounds(goal.when, now, tz);
    let baseline = match goal.rule.aim {
        Aim::Solves { .. } => None,
        _ => recent_median(&streams(&goal.scope, goal.rule.stat, sessions, millis), TYPICAL_WINDOW),
    };
    Goal { created: now, start, end, baseline, completed: None, archived: false, ..goal.clone() }
}

// ---------------------------------------------------------------------------------- avanzamento

/// Lo stato di un periodo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowState {
    /// Riuscito.
    Passed,
    /// Finito senza riuscirci.
    Failed,
    /// Quello di adesso, non ancora riuscito.
    Open,
    /// Non ancora cominciato.
    Future,
}

/// I numeri del periodo di adesso (o dell'ultimo).
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    /// Una volta sotto un tempo o un PB: il migliore dal via (DNF se nessuno), la forma
    /// (mediana degli ultimi [`FORM_WINDOW`] valori) e il tempo da battere.
    Best { best: Val, form: Option<f64>, target: Option<Ms> },
    /// Quante volte su quante.
    Count { done: usize, need: usize },
    /// Di fila: la serie più lunga, quella aperta, quante ne servono.
    Row { best: usize, current: usize, need: usize },
}

/// A che punto è un obiettivo. Le due frazioni vanno da 0 a 1: `best` è quello che conta e non
/// torna mai indietro, `now` è dove si è adesso (la forma, la serie aperta) e si muove a ogni
/// solve. Così la barra di un record non sta ferma finché non lo si batte.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub reached: bool,
    /// Non si può più raggiungere: un periodo è finito male, o la scadenza è passata.
    pub failed: bool,
    pub best: f64,
    pub now: f64,
    /// Con un obiettivo periodico, ogni periodo; vuoto altrimenti.
    pub windows: Vec<WindowState>,
    /// Il periodo di adesso (con un obiettivo periodico ancora in corso).
    pub current: Option<usize>,
    /// Del periodo di adesso, con le sue frazioni.
    pub current_best: f64,
    pub current_now: f64,
    pub detail: Detail,
}

/// Un valore da contare: quando finisce, se tutte le sue solve sono dal via, la fila e la
/// posizione (per non contare due medie con solve in comune), se è un PB.
struct Item {
    date: i64,
    countable: bool,
    val: Val,
    stream: usize,
    index: usize,
    pb: bool,
}

/// I valori dal via in poi, in ordine di data, con il segno dei PB. `prior` è il miglior valore
/// di prima del via.
fn items(streams: &[Stream<'_>], start: i64, end: i64, prior: Option<Ms>) -> Vec<Item> {
    let mut out = Vec::new();
    for (k, s) in streams.iter().enumerate() {
        for i in s.range(start, end) {
            if s.vals[i] == Val::NONE {
                continue;
            }
            out.push(Item { date: s.dates[i], countable: s.first(i) >= start, val: s.vals[i], stream: k, index: i, pb: false });
        }
    }
    out.sort_by_key(|item| item.date);
    let mut running = prior;
    for item in &mut out {
        if let Some(ms) = item.val.ms() {
            item.pb = running.is_some_and(|r| ms < r);
            running = Some(running.map_or(ms, |r| r.min(ms)));
        }
    }
    out
}

/// Quanto manca su una scala da `from` (0) a `target` (1).
fn scale(value: Option<f64>, from: Option<f64>, target: Option<Ms>) -> f64 {
    match (value, from, target) {
        (Some(v), Some(from), Some(t)) if from > t as f64 => ((from - v) / (from - t as f64)).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

struct WindowEval {
    passed: bool,
    best: f64,
    now: f64,
    detail: Detail,
}

/// Un periodo: i suoi valori (`list`, in ordine di data) contro la regola.
fn evaluate(rule: Rule, list: &[&Item], target: Option<Ms>, from: Option<f64>, form: Option<f64>) -> WindowEval {
    let good = |item: &Item| match rule.aim {
        Aim::Solves { dnf: true } => true,
        Aim::Solves { dnf: false } => item.val.is_time(),
        Aim::Under(t) => item.val.ms().is_some_and(|ms| ms < t),
        Aim::Pb => item.pb,
    };
    let need = rule.count;
    if rule.in_a_row {
        let (mut best, mut run) = (0, 0);
        for item in list {
            run = if good(item) { run + 1 } else { 0 };
            best = best.max(run);
        }
        let ratio = |n: usize| (n as f64 / need as f64).min(1.0);
        return WindowEval { passed: best >= need, best: ratio(best), now: ratio(run), detail: Detail::Row { best, current: run, need } };
    }
    if need == 1 && matches!(rule.aim, Aim::Under(_) | Aim::Pb) {
        let passed = list.iter().any(|i| good(i));
        let best = list.iter().filter_map(|i| i.val.ms()).min();
        let best_val = best.map_or(Val::DNF, Val::time);
        return WindowEval {
            passed,
            best: if passed { 1.0 } else { scale(best.map(|b| b as f64), from, target) },
            now: scale(form, from, target),
            detail: Detail::Best { best: best_val, form, target },
        };
    }
    // due medie contate non hanno solve in comune: prendere sempre la prima buona dà il massimo
    let size = rule.stat.size();
    let mut free: Vec<(usize, usize)> = Vec::new();
    let mut done = 0;
    for item in list.iter().filter(|i| good(i)) {
        let at = free.iter().position(|&(s, _)| s == item.stream);
        if at.is_none_or(|k| item.index >= free[k].1) {
            done += 1;
            match at {
                Some(k) => free[k].1 = item.index + size,
                None => free.push((item.stream, item.index + size)),
            }
        }
    }
    let ratio = (done as f64 / need as f64).min(1.0);
    WindowEval { passed: done >= need, best: ratio, now: ratio, detail: Detail::Count { done, need } }
}

/// A che punto è un obiettivo adesso (`now`): sempre ricalcolato dalle solve.
pub fn progress<Tz: TimeZone>(goal: &Goal, sessions: &[Session], millis: bool, now: i64, tz: &Tz) -> Progress {
    let streams = streams(&goal.scope, goal.rule.stat, sessions, millis);
    let end = goal.end.unwrap_or(i64::MAX);
    let prior = best_before(&streams, goal.start);
    let all = items(&streams, goal.start, end, prior);
    let countable: Vec<&Item> = all.iter().filter(|i| i.countable).collect();
    let record = goal.rule.count == 1 && !goal.rule.in_a_row && matches!(goal.rule.aim, Aim::Under(_) | Aim::Pb);
    let form = if record { recent_median(&streams, FORM_WINDOW) } else { None };
    // la barra parte dal valore tipico della creazione, o dal primo valore dopo il via
    let first = countable.iter().find_map(|i| i.val.ms()).map(|ms| ms as f64);
    let from = goal.baseline.or(first);
    // il PB da battere all'inizio di un periodo: il migliore di tutto quello che c'era prima
    let pb_at = |at: i64| -> Option<Ms> {
        let later = all.iter().filter(|i| i.date < at).filter_map(|i| i.val.ms()).min();
        match (prior, later) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    };
    let target_at = |at: i64| match goal.rule.aim {
        Aim::Under(t) => Some(t),
        Aim::Pb => pb_at(at),
        Aim::Solves { .. } => None,
    };
    let ranges = windows(goal, tz);
    let periodic = matches!(goal.when, When::Every(..));
    let mut states = Vec::with_capacity(ranges.len());
    let mut current = None;
    let mut detail = None;
    let (mut current_best, mut current_now) = (0.0, 0.0);
    for (k, &(a, b)) in ranges.iter().enumerate() {
        if now < a {
            states.push(WindowState::Future);
            continue;
        }
        let list: Vec<&Item> = countable.iter().copied().filter(|i| i.date >= a && i.date < b).collect();
        let eval = evaluate(goal.rule, &list, target_at(a), from, form);
        let open = now < b;
        states.push(match (eval.passed, open) {
            (true, _) => WindowState::Passed,
            (false, true) => WindowState::Open,
            (false, false) => WindowState::Failed,
        });
        if open || detail.is_none() || k + 1 == ranges.len() || !periodic {
            detail = Some(eval.detail);
            (current_best, current_now) = (eval.best, eval.now);
            if open {
                current = Some(k);
            }
        }
        if open {
            break;
        }
    }
    while states.len() < ranges.len() {
        states.push(WindowState::Future);
    }
    let passed = states.iter().filter(|s| **s == WindowState::Passed).count();
    let n = ranges.len().max(1) as f64;
    let reached = passed == ranges.len();
    let failed = !reached && states.contains(&WindowState::Failed);
    let open = current.is_some_and(|k| states[k] == WindowState::Open);
    let (best, now_fraction) = if open {
        ((passed as f64 + current_best) / n, (passed as f64 + current_now) / n)
    } else if reached {
        (1.0, 1.0)
    } else {
        let p = passed as f64 / n;
        (p.max(if periodic { 0.0 } else { current_best }), p.max(if periodic { 0.0 } else { current_now }))
    };
    let detail = detail.unwrap_or(match goal.rule {
        Rule { in_a_row: true, count, .. } => Detail::Row { best: 0, current: 0, need: count },
        _ if record => Detail::Best { best: Val::DNF, form, target: target_at(goal.start) },
        Rule { count, .. } => Detail::Count { done: 0, need: count },
    });
    Progress {
        reached,
        failed,
        best,
        now: now_fraction,
        windows: if periodic { states } else { Vec::new() },
        current: if periodic { current } else { None },
        current_best,
        current_now,
        detail,
    }
}

// ---------------------------------------------------------------------------------- posto

/// Dove si mostra un obiettivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalPlace {
    /// In corso.
    Active,
    /// Raggiunto: resta al suo posto, dorato, finché non lo si archivia.
    Done,
    /// Non più raggiungibile: resta al suo posto finché non lo si archivia.
    Missed,
    /// Archiviato.
    Archive,
}

pub fn goal_place(goal: &Goal, progress: &Progress) -> GoalPlace {
    if goal.archived {
        GoalPlace::Archive
    } else if goal.completed.is_some() || progress.reached {
        GoalPlace::Done
    } else if progress.failed {
        GoalPlace::Missed
    } else {
        GoalPlace::Active
    }
}

/// L'obiettivo riguarda la sessione aperta? Tutti gli eventi solo nelle sessioni normali.
pub fn goal_applies(goal: &Goal, session: &Session) -> bool {
    match &goal.scope {
        Scope::Training { case: Some(case), .. } => in_scope(&goal.scope, session) && session.training.cases.contains(case),
        scope => in_scope(scope, session),
    }
}

/// Il conto alla rovescia di `left` millisecondi: "2 g 03:04:05", "03:04:05".
pub fn countdown(left: i64, lang: Lang) -> String {
    let seconds = (left + 999).div_euclid(1000).max(0);
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let clock = format!("{:02}:{:02}:{:02}", rest / 3600, rest % 3600 / 60, rest % 60);
    match (days, lang) {
        (0, _) => clock,
        (_, Lang::It) => format!("{days} g {clock}"),
        (_, Lang::En) => format!("{days} d {clock}"),
    }
}

// ---------------------------------------------------------------------------------- dati di prima

/// Un obiettivo dei dati di prima (app Python e prime versioni della nuova app), con i campi
/// che servono a convertirlo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OldGoal {
    /// `record`, `pb`, `count`, `streak`, `daily`, `daymean`, `success`; `None`: solo testo.
    pub kind: Option<String>,
    pub metric: Option<Kind>,
    pub target: Option<Ms>,
    pub count: usize,
    pub start: Option<f64>,
    pub event: Option<String>,
    pub created: i64,
    pub deadline: i64,
    pub done: bool,
    pub completed: Option<i64>,
    pub archived: bool,
}

/// I tipi di prima che hanno ancora un senso diventano obiettivi di adesso, con la loro
/// scadenza: record e PB (una volta), più volte e di fila. Gli obiettivi di solo testo, quelli
/// giornalieri, la media della giornata e la percentuale di successo si lasciano (`None`), come
/// quelli senza evento che non sono "fare solve". La sessione, se c'era, diventa il suo evento.
pub fn from_old(old: &OldGoal, id: Uuid) -> Option<Goal> {
    let metric = old.metric.unwrap_or(Kind::Single);
    let rule = match (old.kind.as_deref()?, old.target) {
        ("record", Some(t)) => Rule { aim: Aim::Under(t), stat: metric, count: 1, in_a_row: false },
        ("pb", _) => Rule { aim: Aim::Pb, stat: metric, count: 1, in_a_row: false },
        ("count", Some(t)) => Rule { aim: Aim::Under(t), stat: metric, count: old.count, in_a_row: false },
        ("count", None) if metric == Kind::Single => Rule { aim: Aim::Solves { dnf: true }, stat: metric, count: old.count, in_a_row: false },
        ("streak", Some(t)) => Rule { aim: Aim::Under(t), stat: Kind::Single, count: old.count, in_a_row: true },
        ("streak", None) => Rule { aim: Aim::Solves { dnf: false }, stat: Kind::Single, count: old.count, in_a_row: true },
        _ => return None,
    };
    let valid = rule.count >= 1 && (!rule.in_a_row || rule.count >= 2) && (rule.stat == Kind::Single || rule.stat.size() >= 3);
    let scope = match &old.event {
        Some(event) => Scope::Event(event.clone()),
        None if matches!(rule.aim, Aim::Solves { .. }) => Scope::All,
        None => return None,
    };
    if !valid || old.deadline <= old.created {
        return None;
    }
    // la durata in giorni (per "Riprova"), almeno uno
    let days = ((old.deadline - old.created) as f64 / 86_400_000.0).round().clamp(1.0, f64::from(MAX_SPAN)) as u32;
    Some(Goal {
        id,
        rule,
        scope,
        when: When::Within(Some((days, Unit::Day))),
        created: old.created,
        start: old.created,
        end: Some(old.deadline),
        baseline: old.start,
        // raggiunto senza data: vale la creazione
        completed: old.done.then(|| old.completed.unwrap_or(old.created)),
        archived: old.archived,
    })
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;
    use crate::model::{SessionKind, Solve, Training};
    use crate::value::Penalty;

    const H: i64 = 3_600_000;
    const D: i64 = 24 * H;
    /// Lunedì 2 novembre 2026, 00:00 UTC.
    const MON: i64 = 1_793_577_600_000;

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn session(event: &str, solves: &[(i64, i64)]) -> Session {
        // un tempo negativo è un DNF
        let list = solves.iter().map(|&(raw, date)| Solve::new(raw.abs(), if raw < 0 { Penalty::Dnf } else { Penalty::Ok }, "", date)).collect();
        Session::new("s", event, 0, false).with_solves(list)
    }

    fn rule(aim: Aim, stat: Kind, count: usize, in_a_row: bool) -> Rule {
        Rule { aim, stat, count, in_a_row }
    }

    fn goal(rule: Rule, when: When, sessions: &[Session], now: i64) -> Goal {
        new_goal(rule, Scope::Event("333".into()), when, sessions, false, now, &utc()).unwrap()
    }

    #[test]
    fn lunedi_di_prova() {
        let d = local_date(&utc(), MON);
        assert_eq!(d.weekday(), chrono::Weekday::Mon);
    }

    #[test]
    fn scadenze_e_periodi() {
        let tz = utc();
        // mercoledì alle 15
        let now = MON + 2 * D + 15 * H;
        assert_eq!(bounds(When::Within(None), now, &tz), (now, None));
        assert_eq!(bounds(When::Within(Some((2, Unit::Week))), now, &tz), (now, Some(now + 14 * D)));
        assert_eq!(bounds(When::Every(Unit::Day, 7), now, &tz), (MON + 2 * D, Some(MON + 9 * D)));
        // la settimana di adesso conta per intero, da lunedì
        assert_eq!(bounds(When::Every(Unit::Week, 2), now, &tz), (MON, Some(MON + 14 * D)));
        // dal primo del mese: novembre e dicembre
        let (start, end) = bounds(When::Every(Unit::Month, 2), now, &tz);
        assert_eq!((local_date(&tz, start).day(), local_date(&tz, end.unwrap()).month()), (1, 1));
        // un mese da adesso: alla stessa ora
        let (_, end) = bounds(When::Within(Some((1, Unit::Month))), now, &tz);
        assert_eq!(local_datetime(&tz, end.unwrap()).date(), NaiveDate::from_ymd_opt(2026, 12, 4).unwrap());
    }

    #[test]
    fn frasi_che_non_hanno_senso() {
        let s = [session("333", &[(12_000, MON)])];
        let make = |r: Rule, scope: Scope, when: When| new_goal(r, scope, when, &s, false, MON + D, &utc()).map(|_| ());
        let ev = || Scope::Event("333".into());
        let once = When::Within(None);
        assert_eq!(make(rule(Aim::Solves { dnf: true }, Kind::Single, 0, false), ev(), once), Err(GoalError::Count));
        assert_eq!(make(rule(Aim::Under(12_000), Kind::Single, 1, true), ev(), once), Err(GoalError::Count));
        assert_eq!(make(rule(Aim::Under(0), Kind::Single, 1, false), ev(), once), Err(GoalError::Target));
        assert_eq!(make(rule(Aim::Under(9_000), Kind::Ao(2), 1, false), ev(), once), Err(GoalError::Stat));
        assert_eq!(make(rule(Aim::Solves { dnf: true }, Kind::Ao(5), 3, false), ev(), once), Err(GoalError::Stat));
        assert_eq!(make(rule(Aim::Under(9_000), Kind::Ao(5), 3, true), ev(), once), Err(GoalError::InARow));
        assert_eq!(make(rule(Aim::Pb, Kind::Single, 3, true), ev(), once), Err(GoalError::InARow));
        assert_eq!(make(rule(Aim::Solves { dnf: true }, Kind::Single, 3, true), ev(), once), Err(GoalError::InARow));
        assert_eq!(make(rule(Aim::Under(9_000), Kind::Single, 1, false), Scope::All, once), Err(GoalError::AllEvents));
        assert_eq!(make(rule(Aim::Solves { dnf: true }, Kind::Single, 5, false), ev(), When::Every(Unit::Day, 0)), Err(GoalError::Span));
        assert_eq!(make(rule(Aim::Pb, Kind::Ao(5), 1, false), ev(), once), Err(GoalError::NoPb));
        assert_eq!(make(rule(Aim::Pb, Kind::Single, 1, false), ev(), once), Ok(()));
        assert_eq!(make(rule(Aim::Solves { dnf: false }, Kind::Single, 5, true), Scope::All, once), Ok(()));
    }

    #[test]
    fn sotto_un_tempo_una_volta_la_barra_si_muove() {
        // prima: dieci solve da 15 secondi (il valore tipico)
        let before: Vec<(i64, i64)> = (0..10).map(|i| (15_000, MON + i * H)).collect();
        let mut s = vec![session("333", &before)];
        let g = goal(rule(Aim::Under(12_000), Kind::Single, 1, false), When::Within(Some((1, Unit::Week))), &s, MON + D);
        assert_eq!(g.baseline, Some(15_000.0));
        let p = progress(&g, &s, false, MON + D, &utc());
        assert_eq!((p.reached, p.failed, p.best, p.now), (false, false, 0.0, 0.0));
        // un 13.50: metà strada; la forma (mediana delle ultime 12) è ancora 15
        let mut all = before.clone();
        all.push((13_500, MON + D + H));
        s[0] = session("333", &all);
        let p = progress(&g, &s, false, MON + D + 2 * H, &utc());
        assert!((p.best - 0.5).abs() < 1e-9 && p.now == 0.0, "{p:?}");
        // tante solve da 13: la forma scende e "adesso" si muove anche senza un record nuovo
        all.extend((0..12).map(|i| (13_000, MON + D + 3 * H + i * 60_000)));
        s[0] = session("333", &all);
        let p = progress(&g, &s, false, MON + D + 4 * H, &utc());
        assert!((p.now - 2.0 / 3.0).abs() < 1e-9, "{p:?}");
        assert!(matches!(p.detail, Detail::Best { best, target: Some(12_000), .. } if best == Val::time(13_000)));
        // 12.00 non basta (sotto in senso stretto), 11.99 sì
        all.push((12_000, MON + D + 5 * H));
        s[0] = session("333", &all);
        assert!(!progress(&g, &s, false, MON + D + 6 * H, &utc()).reached);
        all.push((11_990, MON + D + 6 * H));
        s[0] = session("333", &all);
        let p = progress(&g, &s, false, MON + D + 7 * H, &utc());
        assert!(p.reached && p.best == 1.0 && !p.failed);
        // la scadenza passa senza riuscirci: perso
        let late = goal(rule(Aim::Under(9_000), Kind::Single, 1, false), When::Within(Some((1, Unit::Day))), &s, MON + D);
        let p = progress(&late, &s, false, MON + 3 * D, &utc());
        assert!(p.failed && !p.reached);
        assert_eq!(goal_place(&late, &p), GoalPlace::Missed);
    }

    #[test]
    fn contano_solo_le_solve_dal_via_e_le_medie_intere() {
        // un ao5 a cavallo del via non conta
        let solves: Vec<(i64, i64)> = (0..9).map(|i| (10_000, MON + i * H)).collect();
        let s = [session("333", &solves)];
        let g = goal(rule(Aim::Under(11_000), Kind::Ao(5), 1, false), When::Within(None), &s, MON + 2 * H + 1);
        // dopo il via: solve 3..8 (sei), quindi due ao5 interi (quelli che finiscono a 7 e 8)
        let p = progress(&g, &s, false, MON + D, &utc());
        assert!(p.reached);
        let two = goal(rule(Aim::Under(11_000), Kind::Ao(5), 2, false), When::Within(None), &s, MON + 2 * H + 1);
        // due ao5 senza solve in comune ne vogliono dieci
        let p = progress(&two, &s, false, MON + D, &utc());
        assert_eq!(p.detail, Detail::Count { done: 1, need: 2 });
        assert!(!p.reached && !p.failed);
    }

    #[test]
    fn di_fila_anche_tra_sessioni() {
        let a = session("333", &[(11_000, MON + H), (11_500, MON + 2 * H)]);
        let b = session("333", &[(11_800, MON + 3 * H), (12_500, MON + 4 * H), (11_000, MON + 5 * H)]);
        let s = [a, b];
        let g = goal(rule(Aim::Under(12_000), Kind::Single, 3, true), When::Within(None), &s, MON);
        let p = progress(&g, &s, false, MON + D, &utc());
        assert!(p.reached);
        let g4 = goal(rule(Aim::Under(12_000), Kind::Single, 4, true), When::Within(None), &s, MON);
        let p = progress(&g4, &s, false, MON + D, &utc());
        assert_eq!(p.detail, Detail::Row { best: 3, current: 1, need: 4 });
        assert!((p.best - 0.75).abs() < 1e-9 && (p.now - 0.25).abs() < 1e-9);
        // senza DNF di fila
        let d = [session("333", &[(9_000, MON + H), (-1, MON + 2 * H), (9_000, MON + 3 * H)])];
        let g = goal(rule(Aim::Solves { dnf: false }, Kind::Single, 2, true), When::Within(None), &d, MON);
        assert!(!progress(&g, &d, false, MON + D, &utc()).reached);
    }

    #[test]
    fn ogni_giorno_per_una_settimana() {
        let tz = utc();
        // creato mercoledì alle 18 dopo 30 solve: il giorno conta per intero
        let mut list: Vec<(i64, i64)> = (0..30).map(|i| (20_000, MON + 2 * D + 9 * H + i * 60_000)).collect();
        let mut s = vec![session("333", &list)];
        let g = goal(rule(Aim::Solves { dnf: true }, Kind::Single, 50, false), When::Every(Unit::Day, 3), &s, MON + 2 * D + 18 * H);
        assert_eq!((g.start, g.end), (MON + 2 * D, Some(MON + 5 * D)));
        let p = progress(&g, &s, false, MON + 2 * D + 18 * H, &tz);
        assert_eq!(p.windows, vec![WindowState::Open, WindowState::Future, WindowState::Future]);
        assert_eq!((p.current, p.detail.clone()), (Some(0), Detail::Count { done: 30, need: 50 }));
        assert!((p.best - 0.2).abs() < 1e-9);
        // 20 in più: il primo giorno è fatto
        list.extend((0..20).map(|i| (20_000, MON + 2 * D + 19 * H + i * 60_000)));
        s[0] = session("333", &list);
        let p = progress(&g, &s, false, MON + 2 * D + 20 * H, &tz);
        assert_eq!(p.windows[0], WindowState::Passed);
        assert!((p.best - 1.0 / 3.0).abs() < 1e-9);
        // il giorno dopo passa senza solve: perso subito, prima della fine
        let p = progress(&g, &s, false, MON + 4 * D + H, &tz);
        assert_eq!(p.windows, vec![WindowState::Passed, WindowState::Failed, WindowState::Open]);
        assert!(p.failed && !p.reached);
        // a periodo ancora aperto non è perso
        let p = progress(&g, &s, false, MON + 3 * D + 23 * H, &tz);
        assert!(!p.failed);
        assert_eq!(p.current, Some(1));
    }

    #[test]
    fn battere_il_pb_una_volta_al_mese() {
        let tz = utc();
        let base = MON - 40 * D;
        let mut list = vec![(12_000, base), (11_000, base + H)];
        let mut s = vec![session("333", &list)];
        let g = goal(rule(Aim::Pb, Kind::Single, 1, false), When::Every(Unit::Month, 2), &s, MON + D);
        // novembre: il PB da battere è 11.00; il pari non conta
        list.push((11_000, MON + 2 * D));
        s[0] = session("333", &list);
        let p = progress(&g, &s, false, MON + 3 * D, &tz);
        assert_eq!(p.windows[0], WindowState::Open);
        assert!(matches!(p.detail, Detail::Best { target: Some(11_000), .. }));
        list.push((10_900, MON + 3 * D));
        s[0] = session("333", &list);
        let p = progress(&g, &s, false, MON + 4 * D, &tz);
        assert_eq!(p.windows, vec![WindowState::Passed, WindowState::Future]);
        // dicembre: adesso il PB da battere è 10.90
        let dec = midnight_ms(&tz, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        let p = progress(&g, &s, false, dec + H, &tz);
        assert!(matches!(p.detail, Detail::Best { target: Some(10_900), .. }), "{p:?}");
        list.push((10_800, dec + 2 * H));
        s[0] = session("333", &list);
        let p = progress(&g, &s, false, dec + 3 * H, &tz);
        assert!(p.reached);
        // tre PB entro un mese: ognuno batte il precedente
        let many = goal(rule(Aim::Pb, Kind::Single, 3, false), When::Within(Some((2, Unit::Month))), &s, MON + D);
        let p = progress(&many, &s, false, dec + 3 * H, &tz);
        assert_eq!(p.detail, Detail::Count { done: 2, need: 3 });
    }

    #[test]
    fn trainer_un_caso_solo() {
        let mut training = Session::new("t", "333", 0, false);
        training.kind = SessionKind::Training;
        training.training = Training { set: "pll".into(), cases: vec!["pll_T".into(), "pll_Ua".into()] };
        let mut solves = Vec::new();
        for i in 0..10 {
            let mut solve = Solve::new(if i % 2 == 0 { 1_400 } else { 3_000 }, Penalty::Ok, "", MON + i * 60_000);
            solve.case = if i % 2 == 0 { "pll_T".into() } else { "pll_Ua".into() };
            solves.push(solve);
        }
        let s = vec![training.with_solves(solves), session("333", &[(1_000, MON)])];
        let scope = Scope::Training { set: "pll".into(), case: Some("pll_T".into()) };
        let g = new_goal(rule(Aim::Under(1_500), Kind::Ao(5), 1, false), scope.clone(), When::Within(None), &s, false, MON - 1, &utc()).unwrap();
        // solo le T: cinque solve da 1.40, un ao5 sotto 1.50
        assert!(progress(&g, &s, false, MON + D, &utc()).reached);
        assert_eq!(pb_and_typical(&scope, Kind::Single, &s, false), Some((1_400, 1_400.0)));
        // il set intero mescola i casi
        let set = Scope::Training { set: "pll".into(), case: None };
        let g = new_goal(rule(Aim::Under(1_500), Kind::Ao(5), 1, false), set, When::Within(None), &s, false, MON - 1, &utc()).unwrap();
        assert!(!progress(&g, &s, false, MON + D, &utc()).reached);
        // il caso vale nelle sessioni che lo allenano
        assert!(goal_applies(&new_goal(rule(Aim::Pb, Kind::Single, 1, false), scope, When::Within(None), &s, false, MON + D, &utc()).unwrap(), &s[0]));
        assert!(!goal_applies(&g, &s[1]));
    }

    #[test]
    fn conto_alla_rovescia() {
        assert_eq!(countdown(3_723_000, Lang::It), "01:02:03");
        assert_eq!(countdown(2 * D + 1, Lang::En), "2 d 00:00:01");
        assert_eq!(countdown(-5, Lang::It), "00:00:00");
    }

    #[test]
    fn obiettivi_di_prima() {
        let old = |kind: &str, target: Option<Ms>, event: Option<&str>| OldGoal {
            kind: Some(kind.into()),
            metric: Some(Kind::Ao(12)),
            target,
            count: 3,
            event: event.map(Into::into),
            created: MON,
            deadline: MON + 7 * D,
            ..OldGoal::default()
        };
        let id = Uuid::nil();
        let g = from_old(&old("record", Some(12_000), Some("333")), id).unwrap();
        assert_eq!((g.rule, g.end, g.when), (rule(Aim::Under(12_000), Kind::Ao(12), 1, false), Some(MON + 7 * D), When::Within(Some((7, Unit::Day)))));
        assert!(from_old(&old("daymean", Some(12_000), Some("333")), id).is_none());
        assert!(from_old(&old("success", None, Some("333")), id).is_none());
        assert!(from_old(&OldGoal { kind: None, ..old("x", None, None) }, id).is_none());
        assert!(from_old(&old("record", Some(12_000), None), id).is_none(), "un tempo senza evento");
        let solves = from_old(&OldGoal { metric: Some(Kind::Single), ..old("count", None, None) }, id).unwrap();
        assert_eq!((solves.scope, solves.rule.aim), (Scope::All, Aim::Solves { dnf: true }));
        let row = from_old(&old("streak", None, Some("333")), id).unwrap();
        assert_eq!(row.rule, rule(Aim::Solves { dnf: false }, Kind::Single, 3, true));
    }
}
