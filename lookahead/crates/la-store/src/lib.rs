//! SQLite locale, migrazioni, import dei dati dell'app Python e backup.
//!
//! Per ora c'è la lettura dei formati di partenza: i file dell'app Python ([`legacy`]) e gli
//! export di csTimer ([`cstimer`]). Sono funzioni pure, dal testo alle sessioni: i file di
//! origine non vengono mai modificati.

pub mod cstimer;
pub mod db;
pub mod legacy;

use serde_json::Value;

/// Il testo che Python darebbe con `str()` per un valore semplice; vuoto per liste e oggetti.
fn text_of(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Null => "None".to_owned(),
        Value::Array(_) | Value::Object(_) => String::new(),
    }
}

/// Un numero JSON come intero, troncando i decimali; `None` se non è un numero o non ci sta.
fn int_of_number(value: &Value) -> Option<i64> {
    let n = value.as_number()?;
    if let Some(i) = n.as_i64() {
        return Some(i);
    }
    let f = n.as_f64()?.trunc();
    (f.is_finite() && f.abs() < 9.0e18).then_some(f as i64)
}

/// Secondi (anche con la virgola) in millisecondi interi.
fn seconds_to_ms(seconds: f64) -> Option<i64> {
    let ms = (seconds * 1000.0).round();
    (ms.is_finite() && ms.abs() < 9.0e18).then_some(ms as i64)
}
