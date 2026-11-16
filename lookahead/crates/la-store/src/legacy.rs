//! Lettura di `sessions.json` e dei backup dell'app Python (formato `cstimerpro`, versione 1).
//!
//! Sessioni e solve rovinate si saltano una per una; le sessioni a fasi e quelle degli eventi
//! tolti (Cross, F2L) non si importano. Gli identificativi nascono dal contenuto: leggere due
//! volte lo stesso file dà le stesse sessioni e le stesse solve, così un secondo import non
//! crea doppioni.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use la_core::competition::{Attempt, Round};
use la_core::events::CompFormat;
use la_core::{Ms, Penalty};
use la_core::events::{DEFAULT_EVENT, REMOVED_EVENTS, find_event};
use la_core::model::{Lang, Session, SessionId, SessionKind, Solve, Training};
use la_core::progress::{Goal, GoalPeriod, Rule, RuleKind, migrate_goals};
use la_core::stats::Kind;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{int_of_number, seconds_to_ms, text_of};

/// Nome del formato nei file dell'app Python.
pub const FORMAT: &str = "cstimerpro";

/// Spazio dei nomi degli identificativi che nascono dai dati vecchi.
const NAMESPACE: Uuid = Uuid::from_u128(0x6f1b_2c5e_8d43_4a7b_9c1e_2f5a_0b7d_3e91);

/// Perché un file non si è potuto leggere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyError {
    /// Non è JSON valido.
    Json(String),
    /// È JSON, ma non ha la forma di un file di sessioni.
    Shape,
    /// Non è un backup di Look Ahead.
    NotABackup,
}

impl fmt::Display for LegacyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LegacyError::Json(e) => write!(f, "file illeggibile: {e}"),
            LegacyError::Shape => f.write_str("il file non contiene sessioni"),
            LegacyError::NotABackup => f.write_str("il file non è un backup di Look Ahead"),
        }
    }
}

impl std::error::Error for LegacyError {}

/// Quello che si è letto da un file dell'app Python.
#[derive(Clone, Debug)]
pub struct LegacyData {
    pub sessions: Vec<Session>,
    /// La sessione che era aperta, se è tra quelle lette.
    pub current: Option<SessionId>,
    /// Sessioni non importate perché a fasi o di eventi tolti.
    pub removed: usize,
    /// Sessioni rovinate, saltate.
    pub skipped_sessions: usize,
    /// Solve rovinate, saltate.
    pub skipped_solves: usize,
}

/// Legge il testo di `sessions.json`. `now` (millisecondi) è la data di creazione delle
/// sessioni vuote che non ne hanno una.
pub fn parse_sessions(text: &str, lang: Lang, millis: bool, now: i64) -> Result<LegacyData, LegacyError> {
    let data: Value = serde_json::from_str(text).map_err(|e| LegacyError::Json(e.to_string()))?;
    sessions_from(&data, lang, millis, now)
}

/// Legge il testo di un backup: come [`parse_sessions`], ma il file deve dichiararsi di Look
/// Ahead. Restituisce anche il documento intero, per le altre parti (impostazioni, profilo, gare).
pub fn parse_backup(text: &str, lang: Lang, millis: bool, now: i64) -> Result<(LegacyData, Value), LegacyError> {
    let data: Value = serde_json::from_str(text).map_err(|e| LegacyError::Json(e.to_string()))?;
    if data.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(LegacyError::NotABackup);
    }
    Ok((sessions_from(&data, lang, millis, now)?, data))
}

/// Le sessioni di un documento già letto.
pub fn sessions_from(data: &Value, lang: Lang, millis: bool, now: i64) -> Result<LegacyData, LegacyError> {
    let object = data.as_object().ok_or(LegacyError::Shape)?;
    let list: &[Value] = match object.get("sessions") {
        None => &[],
        Some(Value::Array(list)) => list,
        Some(_) => return Err(LegacyError::Shape),
    };
    let mut out = LegacyData { sessions: Vec::new(), current: None, removed: 0, skipped_sessions: 0, skipped_solves: 0 };
    let mut by_old_id: HashMap<String, SessionId> = HashMap::new();
    let mut used: HashSet<SessionId> = HashSet::new();
    for (index, item) in list.iter().enumerate() {
        let Some(d) = item.as_object() else {
            out.skipped_sessions += 1;
            continue;
        };
        if is_removed(d) {
            out.removed += 1;
            continue;
        }
        let old_id = d.get("id").filter(|v| is_truthy(v)).map(text_of);
        let name = d.get("name").map_or_else(|| default_title(lang).to_owned(), text_of);
        // con l'identificativo vecchio: lo stesso seme di [`session_id`]
        let seed = match &old_id {
            Some(id) => format!("sessione/{id}"),
            None => format!("sessione-senza-id/{index}/{name}"),
        };
        let mut id = Uuid::new_v5(&NAMESPACE, seed.as_bytes());
        let mut copy = 1;
        while !used.insert(id) {
            copy += 1;
            id = Uuid::new_v5(&NAMESPACE, format!("{seed}#{copy}").as_bytes());
        }
        if let Some(old) = old_id {
            by_old_id.entry(old).or_insert(id);
        }
        out.sessions.push(session_from(d, id, name, millis, now, &mut out.skipped_solves));
    }
    out.current = object.get("current").and_then(Value::as_str).and_then(|old| by_old_id.get(old).copied());
    Ok(out)
}

fn default_title(lang: Lang) -> &'static str {
    match lang {
        Lang::It => "Sessione",
        Lang::En => "Session",
    }
}

/// Vero come in Python: non nullo, non falso, non zero, non vuoto.
fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Sessioni a fasi (tempi divisi) e di eventi tolti.
fn is_removed(d: &Map<String, Value>) -> bool {
    let event = d.get("event").and_then(Value::as_str);
    d.get("kind").and_then(Value::as_str) == Some("phases") || event.is_some_and(|e| REMOVED_EVENTS.contains(&e))
}

/// Data di una sessione in millisecondi: `default` se manca o non è un numero.
fn stamp(value: Option<&Value>, default: i64) -> i64 {
    value.and_then(Value::as_f64).and_then(seconds_to_ms).unwrap_or(default)
}

fn session_from(
    d: &Map<String, Value>,
    id: SessionId,
    name: String,
    millis: bool,
    now: i64,
    skipped_solves: &mut usize,
) -> Session {
    let event = d.get("event").and_then(Value::as_str).filter(|e| find_event(e).is_some()).unwrap_or(DEFAULT_EVENT);
    let kind = d.get("kind").and_then(Value::as_str).and_then(SessionKind::from_name).unwrap_or_default();
    let mut solves = Vec::new();
    let mut seen: HashMap<(i64, i64), u32> = HashMap::new();
    for item in d.get("solves").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        match solve_from(item) {
            Some(mut solve) => {
                // stessa data e stesso tempo nella stessa sessione: si distinguono per ordine
                let n = seen.entry((solve.date, solve.raw)).or_insert(0);
                let seed = format!("{id}/{}/{}/{n}", solve.date, solve.raw);
                *n += 1;
                solve.id = Uuid::new_v5(&NAMESPACE, seed.as_bytes());
                solves.push(solve);
            }
            None => *skipped_solves += 1,
        }
    }
    let created = stamp(d.get("created"), solves.first().map_or(now, |s| s.date));
    let mut session = Session::new(name, event, created, millis);
    session.id = id;
    session.used = stamp(d.get("used"), created);
    session.kind = kind;
    if kind == SessionKind::Training
        && let Some(t) = d.get("training").and_then(Value::as_object)
    {
        session.training = Training {
            set: t.get("set").and_then(Value::as_str).unwrap_or_default().to_owned(),
            cases: t
                .get("cases")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default(),
        };
    }
    session.with_solves(solves)
}

/// Un numero in posizione `i`: zero se la lista è più corta, `None` se lì non c'è un numero.
fn number_at(a: &[Value], i: usize) -> Option<&Value> {
    const ZERO: &Value = &Value::Null;
    match a.get(i) {
        None => Some(ZERO),
        Some(v) => v.is_number().then_some(v),
    }
}

/// Una solve: `[tempo, penalità, scramble, data, commento, {case, recon}]`, con gli elementi
/// mancanti al loro valore vuoto. `None` se tempo, penalità o data non sono numeri.
fn solve_from(item: &Value) -> Option<Solve> {
    let a = item.as_array()?;
    let int = |i: usize| number_at(a, i).and_then(|v| if v.is_null() { Some(0) } else { int_of_number(v) });
    let (raw, penalty) = (int(0)?, int(1)?);
    let date = match number_at(a, 3)? {
        Value::Null => 0,
        v => seconds_to_ms(v.as_f64()?)?,
    };
    let text = |i: usize| a.get(i).map(text_of).unwrap_or_default();
    let extra = a.get(5).and_then(Value::as_object);
    let extra_text = |key: &str| extra.and_then(|e| e.get(key)).map(text_of).unwrap_or_default();
    Some(Solve {
        id: Uuid::nil(),
        raw,
        penalty: Penalty::from_code(penalty),
        scramble: text(2),
        date,
        comment: text(4),
        case: extra_text("case"),
        recon: extra_text("recon"),
    })
}

/// L'identificativo che prende qui la sessione che nell'app Python aveva l'identificativo `old`:
/// serve agli obiettivi che valgono in una sola sessione.
pub fn session_id(old: &str) -> SessionId {
    Uuid::new_v5(&NAMESPACE, format!("sessione/{old}").as_bytes())
}

/// Profilo e obiettivi letti da `personal.json` o dalla parte "personal" di un backup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Personal {
    pub name: String,
    pub bio: String,
    /// Dove sta l'immagine del profilo sul PC dell'app Python (vuoto se non c'è).
    pub avatar: String,
    /// Gli obiettivi, nell'ordine del file.
    pub goals: Vec<Goal>,
    /// Obiettivi rovinati, saltati.
    pub skipped_goals: usize,
}

/// Legge profilo e obiettivi. Nome, bio e lista degli obiettivi del tipo sbagliato valgono come
/// vuoti (come nell'app Python); gli obiettivi rovinati si saltano uno per uno. Nei file di
/// prima che gli obiettivi scaduti restassero al loro posto (`goals_version` minore di 2) quelli
/// già scaduti a `now` (millisecondi) vanno nell'archivio.
pub fn parse_personal(data: &Value, now: i64) -> Result<Personal, LegacyError> {
    let object = data.as_object().ok_or(LegacyError::Shape)?;
    let text = |key: &str| object.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut out = Personal { name: text("name"), bio: text("bio"), avatar: text("avatar"), ..Personal::default() };
    let mut used: HashSet<Uuid> = HashSet::new();
    for (index, item) in object.get("goals").and_then(Value::as_array).map_or(&[][..], Vec::as_slice).iter().enumerate() {
        match item.as_object().and_then(|d| goal_from(d, index)) {
            Some(mut goal) => {
                let base = goal.id;
                let mut copy = 1;
                while !used.insert(goal.id) {
                    copy += 1;
                    goal.id = Uuid::new_v5(&NAMESPACE, format!("obiettivo/{base}#{copy}").as_bytes());
                }
                out.goals.push(goal);
            }
            None => out.skipped_goals += 1,
        }
    }
    // un numero di versione che non è un intero vale come mancante
    let version = object.get("goals_version").filter(|v| v.is_i64() || v.is_u64()).and_then(Value::as_i64).unwrap_or(1);
    migrate_goals(&mut out.goals, version, now);
    Ok(out)
}

/// Un obiettivo dell'app Python: date in secondi, tempi in millisecondi, la sessione con il suo
/// identificativo vecchio. Senza `kind` è di solo testo. `None` se manca qualcosa che serve.
fn goal_from(d: &Map<String, Value>, index: usize) -> Option<Goal> {
    let time = |key: &str| d.get(key).and_then(Value::as_f64).and_then(seconds_to_ms);
    let whole = |key: &str, default: usize| match d.get(key) {
        None | Some(Value::Null) => Some(default),
        Some(v) => int_of_number(v).and_then(|n| usize::try_from(n).ok()),
    };
    let truthy = |key: &str| d.get(key).is_some_and(is_truthy);
    let (created, deadline) = (time("created")?, time("deadline")?);
    let text = d.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    let rule = match d.get("kind").filter(|k| !k.is_null()) {
        None => None,
        Some(kind) => {
            let kind = RuleKind::from_name(kind.as_str()?)?;
            let metric: Kind = d.get("metric").map_or(Some("single"), Value::as_str)?.parse().ok()?;
            let target = match d.get("target") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_f64().filter(|t| t.is_finite() && *t > 0.0)?.round() as Ms),
            };
            let start = d.get("start").and_then(Value::as_f64).filter(|s| s.is_finite());
            let (count, days, consecutive) = (whole("count", 1)?, whole("days", 1)?, truthy("consecutive"));
            Some(match kind {
                RuleKind::Record => Rule::Record { metric, target: target?, start },
                RuleKind::Pb => Rule::Pb { metric, target: target?, start },
                RuleKind::Count => Rule::Count { metric, target, count },
                RuleKind::Streak => Rule::Streak { target, count },
                RuleKind::Daily => Rule::Daily { target, count, days, consecutive },
                RuleKind::DayMean => Rule::DayMean { target: target?, count, days, consecutive },
                RuleKind::Success => Rule::Success { target, count, pct: whole("pct", 80)? },
            })
        }
    };
    // l'identificativo nasce da quello vecchio: un secondo import ritrova lo stesso obiettivo
    let seed = match d.get("id").filter(|v| is_truthy(v)) {
        Some(old) => format!("obiettivo/{}", text_of(old)),
        None => format!("obiettivo-senza-id/{index}/{created}/{text}"),
    };
    let event = d.get("event").and_then(Value::as_str).filter(|e| !e.is_empty()).map(str::to_owned);
    Some(Goal {
        id: Uuid::new_v5(&NAMESPACE, seed.as_bytes()),
        text,
        created,
        deadline,
        done: truthy("done"),
        completed: time("completed"),
        archived: truthy("archived"),
        // la sessione conta solo se c'è anche l'evento
        session: d.get("session").filter(|v| is_truthy(v) && event.is_some()).map(|old| session_id(&text_of(old))),
        event,
        rule,
        period: d.get("period").and_then(Value::as_str).and_then(GoalPeriod::from_name).unwrap_or_default(),
    })
}

/// Le gare lette da `competitions.json` o dalla parte "competitions" di un backup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Competitions {
    pub rounds: Vec<Round>,
    /// Per evento: gli ultimi cutoff e tempo limite usati.
    pub limits: BTreeMap<String, (Ms, Ms)>,
}

/// Legge le gare. I turni delle vecchie sfide (con `challenge`) si scartano; se un turno o un
/// tentativo è rovinato tutto il documento è rifiutato, come nell'app Python (che in quel caso
/// tiene le gare che ha già).
pub fn parse_competitions(data: &Value) -> Result<Competitions, LegacyError> {
    let object = data.as_object().ok_or(LegacyError::Shape)?;
    let rounds = match object.get("rounds") {
        None => &[][..],
        Some(Value::Array(list)) => list,
        Some(_) => return Err(LegacyError::Shape),
    };
    let mut out = Competitions::default();
    let mut used: HashSet<Uuid> = HashSet::new();
    for item in rounds {
        let d = item.as_object().ok_or(LegacyError::Shape)?;
        if d.get("challenge").is_some_and(is_truthy) {
            continue;
        }
        let mut round = round_from(d).ok_or(LegacyError::Shape)?;
        let mut copy = 1;
        while !used.insert(round.id) {
            copy += 1;
            round.id = Uuid::new_v5(&NAMESPACE, format!("gara/{}#{copy}", text_of(&d["id"])).as_bytes());
        }
        out.rounds.push(round);
    }
    let limits = match object.get("limits") {
        None => return Ok(out),
        Some(Value::Object(limits)) => limits,
        Some(_) => return Err(LegacyError::Shape),
    };
    for (event, value) in limits {
        if let Some(pair) = clean_limits(value) {
            out.limits.insert(event.clone(), pair);
        }
    }
    Ok(out)
}

/// `[cutoff, tempo limite]` salvati (millisecondi, non negativi); `None` se non sono due numeri.
fn clean_limits(value: &Value) -> Option<(Ms, Ms)> {
    let [cutoff, limit] = value.as_array()?.as_slice() else { return None };
    let clean = |v: &Value| int_of_number(v).filter(|_| v.as_f64().is_some_and(|f| f >= 0.0));
    Some((clean(cutoff)?, clean(limit)?))
}

/// Un turno: mancano dei campi o sono del tipo sbagliato → `None`.
fn round_from(d: &Map<String, Value>) -> Option<Round> {
    let text = |key: &str| d.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |key: &str| d.get(key).and_then(int_of_number);
    let limit = number("limit")?;
    let old_id = text_of(d.get("id")?);
    let attempts = d.get("attempts")?.as_array()?.iter().map(|a| attempt_from(a, limit)).collect::<Option<Vec<_>>>()?;
    Some(Round {
        id: Uuid::new_v5(&NAMESPACE, format!("gara/{old_id}").as_bytes()),
        date: seconds_to_ms(d.get("date")?.as_f64()?)?,
        event: text("event")?,
        format: CompFormat::from_name(&text("fmt")?)?,
        name: text("name")?,
        round_name: text("round_name")?,
        competitor: text("competitor")?,
        cutoff: number("cutoff")?,
        limit,
        attempts,
        group: text("group").unwrap_or_default(),
        competitor_id: text("competitor_id").unwrap_or_default(),
    })
}

/// Un tentativo. `round_limit`: il tempo limite del turno, per i file di prima che non lo
/// salvavano nel tentativo (avevano `over_limit`, calcolato dal solo tempo del timer).
fn attempt_from(item: &Value, round_limit: Ms) -> Option<Attempt> {
    let a = item.as_object()?;
    let mut attempt = Attempt {
        raw: int_of_number(a.get("raw")?)?,
        penalty: Penalty::from_code(int_of_number(a.get("penalty")?)?),
        scramble: a.get("scramble")?.as_str()?.to_owned(),
        date: seconds_to_ms(a.get("date")?.as_f64()?)?,
        extra: a.get("extra").and_then(Value::as_str).unwrap_or_default().to_owned(),
        limit: round_limit,
    };
    match a.get("limit") {
        Some(limit) => attempt.limit = int_of_number(limit)?,
        None => {
            if a.get("over_limit").is_some_and(is_truthy) && !attempt.over_limit() {
                attempt.penalty = Penalty::Dnf;
            }
        }
    }
    Some(attempt)
}
