//! Ricerca nella lista dei tempi.
//!
//! Una sola riga di testo, con condizioni che si sommano:
//! - parole (o "frasi tra virgolette"): il commento le contiene (maiuscole e accenti non contano);
//! - tempi (i DNF no): `<12`, `>15`, `<=9.5`, `10-12` (da 10.00 a 12.00 escluso), `12` (tutti i
//!   12.xx), `12.3` (12.30-12.39), `1:05` (1:05.xx);
//! - date: `21/09`, `21/09/2026`, `21/09-23/09`, `oggi`, `ieri`, `last:7d`;
//! - penalità: `dnf`, `+2`, `clean`;
//! - record: `pb`, `pb2`, `ao5:pb`;
//! - campi: `comment:testo`, `scramble:R2`, `case:*` (qualsiasi contenuto), e `*` da solo per
//!   le solve con un commento o una ricostruzione.

use chrono::{Datelike, Days, NaiveDate, TimeZone};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::calendar::midnight_ms;
use crate::model::{Session, Solve};
use crate::stats::{Kind, SessionStats, best_values, ranks_of};
use crate::timefmt::{IntUnit, parse_time_text};
use crate::value::{Ms, Penalty};

/// Minuscole senza accenti.
pub fn normalize(text: &str) -> String {
    text.to_lowercase().nfd().filter(|&c| !is_combining_mark(c)).collect()
}

/// Campo di una solve in cui cercare con `nome:testo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Comment,
    Recon,
    Case,
    Scramble,
}

impl Field {
    fn from_name(name: &str) -> Option<Field> {
        match name.to_ascii_lowercase().as_str() {
            "comment" => Some(Field::Comment),
            "recon" => Some(Field::Recon),
            "case" => Some(Field::Case),
            "scramble" => Some(Field::Scramble),
            _ => None,
        }
    }

    fn of(self, solve: &Solve) -> &str {
        match self {
            Field::Comment => &solve.comment,
            Field::Recon => &solve.recon,
            Field::Case => &solve.case,
            Field::Scramble => &solve.scramble,
        }
    }
}

/// Una ricerca già letta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Parole (già normalizzate) che il commento deve contenere.
    pub words: Vec<String>,
    /// Intervalli di tempo in millisecondi, `[da, a)`. [`Ms::MIN`] e [`Ms::MAX`] = senza limite.
    pub time_ranges: Vec<(Ms, Ms)>,
    /// Intervalli di giorni locali: dal primo giorno al giorno dopo l'ultimo.
    pub date_ranges: Vec<(NaiveDate, NaiveDate)>,
    pub dnf: bool,
    pub plus2: bool,
    /// Solo solve senza penalità.
    pub clean: bool,
    /// Solo solve con un commento o una ricostruzione.
    pub annotated: bool,
    /// Testo (già normalizzato) da trovare in un campo; `*` = qualsiasi contenuto.
    pub fields: Vec<(Field, String)>,
    /// Posizione in classifica di una statistica: `(Ao(5), 1)` = l'ao5 record.
    pub ranks: Vec<(Kind, usize)>,
}

impl Query {
    /// Nessuna condizione: la ricerca mostra tutto.
    pub fn is_empty(&self) -> bool {
        *self == Query::default()
    }
}

/// Le date più vecchie non valgono come date, e `last:` parte da qui.
fn first_day() -> NaiveDate {
    NaiveDate::from_ymd_opt(1970, 1, 2).expect("data valida")
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Un tempo scritto: cifre, eventuali `:cifre`, eventuali decimali dopo `.` o `,`.
fn is_time(s: &str) -> bool {
    let (whole, frac) = match s.rfind(['.', ',']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let whole_ok = match whole.split_once(':') {
        Some((minutes, seconds)) => all_digits(minutes) && all_digits(seconds),
        None => all_digits(whole),
    };
    whole_ok && frac.is_none_or(all_digits)
}

/// Una data scritta: `g/m`, `g/m/aa` o `g/m/aaaa`.
fn is_date(s: &str) -> bool {
    let parts: Vec<&str> = s.split('/').collect();
    let short = |p: &str| all_digits(p) && p.len() <= 2;
    match parts[..] {
        [d, m] => short(d) && short(m),
        [d, m, y] => short(d) && short(m) && all_digits(y) && (2..=4).contains(&y.len()),
        _ => false,
    }
}

/// Le due metà di `a-b` (o `a–b`) se entrambe passano `check`.
fn split_range(tok: &str, check: fn(&str) -> bool) -> Option<(&str, &str)> {
    tok.char_indices().filter(|&(_, c)| c == '-' || c == '\u{2013}').find_map(|(i, c)| {
        let (a, b) = (tok[..i].trim_end(), tok[i + c.len_utf8()..].trim_start());
        (check(a) && check(b)).then_some((a, b))
    })
}

/// Tempo scritto → valore in millisecondi e ampiezza della cifra meno significativa.
fn time_value(text: &str) -> Option<(Ms, Ms)> {
    let ms = if text.contains(['.', ',', ':']) {
        parse_time_text(text, IntUnit::Centis)?
    } else {
        parse_time_text(&format!("{text}."), IntUnit::Centis)?
    };
    let width = match text.rfind(['.', ',']) {
        Some(i) => 10_i64.pow(3_u32.saturating_sub((text.len() - i - 1) as u32)),
        None => 1000,
    };
    Some((ms, width))
}

/// Data scritta (`21/09`, `21/09/26`, `21/09/2026`); `None` se non esiste o è troppo vecchia.
/// Senza anno vale l'ultima volta che quel giorno è passato.
fn parse_date(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let parts: Vec<u32> = text.split('/').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let mut year = match parts.get(2) {
        Some(&y) => y as i32,
        None => today.year(),
    };
    if year < 100 {
        year += 2000;
    }
    let mut date = NaiveDate::from_ymd_opt(year, parts[1], parts[0])?;
    if parts.len() == 2 && date > today {
        date = date.with_year(date.year() - 1)?; // "21/12" a gennaio: il dicembre scorso
    }
    (date >= first_day()).then_some(date)
}

/// Dal giorno `a` al giorno `b` compresi.
fn day_range(a: NaiveDate, b: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let end = b.checked_add_days(Days::new(1)).filter(|d| d.year() <= 9999)?;
    Some((a.max(first_day()), end))
}

/// I pezzi della riga: parole separate da spazi, con le parti tra virgolette tenute intere.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(start, _)) = chars.peek() {
        let mut end = start;
        while let Some(&(i, c)) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            if c == '"' {
                // una virgoletta conta solo se si chiude
                let Some(close) = text[i + 1..].find('"') else { break };
                end = i + 1 + close + 1;
                while chars.peek().is_some_and(|&(j, _)| j < end) {
                    chars.next();
                }
            } else {
                end = i + c.len_utf8();
                chars.next();
            }
        }
        if end > start {
            out.push(&text[start..end]);
        } else {
            chars.next();
        }
    }
    out
}

/// `pb`, `pb3`, `ao5:pb`, `mo3:pb2`: la statistica e la posizione. `Some(None)` se è scritto
/// come un record ma la media è fuori scala (3-100000): la parola si scarta.
fn parse_rank(low: &str) -> Option<Option<(Kind, usize)>> {
    let (kind, pb) = match low.split_once(':') {
        Some((kind, pb)) => (Some(kind), pb),
        None => (None, low),
    };
    let pos = pb.strip_prefix("pb")?;
    if !(pos.is_empty() || (all_digits(pos) && !pos.starts_with('0'))) {
        return None;
    }
    let kind = match kind {
        None | Some("single") => Some(Kind::Single),
        Some(k) if k.len() > 2 && (k.starts_with("ao") || k.starts_with("mo")) && all_digits(&k[2..]) => {
            k.parse::<Kind>().ok().filter(|k| (3..=100_000).contains(&k.size()))
        }
        Some(_) => return None,
    };
    let pos = if pos.is_empty() { Some(1) } else { pos.parse().ok() };
    Some(kind.zip(pos))
}

/// Legge una riga di ricerca. `today` è il giorno locale di oggi.
pub fn parse_query(text: &str, today: NaiveDate) -> Query {
    let mut q = Query::default();
    let one_day = |d: NaiveDate| day_range(d, d);
    for tok in tokens(text) {
        if tok.starts_with('"') {
            let phrase = tok.trim_matches('"').trim();
            if !phrase.is_empty() {
                q.words.push(normalize(phrase));
            }
            continue;
        }
        let low = normalize(tok);
        if let Some(rank) = parse_rank(&low) {
            q.ranks.extend(rank);
            continue;
        }
        match low.as_str() {
            "*" => q.annotated = true,
            "clean" => q.clean = true,
            "dnf" => q.dnf = true,
            "+2" => q.plus2 = true,
            "oggi" | "today" => q.date_ranges.extend(one_day(today)),
            "ieri" | "yesterday" => q.date_ranges.extend(today.pred_opt().and_then(one_day)),
            _ => {
                if !parse_field(tok, &mut q) && !parse_last(&low, today, &mut q) && !parse_value(tok, today, &mut q) {
                    q.words.push(low);
                }
            }
        }
    }
    q
}

/// `comment:testo`, `recon:...`, `case:...`, `scramble:...`.
fn parse_field(tok: &str, q: &mut Query) -> bool {
    let Some((name, value)) = tok.split_once(':') else { return false };
    let Some(field) = Field::from_name(name) else { return false };
    if value.is_empty() || value.contains('\n') {
        return false;
    }
    q.fields.push((field, normalize(value.trim_matches('"'))));
    true
}

/// `last:7d`: gli ultimi sette giorni, oggi compreso.
fn parse_last(low: &str, today: NaiveDate, q: &mut Query) -> bool {
    let Some(days) = low.strip_prefix("last:").and_then(|s| s.strip_suffix('d')) else { return false };
    if !all_digits(days) || days.starts_with('0') {
        return false;
    }
    let since_first = today.signed_duration_since(first_day()).num_days() + 1;
    let days = days.parse::<i64>().unwrap_or(i64::MAX).min(since_first).max(1);
    match today.checked_sub_days(Days::new(days as u64 - 1)).and_then(|start| day_range(start, today)) {
        Some(span) => q.date_ranges.push(span),
        None => q.words.push(low.to_owned()),
    }
    true
}

/// Tempi e date: intervalli, confronti, valori singoli.
fn parse_value(tok: &str, today: NaiveDate, q: &mut Query) -> bool {
    if let Some((a, b)) = split_range(tok, is_time)
        && let (Some((a, _)), Some((b, _))) = (time_value(a), time_value(b))
    {
        q.time_ranges.push((a.min(b), a.max(b)));
        return true;
    }
    let compare = ["<=", ">=", "<", ">"].into_iter().find_map(|op| Some((op, tok.strip_prefix(op)?.trim_start())));
    if let Some((op, rest)) = compare
        && is_time(rest)
        && let Some((ms, _)) = time_value(rest)
    {
        q.time_ranges.push(match op {
            "<" => (Ms::MIN, ms),
            "<=" => (Ms::MIN, ms + 1),
            ">=" => (ms, Ms::MAX),
            _ => (ms + 1, Ms::MAX),
        });
        return true;
    }
    if is_time(tok)
        && let Some((ms, width)) = time_value(tok)
    {
        q.time_ranges.push((ms, ms + width));
        return true;
    }
    if let Some((a, b)) = split_range(tok, is_date)
        && let (Some(a), Some(b)) = (parse_date(a, today), parse_date(b, today))
        && let Some(span) = day_range(a.min(b), a.max(b))
    {
        q.date_ranges.push(span);
        return true;
    }
    if is_date(tok)
        && let Some(span) = parse_date(tok, today).and_then(|d| day_range(d, d))
    {
        q.date_ranges.push(span);
        return true;
    }
    false
}

/// Indici delle solve della sessione che rispettano tutte le condizioni.
///
/// `tz` è il fuso con cui leggere i giorni; `rank_pools` sono le statistiche delle sessioni
/// tra cui si fa la classifica dei record (senza, vale la sola sessione).
pub fn matching<Tz: TimeZone>(
    session: &Session,
    query: &Query,
    tz: &Tz,
    rank_pools: Option<&[&SessionStats]>,
) -> Vec<usize> {
    let st = session.stats();
    let mut ok = vec![true; st.len()];
    let mut keep = |test: &dyn Fn(usize) -> bool| {
        for (i, flag) in ok.iter_mut().enumerate() {
            *flag = *flag && test(i);
        }
    };
    for &(lo, hi) in &query.time_ranges {
        keep(&|i| st.vals()[i].ms().is_some_and(|v| v >= lo && v < hi));
    }
    for &(first, end) in &query.date_ranges {
        let (lo, hi) = (midnight_ms(tz, first), midnight_ms(tz, end));
        keep(&|i| st.dates()[i] >= lo && st.dates()[i] < hi);
    }
    for (wanted, penalty) in [(query.dnf, Penalty::Dnf), (query.plus2, Penalty::Plus2), (query.clean, Penalty::Ok)] {
        if wanted {
            keep(&|i| st.pens()[i] == penalty);
        }
    }
    for &(kind, rank) in &query.ranks {
        let own = [st];
        let pools = rank_pools.unwrap_or(&own);
        let series: Vec<_> = pools.iter().map(|p| p.series_or_compute(kind)).collect();
        let pairs: Vec<_> = series.iter().zip(pools).map(|(s, p)| (&s[..], p.dates())).collect();
        let top = best_values(&pairs, rank);
        let ranks = ranks_of(&st.series_or_compute(kind), st.dates(), &top);
        keep(&|i| ranks[i] as usize == rank);
    }
    if !(query.words.is_empty() && query.fields.is_empty() && !query.annotated) {
        keep(&|i| text_matches(&session.solves()[i], query));
    }
    ok.iter().enumerate().filter_map(|(i, &flag)| flag.then_some(i)).collect()
}

fn text_matches(solve: &Solve, query: &Query) -> bool {
    if query.annotated && solve.comment.trim().is_empty() && solve.recon.trim().is_empty() {
        return false;
    }
    for (field, value) in &query.fields {
        let content = field.of(solve);
        let found = if value == "*" { !content.trim().is_empty() } else { normalize(content).contains(value.as_str()) };
        if !found {
            return false;
        }
    }
    if query.words.is_empty() {
        return true;
    }
    let comment = normalize(&solve.comment);
    query.words.iter().all(|w| comment.contains(w.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pezzi_della_riga() {
        assert_eq!(tokens("  dnf   <12 "), ["dnf", "<12"]);
        assert_eq!(tokens(r#"bella "che solve" x"y z"w"#), ["bella", r#""che solve""#, r#"x"y z"w"#]);
        // una virgoletta che non si chiude separa e sparisce
        assert_eq!(tokens(r#"abc"def ghi"#), ["abc", "def", "ghi"]);
        assert!(tokens("").is_empty());
    }

    #[test]
    fn forme_di_tempi_e_date() {
        for ok in ["12", "12.3", "12,34", "1:05", "1:05.2"] {
            assert!(is_time(ok), "{ok}");
        }
        for no in ["", ".5", "12.", "1:", ":5", "1:2:3", "a", "1.2.3", "-5"] {
            assert!(!is_time(no), "{no}");
        }
        for ok in ["1/2", "21/09", "21/09/26", "21/09/2026", "21/09/202"] {
            assert!(is_date(ok), "{ok}");
        }
        for no in ["21", "21/", "/09", "211/09", "21/09/2", "21/09/20261", "21/09/26/1"] {
            assert!(!is_date(no), "{no}");
        }
    }

    #[test]
    fn senza_accenti_e_maiuscole() {
        assert_eq!(normalize("Perché È Così"), "perche e cosi");
    }
}
