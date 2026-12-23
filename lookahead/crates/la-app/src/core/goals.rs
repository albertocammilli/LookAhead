//! Obiettivi misurabili (`la_core::goals`), fatti come una frase: che cosa, dove, quando. Stanno
//! nei documenti `goal` del database. Dopo ogni solve quelli raggiunti si segnano come tali e
//! restano al loro posto, dorati, finché non si archiviano; quelli che non si possono più
//! raggiungere restano al loro posto ("non raggiunto") finché non si archiviano.

use chrono::Local;
use la_core::events::{self, EventScoring};
use la_core::goals::{
    Aim, Detail, Goal, GoalPlace, MAX_COUNT, MAX_SPAN, OldGoal, Progress, Rule, Scope, Unit, When, WindowState, countdown, from_old, goal_applies,
    goal_place, new_goal, progress, restarted, windows,
};
use la_core::model::Lang;
use la_core::progress::metric_label;
use la_core::stats::Kind;
use la_core::timefmt::{IntUnit, format_ms, format_value_for, parse_time_text, truncate};
use la_core::{Ms, Val};
use la_puzzles::cases::{self, CaseSet};
use la_store::db::Record;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Core, CoreResult, db_err, now_ms};

const GOAL_KIND: &str = "goal";
/// Versione del documento di un obiettivo (le prime versioni non avevano il campo).
const GOAL_VERSION: i64 = 3;
/// Il massimo della barra di un obiettivo (o di un periodo) non ancora raggiunto.
const NOT_FULL: f64 = 0.96;

/// Le parti della frase scelte creando un obiettivo.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct GoalForm {
    /// `solves` (tutte), `clean` (senza DNF), `under` (sotto un tempo), `pb`.
    pub aim: String,
    /// Il tempo da battere come si scrive (`15` sono 15 secondi, `1:05.30`).
    pub target: String,
    /// `single`, `ao5`, `mo3`...
    pub stat: String,
    /// Quante volte (almeno 1; di fila almeno 2).
    pub count: i64,
    pub in_a_row: bool,
    /// Evento; vuoto: tutti gli eventi.
    pub event: String,
    /// Set dell'Algorithm trainer; vuoto: le sessioni normali.
    pub set: String,
    /// Caso del set; vuoto: tutto il set.
    pub case: String,
    /// `ever` (senza scadenza), `within` (entro), `every` (ogni).
    pub when: String,
    /// `day`, `week`, `month`.
    pub unit: String,
    pub span: i64,
}

/// Un obiettivo come si mostra.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GoalView {
    pub id: String,
    /// "ao5 sotto 12.00", "50 solve senza DNF", "Nuovo PB di singolo".
    pub title: String,
    /// "3x3", "PLL · T", "Tutti gli eventi".
    pub scope: String,
    /// "entro 2 settimane", "ogni giorno per 7 giorni", "senza scadenza".
    pub when: String,
    /// `active`, `done` (raggiunto, ancora al suo posto), `missed`, `archive`.
    pub place: &'static str,
    /// Raggiunto (anche nell'archivio).
    pub reached: bool,
    /// Il tempo che resta (dell'obiettivo, o del periodo di adesso); vuoto se non ce n'è.
    pub countdown: String,
    /// Da 0 a 1: quello che conta (non torna indietro) e dove si è adesso.
    pub best: f64,
    pub now: f64,
    /// Con un obiettivo periodico, lo stato di ogni periodo: `passed`, `failed`, `open`, `future`.
    pub windows: Vec<&'static str>,
    /// Del periodo di adesso, da 0 a 1.
    pub current_best: f64,
    pub current_now: f64,
    /// "13.50 → 12.00  ·  di solito 13.20", "oggi 30 / 50  ·  2 / 7 giorni"...
    pub progress: String,
    /// Per gli obiettivi a conteggio o di fila (es. "10 singoli sotto 10.00"): `(fatti, obiettivo)`.
    pub count: Option<(usize, usize)>,
    /// Raggiunti e non raggiunti: "Raggiunto il 20/11/2026 in 3 g 4 h", "Non raggiunto".
    pub archive: String,
    /// Quando è stato raggiunto (millisecondi); `None` se non lo è (o non si sa quando).
    pub completed: Option<i64>,
}

// ---------------------------------------------------------------------------------- documento

fn aim_name(aim: Aim) -> &'static str {
    match aim {
        Aim::Solves { dnf: true } => "solves",
        Aim::Solves { dnf: false } => "clean",
        Aim::Under(_) => "under",
        Aim::Pb => "pb",
    }
}

pub(super) fn goal_json(goal: &Goal) -> Value {
    let (event, set, case) = match &goal.scope {
        Scope::All => (None, None, None),
        Scope::Event(event) => (Some(event.as_str()), None, None),
        Scope::Training { set, case } => (None, Some(set.as_str()), case.as_deref()),
    };
    let (when, unit, span) = match goal.when {
        When::Within(None) => ("within", None, None),
        When::Within(Some((n, unit))) => ("within", Some(unit.as_str()), Some(n)),
        When::Every(unit, n) => ("every", Some(unit.as_str()), Some(n)),
    };
    let target = match goal.rule.aim {
        Aim::Under(t) => Some(t),
        _ => None,
    };
    json!({
        "version": GOAL_VERSION, "aim": aim_name(goal.rule.aim), "target": target, "stat": goal.rule.stat.to_string(),
        "count": goal.rule.count, "in_a_row": goal.rule.in_a_row, "event": event, "set": set, "case": case,
        "when": when, "unit": unit, "span": span, "created": goal.created, "start": goal.start, "end": goal.end,
        "baseline": goal.baseline, "completed": goal.completed, "archived": goal.archived,
    })
}

fn goal_from_json(id: Uuid, data: &Value) -> Option<Goal> {
    if data.get("aim").is_none() {
        return old_goal_from_json(id, data);
    }
    let text = |key: &str| data.get(key).and_then(Value::as_str);
    let int = |key: &str| data.get(key).and_then(Value::as_i64);
    let aim = match text("aim")? {
        "solves" => Aim::Solves { dnf: true },
        "clean" => Aim::Solves { dnf: false },
        "under" => Aim::Under(int("target")?),
        "pb" => Aim::Pb,
        _ => return None,
    };
    let rule = Rule {
        aim,
        stat: text("stat")?.parse().ok()?,
        count: usize::try_from(int("count")?).ok()?,
        in_a_row: data.get("in_a_row").and_then(Value::as_bool).unwrap_or(false),
    };
    let scope = match (text("set"), text("event")) {
        (Some(set), _) => Scope::Training { set: set.to_owned(), case: text("case").map(str::to_owned) },
        (None, Some(event)) => Scope::Event(event.to_owned()),
        (None, None) => Scope::All,
    };
    let span = || u32::try_from(int("span")?).ok();
    let unit = || text("unit").and_then(Unit::from_name);
    let when = match text("when")? {
        "within" => When::Within(unit().zip(span()).map(|(u, n)| (n, u))),
        "every" => When::Every(unit()?, span()?),
        _ => return None,
    };
    Some(Goal {
        id,
        rule,
        scope,
        when,
        created: int("created")?,
        start: int("start")?,
        end: int("end"),
        baseline: data.get("baseline").and_then(Value::as_f64),
        completed: int("completed"),
        archived: data.get("archived").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// I documenti delle prime versioni (tipo, regola, scadenza): si convertono come quelli
/// dell'app Python; quelli di solo testo e dei tipi che non ci sono più si lasciano.
fn old_goal_from_json(id: Uuid, data: &Value) -> Option<Goal> {
    let rule = data.get("rule").filter(|r| !r.is_null())?;
    let old = OldGoal {
        kind: Some(rule.get("kind")?.as_str()?.to_owned()),
        metric: rule.get("metric").and_then(Value::as_str).and_then(|m| m.parse().ok()),
        target: rule.get("target").and_then(Value::as_i64),
        count: rule.get("count").and_then(Value::as_u64).and_then(|c| usize::try_from(c).ok()).unwrap_or(1),
        start: rule.get("start").and_then(Value::as_f64),
        event: data.get("event").and_then(Value::as_str).map(str::to_owned),
        created: data.get("created")?.as_i64()?,
        deadline: data.get("deadline")?.as_i64()?,
        done: data.get("done").and_then(Value::as_bool).unwrap_or(false),
        completed: data.get("completed").and_then(Value::as_i64),
        archived: data.get("archived").and_then(Value::as_bool).unwrap_or(false),
    };
    from_old(&old, id)
}

// ---------------------------------------------------------------------------------- testi

fn unit_word(unit: Unit, n: u32, it: bool) -> &'static str {
    let one = n == 1;
    match (unit, it, one) {
        (Unit::Day, true, true) => "giorno",
        (Unit::Day, true, false) => "giorni",
        (Unit::Week, true, true) => "settimana",
        (Unit::Week, true, false) => "settimane",
        (Unit::Month, true, true) => "mese",
        (Unit::Month, true, false) => "mesi",
        (Unit::Day, false, true) => "day",
        (Unit::Day, false, false) => "days",
        (Unit::Week, false, true) => "week",
        (Unit::Week, false, false) => "weeks",
        (Unit::Month, false, true) => "month",
        (Unit::Month, false, false) => "months",
    }
}

/// "oggi", "questa settimana", "questo mese".
fn this_period(unit: Unit, it: bool) -> &'static str {
    match (unit, it) {
        (Unit::Day, true) => "oggi",
        (Unit::Week, true) => "questa settimana",
        (Unit::Month, true) => "questo mese",
        (Unit::Day, false) => "today",
        (Unit::Week, false) => "this week",
        (Unit::Month, false) => "this month",
    }
}

/// "entro 2 settimane", "ogni giorno per 7 giorni", "oggi", "senza scadenza".
pub fn when_text(when: When, lang: Lang) -> String {
    let it = lang == Lang::It;
    match when {
        When::Within(None) => if it { "senza scadenza" } else { "no deadline" }.to_owned(),
        When::Within(Some((n, unit))) => format!("{} {n} {}", if it { "entro" } else { "within" }, unit_word(unit, n, it)),
        When::Every(unit, 1) => this_period(unit, it).to_owned(),
        When::Every(unit, n) => {
            let each = match (unit, it) {
                (Unit::Day, true) => "ogni giorno",
                (Unit::Week, true) => "ogni settimana",
                (Unit::Month, true) => "ogni mese",
                (Unit::Day, false) => "every day",
                (Unit::Week, false) => "every week",
                (Unit::Month, false) => "every month",
            };
            format!("{each} {} {n} {}", if it { "per" } else { "for" }, unit_word(unit, n, it))
        }
    }
}

/// "singolo" o "singoli", "ao5".
fn stat_word(stat: Kind, n: usize, lang: Lang) -> String {
    match (stat, lang, n) {
        (Kind::Single, Lang::It, 2..) => "singoli".to_owned(),
        (Kind::Single, Lang::En, 2..) => "singles".to_owned(),
        _ => metric_label(stat, lang),
    }
}

/// La frase di una regola: "ao5 sotto 12.00", "3 singoli di fila sotto 10.00", "50 solve senza
/// DNF", "Nuovo PB di ao12".
pub fn rule_text(rule: Rule, fmt: &dyn Fn(Ms) -> String, lang: Lang) -> String {
    let it = lang == Lang::It;
    let Rule { aim, stat, count: n, in_a_row } = rule;
    let row = if in_a_row { if it { " di fila" } else { " in a row" } } else { "" };
    let text = match aim {
        Aim::Solves { dnf } => {
            let solves = if it || n == 1 { "solve" } else { "solves" };
            let clean = if dnf { "" } else if it { " senza DNF" } else { " without DNF" };
            format!("{n} {solves}{row}{clean}")
        }
        Aim::Under(t) => {
            let under = if it { "sotto" } else { "under" };
            match n {
                // "Singolo sotto 10.00", ma "ao5 sotto 12.00"
                1 if stat == Kind::Single => format!("{} {under} {}", if it { "Singolo" } else { "Single" }, fmt(t)),
                1 => format!("{} {under} {}", stat_word(stat, 1, lang), fmt(t)),
                _ => format!("{n} {}{row} {under} {}", stat_word(stat, n, lang), fmt(t)),
            }
        }
        Aim::Pb => match (n, it) {
            (1, true) => format!("Nuovo PB di {}", stat_word(stat, 1, lang)),
            (_, true) => format!("{n} nuovi PB di {}", stat_word(stat, 1, lang)),
            (1, false) => format!("New {} PB", stat_word(stat, 1, lang)),
            (_, false) => format!("{n} new {} PBs", stat_word(stat, 1, lang)),
        },
    };
    text
}

/// "3x3", "PLL", "PLL · T", "Tutti gli eventi".
pub fn scope_text(scope: &Scope, lang: Lang) -> String {
    let it = lang == Lang::It;
    match scope {
        Scope::All => if it { "Tutti gli eventi" } else { "All events" }.to_owned(),
        Scope::Event(event) => events::get_event(event).name.to_owned(),
        Scope::Training { set, case } => {
            let name = CaseSet::from_name(set).map_or_else(|| set.to_uppercase(), |s| s.name().to_owned());
            match case.as_deref().and_then(cases::find_case) {
                // "OLL 27" dice già il set, "T" no
                Some(case) if case.label(it).starts_with(&name) => case.label(it).to_owned(),
                Some(case) => format!("{name} · {}", case.label(it)),
                None => name,
            }
        }
    }
}

fn day_text(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&Local).format("%d/%m/%Y").to_string()).unwrap_or_default()
}

/// Durata: "3 g 4 h", "4 h 05 min", "12 min", "45 s".
fn duration_text(ms: i64, it: bool) -> String {
    let seconds = ms.max(0) / 1000;
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let (hours, minutes, secs) = (rest / 3600, rest % 3600 / 60, rest % 60);
    let day = if it { "g" } else { "d" };
    match (days, hours, minutes) {
        (0, 0, 0) => format!("{secs} s"),
        (0, 0, _) => format!("{minutes} min"),
        (0, _, _) => format!("{hours} h {minutes:02} min"),
        (_, 0, _) => format!("{days} {day}"),
        _ => format!("{days} {day} {hours} h"),
    }
}

fn window_name(state: WindowState) -> &'static str {
    match state {
        WindowState::Passed => "passed",
        WindowState::Failed => "failed",
        WindowState::Open => "open",
        WindowState::Future => "future",
    }
}

/// Il tempo da battere come si scrive: "15" sono 15 secondi (non 15 centesimi come
/// nell'inserimento dei tempi), "1:05.30".
fn parse_target(text: &str) -> Option<Ms> {
    let text = text.trim();
    let with_point = if text.contains(['.', ',', ':']) { text.to_owned() } else { format!("{text}.") };
    parse_time_text(&with_point, IntUnit::Centis).filter(|&ms| ms > 0)
}

impl Core {
    pub(super) fn load_goals(&mut self) -> CoreResult<()> {
        self.goals = self.db.records(GOAL_KIND).map_err(db_err)?.iter().filter_map(|r| goal_from_json(r.id, &r.data)).collect();
        self.goals.sort_by_key(|g| g.created);
        Ok(())
    }

    pub(super) fn save_goal(&self, goal: &Goal) -> CoreResult<()> {
        self.db.save_record(GOAL_KIND, &Record { id: goal.id, data: goal_json(goal) }, now_ms()).map_err(db_err)
    }

    fn goal_fmt_for(&self, goal: &Goal) -> impl Fn(Ms) -> String + '_ {
        let scoring = match &goal.scope {
            Scope::Event(ev) => events::get_event(ev).scoring,
            _ => EventScoring::Time,
        };
        let single = goal.rule.stat == Kind::Single;
        move |ms| match scoring {
            EventScoring::Time => format_ms(truncate(ms, self.millis()), self.millis(), self.sep(), false),
            EventScoring::Moves => format_value_for(EventScoring::Moves, Val::time(ms), single && ms % 1000 == 0, false, self.sep()),
        }
    }

    fn goal_progress_of(&self, goal: &Goal, now: i64) -> Progress {
        progress(goal, self.sessions.all(), self.millis(), now, &Local)
    }

    /// "13.50 → 12.00  ·  di solito 13.20", "oggi 30 / 50  ·  2 / 7 giorni", "migliore 7 / 20
    /// di fila  ·  ora 3".
    fn progress_text(&self, goal: &Goal, progress: &Progress) -> String {
        let it = self.settings.lang() == Lang::It;
        let fmt = self.goal_fmt_for(goal);
        let value = |v: Val| v.ms().map_or_else(|| if it { "ancora nessuno" } else { "none yet" }.to_owned(), &fmt);
        let head = match &progress.detail {
            Detail::Best { best, form, target } => {
                let mut text = match target {
                    Some(t) => format!("{} → {}", value(*best), fmt(*t)),
                    None => value(*best),
                };
                if let Some(form) = form {
                    text += &format!("  ·  {} {}", if it { "di solito" } else { "usually" }, fmt(form.round() as Ms));
                }
                text
            }
            Detail::Count { done, need } => format!("{} / {need}", done.min(need)),
            Detail::Row { best, current, need } => {
                if it { format!("migliore {best} / {need} di fila  ·  ora {current}") } else { format!("best {best} / {need} in a row  ·  now {current}") }
            }
        };
        match goal.when {
            When::Every(unit, n) if n > 1 => {
                let passed = progress.windows.iter().filter(|w| **w == WindowState::Passed).count();
                let current = if progress.current.is_some() { format!("{} {head}", this_period(unit, it)) } else { head };
                format!("{current}  ·  {passed} / {n} {}", unit_word(unit, n, it))
            }
            _ => head,
        }
    }

    /// Il tempo che resta: dell'obiettivo, o del periodo di adesso. Vuoto senza scadenza, a
    /// obiettivo finito o non ancora cominciato.
    fn countdown_of(&self, goal: &Goal, now: i64) -> String {
        let end = match goal.when {
            When::Within(_) => goal.end,
            When::Every(..) => windows(goal, &Local).into_iter().find(|&(a, b)| a <= now && now < b).map(|(_, b)| b),
        };
        end.filter(|&e| e > now).map(|e| countdown(e - now, self.settings.lang())).unwrap_or_default()
    }

    fn goal_view(&self, goal: &Goal, now: i64) -> GoalView {
        let lang = self.settings.lang();
        let it = lang == Lang::It;
        let progress = self.goal_progress_of(goal, now);
        let place = goal_place(goal, &progress);
        let reached = goal.completed.is_some() || progress.reached;
        let finished = place != GoalPlace::Active;
        let archive = match (reached, goal.completed) {
            (true, Some(at)) => {
                let (day, took) = (day_text(at), duration_text(at - goal.start, it));
                if it { format!("Raggiunto il {day} in {took}") } else { format!("Reached on {day} in {took}") }
            }
            (true, None) => if it { "Raggiunto" } else { "Reached" }.to_owned(),
            (false, _) if finished => if it { "Non raggiunto" } else { "Missed" }.to_owned(),
            _ => String::new(),
        };
        // la barra piena vuol dire raggiunto: la forma del momento già oltre il tempo da battere
        // (un obiettivo facile) si ferma appena prima
        let (best, now_fraction) = if reached { (1.0, 1.0) } else { (progress.best.min(NOT_FULL), progress.now.min(NOT_FULL)) };
        let count = match progress.detail {
            Detail::Count { done, need } => Some((if reached { need } else { done.min(need) }, need)),
            Detail::Row { best, need, .. } => Some((if reached { need } else { best.min(need) }, need)),
            Detail::Best { .. } => None,
        };
        GoalView {
            id: goal.id.to_string(),
            title: rule_text(goal.rule, &self.goal_fmt_for(goal), lang),
            scope: scope_text(&goal.scope, lang),
            when: when_text(goal.when, lang),
            place: match place {
                GoalPlace::Active => "active",
                GoalPlace::Done => "done",
                GoalPlace::Missed => "missed",
                GoalPlace::Archive => "archive",
            },
            reached,
            countdown: if finished { String::new() } else { self.countdown_of(goal, now) },
            best,
            now: now_fraction,
            windows: progress.windows.iter().map(|&w| window_name(w)).collect(),
            current_best: progress.current_best.min(NOT_FULL),
            current_now: progress.current_now.min(NOT_FULL),
            progress: self.progress_text(goal, &progress),
            count,
            archive,
            completed: if reached { goal.completed } else { None },
        }
    }

    /// Tutti gli obiettivi, dal più vecchio.
    pub fn goals(&self) -> Vec<GoalView> {
        let now = now_ms();
        self.goals.iter().map(|g| self.goal_view(g, now)).collect()
    }

    /// Gli obiettivi de "Il tuo spazio": quelli non archiviati che riguardano la sessione aperta.
    pub fn space_goals(&self) -> Vec<GoalView> {
        let now = now_ms();
        let session = self.session();
        self.goals.iter().filter(|g| !g.archived && goal_applies(g, session)).map(|g| self.goal_view(g, now)).collect()
    }

    /// Il conto alla rovescia di un obiettivo adesso (cambia ogni secondo).
    pub fn goal_countdown(&self, id: &str) -> Option<String> {
        let goal = self.goals.iter().find(|g| g.id.to_string() == id)?;
        Some(self.countdown_of(goal, now_ms()))
    }

    /// Le parti della frase diventano un obiettivo (non salvato), o il perché non si può.
    fn goal_of_form(&self, form: &GoalForm, now: i64) -> CoreResult<Goal> {
        let lang = self.settings.lang();
        let aim = match form.aim.as_str() {
            "solves" => Aim::Solves { dnf: true },
            "clean" => Aim::Solves { dnf: false },
            "under" => Aim::Under(parse_target(&form.target).ok_or_else(|| self.tr("Tempo non valido (es. 15.00 o 1:05.30).", "Invalid time (e.g. 15.00 or 1:05.30).").to_owned())?),
            "pb" => Aim::Pb,
            _ => return Err(self.tr("Scegli che cosa vuoi fare.", "Choose what you want to do.").to_owned()),
        };
        let stat: Kind = if matches!(aim, Aim::Solves { .. }) { Kind::Single } else { form.stat.parse().map_err(|_| "media sconosciuta".to_owned())? };
        let count = usize::try_from(form.count).unwrap_or(0).min(MAX_COUNT + 1);
        let rule = Rule { aim, stat, count, in_a_row: form.in_a_row };
        let scope = match (form.event.as_str(), form.set.as_str()) {
            ("", _) => Scope::All,
            (_, "") => Scope::Event(events::find_event(&form.event).ok_or("evento sconosciuto")?.id.to_owned()),
            (_, set) => {
                let set = CaseSet::from_name(set).ok_or("gruppo di casi sconosciuto")?;
                let case = Some(form.case.as_str()).filter(|c| !c.is_empty());
                if case.is_some_and(|c| cases::find_case(c).is_none_or(|k| k.set != set)) {
                    return Err("caso sconosciuto".to_owned());
                }
                Scope::Training { set: set.as_str().to_owned(), case: case.map(str::to_owned) }
            }
        };
        let span = u32::try_from(form.span).unwrap_or(0).min(MAX_SPAN + 1);
        let unit = Unit::from_name(&form.unit);
        let when = match (form.when.as_str(), unit) {
            ("ever", _) => When::Within(None),
            ("within", Some(unit)) => When::Within(Some((span, unit))),
            ("every", Some(unit)) => When::Every(unit, span),
            _ => return Err(self.tr("Scegli quanto tempo ti dai.", "Choose how much time you give yourself.").to_owned()),
        };
        new_goal(rule, scope, when, self.sessions.all(), self.millis(), now, &Local).map_err(|e| e.message(lang).to_owned())
    }

    /// La frase intera di un obiettivo non ancora creato ("ao5 sotto 12.00 · 3x3 · entro 2
    /// settimane"), o il perché non si può creare.
    pub fn goal_preview(&self, form: &GoalForm) -> CoreResult<String> {
        let goal = self.goal_of_form(form, now_ms())?;
        let lang = self.settings.lang();
        let mut parts = vec![rule_text(goal.rule, &self.goal_fmt_for(&goal), lang), scope_text(&goal.scope, lang)];
        if goal.when != When::Within(None) {
            parts.push(when_text(goal.when, lang));
        }
        Ok(parts.join("  ·  "))
    }

    /// Crea un obiettivo.
    pub fn add_goal(&mut self, form: &GoalForm) -> CoreResult<Vec<GoalView>> {
        let goal = self.goal_of_form(form, now_ms())?;
        self.save_goal(&goal)?;
        self.goals.push(goal);
        Ok(self.goals())
    }

    fn goal_mut(&mut self, id: &str) -> CoreResult<&mut Goal> {
        let id = Uuid::parse_str(id).map_err(|_| "obiettivo sconosciuto".to_owned())?;
        self.goals.iter_mut().find(|g| g.id == id).ok_or_else(|| "obiettivo sconosciuto".to_owned())
    }

    /// Archivia un obiettivo finito (raggiunto o non più raggiungibile); quelli in corso restano.
    pub fn archive_goal(&mut self, id: &str) -> CoreResult<Vec<GoalView>> {
        let now = now_ms();
        let goal = self.goal_mut(id)?.clone();
        if goal_place(&goal, &self.goal_progress_of(&goal, now)) != GoalPlace::Active {
            let goal = Goal { archived: true, ..goal };
            self.save_goal(&goal)?;
            *self.goal_mut(id)? = goal;
        }
        Ok(self.goals())
    }

    /// "Riprova": lo stesso obiettivo di nuovo da adesso, con lo stesso tempo a disposizione.
    pub fn restart_goal(&mut self, id: &str) -> CoreResult<Vec<GoalView>> {
        let old = self.goal_mut(id)?.clone();
        let goal = restarted(&old, self.sessions.all(), self.millis(), now_ms(), &Local);
        self.save_goal(&goal)?;
        *self.goal_mut(id)? = goal;
        // l'elenco resta in ordine di partenza, come dopo un riavvio
        self.goals.sort_by_key(|g| g.created);
        Ok(self.goals())
    }

    pub fn delete_goal(&mut self, id: &str) -> CoreResult<Vec<GoalView>> {
        let id = Uuid::parse_str(id).map_err(|_| "obiettivo sconosciuto".to_owned())?;
        self.db.delete_record(GOAL_KIND, id, now_ms()).map_err(db_err)?;
        self.goals.retain(|g| g.id != id);
        Ok(self.goals())
    }

    /// Dopo una solve (o una penalità cambiata): gli obiettivi della sessione aperta appena
    /// raggiunti si segnano come tali. Torna la frase di ognuno, per la notifica.
    pub(super) fn check_goals(&mut self) -> Vec<String> {
        let now = now_ms();
        let session = self.session();
        let reached: Vec<usize> = (0..self.goals.len())
            .filter(|&i| {
                let goal = &self.goals[i];
                !goal.archived && goal.completed.is_none() && goal_applies(goal, session) && self.goal_progress_of(goal, now).reached
            })
            .collect();
        let mut lines = Vec::new();
        for i in reached {
            self.goals[i].completed = Some(now);
            let goal = self.goals[i].clone();
            // un salvataggio fallito non deve fermare la solve: l'obiettivo si ricontrolla alla prossima
            if self.save_goal(&goal).is_ok() {
                lines.push(rule_text(goal.rule, &self.goal_fmt_for(&goal), self.settings.lang()));
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(ms: Ms) -> String {
        format_ms(ms, false, ".", false)
    }

    #[test]
    fn obiettivi_scritti_e_riletti() {
        let rule = |aim, stat, count, in_a_row| Rule { aim, stat, count, in_a_row };
        let cases = [
            (rule(Aim::Under(15_000), Kind::Ao(12), 1, false), Scope::Event("333".into()), When::Within(Some((2, Unit::Week))), Some(16_200.5)),
            (rule(Aim::Pb, Kind::Single, 3, false), Scope::Training { set: "pll".into(), case: Some("pll_T".into()) }, When::Within(None), None),
            (rule(Aim::Solves { dnf: true }, Kind::Single, 100, false), Scope::All, When::Every(Unit::Day, 7), None),
            (rule(Aim::Solves { dnf: false }, Kind::Single, 20, true), Scope::Training { set: "oll".into(), case: None }, When::Every(Unit::Month, 12), None),
        ];
        for (rule, scope, when, baseline) in cases {
            let goal = Goal { id: Uuid::now_v7(), rule, scope, when, created: 1_700_000_000_000, start: 1_699_990_000_000, end: Some(1_700_600_000_000), baseline, completed: Some(1_700_100_000_000), archived: true };
            assert_eq!(goal_from_json(goal.id, &goal_json(&goal)), Some(goal));
        }
        assert_eq!(goal_from_json(Uuid::nil(), &json!({"aim": "boh"})), None);
        // un documento delle prime versioni: di solo testo si lascia, un record si converte
        assert_eq!(goal_from_json(Uuid::nil(), &json!({"text": "x", "created": 1, "deadline": 2, "done": false, "rule": null})), None);
        let old = json!({"text": "", "created": 0, "deadline": 86_400_000, "done": true, "completed": 5, "event": "333", "rule": {"kind": "record", "metric": "ao5", "target": 12_000, "count": 1, "start": 13_000.0}});
        let goal = goal_from_json(Uuid::nil(), &old).unwrap();
        assert_eq!((goal.rule.aim, goal.completed, goal.baseline), (Aim::Under(12_000), Some(5), Some(13_000.0)));
    }

    #[test]
    fn frasi() {
        let rule = |aim, stat, count, in_a_row| Rule { aim, stat, count, in_a_row };
        let it = |r| rule_text(r, &fmt, Lang::It);
        let en = |r| rule_text(r, &fmt, Lang::En);
        assert_eq!(it(rule(Aim::Under(12_000), Kind::Ao(5), 1, false)), "ao5 sotto 12.00");
        assert_eq!(it(rule(Aim::Under(10_000), Kind::Single, 1, false)), "Singolo sotto 10.00");
        assert_eq!(it(rule(Aim::Under(10_000), Kind::Single, 3, true)), "3 singoli di fila sotto 10.00");
        assert_eq!(en(rule(Aim::Under(10_000), Kind::Single, 3, true)), "3 singles in a row under 10.00");
        assert_eq!(it(rule(Aim::Solves { dnf: false }, Kind::Single, 20, true)), "20 solve di fila senza DNF");
        assert_eq!(en(rule(Aim::Solves { dnf: true }, Kind::Single, 100, false)), "100 solves");
        assert_eq!(it(rule(Aim::Pb, Kind::Ao(12), 1, false)), "Nuovo PB di ao12");
        assert_eq!(en(rule(Aim::Pb, Kind::Single, 3, false)), "3 new single PBs");
        assert_eq!(when_text(When::Every(Unit::Day, 7), Lang::It), "ogni giorno per 7 giorni");
        assert_eq!(when_text(When::Every(Unit::Week, 1), Lang::En), "this week");
        assert_eq!(when_text(When::Within(Some((1, Unit::Month))), Lang::It), "entro 1 mese");
        assert_eq!(scope_text(&Scope::Training { set: "pll".into(), case: Some("pll_T".into()) }, Lang::It), "PLL · T");
        assert_eq!(parse_target("15"), Some(15_000));
        assert_eq!(parse_target("1:05.30"), Some(65_300));
        assert_eq!(parse_target("0"), None);
    }

    #[test]
    fn durate() {
        assert_eq!(duration_text(45_000, true), "45 s");
        assert_eq!(duration_text(4 * 3_600_000 + 5 * 60_000, true), "4 h 05 min");
        assert_eq!(duration_text(3 * 86_400_000 + 4 * 3_600_000, false), "3 d 4 h");
    }
}
