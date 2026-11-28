//! Il grafico grande: confronto tra sessioni, statistiche dell'intervallo visibile e
//! distribuzione dei tempi. I conti sono di `la-core::analysis`; qui si scelgono le solve e si
//! scrivono i testi.
//!
//! Le sessioni si confrontano per posizione, come nell'app Python: nel grafico stanno una
//! sopra l'altra sullo stesso asse (solve 1, 2, 3...), e l'intervallo visibile `[from, to]`
//! (posizioni da 0, estremi compresi) taglia allo stesso modo tutte le sessioni. Di una
//! sessione più corta dell'intervallo conta la parte che c'è.

use std::ops::Range;

use chrono::{Datelike, Local};
use la_core::analysis::{Describe, describe, hist_bins, histogram, months_short};
use la_core::events::EventScoring;
use la_core::insights;
use la_core::model::{Lang, Session};
use la_core::stats::{Kind, pb_indices};
use la_core::timefmt::{format_pct, format_span, format_value_for};
use la_core::{Ms, Val};
use serde::Serialize;
use uuid::Uuid;

use super::{ChartData, Core};

/// Classi dell'istogramma, più o meno (come nell'app Python).
const HIST_BINS: usize = 26;

/// I numeri del grafico di una sessione messa a confronto.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ChartSeries {
    pub id: String,
    pub name: String,
    pub event: String,
    pub data: ChartData,
}

/// Una colonna della tabella delle statistiche: una sessione.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StatsColumn {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StatsRow {
    pub label: String,
    /// Titolo di un gruppo di righe ("Tempi", "Medie migliori"...): non ha valori.
    pub head: bool,
    /// Riga da mettere in evidenza (i valori migliori).
    pub strong: bool,
    /// Un testo per colonna; `-` dove la sessione non ha solve nell'intervallo.
    pub cells: Vec<String>,
}

/// Le statistiche dell'intervallo visibile, una colonna per sessione, già scritte.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ChartStats {
    /// "Statistiche di tutta la sessione" oppure "Statistiche dell'intervallo visibile".
    pub title: String,
    /// "Solve 1–120 di 340  (tutte)".
    pub range: String,
    /// L'intervallo copre tutte le solve.
    pub whole: bool,
    /// La sessione aperta per prima, poi quelle a confronto.
    pub columns: Vec<StatsColumn>,
    pub rows: Vec<StatsRow>,
}

/// La distribuzione di una sessione.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HistSeries {
    pub id: String,
    pub name: String,
    /// Solve per classe; quelle fuori scala stanno nella prima o nell'ultima.
    pub counts: Vec<u64>,
    /// Le stesse in percentuale delle solve con un tempo (per confrontare sessioni di
    /// lunghezza diversa).
    pub shares: Vec<f64>,
    /// Solve con un tempo nell'intervallo, e DNF (che non stanno in nessuna classe).
    pub n: usize,
    pub dnf: usize,
}

/// Una linea verticale sull'istogramma: media e mediana della sessione aperta.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HistMarker {
    /// `mean` o `median`.
    pub kind: &'static str,
    pub ms: Ms,
    pub text: String,
}

/// La distribuzione dei tempi dell'intervallo visibile: classi "tonde" uguali per tutte le
/// sessioni, dall'1° al 99° percentile.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Histogram {
    /// I bordi delle classi in millisecondi: uno in più delle classi.
    pub edges: Vec<i64>,
    /// I bordi già scritti ("10.5", "1:05"), per l'asse.
    pub labels: Vec<String>,
    /// Ogni classe già scritta: "< 9.5 s", "9.5 – 10.0 s", "≥ 15.0 s".
    pub bins: Vec<String>,
    /// La sessione aperta per prima, poi quelle a confronto.
    pub series: Vec<HistSeries>,
    /// Con più sessioni si confrontano le percentuali (`shares`), non i conteggi.
    pub percent: bool,
    pub markers: Vec<HistMarker>,
}

/// Le medie del grafico grande (`METRICS` senza il singolo).
pub const FULL_LINES: [&str; 4] = ["ao5", "ao12", "ao50", "ao100"];

/// Tutto quello che serve al grafico grande per una sessione (`build_series` dell'app Python):
/// valori veri (DNF distinti da "manca"), medie, record progressivi di ogni serie, tempo del
/// timer, +2, date e media della sessione.
#[derive(Clone, Debug, PartialEq)]
pub struct FullSeries {
    pub id: String,
    pub name: String,
    pub event: String,
    pub vals: Vec<Val>,
    /// `ao5`, `ao12`, `ao50`, `ao100`, in quest'ordine.
    pub lines: Vec<(String, Vec<Val>)>,
    /// Record progressivi: `single` e le medie.
    pub pb: Vec<(String, Vec<usize>)>,
    pub raws: Vec<i64>,
    pub plus2: Vec<bool>,
    pub dates: Vec<i64>,
    pub mean: Val,
}

/// Una sessione che si può mettere a confronto: nome, evento e numero di solve.
#[derive(Clone, Debug, PartialEq)]
pub struct CompareChoice {
    pub id: String,
    pub name: String,
    pub event: String,
    pub solves: usize,
    /// Ultimo uso (per scegliere la prima proposta, come `max(pool, key=used)`).
    pub used: i64,
}

fn chart_of(session: &Session, kinds: &[String]) -> ChartData {
    let stats = session.stats();
    let numbers = |series: &[Val]| -> Vec<Option<i64>> { series.iter().map(|v| v.ms()).collect() };
    ChartData {
        single: numbers(stats.vals()),
        averages: kinds
            .iter()
            .filter_map(|name| name.parse::<Kind>().ok().filter(|k| *k != Kind::Single).map(|kind| (name.clone(), numbers(&stats.series_or_compute(kind)))))
            .collect(),
        dnf: stats.vals().iter().enumerate().filter(|(_, v)| v.is_dnf()).map(|(i, _)| i).collect(),
        pb: pb_indices(stats.vals()),
        dates: stats.dates().to_vec(),
    }
}

/// Le posizioni di `[from, to]` che esistono in una sessione di `len` solve.
fn visible(len: usize, from: usize, to: usize) -> Range<usize> {
    if from >= len || to < from { 0..0 } else { from..to.min(len - 1) + 1 }
}

/// Un bordo dell'istogramma: i decimali dipendono dal passo ("10", "10.5", "10.25", "1:05").
#[cfg(test)]
fn tick_text(ms: f64, step: f64, sep: &str) -> String {
    tick_text_for(EventScoring::Time, ms, step, sep)
}

fn tick_text_for(scoring: EventScoring, ms: f64, step: f64, sep: &str) -> String {
    let decimals: usize = if step >= 1000.0 { 0 } else if step >= 100.0 { 1 } else { 2 };
    // in unità dell'ultima cifra mostrata, così i minuti si separano senza errori di arrotondamento
    let scale = 10_i64.pow(decimals as u32);
    let units = (ms / 1000.0 * scale as f64).round() as i64;
    let (sign, units) = (if units < 0 { "-" } else { "" }, units.abs());
    let (whole, fraction) = (units / scale, units % scale);
    let seconds = if scoring == EventScoring::Time && whole >= 60 { format!("{}:{:02}", whole / 60, whole % 60) } else { whole.to_string() };
    if decimals == 0 { format!("{sign}{seconds}") } else { format!("{sign}{seconds}{sep}{fraction:0decimals$}") }
}

impl Core {
    /// Le sessioni con questi identificativi, nell'ordine dato: quelli sconosciuti e i doppioni
    /// si saltano.
    fn sessions_by_id(&self, ids: &[String]) -> Vec<&Session> {
        let mut found: Vec<&Session> = Vec::new();
        for id in ids.iter().filter_map(|id| Uuid::parse_str(id).ok()) {
            if let Some(session) = self.sessions.find(id).filter(|s| found.iter().all(|f| f.id != s.id)) {
                found.push(session);
            }
        }
        found
    }

    /// La sessione aperta e poi quelle a confronto (senza ripetere quella aperta).
    fn chart_sessions(&self, ids: &[String]) -> Vec<&Session> {
        let open = self.session();
        let mut all = vec![open];
        all.extend(self.sessions_by_id(ids).into_iter().filter(|s| s.id != open.id));
        all
    }

    /// I numeri del grafico di altre sessioni (normali o di allenamento), con le medie chieste:
    /// come [`Core::chart_data`], senza cambiare la sessione aperta.
    pub fn chart_compare(&self, ids: &[String], kinds: &[String]) -> Vec<ChartSeries> {
        self.sessions_by_id(ids)
            .into_iter()
            .map(|s| ChartSeries { id: s.id.to_string(), name: s.name.clone(), event: s.event.clone(), data: chart_of(s, kinds) })
            .collect()
    }

    /// I dati del grafico grande della sessione aperta e poi di quelle a confronto.
    pub fn chart_full(&self, ids: &[String]) -> Vec<FullSeries> {
        self.chart_sessions(ids)
            .into_iter()
            .map(|s| {
                let stats = s.stats();
                let lines: Vec<(String, Vec<Val>)> = FULL_LINES
                    .iter()
                    .filter_map(|name| name.parse::<Kind>().ok().map(|kind| ((*name).to_owned(), stats.series_or_compute(kind).into_owned())))
                    .collect();
                let mut pb = vec![("single".to_owned(), pb_indices(stats.vals()))];
                pb.extend(lines.iter().map(|(name, line)| (name.clone(), pb_indices(line))));
                let raws = if stats.scoring() == EventScoring::Moves {
                    stats.raws().iter().map(|&r| r.saturating_mul(1000)).collect()
                } else {
                    stats.raws().to_vec()
                };
                FullSeries {
                    id: s.id.to_string(),
                    name: s.name.clone(),
                    event: s.event.clone(),
                    vals: stats.vals().to_vec(),
                    lines,
                    pb,
                    raws,
                    plus2: stats.pens().iter().map(|p| *p == la_core::value::Penalty::Plus2).collect(),
                    dates: stats.dates().to_vec(),
                    mean: stats.mean(),
                }
            })
            .collect()
    }

    /// Le sessioni con almeno una solve, tranne quella aperta: quelle che si possono mettere a
    /// confronto (`ChartWindow._others`), nell'ordine dell'elenco.
    pub fn chart_others(&self) -> Vec<CompareChoice> {
        let open = self.session().id;
        self.sessions
            .all()
            .iter()
            .filter(|s| s.id != open && !s.stats().is_empty())
            .map(|s| CompareChoice { id: s.id.to_string(), name: s.name.clone(), event: s.event.clone(), solves: s.stats().len(), used: s.used })
            .collect()
    }

    /// Le statistiche di una sessione nell'intervallo; `None` se lì non ha solve.
    fn describe_visible(&self, session: &Session, from: usize, to: usize) -> Option<Describe> {
        let stats = session.stats();
        let range = visible(stats.len(), from, to);
        (!range.is_empty()).then(|| {
            describe(&stats.vals()[range.clone()], self.millis(), Some(&stats.raws()[range.clone()]), Some(&stats.pens()[range.clone()]), Some(&stats.dates()[range]), true)
        })
    }

    /// Le statistiche dell'intervallo visibile `[from, to]` della sessione aperta e, per lo
    /// stesso intervallo, delle sessioni a confronto: la tabella sotto il grafico grande.
    pub fn chart_stats(&self, ids: &[String], from: usize, to: usize) -> ChartStats {
        let lang = self.settings.lang();
        let it = lang == Lang::It;
        let (millis, sep) = (self.millis(), self.sep());
        let decimals = if self.settings.bool("pct_decimals") { 2 } else { 0 };
        let sessions = self.chart_sessions(ids);
        let total = sessions.iter().map(|s| s.stats().len()).max().unwrap_or(0);
        let last = to.min(total.saturating_sub(1));
        let whole = from == 0 && last + 1 >= total;
        let range = if total == 0 || from > last {
            String::new()
        } else {
            let all = if !whole { "" } else if it { "  (tutte)" } else { "  (all)" };
            if it { format!("Solve {}–{} di {total}{all}", from + 1, last + 1) } else { format!("Solves {}–{} of {total}{all}", from + 1, last + 1) }
        };
        let title = match (whole && sessions.len() == 1, it) {
            (true, true) => "Statistiche di tutta la sessione",
            (true, false) => "Whole session statistics",
            (false, true) => "Statistiche dell'intervallo visibile",
            (false, false) => "Visible range statistics",
        };

        let descs: Vec<Option<Describe>> = sessions.iter().map(|s| self.describe_visible(s, from, to)).collect();
        let scoring = sessions.first().map_or(EventScoring::Time, |s| s.scoring());
        // i tempi (senza DNF) dell'intervallo, per le soglie sub-X
        let timed: Vec<Vec<Ms>> = sessions.iter().map(|s| s.stats().vals()[visible(s.stats().len(), from, to)].iter().filter_map(|v| v.ms()).collect()).collect();
        let time = |v: Val| format_value_for(scoring, v, false, millis, sep);
        let single_time = |v: Val| format_value_for(scoring, v, true, millis, sep);
        let number = |v: Option<f64>| time(v.map_or(Val::NONE, |ms| Val::time(ms.round() as i64)));
        let pct = |v: Option<f64>| format_pct(v, false, true, decimals);
        let day = |date: Option<i64>| -> String {
            let local = date.and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&Local));
            local.map_or_else(|| "-".to_owned(), |d| format!("{} {} {}", d.day(), months_short(lang)[d.month0() as usize], d.year()))
        };
        let average = |d: &Describe, kind: Kind, current: bool| {
            d.avgs.iter().find(|(k, ..)| *k == kind).map_or(Val::NONE, |&(_, best, now)| if current { now } else { best })
        };

        let mut rows: Vec<StatsRow> = Vec::new();
        let head = |rows: &mut Vec<StatsRow>, it_label: &str, en_label: &str| {
            rows.push(StatsRow { label: if it { it_label } else { en_label }.to_owned(), head: true, strong: false, cells: Vec::new() });
        };
        let row = |rows: &mut Vec<StatsRow>, label: String, strong: bool, cell: &dyn Fn(&Describe) -> String| {
            let cells = descs.iter().map(|d| d.as_ref().map_or_else(|| "-".to_owned(), cell)).collect();
            rows.push(StatsRow { label, head: false, strong, cells });
        };
        let tr = |it_label: &str, en_label: &str| if it { it_label } else { en_label }.to_owned();

        head(&mut rows, "Conteggi", "Counts");
        row(&mut rows, "Solve".to_owned(), false, &|d| d.n.to_string());
        row(&mut rows, tr("Riuscite", "Successful"), false, &|d| format!("{}  ({})", d.ok, pct(d.success)));
        row(&mut rows, "DNF".to_owned(), false, &|d| d.dnf.to_string());
        row(&mut rows, "+2".to_owned(), false, &|d| d.plus2.to_string());
        if scoring == EventScoring::Moves {
            head(&mut rows, "Mosse", "Moves");
        } else {
            head(&mut rows, "Tempi", "Times");
        }
        row(&mut rows, tr("Migliore", "Best"), true, &|d| single_time(d.best));
        row(&mut rows, tr("Peggiore", "Worst"), false, &|d| single_time(d.worst));
        row(&mut rows, tr("Media (mean)", "Mean"), false, &|d| time(d.mean));
        row(&mut rows, tr("Media con esclusione 5%", "5% trimmed average"), false, &|d| time(d.avg));
        row(&mut rows, tr("Mediana", "Median"), false, &|d| time(d.median));
        row(&mut rows, tr("Deviazione standard (σ)", "Standard deviation (σ)"), false, &|d| number(d.sd));
        row(&mut rows, tr("Coeff. di variazione", "Coefficient of variation"), false, &|d| pct(d.cv));
        row(&mut rows, tr("Costanza (±10% mediana)", "Consistency (±10% of median)"), false, &|d| pct(d.consistency));
        row(&mut rows, tr("10° percentile", "10th percentile"), false, &|d| number(d.p10));
        row(&mut rows, tr("1° quartile", "1st quartile"), false, &|d| number(d.q1));
        row(&mut rows, tr("3° quartile", "3rd quartile"), false, &|d| number(d.q3));
        row(&mut rows, tr("90° percentile", "90th percentile"), false, &|d| number(d.p90));
        head(&mut rows, "Medie migliori", "Best averages");
        for kind in [Kind::Mo(3), Kind::Ao(5), Kind::Ao(12), Kind::Ao(50), Kind::Ao(100), Kind::Ao(1000)] {
            row(&mut rows, if it { format!("{kind} migliore") } else { format!("best {kind}") }, true, &|d| time(average(d, kind, false)));
        }
        head(&mut rows, "Medie attuali (fine intervallo)", "Current averages (end of range)");
        for kind in [Kind::Ao(5), Kind::Ao(12), Kind::Ao(50), Kind::Ao(100)] {
            row(&mut rows, if it { format!("{kind} attuale") } else { format!("current {kind}") }, false, &|d| time(average(d, kind, true)));
        }
        head(&mut rows, "Progressi", "Progress");
        row(&mut rows, tr("Tendenza ogni 100 solve", "Trend per 100 solves"), false, &|d| match d.trend.filter(|t| t.is_finite()) {
            None => "-".to_owned(),
            Some(t) => {
                let word = match (t < 0.0, it) {
                    (true, true) => "più veloce",
                    (true, false) => "faster",
                    (false, true) => "più lento",
                    (false, false) => "slower",
                };
                format!("{}{} ({word})", if t < 0.0 { "\u{2212}" } else { "+" }, number(Some(t.abs())))
            }
        });
        row(&mut rows, tr("Prima metà → seconda metà", "First half → second half"), false, &|d| match d.first_half {
            Some(first) => format!("{} → {}", number(Some(first)), number(d.second_half)),
            None => "-".to_owned(),
        });
        // le soglie sono quelle della prima sessione che ha solve nell'intervallo
        if let Some(first) = descs.iter().flatten().next() {
            head(&mut rows, "Sub-X", "Sub-X");
            let style = insights::Style { lang, millis, sep, pct_decimals: decimals };
            for &(x, _) in &first.subx {
                let cells = descs
                    .iter()
                    .zip(&timed)
                    .map(|(d, times)| match d {
                        None => "-".to_owned(),
                        Some(_) => {
                            let under = times.iter().filter(|&&ms| (ms as f64) < x).count();
                            let share = (!times.is_empty()).then(|| under as f64 / times.len() as f64 * 100.0);
                            format!("{under}  ({})", pct(share))
                        }
                    })
                    .collect();
                rows.push(StatsRow { label: insights::sub_label(x, &style), head: false, strong: false, cells });
            }
        }
        head(&mut rows, "Tempo", "Time");
        row(&mut rows, tr("Tempo passato a risolvere", "Time spent solving"), false, &|d| format_span(d.total_time, false));
        row(&mut rows, tr("Prima solve", "First solve"), false, &|d| day(d.start));
        row(&mut rows, tr("Ultima solve", "Last solve"), false, &|d| day(d.end));

        ChartStats {
            title: title.to_owned(),
            range,
            whole,
            columns: sessions.iter().map(|s| StatsColumn { id: s.id.to_string(), name: s.name.clone() }).collect(),
            rows,
        }
    }

    /// La distribuzione dei tempi dell'intervallo visibile `[from, to]` della sessione aperta
    /// e, per lo stesso intervallo, delle sessioni a confronto, sulle stesse classi.
    pub fn chart_histogram(&self, ids: &[String], from: usize, to: usize) -> Histogram {
        let it = self.settings.lang() == Lang::It;
        let (millis, sep) = (self.millis(), self.sep());
        let sessions = self.chart_sessions(ids);
        let scoring = sessions.first().map_or(EventScoring::Time, |s| s.scoring());
        let unit = if scoring == EventScoring::Moves { "" } else { " s" };
        let slices: Vec<&[Val]> = sessions.iter().map(|s| &s.stats().vals()[visible(s.stats().len(), from, to)]).collect();
        let edges = hist_bins(&slices, HIST_BINS);
        let classes = edges.len() - 1;
        let step = edges[1] - edges[0];
        let labels: Vec<String> = edges.iter().map(|&e| tick_text_for(scoring, e, step, sep)).collect();
        let bins = (0..classes)
            .map(|k| {
                if k == 0 && classes > 1 {
                    format!("< {}{unit}", labels[1])
                } else if k == classes - 1 && classes > 1 {
                    format!("≥ {}{unit}", labels[k])
                } else {
                    format!("{} – {}{unit}", labels[k], labels[k + 1])
                }
            })
            .collect();
        let series: Vec<HistSeries> = sessions
            .iter()
            .zip(&slices)
            .map(|(s, vals)| {
                let counts = histogram(vals, &edges);
                let n = vals.iter().filter(|v| v.is_time()).count();
                let shares = counts.iter().map(|&c| if n == 0 { 0.0 } else { c as f64 / n as f64 * 100.0 }).collect();
                HistSeries { id: s.id.to_string(), name: s.name.clone(), counts, shares, n, dnf: vals.iter().filter(|v| v.is_dnf()).count() }
            })
            .collect();
        // media e mediana della prima sessione che ha solve nell'intervallo
        let mut markers = Vec::new();
        if let Some(d) = sessions.iter().find_map(|s| self.describe_visible(s, from, to)) {
            for (kind, value) in [("mean", d.mean), ("median", d.median)] {
                if let Some(ms) = value.ms() {
                    let name = match (kind, it) {
                        ("mean", true) => "media",
                        ("mean", false) => "mean",
                        (_, true) => "mediana",
                        (_, false) => "median",
                    };
                    markers.push(HistMarker { kind, ms, text: format!("{name} {}", format_value_for(scoring, value, false, millis, sep)) });
                }
            }
        }
        Histogram { edges: edges.iter().map(|e| e.round() as i64).collect(), labels, bins, percent: series.len() > 1, series, markers }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervallo_visibile() {
        assert_eq!(visible(10, 0, 9), 0..10);
        assert_eq!(visible(10, 2, 4), 2..5);
        assert_eq!(visible(10, 5, 100), 5..10, "oltre la fine si taglia");
        assert_eq!(visible(3, 5, 9), 0..0, "la sessione finisce prima dell'intervallo");
        assert_eq!(visible(10, 4, 3), 0..0);
        assert_eq!(visible(0, 0, 0), 0..0);
        assert_eq!(visible(1, 0, 0), 0..1);
    }

    #[test]
    fn bordi_dell_istogramma() {
        assert_eq!(tick_text(10_000.0, 1000.0, "."), "10");
        assert_eq!(tick_text(10_500.0, 500.0, "."), "10.5");
        assert_eq!(tick_text(10_250.0, 50.0, ","), "10,25");
        assert_eq!(tick_text(65_000.0, 5000.0, "."), "1:05");
        assert_eq!(tick_text(65_500.0, 500.0, "."), "1:05.5");
        assert_eq!(tick_text(600_000.0, 60_000.0, "."), "10:00");
        // i bordi nascono da conti con la virgola: 59.999999 è un minuto
        assert_eq!(tick_text(59_999.999, 500.0, "."), "1:00.0");
        assert_eq!(tick_text(-500.0, 500.0, "."), "-0.5");
        assert_eq!(tick_text(0.0, 200.0, "."), "0.0");
    }
}
