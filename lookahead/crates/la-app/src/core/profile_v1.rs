//! Profilo, versione in uso dalla finestra attuale (`ProfileDialog.svelte`): un solo comando
//! che manda tutto. I moduli nuovi (`profile.rs` e `profile/`) preparano i dati pagina per
//! pagina per la finestra completa, che non è ancora stata rifatta: quando lo sarà, questo
//! file e i comandi `profile` / `profile_compare` si tolgono. I metodi privati hanno il
//! prefisso `v1_` per non scontrarsi con quelli nuovi.
//!
//! Profilo: il riepilogo di un periodo con le frasi sui dati, i record, l'andamento per
//! periodi, il confronto tra due intervalli e l'attività. I conti sono di `la-core::analysis`
//! e `la-core::insights`; qui si scelgono i numeri da mostrare e si scrivono come testo.
//!
//! Record e statistiche riguardano le sessioni normali dell'evento scelto; conteggi e attività
//! tutte le sessioni.

use std::collections::{BTreeSet, HashMap};

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use la_core::analysis::{
    Collected, Describe, EventData, PbHistory, Period, SessionRef, collect, daily_counts, day_date, describe, group_stats, pb_history, period_label,
    period_report, period_start, shift_period, streaks,
};
use la_core::events;
use la_core::insights::{self, Style};
use la_core::stats::Kind;
use la_core::timefmt::{format_pct, format_span, format_value};
use la_core::{Ms, Val};
use serde::{Deserialize, Serialize};

use super::{ChartData, Core, CoreResult};

/// Settimane dell'attività nel Profilo.
const ACTIVITY_WEEKS: i32 = 53;

/// Cosa mostrare.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProfileQuery {
    /// Evento; vuoto = quello della sessione aperta (o il primo con solve).
    pub event: String,
    /// Periodo del riepilogo: `day`, `week`, `month`, `year`.
    pub period: String,
    /// Un giorno del periodo (`AAAA-MM-GG`); vuoto = adesso.
    pub start: String,
    /// Periodi dell'andamento: `day`, `week`, `month`, `year`.
    pub group: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct EventChoice {
    pub id: String,
    pub name: &'static str,
    pub count: usize,
}

/// Le statistiche di un gruppo di solve, già scritte.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct DescribeView {
    pub n: usize,
    pub dnf: usize,
    pub plus2: usize,
    pub success: String,
    pub mean: String,
    pub median: String,
    pub best: String,
    pub worst: String,
    pub sd: String,
    /// Percentuale di solve entro il 10% dalla mediana.
    pub consistency: String,
    pub time: String,
    /// Soglie sub-X: etichetta e quante solve stanno sotto.
    pub subx: Vec<(String, usize)>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PbView {
    pub kind: String,
    pub value: String,
    pub date: i64,
}

/// Un evento dentro il riepilogo del periodo.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct EventReport {
    pub id: String,
    pub name: &'static str,
    pub n: usize,
    pub prev_n: usize,
    pub stats: DescribeView,
    /// Quanto il periodo è più veloce (e più regolare) del solito, con il segno; vuoto se non si sa.
    pub vs_usual: String,
    pub faster: Option<bool>,
    pub steadier: String,
    pub usual_mean: String,
    pub pbs: Vec<PbView>,
    /// Le medie migliori del periodo: nome e valore.
    pub best_avgs: Vec<(String, String)>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ReportView {
    pub kind: &'static str,
    pub label: String,
    pub prev_label: String,
    /// Inizio del periodo, di quello prima e di quello dopo (`AAAA-MM-GG`).
    pub start: String,
    pub prev_start: String,
    pub next_start: String,
    pub n: usize,
    pub prev_n: usize,
    pub time: String,
    pub prev_time: String,
    pub days_active: usize,
    pub sessions: usize,
    pub streak: usize,
    pub is_current: bool,
    pub in_future: bool,
    /// Attività dentro il periodo: etichette (ore, giorni o mesi) e solve.
    pub activity_labels: Vec<String>,
    pub activity: Vec<usize>,
    /// Il giorno con più solve (`AAAA-MM-GG`) e quante.
    pub busiest_day: Option<(String, usize)>,
    pub events: Vec<EventReport>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InsightView {
    pub family: &'static str,
    pub title: &'static str,
    /// `good`, `bad`, `neutral`.
    pub tone: &'static str,
    /// Con `**grassetto**` attorno ai numeri.
    pub text: String,
}

/// Lo storico dei record di una statistica.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RecordView {
    pub kind: String,
    /// Il record di adesso, quando è stato fatto e quello che ha battuto.
    pub value: String,
    pub date: i64,
    pub previous: String,
    /// Tutti i record, dal più recente: valore, data, miglioramento sul precedente.
    pub history: Vec<(String, i64, String)>,
}

/// Una riga dell'andamento: un periodo con almeno una solve.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TrendRow {
    pub label: String,
    pub n: usize,
    pub dnf: usize,
    pub mean: String,
    /// La media in millisecondi, per il grafico a barre.
    pub mean_ms: Option<i64>,
    pub median: String,
    pub best: String,
    pub sd: String,
    pub time: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ActivityView {
    /// Settimane intere, da lunedì; l'ultima è quella di oggi (`AAAA-MM-GG`, solve, futuro).
    pub days: Vec<(String, usize, bool)>,
    pub busiest: usize,
    /// Solve per giorno della settimana (lunedì per primo) e per ora del giorno.
    pub weekdays: Vec<usize>,
    pub hours: Vec<usize>,
    pub total: usize,
    pub time: String,
    pub days_active: usize,
    pub first_day: String,
    pub streak: usize,
    pub longest: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProfileData {
    pub events: Vec<EventChoice>,
    /// L'evento mostrato (vuoto se non ci sono solve).
    pub event: String,
    pub overall: DescribeView,
    pub report: ReportView,
    pub insights: Vec<InsightView>,
    pub records: Vec<RecordView>,
    pub group: &'static str,
    pub trend: Vec<TrendRow>,
    /// Tutte le solve dell'evento in ordine di data, con le medie calcolate nelle loro sessioni.
    pub chart: ChartData,
    pub activity: ActivityView,
}

fn parse_day(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

/// La mezzanotte locale con cui comincia un giorno, in millisecondi.
fn midnight(day: NaiveDate) -> i64 {
    let naive = day.and_hms_opt(0, 0, 0).expect("mezzanotte");
    Local.from_local_datetime(&naive).earliest().map_or_else(|| naive.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

impl Core {
    fn v1_style(&self) -> Style<'_> {
        Style { lang: self.settings.lang(), millis: self.millis(), sep: self.sep(), pct_decimals: if self.settings.bool("pct_decimals") { 2 } else { 0 } }
    }

    fn v1_time_text(&self, v: Val) -> String {
        format_value(v, self.millis(), self.sep())
    }

    fn v1_f64_text(&self, v: Option<f64>) -> String {
        self.v1_time_text(v.map_or(Val::NONE, |ms| Val::time(ms.round() as i64)))
    }

    fn v1_pct_text(&self, v: Option<f64>, sign: bool) -> String {
        v.map(|p| format_pct(Some(p), sign, true, self.v1_style().pct_decimals)).unwrap_or_default()
    }

    fn v1_describe_view(&self, d: &Describe) -> DescribeView {
        DescribeView {
            n: d.n,
            dnf: d.dnf,
            plus2: d.plus2,
            success: self.v1_pct_text(d.success, false),
            mean: self.v1_time_text(d.mean),
            median: self.v1_time_text(d.median),
            best: self.v1_time_text(d.best),
            worst: self.v1_time_text(d.worst),
            sd: self.v1_f64_text(d.sd),
            consistency: self.v1_pct_text(d.consistency, false),
            time: format_span(d.total_time, false),
            subx: d.subx.iter().map(|&(x, count)| (insights::sub_label(x, &self.v1_style()), count)).collect(),
        }
    }

    fn v1_describe_range(&self, ed: &EventData, range: std::ops::Range<usize>) -> Describe {
        describe(&ed.vals[range.clone()], self.millis(), Some(&ed.raws[range.clone()]), Some(&ed.pens[range.clone()]), Some(&ed.dates[range]), false)
    }

    fn v1_collected(&self) -> Collected {
        let sessions: Vec<SessionRef<'_>> = self.sessions.all().iter().map(SessionRef::from).collect();
        collect(&sessions, &Local)
    }

    /// Tutto ciò che mostra il Profilo.
    pub fn profile(&self, query: &ProfileQuery) -> ProfileData {
        let lang = self.settings.lang();
        let now = Local::now().naive_local();
        let today = now.date();
        let data = self.v1_collected();
        let events: Vec<EventChoice> = data.events.iter().map(|e| EventChoice { id: e.event.clone(), name: events::get_event(&e.event).name, count: e.n() }).collect();
        // l'evento chiesto, altrimenti quello della sessione aperta, altrimenti il primo con solve
        let wanted = [query.event.as_str(), self.session().event.as_str()];
        let empty = EventData::default();
        let ed = wanted.iter().find_map(|id| data.event(id)).or(data.events.first()).unwrap_or(&empty);
        let histories: HashMap<String, PbHistory> = data.events.iter().map(|e| (e.event.clone(), pb_history(e))).collect();

        let kind = Period::from_name(&query.period).unwrap_or(Period::Week);
        let start = period_start(kind, parse_day(&query.start).unwrap_or(today));
        let report = period_report(&data, kind, start, self.millis(), lang, &Local, now, Some(&histories));
        let report_view = ReportView {
            kind: kind.as_str(),
            label: report.label.clone(),
            prev_label: report.prev_label.clone(),
            start: report.start.to_string(),
            prev_start: report.prev_start.to_string(),
            next_start: shift_period(kind, start, 1).to_string(),
            n: report.n,
            prev_n: report.prev_n,
            time: format_span(Some(report.time), false),
            prev_time: format_span(Some(report.prev_time), false),
            days_active: report.days_active,
            sessions: report.sessions,
            streak: report.streak,
            is_current: report.is_current,
            in_future: report.in_future,
            activity_labels: report.activity_labels.clone(),
            activity: report.activity.clone(),
            busiest_day: report.busiest_day.map(|(day, count)| (day_date(day).to_string(), count)),
            events: report
                .events
                .iter()
                .map(|(id, e)| EventReport {
                    id: id.clone(),
                    name: events::get_event(id).name,
                    n: e.n,
                    prev_n: e.prev_n,
                    stats: self.v1_describe_view(&e.describe),
                    vs_usual: self.v1_pct_text(e.vs_base, true),
                    faster: e.vs_base.map(|v| v > 0.0),
                    steadier: self.v1_pct_text(e.sd_vs_base, true),
                    usual_mean: self.v1_f64_text(e.base_mean),
                    pbs: e.pbs.iter().map(|pb| PbView { kind: pb.kind.to_string(), value: self.v1_time_text(Val::time(pb.value)), date: pb.date }).collect(),
                    best_avgs: e.best_avgs.iter().filter(|(_, v)| v.is_time()).map(|(k, v)| (k.to_string(), self.v1_time_text(*v))).collect(),
                })
                .collect(),
        };

        // le frasi: abitudini di tutto lo storico, progressi del periodo, casi dell'allenamento
        let style = self.v1_style();
        let mut found = Vec::new();
        if ed.n() > 0 {
            found.extend(insights::habits(ed, &style));
            found.extend(insights::progress_insights(ed, kind, start, &style, &Local, now));
            let views: Vec<_> = self.sessions.all().iter().map(|s| s.view()).collect();
            found.extend(insights::special_insights(&views, &ed.event, &style));
        }
        let insights = found.iter().map(|i| InsightView { family: i.family.as_str(), title: i.family.label(lang), tone: i.tone.as_str(), text: i.text.clone() }).collect();

        let records = histories
            .get(&ed.event)
            .into_iter()
            .flatten()
            .filter_map(|(kind, pbs)| {
                let last = pbs.last()?;
                let gain = |value: Ms, prev: Option<Ms>| prev.map(|p| format_pct(Some((1.0 - value as f64 / p as f64) * 100.0), true, true, 1)).unwrap_or_default();
                Some(RecordView {
                    kind: kind.to_string(),
                    value: self.v1_time_text(Val::time(last.value)),
                    date: last.date,
                    previous: last.prev.map(|p| self.v1_time_text(Val::time(p))).unwrap_or_default(),
                    history: pbs.iter().rev().map(|pb| (self.v1_time_text(Val::time(pb.value)), pb.date, gain(pb.value, pb.prev))).collect(),
                })
            })
            .collect();

        let group = Period::from_name(&query.group).unwrap_or(Period::Month);
        let trend = group_stats(ed, group, self.millis(), &Local)
            .iter()
            .map(|row| TrendRow {
                label: period_label(group, row.start, lang),
                n: row.n,
                dnf: row.dnf,
                mean: self.v1_time_text(row.mean),
                mean_ms: row.mean.ms(),
                median: self.v1_f64_text(row.median),
                best: self.v1_time_text(row.best),
                sd: self.v1_f64_text(row.sd),
                time: format_span(Some(row.time), false),
            })
            .collect();

        let numbers = |series: &[Val]| -> Vec<Option<i64>> { series.iter().map(|v| v.ms()).collect() };
        let chart = ChartData {
            single: numbers(&ed.vals),
            averages: [Kind::Ao(5), Kind::Ao(12), Kind::Ao(100)].iter().map(|&k| (k.to_string(), numbers(ed.series(k)))).filter(|(_, v)| !v.is_empty()).collect(),
            dnf: ed.vals.iter().enumerate().filter(|(_, v)| v.is_dnf()).map(|(i, _)| i).collect(),
            pb: la_core::stats::pb_indices(&ed.vals),
            dates: ed.dates.clone(),
        };

        // attività: tutte le sessioni, anche l'allenamento dei casi
        let counts = daily_counts(&data.all);
        let day_set: BTreeSet<i32> = counts.keys().copied().collect();
        let today_number = today.num_days_from_ce();
        let runs = streaks(&day_set, today_number);
        let monday = today_number - today.weekday().num_days_from_monday() as i32;
        let first = monday - 7 * (ACTIVITY_WEEKS - 1);
        let days: Vec<(String, usize, bool)> =
            (first..first + 7 * ACTIVITY_WEEKS).map(|day| (day_date(day).to_string(), counts.get(&day).copied().unwrap_or(0), day > today_number)).collect();
        let mut weekdays = vec![0usize; 7];
        let mut hours = vec![0usize; 24];
        for (&weekday, &hour) in data.all.weekdays.iter().zip(&data.all.hours) {
            weekdays[usize::from(weekday) % 7] += 1;
            hours[usize::from(hour) % 24] += 1;
        }
        let activity = ActivityView {
            busiest: days.iter().map(|d| d.1).max().unwrap_or(0),
            days,
            weekdays,
            hours,
            total: data.all.n(),
            time: format_span(Some(data.all.raws.iter().sum()), false),
            days_active: counts.len(),
            first_day: counts.keys().next().map(|&d| day_date(d).to_string()).unwrap_or_default(),
            streak: runs.current,
            longest: runs.longest,
        };

        ProfileData {
            events,
            event: ed.event.clone(),
            overall: self.v1_describe_view(&self.v1_describe_range(ed, 0..ed.n())),
            report: report_view,
            insights,
            records,
            group: group.as_str(),
            trend,
            chart,
            activity,
        }
    }

    /// Confronto tra due intervalli di giorni (estremi compresi, `AAAA-MM-GG`) dello stesso evento.
    pub fn v1_profile_compare(&self, event: &str, a: (&str, &str), b: (&str, &str)) -> CoreResult<(DescribeView, DescribeView)> {
        let bad_date = || self.tr("Data non valida", "Invalid date").to_owned();
        let data = self.v1_collected();
        let empty = EventData::default();
        let ed = data.event(event).unwrap_or(&empty);
        let mut views = Vec::new();
        for (from, to) in [a, b] {
            let (from, to) = (parse_day(from).ok_or_else(bad_date)?, parse_day(to).ok_or_else(bad_date)?);
            let end = to.succ_opt().ok_or_else(bad_date)?;
            views.push(self.v1_describe_view(&self.v1_describe_range(ed, ed.range(midnight(from), midnight(end)))));
        }
        let second = views.pop().expect("due intervalli");
        Ok((views.pop().expect("due intervalli"), second))
    }
}
