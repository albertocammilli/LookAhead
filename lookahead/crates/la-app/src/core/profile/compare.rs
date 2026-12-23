//! Profilo → Confronto: due intervalli di giorni dello stesso evento, fianco a fianco. Le scelte
//! rapide (ultimi 7 giorni, mese scorso, "il periodo prima di A"...) si risolvono qui, con
//! "oggi" come parametro; poi sei riquadri, la tabella completa con la differenza e la
//! distribuzione dei due periodi.

use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime};
use la_core::Val;
use la_core::analysis::{BEST_AVG_KINDS, Describe, EventData, best_avgs, day_date, describe, hist_bins, subx_thresholds};
use la_core::calendar::local_date;
use la_core::events;
use la_core::model::{Lang, Session};
use la_core::stats::Kind;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Core, Fmt, HIST_BINS, HistView, Tile, midnight, parse_day};
use crate::core::{CompareChoice, CoreResult};

/// Un intervallo chiesto: una scelta rapida, oppure `custom` con i due giorni (`AAAA-MM-GG`).
/// Scelte: `last7`, `last30`, `last90`, `week`, `prevweek`, `month`, `prevmonth`, `year`,
/// `prevyear`, `all`, `custom` e, solo per B, `prev` (il periodo prima di A, della stessa durata).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RangeSpec {
    pub preset: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
}

/// Un intervallo risolto: estremi compresi.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RangeView {
    pub preset: String,
    pub from: String,
    pub to: String,
    /// "1 nov 2026 – 16 nov 2026".
    pub label: String,
}

/// Una riga della tabella: `good` colora la differenza (verde se A è meglio di B).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CompareRow {
    pub label: String,
    pub a: String,
    pub b: String,
    pub diff: String,
    pub good: Option<bool>,
}

/// Una soglia sub-X con le percentuali numeriche per le barre visive del confronto.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SubXCompare {
    pub label: String,
    pub a_pct: f32,
    pub b_pct: f32,
    pub a_text: String,
    pub b_text: String,
    pub diff: String,
    pub good: Option<bool>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CompareView {
    pub event: String,
    pub a: RangeView,
    pub b: RangeView,
    /// Quante solve in A e in B.
    pub n: (usize, usize),
    /// Vuoto, oppure in quale periodo non ci sono solve.
    pub empty: String,
    /// `mean`, `median`, `best`, `ao5`, `ao12`, `sd`: il valore di A, la differenza e quello di B.
    pub tiles: Vec<Tile>,
    pub rows: Vec<CompareRow>,
    pub subx: Vec<SubXCompare>,
    pub hist: HistView,
}

/// Intervallo di giorni (compresi) di una scelta rapida; `first` è il giorno della prima solve.
pub(crate) fn preset_range(key: &str, today: NaiveDate, first: NaiveDate) -> (NaiveDate, NaiveDate) {
    let back = |n: u64| today - Days::new(n);
    let ymd = |y: i32, m: u32, d: u32| NaiveDate::from_ymd_opt(y, m, d).expect("data valida");
    if let Some(n) = key.strip_prefix("last").and_then(|n| n.parse::<u64>().ok()).filter(|&n| n > 0) {
        return (back(n - 1), today);
    }
    let monday = back(u64::from(today.weekday().num_days_from_monday()));
    let month = ymd(today.year(), today.month(), 1);
    let year = ymd(today.year(), 1, 1);
    match key {
        "week" => (monday, today),
        "prevweek" => (monday - Days::new(7), monday - Days::new(1)),
        "month" => (month, today),
        "prevmonth" => {
            let end = month - Days::new(1);
            (ymd(end.year(), end.month(), 1), end)
        }
        "year" => (year, today),
        "prevyear" => (ymd(today.year() - 1, 1, 1), year - Days::new(1)),
        _ => (first.min(today), today),
    }
}

/// I giorni (compresi) di un intervallo chiesto; `reference` è A quando si risolve B (`prev`).
/// Niente se le date di `custom` non si leggono.
pub(crate) fn resolve_range(spec: &RangeSpec, reference: Option<(NaiveDate, NaiveDate)>, today: NaiveDate, first: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    Some(match (spec.preset.as_str(), reference) {
        ("custom", _) => {
            let (from, to) = (parse_day(&spec.from)?, parse_day(&spec.to)?);
            (from.min(to), from.max(to))
        }
        ("prev", Some((from, to))) => {
            let length = (to - from).num_days() as u64 + 1;
            (from - Days::new(length), from - Days::new(1))
        }
        (preset, _) => preset_range(preset, today, first),
    })
}

/// Un intervallo risolto, con la scritta "1 nov 2026 – 16 nov 2026".
pub(crate) fn range_view(f: &Fmt, spec: &RangeSpec, (from, to): (NaiveDate, NaiveDate)) -> RangeView {
    RangeView { preset: spec.preset.clone(), from: from.to_string(), to: to.to_string(), label: format!("{} \u{2013} {}", f.short_day(from), f.short_day(to)) }
}

/// Le statistiche di un intervallo: quelle descrittive, le medie migliori (calcolate dentro
/// ogni sessione, mai a cavallo di due) e i giorni con almeno una solve.
struct Side<'a> {
    vals: &'a [Val],
    d: Describe,
    best: Vec<(Kind, Val)>,
    days: usize,
    /// I tempi in ordine crescente.
    ok: Vec<f64>,
}

fn side(ed: &EventData, from: NaiveDate, to: NaiveDate, millis: bool) -> Side<'_> {
    let range = ed.range(midnight(from), midnight(to + Days::new(1)));
    let vals = &ed.vals[range.clone()];
    let mut days = ed.days[range.clone()].to_vec();
    days.dedup(); // le solve sono in ordine di data
    let mut ok: Vec<f64> = vals.iter().filter_map(|v| v.ms()).map(|ms| ms as f64).collect();
    ok.sort_by(f64::total_cmp);
    Side {
        vals,
        d: describe(vals, millis, Some(&ed.raws[range.clone()]), Some(&ed.pens[range.clone()]), Some(&ed.dates[range.clone()]), false),
        best: best_avgs(ed, range, &BEST_AVG_KINDS),
        days: days.len(),
        ok,
    }
}

impl Side<'_> {
    fn best_avg(&self, kind: Kind) -> Val {
        self.best.iter().find(|(k, _)| *k == kind).map_or(Val::NONE, |(_, v)| *v)
    }
}

/// "sub-12", "sub-12,5", "sub-1:30.00": i secondi senza zeri in coda sotto il minuto.
fn sub_label(f: &Fmt, x: f64) -> String {
    if f.scoring == la_core::events::EventScoring::Time && x >= 60_000.0 {
        return format!("sub-{}", f.time_f(Some(x)));
    }
    let text = format!("{:.3}", x / 1000.0);
    format!("sub-{}", text.trim_end_matches('0').trim_end_matches('.').replace('.', &f.sep))
}

fn session_side(session: &Session, millis: bool) -> Side<'_> {
    let stats = session.stats();
    let vals = stats.vals();
    let mut days: Vec<i32> = stats.dates().iter().map(|&d| local_date(&Local, d).num_days_from_ce()).collect();
    days.sort_unstable();
    days.dedup();
    let mut ok: Vec<f64> = vals.iter().filter_map(|v| v.ms()).map(|ms| ms as f64).collect();
    ok.sort_by(f64::total_cmp);
    let best = BEST_AVG_KINDS
        .iter()
        .map(|&kind| {
            let v = stats.series_or_compute(kind).iter().filter(|v| v.is_time()).min().copied().unwrap_or(Val::NONE);
            (kind, v)
        })
        .collect();
    Side {
        vals,
        d: describe(vals, millis, Some(stats.raws()), Some(stats.pens()), Some(stats.dates()), false),
        best,
        days: days.len(),
        ok,
    }
}

/// Costruisce la vista di confronto da due lati già calcolati (periodi o sessioni).
fn build_compare(event: String, f: &Fmt, sa: &Side<'_>, sb: &Side<'_>, view_a: RangeView, view_b: RangeView, empty: String) -> CompareView {
    // differenza tra due tempi: "−0.35  (3% meglio)"; niente se uno dei due manca
    let delta = |a: Option<f64>, b: Option<f64>| -> (String, Option<bool>) {
        match (a, b) {
            (Some(a), Some(b)) if b != 0.0 => {
                let change = (b - a) / b * 100.0;
                let word = if change >= 0.0 { f.tr("meglio", "better") } else { f.tr("peggio", "worse") };
                (format!("{}{}  ({} {word})", if a < b { "\u{2212}" } else { "+" }, f.time_f(Some((a - b).abs())), f.pct(change)), Some(change >= 0.0))
            }
            _ => (String::new(), None),
        }
    };
    let num = |v: Val| v.ms().map(|ms| ms as f64);
    // nome, valore di A e di B già scritti e come numeri
    type Measure = (&'static str, String, String, Option<f64>, Option<f64>);
    let val = |key: &'static str, a: Val, b: Val| -> Measure { (key, f.time(a), f.time(b), num(a), num(b)) };
    let float = |key: &'static str, a: Option<f64>, b: Option<f64>| -> Measure { (key, f.time_f(a), f.time_f(b), a, b) };
    let measures: Vec<Measure> = vec![
        val("best", sa.d.best, sb.d.best),
        val("worst", sa.d.worst, sb.d.worst),
        val("mean", sa.d.mean, sb.d.mean),
        val("avg", sa.d.avg, sb.d.avg),
        val("median", sa.d.median, sb.d.median),
        float("sd", sa.d.sd, sb.d.sd),
        float("q1", sa.d.q1, sb.d.q1),
        float("q3", sa.d.q3, sb.d.q3),
        val("ao5", sa.best_avg(Kind::Ao(5)), sb.best_avg(Kind::Ao(5))),
        val("ao12", sa.best_avg(Kind::Ao(12)), sb.best_avg(Kind::Ao(12))),
        val("ao100", sa.best_avg(Kind::Ao(100)), sb.best_avg(Kind::Ao(100))),
    ];
    let tiles = ["mean", "median", "best", "ao5", "ao12", "sd"]
        .iter()
        .filter_map(|key| measures.iter().find(|m| m.0 == *key))
        .map(|(key, a, b, na, nb)| {
            let (text, good) = delta(*na, *nb);
            Tile { key, value: a.clone(), delta: text, good, sub: format!("B: {b}"), ..Default::default() }
        })
        .collect();

    let plain = |label: &str, a: String, b: String| CompareRow { label: label.to_owned(), a, b, diff: String::new(), good: None };
    let dnf = |s: &Side<'_>| format!("{} ({})", s.d.dnf, s.d.success.map_or_else(|| "-".to_owned(), |ok| f.pct(100.0 - ok)));
    let pct = |v: Option<f64>| v.map_or_else(|| "-".to_owned(), |v| f.pct(v));
    let mut rows = vec![
        plain("Solve", f.count(sa.d.n), f.count(sb.d.n)),
        plain(f.tr("Giorni attivi", "Active days"), sa.days.to_string(), sb.days.to_string()),
        plain("DNF", dnf(sa), dnf(sb)),
        plain("+2", sa.d.plus2.to_string(), sb.d.plus2.to_string()),
    ];
    for (key, a, b, na, nb) in &measures {
        let label = match *key {
            "best" => f.tr("Miglior singolo", "Best single"),
            "worst" => f.tr("Peggior singolo", "Worst single"),
            "mean" => f.tr("Media", "Mean"),
            "avg" => f.tr("Media con esclusione 5%", "5% trimmed average"),
            "median" => f.tr("Mediana", "Median"),
            "sd" => f.tr("Deviazione standard", "Standard deviation"),
            "q1" => f.tr("1° quartile", "1st quartile"),
            "q3" => f.tr("3° quartile", "3rd quartile"),
            "ao5" => f.tr("Miglior ao5", "Best ao5"),
            "ao12" => f.tr("Miglior ao12", "Best ao12"),
            _ => f.tr("Miglior ao100", "Best ao100"),
        };
        let (diff, good) = delta(*na, *nb);
        rows.push(CompareRow { label: label.to_owned(), a: a.clone(), b: b.clone(), diff, good });
    }
    rows.push(plain(f.tr("Coeff. di variazione", "Coefficient of variation"), pct(sa.d.cv), pct(sb.d.cv)));
    rows.push(plain(f.tr("Costanza (±10% mediana)", "Consistency (±10% of median)"), pct(sa.d.consistency), pct(sb.d.consistency)));
    rows.push(plain(f.tr("Tempo di risoluzione", "Solving time"), f.span(sa.d.total_time.unwrap_or(0)), f.span(sb.d.total_time.unwrap_or(0))));
    // sub-X: le stesse soglie per i due lati, dalla distribuzione di tutti e due insieme
    let mut both: Vec<f64> = sa.ok.iter().chain(&sb.ok).copied().collect();
    both.sort_by(f64::total_cmp);
    let mut subx = Vec::new();
    for x in subx_thresholds(&both, 6) {
        let share = |ok: &[f64]| (!ok.is_empty()).then(|| ok.partition_point(|&v| v < x) as f64 / ok.len() as f64 * 100.0);
        let (fa, fb) = (share(&sa.ok), share(&sb.ok));
        let (diff, good) = match fa.zip(fb) {
            Some((fa, fb)) => {
                (format!("{}{} {}", if fa >= fb { "+" } else { "\u{2212}" }, f.pct_plain((fa - fb).abs()), f.tr("punti", "points")), Some(fa >= fb))
            }
            None => (String::new(), None),
        };
        let label = sub_label(f, x);
        let (a_text, b_text) = (pct(fa), pct(fb));
        subx.push(SubXCompare {
            label: label.clone(),
            a_pct: fa.unwrap_or(0.0) as f32 / 100.0,
            b_pct: fb.unwrap_or(0.0) as f32 / 100.0,
            a_text: a_text.clone(),
            b_text: b_text.clone(),
            diff: diff.clone(),
            good,
        });
        rows.push(CompareRow { label, a: a_text, b: b_text, diff, good });
    }

    let edges = hist_bins(&[sa.vals, sb.vals], HIST_BINS);
    let groups = [(format!("A \u{b7} {}", view_a.label), "accent", sa.vals), (format!("B \u{b7} {}", view_b.label), "ao100", sb.vals)];
    let mut markers = Vec::new();
    if let Some(m) = sa.d.mean.ms() {
        markers.push(("A".to_owned(), m as f64, f.time(sa.d.mean)));
    }
    if let Some(m) = sb.d.mean.ms() {
        markers.push(("B".to_owned(), m as f64, f.time(sb.d.mean)));
    }
    let hist = f.hist(&edges, &groups, markers, false);

    CompareView { event, a: view_a, b: view_b, n: (sa.d.n, sb.d.n), empty, tiles, rows, subx, hist }
}

impl Core {
    /// Le sessioni normali di un evento che si possono confrontare, nell'ordine dell'elenco.
    pub fn compare_sessions_list(&self, event: &str) -> Vec<CompareChoice> {
        self.sessions
            .all()
            .iter()
            .filter(|s| s.is_normal() && s.event == event)
            .map(|s| CompareChoice { id: s.id.to_string(), name: s.name.clone(), event: s.event.clone(), solves: s.solves().len(), used: s.used })
            .collect()
    }

    /// Confronto tra due sessioni dello stesso evento, fianco a fianco.
    pub fn profile_compare_sessions(&self, event: &str, a_id: &str, b_id: &str) -> CoreResult<CompareView> {
        let f = self.fmt();
        let it = f.lang == Lang::It;
        let event_id = if event.is_empty() { self.session().event.as_str() } else { event };
        let f = if event_id.is_empty() { f } else { f.for_event(event_id) };
        let pool: Vec<&Session> = self.sessions.all().iter().filter(|s| s.is_normal() && s.event == event_id).collect();
        let by_id = |id: &str| Uuid::parse_str(id).ok().and_then(|u| pool.iter().copied().find(|s| s.id == u));
        let open = self.session();
        let sess_a = by_id(a_id)
            .or_else(|| pool.iter().copied().find(|s| s.id == open.id))
            .or_else(|| pool.first().copied());
        let sess_b = by_id(b_id)
            .or_else(|| {
                pool.iter()
                    .copied()
                    .filter(|s| sess_a.is_none_or(|a| s.id != a.id))
                    .max_by_key(|s| (!s.solves().is_empty(), s.used))
            })
            .or(sess_a);
        let empty_side = || Side {
            vals: &[],
            d: describe(&[], f.millis, None, None, None, false),
            best: Vec::new(),
            days: 0,
            ok: Vec::new(),
        };
        let sa = sess_a.map_or_else(empty_side, |s| session_side(s, f.millis));
        let sb = sess_b.map_or_else(empty_side, |s| session_side(s, f.millis));
        let view_of = |s: Option<&Session>| match s {
            Some(s) => RangeView { preset: s.id.to_string(), from: String::new(), to: String::new(), label: s.name.clone() },
            None => RangeView { preset: String::new(), from: String::new(), to: String::new(), label: "-".to_owned() },
        };
        let (view_a, view_b) = (view_of(sess_a), view_of(sess_b));
        let event_name = if event_id.is_empty() { "" } else { events::get_event(event_id).name };
        let empty = if pool.len() < 2 {
            if it {
                format!("Servono almeno due sessioni di {event_name} per confrontarle.")
            } else {
                format!("At least two {event_name} sessions are needed to compare.")
            }
        } else {
            let missing: Vec<&str> = [("A", sa.d.n), ("B", sb.d.n)].iter().filter(|(_, n)| *n == 0).map(|(side, _)| *side).collect();
            if missing.is_empty() {
                String::new()
            } else if it {
                format!("Nessuna solve nella sessione {}: scegli un'altra sessione.", missing.join(" e nella sessione "))
            } else {
                format!("No solves in session {}: choose another session.", missing.join(" and session "))
            }
        };
        Ok(build_compare(event_id.to_owned(), &f, &sa, &sb, view_a, view_b, empty))
    }

    /// Confronto tra due intervalli dello stesso evento, adesso.
    pub fn profile_compare(&self, event: &str, a: &RangeSpec, b: &RangeSpec) -> CoreResult<CompareView> {
        self.profile_compare_at(event, a, b, Local::now().naive_local())
    }

    pub fn profile_compare_at(&self, event: &str, a: &RangeSpec, b: &RangeSpec, now: NaiveDateTime) -> CoreResult<CompareView> {
        let f = self.fmt();
        let it = f.lang == Lang::It;
        let data = self.collected();
        let today = now.date();
        let first = data.all.days.iter().copied().min().map_or(today, day_date);
        let bad_date = || f.tr("Data non valida", "Invalid date").to_owned();
        let range_a = resolve_range(a, None, today, first).ok_or_else(bad_date)?;
        let range_b = resolve_range(b, Some(range_a), today, first).ok_or_else(bad_date)?;
        let (view_a, view_b) = (range_view(&f, a, range_a), range_view(&f, b, range_b));

        let none = EventData::default();
        let ed = self.pick_event(&data, event).unwrap_or(&none);
        let f = if ed.event.is_empty() { f } else { f.for_event(&ed.event) };
        let (sa, sb) = (side(ed, range_a.0, range_a.1, f.millis), side(ed, range_b.0, range_b.1, f.millis));
        let name = if ed.event.is_empty() { "" } else { events::get_event(&ed.event).name };
        let missing: Vec<&str> = [("A", sa.d.n), ("B", sb.d.n)].iter().filter(|(_, n)| *n == 0).map(|(side, _)| *side).collect();
        let empty = if missing.is_empty() {
            String::new()
        } else if it {
            format!("Nessuna solve di {name} nel periodo {}: scegli altre date.", missing.join(" e nel periodo "))
        } else {
            format!("No {name} solves in period {}: choose different dates.", missing.join(" and period "))
        };

        Ok(build_compare(ed.event.clone(), &f, &sa, &sb, view_a, view_b, empty))
    }
}
