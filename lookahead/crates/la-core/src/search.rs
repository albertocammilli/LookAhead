//! Ricerca nella lista dei tempi.
//!
//! Una sola riga di testo, con condizioni che si sommano:
//! - parole (o "frasi tra virgolette"): il commento le contiene (maiuscole e accenti non contano);
//! - numeri di solve (da 1): `#42` (solo la solve #42); un intero positivo da solo (`42`) trova
//!   sia la solve #42 sia i tempi `42.xx`;
//! - tempi (i DNF no): `<12`, `>15`, `<=9.5`, `10-12` (da 10.00 a 12.00 escluso), `12` (tutti i
//!   12.xx e la solve #12), `12.3` (12.30-12.39), `1:05` (1:05.xx);
//! - date: `21/09`, `21/09/2026`, `21/09-23/09`, `oggi`, `ieri`, `last:7d`;
//! - penalità: `dnf`, `+2`, `clean`;
//! - record: `pb`, `pb2`, `pb2 single`, `single pb2`, `single:pb2`, `ao5:pb` (la solve con cui
//!   finisce il record); `pb ao5`, `ao12 pb3`, `mo3 pb`, in tutti e due gli ordini: tutte le solve
//!   di quella media record. Se la riga contiene anche parole libere (es. `tps pb2`), un `pb`/`pbN`
//!   nudo viene cercato nel commento anziché come filtro di classifica;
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
    /// Come `ranks`, ma valgono tutte le solve della media, non solo l'ultima (`pb ao5`).
    pub mean_solves: Vec<(Kind, usize)>,
    /// Numeri di solve espliciti (`#42`, da 1): trova solo quella solve.
    pub numbers: Vec<usize>,
    /// Interi positivi puri (`42`): valgono sia come fascia di tempo `[da, a)` sia come numero
    /// della solve (da 1).
    pub time_or_numbers: Vec<(Ms, Ms, usize)>,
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

/// Posizione in classifica da `pb` (= 1), `pb2` (= 2), `pb3`...; `None` per `pb0`, `pbx` ecc.
fn parse_pb_pos(w: &str) -> Option<usize> {
    let p = w.strip_prefix("pb")?;
    if p.is_empty() {
        Some(1)
    } else if all_digits(p) && !p.starts_with('0') {
        p.parse().ok()
    } else {
        None
    }
}

/// `ao5:pb`, `mo3:pb2`, `single:pb4`: la statistica e la posizione con i due punti (sempre
/// esplicito). `Some(None)` se la media è fuori scala (3-100000): la parola si scarta.
fn parse_explicit_rank(low: &str) -> Option<Option<(Kind, usize)>> {
    let (kind, pb) = low.split_once(':')?;
    let pos = pb.strip_prefix("pb")?;
    if !(pos.is_empty() || (all_digits(pos) && !pos.starts_with('0'))) {
        return None;
    }
    let kind = match kind {
        "single" => Some(Kind::Single),
        k if k.len() > 2 && (k.starts_with("ao") || k.starts_with("mo")) && all_digits(&k[2..]) => {
            k.parse::<Kind>().ok().filter(|k| (3..=100_000).contains(&k.size()))
        }
        _ => return None,
    };
    let pos = if pos.is_empty() { Some(1) } else { pos.parse().ok() };
    Some(kind.zip(pos))
}

/// `pb single`, `single pb`, `pb2 single`, `single pb2`: il record del singolo nei due ordini.
fn parse_single_pb(a: &str, b: &str) -> Option<usize> {
    match (a, b) {
        ("single", w) | (w, "single") => parse_pb_pos(w),
        _ => None,
    }
}

/// `pb ao5`, `ao5 pb`, `pb3 ao12`, `mo3 pb2`: una media e una posizione, in tutti e due gli
/// ordini. `Some(None)` se la media è fuori scala (3-100000): le due parole si scartano.
fn parse_mean_pb(a: &str, b: &str) -> Option<Option<(Kind, usize)>> {
    let mean = |w: &str| {
        (w.len() > 2 && (w.starts_with("ao") || w.starts_with("mo")) && all_digits(&w[2..]))
            .then(|| w.parse::<Kind>().ok().filter(|k| (3..=100_000).contains(&k.size())))
    };
    let (kind, pos) = match (mean(a), parse_pb_pos(b)) {
        (Some(kind), Some(pos)) => (kind, pos),
        _ => (mean(b)?, parse_pb_pos(a)?),
    };
    Some(kind.map(|k| (k, pos)))
}

/// Legge una riga di ricerca. `today` è il giorno locale di oggi.
pub fn parse_query(text: &str, today: NaiveDate) -> Query {
    let mut q = Query::default();
    // `pb`/`pbN` nudi senza `:` né `single`/`aoN`/`moN` accanto: se compaiono anche parole libere
    // (`tps pb2`) diventano parole del commento invece di un filtro di classifica
    let mut bare_pbs: Vec<(usize, String, usize)> = Vec::new();
    let one_day = |d: NaiveDate| day_range(d, d);
    let mut toks = tokens(text).into_iter().peekable();
    while let Some(tok) = toks.next() {
        // una media o `single` e un record vicini (`pb ao5`, `pb2 single`): valgono insieme
        if let Some(&next) = toks.peek() {
            let (a, b) = (normalize(tok), normalize(next));
            if let Some(mean) = parse_mean_pb(&a, &b) {
                toks.next();
                q.mean_solves.extend(mean);
                continue;
            }
            if let Some(pos) = parse_single_pb(&a, &b) {
                toks.next();
                q.ranks.push((Kind::Single, pos));
                continue;
            }
        }
        if tok.starts_with('"') {
            let phrase = tok.trim_matches('"').trim();
            if !phrase.is_empty() {
                q.words.push(normalize(phrase));
            }
            continue;
        }
        let low = normalize(tok);
        if let Some(rank) = parse_explicit_rank(&low) {
            q.ranks.extend(rank);
            continue;
        }
        if let Some(pos) = parse_pb_pos(&low) {
            bare_pbs.push((q.words.len(), low, pos));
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
    if q.words.is_empty() {
        for (_, _, pos) in bare_pbs {
            q.ranks.push((Kind::Single, pos));
        }
    } else {
        for (at, word, _) in bare_pbs.into_iter().rev() {
            q.words.insert(at, word);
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

/// Numeri di solve, tempi e date: `#42`, intervalli, confronti, valori singoli.
fn parse_value(tok: &str, today: NaiveDate, q: &mut Query) -> bool {
    if let Some(rest) = tok.strip_prefix('#')
        && all_digits(rest)
        && !rest.starts_with('0')
    {
        q.numbers.push(rest.parse::<usize>().unwrap_or(usize::MAX));
        return true;
    }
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
        if all_digits(tok)
            && !tok.starts_with('0')
            && let Ok(num) = tok.parse::<usize>()
        {
            q.time_or_numbers.push((ms, ms + width, num));
        } else {
            q.time_ranges.push((ms, ms + width));
        }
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
    for &num in &query.numbers {
        keep(&|i| i + 1 == num);
    }
    for &(lo, hi, num) in &query.time_or_numbers {
        keep(&|i| i + 1 == num || st.vals()[i].ms().is_some_and(|v| v >= lo && v < hi));
    }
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
    // la posizione in classifica di ogni valore della statistica
    let ranks_for = |kind: Kind, rank: usize| {
        let own = [st];
        let pools = rank_pools.unwrap_or(&own);
        let series: Vec<_> = pools.iter().map(|p| p.series_or_compute(kind)).collect();
        let pairs: Vec<_> = series.iter().zip(pools).map(|(s, p)| (&s[..], p.dates())).collect();
        let top = best_values(&pairs, rank);
        ranks_of(&st.series_or_compute(kind), st.dates(), &top)
    };
    for &(kind, rank) in &query.ranks {
        let ranks = ranks_for(kind, rank);
        keep(&|i| ranks[i] as usize == rank);
    }
    // la media in posizione `rank` finisce con la solve `fine` e comincia `size - 1` solve prima
    for &(kind, rank) in &query.mean_solves {
        let mut inside = vec![false; st.len()];
        for (fine, _) in ranks_for(kind, rank).iter().enumerate().filter(|&(_, &r)| r as usize == rank) {
            inside[(fine + 1).saturating_sub(kind.size())..=fine].fill(true);
        }
        keep(&|i| inside[i]);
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

    fn oggi() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 19).unwrap()
    }

    /// `pb ao5` e simili: una novità della nuova app (l'app Python li leggeva come il PB del
    /// singolo più la parola "ao5" nel commento).
    #[test]
    fn media_record_nei_due_ordini() {
        let medie = |t: &str| parse_query(t, oggi()).mean_solves;
        assert_eq!(medie("pb ao5"), [(Kind::Ao(5), 1)]);
        assert_eq!(medie("ao5 pb"), [(Kind::Ao(5), 1)]);
        assert_eq!(medie("pb3 ao12"), medie("ao12 pb3"));
        assert_eq!(medie("ao12 pb3"), [(Kind::Ao(12), 3)]);
        assert_eq!(medie("PB Mo3"), [(Kind::Mo(3), 1)]);
        assert_eq!(medie("pb5 ao5"), medie("ao5 pb5"));
        assert_eq!(medie("dnf ao5 pb2 oggi"), [(Kind::Ao(5), 2)]);
        // le due parole si consumano insieme: niente PB del singolo, niente parola "ao5"
        let q = parse_query("pb ao5", oggi());
        assert!(q.ranks.is_empty() && q.words.is_empty(), "{q:?}");
        // media fuori scala: le due parole si scartano, come `ao2:pb`
        assert_eq!(parse_query("pb ao2", oggi()), Query::default());
        // le forme di prima non cambiano
        assert_eq!(parse_query("pb", oggi()).ranks, [(Kind::Single, 1)]);
        assert_eq!(parse_query("ao5:pb", oggi()).ranks, [(Kind::Ao(5), 1)]);
        assert!(parse_query("ao5:pb", oggi()).mean_solves.is_empty());
        // solo vicine: separate con parole libere portano `pb` nel commento; con `single:pb` resta classifica
        let q = parse_query("pb dnf ao5", oggi());
        assert_eq!((q.ranks, q.dnf, q.words, q.mean_solves), (vec![], true, vec!["pb".to_owned(), "ao5".to_owned()], vec![]));
        let q = parse_query("single:pb dnf ao5", oggi());
        assert_eq!((q.ranks, q.dnf, q.words, q.mean_solves), (vec![(Kind::Single, 1)], true, vec!["ao5".to_owned()], vec![]));
        // `pb0` e `pbx` non sono posizioni
        assert_eq!(parse_query("pb0 ao5", oggi()).mean_solves, []);
    }

    #[test]
    fn pb_singolo_e_commenti_con_pb() {
        // `pb2`, `pb2 single`, `single pb2`, `single:pb2` trovano tutte il PB2 singolo
        for testo in ["pb2", "pb2 single", "single pb2", "PB2 Single", "single:pb2"] {
            let q = parse_query(testo, oggi());
            assert_eq!((q.ranks, q.words, q.mean_solves), (vec![(Kind::Single, 2)], vec![], vec![]), "{testo}");
        }
        for testo in ["pb", "pb single", "single pb", "single:pb"] {
            let q = parse_query(testo, oggi());
            assert_eq!((q.ranks, q.words), (vec![(Kind::Single, 1)], vec![]), "{testo}");
        }
        // filtri strutturati accanto a `pb2` mantengono il filtro di classifica
        let q = parse_query("pb2 +2 oggi <10", oggi());
        assert_eq!(q.ranks, [(Kind::Single, 2)]);
        assert!(q.plus2 && q.words.is_empty() && !q.date_ranges.is_empty() && !q.time_ranges.is_empty());
        let q = parse_query("pb2 comment:tps", oggi());
        assert_eq!((q.ranks, q.fields, q.words), (vec![(Kind::Single, 2)], vec![(Field::Comment, "tps".to_owned())], vec![]));
        // `pb2 single` o `single:pb2` esplicito con una parola libera tiene entrambi
        let q = parse_query("tps pb2 single", oggi());
        assert_eq!((q.ranks, q.words), (vec![(Kind::Single, 2)], vec!["tps".to_owned()]));
        // parole libere con `pb`/`pb2` nudo: si cerca il commento, non la classifica
        assert_eq!(parse_query("tps pb2", oggi()), Query { words: vec!["tps".to_owned(), "pb2".to_owned()], ..Default::default() });
        assert_eq!(parse_query("pb2 tps", oggi()), Query { words: vec!["pb2".to_owned(), "tps".to_owned()], ..Default::default() });
        assert_eq!(parse_query("buon pb", oggi()), Query { words: vec!["buon".to_owned(), "pb".to_owned()], ..Default::default() });
        assert_eq!(
            parse_query("mio pb2 lucky", oggi()),
            Query { words: vec!["mio".to_owned(), "pb2".to_owned(), "lucky".to_owned()], ..Default::default() }
        );
        // verifica su una sessione reale: PB2 ha commento "tps", la solve 4 ha commento "tps pb2"
        let mut s0 = Solve::new(7_000, Penalty::Ok, "", 1_000);
        s0.comment = "record".to_owned();
        let mut s1 = Solve::new(8_000, Penalty::Ok, "", 2_000); // PB2
        s1.comment = "tps".to_owned();
        let s2 = Solve::new(9_000, Penalty::Ok, "", 3_000);
        let mut s3 = Solve::new(11_000, Penalty::Ok, "", 4_000);
        s3.comment = "tps pb2".to_owned();
        let sessione = Session::new("prova", "333", 0, false).with_solves(vec![s0, s1, s2, s3]);
        let trova = |t: &str| matching(&sessione, &parse_query(t, oggi()), &chrono::Utc, None);
        assert_eq!(trova("pb2"), [1]);
        assert_eq!(trova("pb2 single"), [1]);
        assert_eq!(trova("single pb2"), [1]);
        assert_eq!(trova("single:pb2"), [1]);
        assert_eq!(trova("tps pb2"), [3]);
        assert_eq!(trova("pb2 tps"), [3]);
        assert_eq!(trova("pb2 single tps"), [1]);
        assert_eq!(trova("pb2 comment:tps"), [1]);
    }

    #[test]
    fn ricerca_per_numero_della_solve() {
        // 45 solve: tempi da 10.00, la solve #2 vale 42.30, la #42 vale 9.50, la #43 è DNF
        let mut solve: Vec<Solve> = (0..45)
            .map(|i| {
                let mut s = Solve::new(10_000 + i as Ms * 10, Penalty::Ok, "", 1_000 * i as i64);
                if i == 1 {
                    s.raw = 42_300;
                } else if i == 41 {
                    s.raw = 9_500;
                } else if i == 42 {
                    s.penalty = Penalty::Dnf;
                }
                s
            })
            .collect();
        solve[41].comment = "bella".to_owned();
        let sessione = Session::new("prova", "333", 0, false).with_solves(solve);
        let trova = |t: &str| matching(&sessione, &parse_query(t, oggi()), &chrono::Utc, None);
        // `#42`: solo la solve #42 (indice 41), mai il tempo 42.30 (indice 1)
        assert_eq!(trova("#42"), [41]);
        assert_eq!(trova("#1"), [0]);
        assert_eq!(trova("#43"), [42]); // trova anche i DNF
        assert_eq!(trova("#46"), Vec::<usize>::new()); // fuori intervallo
        // `42` puro: trova sia i tempi 42.xx (indice 1) sia la solve #42 (indice 41)
        assert_eq!(trova("42"), [1, 41]);
        assert_eq!(trova("43"), [42]); // anche se la #43 è DNF
        assert_eq!(trova("43 dnf"), [42]);
        assert_eq!(trova("42 bella"), [41]);
        assert_eq!(trova("1"), [0]);
        assert_eq!(trova("99"), Vec::<usize>::new());
        // con decimali o confronti resta solo un filtro sul tempo
        assert_eq!(trova("42.3"), [1]);
        assert_eq!(trova("<10"), [41]);
        // `#0` e `#abc` non sono numeri di solve (si cercano nel commento)
        assert_eq!(parse_query("#0", oggi()).words, ["#0"]);
        assert_eq!(parse_query("#abc", oggi()).words, ["#abc"]);
        assert_eq!(parse_query("0", oggi()).time_ranges, [(0, 1000)]);
        assert!(parse_query("0", oggi()).time_or_numbers.is_empty());
    }

    #[test]
    fn tutte_le_solve_della_media_record() {
        // mo3: il record (3, 4, 5 = 4.00) finisce con la solve 5, il secondo (4.2, 4.4, 4.1 =
        // 4.23) con la 9; ao5: il record (3 4 5 4.5 4.2, contano 4, 4.5, 4.2 = 4.23) con la 7
        let tempi = [9.0, 9.0, 9.0, 3.0, 4.0, 5.0, 4.5, 4.2, 4.4, 4.1, 9.0, 9.0, 9.0];
        let solve = tempi.iter().enumerate().map(|(i, t)| Solve::new((t * 1000.0) as Ms, Penalty::Ok, "", 1_000 * i as i64)).collect();
        let sessione = Session::new("prova", "333", 0, false).with_solves(solve);
        let trova = |t: &str| matching(&sessione, &parse_query(t, oggi()), &chrono::Utc, None);
        assert_eq!(trova("pb mo3"), [3, 4, 5]);
        assert_eq!(trova("mo3 pb2"), [7, 8, 9]);
        assert_eq!(trova("pb ao5"), [3, 4, 5, 6, 7]);
        assert_eq!(trova("ao5 pb"), trova("pb ao5"));
        // con le altre condizioni vale l'"e": le solve della media sotto i 4.3
        assert_eq!(trova("pb ao5 <4.3"), [3, 4, 7]);
        // una posizione che non c'è: niente
        assert_eq!(trova("pb99 ao5"), Vec::<usize>::new());
        // `ao5:pb` resta la sola solve con cui finisce la media
        assert_eq!(trova("ao5:pb"), [7]);
    }

    #[test]
    fn senza_accenti_e_maiuscole() {
        assert_eq!(normalize("Perché È Così"), "perche e cosi");
    }
}
