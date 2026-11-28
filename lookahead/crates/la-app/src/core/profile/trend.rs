//! Profilo → Andamento: come cambia l'evento nel tempo. Quattro riquadri (ultimi 30 giorni,
//! tendenza degli ultimi 6 mesi, periodo migliore, ultimi 12 mesi), media, mediana e miglior
//! singolo per periodo con la retta di tendenza, tutte le solve in fila, solve per periodo,
//! distribuzione per anno e la tabella di dettaglio.
//!
//! Tutto si può limitare a un intervallo di giorni (le scelte rapide del Confronto o due date):
//! grafici, distribuzione, tabella e periodo migliore guardano solo quei giorni; i riquadri degli
//! ultimi 30 giorni, dei 6 mesi e dei 12 mesi restano contati da adesso.

use std::ops::Range;

use chrono::{Datelike, Days, Duration, Local, NaiveDateTime};
use la_core::Val;
use la_core::analysis::{EventData, GroupRow, Period, day_date, group_stats, hist_bins, key_start, linear_trend, monthly_slope, months_short, period_label};
use la_core::model::Lang;
use la_core::stats::{Kind, pb_indices};
use serde::Serialize;

use super::compare::{RangeSpec, RangeView, range_view, resolve_range};
use super::{Bars, Core, Fmt, HIST_BINS, HistView, Tile, TimePoint, TimeSeriesView, count_ok, local_ms, mean_of, midnight};
use crate::core::{ChartData, CoreResult};

/// Mesi su cui si misura la tendenza del riquadro.
const SLOPE_MONTHS: usize = 6;
/// Anni della distribuzione, e solve valide che servono per mostrarne uno.
const HIST_YEARS: usize = 4;
const HIST_YEAR_MIN: usize = 30;
const DAY_MS: f64 = 86_400_000.0;

/// Una riga del dettaglio: periodo, solve, media, Δ media, mediana, σ, singolo, ao5, ao12,
/// ao100, tempo. `good`: la media è scesa rispetto al periodo prima (niente se non si sa).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TrendRow {
    pub cells: Vec<String>,
    pub good: Option<bool>,
}

/// Un periodo attivo per il grafico della progressione (senza buchi di anni vuoti).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PeriodPoint {
    pub label: String,
    pub short_label: String,
    pub solves: usize,
    pub mean_ms: Option<i64>,
    pub mean_text: String,
    pub median_ms: Option<i64>,
    pub median_text: String,
    pub best_ms: Option<i64>,
    pub best_text: String,
    /// Vero se prima di questo periodo ci sono più di un periodo vuoto.
    pub gap_before: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TrendView {
    pub event: String,
    pub group: &'static str,
    /// I giorni guardati; con `all` dalla prima solve dell'evento a oggi.
    pub range: RangeView,
    /// Quante solve dell'evento vengono prima dell'intervallo: la prima di `chart` è la numero
    /// `first_solve + 1`.
    pub first_solve: usize,
    /// `recent`, `slope`, `best`, `year`.
    pub tiles: Vec<Tile>,
    /// Media (linea e punti), mediana (linea) e miglior singolo (punti) per periodo.
    pub means: Vec<TimeSeriesView>,
    /// La retta di tendenza delle medie, pesata sul numero di solve; niente con meno di 3 periodi.
    pub trend: Option<TimeSeriesView>,
    /// I periodi attivi in fila per il grafico della progressione leggibile.
    pub periods: Vec<PeriodPoint>,
    /// Tutte le solve dell'evento in ordine di data, con le medie calcolate nelle loro sessioni.
    pub chart: ChartData,
    /// Solve per periodo, anche quelli vuoti: l'asse del tempo resta continuo.
    pub counts: Bars,
    /// Distribuzione dei tempi per anno (gli ultimi con abbastanza solve).
    pub hist: Option<HistView>,
    /// Dal periodo più recente.
    pub rows: Vec<TrendRow>,
}

/// Media dei tempi e quanti sono, tra le solve con data in `[from, to)`.
fn window(ed: &la_core::analysis::EventData, from: i64, to: i64) -> Option<(f64, usize)> {
    let vals = &ed.vals[ed.range(from, to)];
    mean_of(vals).map(|mean| (mean, count_ok(vals)))
}

/// Il riquadro "media recente contro il periodo prima": `days` giorni fino ad adesso contro i
/// `days` precedenti.
#[allow(clippy::too_many_arguments)] // i testi delle due lingue
fn recent_tile(f: &Fmt, ed: &la_core::analysis::EventData, key: &'static str, now: NaiveDateTime, days: i64, than: (&str, &str), before: (&str, &str), none: String) -> Tile {
    let at = |back: i64| local_ms(now - Duration::days(back));
    let recent = window(ed, at(days), local_ms(now) + 1000);
    let earlier = window(ed, at(2 * days), at(days));
    let solves = |n: usize| format!("{} {}", f.count(n), f.tr("solve", "solves"));
    match (recent, earlier) {
        (Some((mean, n)), Some((old, _))) => {
            let change = (old - mean) / old * 100.0;
            Tile {
                key,
                value: f.time_f(Some(mean)),
                delta: format!("{} {} {}", f.pct(change), if change >= 0.0 { f.tr("meglio", "better") } else { f.tr("peggio", "worse") }, f.tr(than.0, than.1)),
                good: Some(change >= 0.0),
                sub: format!("{}  \u{b7}  {} {}", solves(n), f.tr(before.0, before.1), f.time_f(Some(old))),
                ..Default::default()
            }
        }
        (Some((mean, n)), None) => Tile { key, value: f.time_f(Some(mean)), sub: solves(n), ..Default::default() },
        (None, _) => Tile { key, value: "-".to_owned(), sub: none, ..Default::default() },
    }
}

/// Le solve di `ed` nel tratto `r`, con le medie già calcolate nelle sessioni intere: la prima
/// ao5 dell'intervallo conta anche le solve di prima, come nel resto delle statistiche.
fn slice(ed: &EventData, r: Range<usize>) -> EventData {
    fn part<T: Clone>(v: &[T], r: &Range<usize>) -> Vec<T> {
        v.get(r.clone()).map_or_else(Vec::new, <[T]>::to_vec)
    }
    EventData {
        event: ed.event.clone(),
        sessions: ed.sessions.clone(),
        dates: part(&ed.dates, &r),
        vals: part(&ed.vals, &r),
        raws: part(&ed.raws, &r),
        pens: part(&ed.pens, &r),
        sess: part(&ed.sess, &r),
        pos: part(&ed.pos, &r),
        avgs: ed.avgs.iter().map(|(k, v)| (*k, part(v, &r))).collect(),
        days: part(&ed.days, &r),
        hours: part(&ed.hours, &r),
        weekdays: part(&ed.weekdays, &r),
    }
}

impl Core {
    /// L'andamento dell'evento, raggruppato per `group` (`day`, `week`, `month`, `year`), su
    /// tutto lo storico.
    pub fn profile_trend(&self, event: &str, group: &str) -> TrendView {
        self.profile_trend_at(event, group, Local::now().naive_local())
    }

    pub fn profile_trend_at(&self, event: &str, group: &str, now: NaiveDateTime) -> TrendView {
        let all = RangeSpec { preset: "all".to_owned(), ..Default::default() };
        self.profile_trend_in_at(event, group, &all, now).expect("tutto lo storico si risolve sempre")
    }

    /// L'andamento nei giorni di `range` (le scelte del Confronto tranne `prev`; `all` o vuoto =
    /// tutto lo storico). Errore solo con date di `custom` che non si leggono.
    pub fn profile_trend_in(&self, event: &str, group: &str, range: &RangeSpec) -> CoreResult<TrendView> {
        self.profile_trend_in_at(event, group, range, Local::now().naive_local())
    }

    pub fn profile_trend_in_at(&self, event: &str, group: &str, range: &RangeSpec, now: NaiveDateTime) -> CoreResult<TrendView> {
        let f = self.fmt();
        let it = f.lang == Lang::It;
        let data = self.collected();
        let kind = Period::from_name(group).unwrap_or(Period::Month);
        let today = now.date();
        let full = self.pick_event(&data, event);
        let f = match full {
            Some(ed) => f.for_event(&ed.event),
            None => f,
        };
        let first_day = full.and_then(|ed| ed.days.first()).map_or(today, |&d| day_date(d));
        let whole = range.preset.is_empty() || range.preset == "all";
        let spec = if whole { RangeSpec { preset: "all".to_owned(), ..Default::default() } } else { range.clone() };
        let days = resolve_range(&spec, None, today, first_day).ok_or_else(|| f.tr("Data non valida", "Invalid date").to_owned())?;
        let range_v = range_view(&f, &spec, days);
        let Some(full) = full else {
            return Ok(TrendView {
                event: String::new(),
                group: kind.as_str(),
                range: range_v,
                first_solve: 0,
                tiles: Vec::new(),
                means: Vec::new(),
                trend: None,
                periods: Vec::new(),
                chart: ChartData { single: Vec::new(), averages: Vec::new(), dnf: Vec::new(), pb: Vec::new(), dates: Vec::new() },
                counts: Bars::default(),
                hist: None,
                rows: Vec::new(),
            });
        };
        // tutto lo storico non si taglia: restano anche le solve con una data dopo oggi
        let span = if whole { 0..full.n() } else { full.range(midnight(days.0), midnight(days.1 + Days::new(1))) };
        let piece = (!whole).then(|| slice(full, span.clone()));
        let ed = piece.as_ref().unwrap_or(full);
        let rows = group_stats(ed, kind, f.millis, &Local);
        let name = |row: &GroupRow| period_label(kind, row.start, f.lang);

        // -- riquadri (ultimi 30 giorni, 6 mesi, 12 mesi: da adesso, su tutto lo storico)
        let last_solve = full.dates.iter().copied().max().map(|d| f.date(d, false)).unwrap_or_default();
        let recent = recent_tile(
            &f,
            full,
            "recent",
            now,
            30,
            ("dei 30 giorni prima", "than the previous 30 days"),
            ("prima", "before"),
            format!("{} {last_solve}", f.tr("ultima solve il", "last solve on")),
        );
        let year = recent_tile(
            &f,
            full,
            "year",
            now,
            365,
            ("dell'anno prima", "than the previous year"),
            ("anno prima", "previous year"),
            f.tr("nessuna solve negli ultimi 12 mesi", "no solves in the last 12 months").to_owned(),
        );
        let monthly = if kind == Period::Month && whole { rows.clone() } else { group_stats(full, Period::Month, f.millis, &Local) };
        let slope = match monthly_slope(&monthly, SLOPE_MONTHS) {
            Some(slope) => Tile {
                key: "slope",
                value: format!("{} {}", f.signed_time(slope), f.tr("al mese", "per month")),
                delta: if slope < 0.0 { f.tr("stai migliorando", "you are improving") } else { f.tr("stai rallentando", "you are slowing down") }.to_owned(),
                good: Some(slope < 0.0),
                sub: f
                    .tr("regressione sulle medie mensili (almeno 10 solve al mese)", "regression on monthly means (at least 10 solves per month)")
                    .to_owned(),
                ..Default::default()
            },
            None => Tile {
                key: "slope",
                value: "-".to_owned(),
                sub: f.tr("servono almeno 3 mesi con 10 solve", "at least 3 months with 10 solves needed").to_owned(),
                ..Default::default()
            },
        };
        let enough = match kind {
            Period::Day => 5,
            Period::Week => 15,
            _ => 30,
        };
        // il primo, a parità di media (solo tra i periodi dell'intervallo)
        let best = match rows.iter().filter(|r| r.ok >= enough).min_by_key(|r| r.mean) {
            Some(row) => Tile {
                key: "best",
                value: f.time(row.mean),
                delta: name(row),
                sub: if it { format!("media su {} solve", f.count(row.n)) } else { format!("mean of {} solves", f.count(row.n)) },
                ..Default::default()
            },
            None => Tile { key: "best", value: "-".to_owned(), sub: f.tr("pochi dati per periodo", "not enough data per period").to_owned(), ..Default::default() },
        };

        // -- media, mediana e miglior singolo per periodo (la linea si interrompe dove mancano periodi)
        let gap = (match kind {
            Period::Day => 1.5,
            Period::Week => 11.0,
            Period::Month => 45.0,
            Period::Year => 550.0,
        } * DAY_MS) as i64;
        let point = |row: &GroupRow, v: Option<i64>, text: String, note: String| TimePoint { t: row.mid as i64, v, text, note };
        let means = vec![
            TimeSeriesView {
                label: f.tr("media", "mean").to_owned(),
                color: "accent",
                style: "line+dots",
                gap,
                points: rows.iter().map(|r| point(r, r.mean.ms(), f.time(r.mean), format!("{} solve  \u{b7}  {}", f.count(r.n), name(r)))).collect(),
            },
            TimeSeriesView {
                label: f.tr("mediana", "median").to_owned(),
                color: "ao50",
                style: "line",
                gap,
                points: rows.iter().map(|r| point(r, r.median.map(|m| m as i64), f.time_f(r.median), name(r))).collect(),
            },
            TimeSeriesView {
                label: f.tr("miglior singolo", "best single").to_owned(),
                color: "pb",
                style: "dots",
                gap: 0,
                points: rows.iter().map(|r| point(r, r.best.ms(), f.time(r.best), name(r))).collect(),
            },
        ];
        // pesi: radice del numero di solve (una media su tante solve è più affidabile)
        let xs: Vec<f64> = rows.iter().map(|r| r.mid).collect();
        let ys: Vec<f64> = rows.iter().map(|r| r.mean.ms().map_or(f64::NAN, |ms| ms as f64)).collect();
        let weights: Vec<f64> = rows.iter().map(|r| (r.ok.max(1) as f64).sqrt()).collect();
        let trend = linear_trend(&xs, &ys, Some(&weights), 3).map(|(slope, intercept)| {
            let (span, unit) = match kind {
                Period::Day => (DAY_MS, f.tr("al giorno", "per day")),
                Period::Week => (7.0 * DAY_MS, f.tr("a settimana", "per week")),
                Period::Month => (30.44 * DAY_MS, f.tr("al mese", "per month")),
                Period::Year => (365.25 * DAY_MS, f.tr("all'anno", "per year")),
            };
            let valid = xs.iter().zip(&ys).filter(|(_, y)| y.is_finite()).map(|(x, _)| *x);
            let (first, last) = valid.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)));
            let note = f.tr("retta della media, pesata sul numero di solve", "line of the mean, weighted by solve count");
            TimeSeriesView {
                label: format!("{} {} {unit}", f.tr("tendenza", "trend"), f.signed_time(slope * span)),
                color: "trend",
                style: "dash",
                gap: 0,
                points: [first, last]
                    .iter()
                    .map(|&x| {
                        let y = intercept + slope * x;
                        TimePoint { t: x as i64, v: Some(y.round() as i64), text: f.time_f(Some(y)), note: note.to_owned() }
                    })
                    .collect(),
            }
        });

        // -- tutte le solve in fila; i record sono quelli veri, non i migliori dell'intervallo
        let numbers = |series: &[Val]| -> Vec<Option<i64>> { series.iter().map(|v| v.ms()).collect() };
        let chart = ChartData {
            single: numbers(&ed.vals),
            averages: [Kind::Ao(5), Kind::Ao(12), Kind::Ao(50), Kind::Ao(100)].iter().map(|&k| (k.to_string(), numbers(ed.series(k)))).filter(|(_, v)| !v.is_empty()).collect(),
            dnf: ed.vals.iter().enumerate().filter(|(_, v)| v.is_dnf()).map(|(i, _)| i).collect(),
            pb: pb_indices(&full.vals).into_iter().filter(|i| span.contains(i)).map(|i| i - span.start).collect(),
            dates: ed.dates.clone(),
        };

        // -- solve per periodo
        let mut counts = Bars::default();
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            let step = if kind == Period::Week { 7 } else { 1 };
            let mut at = 0;
            let mut key = first.key;
            while key <= last.key {
                let start = key_start(kind, key);
                let row = rows.get(at).filter(|r| r.key == key);
                if row.is_some() {
                    at += 1;
                }
                counts.titles.push(period_label(kind, start, f.lang));
                counts.labels.push(match kind {
                    Period::Year => start.year().to_string(),
                    Period::Month => format!("{} {:02}", months_short(f.lang)[start.month0() as usize], start.year().rem_euclid(100)),
                    _ => format!("{}/{}", start.day(), start.month()),
                });
                counts.values.push(Some(row.map_or(0, |r| r.n) as f64));
                counts.texts.push(f.count(row.map_or(0, |r| r.n)));
                counts.extra.push(match row {
                    Some(row) => format!("{} {}", f.tr("media", "mean"), f.time(row.mean)),
                    None => f.tr("nessuna solve", "no solves").to_owned(),
                });
                key += step;
            }
        }

        // -- distribuzione per anno
        let (first_year, last_year) = (ed.days.first().map(|&d| day_date(d).year()), ed.days.last().map(|&d| day_date(d).year()));
        let mut years: Vec<(String, &[Val])> = Vec::new();
        if let (Some(first), Some(last)) = (first_year, last_year) {
            for year in first..=last {
                let jan = |y: i32| midnight(chrono::NaiveDate::from_ymd_opt(y, 1, 1).expect("primo gennaio"));
                let vals = &ed.vals[ed.range(jan(year), jan(year + 1))];
                if count_ok(vals) >= HIST_YEAR_MIN {
                    years.push((year.to_string(), vals));
                }
            }
        }
        let years = &years[years.len().saturating_sub(HIST_YEARS)..];
        let hist = (!years.is_empty()).then(|| {
            let arrays: Vec<&[Val]> = years.iter().map(|(_, v)| *v).collect();
            let edges = hist_bins(&arrays, HIST_BINS);
            let colors = ["muted", "ao100", "ao50", "accent"];
            let groups: Vec<(String, &'static str, &[Val])> =
                years.iter().zip(&colors[colors.len() - years.len()..]).map(|((year, vals), &color)| (year.clone(), color, *vals)).collect();
            f.hist(&edges, &groups, Vec::new(), false)
        });

        // -- tabella: Δ media rispetto all'ultimo periodo con una media
        let mut table = Vec::with_capacity(rows.len());
        let mut previous: Option<i64> = None;
        for row in &rows {
            let delta = row.mean.ms().zip(previous).map(|(mean, prev)| (mean - prev) as f64);
            if let Some(mean) = row.mean.ms() {
                previous = Some(mean);
            }
            let best_avg = |kind: Kind| f.time(row.best_avgs.iter().find(|(k, _)| *k == kind).map_or(Val::NONE, |(_, v)| *v));
            table.push(TrendRow {
                cells: vec![
                    name(row),
                    f.count(row.n),
                    f.time(row.mean),
                    delta.map_or_else(|| "-".to_owned(), |d| f.signed_time(d)),
                    f.time_f(row.median),
                    f.time_f(row.sd),
                    f.time(row.best),
                    best_avg(Kind::Ao(5)),
                    best_avg(Kind::Ao(12)),
                    best_avg(Kind::Ao(100)),
                    f.span(row.time),
                ],
                good: delta.map(|d| d < 0.0),
            });
        }
        table.reverse();

        let step_key: i64 = if kind == Period::Week { 7 } else { 1 };
        let mut prev_key: Option<i64> = None;
        let periods: Vec<PeriodPoint> = rows
            .iter()
            .map(|r| {
                let gap_before = prev_key.is_some_and(|pk| r.key - pk > step_key * 2);
                prev_key = Some(r.key);
                let short_label = match kind {
                    Period::Year => r.start.year().to_string(),
                    Period::Month => format!("{} {:02}", months_short(f.lang)[r.start.month0() as usize], r.start.year().rem_euclid(100)),
                    _ => format!("{}/{}", r.start.day(), r.start.month()),
                };
                let mut lab = name(r);
                if let Some(first) = lab.chars().next() {
                    lab = first.to_uppercase().chain(lab.chars().skip(1)).collect();
                }
                PeriodPoint {
                    label: lab,
                    short_label,
                    solves: r.n,
                    mean_ms: r.mean.ms(),
                    mean_text: f.time(r.mean),
                    median_ms: r.median.map(|m| m as i64),
                    median_text: f.time_f(r.median),
                    best_ms: r.best.ms(),
                    best_text: f.time(r.best),
                    gap_before,
                }
            })
            .collect();

        Ok(TrendView {
            event: full.event.clone(),
            group: kind.as_str(),
            range: range_v,
            first_solve: span.start,
            tiles: vec![recent, slope, best, year],
            means,
            trend,
            periods,
            chart,
            counts,
            hist,
            rows: table,
        })
    }
}
