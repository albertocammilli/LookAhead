//! Formattazione e lettura dei tempi.
//!
//! Regolamento WCA 9f1: i singoli sono troncati al centesimo, le medie arrotondate al
//! centesimo. Con l'opzione "millesimi" si usa il millisecondo. Tutti i tempi sono
//! millisecondi interi.

use crate::events::EventScoring;
use crate::value::{Ms, PLUS2_MS, Penalty, Val};

/// Parte intera in `h:mm:ss`, `m:ss` o `s`, e cifre decimali.
fn split(ms: Ms, digits: u32) -> (String, String) {
    let scale = 10_i64.pow(digits);
    let total_units = ms.div_euclid(1000 / scale);
    let frac = total_units.rem_euclid(scale);
    let secs = total_units.div_euclid(scale);
    let (h, rem) = (secs.div_euclid(3600), secs.rem_euclid(3600));
    let (m, s) = (rem / 60, rem % 60);
    let base = if h != 0 {
        format!("{h}:{m:02}:{s:02}")
    } else if m != 0 {
        format!("{m}:{s:02}")
    } else {
        format!("{s}")
    };
    (base, format!("{frac:0width$}", width = digits as usize))
}

/// Un tempo come testo: `12.34`, `1:02.34`, `1:00:00.00`. I singoli sono troncati; le medie
/// (`round_half`) arrotondate.
pub fn format_ms(ms: Ms, millis: bool, sep: &str, round_half: bool) -> String {
    let digits = if millis { 3 } else { 2 };
    let unit = 1000 / 10_i64.pow(digits);
    let ms = if round_half { (ms + unit / 2).div_euclid(unit) * unit } else { ms };
    let (base, frac) = split(ms, digits);
    format!("{base}{sep}{frac}")
}

/// Tronca al centesimo (o lascia i millisecondi).
pub fn truncate(ms: Ms, millis: bool) -> Ms {
    if millis { ms } else { ms.div_euclid(10) * 10 }
}

/// Media di `count` tempi di somma `sum`, arrotondata al centesimo (o al millisecondo): il
/// mezzo sale. Il conto è intero, quindi esatto.
pub fn round_avg(sum: i64, count: i64, millis: bool) -> Ms {
    debug_assert!(count > 0);
    let unit = if millis { 1 } else { 10 };
    (2 * sum + unit * count).div_euclid(2 * unit * count) * unit
}

/// Tempo finale con la penalità: `12.34`, `14.34+`, `DNF`.
pub fn format_solve(raw: Ms, penalty: Penalty, millis: bool, sep: &str) -> String {
    match penalty {
        Penalty::Dnf => "DNF".to_owned(),
        Penalty::Plus2 => format_ms(truncate(raw, millis) + PLUS2_MS, millis, sep, false) + "+",
        Penalty::Ok => format_ms(truncate(raw, millis), millis, sep, false),
    }
}

/// Valore di una statistica: `-` se manca, `DNF`, oppure il tempo.
pub fn format_value(v: Val, millis: bool, sep: &str) -> String {
    match v.ms() {
        Some(ms) => format_ms(ms, millis, sep, false),
        None if v.is_dnf() => "DNF".to_owned(),
        None => "-".to_owned(),
    }
}

/// Numero intero di mosse per l'FMC (`28`).
pub fn format_moves_single(moves: i64) -> String {
    moves.to_string()
}

/// Media di mosse FMC (espressa in millesimi di mossa, come `Val`): due decimali (`29.33`).
pub fn format_moves_avg(milli_moves: Ms, sep: &str) -> String {
    let centis = (milli_moves + 5).div_euclid(10);
    format!("{}{sep}{:02}", centis.div_euclid(100), centis.rem_euclid(100))
}

/// Risultato di una solve formattato secondo la misura dell'evento (tempo o mosse FMC).
pub fn format_solve_for(scoring: EventScoring, raw: Ms, penalty: Penalty, millis: bool, sep: &str) -> String {
    match scoring {
        EventScoring::Time => format_solve(raw, penalty, millis, sep),
        EventScoring::Moves => match penalty {
            Penalty::Dnf => "DNF".to_owned(),
            Penalty::Ok | Penalty::Plus2 => format_moves_single(raw),
        },
    }
}

/// Valore di una statistica formattato secondo la misura dell'evento (`single`: intero per FMC,
/// due decimali per medie e deviazioni).
pub fn format_value_for(scoring: EventScoring, v: Val, single: bool, millis: bool, sep: &str) -> String {
    match scoring {
        EventScoring::Time => format_value(v, millis, sep),
        EventScoring::Moves => match v.ms() {
            Some(ms) if single => format_moves_single(ms.div_euclid(1000)),
            Some(ms) => format_moves_avg(ms, sep),
            None if v.is_dnf() => "DNF".to_owned(),
            None => "-".to_owned(),
        },
    }
}

/// Durata leggibile: `2 h 05 min`, `12 min 30 s` (o `12 min` senza secondi), `45 s`.
pub fn format_span(ms: Option<Ms>, seconds: bool) -> String {
    let Some(ms) = ms else {
        return "-".to_owned();
    };
    let s = ms.div_euclid(1000);
    let (h, rem) = (s.div_euclid(3600), s.rem_euclid(3600));
    let (m, sec) = (rem / 60, rem % 60);
    if h != 0 {
        format!("{h} h {m:02} min")
    } else if m != 0 {
        if seconds { format!("{m} min {sec:02} s") } else { format!("{m} min") }
    } else {
        format!("{sec} s")
    }
}

/// Percentuale all'italiana, in valore assoluto (`12%` o `12,50%`); con `sign` anche il segno
/// (`+3%` / `−3%`, mai davanti a uno zero); senza `symbol` solo il numero. `-` se manca.
pub fn format_pct(v: Option<f64>, sign: bool, symbol: bool, decimals: usize) -> String {
    let Some(v) = v.filter(|v| v.is_finite()) else {
        return "-".to_owned();
    };
    let mut s = format!("{:.*}", decimals, v.abs()).replace('.', ",");
    if sign && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        s.insert_str(0, if v > 0.0 { "+" } else { "\u{2212}" });
    }
    if symbol {
        s.push('%');
    }
    s
}

/// Cosa vale un numero scritto senza separatori nell'inserimento manuale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntUnit {
    /// Le ultime due cifre sono i centesimi: `1234` = 12.34.
    Centis,
    /// Secondi interi: `12` = 12.00.
    Seconds,
    /// Millisecondi: `12340` = 12.34.
    Millis,
}

fn digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn digits_or_zero(text: &str) -> Option<i64> {
    if text.is_empty() { Some(0) } else { digits(text) }
}

/// Ore, minuti e secondi in millisecondi, senza traboccare.
fn hms_ms(h: i64, m: i64, s: i64) -> Option<Ms> {
    h.checked_mul(3600)?
        .checked_add(m.checked_mul(60)?)?
        .checked_add(s)?
        .checked_mul(1000)
}

/// Il testo di un tempo in millisecondi (senza penalità), o `None` se non è un tempo.
///
/// Senza separatore le ultime due cifre sono i centesimi (con [`IntUnit::Centis`]):
/// `1234` = 12.34, `5` = 0.05, `12345` = 1:23.45, `1234567` = 1:23:45.67.
/// Con separatore (`.` o `,`; `:` per minuti e ore): `12.3` = 12.30, `1:23,45` = 83.45.
/// Le cifre oltre i millesimi si scartano.
pub fn parse_time_text(text: &str, unit: IntUnit) -> Option<Ms> {
    let t: String = text.trim().chars().filter(|&c| c != ' ').collect();
    let t = t.replace(',', ".");
    if t.is_empty() {
        return None;
    }
    if t.bytes().all(|b| b.is_ascii_digit()) {
        return match unit {
            IntUnit::Seconds => digits(&t)?.checked_mul(1000),
            IntUnit::Millis => digits(&t),
            IntUnit::Centis => {
                let cut = |s: &str| s.len().saturating_sub(2);
                let (rest, cs) = t.split_at(cut(&t));
                let (rest, s) = rest.split_at(cut(rest));
                let (h, m) = rest.split_at(cut(rest));
                let ms = hms_ms(digits_or_zero(h)?, digits_or_zero(m)?, digits_or_zero(s)?)?;
                ms.checked_add(digits(cs)? * 10)
            }
        };
    }
    let mut parts: Vec<&str> = t.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let last = parts.pop()?;
    let (h, m) = match parts[..] {
        [] => (0, 0),
        [m] => (0, digits(m)?),
        [h, m] => (digits(h)?, digits(m)?),
        _ => return None,
    };
    let (secs, frac) = match last.split_once('.') {
        Some((secs, frac)) => (secs, frac),
        None => (last, ""),
    };
    if secs.is_empty() && frac.is_empty() {
        return None;
    }
    let s = digits_or_zero(secs)?;
    if !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let frac: String = frac.chars().take(3).collect();
    let thousandths = digits(&format!("{frac:0<3}"))?;
    hms_ms(h, m, s)?.checked_add(thousandths)
}

/// Il testo dentro un DNF (`dnf(12.34)` → `12.34`, `1234dnf` → `1234`), o `None` se il testo
/// non è un DNF. Un DNF senza tempo dà la stringa vuota.
fn dnf_inner(t: &str) -> Option<&str> {
    let lower = t.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("dnf") {
        let rest = rest.trim_start();
        if rest.is_empty() {
            return Some("");
        }
        if rest.len() >= 2 && rest.starts_with('(') && rest.ends_with(')') {
            let start = t.len() - rest.len() + 1;
            return Some(&t[start..t.len() - 1]);
        }
    }
    if lower.ends_with("dnf") {
        return Some(t[..t.len() - 3].trim_end());
    }
    None
}

/// Inserimento manuale: tempo del timer in millisecondi e penalità, o `None`.
///
/// Con il `+` finale il tempo scritto è quello finale, che comprende già i due secondi:
/// `1648+` è 16.48+ con 14.48 sul timer. Un tempo con `+` non superiore a due secondi non è
/// valido. `DNF`, `DNF(12.34)`, `1234dnf` sono DNF (senza tempo: zero sul timer).
pub fn parse_manual(text: &str, unit: IntUnit) -> Option<(Ms, Penalty)> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(inner) = dnf_inner(t) {
        let raw = if inner.is_empty() { 0 } else { parse_time_text(inner, unit)? };
        return Some((raw, Penalty::Dnf));
    }
    let (t, penalty) = match t.strip_suffix('+') {
        Some(t) => (t, Penalty::Plus2),
        None => (t, Penalty::Ok),
    };
    let mut raw = parse_time_text(t, unit)?;
    if penalty == Penalty::Plus2 {
        raw -= PLUS2_MS;
    }
    (raw > 0).then_some((raw, penalty))
}
