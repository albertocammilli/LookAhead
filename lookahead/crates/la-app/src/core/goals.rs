//! Obiettivi con scadenza: di solo testo oppure misurabili (`la-core::progress`). Stanno nei
//! documenti `goal` del database. Dopo ogni solve quelli misurabili raggiunti si segnano come
//! completati; gli scaduti restano al loro posto ("non raggiunto") finché non si chiudono, poi
//! vanno nell'archivio insieme ai completati.

use chrono::{Datelike, Local};
use la_core::analysis::SessionRef;
use la_core::events;
use la_core::model::{Lang, SessionId};
use la_core::progress::{
    Detail, Goal, GoalPeriod, GoalPlace, GoalSpec, Progress, Rule, RuleKind, countdown, goal_applies, goal_archive_info, goal_place, goal_progress, goal_sessions,
    goal_text, metric_label, new_goal, new_measurable_goal, pb_and_baseline, period_deadline,
};
use la_core::stats::Kind;
use la_core::timefmt::{IntUnit, format_ms, format_pct, parse_time_text, truncate};
use la_core::{Ms, Val};
use la_store::db::Record;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{Core, CoreResult, db_err, now_ms};

const GOAL_KIND: &str = "goal";
const DAY_MS: i64 = 86_400_000;

/// Quello che si sceglie creando un obiettivo.
#[derive(Clone, Debug, Deserialize)]
pub struct GoalForm {
    /// `text` per un obiettivo di solo testo, altrimenti il tipo: `record`, `count`, `streak`,
    /// `daily`, `pb`, `daymean`, `success`.
    pub kind: String,
    pub text: String,
    /// Evento (vuoto: tutti gli eventi) e se vale solo nella sessione aperta.
    pub event: String,
    pub session_only: bool,
    /// `day`, `week`, `month` oppure `duration` con i giorni di durata.
    pub period: String,
    pub days_long: f64,
    /// `single`, `mo3`, `ao5`...
    pub metric: String,
    /// Il tempo da battere come si scrive (`15`, `1:05.30`); vuoto se non serve.
    pub target: String,
    pub count: i64,
    pub days: i64,
    pub consecutive: bool,
    pub pct: i64,
}

/// Un obiettivo come si mostra.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GoalView {
    pub id: String,
    pub title: String,
    /// "3x3 · Sessione 2 (3x3)", "3x3", "Tutti gli eventi".
    pub scope: String,
    /// `active`, `missed` (scaduto, ancora al suo posto), `archive`.
    pub place: &'static str,
    pub done: bool,
    pub measurable: bool,
    /// Conto alla rovescia: "2 g 03:04:05", "Completato", "Scaduto".
    pub countdown: String,
    pub deadline: i64,
    /// Da 0 a 1; niente per gli obiettivi di solo testo.
    pub fraction: Option<f64>,
    /// "ao12: 16.20 → 15.00 · 45%", "3 / 10 ao5 sotto 12.00"...
    pub progress: String,
    /// Nell'archivio: "Completato il 25/09 · in 3 g 4 h · avanzato il 73% del tempo".
    pub archive: String,
}

pub(super) fn goal_json(goal: &Goal) -> Value {
    let rule = goal.rule.as_ref().map(|rule| {
        let (metric, target, count, start, days, consecutive, pct) = match *rule {
            Rule::Record { metric, target, start } | Rule::Pb { metric, target, start } => (metric, Some(target), 1, start, 1, false, 0),
            Rule::Count { metric, target, count } => (metric, target, count, None, 1, false, 0),
            Rule::Streak { target, count } => (Kind::Single, target, count, None, 1, false, 0),
            Rule::Daily { target, count, days, consecutive } => (Kind::Single, target, count, None, days, consecutive, 0),
            Rule::DayMean { target, count, days, consecutive } => (Kind::Single, Some(target), count, None, days, consecutive, 0),
            Rule::Success { target, count, pct } => (Kind::Single, target, count, None, 1, false, pct),
        };
        json!({ "kind": rule.kind().as_str(), "metric": metric.to_string(), "target": target, "count": count, "start": start, "days": days, "consecutive": consecutive, "pct": pct })
    });
    json!({
        "text": goal.text, "created": goal.created, "deadline": goal.deadline, "done": goal.done, "completed": goal.completed,
        "archived": goal.archived, "event": goal.event, "session": goal.session.map(|id| id.to_string()), "period": goal.period.as_str(), "rule": rule,
    })
}

fn goal_from_json(id: Uuid, data: &Value) -> Option<Goal> {
    let rule = match data.get("rule").filter(|r| !r.is_null()) {
        None => None,
        Some(r) => {
            let int = |key: &str| r.get(key).and_then(Value::as_u64).map(|v| v as usize);
            let metric: Kind = r.get("metric")?.as_str()?.parse().ok()?;
            let target = r.get("target").and_then(Value::as_i64);
            let start = r.get("start").and_then(Value::as_f64);
            let consecutive = r.get("consecutive").and_then(Value::as_bool).unwrap_or(false);
            Some(match RuleKind::from_name(r.get("kind")?.as_str()?)? {
                RuleKind::Record => Rule::Record { metric, target: target?, start },
                RuleKind::Pb => Rule::Pb { metric, target: target?, start },
                RuleKind::Count => Rule::Count { metric, target, count: int("count")? },
                RuleKind::Streak => Rule::Streak { target, count: int("count")? },
                RuleKind::Daily => Rule::Daily { target, count: int("count")?, days: int("days")?, consecutive },
                RuleKind::DayMean => Rule::DayMean { target: target?, count: int("count")?, days: int("days")?, consecutive },
                RuleKind::Success => Rule::Success { target, count: int("count")?, pct: int("pct")? },
            })
        }
    };
    Some(Goal {
        id,
        text: data.get("text")?.as_str()?.to_owned(),
        created: data.get("created")?.as_i64()?,
        deadline: data.get("deadline")?.as_i64()?,
        done: data.get("done")?.as_bool()?,
        completed: data.get("completed").and_then(Value::as_i64),
        archived: data.get("archived").and_then(Value::as_bool).unwrap_or(false),
        event: data.get("event").and_then(Value::as_str).map(str::to_owned),
        session: data.get("session").and_then(Value::as_str).and_then(|s| Uuid::parse_str(s).ok()),
        rule,
        period: data.get("period").and_then(Value::as_str).and_then(GoalPeriod::from_name).unwrap_or_default(),
    })
}

/// Durata dell'archivio: "3 g 4 h", "4 h 05 min", "12 min", "45 s".
fn duration_text(ms: i64, italian: bool) -> String {
    let seconds = ms / 1000;
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let (hours, minutes, secs) = (rest / 3600, rest % 3600 / 60, rest % 60);
    let day = if italian { "g" } else { "d" };
    match (days, hours, minutes) {
        (0, 0, 0) => format!("{secs} s"),
        (0, 0, _) => format!("{minutes} min"),
        (0, _, _) => format!("{hours} h {minutes:02} min"),
        (_, 0, _) => format!("{days} {day}"),
        _ => format!("{days} {day} {hours} h"),
    }
}

fn day_text(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&Local).format("%d/%m/%Y").to_string()).unwrap_or_default()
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

    fn goal_fmt(&self) -> impl Fn(Ms) -> String + '_ {
        move |ms| format_ms(truncate(ms, self.millis()), self.millis(), self.sep(), false)
    }

    fn goal_progress_of(&self, goal: &Goal) -> Option<Progress> {
        let sessions: Vec<SessionRef<'_>> = self.sessions.all().iter().map(SessionRef::from).collect();
        goal_progress(goal, &sessions, self.millis(), Local::now().date_naive().num_days_from_ce(), &Local)
    }

    /// "ao12: 16.20 → 15.00 · 45%", "3 / 10 ao5 sotto 12.00", "migliore 7 / 10 di fila · ora 3"...
    fn progress_text(&self, goal: &Goal, progress: &Progress) -> String {
        let Some(rule) = &goal.rule else { return String::new() };
        let lang = self.settings.lang();
        let it = lang == Lang::It;
        let fmt = self.goal_fmt();
        let value = |v: Val, none: &str| v.ms().map_or_else(|| none.to_owned(), &fmt);
        let under = rule.target().map(|t| format!("{}{}", if it { " sotto " } else { " under " }, fmt(t))).unwrap_or_default();
        let row = |current: usize| if it { format!(" di fila (ora {current})") } else { format!(" in a row (now {current})") };
        match (rule, &progress.detail) {
            (Rule::Record { metric, target, .. } | Rule::Pb { metric, target, .. }, Detail::Best(best)) => format!(
                "{}: {} → {}{}  ·  {}",
                metric_label(*metric, lang),
                value(*best, if it { "ancora nessuno" } else { "none yet" }),
                fmt(*target),
                if matches!(rule, Rule::Pb { .. }) { " (PB)" } else { "" },
                format_pct(Some(progress.fraction * 100.0), false, true, 0)
            ),
            (Rule::Success { count, .. }, Detail::Success { best, current, needed, attempts }) => {
                let head = if it { format!("migliore {best} / {count} (ne servono {needed})") } else { format!("best {best} / {count} ({needed} needed)") };
                if attempts < count {
                    head + &if it { format!("  ·  {attempts} / {count} tentativi fatti") } else { format!("  ·  {attempts} / {count} attempts done") }
                } else {
                    head + &if it { format!("  ·  ultimi {count}: {current}") } else { format!("  ·  last {count}: {current}") }
                }
            }
            (Rule::DayMean { count, days, consecutive, .. }, Detail::DayMean { value: good, current, best, today_mean, today_count }) => {
                let mut text = format!("{} {}", if it { "giornata migliore" } else { "best day" }, value(*best, if it { "ancora nessuna" } else { "none yet" }));
                if *days > 1 {
                    let head = format!("{good} / {days} {}", if it { "giorni" } else { "days" });
                    text = format!("{head}{}  ·  {text}", if *consecutive { row(*current) } else { String::new() });
                }
                if *today_count > 0 {
                    let mean = value(*today_mean, "DNF");
                    text += &if it { format!("  ·  oggi {mean} su {today_count} / {count} solve") } else { format!("  ·  today {mean} over {today_count} / {count} solves") };
                }
                text
            }
            (Rule::Streak { count, .. }, Detail::Streak { best, current }) => {
                if it { format!("migliore {best} / {count} di fila  ·  ora {current}") } else { format!("best {best} / {count} in a row  ·  now {current}") }
            }
            (Rule::Daily { count, days, consecutive, .. }, Detail::Days { value: good, current, today }) => {
                let head = format!("{good} / {days} {}{}", if it { "giorni" } else { "days" }, if *consecutive { row(*current) } else { String::new() });
                let done = (*today).min(*count);
                head + &if it { format!("  ·  oggi {done} / {count} solve{under}") } else { format!("  ·  today {done} / {count} solves{under}") }
            }
            (Rule::Count { metric, count, .. }, Detail::Count(done)) => {
                let what = if *metric == Kind::Single { if it { "solve" } else { "solves" }.to_owned() } else { metric.to_string() };
                format!("{done} / {count} {what}{under}")
            }
            _ => String::new(),
        }
    }

    fn goal_view(&self, goal: &Goal, now: i64) -> GoalView {
        let lang = self.settings.lang();
        let it = lang == Lang::It;
        let progress = self.goal_progress_of(goal);
        let progress_text = progress.as_ref().map(|p| self.progress_text(goal, p)).unwrap_or_default();
        let scope = match &goal.event {
            None => if it { "Tutti gli eventi" } else { "All events" }.to_owned(),
            Some(event) => {
                let name = events::get_event(event).name.to_owned();
                match goal.session {
                    None => name,
                    Some(id) => {
                        let session = self.sessions.find(id).map_or_else(|| if it { "sessione eliminata" } else { "deleted session" }.to_owned(), |s| s.name.clone());
                        format!("{name} · {session}")
                    }
                }
            }
        };
        let place = goal_place(goal, now);
        let archive = match (place, goal_archive_info(goal), goal.completed) {
            (GoalPlace::Active, ..) => String::new(),
            (_, Some((elapsed, left)), Some(completed)) => {
                let (when, took, share) = (day_text(completed), duration_text(elapsed, it), format_pct(Some(left * 100.0), false, true, 0));
                if it { format!("Completato il {when}  ·  in {took}  ·  avanzato il {share} del tempo") } else { format!("Completed on {when}  ·  in {took}  ·  {share} of the time left") }
            }
            _ if goal.done => if it { "Completato" } else { "Completed" }.to_owned(),
            _ => {
                let head = format!("{} {}", if it { "Scaduto il" } else { "Expired on" }, day_text(goal.deadline));
                if progress_text.is_empty() { head } else { format!("{head}  ·  {progress_text}") }
            }
        };
        GoalView {
            id: goal.id.to_string(),
            title: goal_text(goal, &self.goal_fmt(), lang),
            scope,
            place: match place {
                GoalPlace::Active => "active",
                GoalPlace::Missed => "missed",
                GoalPlace::Archive => "archive",
            },
            done: goal.done,
            measurable: goal.rule.is_some(),
            countdown: countdown(goal, now, lang),
            deadline: goal.deadline,
            fraction: progress.as_ref().map(|p| p.fraction),
            progress: progress_text,
            archive,
        }
    }

    /// Tutti gli obiettivi, dal più vecchio.
    pub fn goals(&self) -> Vec<GoalView> {
        let now = now_ms();
        self.goals.iter().map(|g| self.goal_view(g, now)).collect()
    }

    /// Gli obiettivi de "Il tuo spazio": quelli dell'evento aperto (e della sessione aperta, se
    /// ne hanno una) in corso o non raggiunti; gli altri stanno nell'archivio.
    pub fn space_goals(&self) -> Vec<GoalView> {
        let now = now_ms();
        let (event, session) = (self.session().event.clone(), self.sessions.current_id());
        self.goals
            .iter()
            .filter(|g| goal_place(g, now) != GoalPlace::Archive && goal_applies(g, &event, session))
            .map(|g| self.goal_view(g, now))
            .collect()
    }

    /// Il conto alla rovescia di un obiettivo adesso (cambia ogni secondo).
    pub fn goal_countdown(&self, id: &str) -> Option<String> {
        let goal = self.goals.iter().find(|g| g.id.to_string() == id)?;
        Some(countdown(goal, now_ms(), self.settings.lang()))
    }

    /// PB e valore tipico da cui partono le barre di record e "battere il PB".
    fn pb_of(&self, event: Option<&str>, session: Option<SessionId>, metric: Kind) -> Option<(Ms, f64)> {
        let probe = Goal { event: event.map(str::to_owned), session, ..new_goal("x", 1, 0, event, session).ok()? };
        let sessions: Vec<SessionRef<'_>> = self.sessions.all().iter().map(SessionRef::from).collect();
        pb_and_baseline(&goal_sessions(&probe, &sessions), metric)
    }

    /// Crea un obiettivo.
    pub fn add_goal(&mut self, form: &GoalForm) -> CoreResult<Vec<GoalView>> {
        let lang = self.settings.lang();
        let now = now_ms();
        let event = Some(form.event.as_str()).filter(|e| !e.is_empty()).and_then(events::find_event).map(|e| e.id);
        let session = (form.session_only && event == Some(self.session().event.as_str())).then(|| self.sessions.current_id());
        let period = GoalPeriod::from_name(&form.period).unwrap_or_default();
        let duration = (form.days_long * DAY_MS as f64).round() as i64;
        let goal = if form.kind == "text" {
            let length = period_deadline(period, now, duration, &Local) - now;
            new_goal(&form.text, length, now, event, session).map_err(|e| e.message(lang))?
        } else {
            let kind = RuleKind::from_name(&form.kind).ok_or("tipo di obiettivo sconosciuto")?;
            let metric: Kind = if matches!(kind, RuleKind::Record | RuleKind::Count | RuleKind::Pb) { form.metric.parse().map_err(|_| "media sconosciuta".to_owned())? } else { Kind::Single };
            // "15" sono 15 secondi (non 15 centesimi come nell'inserimento dei tempi)
            let raw = if kind == RuleKind::Pb { "" } else { form.target.trim() };
            let mut target = match raw {
                "" => None,
                text => {
                    let with_point = if text.contains(['.', ',', ':']) { text.to_owned() } else { format!("{text}.") };
                    Some(parse_time_text(&with_point, IntUnit::Centis).filter(|&ms| ms > 0).ok_or_else(|| self.tr("Tempo non valido (es. 15.00 o 1:05.30).", "Invalid time (e.g. 15.00 or 1:05.30).").to_owned())?)
                }
            };
            let mut start = None;
            if matches!(kind, RuleKind::Record | RuleKind::Pb) && event.is_some() {
                // record: la barra parte dal PB; PB: dal valore tipico recente, e il PB è il tempo da battere
                match (kind, self.pb_of(event, session, metric)) {
                    (RuleKind::Record, Some((best, _))) => start = Some(best as f64),
                    (RuleKind::Pb, Some((best, typical))) => (target, start) = (Some(best), Some(typical).filter(|&t| t > best as f64)),
                    _ => {}
                }
            }
            let spec = GoalSpec { session, metric, target, count: form.count, start, days: form.days, consecutive: form.consecutive, pct: form.pct, ..GoalSpec::new(kind, event, period, duration) };
            new_measurable_goal(&spec, now, &Local).map_err(|e| e.message(lang))?
        };
        self.save_goal(&goal)?;
        self.goals.push(goal);
        Ok(self.goals())
    }

    fn goal_mut(&mut self, id: &str) -> CoreResult<&mut Goal> {
        let id = Uuid::parse_str(id).map_err(|_| "obiettivo sconosciuto".to_owned())?;
        self.goals.iter_mut().find(|g| g.id == id).ok_or_else(|| "obiettivo sconosciuto".to_owned())
    }

    /// Segna fatto (o non fatto) un obiettivo: serve per quelli di solo testo.
    pub fn set_goal_done(&mut self, id: &str, done: bool) -> CoreResult<Vec<GoalView>> {
        let now = now_ms();
        let goal = self.goal_mut(id)?;
        goal.done = done;
        goal.completed = done.then_some(now);
        let goal = goal.clone();
        self.save_goal(&goal)?;
        Ok(self.goals())
    }

    /// La × di un obiettivo non raggiunto: passa nell'archivio, dove si può riprovare.
    pub fn archive_goal(&mut self, id: &str) -> CoreResult<Vec<GoalView>> {
        let now = now_ms();
        let goal = self.goal_mut(id)?;
        if goal_place(goal, now) == GoalPlace::Missed {
            goal.archived = true;
        }
        let goal = goal.clone();
        self.save_goal(&goal)?;
        Ok(self.goals())
    }

    /// "Riprova" o "Ricomincia": di nuovo attivo da adesso, con la stessa durata di prima (o lo
    /// stesso periodo di calendario). Record e PB ripartono dai valori di adesso.
    pub fn restart_goal(&mut self, id: &str) -> CoreResult<Vec<GoalView>> {
        let now = now_ms();
        let mut goal = self.goal_mut(id)?.clone();
        let duration = match goal.period {
            GoalPeriod::Duration => goal.deadline - goal.created,
            period => period_deadline(period, now, 0, &Local) - now,
        };
        (goal.created, goal.deadline, goal.done, goal.completed, goal.archived) = (now, now + duration, false, None, false);
        let best = match &goal.rule {
            Some(Rule::Record { metric, .. } | Rule::Pb { metric, .. }) => self.pb_of(goal.event.as_deref(), goal.session, *metric),
            _ => None,
        };
        match (&mut goal.rule, best) {
            (Some(Rule::Record { start, .. }), Some((best, _))) => *start = Some(best as f64),
            // si riparte dal PB di adesso, che magari è appena migliorato
            (Some(Rule::Pb { target, start, .. }), Some((best, typical))) => (*target, *start) = (best, Some(typical).filter(|&t| t > best as f64)),
            _ => {}
        }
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

    /// Dopo una solve: gli obiettivi misurabili raggiunti si segnano come completati. Torna la
    /// frase di ognuno, per la notifica.
    pub(super) fn check_goals(&mut self) -> Vec<String> {
        let now = now_ms();
        let reached: Vec<usize> = (0..self.goals.len())
            .filter(|&i| {
                let goal = &self.goals[i];
                goal.rule.is_some() && goal_place(goal, now) == GoalPlace::Active && self.goal_progress_of(goal).is_some_and(|p| p.reached)
            })
            .collect();
        let mut lines = Vec::new();
        for i in reached {
            (self.goals[i].done, self.goals[i].completed) = (true, Some(now));
            let goal = self.goals[i].clone();
            // un salvataggio fallito non deve fermare la solve: l'obiettivo si ricontrolla alla prossima
            if self.save_goal(&goal).is_ok() {
                lines.push(goal_text(&goal, &self.goal_fmt(), self.settings.lang()));
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obiettivi_scritti_e_riletti() {
        let rules = [
            None,
            Some(Rule::Record { metric: Kind::Ao(12), target: 15_000, start: Some(16_200.5) }),
            Some(Rule::Pb { metric: Kind::Single, target: 9_870, start: None }),
            Some(Rule::Count { metric: Kind::Ao(5), target: Some(12_000), count: 10 }),
            Some(Rule::Count { metric: Kind::Single, target: None, count: 100 }),
            Some(Rule::Streak { target: None, count: 20 }),
            Some(Rule::Daily { target: Some(20_000), count: 30, days: 7, consecutive: true }),
            Some(Rule::DayMean { target: 14_000, count: 12, days: 3, consecutive: false }),
            Some(Rule::Success { target: None, count: 50, pct: 90 }),
        ];
        for rule in rules {
            let goal = Goal {
                id: Uuid::now_v7(),
                text: "Testo".to_owned(),
                created: 1_700_000_000_000,
                deadline: 1_700_600_000_000,
                done: rule.is_none(),
                completed: rule.is_none().then_some(1_700_100_000_000),
                archived: false,
                event: Some("333".to_owned()),
                session: Some(Uuid::now_v7()),
                rule,
                period: GoalPeriod::Week,
            };
            assert_eq!(goal_from_json(goal.id, &goal_json(&goal)), Some(goal));
        }
        assert_eq!(goal_from_json(Uuid::nil(), &json!({"text": "x"})), None);
    }

    #[test]
    fn durate_dell_archivio() {
        assert_eq!(duration_text(45_000, true), "45 s");
        assert_eq!(duration_text(12 * 60_000, true), "12 min");
        assert_eq!(duration_text(4 * 3_600_000 + 5 * 60_000, true), "4 h 05 min");
        assert_eq!(duration_text(3 * DAY_MS, true), "3 g");
        assert_eq!(duration_text(3 * DAY_MS + 4 * 3_600_000, false), "3 d 4 h");
    }
}
