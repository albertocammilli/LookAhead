//! Analisi dei tempi per grafici, profilo e riepiloghi.
//!
//! I tempi sono [`Val`]; le misure statistiche (percentili, deviazione, pendenze) sono `f64`
//! in millisecondi, con `None` dove il dato manca. Le date sono millisecondi dall'epoca Unix;
//! giorni, settimane e mesi seguono il fuso passato dal chiamante.
//!
//! Le medie (ao5, ao12...) si calcolano sempre dentro una sessione, come nel timer; lo storico
//! dei PB di un evento mette in fila per data i valori di tutte le sue sessioni e tiene quelli
//! che hanno migliorato il record precedente.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, Offset, TimeZone};

use crate::calendar::midnight_ms;
use crate::events::EventScoring;
use crate::model::{Lang, Session, SessionId, SessionView};
use crate::stats::{Kind, SessionStats, average_of, pb_indices, rolling_stat};
use crate::timefmt::round_avg;
use crate::value::{Ms, Penalty, Val};

/// Le medie che entrano in record e riepiloghi.
pub const AVG_KINDS: [Kind; 6] = [Kind::Mo(3), Kind::Ao(5), Kind::Ao(12), Kind::Ao(50), Kind::Ao(100), Kind::Ao(1000)];

/// Le statistiche di cui si tiene lo storico dei record.
pub const PB_KINDS: [Kind; 7] =
    [Kind::Single, Kind::Mo(3), Kind::Ao(5), Kind::Ao(12), Kind::Ao(50), Kind::Ao(100), Kind::Ao(1000)];

/// Confronto "con il solito": solve minime nella finestra, altrimenti vale tutto lo storico.
pub const BASELINE_MIN: usize = 20;

/// Passi "tondi" in secondi per assi e classi degli istogrammi.
pub const NICE_STEPS: [f64; 16] =
    [0.1, 0.2, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0];

const SUBX_STEPS: [f64; 10] = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0];

/// Nome di una statistica da mostrare: "Singolo", "ao5"...
pub fn kind_label(kind: Kind, lang: Lang) -> String {
    match (kind, lang) {
        (Kind::Single, Lang::It) => "Singolo".to_owned(),
        (Kind::Single, Lang::En) => "Single".to_owned(),
        _ => kind.to_string(),
    }
}

/// Nomi dei mesi.
pub fn months(lang: Lang) -> [&'static str; 12] {
    match lang {
        Lang::It => [
            "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre",
            "novembre", "dicembre",
        ],
        Lang::En => [
            "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
            "November", "December",
        ],
    }
}

/// Nomi brevi dei mesi.
pub fn months_short(lang: Lang) -> [&'static str; 12] {
    match lang {
        Lang::It => ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
        Lang::En => ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    }
}

/// Nomi dei giorni della settimana, da lunedì.
pub fn weekdays(lang: Lang) -> [&'static str; 7] {
    match lang {
        Lang::It => ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"],
        Lang::En => ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    }
}

/// Le prime tre lettere del nome di un giorno.
pub fn weekday_short(weekday: usize, lang: Lang) -> String {
    weekdays(lang)[weekday].chars().take(3).collect()
}

// ============================================================================ statistiche descrittive

/// Il primo passo di `steps` con cui `span` si copre in non più di `max_steps` passi.
pub fn nice_step(span: f64, max_steps: usize, steps: &[f64]) -> f64 {
    steps.iter().copied().find(|st| span / st <= max_steps as f64).unwrap_or(steps[steps.len() - 1])
}

/// Percentile con interpolazione lineare tra i due valori vicini; `sorted` è ordinato e non vuoto.
pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    let pos = (sorted.len() - 1) as f64 * (q / 100.0);
    let lo = pos.floor();
    let t = pos - lo;
    let a = sorted[lo as usize];
    let b = sorted[(lo as usize + 1).min(sorted.len() - 1)];
    if t >= 0.5 { b - (b - a) * (1.0 - t) } else { a + (b - a) * t }
}

fn sorted_ok(vals: &[Val]) -> Vec<f64> {
    let mut ok: Vec<f64> = vals.iter().filter_map(|v| v.ms()).map(|ms| ms as f64).collect();
    ok.sort_by(f64::total_cmp);
    ok
}

/// Media e deviazione standard campionaria (`None` con meno di due valori).
fn mean_sd(values: impl Iterator<Item = f64> + Clone) -> (Option<f64>, Option<f64>) {
    let (mut sum, mut n) = (0.0, 0usize);
    for v in values.clone() {
        sum += v;
        n += 1;
    }
    if n == 0 {
        return (None, None);
    }
    let mean = sum / n as f64;
    let sd = (n > 1).then(|| (values.map(|v| (v - mean) * (v - mean)).sum::<f64>() / (n - 1) as f64).sqrt());
    (Some(mean), sd)
}

/// Soglie "sub-X" (in millisecondi) attorno alla distribuzione: da vicino al 5° al 95° percentile.
pub fn subx_thresholds(sorted: &[f64], count: usize) -> Vec<f64> {
    if sorted.is_empty() {
        return Vec::new();
    }
    let (lo, hi) = (percentile(sorted, 5.0) / 1000.0, percentile(sorted, 95.0) / 1000.0);
    let step = nice_step((hi - lo).max(0.5), count - 1, &SUBX_STEPS);
    let mut first = (lo / step).ceil() * step;
    if first <= sorted[0] / 1000.0 {
        first += step;
    }
    (0..count).map(|k| (first + k as f64 * step) * 1000.0).collect()
}

/// Le statistiche di un gruppo di solve consecutive.
#[derive(Clone, Debug, PartialEq)]
pub struct Describe {
    pub n: usize,
    /// Solve che non sono DNF.
    pub ok: usize,
    pub dnf: usize,
    pub plus2: usize,
    /// Percentuale di solve valide.
    pub success: Option<f64>,
    /// Media senza i DNF, arrotondata (DNF se ci sono solo DNF).
    pub mean: Val,
    /// Media con esclusione del 5% per lato su tutto il gruppo.
    pub avg: Val,
    pub median: Val,
    pub best: Val,
    pub worst: Val,
    /// Deviazione standard.
    pub sd: Option<f64>,
    /// Coefficiente di variazione, in percentuale.
    pub cv: Option<f64>,
    pub p10: Option<f64>,
    pub q1: Option<f64>,
    pub q3: Option<f64>,
    pub p90: Option<f64>,
    /// Percentuale di solve entro il 10% dalla mediana.
    pub consistency: Option<f64>,
    /// Pendenza della tendenza, in millisecondi ogni 100 solve.
    pub trend: Option<f64>,
    pub first_half: Option<f64>,
    pub second_half: Option<f64>,
    /// Soglie sub-X e quante solve stanno sotto ciascuna.
    pub subx: Vec<(f64, usize)>,
    /// Somma dei tempi del timer.
    pub total_time: Option<Ms>,
    pub start: Option<i64>,
    pub end: Option<i64>,
    /// Per ogni media di [`AVG_KINDS`]: la migliore e l'attuale.
    pub avgs: Vec<(Kind, Val, Val)>,
}

/// Tutte le statistiche di un gruppo di solve consecutive. Le medie mobili hanno senso solo
/// dentro una sessione: con `averages` falso (solve di più sessioni messe insieme) restano
/// vuote, e le migliori si prendono da [`best_avgs`].
pub fn describe(
    vals: &[Val],
    millis: bool,
    raws: Option<&[Ms]>,
    pens: Option<&[Penalty]>,
    dates: Option<&[i64]>,
    averages: bool,
) -> Describe {
    let n = vals.len();
    let ok = sorted_ok(vals);
    let mut d = Describe {
        n,
        ok: ok.len(),
        dnf: n - ok.len(),
        plus2: pens.map_or(0, |p| p.iter().filter(|&&p| p == Penalty::Plus2).count()),
        success: (n > 0).then(|| ok.len() as f64 / n as f64 * 100.0),
        mean: Val::NONE,
        avg: Val::NONE,
        median: Val::NONE,
        best: Val::NONE,
        worst: Val::NONE,
        sd: None,
        cv: None,
        p10: None,
        q1: None,
        q3: None,
        p90: None,
        consistency: None,
        trend: None,
        first_half: None,
        second_half: None,
        subx: Vec::new(),
        total_time: None,
        start: None,
        end: None,
        avgs: Vec::new(),
    };
    if !ok.is_empty() {
        let m = ok.len();
        let sum: i64 = ok.iter().map(|&v| v as i64).sum();
        d.mean = Val::time(round_avg(sum, m as i64, millis));
        let (mid_sum, mid_n) = if m % 2 == 1 { (ok[m / 2] as i64, 1) } else { ((ok[m / 2 - 1] + ok[m / 2]) as i64, 2) };
        d.median = Val::time(round_avg(mid_sum, mid_n, millis));
        d.best = Val::time(ok[0] as i64);
        d.worst = Val::time(ok[m - 1] as i64);
        d.p10 = Some(percentile(&ok, 10.0));
        d.q1 = Some(percentile(&ok, 25.0));
        d.q3 = Some(percentile(&ok, 75.0));
        d.p90 = Some(percentile(&ok, 90.0));
        let med = mid_sum as f64 / mid_n as f64;
        let near = ok.iter().filter(|&&v| (v - med).abs() <= med * 0.10).count();
        d.consistency = Some(near as f64 / m as f64 * 100.0);
        let (mean, sd) = mean_sd(vals.iter().filter_map(|v| v.ms()).map(|ms| ms as f64));
        d.sd = sd;
        d.cv = sd.zip(mean).map(|(sd, mean)| sd / mean * 100.0);
        d.subx = subx_thresholds(&ok, 6).into_iter().map(|x| (x, ok.partition_point(|&v| v < x))).collect();
    } else if n > 0 {
        d.mean = Val::DNF;
        d.median = Val::DNF;
    }
    if n >= 3 {
        d.avg = average_of(vals, millis);
    }
    for kind in AVG_KINDS {
        if averages && n >= kind.size() {
            let r = rolling_stat(vals, kind, millis);
            let best = r.iter().copied().filter(|v| !v.is_none()).min().unwrap_or(Val::NONE);
            d.avgs.push((kind, best, r[n - 1]));
        } else {
            d.avgs.push((kind, Val::NONE, Val::NONE));
        }
    }
    let x: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let y: Vec<f64> = vals.iter().map(|&v| val_f64(v)).collect();
    if let Some((slope, _)) = linear_trend(&x, &y, None, 10) {
        d.trend = Some(slope * 100.0); // ms ogni 100 solve
        let half = n / 2;
        let mean_of = |part: &[Val]| mean_sd(part.iter().filter_map(|v| v.ms()).map(|ms| ms as f64)).0;
        if let (Some(a), Some(b)) = (mean_of(&vals[..half]), mean_of(&vals[half..])) {
            d.first_half = Some(a);
            d.second_half = Some(b);
        }
    }
    if n > 0 {
        d.total_time = raws.map(|r| r.iter().sum());
        d.start = dates.and_then(|d| d.iter().copied().min());
        d.end = dates.and_then(|d| d.iter().copied().max());
    }
    d
}

/// Un valore come numero: infinito per i DNF, non-un-numero se manca.
pub fn val_f64(v: Val) -> f64 {
    match v.ms() {
        Some(ms) => ms as f64,
        None if v.is_dnf() => f64::INFINITY,
        None => f64::NAN,
    }
}

/// Retta dei minimi quadrati sui punti con x e y finiti: (pendenza, intercetta), con
/// y = p * x + q. `None` se i punti validi sono meno di `min_points` (o di due) o hanno tutti
/// la stessa x. `weights` pesa i residui (per le medie di un periodo: la radice del numero di solve).
pub fn linear_trend(x: &[f64], y: &[f64], weights: Option<&[f64]>, min_points: usize) -> Option<(f64, f64)> {
    let points: Vec<(f64, f64, f64)> = x
        .iter()
        .zip(y)
        .enumerate()
        .filter(|(_, (x, y))| x.is_finite() && y.is_finite())
        .map(|(i, (&x, &y))| (x, y, weights.map_or(1.0, |w| w[i] * w[i])))
        .collect();
    if points.len() < min_points.max(2) {
        return None;
    }
    let (min, max) = points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    if max - min == 0.0 {
        return None;
    }
    // x centrate: timestamp grandi senza perdere precisione
    let x0 = points.iter().map(|p| p.0).sum::<f64>() / points.len() as f64;
    let total: f64 = points.iter().map(|p| p.2).sum();
    let mx = points.iter().map(|p| p.2 * (p.0 - x0)).sum::<f64>() / total;
    let my = points.iter().map(|p| p.2 * p.1).sum::<f64>() / total;
    let sxx: f64 = points.iter().map(|p| p.2 * (p.0 - x0 - mx) * (p.0 - x0 - mx)).sum();
    let sxy: f64 = points.iter().map(|p| p.2 * (p.0 - x0 - mx) * (p.1 - my)).sum();
    let slope = sxy / sxx;
    Some((slope, my - slope * (mx + x0)))
}

/// Bordi di classe "tondi" (in millisecondi) che coprono dall'1° al 99° percentile di tutti i gruppi.
pub fn hist_bins(arrays: &[&[Val]], target: usize) -> Vec<f64> {
    let mut all: Vec<f64> = arrays.iter().flat_map(|a| a.iter()).filter_map(|v| v.ms()).map(|ms| ms as f64 / 1000.0).collect();
    if all.is_empty() {
        return vec![0.0, 1000.0];
    }
    all.sort_by(f64::total_cmp);
    let (mut lo, mut hi) = (percentile(&all, 1.0), percentile(&all, 99.0));
    if hi - lo < 0.2 {
        (lo, hi) = (lo - 0.5, hi + 0.5);
    }
    let w = nice_step(hi - lo, target, &NICE_STEPS);
    let start = (lo / w).floor() * w;
    let mut stop = (hi / w).ceil() * w;
    if stop <= start {
        stop = start + w;
    }
    let k = ((stop - start) / w).round_ties_even() as usize;
    (0..=k).map(|i| (start + i as f64 * w) * 1000.0).collect()
}

/// Conteggi per classe; i valori fuori scala finiscono nella prima o nell'ultima classe.
pub fn histogram(vals: &[Val], edges: &[f64]) -> Vec<u64> {
    let mut out = vec![0; edges.len() - 1];
    let (first, last) = (edges[0], edges[edges.len() - 1] - 1e-6);
    let inner = &edges[..edges.len() - 1];
    for ms in vals.iter().filter_map(|v| v.ms()) {
        let v = (ms as f64).max(first).min(last);
        out[inner.partition_point(|&e| e <= v).saturating_sub(1)] += 1;
    }
    out
}

// ============================================================================ dati per evento

/// Quello che l'analisi legge di una sessione.
#[derive(Clone, Copy, Debug)]
pub struct SessionRef<'a> {
    pub id: SessionId,
    pub event: &'a str,
    pub is_normal: bool,
    pub stats: &'a SessionStats,
}

impl<'a> From<&'a Session> for SessionRef<'a> {
    fn from(s: &'a Session) -> Self {
        SessionRef { id: s.id, event: &s.event, is_normal: s.is_normal(), stats: s.stats() }
    }
}

impl<'a> From<&'a SessionView> for SessionRef<'a> {
    fn from(s: &'a SessionView) -> Self {
        SessionRef { id: s.id, event: &s.event, is_normal: s.is_normal(), stats: &s.stats }
    }
}

/// Tutte le solve di un evento (tutte le sue sessioni) in ordine di data.
#[derive(Clone, Debug, Default)]
pub struct EventData {
    pub event: String,
    /// Le sessioni da cui vengono le solve.
    pub sessions: Vec<SessionId>,
    pub dates: Vec<i64>,
    pub vals: Vec<Val>,
    pub raws: Vec<Ms>,
    pub pens: Vec<Penalty>,
    /// Indice in `sessions`.
    pub sess: Vec<usize>,
    /// Indice della solve nella sua sessione.
    pub pos: Vec<usize>,
    /// Per ogni media: quella che termina in ciascuna solve, calcolata nella sua sessione.
    pub avgs: BTreeMap<Kind, Vec<Val>>,
    /// Giorno locale: giorni dal primo gennaio dell'anno 1 (che vale 1).
    pub days: Vec<i32>,
    pub hours: Vec<u8>,
    /// 0 = lunedì.
    pub weekdays: Vec<u8>,
}

impl EventData {
    /// Numero di solve.
    pub fn n(&self) -> usize {
        self.vals.len()
    }

    /// I valori di una statistica; vuoto se quella media non è stata raccolta.
    pub fn series(&self, kind: Kind) -> &[Val] {
        match kind {
            Kind::Single => &self.vals,
            _ => self.avgs.get(&kind).map_or(&[], Vec::as_slice),
        }
    }

    /// Le solve con data in `[start, end)`: sono in ordine di data, quindi è un tratto continuo.
    pub fn range(&self, start: i64, end: i64) -> Range<usize> {
        let a = self.dates.partition_point(|&d| d < start);
        a..self.dates.partition_point(|&d| d < end).max(a)
    }
}

/// Giorni dal primo gennaio dell'anno 1 (che vale 1) al primo gennaio 1970.
const EPOCH_ORDINAL: i64 = 719_163;

/// Secondi da aggiungere a un istante UTC per avere l'ora locale.
fn utc_offset<Tz: TimeZone>(tz: &Tz, utc_seconds: i64) -> i64 {
    DateTime::from_timestamp(utc_seconds, 0)
        .map_or(0, |t| i64::from(tz.offset_from_utc_datetime(&t.naive_utc()).fix().local_minus_utc()))
}

/// Giorno locale, ora e giorno della settimana (0 = lunedì) di ogni data.
///
/// Lo scarto dall'UTC si chiede una volta per giorno UTC; nei giorni in cui cambia, una volta
/// per quarto d'ora, perché i cambi d'ora cadono sempre a quarti d'ora esatti.
pub fn local_parts<Tz: TimeZone>(dates: &[i64], tz: &Tz) -> (Vec<i32>, Vec<u8>, Vec<u8>) {
    let mut cache: HashMap<i64, i64> = HashMap::new();
    let mut at = |utc_seconds: i64| *cache.entry(utc_seconds).or_insert_with(|| utc_offset(tz, utc_seconds));
    let (mut days, mut hours, mut weekdays) =
        (Vec::with_capacity(dates.len()), Vec::with_capacity(dates.len()), Vec::with_capacity(dates.len()));
    for &ms in dates {
        let t = ms.div_euclid(1000);
        let day_start = t.div_euclid(86_400) * 86_400;
        let mut offset = at(day_start);
        if offset != at(day_start + 86_400) {
            offset = at(t.div_euclid(900) * 900);
        }
        let local = t + offset;
        let day = local.div_euclid(86_400) + EPOCH_ORDINAL;
        days.push(day as i32);
        hours.push((local.rem_euclid(86_400) / 3600) as u8);
        weekdays.push((day - 1).rem_euclid(7) as u8);
    }
    (days, hours, weekdays)
}

/// Giorno locale di ogni data.
pub fn local_days<Tz: TimeZone>(dates: &[i64], tz: &Tz) -> Vec<i32> {
    local_parts(dates, tz).0
}

/// Il giorno di calendario di un giorno locale.
pub fn day_date(day: i32) -> NaiveDate {
    NaiveDate::from_num_days_from_ce_opt(day).expect("giorno valido")
}

/// Mette insieme le solve di più sessioni, in ordine di data.
pub fn build_event_data<Tz: TimeZone>(event: &str, sessions: &[SessionRef<'_>], with_avgs: bool, tz: &Tz) -> EventData {
    let mut ed = EventData { event: event.to_owned(), sessions: sessions.iter().map(|s| s.id).collect(), ..Default::default() };
    let kinds: &[Kind] = if with_avgs { &AVG_KINDS } else { &[] };
    let mut avgs: Vec<Vec<Val>> = vec![Vec::new(); kinds.len()];
    for (si, s) in sessions.iter().enumerate() {
        let st = s.stats;
        ed.vals.extend_from_slice(st.vals());
        ed.dates.extend_from_slice(st.dates());
        // Negli eventi a mosse (FMC) `raw` sono mosse, non millisecondi: non vanno sommate al tempo di cubo.
        if st.scoring() == EventScoring::Moves {
            ed.raws.extend(std::iter::repeat_n(0, st.len()));
        } else {
            ed.raws.extend_from_slice(st.raws());
        }
        ed.pens.extend_from_slice(st.pens());
        ed.sess.extend(std::iter::repeat_n(si, st.len()));
        ed.pos.extend(0..st.len());
        for (k, &kind) in kinds.iter().enumerate() {
            avgs[k].extend_from_slice(&st.series_or_compute(kind));
        }
    }
    let mut order: Vec<usize> = (0..ed.n()).collect();
    order.sort_by_key(|&i| ed.dates[i]);
    fn pick<T: Copy>(values: &[T], order: &[usize]) -> Vec<T> {
        order.iter().map(|&i| values[i]).collect()
    }
    ed.dates = pick(&ed.dates, &order);
    ed.vals = pick(&ed.vals, &order);
    ed.raws = pick(&ed.raws, &order);
    ed.pens = pick(&ed.pens, &order);
    ed.sess = pick(&ed.sess, &order);
    ed.pos = pick(&ed.pos, &order);
    ed.avgs = kinds.iter().zip(&avgs).map(|(&kind, a)| (kind, pick(a, &order))).collect();
    (ed.days, ed.hours, ed.weekdays) = local_parts(&ed.dates, tz);
    ed
}

/// I dati di tutti gli eventi.
#[derive(Clone, Debug, Default)]
pub struct Collected {
    /// Un evento per voce, nell'ordine in cui compaiono le sue sessioni; solo sessioni normali
    /// (quelle di allenamento non entrano in record e statistiche) e solo eventi con solve.
    pub events: Vec<EventData>,
    /// Tutte le solve di tutti gli eventi e di tutti i tipi di sessione, per conteggi e attività.
    pub all: EventData,
}

impl Collected {
    pub fn event(&self, id: &str) -> Option<&EventData> {
        self.events.iter().find(|e| e.event == id)
    }
}

/// Dati per evento, più l'insieme di tutte le solve.
pub fn collect<Tz: TimeZone>(sessions: &[SessionRef<'_>], tz: &Tz) -> Collected {
    let mut by_event: Vec<(&str, Vec<SessionRef<'_>>)> = Vec::new();
    for s in sessions.iter().filter(|s| s.is_normal) {
        match by_event.iter_mut().find(|(event, _)| *event == s.event) {
            Some((_, list)) => list.push(*s),
            None => by_event.push((s.event, vec![*s])),
        }
    }
    let events = by_event.iter().map(|(event, list)| build_event_data(event, list, true, tz)).filter(|d| d.n() > 0).collect();
    let used: Vec<SessionRef<'_>> = sessions.iter().filter(|s| !s.stats.is_empty()).copied().collect();
    Collected { events, all: build_event_data("all", &used, false, tz) }
}

// ============================================================================ record personali

/// Un record: quando, quanto, e quale record ha battuto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pb {
    pub kind: Kind,
    pub date: i64,
    pub value: Ms,
    /// Il record precedente; `None` se è il primo.
    pub prev: Option<Ms>,
    /// Indice della sessione in [`EventData::sessions`].
    pub session: usize,
    /// Indice della solve nella sua sessione.
    pub pos: usize,
}

/// I record di un evento: per ogni statistica di [`PB_KINDS`], in ordine di data.
pub type PbHistory = Vec<(Kind, Vec<Pb>)>;

/// Un risultato nella classifica dei migliori di un evento (PB, PB2, PB3...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankedPb {
    /// Posizione in classifica, da 1 (`PB`, `PB2`, `PB3`...).
    pub rank: usize,
    pub date: i64,
    pub value: Ms,
    /// Indice della sessione in [`EventData::sessions`].
    pub session: usize,
    /// Indice della solve nella sua sessione.
    pub pos: usize,
}

/// I migliori `limit` risultati di una statistica nell'evento, dal più veloce (a parità di valore
/// viene prima il più vecchio, come in [`crate::stats::best_values`]).
pub fn top_pbs(ed: &EventData, kind: Kind, limit: usize) -> Vec<RankedPb> {
    if limit == 0 {
        return Vec::new();
    }
    let series = ed.series(kind);
    let mut entries: Vec<(Ms, i64, usize)> =
        series.iter().enumerate().filter_map(|(i, v)| v.ms().map(|ms| (ms, ed.dates[i], i))).collect();
    if entries.len() > limit {
        entries.select_nth_unstable(limit);
        entries.truncate(limit);
    }
    entries.sort_unstable();
    entries
        .into_iter()
        .enumerate()
        .map(|(k, (value, date, i))| RankedPb { rank: k + 1, date, value, session: ed.sess[i], pos: ed.pos[i] })
        .collect()
}

/// Lo storico dei record di un evento.
pub fn pb_history(ed: &EventData) -> PbHistory {
    PB_KINDS
        .iter()
        .map(|&kind| {
            let series = ed.series(kind);
            let mut prev = None;
            let records = pb_indices(series)
                .into_iter()
                .map(|i| {
                    let value = series[i].ms().expect("un record è un tempo");
                    let pb = Pb { kind, date: ed.dates[i], value, prev, session: ed.sess[i], pos: ed.pos[i] };
                    prev = Some(value);
                    pb
                })
                .collect();
            (kind, records)
        })
        .collect()
}

// ============================================================================ periodi

/// Un periodo di calendario.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Period {
    Day,
    Week,
    Month,
    Year,
}

impl Period {
    pub fn as_str(self) -> &'static str {
        match self {
            Period::Day => "day",
            Period::Week => "week",
            Period::Month => "month",
            Period::Year => "year",
        }
    }

    pub fn from_name(name: &str) -> Option<Period> {
        [Period::Day, Period::Week, Period::Month, Period::Year].into_iter().find(|p| p.as_str() == name)
    }

    /// Giorni della finestra "del solito" che precede il periodo.
    pub fn baseline_days(self) -> u64 {
        match self {
            Period::Day => 30,
            Period::Week => 56,
            Period::Month => 180,
            Period::Year => 365,
        }
    }
}

fn ymd(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("data valida")
}

/// Il primo giorno del periodo che contiene `date` (le settimane cominciano di lunedì).
pub fn period_start(kind: Period, date: NaiveDate) -> NaiveDate {
    match kind {
        Period::Day => date,
        Period::Week => date - Days::new(u64::from(date.weekday().num_days_from_monday())),
        Period::Month => ymd(date.year(), date.month(), 1),
        Period::Year => ymd(date.year(), 1, 1),
    }
}

/// Il primo giorno del periodo `k` periodi dopo (o prima, se negativo) quello che comincia in `start`.
pub fn shift_period(kind: Period, start: NaiveDate, k: i32) -> NaiveDate {
    let days = |n: i64| NaiveDate::from_num_days_from_ce_opt((i64::from(start.num_days_from_ce()) + n) as i32).expect("data valida");
    match kind {
        Period::Day => days(i64::from(k)),
        Period::Week => days(7 * i64::from(k)),
        Period::Month => {
            let m = start.year() * 12 + start.month0() as i32 + k;
            ymd(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1)
        }
        Period::Year => ymd(start.year() + k, 1, 1),
    }
}

/// Il nome di un periodo: "sabato 14 novembre 2026", "9–15 novembre 2026", "novembre 2026", "2026".
pub fn period_label(kind: Period, start: NaiveDate, lang: Lang) -> String {
    let (long, short) = (months(lang), months_short(lang));
    match kind {
        Period::Day => {
            let weekday = weekdays(lang)[start.weekday().num_days_from_monday() as usize];
            format!("{weekday} {} {} {}", start.day(), long[start.month0() as usize], start.year())
        }
        Period::Week => {
            let end = start + Days::new(6);
            let (sm, em) = (start.month0() as usize, end.month0() as usize);
            if end.month() == start.month() {
                format!("{}\u{2013}{} {} {}", start.day(), end.day(), long[sm], start.year())
            } else if end.year() == start.year() {
                format!("{} {} \u{2013} {} {} {}", start.day(), short[sm], end.day(), short[em], end.year())
            } else {
                format!("{} {} {} \u{2013} {} {} {}", start.day(), short[sm], start.year(), end.day(), short[em], end.year())
            }
        }
        Period::Month => format!("{} {}", long[start.month0() as usize], start.year()),
        Period::Year => start.year().to_string(),
    }
}

/// Chiave intera del periodo di ogni solve (non decrescente: le date sono ordinate).
pub fn bucket_keys(ed: &EventData, kind: Period) -> Vec<i64> {
    ed.days
        .iter()
        .zip(&ed.weekdays)
        .map(|(&day, &weekday)| match kind {
            Period::Day => i64::from(day),
            Period::Week => i64::from(day) - i64::from(weekday),
            Period::Month => {
                let d = day_date(day);
                i64::from(d.year()) * 12 + i64::from(d.month0())
            }
            Period::Year => i64::from(day_date(day).year()),
        })
        .collect()
}

/// Il primo giorno del periodo con questa chiave.
pub fn key_start(kind: Period, key: i64) -> NaiveDate {
    match kind {
        Period::Day | Period::Week => day_date(key as i32),
        Period::Month => ymd(key.div_euclid(12) as i32, key.rem_euclid(12) as u32 + 1, 1),
        Period::Year => ymd(key as i32, 1, 1),
    }
}

/// Le medie di cui si mostra la migliore in un periodo.
pub const BEST_AVG_KINDS: [Kind; 3] = [Kind::Ao(5), Kind::Ao(12), Kind::Ao(100)];

/// Migliore media di ogni tipo tra le solve `range` (i DNF non contano; niente se non ce n'è).
pub fn best_avgs(ed: &EventData, range: Range<usize>, kinds: &[Kind]) -> Vec<(Kind, Val)> {
    kinds
        .iter()
        .map(|&kind| {
            let series = ed.avgs.get(&kind).map_or(&[][..], |a| &a[range.clone()]);
            (kind, series.iter().copied().filter(|v| v.is_time()).min().unwrap_or(Val::NONE))
        })
        .collect()
}

/// Le solve "del solito" prima di un periodo: la finestra che lo precede, o tutto lo storico
/// precedente se lì ci sono meno di [`BASELINE_MIN`] solve valide.
pub fn baseline_range<Tz: TimeZone>(ed: &EventData, kind: Period, start: NaiveDate, tz: &Tz) -> Range<usize> {
    let s_ts = midnight_ms(tz, start);
    let range = ed.range(midnight_ms(tz, start - Days::new(kind.baseline_days())), s_ts);
    if ed.vals[range.clone()].iter().filter(|v| v.is_time()).count() < BASELINE_MIN { 0..range.end } else { range }
}

/// Le statistiche di un periodo con almeno una solve.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupRow {
    pub key: i64,
    pub start: NaiveDate,
    /// La mezzanotte con cui comincia, in millisecondi.
    pub ts: i64,
    /// Il punto di mezzo del periodo, in millisecondi.
    pub mid: f64,
    pub n: usize,
    pub ok: usize,
    pub dnf: usize,
    /// Media arrotondata (niente se ci sono solo DNF).
    pub mean: Val,
    pub median: Option<f64>,
    pub sd: Option<f64>,
    pub best: Val,
    /// Somma dei tempi del timer.
    pub time: Ms,
    pub best_avgs: Vec<(Kind, Val)>,
}

/// Una riga per periodo con almeno una solve.
pub fn group_stats<Tz: TimeZone>(ed: &EventData, kind: Period, millis: bool, tz: &Tz) -> Vec<GroupRow> {
    let keys = bucket_keys(ed, kind);
    let mut rows = Vec::new();
    let mut a = 0;
    while a < keys.len() {
        let b = a + keys[a..].partition_point(|&k| k == keys[a]);
        let ok = sorted_ok(&ed.vals[a..b]);
        let start = key_start(kind, keys[a]);
        let (ts, next) = (midnight_ms(tz, start), midnight_ms(tz, shift_period(kind, start, 1)));
        let m = ok.len();
        rows.push(GroupRow {
            key: keys[a],
            start,
            ts,
            mid: (ts as f64 + next as f64) / 2.0,
            n: b - a,
            ok: m,
            dnf: b - a - m,
            mean: if m > 0 { Val::time(round_avg(ok.iter().map(|&v| v as i64).sum(), m as i64, millis)) } else { Val::NONE },
            median: (m > 0).then(|| if m % 2 == 1 { ok[m / 2] } else { (ok[m / 2 - 1] + ok[m / 2]) / 2.0 }),
            sd: mean_sd(ok.iter().copied()).1,
            best: if m > 0 { Val::time(ok[0] as i64) } else { Val::NONE },
            time: ed.raws[a..b].iter().sum(),
            best_avgs: best_avgs(ed, a..b, &BEST_AVG_KINDS),
        });
        a = b;
    }
    rows
}

/// Variazione della media al mese (in millisecondi): regressione sugli ultimi `last` mesi con
/// almeno dieci solve valide.
pub fn monthly_slope(rows: &[GroupRow], last: usize) -> Option<f64> {
    let points: Vec<(f64, f64)> =
        rows.iter().filter(|r| r.ok >= 10).filter_map(|r| Some((r.key as f64, r.mean.ms()? as f64))).collect();
    let points = &points[points.len().saturating_sub(last)..];
    if points.len() < 3 {
        return None;
    }
    let (x, y): (Vec<f64>, Vec<f64>) = points.iter().copied().unzip();
    linear_trend(&x, &y, None, 2).map(|(slope, _)| slope)
}

// ============================================================================ attività

/// Quante solve in ogni giorno locale.
pub fn daily_counts(ed: &EventData) -> BTreeMap<i32, usize> {
    let mut out = BTreeMap::new();
    for &day in &ed.days {
        *out.entry(day).or_insert(0) += 1;
    }
    out
}

/// Serie di giorni consecutivi con almeno una solve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Streaks {
    /// La serie in corso; conta anche se oggi non si è ancora cubato.
    pub current: usize,
    pub longest: usize,
    /// L'ultimo giorno della serie più lunga (la prima, a parità).
    pub longest_end: Option<i32>,
}

/// Le serie di giorni consecutivi tra i giorni `days`, con `today` come oggi.
pub fn streaks(days: &BTreeSet<i32>, today: i32) -> Streaks {
    let mut out = Streaks::default();
    let mut previous: Option<i32> = None;
    let mut run = 0;
    for &day in days {
        run = if previous == Some(day - 1) { run + 1 } else { 1 };
        if run > out.longest {
            (out.longest, out.longest_end) = (run, Some(day));
        }
        previous = Some(day);
    }
    let mut day = if days.contains(&today) { today } else { today - 1 };
    while days.contains(&day) {
        out.current += 1;
        day -= 1;
    }
    out
}

/// Quanto ogni solve è più veloce (in percentuale) della propria media del momento (ao100, o
/// ao12 all'inizio): così i progressi nel tempo non falsano i confronti. `None` se non si sa.
pub fn relative_speed(ed: &EventData) -> Vec<Option<f64>> {
    let (ao100, ao12) = (ed.series(Kind::Ao(100)), ed.series(Kind::Ao(12)));
    let at = |series: &[Val], i: usize| series.get(i).and_then(|v| v.ms());
    (0..ed.n())
        .map(|i| {
            let reference = at(ao100, i).or_else(|| at(ao12, i)).filter(|&r| r > 0)? as f64;
            Some((reference - ed.vals[i].ms()? as f64) / reference * 100.0) // positivo = più veloce del solito
        })
        .collect()
}

/// Per ogni gruppo (ora del giorno, giorno della settimana) quanto si è più veloci (in
/// percentuale) rispetto alla propria media del momento, e quante solve. `None` con meno di
/// `min_count` solve.
pub fn relative_performance(ed: &EventData, group: &[u8], n_groups: usize, min_count: usize) -> Vec<(Option<f64>, usize)> {
    let rel = relative_speed(ed);
    (0..n_groups)
        .map(|g| {
            let values: Vec<f64> = rel.iter().zip(group).filter(|(_, x)| usize::from(**x) == g).filter_map(|(r, _)| *r).collect();
            let mean = (values.len() >= min_count).then(|| values.iter().sum::<f64>() / values.len() as f64);
            (mean, values.len())
        })
        .collect()
}

// ============================================================================ riepilogo di un periodo

/// Un evento dentro il riepilogo di un periodo.
#[derive(Clone, Debug, PartialEq)]
pub struct EventPeriod {
    pub describe: Describe,
    pub n: usize,
    /// Solve nel periodo precedente.
    pub prev_n: usize,
    pub prev_mean: Option<f64>,
    /// Media e deviazione "del solito".
    pub base_mean: Option<f64>,
    pub base_sd: Option<f64>,
    pub base_n: usize,
    /// Solve del periodo sotto la media del solito.
    pub below_base: usize,
    /// Quanto il periodo è più veloce del solito, in percentuale.
    pub vs_base: Option<f64>,
    /// Quanto il periodo è più regolare del solito, in percentuale.
    pub sd_vs_base: Option<f64>,
    /// I record battuti nel periodo, in ordine di data.
    pub pbs: Vec<Pb>,
    pub best_avgs: Vec<(Kind, Val)>,
}

/// Tutto ciò che serve al riepilogo di un giorno, una settimana, un mese o un anno.
#[derive(Clone, Debug, PartialEq)]
pub struct PeriodReport {
    pub kind: Period,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub prev_start: NaiveDate,
    pub label: String,
    pub prev_label: String,
    pub n: usize,
    pub prev_n: usize,
    /// Tempo passato a risolvere, in millisecondi.
    pub time: Ms,
    pub prev_time: Ms,
    pub days_active: usize,
    /// Sessioni usate nel periodo.
    pub sessions: usize,
    /// Gli eventi con solve nel periodo o in quello precedente.
    pub events: Vec<(String, EventPeriod)>,
    /// Attività dentro il periodo: ore (giorno), giorni (settimana, mese), mesi (anno).
    pub activity_labels: Vec<String>,
    pub activity: Vec<usize>,
    /// Il giorno con più solve (il primo, a parità) e quante.
    pub busiest_day: Option<(i32, usize)>,
    /// La serie di giorni in corso alla fine del periodo (o adesso, se è il periodo corrente).
    pub streak: usize,
    pub is_current: bool,
    pub in_future: bool,
}

#[allow(clippy::too_many_arguments)] // i parametri sono il contesto di un solo riepilogo
/// Il riepilogo del periodo che comincia in `start`. `now` è l'ora locale di adesso; `pbs` lo
/// storico dei record per evento già calcolato con [`pb_history`], se disponibile.
pub fn period_report<Tz: TimeZone>(
    data: &Collected,
    kind: Period,
    start: NaiveDate,
    millis: bool,
    lang: Lang,
    tz: &Tz,
    now: NaiveDateTime,
    pbs: Option<&HashMap<String, PbHistory>>,
) -> PeriodReport {
    let end = shift_period(kind, start, 1);
    let prev = shift_period(kind, start, -1);
    let (s_ts, e_ts, p_ts) = (midnight_ms(tz, start), midnight_ms(tz, end), midnight_ms(tz, prev));
    let finite = |vals: &[Val]| vals.iter().filter_map(|v| v.ms()).map(|ms| ms as f64).collect::<Vec<f64>>();
    let mut events = Vec::new();
    for ed in &data.events {
        let (m, pm) = (ed.range(s_ts, e_ts), ed.range(p_ts, s_ts));
        if m.is_empty() && pm.is_empty() {
            continue;
        }
        // solve di più sessioni: le migliori medie vengono da best_avgs, calcolate nelle sessioni
        let d = describe(&ed.vals[m.clone()], millis, Some(&ed.raws[m.clone()]), Some(&ed.pens[m.clone()]), Some(&ed.dates[m.clone()]), false);
        let base_ok = finite(&ed.vals[baseline_range(ed, kind, start, tz)]);
        let (base_mean, base_sd) = mean_sd(base_ok.iter().copied());
        let ok = finite(&ed.vals[m.clone()]);
        let ok_mean = mean_sd(ok.iter().copied()).0;
        let computed;
        let history = match pbs.and_then(|p| p.get(&ed.event)).filter(|h| !h.is_empty()) {
            Some(history) => history,
            None => {
                computed = pb_history(ed);
                &computed
            }
        };
        let mut period_pbs: Vec<Pb> =
            history.iter().flat_map(|(_, records)| records).filter(|p| s_ts <= p.date && p.date < e_ts).cloned().collect();
        period_pbs.sort_by_key(|p| p.date);
        events.push((
            ed.event.clone(),
            EventPeriod {
                n: m.len(),
                prev_n: pm.len(),
                prev_mean: mean_sd(finite(&ed.vals[pm]).into_iter()).0,
                base_mean,
                base_sd,
                base_n: base_ok.len(),
                below_base: base_mean.map_or(0, |mean| ok.iter().filter(|&&v| v < mean).count()),
                vs_base: ok_mean.zip(base_mean).map(|(ok_mean, base)| (base - ok_mean) / base * 100.0),
                sd_vs_base: d.sd.zip(base_sd).filter(|&(_, base)| base > 0.0).map(|(sd, base)| (base - sd) / base * 100.0),
                pbs: period_pbs,
                best_avgs: best_avgs(ed, m, &BEST_AVG_KINDS),
                describe: d,
            },
        ));
    }
    let all = &data.all;
    let (m, pm) = (all.range(s_ts, e_ts), all.range(p_ts, s_ts));
    let start_day = start.num_days_from_ce();
    let (labels, buckets): (Vec<String>, Vec<usize>) = match kind {
        Period::Day => ((0..24).map(|h| h.to_string()).collect(), all.hours[m.clone()].iter().map(|&h| usize::from(h)).collect()),
        Period::Year => (
            months_short(lang).iter().map(|s| (*s).to_owned()).collect(),
            all.days[m.clone()].iter().map(|&d| day_date(d).month0() as usize).collect(),
        ),
        Period::Week | Period::Month => (
            (start_day..end.num_days_from_ce())
                .map(|day| {
                    let date = day_date(day);
                    if kind == Period::Week {
                        weekday_short(date.weekday().num_days_from_monday() as usize, lang)
                    } else {
                        date.day().to_string()
                    }
                })
                .collect(),
            all.days[m.clone()].iter().map(|&d| (d - start_day).max(0) as usize).collect(),
        ),
    };
    let mut activity = vec![0; labels.len()];
    for b in buckets {
        if let Some(slot) = activity.get_mut(b) {
            *slot += 1;
        }
    }
    let mut by_day: BTreeMap<i32, usize> = BTreeMap::new();
    for &day in &all.days[m.clone()] {
        *by_day.entry(day).or_insert(0) += 1;
    }
    let mut busiest_day: Option<(i32, usize)> = None;
    for (&day, &count) in &by_day {
        if busiest_day.is_none_or(|(_, best)| count > best) {
            busiest_day = Some((day, count));
        }
    }
    let all_days: BTreeSet<i32> = all.days.iter().copied().collect();
    let last_instant = end.and_hms_opt(0, 0, 0).expect("mezzanotte") - chrono::Duration::seconds(1);
    let today = now.min(last_instant).date().num_days_from_ce();
    let start_time = start.and_hms_opt(0, 0, 0).expect("mezzanotte");
    PeriodReport {
        kind,
        start,
        end,
        prev_start: prev,
        label: period_label(kind, start, lang),
        prev_label: period_label(kind, prev, lang),
        n: m.len(),
        prev_n: pm.len(),
        time: all.raws[m.clone()].iter().sum(),
        prev_time: all.raws[pm].iter().sum(),
        days_active: by_day.len(),
        sessions: all.sess[m].iter().collect::<BTreeSet<_>>().len(),
        events,
        activity_labels: labels,
        activity,
        busiest_day,
        streak: streaks(&all_days, today).current,
        is_current: start_time <= now && now < end.and_hms_opt(0, 0, 0).expect("mezzanotte"),
        in_future: start_time > now,
    }
}

/// L'evento con più solve nel periodo (a parità, l'ultimo in ordine alfabetico).
pub fn main_event(report: &PeriodReport) -> Option<&str> {
    report.events.iter().filter(|(_, p)| p.n > 0).map(|(event, p)| (p.n, event.as_str())).max().map(|(_, event)| event)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::model::SessionId;

    #[test]
    fn top_pbs_ordina_valori_pareggi_e_medie() {
        let s1 = SessionStats::from_columns(
            vec![12_000, 10_000, 11_000, 10_000, 9_500],
            vec![Penalty::Ok, Penalty::Ok, Penalty::Dnf, Penalty::Ok, Penalty::Ok],
            vec![1000, 2000, 3000, 4000, 5000],
            false,
        );
        let s2 = SessionStats::from_columns(
            vec![10_500, 10_000, 9_500],
            vec![Penalty::Ok, Penalty::Ok, Penalty::Ok],
            vec![1500, 2500, 6000],
            false,
        );
        let refs = [
            SessionRef { id: SessionId::from_u128(1), event: "333", is_normal: true, stats: &s1 },
            SessionRef { id: SessionId::from_u128(2), event: "333", is_normal: true, stats: &s2 },
        ];
        let ed = build_event_data("333", &refs, true, &Utc);

        // singoli: 9.50 (5000, s1 pos 4), 9.50 (6000, s2 pos 2), 10.00 (2000, s1 pos 1),
        // 10.00 (2500, s2 pos 1), 10.00 (4000, s1 pos 3), 10.50 (1500), 12.00 (1000); il DNF fuori
        let top = top_pbs(&ed, Kind::Single, 5);
        assert_eq!(
            top.iter().map(|r| (r.rank, r.value, r.date, r.session, r.pos)).collect::<Vec<_>>(),
            vec![
                (1, 9_500, 5000, 0, 4),
                (2, 9_500, 6000, 1, 2),
                (3, 10_000, 2000, 0, 1),
                (4, 10_000, 2500, 1, 1),
                (5, 10_000, 4000, 0, 3),
            ]
        );
        assert!(top_pbs(&ed, Kind::Single, 0).is_empty());

        // mo3: in s1 tutte e tre le finestre contengono il DNF -> nessuna mo3 valida;
        // in s2 una sola mo3 valida: (10.50 + 10.00 + 9.50) / 3 = 10.00
        let mo3 = top_pbs(&ed, Kind::Mo(3), 5);
        assert_eq!(mo3.len(), 1);
        assert_eq!((mo3[0].rank, mo3[0].value, mo3[0].session, mo3[0].pos), (1, 10_000, 1, 2));

        // ao5: in s1 una sola finestra (12.00, 10.00, DNF, 10.00, 9.50 -> media di 10.00, 10.00, 12.00 = 10.67)
        let ao5 = top_pbs(&ed, Kind::Ao(5), 5);
        assert_eq!(ao5.len(), 1);
        assert_eq!((ao5[0].rank, ao5[0].value, ao5[0].session, ao5[0].pos), (1, 10_670, 0, 4));
    }
}
