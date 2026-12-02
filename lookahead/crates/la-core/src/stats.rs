//! Statistiche: singolo, aoN (media con esclusione), moN, media di sessione.
//!
//! aoN esclude i `k` tempi migliori e i `k` peggiori: `k` = 1 fino ad ao12, poi il 5% per
//! eccesso (ao25: 2, ao50: 3, ao100: 5, ao1000: 50). moN è la media semplice. Un DNF vale
//! come il tempo peggiore: se i DNF sono più di `k` la media è DNF (in moN ne basta uno).
//! Le medie sono arrotondate al centesimo (regolamento WCA 9f1).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::competition::Needed;
use crate::events::EventScoring;
use crate::timefmt::{round_avg, truncate};
use crate::value::{Ms, PLUS2_MS, Penalty, Val};

/// Una statistica: il singolo, una media semplice o una media con esclusione.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Single,
    /// moN: media semplice di N solve.
    Mo(usize),
    /// aoN: media di N solve senza le migliori e le peggiori.
    Ao(usize),
}

impl Kind {
    /// Numero di solve che servono per avere un valore.
    pub fn size(self) -> usize {
        match self {
            Kind::Single => 1,
            Kind::Mo(n) | Kind::Ao(n) => n,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Kind::Single => f.write_str("single"),
            Kind::Mo(n) => write!(f, "mo{n}"),
            Kind::Ao(n) => write!(f, "ao{n}"),
        }
    }
}

/// Nome di statistica non valido (valgono `single`, `mo3`, `ao5`...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseKindError(pub String);

impl fmt::Display for ParseKindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "statistica sconosciuta: {}", self.0)
    }
}

impl std::error::Error for ParseKindError {}

impl FromStr for Kind {
    type Err = ParseKindError;

    fn from_str(s: &str) -> Result<Kind, ParseKindError> {
        let err = || ParseKindError(s.to_owned());
        if s == "single" {
            return Ok(Kind::Single);
        }
        let (prefix, size) = s.split_at_checked(2).ok_or_else(err)?;
        let n: usize = size.parse().map_err(|_| err())?;
        match prefix {
            "mo" if n > 0 => Ok(Kind::Mo(n)),
            "ao" if n > 0 => Ok(Kind::Ao(n)),
            _ => Err(err()),
        }
    }
}

/// Medie calcolate subito (colonne della lista dei tempi, riquadri ao5 e ao12); le altre
/// alla prima richiesta con [`SessionStats::series`], poi restano aggiornate allo stesso modo.
pub const EAGER_KINDS: [Kind; 2] = [Kind::Ao(5), Kind::Ao(12)];

/// Tempi esclusi da ciascun lato in aoN: uno fino ad ao12, poi il 5% per eccesso.
pub fn trim_count(n: usize) -> usize {
    if n <= 12 { 1 } else { n.div_ceil(20) }
}

/// Valore di una solve: il tempo troncato più l'eventuale +2, oppure DNF.
pub fn solve_value(raw: Ms, penalty: Penalty, millis: bool) -> Val {
    match penalty {
        Penalty::Dnf => Val::DNF,
        Penalty::Plus2 => Val::time(truncate(raw, millis) + PLUS2_MS),
        Penalty::Ok => Val::time(truncate(raw, millis)),
    }
}

/// Valore di una solve secondo la misura dell'evento: per l'FMC le mosse intere vengono portate
/// in millesimi (`raw * 1000`) così medie, record e grafici usano la stessa matematica intera
/// con arrotondamento esatto al centesimo di mossa (es. `29.33`).
pub fn solve_value_for(scoring: EventScoring, raw: Ms, penalty: Penalty, millis: bool) -> Val {
    match scoring {
        EventScoring::Time => solve_value(raw, penalty, millis),
        EventScoring::Moves => match penalty {
            Penalty::Dnf => Val::DNF,
            Penalty::Ok | Penalty::Plus2 => Val::time(raw.saturating_mul(1000)),
        },
    }
}

/// Indici in cui il valore ha battuto il minimo precedente (record progressivi).
pub fn pb_indices(values: &[Val]) -> Vec<usize> {
    let mut best = Val::DNF;
    let mut out = Vec::new();
    for (i, &v) in values.iter().enumerate() {
        if v.is_time() && v < best {
            best = v;
            out.push(i);
        }
    }
    out
}

/// La classifica dei PB: i migliori `n` risultati tra più serie di (valori, date), in ordine
/// di valore e, a parità, di data. Tra due risultati uguali viene prima il più vecchio: il
/// secondo non è un altro PB, è PB2.
pub fn best_values(pools: &[(&[Val], &[i64])], n: usize) -> Vec<(Ms, i64)> {
    let mut all: Vec<(Ms, i64)> = pools
        .iter()
        .flat_map(|(values, dates)| values.iter().zip(dates.iter()))
        .filter_map(|(v, &d)| v.ms().map(|ms| (ms, d)))
        .collect();
    all.sort();
    all.truncate(n);
    all
}

/// Posizione in classifica (1 = PB) di ogni risultato rispetto ai migliori `top` (da
/// [`best_values`]); 0 se è fuori dai primi. A parità di valore il più vecchio sta davanti.
pub fn ranks_of(values: &[Val], dates: &[i64], top: &[(Ms, i64)]) -> Vec<u32> {
    values
        .iter()
        .zip(dates)
        .map(|(v, &d)| {
            let Some(ms) = v.ms() else { return 0 };
            let ahead = top.partition_point(|&entry| entry < (ms, d));
            if ahead < top.len() { ahead as u32 + 1 } else { 0 }
        })
        .collect()
}

/// Media arrotondata di `count` tempi di somma `sum`.
fn mean_value(sum: i64, count: usize, millis: bool) -> Val {
    Val::time(round_avg(sum, count as i64, millis))
}

/// aoN di un gruppo di esattamente N valori.
pub fn average_of(values: &[Val], millis: bool) -> Val {
    let n = values.len();
    let k = trim_count(n);
    if n <= 2 * k {
        return Val::DNF;
    }
    let mut v = values.to_vec();
    v.select_nth_unstable(k);
    let rest = &mut v[k..];
    let last = n - 2 * k - 1;
    rest.select_nth_unstable(last);
    let mid = &rest[..=last];
    if mid[last].is_dnf() {
        return Val::DNF;
    }
    mean_value(mid.iter().filter_map(|v| v.ms()).sum(), mid.len(), millis)
}

/// moN di un gruppo di esattamente N valori: un DNF la rende DNF.
pub fn mean_of(values: &[Val], millis: bool) -> Val {
    let mut sum = 0;
    for v in values {
        match v.ms() {
            Some(ms) => sum += ms,
            None => return Val::DNF,
        }
    }
    if values.is_empty() { Val::NONE } else { mean_value(sum, values.len(), millis) }
}

/// Valore di una statistica su una finestra di esattamente N solve.
pub fn window_value(kind: Kind, window: &[Val], millis: bool) -> Val {
    match kind {
        Kind::Single => window.last().copied().unwrap_or(Val::NONE),
        Kind::Mo(_) => mean_of(window, millis),
        Kind::Ao(_) => average_of(window, millis),
    }
}

/// Migliore (BPA) e peggiore (WPA) `aoN` possibile al prossimo risultato, date le ultime `n - 1`
/// solve. Restituisce `None` se `kind` non è `aoN` (con `n >= 3`) o se mancano solve.
pub fn next_bpa_wpa(kind: Kind, tail: &[Val], millis: bool) -> Option<(Val, Val)> {
    let Kind::Ao(n) = kind else { return None };
    if n < 3 || tail.len() != n - 1 {
        return None;
    }
    let with = |last: Val| {
        let mut all = Vec::with_capacity(n);
        all.extend_from_slice(tail);
        all.push(last);
        average_of(&all, millis)
    };
    Some((with(Val::time(0)), with(Val::DNF)))
}

/// Risultato necessario nella prossima solve per portare `aoN` strettamente sotto `target` ms,
/// rispettando l'arrotondamento di [`round_avg`] e `millis`.
pub fn needed_for_pb(kind: Kind, tail: &[Val], target: Ms, millis: bool) -> Needed {
    let Kind::Ao(n) = kind else { return Needed::Impossible };
    let Some((bpa, wpa)) = next_bpa_wpa(kind, tail, millis) else {
        return Needed::Impossible;
    };
    if bpa.ms().is_none_or(|b| b >= target) {
        return Needed::Impossible;
    }
    if wpa.ms().is_some_and(|w| w < target) {
        return Needed::Anything;
    }
    let k = trim_count(n);
    let m = (n - 2 * k) as i64;
    let mut sorted = tail.to_vec();
    sorted.sort();
    let Some(sum_fixed) = sorted[k..n - 1 - k]
        .iter()
        .try_fold(0i64, |acc, v| v.ms().map(|ms| acc + ms))
    else {
        return Needed::Impossible;
    };
    let unit: i64 = if millis { 1 } else { 10 };
    let q = (target + unit - 1).div_euclid(unit);
    let limit_sum_excl = ((2 * q - 1) * unit * m + 1).div_euclid(2);
    let max_x = (limit_sum_excl - 1 - sum_fixed).div_euclid(unit) * unit;
    Needed::Below(max_x + unit)
}

/// Albero di Fenwick su conteggi e somme, indicizzato per rango del valore: dà in tempo
/// logaritmico la somma dei `c` valori più piccoli della finestra.
struct RankTree {
    count: Vec<i64>,
    sum: Vec<i64>,
    top_bit: usize,
}

impl RankTree {
    fn new(len: usize) -> RankTree {
        let top_bit = if len == 0 { 0 } else { 1 << len.ilog2() };
        RankTree { count: vec![0; len + 1], sum: vec![0; len + 1], top_bit }
    }

    fn add(&mut self, rank: usize, count: i64, sum: i64) {
        let mut i = rank + 1;
        while i < self.count.len() {
            self.count[i] += count;
            self.sum[i] += sum;
            i += i.isolate_lowest_one();
        }
    }

    /// Somma dei `c` valori più piccoli; `sorted` sono i valori distinti in ordine.
    fn smallest_sum(&self, mut c: i64, sorted: &[Ms]) -> i64 {
        let mut pos = 0;
        let mut acc = 0;
        let mut step = self.top_bit;
        while step > 0 {
            let next = pos + step;
            if next < self.count.len() && self.count[next] <= c {
                pos = next;
                c -= self.count[next];
                acc += self.sum[next];
            }
            step >>= 1;
        }
        if c > 0 { acc + c * sorted[pos] } else { acc }
    }
}

/// aoN che termina in ogni indice (niente finché non ci sono N solve).
///
/// Costa O(m log m) qualunque sia N: la finestra scorre aggiungendo e togliendo un valore
/// alla volta, senza riordinare.
pub fn rolling_average(vals: &[Val], n: usize, millis: bool) -> Vec<Val> {
    let m = vals.len();
    let mut out = vec![Val::NONE; m];
    if n == 0 || m < n {
        return out;
    }
    let k = trim_count(n);
    if n <= 2 * k {
        out[n - 1..].fill(Val::DNF);
        return out;
    }
    let mut sorted: Vec<Ms> = vals.iter().filter_map(|v| v.ms()).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let ranks: Vec<usize> = vals
        .iter()
        .map(|v| v.ms().map_or(usize::MAX, |ms| sorted.partition_point(|&x| x < ms)))
        .collect();
    let mut tree = RankTree::new(sorted.len());
    let mut dnf = 0;
    let (k_i, kept) = (k as i64, (n - k) as i64);
    for i in 0..m {
        match vals[i].ms() {
            Some(ms) => tree.add(ranks[i], 1, ms),
            None => dnf += 1,
        }
        if i >= n {
            match vals[i - n].ms() {
                Some(ms) => tree.add(ranks[i - n], -1, -ms),
                None => dnf -= 1,
            }
        }
        if i + 1 >= n {
            out[i] = if dnf > k {
                Val::DNF
            } else {
                // i DNF (al più k) stanno tutti tra i k esclusi in alto
                let mid = tree.smallest_sum(kept, &sorted) - tree.smallest_sum(k_i, &sorted);
                mean_value(mid, n - 2 * k, millis)
            };
        }
    }
    out
}

/// moN che termina in ogni indice; un DNF nella finestra la rende DNF.
pub fn rolling_mean(vals: &[Val], n: usize, millis: bool) -> Vec<Val> {
    let m = vals.len();
    let mut out = vec![Val::NONE; m];
    if n == 0 || m < n {
        return out;
    }
    let (mut sum, mut dnf) = (0, 0);
    for i in 0..m {
        match vals[i].ms() {
            Some(ms) => sum += ms,
            None => dnf += 1,
        }
        if i >= n {
            match vals[i - n].ms() {
                Some(ms) => sum -= ms,
                None => dnf -= 1,
            }
        }
        if i + 1 >= n {
            out[i] = if dnf > 0 { Val::DNF } else { mean_value(sum, n, millis) };
        }
    }
    out
}

/// Una statistica per ogni indice.
pub fn rolling_stat(vals: &[Val], kind: Kind, millis: bool) -> Vec<Val> {
    match kind {
        Kind::Single => vals.to_vec(),
        Kind::Mo(n) => rolling_mean(vals, n, millis),
        Kind::Ao(n) => rolling_average(vals, n, millis),
    }
}

/// Le solve di una sessione in colonne (tempo del timer, penalità, data, valore) e le medie
/// in cache. Ogni modifica (solve aggiunta, penalità cambiata, solve eliminata o rimessa)
/// ricalcola solo le finestre che la contengono.
#[derive(Clone, Debug, Default)]
pub struct SessionStats {
    scoring: EventScoring,
    millis: bool,
    raws: Vec<Ms>,
    pens: Vec<Penalty>,
    dates: Vec<i64>,
    vals: Vec<Val>,
    series: BTreeMap<Kind, Vec<Val>>,
}

impl SessionStats {
    /// Statistiche di una sessione vuota a tempo.
    pub fn new(millis: bool) -> SessionStats {
        SessionStats::new_for(EventScoring::Time, millis)
    }

    /// Statistiche di una sessione vuota con la misura dell'evento.
    pub fn new_for(scoring: EventScoring, millis: bool) -> SessionStats {
        SessionStats::from_columns_for(scoring, Vec::new(), Vec::new(), Vec::new(), millis)
    }

    /// Statistiche dalle colonne di una sessione a tempo; le date sono millisecondi dall'epoca Unix.
    ///
    /// # Panics
    /// Se le colonne non hanno la stessa lunghezza.
    pub fn from_columns(raws: Vec<Ms>, pens: Vec<Penalty>, dates: Vec<i64>, millis: bool) -> SessionStats {
        SessionStats::from_columns_for(EventScoring::Time, raws, pens, dates, millis)
    }

    /// Statistiche dalle colonne di una sessione con la misura `scoring`.
    pub fn from_columns_for(scoring: EventScoring, raws: Vec<Ms>, pens: Vec<Penalty>, dates: Vec<i64>, millis: bool) -> SessionStats {
        assert!(raws.len() == pens.len() && raws.len() == dates.len(), "colonne di lunghezza diversa");
        let eff_millis = scoring == EventScoring::Time && millis;
        let vals: Vec<Val> = raws.iter().zip(&pens).map(|(&r, &p)| solve_value_for(scoring, r, p, eff_millis)).collect();
        let series = EAGER_KINDS.iter().map(|&k| (k, rolling_stat(&vals, k, eff_millis))).collect();
        SessionStats { scoring, millis, raws, pens, dates, vals, series }
    }

    fn effective_millis(&self) -> bool {
        self.scoring == EventScoring::Time && self.millis
    }

    pub fn scoring(&self) -> EventScoring {
        self.scoring
    }

    /// Cambia la precisione (centesimi o millesimi): valori e medie si ricalcolano.
    pub fn set_millis(&mut self, millis: bool) {
        if millis != self.millis {
            let scoring = self.scoring;
            let kinds: Vec<Kind> = self.series.keys().copied().collect();
            *self = SessionStats::from_columns_for(
                scoring,
                std::mem::take(&mut self.raws),
                std::mem::take(&mut self.pens),
                std::mem::take(&mut self.dates),
                millis,
            );
            for kind in kinds {
                self.series(kind);
            }
        }
    }

    pub fn millis(&self) -> bool {
        self.millis
    }

    /// Tempi del timer, senza penalità.
    pub fn raws(&self) -> &[Ms] {
        &self.raws
    }

    pub fn pens(&self) -> &[Penalty] {
        &self.pens
    }

    /// Date in millisecondi dall'epoca Unix.
    pub fn dates(&self) -> &[i64] {
        &self.dates
    }

    /// Valore di ogni solve (tempo con penalità, o DNF).
    pub fn vals(&self) -> &[Val] {
        &self.vals
    }

    /// Numero di solve.
    pub fn len(&self) -> usize {
        self.vals.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vals.is_empty()
    }

    /// Valori di una statistica per ogni solve. La prima richiesta la calcola; da lì resta in
    /// cache e ogni modifica la tiene aggiornata.
    pub fn series(&mut self, kind: Kind) -> &[Val] {
        if kind == Kind::Single {
            return &self.vals;
        }
        let eff = self.effective_millis();
        let vals = &self.vals;
        self.series.entry(kind).or_insert_with(|| rolling_stat(vals, kind, eff))
    }

    /// Come [`series`](Self::series) senza toccare la cache: se la statistica non c'è ancora
    /// la calcola e la restituisce soltanto.
    pub fn series_or_compute(&self, kind: Kind) -> Cow<'_, [Val]> {
        match self.cached(kind) {
            Some(series) => Cow::Borrowed(series),
            None => Cow::Owned(rolling_stat(&self.vals, kind, self.effective_millis())),
        }
    }

    /// Come [`series`](Self::series), ma solo se è già in cache.
    pub fn cached(&self, kind: Kind) -> Option<&[Val]> {
        match kind {
            Kind::Single => Some(&self.vals),
            _ => self.series.get(&kind).map(Vec::as_slice),
        }
    }

    // -- modifiche -------------------------------------------------------------------------

    /// Solve nuova in fondo.
    pub fn append(&mut self, raw: Ms, penalty: Penalty, date: i64) {
        let eff = self.effective_millis();
        self.raws.push(raw);
        self.pens.push(penalty);
        self.dates.push(date);
        self.vals.push(solve_value_for(self.scoring, raw, penalty, eff));
        let m = self.vals.len();
        for (&kind, series) in &mut self.series {
            let n = kind.size();
            series.push(if m >= n { window_value(kind, &self.vals[m - n..], eff) } else { Val::NONE });
        }
    }

    /// Tempo o penalità della solve `i` cambiati: si ricalcolano solo le medie che la contengono.
    pub fn update(&mut self, i: usize, raw: Ms, penalty: Penalty) {
        let eff = self.effective_millis();
        self.raws[i] = raw;
        self.pens[i] = penalty;
        self.vals[i] = solve_value_for(self.scoring, raw, penalty, eff);
        let m = self.vals.len();
        for (&kind, series) in &mut self.series {
            let n = kind.size();
            let (a, b) = ((i + 1).saturating_sub(n), m.min(i + n));
            let lo = i.max(n - 1); // prima finestra che contiene la solve
            if lo < b {
                let part = rolling_stat(&self.vals[a..b], kind, eff);
                series[lo..b].copy_from_slice(&part[lo - a..]);
            }
        }
    }

    /// Solve `i` eliminata: le medie che terminano prima restano, le altre si ricalcolano.
    pub fn remove(&mut self, i: usize) {
        self.raws.remove(i);
        self.pens.remove(i);
        self.dates.remove(i);
        self.vals.remove(i);
        self.recompute_tail(i);
    }

    /// Solve rimessa in posizione `i` (annulla dell'eliminazione).
    pub fn insert(&mut self, i: usize, raw: Ms, penalty: Penalty, date: i64) {
        let eff = self.effective_millis();
        self.raws.insert(i, raw);
        self.pens.insert(i, penalty);
        self.dates.insert(i, date);
        self.vals.insert(i, solve_value_for(self.scoring, raw, penalty, eff));
        self.recompute_tail(i);
    }

    /// Medie in cache dopo un cambio del numero di solve in posizione `i`.
    fn recompute_tail(&mut self, i: usize) {
        let eff = self.effective_millis();
        for (&kind, series) in &mut self.series {
            let a = (i + 1).saturating_sub(kind.size());
            let tail = rolling_stat(&self.vals[a..], kind, eff);
            series.truncate(i);
            series.extend_from_slice(&tail[i - a..]);
        }
    }

    // -- interrogazioni --------------------------------------------------------------------

    /// Solve che non sono DNF.
    pub fn count_ok(&self) -> usize {
        self.vals.iter().filter(|v| v.is_time()).count()
    }

    /// Somma dei tempi del timer (DNF compresi, senza i +2). Vale 0 negli eventi a mosse (FMC).
    pub fn raw_total(&self) -> Ms {
        if self.scoring == EventScoring::Moves { 0 } else { self.raws.iter().sum() }
    }

    /// Media della sessione senza i DNF: niente se è vuota, DNF se ci sono solo DNF.
    pub fn mean(&self) -> Val {
        let (mut sum, mut count) = (0, 0);
        for ms in self.vals.iter().filter_map(|v| v.ms()) {
            sum += ms;
            count += 1;
        }
        match count {
            0 if self.vals.is_empty() => Val::NONE,
            0 => Val::DNF,
            _ => mean_value(sum, count, self.effective_millis()),
        }
    }

    /// Valore attuale di una statistica.
    pub fn current(&mut self, kind: Kind) -> Val {
        self.series(kind).last().copied().unwrap_or(Val::NONE)
    }

    /// Valore migliore di una statistica e indice della solve in cui termina; `None` se non
    /// c'è ancora un valore. A parità vale il più vecchio.
    pub fn best(&mut self, kind: Kind) -> Option<(Val, usize)> {
        self.series(kind)
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.is_none())
            .min_by_key(|&(i, &v)| (v, i))
            .map(|(i, &v)| (v, i))
    }

    /// aoN che termina nella solve `i`.
    pub fn avg_at(&mut self, n: usize, i: usize) -> Val {
        self.series(Kind::Ao(n)).get(i).copied().unwrap_or(Val::NONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generatore deterministico minimo (xorshift), per non dipendere da altre librerie.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn vals(&mut self, len: usize, dnf_percent: u64) -> Vec<Val> {
            (0..len)
                .map(|_| {
                    if self.next() % 100 < dnf_percent {
                        Val::DNF
                    } else {
                        Val::time(8000 + (self.next() % 400) as i64 * 10)
                    }
                })
                .collect()
        }
    }

    #[test]
    fn nomi_delle_statistiche() {
        for (text, kind) in [("single", Kind::Single), ("mo3", Kind::Mo(3)), ("ao1000", Kind::Ao(1000))] {
            assert_eq!(text.parse::<Kind>().unwrap(), kind);
            assert_eq!(kind.to_string(), text);
        }
        for text in ["", "ao", "ao0", "xx5", "ao-5", "ao5x", "à5"] {
            assert!(text.parse::<Kind>().is_err(), "{text}");
        }
    }

    #[test]
    fn la_finestra_che_scorre_vale_quanto_il_calcolo_diretto() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for &n in &[3, 4, 5, 12, 13, 25, 50, 100, 137] {
            for &dnf in &[0, 5, 40, 100] {
                let vals = rng.vals(260, dnf);
                for millis in [false, true] {
                    let rolled = rolling_average(&vals, n, millis);
                    let meaned = rolling_mean(&vals, n, millis);
                    for i in 0..vals.len() {
                        if i + 1 < n {
                            assert!(rolled[i].is_none() && meaned[i].is_none());
                        } else {
                            let window = &vals[i + 1 - n..=i];
                            assert_eq!(rolled[i], average_of(window, millis), "ao{n} in {i}");
                            assert_eq!(meaned[i], mean_of(window, millis), "mo{n} in {i}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mosse_fmc() {
        use crate::timefmt::{format_solve_for, format_value_for};
        let mut s = SessionStats::new_for(EventScoring::Moves, true);
        s.append(28, Penalty::Ok, 1000);
        s.append(29, Penalty::Ok, 2000);
        s.append(31, Penalty::Ok, 3000);
        assert_eq!(s.raw_total(), 0, "le mosse FMC non si sommano come millisecondi");
        assert_eq!(s.vals(), [Val::time(28_000), Val::time(29_000), Val::time(31_000)]);
        // 88 / 3 = 29.333... -> arrotondato al centesimo anche con millis=true
        let mo3 = s.current(Kind::Mo(3));
        assert_eq!(mo3, Val::time(29_330));
        assert_eq!(format_solve_for(EventScoring::Moves, 28, Penalty::Ok, true, "."), "28");
        assert_eq!(format_solve_for(EventScoring::Moves, 0, Penalty::Dnf, true, "."), "DNF");
        assert_eq!(format_value_for(EventScoring::Moves, Val::time(28_000), true, true, "."), "28");
        assert_eq!(format_value_for(EventScoring::Moves, mo3, false, true, "."), "29.33");
        assert_eq!(format_value_for(EventScoring::Moves, mo3, false, true, ","), "29,33");
    }

    #[test]
    fn media_con_esclusione_a_mano() {
        let v = |ms: &[i64]| ms.iter().map(|&x| if x < 0 { Val::DNF } else { Val::time(x) }).collect::<Vec<_>>();
        // esclusi 10.00 e 15.00: (11 + 12 + 13) / 3
        assert_eq!(average_of(&v(&[12000, 10000, 15000, 11000, 13000]), false), Val::time(12000));
        // un DNF è il peggiore e si esclude; due no
        assert_eq!(average_of(&v(&[12000, 10000, -1, 11000, 13000]), false), Val::time(12000));
        assert_eq!(average_of(&v(&[12000, -1, -1, 11000, 13000]), false), Val::DNF);
        // 10.005 si arrotonda a 10.01
        assert_eq!(mean_of(&v(&[10000, 10010]), false), Val::time(10010));
        assert_eq!(mean_of(&v(&[10000, 10010]), true), Val::time(10005));
        assert_eq!(mean_of(&v(&[10000, -1, 10010]), false), Val::DNF);
    }

    #[test]
    fn il_migliore_di_una_serie_di_soli_dnf_indica_una_media_vera() {
        let mut st = SessionStats::from_columns(vec![10000; 7], vec![Penalty::Dnf; 7], vec![0; 7], false);
        assert_eq!(st.best(Kind::Ao(5)), Some((Val::DNF, 4)));
        assert_eq!(st.best(Kind::Ao(12)), None);
        assert_eq!(st.mean(), Val::DNF);
        assert_eq!(SessionStats::new(false).mean(), Val::NONE);
    }

    #[test]
    fn bpa_wpa_e_soglia_pb_con_arrotondamento() {
        let v = |ms: &[i64]| ms.iter().map(|&x| if x < 0 { Val::DNF } else { Val::time(x) }).collect::<Vec<_>>();

        // ao5 con 4 solve: [10.00, 12.00, 14.00, 11.00] -> ordinati [10, 11, 12, 14]
        // BPA (x=0): esclude 0 e 14 -> (10 + 11 + 12) / 3 = 11.00
        // WPA (x=DNF): esclude 10 e DNF -> (11 + 12 + 14) / 3 = 12.333... -> 12.33
        let tail5 = v(&[10000, 12000, 14000, 11000]);
        assert_eq!(next_bpa_wpa(Kind::Ao(5), &tail5, false), Some((Val::time(11000), Val::time(12330))));
        assert_eq!(next_bpa_wpa(Kind::Ao(5), &tail5, true), Some((Val::time(11000), Val::time(12333))));

        // Con 1 DNF: BPA usa il DNF come peggiore escluso, WPA diventa DNF
        let tail_dnf = v(&[10000, 12000, -1, 11000]);
        assert_eq!(next_bpa_wpa(Kind::Ao(5), &tail_dnf, false), Some((Val::time(11000), Val::DNF)));
        // Con 2 DNF: anche il BPA è DNF
        let tail_2dnf = v(&[10000, -1, -1, 11000]);
        assert_eq!(next_bpa_wpa(Kind::Ao(5), &tail_2dnf, false), Some((Val::DNF, Val::DNF)));

        // Non-Ao o lunghezza errata restituiscono None / Impossible
        assert_eq!(next_bpa_wpa(Kind::Single, &[], false), None);
        assert_eq!(next_bpa_wpa(Kind::Mo(3), &tail5[..2], false), None);
        assert_eq!(next_bpa_wpa(Kind::Ao(5), &tail5[..3], false), None);
        assert_eq!(needed_for_pb(Kind::Mo(3), &tail5[..2], 12000, false), Needed::Impossible);

        // ao12 con 11 solve -> k = 1, m = 10
        let tail12 = v(&[10000, 10500, 11000, 11200, 11500, 12000, 12100, 12300, 12500, 12800, 13000]);
        let (bpa12, wpa12) = next_bpa_wpa(Kind::Ao(12), &tail12, false).unwrap();
        assert_eq!(bpa12, average_of(&[&tail12[..], &[Val::time(0)]].concat(), false));
        assert_eq!(wpa12, average_of(&[&tail12[..], &[Val::DNF]].concat(), false));

        // Soglia PB esatta con arrotondamento (millis=false, unit=10)
        // tail = [10.00, 12.00, 12.00, 14.00] -> fissi 12.00 + 12.00 = 24.00; target = 12.00
        // sum < 35.985 -> x <= 11.98 -> Below(11.99)
        let tail_round = v(&[10000, 12000, 12000, 14000]);
        assert_eq!(needed_for_pb(Kind::Ao(5), &tail_round, 12000, false), Needed::Below(11990));
        assert_eq!(average_of(&v(&[10000, 12000, 12000, 14000, 11980]), false), Val::time(11990));
        assert_eq!(average_of(&v(&[10000, 12000, 12000, 14000, 11990]), false), Val::time(12000));

        // Soglia PB esatta con millis=true (unit=1): sum < 35.999 -> x <= 11.998 -> Below(11.999)
        assert_eq!(needed_for_pb(Kind::Ao(5), &tail_round, 12000, true), Needed::Below(11999));
        assert_eq!(average_of(&v(&[10000, 12000, 12000, 14000, 11998]), true), Val::time(11999));
        assert_eq!(average_of(&v(&[10000, 12000, 12000, 14000, 11999]), true), Val::time(12000));

        // Anything e Impossible
        assert_eq!(needed_for_pb(Kind::Ao(5), &tail5, 13000, false), Needed::Anything);
        assert_eq!(needed_for_pb(Kind::Ao(5), &tail5, 11000, false), Needed::Impossible);
    }
}
