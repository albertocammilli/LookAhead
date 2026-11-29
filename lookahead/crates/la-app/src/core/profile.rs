//! Profilo: intestazione e cinque pagine (riepilogo di un periodo, record, andamento, confronto
//! tra due intervalli, attività), una per modulo. I conti sono di `la-core::analysis` e
//! `la-core::insights`; qui si scelgono i numeri da mostrare e si scrivono come testo, con le
//! stesse regole dell'app Python (`ui/profile.py`, `ui/profile_pages.py`).
//!
//! Record e statistiche riguardano le sessioni normali dell'evento scelto; conteggi e attività
//! tutte le sessioni. Ogni funzione ha una variante `_at` con "adesso" come parametro, per i test.
//!
//! Nei grafici il colore è un nome (`accent`, `muted`, `pb`, `ao50`...): l'interfaccia lo traduce
//! nei colori del tema e delle serie.

mod activity;
mod compare;
mod insights;
mod records;
mod summary;
mod trend;

use std::collections::{BTreeSet, HashMap};

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Timelike};
use la_core::analysis::{Collected, EventData, PbHistory, SessionRef, collect, day_date, histogram, months, months_short, pb_history, streaks, weekdays};
use la_core::calendar::{local_datetime, midnight_ms};
use la_core::events::{self, EventScoring};
use la_core::insights::Style;
use la_core::model::Lang;
use la_core::stats::Kind;
use la_core::timefmt::{format_pct, format_span, format_value_for};
use la_core::{Ms, Val};
use serde::Serialize;

use super::Core;

pub use activity::ActivityView;
pub use compare::{CompareView, RangeSpec, RangeView, SubXCompare};
pub use insights::{InsightCardGroup, InsightItem, InsightsView};
pub use records::{RecordHistory, RecordsView};
pub use summary::SummaryView;
pub use trend::{PeriodPoint, TrendView};

/// Classi degli istogrammi, più o meno (come nell'app Python).
const HIST_BINS: usize = 26;

// -- mattoni comuni --------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct EventChoice {
    pub id: String,
    pub name: &'static str,
    pub short: &'static str,
    pub count: usize,
}

/// Un riquadro: il numero grande, il confronto (verde o rosso secondo `good`) e una riga sotto.
/// La didascalia è dell'interfaccia (`key`), con `tag` in coda quando serve (il nome dell'evento).
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Tile {
    pub key: &'static str,
    pub tag: String,
    pub value: String,
    pub delta: String,
    pub good: Option<bool>,
    pub sub: String,
}

/// Barre per categoria. `values` vuoto dove non c'è il dato (poche solve); `texts` è il valore
/// già scritto, `titles` il nome intero della categoria ed `extra` una riga in più, per il
/// riquadro sotto il mouse.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Bars {
    pub labels: Vec<String>,
    pub values: Vec<Option<f64>>,
    pub texts: Vec<String>,
    pub titles: Vec<String>,
    pub extra: Vec<String>,
}

/// Un gruppo di un istogramma: quante solve per classe e la loro percentuale sul gruppo.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HistGroup {
    pub label: String,
    pub color: &'static str,
    pub counts: Vec<u64>,
    pub shares: Vec<f64>,
    /// Le percentuali già scritte ("12%").
    pub texts: Vec<String>,
    /// Solve con un tempo nel gruppo.
    pub n: usize,
}

/// Una linea verticale sull'istogramma; `at` va da 0 (primo bordo) a 1 (ultimo).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HistMarker {
    pub label: String,
    pub at: f64,
    pub text: String,
}

/// Distribuzione dei tempi a classi "tonde", uguali per tutti i gruppi.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HistView {
    /// I bordi delle classi già scritti ("10.5", "1:05"): uno in più delle classi.
    pub ticks: Vec<String>,
    /// Ogni classe già scritta: "< 9.5 s", "9.5 – 10.0 s", "≥ 15.0 s".
    pub bins: Vec<String>,
    pub groups: Vec<HistGroup>,
    pub markers: Vec<HistMarker>,
}

/// Un punto di un grafico nel tempo: istante, valore in millisecondi (niente = buco), il valore
/// già scritto e una nota per il riquadro sotto il mouse.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TimePoint {
    pub t: i64,
    pub v: Option<i64>,
    pub text: String,
    pub note: String,
}

/// Una serie di un grafico nel tempo. `style`: `line`, `line+dots`, `dots`, `step`, `dash`.
/// `gap`: oltre questa distanza (millisecondi) tra due punti la linea si interrompe; 0 = mai.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TimeSeriesView {
    pub label: String,
    pub color: &'static str,
    pub style: &'static str,
    pub gap: i64,
    pub points: Vec<TimePoint>,
}

/// Come si scrivono numeri, tempi e date: lingua e impostazioni lette una volta.
#[derive(Clone, Debug)]
pub(crate) struct Fmt {
    pub lang: Lang,
    pub millis: bool,
    pub sep: String,
    pub pct_decimals: usize,
    pub scoring: EventScoring,
}

impl Fmt {
    pub fn for_event(&self, event: &str) -> Fmt {
        Fmt { scoring: events::get_event(event).scoring, ..self.clone() }
    }

    pub fn tr<'a>(&self, it: &'a str, en: &'a str) -> &'a str {
        if self.lang == Lang::It { it } else { en }
    }

    pub fn style(&self) -> Style<'_> {
        Style { lang: self.lang, millis: self.millis, sep: &self.sep, pct_decimals: self.pct_decimals }
    }

    pub fn time(&self, v: Val) -> String {
        format_value_for(self.scoring, v, false, self.millis, &self.sep)
    }

    pub fn time_for(&self, kind: Kind, v: Val) -> String {
        format_value_for(self.scoring, v, kind == Kind::Single, self.millis, &self.sep)
    }

    /// Un tempo con la virgola (media, mediana, deviazione): si tronca al millisecondo, come
    /// nell'app Python; `-` se manca.
    pub fn time_f(&self, v: Option<f64>) -> String {
        self.time(v.filter(|v| v.is_finite()).map_or(Val::NONE, |ms| Val::time(ms as i64)))
    }

    /// Percentuale senza segno (`12%`).
    pub fn pct(&self, v: f64) -> String {
        format_pct(Some(v), false, true, self.pct_decimals)
    }

    /// Percentuale con il segno (`+3%`, `−3%`).
    pub fn pct_signed(&self, v: f64) -> String {
        format_pct(Some(v), true, true, self.pct_decimals)
    }

    /// Percentuale senza segno né simbolo.
    pub fn pct_plain(&self, v: f64) -> String {
        format_pct(Some(v), false, false, self.pct_decimals)
    }

    /// Un conteggio con i separatori della lingua: `1.234` in italiano, `1,234` in inglese.
    pub fn count(&self, n: usize) -> String {
        let digits = n.to_string();
        let sep = if self.lang == Lang::It { '.' } else { ',' };
        let mut out = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out.push(sep);
            }
            out.push(c);
        }
        out
    }

    /// `N cosa` con il singolare e il plurale.
    pub fn plural(&self, n: usize, one: &str, many: &str) -> String {
        format!("{} {}", self.count(n), if n == 1 { one } else { many })
    }

    /// Durata nei riepiloghi: ore e minuti, `0 s` se non c'è ancora tempo.
    pub fn span(&self, ms: Ms) -> String {
        format_span(Some(ms), false)
    }

    /// `3 set 2026`.
    pub fn short_day(&self, date: NaiveDate) -> String {
        format!("{} {} {}", date.day(), months_short(self.lang)[date.month0() as usize], date.year())
    }

    /// La data di un istante: `3 set 2026` (con `with_time` anche l'ora: `3 set 2026, 14:05`).
    pub fn date(&self, ms: i64, with_time: bool) -> String {
        let at = local_datetime(&Local, ms);
        let day = self.short_day(at.date());
        if with_time { format!("{day}, {:02}:{:02}", at.hour(), at.minute()) } else { day }
    }

    /// Un giorno per esteso: `sabato 14 novembre 2026` (senza il giorno della settimana se
    /// `weekday` è falso).
    pub fn day_text(&self, day: NaiveDate, weekday: bool) -> String {
        let name = if weekday { format!("{} ", weekdays(self.lang)[day.weekday().num_days_from_monday() as usize]) } else { String::new() };
        format!("{name}{} {} {}", day.day(), months(self.lang)[day.month0() as usize], day.year())
    }

    /// `oggi`, `ieri` o `N giorni fa`: giorni di calendario, non blocchi di 24 ore.
    pub fn ago(&self, ms: i64, today: NaiveDate) -> String {
        let days = (today.num_days_from_ce() - local_datetime(&Local, ms).date().num_days_from_ce()).max(0);
        match days {
            0 => self.tr("oggi", "today").to_owned(),
            1 => self.tr("ieri", "yesterday").to_owned(),
            _ => format!("{days} {}", self.tr("giorni fa", "days ago")),
        }
    }

    /// Una variazione di tempo con il segno: `−0.15` (più veloce) o `+0.20`.
    pub fn signed_time(&self, ms: f64) -> String {
        format!("{}{}", if ms < 0.0 { "\u{2212}" } else { "+" }, self.time_f(Some(ms.abs())))
    }

    /// `ore 14:00–14:59`.
    pub fn hour_title(&self, hour: usize) -> String {
        format!("{}{hour}:00\u{2013}{hour}:59", self.tr("ore ", ""))
    }

    /// Un bordo dell'istogramma: i decimali dipendono dal passo ("10", "10.5", "10.25", "1:05").
    pub fn tick(&self, ms: f64, step: f64) -> String {
        let decimals: usize = if step >= 1000.0 { 0 } else if step >= 100.0 { 1 } else { 2 };
        // in unità dell'ultima cifra mostrata, così i minuti si separano senza errori di arrotondamento
        let scale = 10_i64.pow(decimals as u32);
        let units = (ms / 1000.0 * scale as f64).round() as i64;
        let (sign, units) = (if units < 0 { "-" } else { "" }, units.abs());
        let (whole, fraction) = (units / scale, units % scale);
        let seconds = if self.scoring == EventScoring::Time && whole >= 60 { format!("{}:{:02}", whole / 60, whole % 60) } else { whole.to_string() };
        if decimals == 0 { format!("{sign}{seconds}") } else { format!("{sign}{seconds}{}{fraction:0decimals$}", self.sep) }
    }

    /// L'istogramma di più gruppi sulle stesse classi (`edges` da `hist_bins`), in percentuale
    /// delle solve con un tempo di ogni gruppo. I gruppi senza tempi restano fuori se `skip_empty`.
    pub fn hist(&self, edges: &[f64], groups: &[(String, &'static str, &[Val])], markers: Vec<(String, f64, String)>, skip_empty: bool) -> HistView {
        let step = edges[1] - edges[0];
        let classes = edges.len() - 1;
        let unit = if self.scoring == EventScoring::Moves { "" } else { " s" };
        let bins = (0..classes)
            .map(|k| {
                if k == 0 && classes > 1 {
                    format!("< {}{unit}", self.tick(edges[1], step))
                } else if k == classes - 1 && classes > 1 {
                    format!("\u{2265} {}{unit}", self.tick(edges[k], step))
                } else {
                    format!("{} \u{2013} {}{unit}", self.tick(edges[k], step), self.tick(edges[k + 1], step))
                }
            })
            .collect();
        let (first, last) = (edges[0], edges[classes]);
        HistView {
            ticks: edges.iter().map(|&e| self.tick(e, step)).collect(),
            bins,
            groups: groups
                .iter()
                .filter_map(|(label, color, vals)| {
                    let n = vals.iter().filter(|v| v.is_time()).count();
                    if n == 0 && skip_empty {
                        return None;
                    }
                    let counts = histogram(vals, edges);
                    let shares: Vec<f64> = counts.iter().map(|&c| if n > 0 { c as f64 / n as f64 * 100.0 } else { 0.0 }).collect();
                    let texts = shares.iter().map(|&share| self.pct(share)).collect();
                    Some(HistGroup { label: label.clone(), color, counts, shares, texts, n })
                })
                .collect(),
            markers: markers
                .into_iter()
                .map(|(label, ms, text)| HistMarker { label, at: ((ms - first) / (last - first)).clamp(0.0, 1.0), text })
                .collect(),
        }
    }
}

/// `AAAA-MM-GG` → giorno.
pub(crate) fn parse_day(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

/// La mezzanotte locale con cui comincia un giorno, in millisecondi.
pub(crate) fn midnight(day: NaiveDate) -> i64 {
    midnight_ms(&Local, day)
}

/// Un istante locale in millisecondi dall'epoca Unix.
pub(crate) fn local_ms(at: NaiveDateTime) -> i64 {
    la_core::calendar::local_ms(&Local, at)
}

/// La media dei tempi (senza DNF); niente se non ce ne sono.
pub(crate) fn mean_of(vals: &[Val]) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0usize);
    for ms in vals.iter().filter_map(|v| v.ms()) {
        sum += ms as f64;
        n += 1;
    }
    (n > 0).then(|| sum / n as f64)
}

/// Quante solve hanno un tempo.
pub(crate) fn count_ok(vals: &[Val]) -> usize {
    vals.iter().filter(|v| v.is_time()).count()
}

/// Posizione di un evento nell'ordine in cui si mostrano.
pub(crate) fn event_rank(id: &str) -> usize {
    events::EVENTS.iter().position(|e| e.id == id).unwrap_or(usize::MAX)
}

// -- intestazione ----------------------------------------------------------------------------------

/// Un dato di tutto lo storico nell'intestazione: `solves`, `time`, `days`, `streak`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HeadFact {
    pub key: &'static str,
    pub value: String,
    pub note: String,
}

/// L'intestazione del Profilo: da quando si cuba, i dati di tutto lo storico, gli eventi.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProfileHead {
    /// Gli eventi con solve (sessioni normali), nell'ordine delle sessioni.
    pub events: Vec<EventChoice>,
    /// L'evento da mostrare: quello chiesto, quello della sessione aperta o il primo con solve;
    /// vuoto se non ci sono solve.
    pub event: String,
    /// "Cubi dal 3 set 2021 · 5 eventi", o che non ci sono ancora solve.
    pub since: String,
    /// Vuoto senza solve.
    pub facts: Vec<HeadFact>,
    /// Il giorno della prima solve e oggi (`AAAA-MM-GG`); il primo è vuoto senza solve.
    pub first_day: String,
    pub today: String,
    /// Gli anni con almeno una solve, dal più recente.
    pub years: Vec<i32>,
}

impl Core {
    pub(crate) fn fmt(&self) -> Fmt {
        Fmt {
            lang: self.settings.lang(),
            millis: self.millis(),
            sep: self.sep().to_owned(),
            pct_decimals: if self.settings.bool("pct_decimals") { 2 } else { 0 },
            scoring: EventScoring::Time,
        }
    }

    pub(crate) fn collected(&self) -> Collected {
        let sessions: Vec<SessionRef<'_>> = self.sessions.all().iter().map(SessionRef::from).collect();
        collect(&sessions, &Local)
    }

    /// L'evento chiesto, altrimenti quello della sessione aperta, altrimenti il primo con solve.
    pub(crate) fn pick_event<'a>(&self, data: &'a Collected, wanted: &str) -> Option<&'a EventData> {
        [wanted, self.session().event.as_str()].iter().find_map(|id| data.event(id)).or(data.events.first())
    }

    /// Lo storico dei record di ogni evento.
    pub(crate) fn histories(data: &Collected) -> HashMap<String, PbHistory> {
        data.events.iter().map(|e| (e.event.clone(), pb_history(e))).collect()
    }

    /// Il nome della sessione numero `index` tra quelle di un evento.
    pub(crate) fn session_name(&self, ed: &EventData, index: usize) -> String {
        ed.sessions.get(index).and_then(|&id| self.sessions.find(id)).map_or_else(|| "-".to_owned(), |s| s.name.clone())
    }

    /// L'intestazione del Profilo adesso.
    pub fn profile_head(&self, event: &str) -> ProfileHead {
        self.profile_head_at(event, Local::now().naive_local())
    }

    pub fn profile_head_at(&self, event: &str, now: NaiveDateTime) -> ProfileHead {
        let f = self.fmt();
        let data = self.collected();
        let all = &data.all;
        let events: Vec<EventChoice> = data
            .events
            .iter()
            .map(|e| {
                let event = events::get_event(&e.event);
                EventChoice { id: e.event.clone(), name: event.name, short: event.short_name(), count: e.n() }
            })
            .collect();
        let today = now.date();
        let days: BTreeSet<i32> = all.days.iter().copied().collect();
        let runs = streaks(&days, today.num_days_from_ce());
        let first = all.dates.iter().copied().min();
        let (since, facts) = match first {
            Some(first) => (
                format!(
                    "{} {}  \u{b7}  {}",
                    f.tr("Cubi dal", "Cubing since"),
                    f.date(first, false),
                    f.plural(events.len(), f.tr("evento", "event"), f.tr("eventi", "events"))
                ),
                vec![
                    HeadFact { key: "solves", value: f.count(all.n()), note: String::new() },
                    HeadFact { key: "time", value: f.span(all.raws.iter().sum()), note: String::new() },
                    HeadFact { key: "days", value: f.count(days.len()), note: String::new() },
                    HeadFact {
                        key: "streak",
                        value: f.plural(runs.current, f.tr("giorno", "day"), f.tr("giorni", "days")),
                        note: format!("{} {}", f.tr("record", "best"), runs.longest),
                    },
                ],
            ),
            None => (f.tr("Ancora nessuna solve registrata", "No solves recorded yet").to_owned(), Vec::new()),
        };
        let mut years: Vec<i32> = days.iter().map(|&d| day_date(d).year()).collect::<BTreeSet<_>>().into_iter().collect();
        years.reverse();
        ProfileHead {
            event: self.pick_event(&data, event).map(|e| e.event.clone()).unwrap_or_default(),
            events,
            since,
            facts,
            first_day: days.first().map(|&d| day_date(d).to_string()).unwrap_or_default(),
            today: today.to_string(),
            years,
        }
    }
}
