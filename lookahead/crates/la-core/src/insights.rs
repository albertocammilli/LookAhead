//! Frasi del Riepilogo: cosa dicono i dati.
//!
//! Quattro famiglie:
//! - quando vai meglio: fascia oraria, ora, giorno della settimana, fine settimana, dopo una
//!   pausa di qualche giorno, ritmo tra una solve e l'altra;
//! - fatica e riscaldamento: prime solve di ogni seduta, dopo quante solve di fila rallenti,
//!   dopo un PB, dopo un DNF, dopo una solve andata male, giornate lunghe;
//! - progressi e previsioni: sub-X, previsione del prossimo traguardo, un anno fa, DNF,
//!   periodo migliore di sempre, da quanto resiste il PB;
//! - casi: dall'allenamento (casi più lenti, casi mai fatti).
//!
//! Le abitudini usano tutto lo storico dell'evento e confrontano ogni solve con il livello del
//! momento ([`relative_speed`]), così i progressi nel tempo non falsano il confronto. Una frase
//! compare solo se la differenza è di almeno [`MIN_EFFECT`] punti e il test (Welch,
//! approssimazione normale) dà p < [`MAX_P`]: niente coincidenze presentate come abitudini.
//! I testi usano `**grassetto**`.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, TimeZone};
use la_puzzles::cases::{Case, CaseSet, find_case};

use crate::analysis::{
    EventData, Period, baseline_range, group_stats, monthly_slope, relative_speed, shift_period,
};
use crate::calendar::{local_ms, midnight_ms};
use crate::model::{Lang, SessionKind, SessionView};
use crate::stats::pb_indices;
use crate::timefmt::{format_ms, format_pct};
use crate::value::Val;

/// Differenza minima, in punti percentuali, perché una frase compaia.
pub const MIN_EFFECT: f64 = 1.5;
/// Probabilità massima che la differenza sia un caso.
pub const MAX_P: f64 = 0.01;
/// Solve minime in un gruppo.
pub const MIN_GROUP: usize = 40;
/// Oltre mezz'ora senza solve comincia una nuova seduta (secondi).
pub const SITTING_GAP: f64 = 30.0 * 60.0;
/// "Dopo una pausa": almeno due giorni senza quell'evento.
pub const PAUSE_DAYS: f64 = 2.0;

/// Famiglia di una frase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    When,
    Fatigue,
    Progress,
    Cases,
}

impl Family {
    pub fn as_str(self) -> &'static str {
        match self {
            Family::When => "when",
            Family::Fatigue => "fatigue",
            Family::Progress => "progress",
            Family::Cases => "cases",
        }
    }

    /// Il titolo della famiglia.
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Family::When, Lang::It) => "Quando vai meglio",
            (Family::Fatigue, Lang::It) => "Fatica e riscaldamento",
            (Family::Progress, Lang::It) => "Progressi e previsioni",
            (Family::Cases, Lang::It) => "Casi",
            (Family::When, Lang::En) => "When you perform best",
            (Family::Fatigue, Lang::En) => "Fatigue and warm-up",
            (Family::Progress, Lang::En) => "Progress and forecasts",
            (Family::Cases, Lang::En) => "Cases",
        }
    }
}

/// Il tono di una frase: una buona notizia, una cattiva, o nessuna delle due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
    Neutral,
}

impl Tone {
    pub fn as_str(self) -> &'static str {
        match self {
            Tone::Good => "good",
            Tone::Bad => "bad",
            Tone::Neutral => "neutral",
        }
    }
}

/// Una frase del Riepilogo.
#[derive(Clone, Debug, PartialEq)]
pub struct Insight {
    pub family: Family,
    pub text: String,
    pub tone: Tone,
    /// Importanza: effetto per radice del numero di solve.
    pub weight: f64,
}

/// Come scrivere tempi e percentuali nelle frasi.
#[derive(Clone, Copy, Debug)]
pub struct Style<'a> {
    pub lang: Lang,
    pub millis: bool,
    /// Separatore dei decimali nei tempi.
    pub sep: &'a str,
    /// Decimali delle percentuali: 0 o 2.
    pub pct_decimals: usize,
}

impl Style<'_> {
    fn it(&self) -> bool {
        self.lang == Lang::It
    }

    /// Una percentuale in grassetto, senza segno.
    fn pct(&self, v: f64) -> String {
        format!("**{}**", format_pct(Some(v.abs()), false, true, self.pct_decimals))
    }

    fn plain_pct(&self, v: f64) -> String {
        format_pct(Some(v), false, true, self.pct_decimals)
    }

    /// Un tempo: i decimali oltre la precisione scelta si troncano.
    fn time(&self, ms: f64) -> String {
        format_ms(ms.trunc() as i64, self.millis, self.sep, false)
    }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// Varianza campionaria divisa per il numero di valori.
fn mean_variance(values: &[f64]) -> f64 {
    let m = mean(values);
    values.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / (values.len() - 1) as f64 / values.len() as f64
}

fn p_value(a: &[f64], b: &[f64]) -> f64 {
    let spread = mean_variance(a) + mean_variance(b);
    if spread <= 0.0 || spread.is_nan() {
        return 1.0;
    }
    let t = (mean(a) - mean(b)).abs() / spread.sqrt();
    libm::erfc(t / std::f64::consts::SQRT_2)
}

/// Differenza delle medie (in punti) se è abbastanza grande e affidabile, altrimenti `None`.
/// I gruppi devono avere almeno `min_n` valori.
pub fn compare(group: &[f64], rest: &[f64], min_n: usize) -> Option<f64> {
    if group.len() < min_n || rest.len() < min_n {
        return None;
    }
    let diff = mean(group) - mean(rest);
    (diff.abs() >= MIN_EFFECT && p_value(group, rest) < MAX_P).then_some(diff)
}

/// I valori noti di `rel` dove `mask` è vera.
fn pick(rel: &[Option<f64>], mask: &[bool]) -> Vec<f64> {
    rel.iter().zip(mask).filter(|(_, m)| **m).filter_map(|(r, _)| *r).collect()
}

fn compare_masks(rel: &[Option<f64>], group: &[bool], rest: &[bool], min_n: usize) -> Option<f64> {
    compare(&pick(rel, group), &pick(rel, rest), min_n)
}

/// Un gruppo contro tutto il resto.
fn against_rest(rel: &[Option<f64>], group: &[bool], min_n: usize) -> Option<f64> {
    let rest: Vec<bool> = group.iter().map(|m| !m).collect();
    compare_masks(rel, group, &rest, min_n)
}

fn count(mask: &[bool]) -> usize {
    mask.iter().filter(|m| **m).count()
}

fn weight(diff: f64, n: usize) -> f64 {
    diff.abs() * (n as f64).sqrt()
}

/// La prima lettera maiuscola.
fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn band_names(lang: Lang) -> [&'static str; 4] {
    match lang {
        Lang::It => ["di notte", "la mattina", "il pomeriggio", "la sera"],
        Lang::En => ["at night", "in the morning", "in the afternoon", "in the evening"],
    }
}

fn weekday_names(lang: Lang) -> [&'static str; 7] {
    match lang {
        Lang::It => ["il lunedì", "il martedì", "il mercoledì", "il giovedì", "il venerdì", "il sabato", "la domenica"],
        Lang::En => ["on Mondays", "on Tuesdays", "on Wednesdays", "on Thursdays", "on Fridays", "on Saturdays", "on Sundays"],
    }
}

/// Secondi tra una solve e la precedente (non-un-numero per la prima). I conti sono in
/// secondi con la virgola, come nell'app Python: così i confini (25 s, mezz'ora, due giorni)
/// cadono sulle stesse solve.
fn gaps(ed: &EventData) -> Vec<f64> {
    let seconds: Vec<f64> = ed.dates.iter().map(|&d| d as f64 / 1000.0).collect();
    (0..ed.n()).map(|i| if i == 0 { f64::NAN } else { seconds[i] - seconds[i - 1] }).collect()
}

/// Il migliore (per differenza) tra i gruppi trovati; a parità l'ultimo.
fn extreme<T: Copy>(found: &[(f64, T, usize)], best: bool) -> Option<(f64, T, usize)> {
    found.iter().copied().reduce(|a, b| if (b.0 >= a.0) == best { b } else { a })
}

// ============================================================================ quando vai meglio

/// Quando si va meglio: fasce orarie, ore, giorni, pause, ritmo.
pub fn when_insights(ed: &EventData, rel: &[Option<f64>], style: &Style<'_>) -> Vec<Insight> {
    let it = style.it();
    let mut out = Vec::new();
    let mut push = |text: String, tone: Tone, weight: f64| out.push(Insight { family: Family::When, text, tone, weight });

    // fascia oraria: la migliore e la peggiore rispetto al resto
    let names = band_names(style.lang);
    let mut bands = Vec::new();
    for (b, (lo, hi)) in [(0, 6), (6, 12), (12, 18), (18, 24)].into_iter().enumerate() {
        let m: Vec<bool> = ed.hours.iter().map(|&h| h >= lo && h < hi).collect();
        if let Some(d) = against_rest(rel, &m, MIN_GROUP) {
            bands.push((d, names[b], count(&m)));
        }
    }
    if let Some((d, name, n)) = extreme(&bands, true).filter(|x| x.0 > 0.0) {
        let pct = style.pct(d);
        push(
            if it {
                format!("Sei più veloce **{name}**: in media {pct} sotto il tuo livello del momento. Se puoi, tieni lì le sessioni che contano.")
            } else {
                format!("You are faster **{name}**: on average {pct} below your current baseline. Schedule your key sessions then if possible.")
            },
            Tone::Good,
            weight(d, n),
        );
    }
    if let Some((d, name, n)) = extreme(&bands, false).filter(|x| x.0 < 0.0) {
        let (name, pct) = (capitalize(name), style.pct(d));
        push(
            if it {
                format!("{name} vai più piano ({pct} sopra il tuo livello): qualche solve di riscaldamento in più ti aiuta.")
            } else {
                format!("{name}, you are slower ({pct} above your baseline): a few more warm-up solves may help.")
            },
            Tone::Bad,
            weight(d, n),
        );
    }
    // l'ora migliore
    let mut hours = Vec::new();
    for h in 0..24u8 {
        let m: Vec<bool> = ed.hours.iter().map(|&x| x == h).collect();
        if let Some(d) = against_rest(rel, &m, 60).filter(|&d| d > 0.0) {
            hours.push((d, h, count(&m)));
        }
    }
    if let Some((d, h, n)) = extreme(&hours, true) {
        let (next, pct) = (h + 1, style.pct(d));
        push(
            if it {
                format!("La tua ora d'oro è **tra le {h} e le {next}**: {pct} più veloce del solito.")
            } else {
                format!("Your best hour is **between {h}:00 and {next}:00**: {pct} faster than usual.")
            },
            Tone::Good,
            weight(d, n) * 0.8,
        );
    }
    // giorni della settimana
    let day_names = weekday_names(style.lang);
    let mut days = Vec::new();
    for wd in 0..7u8 {
        let m: Vec<bool> = ed.weekdays.iter().map(|&x| x == wd).collect();
        if let Some(d) = against_rest(rel, &m, MIN_GROUP) {
            days.push((d, wd, count(&m)));
        }
    }
    if let Some((d, wd, n)) = extreme(&days, true).filter(|x| x.0 > 0.0) {
        let (name, pct) = (capitalize(day_names[usize::from(wd)]), style.pct(d));
        push(
            if it {
                format!("**{name}** è il tuo giorno migliore: {pct} più veloce del solito.")
            } else {
                format!("**{name}** is your best day: {pct} faster than usual.")
            },
            Tone::Good,
            weight(d, n),
        );
    }
    if let Some((d, wd, n)) = extreme(&days, false).filter(|x| x.0 < 0.0) {
        let (name, pct) = (capitalize(day_names[usize::from(wd)]), style.pct(d));
        push(
            if it {
                format!("**{name}** vai più piano ({pct} sopra il tuo livello).")
            } else {
                format!("**{name}**, you are slower ({pct} above your baseline).")
            },
            Tone::Bad,
            weight(d, n),
        );
    }
    let weekend: Vec<bool> = ed.weekdays.iter().map(|&wd| wd >= 5).collect();
    if let Some(d) = against_rest(rel, &weekend, MIN_GROUP) {
        let pct = style.pct(d);
        let text = match (it, d > 0.0) {
            (true, true) => format!("Vai meglio **nel fine settimana**: {pct} di differenza."),
            (true, false) => format!("Vai meglio **nei giorni feriali**: {pct} di differenza."),
            (false, true) => format!("You perform better **at weekends**: a {pct} difference."),
            (false, false) => format!("You perform better **on weekdays**: a {pct} difference."),
        };
        push(text, Tone::Neutral, weight(d, count(&weekend)) * 0.7);
    }
    // dopo una pausa di qualche giorno
    let gap = gaps(ed);
    let after = after_pause(&gap, 10);
    if let Some(d) = against_rest(rel, &after, 30) {
        let pct = style.pct(d);
        let (text, tone) = match (it, d < 0.0) {
            (true, true) => (
                format!("Dopo **qualche giorno di pausa** le prime solve sono più lente del {pct}: riprendi con calma, poi torni al tuo livello."),
                Tone::Bad,
            ),
            (true, false) => (format!("Dopo **qualche giorno di pausa** torni più veloce ({pct}): il riposo ti fa bene."), Tone::Good),
            (false, true) => {
                (format!("After **a few days off**, your first solves are {pct} slower: ease back in to reach your usual pace."), Tone::Bad)
            }
            (false, false) => (format!("After **a few days off**, you return faster ({pct}): rest helps you."), Tone::Good),
        };
        push(text, tone, weight(d, count(&after)));
    }
    // ritmo: tempo tra la fine di una solve e la fine della successiva, tolto il tempo della solve
    let idle: Vec<f64> = gap.iter().zip(&ed.raws).map(|(g, &raw)| g - raw as f64 / 1000.0).collect();
    let quick: Vec<bool> = idle.iter().map(|&g| g < 25.0).collect();
    let calm: Vec<bool> = idle.iter().map(|&g| g > 60.0 && g < SITTING_GAP).collect();
    if let Some(d) = compare_masks(rel, &calm, &quick, MIN_GROUP) {
        let pct = style.pct(d);
        let text = match (it, d > 0.0) {
            (true, true) => {
                format!("Quando ti prendi **più di un minuto** tra una solve e l'altra vai meglio del {pct} che con un ritmo serrato.")
            }
            (true, false) => format!("Con un **ritmo serrato** (meno di 25 s tra una solve e l'altra) vai meglio del {pct}."),
            (false, true) => format!("When you take **more than a minute** between solves, you are {pct} faster than at a quick pace."),
            (false, false) => format!("At a **quick pace** (less than 25 s between solves), you are {pct} faster."),
        };
        push(text, Tone::Neutral, weight(d, count(&calm).min(count(&quick))));
    }
    out
}

/// Per ogni solve la posizione nella sua seduta (da 1).
fn sitting_positions(gap: &[f64]) -> Vec<usize> {
    let mut pos = 0;
    gap.iter()
        .enumerate()
        .map(|(i, &g)| {
            pos = if i == 0 || g > SITTING_GAP { 1 } else { pos + 1 };
            pos
        })
        .collect()
}

/// Le prime `first` solve dopo almeno [`PAUSE_DAYS`] giorni senza solve dell'evento.
fn after_pause(gap: &[f64], first: usize) -> Vec<bool> {
    let mut out = vec![false; gap.len()];
    for i in 1..gap.len() {
        if gap[i] > PAUSE_DAYS * 86_400.0 {
            let end = (i + first).min(out.len());
            out[i..end].fill(true);
        }
    }
    out
}

// ============================================================================ fatica e riscaldamento

const FATIGUE_BINS: [(usize, usize); 4] = [(26, 50), (51, 100), (101, 200), (201, usize::MAX)];

/// Fatica e riscaldamento: inizio di seduta, sedute lunghe, dopo un PB, un DNF o una brutta
/// solve, giornate lunghe.
pub fn fatigue_insights(ed: &EventData, rel: &[Option<f64>], style: &Style<'_>) -> Vec<Insight> {
    let it = style.it();
    let mut out = Vec::new();
    let mut push = |text: String, tone: Tone, weight: f64| out.push(Insight { family: Family::Fatigue, text, tone, weight });
    let pos = sitting_positions(&gaps(ed));
    let warm: Vec<bool> = pos.iter().map(|&p| p <= 5).collect();
    let steady: Vec<bool> = pos.iter().map(|&p| p > 5 && p <= 25).collect();
    if let Some(d) = compare_masks(rel, &warm, &steady, MIN_GROUP) {
        let pct = style.pct(d);
        let (text, tone) = match (it, d < 0.0) {
            (true, true) => (
                format!("Le **prime 5 solve** di ogni seduta sono più lente del {pct}: fai qualche solve di riscaldamento prima di quelle che contano."),
                Tone::Bad,
            ),
            (true, false) => (format!("Parti subito forte: le **prime 5 solve** di ogni seduta sono più veloci del {pct}."), Tone::Good),
            (false, true) => {
                (format!("The **first 5 solves** of each session are {pct} slower: warm up before the solves that matter."), Tone::Bad)
            }
            (false, false) => (format!("You start strong: the **first 5 solves** of each session are {pct} faster."), Tone::Good),
        };
        push(text, tone, weight(d, count(&warm)));
    }
    for (lo, hi) in FATIGUE_BINS {
        let m: Vec<bool> = pos.iter().map(|&p| p >= lo && p <= hi).collect();
        let Some(d) = compare_masks(rel, &m, &steady, MIN_GROUP) else { continue };
        let (n, pct) = (lo - 1, style.pct(d));
        let (text, tone) = match (it, d < 0.0) {
            (true, true) => {
                (format!("Dopo circa **{n} solve di fila** rallenti del {pct}: una pausa di qualche minuto ti rimette in forma."), Tone::Bad)
            }
            (true, false) => (format!("Nelle sedute lunghe entri in ritmo: dopo **{n} solve di fila** vai meglio del {pct}."), Tone::Good),
            (false, true) => (format!("After about **{n} consecutive solves**, you slow down by {pct}: take a short break."), Tone::Bad),
            (false, false) => {
                (format!("You find your rhythm in long sessions: after **{n} consecutive solves**, you improve by {pct}."), Tone::Good)
            }
        };
        push(text, tone, weight(d, count(&m)));
        break;
    }
    // dopo un PB singolo, dopo un DNF, dopo una solve andata male (le 5 / la solve successive)
    let pbs = pb_indices(&ed.vals);
    let dnfs: Vec<usize> = (0..ed.n()).filter(|&i| ed.vals[i].is_dnf()).collect();
    let bad: Vec<usize> = (0..ed.n()).filter(|&i| rel[i].is_some_and(|r| r < -20.0)).collect();
    let after = [
        (if it { "un **PB**" } else { "a **PB**" }, pbs, 5),
        (if it { "un **DNF**" } else { "a **DNF**" }, dnfs, 1),
        (if it { "una **solve andata male**" } else { "a **bad solve**" }, bad, 1),
    ];
    for (name, indexes, span) in after {
        let mut m = vec![false; ed.n()];
        for i in indexes {
            let end = (i + 1 + span).min(m.len());
            m[(i + 1).min(end)..end].fill(true);
        }
        let Some(d) = against_rest(rel, &m, if span == 1 { 30 } else { 20 }) else { continue };
        let pct = style.pct(d);
        let (which, slow, fast, tip) = match (span == 5, it) {
            (true, true) => ("le 5 solve successive sono", "più lente", "più veloci", "l'emozione conta, respira"),
            (true, false) => ("the next 5 solves are", "slower", "faster", "emotions have an effect, take a breath"),
            (false, true) => ("la solve successiva è", "più lenta", "più veloce", "prenditi qualche secondo prima di ripartire"),
            (false, false) => ("the next solve is", "slower", "faster", "take a few seconds before starting again"),
        };
        let (text, tone) = match (it, d < 0.0) {
            (true, true) => (format!("Dopo {name} {which} {slow} del {pct}: {tip}."), Tone::Bad),
            (true, false) => (format!("Dopo {name} {which} {fast} del {pct}: non ti lasci condizionare."), Tone::Good),
            (false, true) => (format!("After {name}, {which} {slow} by {pct}: {tip}."), Tone::Bad),
            (false, false) => (format!("After {name}, {which} {fast} by {pct}: you keep your focus."), Tone::Good),
        };
        push(text, tone, weight(d, count(&m)));
    }
    // giornate lunghe
    let mut per_day = std::collections::HashMap::new();
    for &day in &ed.days {
        *per_day.entry(day).or_insert(0usize) += 1;
    }
    let long: Vec<bool> = ed.days.iter().map(|d| per_day[d] >= 100).collect();
    let short: Vec<bool> = ed.days.iter().map(|d| per_day[d] < 30).collect();
    if let Some(d) = compare_masks(rel, &long, &short, MIN_GROUP) {
        let pct = style.pct(d);
        let text = match (it, d > 0.0) {
            (true, true) => format!("Nelle **giornate da 100 solve o più** vai meglio ({pct}) che in quelle brevi."),
            (true, false) => format!("Nelle **giornate da 100 solve o più** vai peggio ({pct}) che in quelle brevi."),
            (false, true) => format!("On **days with 100 or more solves**, you perform better ({pct}) than on shorter days."),
            (false, false) => format!("On **days with 100 or more solves**, you perform worse ({pct}) than on shorter days."),
        };
        push(text, if d > 0.0 { Tone::Good } else { Tone::Bad }, weight(d, count(&long)) * 0.7);
    }
    out
}

// ============================================================================ progressi e previsioni

/// Prossimo traguardo tondo sotto la media: sub-13, sub-30, sub-1:30...
pub fn milestone(mean_ms: f64) -> f64 {
    let step = if mean_ms < 60_000.0 {
        1000.0
    } else if mean_ms < 180_000.0 {
        5000.0
    } else {
        10_000.0
    };
    let x = (mean_ms / step).floor() * step;
    if x >= mean_ms { x - step } else { x }
}

/// "sub-13", "sub-1:30" (senza i decimali a zero).
pub fn sub_label(x: f64, style: &Style<'_>) -> String {
    let text = style.time(x);
    let trimmed = match text.rfind(['.', ',']) {
        Some(i) if text.len() > i + 1 && text[i + 1..].bytes().all(|b| b == b'0') => &text[..i],
        _ => &text,
    };
    format!("sub-{trimmed}")
}

fn finite(vals: &[Val]) -> Vec<f64> {
    vals.iter().filter_map(|v| v.ms()).map(|ms| ms as f64).collect()
}

/// Percentuale dei valori che rispettano `test`.
fn share(vals: &[Val], test: impl Fn(&Val) -> bool) -> f64 {
    vals.iter().filter(|v| test(v)).count() as f64 / vals.len() as f64 * 100.0
}

/// Progressi e previsioni del periodo che comincia in `start`. `now` è l'ora locale di adesso.
pub fn progress_insights<Tz: TimeZone>(
    ed: &EventData,
    kind: Period,
    start: NaiveDate,
    style: &Style<'_>,
    tz: &Tz,
    now: NaiveDateTime,
) -> Vec<Insight> {
    let it = style.it();
    let end = shift_period(kind, start, 1);
    let (s_ts, e_ts) = (midnight_ms(tz, start), midnight_ms(tz, end));
    let m = ed.range(s_ts, e_ts);
    let base = baseline_range(ed, kind, start, tz);
    let mut out = Vec::new();
    let mut push = |text: String, tone: Tone, weight: f64| out.push(Insight { family: Family::Progress, text, tone, weight });
    let in_period = &ed.vals[m.clone()];
    let ok = finite(in_period);
    if ok.len() >= 20 {
        let x = milestone(mean(&ok));
        let under = |v: &Val| v.ms().is_some_and(|ms| (ms as f64) < x);
        let base_vals = &ed.vals[base.clone()];
        if base_vals.len() >= 20 {
            let (now_share, before) = (share(in_period, under), share(base_vals, under));
            if (now_share - before).abs() >= 3.0 {
                let (a, label, b) = (style.plain_pct(now_share), sub_label(x, style), style.plain_pct(before));
                push(
                    if it {
                        format!("Il **{a}** delle solve del periodo è **{label}** (prima era il {b}).")
                    } else {
                        format!("**{a}** of your solves this period are **{label}** (previously {b}).")
                    },
                    if now_share > before { Tone::Good } else { Tone::Bad },
                    (now_share - before).abs(),
                );
            }
        }
    }
    // previsione: pendenza delle medie mensili
    let now_ms = local_ms(tz, now);
    let slope = monthly_slope(&group_stats(ed, Period::Month, style.millis, tz), 6);
    let month_ago = local_ms(tz, now - chrono::Duration::days(30));
    let recent = finite(&ed.vals[ed.range(month_ago, now_ms + 1000)]);
    match slope {
        Some(slope) if slope < 0.0 && recent.len() >= 30 => {
            let current = mean(&recent);
            let x = milestone(current);
            let months = (current - x) / -slope;
            if (0.25..=36.0).contains(&months) {
                let when = match (months < 2.0, it) {
                    (true, true) => format!("circa **{} settimane**", (months * 4.35).round_ties_even()),
                    (true, false) => format!("about **{} weeks**", (months * 4.35).round_ties_even()),
                    (false, true) => format!("circa **{} mesi**", months.round_ties_even()),
                    (false, false) => format!("about **{} months**", months.round_ties_even()),
                };
                let (label, speed) = (sub_label(x, style), style.time(-slope));
                push(
                    if it {
                        format!("A questo ritmo arriverai a una media **{label}** tra {when} (stai migliorando di {speed} al mese).")
                    } else {
                        format!("At this pace, you will average **{label}** in {when} (improving by {speed} per month).")
                    },
                    Tone::Good,
                    6.0,
                );
            }
        }
        Some(slope) if slope > 0.0 && recent.len() >= 30 => {
            let speed = style.time(slope);
            push(
                if it {
                    format!("Negli ultimi mesi la media sale di **{speed} al mese**: prova a cambiare qualcosa nell'allenamento (casi, fasi, ritmo).")
                } else {
                    format!("Your average has risen by **{speed} per month** recently: try adjusting your practice (cases, phases or pace).")
                },
                Tone::Bad,
                5.0,
            );
        }
        _ => {}
    }
    // un anno fa, stesso periodo
    if kind != Period::Day && ok.len() >= 20 {
        let ago_start = start.with_year(start.year() - 1).unwrap_or(start - Days::new(365));
        let ago_end = shift_period(kind, ago_start, 1);
        let ago = finite(&ed.vals[ed.range(midnight_ms(tz, ago_start), midnight_ms(tz, ago_end))]);
        if ago.len() >= 20 {
            let diff = mean(&ago) - mean(&ok);
            let (by, pct) = (style.time(diff.abs()), style.plain_pct(diff / mean(&ago) * 100.0));
            let text = match (it, diff > 0.0) {
                (true, true) => format!("Rispetto a un anno fa sei **più veloce di {by}** ({pct})."),
                (true, false) => format!("Rispetto a un anno fa sei **più lento di {by}** ({pct})."),
                (false, true) => format!("Compared with a year ago, you are **faster by {by}** ({pct})."),
                (false, false) => format!("Compared with a year ago, you are **slower by {by}** ({pct})."),
            };
            push(text, if diff > 0.0 { Tone::Good } else { Tone::Bad }, diff.abs() / mean(&ago) * 100.0);
        }
    }
    // DNF
    if m.len() >= 30 && base.len() >= 30 {
        let is_dnf = |v: &Val| v.is_dnf();
        let (dnf_now, dnf_before) = (share(in_period, is_dnf), share(&ed.vals[base], is_dnf));
        let change = (dnf_now - dnf_before).abs();
        if change >= 2.0 && change >= 0.3 * dnf_now.max(dnf_before) {
            let (a, b) = (style.plain_pct(dnf_now), style.plain_pct(dnf_before));
            let fewer = dnf_now < dnf_before;
            let text = match (it, fewer) {
                (true, true) => format!("I DNF sono scesi al **{a}** (prima {b})."),
                (true, false) => format!("I DNF sono saliti al **{a}** (prima {b})."),
                (false, true) => format!("DNFs have fallen to **{a}** (previously {b})."),
                (false, false) => format!("DNFs have risen to **{a}** (previously {b})."),
            };
            push(text, if fewer { Tone::Good } else { Tone::Bad }, change);
        }
    }
    // periodo migliore di sempre
    if ok.len() >= 30 && kind != Period::Day {
        let rows = group_stats(ed, kind, style.millis, tz);
        let others = rows.iter().filter(|r| r.ok >= 30 && r.ts != s_ts).filter_map(|r| r.mean.ms()).min();
        if others.is_some_and(|best| mean(&ok) < best as f64) {
            let text = match (kind, it) {
                (Period::Week, true) => "È **la tua settimana migliore di sempre** per media.",
                (Period::Month, true) => "È **il tuo mese migliore di sempre** per media.",
                (_, true) => "È **il tuo anno migliore di sempre** per media.",
                (Period::Week, false) => "This is **your best week ever** by mean time.",
                (Period::Month, false) => "This is **your best month ever** by mean time.",
                (_, false) => "This is **your best year ever** by mean time.",
            };
            push(text.to_owned(), Tone::Good, 8.0);
        }
    }
    // da quanto resiste il PB singolo
    let midnight = |d: NaiveDate| d.and_hms_opt(0, 0, 0).expect("mezzanotte");
    if let Some(&last) = pb_indices(&ed.vals).last()
        && midnight(start) <= now
        && now < midnight(end)
    {
        let days = (now_ms as f64 / 1000.0 - ed.dates[last] as f64 / 1000.0) / 86_400.0;
        if days >= 30.0 {
            let (pb, days) = (style.time(ed.vals[last].ms().expect("un record è un tempo") as f64), days.trunc());
            push(
                if it {
                    format!("Il tuo PB singolo ({pb}) resiste da **{days} giorni**: i singoli dipendono anche dalla fortuna, la media dice di più.")
                } else {
                    format!("Your single PB ({pb}) has stood for **{days} days**: singles also depend on luck; averages tell you more.")
                },
                Tone::Neutral,
                2.0,
            );
        }
    }
    out
}

// ============================================================================ casi

/// Media e numero di solve di un caso dell'allenamento.
#[derive(Clone, Debug, PartialEq)]
pub struct CaseMean {
    /// Identificativo del caso.
    pub case: String,
    /// Nome da mostrare.
    pub name: String,
    /// Media in millisecondi; `None` se il caso ha solo DNF.
    pub mean: Option<f64>,
    pub count: usize,
}

/// I casi più lenti e quelli mai fatti. `cases`: i casi con almeno una solve; `selected`: quanti
/// casi sono stati scelti nell'allenamento.
pub fn case_insights(set_name: &str, cases: &[CaseMean], selected: usize, style: &Style<'_>) -> Vec<Insight> {
    let it = style.it();
    let mut out = Vec::new();
    let mut enough: Vec<(&str, f64)> =
        cases.iter().filter(|c| c.count >= 3).filter_map(|c| Some((c.name.as_str(), c.mean.filter(|m| m.is_finite())?))).collect();
    if enough.len() >= 3 {
        let average = enough.iter().map(|&(_, m)| m).sum::<f64>() / enough.len() as f64;
        enough.sort_by(|a, b| b.1.total_cmp(&a.1));
        let listed: Vec<String> = enough.iter().take(3).map(|&(name, m)| format!("**{name}** ({})", style.time(m))).collect();
        let (listed, average) = (listed.join(", "), style.time(average));
        out.push(Insight {
            family: Family::Cases,
            text: if it {
                format!("{set_name}: i casi più lenti sono {listed}, contro una media di {average}. Ripassa questi.")
            } else {
                format!("{set_name}: your slowest cases are {listed}, compared with an average of {average}. Practise these.")
            },
            tone: Tone::Bad,
            weight: 4.0,
        });
    }
    if selected > cases.len() && !cases.is_empty() {
        let missing = selected - cases.len();
        out.push(Insight {
            family: Family::Cases,
            text: if it {
                format!("{set_name}: non hai ancora fatto **{missing}** dei casi scelti.")
            } else {
                format!("{set_name}: you have not attempted **{missing}** of your selected cases yet.")
            },
            tone: Tone::Neutral,
            weight: 1.0,
        });
    }
    out
}

/// Media (DNF esclusi; `None` se sono tutti DNF) e numero di solve di ogni caso
/// dell'allenamento, nell'ordine in cui i casi compaiono. `cases` e `vals`: caso e valore di
/// ogni solve; le solve senza un caso conosciuto non contano.
pub fn case_means(cases: &[String], vals: &[Val], lang: Lang) -> Vec<CaseMean> {
    let mut order: Vec<&'static Case> = Vec::new();
    let mut sums: Vec<(f64, usize, usize)> = Vec::new();
    for (id, v) in cases.iter().zip(vals) {
        let Some(case) = find_case(id) else { continue };
        let at = order.iter().position(|c| std::ptr::eq(*c, case)).unwrap_or_else(|| {
            order.push(case);
            sums.push((0.0, 0, 0));
            order.len() - 1
        });
        let (sum, timed, count) = &mut sums[at];
        *count += 1;
        if let Some(ms) = v.ms() {
            *sum += ms as f64;
            *timed += 1;
        }
    }
    order
        .into_iter()
        .zip(sums)
        .map(|(case, (sum, timed, count))| CaseMean {
            case: case.id.clone(),
            name: case.name_text(lang == Lang::It).to_owned(),
            mean: (timed > 0).then(|| sum / timed as f64),
            count,
        })
        .collect()
}

/// Le frasi sui casi dell'evento, dalle sue sessioni di Algorithm trainer (tutta la sessione,
/// non solo il periodo).
pub fn special_insights(views: &[SessionView], event: &str, style: &Style<'_>) -> Vec<Insight> {
    let mut out = Vec::new();
    for v in views {
        let Some(training) = &v.training else { continue };
        if v.event != event || v.kind != SessionKind::Training || v.cases.is_empty() {
            continue;
        }
        let means = case_means(&v.cases, v.stats.vals(), style.lang);
        let set_name = match CaseSet::from_name(&training.set) {
            Some(set) => set.name(),
            None if style.it() => "Allenamento",
            None => "Training",
        };
        out.extend(case_insights(set_name, &means, training.cases.len(), style));
    }
    out
}

/// Le abitudini (tutto lo storico): quando vai meglio, fatica e riscaldamento.
pub fn habits(ed: &EventData, style: &Style<'_>) -> Vec<Insight> {
    let rel = relative_speed(ed);
    let mut out = when_insights(ed, &rel, style);
    out.extend(fatigue_insights(ed, &rel, style));
    out
}
