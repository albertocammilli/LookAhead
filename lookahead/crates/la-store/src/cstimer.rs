//! Lettura di un export di csTimer.

use std::fmt;

use la_core::Penalty;
use la_core::events::cstimer_event;
use la_core::model::{ImportedSession, Solve};
use serde_json::{Map, Value};

use crate::{int_of_number, seconds_to_ms, text_of};

/// Perché un export non si è potuto leggere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsTimerError {
    /// Non è JSON valido (il file o una sua parte scritta come testo).
    Json(String),
    /// Nel file non c'è nessuna sessione di csTimer.
    NoSessions,
}

impl fmt::Display for CsTimerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsTimerError::Json(e) => write!(f, "file illeggibile: {e}"),
            CsTimerError::NoSessions => f.write_str("nessuna sessione di csTimer trovata nel file"),
        }
    }
}

impl std::error::Error for CsTimerError {}

/// Una sessione saltata perché il suo puzzle non è tra gli eventi dell'app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub name: String,
    /// Tipo di scramble di csTimer (`555wca`, `666wca`...).
    pub scr_type: String,
    /// Quanti tempi conteneva.
    pub count: usize,
}

/// Le sessioni lette da un export, nell'ordine di csTimer, e quelle saltate.
#[derive(Clone, Debug)]
pub struct CsTimerImport {
    pub sessions: Vec<ImportedSession>,
    pub skipped: Vec<Skipped>,
}

/// csTimer scrive alcune parti come testo JSON dentro il JSON: questa le apre.
fn unwrap_text(value: &Value) -> Result<Value, CsTimerError> {
    match value {
        Value::String(text) => serde_json::from_str(text).map_err(|e| CsTimerError::Json(e.to_string())),
        other => Ok(other.clone()),
    }
}

/// `int()` di Python per quello che csTimer può aver scritto: numeri, ma anche testo.
fn int_of(value: &Value) -> Option<i64> {
    match value {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::String(s) => s.trim().parse().ok(),
        other => int_of_number(other),
    }
}

/// Data di una solve in millisecondi: `Ok(None)` se manca, `Err` se c'è ma non è leggibile.
fn date_of(value: Option<&Value>) -> Result<Option<i64>, ()> {
    let seconds = match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => return Ok(None),
        Some(Value::Bool(true)) => 1.0,
        Some(Value::Number(n)) => n.as_f64().ok_or(())?,
        Some(Value::String(s)) if s.is_empty() => return Ok(None),
        Some(Value::String(s)) => s.trim().parse::<f64>().map_err(|_| ())?,
        Some(Value::Array(a)) if a.is_empty() => return Ok(None),
        Some(Value::Object(o)) if o.is_empty() => return Ok(None),
        Some(_) => return Err(()),
    };
    if seconds == 0.0 {
        return Ok(None);
    }
    seconds_to_ms(seconds).filter(|_| seconds.is_finite()).map(Some).ok_or(())
}

/// Una solve di csTimer: `[[penalità, tempo], scramble, commento, data]`.
fn solve_from(item: &Value, previous_date: i64) -> Option<Solve> {
    let t = item.as_array()?;
    let tm = t.first()?.as_array()?;
    let (pen, raw) = (int_of(tm.first()?)?, int_of(tm.get(1)?)?);
    let penalty = match pen {
        -1 => Penalty::Dnf,
        2000 => Penalty::Plus2,
        _ => Penalty::Ok,
    };
    // senza data: quella della solve prima (zero per la prima), così le date restano in ordine
    let date = date_of(t.get(3)).ok()?.unwrap_or(previous_date);
    let mut solve = Solve::new(raw, penalty, t.get(1).map(text_of).unwrap_or_default(), date);
    solve.comment = t.get(2).map(text_of).unwrap_or_default();
    Some(solve)
}

/// Legge il testo di un export di csTimer. Le sessioni vuote si saltano in silenzio, quelle
/// di puzzle che l'app non ha finiscono in `skipped`, le solve rovinate si saltano.
pub fn parse_cstimer(text: &str) -> Result<CsTimerImport, CsTimerError> {
    let data: Value = serde_json::from_str(text).map_err(|e| CsTimerError::Json(e.to_string()))?;
    let data = data.as_object().ok_or(CsTimerError::NoSessions)?;
    let properties = unwrap_text(data.get("properties").unwrap_or(&Value::Null))?;
    let session_data = unwrap_text(properties.get("sessionData").unwrap_or(&Value::Null))?;
    let empty = Map::new();
    let meta_of = |index: &str| session_data.get(index).and_then(Value::as_object).unwrap_or(&empty);

    let mut keys: Vec<(f64, u64, &str, &str)> = Vec::new();
    for key in data.keys() {
        let Some(index) = key.strip_prefix("session").filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let Ok(number) = index.parse::<u64>() else { continue };
        let rank = meta_of(index).get("rank").and_then(Value::as_f64).unwrap_or(number as f64);
        keys.push((rank, number, key, index));
    }
    if keys.is_empty() {
        return Err(CsTimerError::NoSessions);
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));

    let mut out = CsTimerImport { sessions: Vec::new(), skipped: Vec::new() };
    for (_, _, key, index) in keys {
        let times = unwrap_text(&data[key])?;
        let times = times.as_array().map_or(&[][..], Vec::as_slice);
        if times.is_empty() {
            continue;
        }
        let meta = meta_of(index);
        let name = meta.get("name").map_or_else(|| index.to_owned(), text_of);
        let opt = meta.get("opt").and_then(Value::as_object);
        let scr_type =
            opt.and_then(|o| o.get("scrType")).or_else(|| meta.get("scr")).map_or_else(|| "333".to_owned(), text_of);
        let Some(event) = cstimer_event(&scr_type) else {
            out.skipped.push(Skipped { name, scr_type, count: times.len() });
            continue;
        };
        let mut solves: Vec<Solve> = Vec::new();
        for item in times {
            let previous = solves.last().map_or(0, |s| s.date);
            solves.extend(solve_from(item, previous));
        }
        if !solves.is_empty() {
            out.sessions.push(ImportedSession { name, event: event.to_owned(), solves });
        }
    }
    Ok(out)
}
