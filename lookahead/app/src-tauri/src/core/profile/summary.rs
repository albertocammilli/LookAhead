//! Profilo → Riepilogo: un giorno, una settimana, un mese o un anno. Riquadri, frasi "da
//! notare", cosa dicono i dati, tabella per evento, attività, distribuzione contro il solito e
//! record battuti nel periodo.

use chrono::{Datelike, Days, Local, NaiveDateTime};
use la_core::Val;
use la_core::analysis::{PB_KINDS, Pb, Period, baseline_range, hist_bins, kind_label, main_event, months, period_report, period_start};
use la_core::events;
use la_core::insights::{self, Family};
use la_core::stats::Kind;
use serde::Serialize;

use super::{Bars, Core, HIST_BINS, HistView, Tile, count_ok, event_rank, mean_of, midnight, parse_day};

/// I record "da gara": gli altri (ao50, ao100, ao1000) migliorano a piccoli passi.
const MAIN_KINDS: [Kind; 4] = [Kind::Single, Kind::Mo(3), Kind::Ao(5), Kind::Ao(12)];
/// Frasi mostrate per famiglia, dalle più forti.
const INSIGHTS_PER_FAMILY: usize = 4;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InsightLine {
    /// `good`, `bad`, `neutral`.
    pub tone: &'static str,
    /// Con `**grassetto**` attorno ai numeri.
    pub text: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InsightGroup {
    pub family: &'static str,
    pub title: &'static str,
    pub items: Vec<InsightLine>,
}

/// Una riga della tabella per evento.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct EventRow {
    pub id: String,
    pub name: &'static str,
    /// Solve, media, mediana, σ, singolo, ao5, ao12.
    pub cells: Vec<String>,
    /// Il singolo migliore del periodo è un record.
    pub single_pb: bool,
    /// Quanto il periodo è più veloce del solito, con il segno (`-` con meno di 5 solve valide).
    pub vs: String,
    pub vs_good: Option<bool>,
    /// Record battuti: quelli "da gara" e, tra parentesi, quelli sulle medie lunghe.
    pub pbs: String,
}

/// Un record battuto nel periodo: una riga per evento e categoria.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct PbRow {
    pub event: &'static str,
    pub kind: String,
    pub value: String,
    /// Il record di prima del periodo ("primo" se non c'era).
    pub before: String,
    pub gain: String,
    /// Quante volte è stato battuto nel periodo.
    pub times: usize,
    pub last: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SummaryView {
    /// L'evento scelto (vuoto senza solve).
    pub event: String,
    pub kind: &'static str,
    pub label: String,
    /// Inizio del periodo, di quello prima e di quello dopo (`AAAA-MM-GG`).
    pub start: String,
    pub prev_start: String,
    pub next_start: String,
    /// Il periodo dopo è già cominciato.
    pub can_next: bool,
    pub is_current: bool,
    pub n: usize,
    /// `solves`, `time`, `days`, `pbs`, `mean`.
    pub tiles: Vec<Tile>,
    /// "Da notare", oppure la frase del periodo senza solve.
    pub lead: String,
    /// Con `**grassetto**`.
    pub notes: Vec<String>,
    pub insights_event: &'static str,
    pub insights: Vec<InsightGroup>,
    pub events: Vec<EventRow>,
    pub activity: Bars,
    /// Distribuzione dell'evento principale del periodo: periodo e solito.
    pub hist_event: &'static str,
    pub hist: Option<HistView>,
    pub pbs: Vec<PbRow>,
}

impl Core {
    /// Il riepilogo del periodo `period` (`day`, `week`, `month`, `year`) che contiene il giorno
    /// `start` (`AAAA-MM-GG`; vuoto = adesso).
    pub fn profile_summary(&self, event: &str, period: &str, start: &str) -> SummaryView {
        self.profile_summary_at(event, period, start, Local::now().naive_local())
    }

    pub fn profile_summary_at(&self, event: &str, period: &str, start: &str, now: NaiveDateTime) -> SummaryView {
        let f = self.fmt();
        let lang = f.lang;
        let data = self.collected();
        let histories = Self::histories(&data);
        let ed = self.pick_event(&data, event);
        let event_id = ed.map(|e| e.event.clone()).unwrap_or_default();
        let kind = Period::from_name(period).unwrap_or(Period::Month);
        let start = period_start(kind, parse_day(start).unwrap_or(now.date()));
        let rep = period_report(&data, kind, start, f.millis, lang, &Local, now, Some(&histories));
        // gli eventi nell'ordine in cui si mostrano ovunque
        let mut evs: Vec<_> = rep.events.iter().collect();
        evs.sort_by_key(|(id, _)| event_rank(id));

        // -- le frasi "da notare": solo quello che riquadri e tabelle non dicono già
        let mut notes = Vec::new();
        let lead = if rep.n == 0 {
            let mut text = f.tr("Nessuna solve in questo periodo.", "No solves this period.").to_owned();
            if rep.prev_n > 0 {
                let made = f.count(rep.prev_n);
                text += &if lang == la_core::model::Lang::It {
                    format!(" Nel periodo precedente ({}) ne avevi fatte {made}.", rep.prev_label)
                } else {
                    format!(" In the previous period ({}), you completed {made}.", rep.prev_label)
                };
            }
            notes.push(text);
            let yesterday = now.date().pred_opt() == Some(start);
            if kind == Period::Day && yesterday {
                f.tr("Ieri: nessuna solve", "Yesterday: no solves").to_owned()
            } else if rep.is_current {
                match kind {
                    Period::Day => f.tr("Oggi nessuna solve", "No solves today"),
                    Period::Week => f.tr("Questa settimana: nessuna solve", "This week: no solves"),
                    Period::Month => f.tr("Questo mese: nessuna solve", "This month: no solves"),
                    Period::Year => f.tr("Quest'anno: nessuna solve", "This year: no solves"),
                }
                .to_owned()
            } else {
                let month = months(lang)[start.month0() as usize];
                match (kind, lang == la_core::model::Lang::It) {
                    (Period::Day, true) => format!("Il {} {month}: nessuna solve", start.day()),
                    (Period::Day, false) => format!("{month} {}: no solves", start.day()),
                    (Period::Week, true) => format!("Nella settimana {}: nessuna solve", rep.label),
                    (Period::Week, false) => format!("Week of {}: no solves", rep.label),
                    (Period::Month, true) => format!("A {}: nessuna solve", rep.label),
                    (Period::Year, true) => format!("Nel {}: nessuna solve", rep.label),
                    (Period::Month | Period::Year, false) => format!("{}: no solves", rep.label),
                }
            }
        } else {
            for (id, p) in &evs {
                let d = &p.describe;
                if d.ok < 5 {
                    continue;
                }
                let name = events::get_event(id).name;
                if p.vs_base.is_some() && p.below_base > 0 {
                    let share = f.pct(p.below_base as f64 / d.ok.max(1) as f64 * 100.0);
                    let count = f.count(p.below_base);
                    notes.push(if lang == la_core::model::Lang::It {
                        format!("sul {name} **{count} solve** sotto la tua media abituale ({share})")
                    } else {
                        format!("on {name}, **{count} solves** below your usual mean ({share})")
                    });
                }
                if let Some(steadier) = p.sd_vs_base.filter(|v| v.abs() >= 3.0 && d.ok >= 10) {
                    let amount = f.pct(steadier.abs());
                    let (sd, base) = (f.time_f(d.sd), f.time_f(p.base_sd));
                    notes.push(if lang == la_core::model::Lang::It {
                        let how = if steadier > 0.0 { "più costante" } else { "meno costante" };
                        format!("sul {name} sei stato **{amount}** {how} del solito (σ {sd} contro {base})")
                    } else {
                        let how = if steadier > 0.0 { "more consistent" } else { "less consistent" };
                        format!("on {name}, you were **{amount}** {how} than usual (σ {sd} vs {base})")
                    });
                }
            }
            if let Some((day, count)) = rep.busiest_day.filter(|_| kind != Period::Day) {
                let (day, count) = (f.day_text(la_core::analysis::day_date(day), true), f.count(count));
                notes.push(if lang == la_core::model::Lang::It {
                    format!("giornata più attiva: **{day}** con {count} solve")
                } else {
                    format!("busiest day: **{day}** with {count} solves")
                });
            }
            let dnf: usize = evs.iter().map(|(_, p)| p.describe.dnf).sum();
            let plus2: usize = evs.iter().map(|(_, p)| p.describe.plus2).sum();
            if dnf > 0 || plus2 > 0 {
                notes.push(format!("DNF: {dnf} ({}), +2: {plus2}", f.pct(dnf as f64 / rep.n as f64 * 100.0)));
            }
            f.tr("Da notare", "Worth noting").to_owned()
        };

        // -- riquadri
        let better = |good: bool| if good { f.tr("meglio", "better") } else { f.tr("peggio", "worse") };
        let before = |text: String| format!("{} {text}", f.tr("prima:", "before:"));
        let change = (rep.prev_n > 0).then(|| (rep.n as f64 - rep.prev_n as f64) / rep.prev_n as f64 * 100.0);
        let all_pbs: Vec<&Pb> = evs.iter().flat_map(|(_, p)| &p.pbs).collect();
        let main_pbs = all_pbs.iter().filter(|pb| MAIN_KINDS.contains(&pb.kind)).count();
        let long_pbs = all_pbs.len() - main_pbs;
        let mut pb_kinds: Vec<String> =
            PB_KINDS.iter().filter(|k| MAIN_KINDS.contains(k) && all_pbs.iter().any(|pb| pb.kind == **k)).map(|&k| kind_label(k, lang)).collect();
        if pb_kinds.is_empty() {
            pb_kinds.push(f.tr("singolo, mo3, ao5, ao12: nessuno", "single, mo3, ao5, ao12: none").to_owned());
        }
        let mut pb_sub = pb_kinds.join(", ");
        if long_pbs > 0 {
            pb_sub += &if lang == la_core::model::Lang::It {
                format!("  \u{b7}  più {long_pbs} sulle medie lunghe")
            } else {
                format!("  \u{b7}  plus {long_pbs} for long averages")
            };
        }
        let days_in_period = (rep.end - rep.start).num_days();
        let main = rep
            .events
            .iter()
            .find(|(id, p)| *id == event_id && p.n > 0)
            .map(|(id, _)| id.as_str())
            .or_else(|| main_event(&rep))
            .and_then(|id| rep.events.iter().find(|(e, _)| e == id));
        let mean_tile = match main {
            Some((id, p)) => Tile {
                key: "mean",
                tag: events::get_event(id).short_name().to_owned(),
                value: f.time(p.describe.mean),
                delta: p.vs_base.map(|vs| format!("{} {} {}", f.pct(vs), better(vs >= 0.0), f.tr("del solito", "than usual"))).unwrap_or_default(),
                good: p.vs_base.map(|vs| vs >= 0.0),
                sub: p.base_mean.map(|m| format!("{} {}", f.tr("solito", "usual"), f.time_f(Some(m)))).unwrap_or_default(),
            },
            None => Tile { key: "mean", value: "-".to_owned(), ..Default::default() },
        };
        let tiles = vec![
            Tile {
                key: "solves",
                value: f.count(rep.n),
                delta: change.map(|c| format!("{} {}", f.pct_signed(c), f.tr("vs periodo precedente", "vs previous period"))).unwrap_or_default(),
                good: change.map(|c| c >= 0.0),
                sub: before(f.count(rep.prev_n)),
                ..Default::default()
            },
            Tile { key: "time", value: f.span(rep.time), sub: before(f.span(rep.prev_time)), ..Default::default() },
            Tile {
                key: "days",
                value: if kind == Period::Day {
                    if rep.days_active > 0 { f.tr("sì", "yes") } else { f.tr("no", "no") }.to_owned()
                } else {
                    format!("{} / {days_in_period}", rep.days_active)
                },
                sub: f.plural(rep.sessions, f.tr("sessione usata", "session used"), f.tr("sessioni usate", "sessions used")),
                ..Default::default()
            },
            Tile { key: "pbs", value: f.count(main_pbs), sub: pb_sub, ..Default::default() },
            mean_tile,
        ];

        // -- cosa dicono i dati: abitudini di tutto lo storico, progressi del periodo, casi
        let style = f.style();
        let mut found = Vec::new();
        if let Some(ed) = ed.filter(|e| e.n() > 0) {
            found.extend(insights::habits(ed, &style));
            found.extend(insights::progress_insights(ed, kind, start, &style, &Local, now));
        }
        let views: Vec<_> = self.sessions.all().iter().map(|s| s.view()).collect();
        found.extend(insights::special_insights(&views, &event_id, &style));
        let insights = [Family::When, Family::Fatigue, Family::Progress, Family::Cases]
            .into_iter()
            .filter_map(|family| {
                let mut items: Vec<_> = found.iter().filter(|i| i.family == family).collect();
                // dalle più forti; a parità resta l'ordine in cui sono state trovate
                items.sort_by(|a, b| b.weight.total_cmp(&a.weight));
                items.truncate(INSIGHTS_PER_FAMILY);
                (!items.is_empty()).then(|| InsightGroup {
                    family: family.as_str(),
                    title: family.label(lang),
                    items: items.iter().map(|i| InsightLine { tone: i.tone.as_str(), text: i.text.clone() }).collect(),
                })
            })
            .collect();

        // -- tabella per evento
        let best_avg = |p: &la_core::analysis::EventPeriod, kind: Kind| p.best_avgs.iter().find(|(k, _)| *k == kind).map_or(Val::NONE, |(_, v)| *v);
        let pb_count = |pbs: &[Pb]| {
            let main = pbs.iter().filter(|pb| MAIN_KINDS.contains(&pb.kind)).count();
            let long = pbs.len() - main;
            if pbs.is_empty() { "-".to_owned() } else if long > 0 { format!("{main} (+{long})") } else { main.to_string() }
        };
        let events = evs
            .iter()
            .filter(|(_, p)| p.n > 0)
            .map(|(id, p)| {
                let d = &p.describe;
                let vs = p.vs_base.filter(|_| d.ok >= 5);
                EventRow {
                    id: id.clone(),
                    name: events::get_event(id).short_name(),
                    cells: vec![
                        f.count(p.n),
                        f.time(d.mean),
                        f.time(d.median),
                        f.time_f(d.sd),
                        f.time(d.best),
                        f.time(best_avg(p, Kind::Ao(5))),
                        f.time(best_avg(p, Kind::Ao(12))),
                    ],
                    single_pb: p.pbs.iter().any(|pb| pb.kind == Kind::Single),
                    vs: vs.map_or_else(|| "-".to_owned(), |v| f.pct_signed(v)),
                    vs_good: vs.map(|v| v >= 0.0),
                    pbs: pb_count(&p.pbs),
                }
            })
            .collect();

        // -- attività nel periodo
        let titles: Vec<String> = match kind {
            Period::Day => (0..24).map(|h| f.hour_title(h)).collect(),
            Period::Week | Period::Month => (0..rep.activity.len() as u64).map(|i| f.day_text(start + Days::new(i), true)).collect(),
            Period::Year => months(lang).iter().map(|m| format!("{m} {}", start.year())).collect(),
        };
        let activity = Bars {
            labels: rep.activity_labels.clone(),
            values: rep.activity.iter().map(|&n| Some(n as f64)).collect(),
            texts: rep.activity.iter().map(|&n| f.count(n)).collect(),
            titles,
            extra: Vec::new(),
        };

        // -- distribuzione dell'evento principale: periodo contro il solito
        let main_ed = main.and_then(|(id, _)| data.event(id));
        let hist = main_ed.map(|ed| {
            let current = &ed.vals[ed.range(midnight(rep.start), midnight(rep.end))];
            let usual = &ed.vals[baseline_range(ed, kind, rep.start, &Local)];
            let edges = hist_bins(&[current, usual], HIST_BINS);
            let mut groups = vec![(f.tr("periodo", "period").to_owned(), "accent", current)];
            if count_ok(usual) > 0 {
                groups.push((f.tr("solito", "usual").to_owned(), "muted", usual));
            }
            // la stessa media del riquadro (arrotondata), non una seconda con un centesimo di meno
            let text = main.map(|(_, p)| f.time(p.describe.mean)).unwrap_or_default();
            let markers = mean_of(current).map(|mean| (f.tr("media periodo", "period mean").to_owned(), mean, text)).into_iter().collect();
            f.hist(&edges, &groups, markers, false)
        });

        // -- record battuti: una riga per evento e categoria
        let mut pbs = Vec::new();
        for (id, p) in &evs {
            for kind in PB_KINDS {
                let records: Vec<&Pb> = p.pbs.iter().filter(|pb| pb.kind == kind).collect();
                let (Some(first), Some(last)) = (records.first(), records.last()) else { continue };
                pbs.push(PbRow {
                    event: events::get_event(id).short_name(),
                    kind: kind_label(kind, lang),
                    value: f.time(Val::time(last.value)),
                    before: first.prev.map_or_else(|| f.tr("primo", "first").to_owned(), |prev| f.time(Val::time(prev))),
                    gain: first.prev.map_or_else(|| "-".to_owned(), |prev| format!("\u{2212}{}", f.time(Val::time(prev - last.value)))),
                    times: records.len(),
                    last: f.date(last.date, true),
                });
            }
        }

        let mut label = rep.label.clone();
        if let Some(first) = label.chars().next() {
            label = first.to_uppercase().chain(label.chars().skip(1)).collect();
        }
        SummaryView {
            insights_event: if event_id.is_empty() { "" } else { events::get_event(&event_id).name },
            event: event_id,
            kind: kind.as_str(),
            label,
            start: rep.start.to_string(),
            prev_start: rep.prev_start.to_string(),
            next_start: rep.end.to_string(),
            can_next: rep.end.and_hms_opt(0, 0, 0).expect("mezzanotte") <= now,
            is_current: rep.is_current,
            n: rep.n,
            tiles,
            lead,
            notes,
            insights,
            events,
            activity,
            hist_event: main.map_or("", |(id, _)| events::get_event(id).short_name()),
            hist,
            pbs,
        }
    }
}
