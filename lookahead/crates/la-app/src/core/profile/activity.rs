//! Profilo → Attività: il calendario di un anno (o degli ultimi 12 mesi), la serie di giorni in
//! corso, i numeri del periodo scelto, le solve per giorno della settimana e per ora, e il
//! rendimento dell'evento per giorno e per ora rispetto alla media del momento.
//!
//! Calendario, conteggi e serie contano tutte le sessioni (anche l'allenamento dei casi); il
//! dettaglio per evento di un giorno e il rendimento solo le sessioni normali.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime};
use la_core::analysis::{EventData, daily_counts, day_date, months_short, relative_performance, streaks, weekday_short, weekdays};
use la_core::events;
use la_core::model::Lang;
use la_core::progress::{STREAK_LEVELS, streak_color};
use serde::Serialize;

use super::{Bars, Core, Fmt, Tile};

/// Solve che servono a un giorno o a un'ora per avere un rendimento.
const PERFORMANCE_MIN: usize = 15;

/// Una casella del calendario. Le settimane sono colonne intere, da lunedì: le caselle prima
/// del primo giorno e dopo l'ultimo sono `outside` e non si disegnano.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct HeatCell {
    /// `AAAA-MM-GG`.
    pub date: String,
    pub count: usize,
    /// 0 = nessuna solve, poi da 1 a 4 secondo i quartili dei giorni attivi del periodo.
    pub level: u8,
    pub outside: bool,
    /// Dopo oggi.
    pub future: bool,
    /// "sabato 14 novembre 2026".
    pub title: String,
    /// Solve per evento: nome breve e quante.
    pub detail: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StreakPanel {
    pub length: usize,
    /// Oggi c'è già una solve.
    pub active: bool,
    /// Colore della fiamma.
    pub color: &'static str,
    /// "12 giorni".
    pub days: String,
    /// Quanto manca al prossimo colore; prima, se oggi non si è ancora cubato, l'invito a farlo.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ActivityView {
    /// L'anno mostrato; 0 = gli ultimi 12 mesi.
    pub year: i32,
    /// "1.234 solve negli ultimi 12 mesi".
    pub heading: String,
    pub weeks: usize,
    pub cells: Vec<HeatCell>,
    /// Le etichette dei mesi: colonna e nome breve.
    pub months: Vec<(usize, String)>,
    /// I nomi brevi dei giorni, da lunedì.
    pub weekday_labels: Vec<String>,
    pub streak: StreakPanel,
    /// `n`, `days`, `long`, `avg`, `top`.
    pub tiles: Vec<Tile>,
    pub weekdays: Bars,
    pub hours: Bars,
    /// Rendimento dell'evento scelto (tutto lo storico); niente se non ha solve.
    pub perf_event: &'static str,
    pub perf_weekdays: Option<Bars>,
    pub perf_hours: Option<Bars>,
}

/// Le soglie dei colori: i quartili dei giorni attivi (come l'app Python).
fn levels(mut counts: Vec<usize>) -> [usize; 3] {
    counts.sort_unstable();
    if counts.is_empty() {
        return [1, 2, 3];
    }
    [0.25, 0.5, 0.75].map(|q| counts[((counts.len() as f64 * q) as usize).min(counts.len() - 1)])
}

/// Rendimento per gruppo (giorni della settimana, ore): barre verdi sopra lo zero, rosse sotto.
fn performance(f: &Fmt, ed: &EventData, group: &[u8], labels: Vec<String>, titles: Vec<String>) -> Bars {
    let rows = relative_performance(ed, group, labels.len(), PERFORMANCE_MIN);
    Bars {
        labels,
        values: rows.iter().map(|(v, _)| *v).collect(),
        texts: rows.iter().map(|(v, _)| v.map_or_else(|| f.tr("poche solve", "too few solves").to_owned(), |v| f.pct_signed(v))).collect(),
        titles,
        extra: rows.iter().map(|(_, n)| format!("{} {}", f.count(*n), f.tr("solve", "solves"))).collect(),
    }
}

impl Core {
    /// L'attività di un anno (`year` = 0: gli ultimi 12 mesi), adesso.
    pub fn profile_activity(&self, event: &str, year: i32) -> ActivityView {
        self.profile_activity_at(event, year, Local::now().naive_local())
    }

    pub fn profile_activity_at(&self, event: &str, year: i32, now: NaiveDateTime) -> ActivityView {
        let f = self.fmt();
        let it = f.lang == Lang::It;
        let data = self.collected();
        let all = &data.all;
        let today = now.date();
        let ymd = |y: i32, m: u32, d: u32| NaiveDate::from_ymd_opt(y, m, d).expect("data valida");
        let (first, last) = if year != 0 { (ymd(year, 1, 1), ymd(year, 12, 31)) } else { (today - Days::new(364), today) };
        let (o0, o1, today_n) = (first.num_days_from_ce(), last.num_days_from_ce(), today.num_days_from_ce());

        let counts = daily_counts(all);
        let mut details: BTreeMap<i32, Vec<(&'static str, String)>> = BTreeMap::new();
        for ed in &data.events {
            let name = events::get_event(&ed.event).short_name();
            for (day, n) in daily_counts(ed).range(o0..=o1) {
                details.entry(*day).or_default().push((name, f.count(*n)));
            }
        }
        let chosen: Vec<(i32, usize)> = counts.range(o0..=o1).map(|(&d, &n)| (d, n)).collect();
        let total: usize = chosen.iter().map(|(_, n)| n).sum();

        // -- calendario: una colonna per settimana, lunedì in alto
        let thresholds = levels(chosen.iter().map(|(_, n)| *n).collect());
        let start = o0 - first.weekday().num_days_from_monday() as i32;
        let weeks = ((o1 - start) / 7 + 1) as usize;
        let mut months: Vec<(usize, String)> = Vec::new();
        let mut last_month = 0;
        let cells = (0..weeks as i32 * 7)
            .map(|i| {
                let day = start + i;
                let date = day_date(day);
                let outside = day < o0 || day > o1;
                if !outside && (i % 7 == 0 || day == o0) && date.month() != last_month && date.day() <= 7 {
                    months.push(((i / 7) as usize, months_short(f.lang)[date.month0() as usize].to_owned()));
                    last_month = date.month();
                }
                let count = counts.get(&day).copied().unwrap_or(0);
                HeatCell {
                    date: date.to_string(),
                    count,
                    level: if count == 0 { 0 } else { 1 + thresholds.iter().filter(|&&q| count > q).count() as u8 },
                    outside,
                    future: day > today_n,
                    title: if outside { String::new() } else { f.day_text(date, true) },
                    detail: details.remove(&day).unwrap_or_default(),
                }
            })
            .collect();
        let heading = match (year, it) {
            (0, true) => format!("{} solve negli ultimi 12 mesi", f.count(total)),
            (0, false) => format!("{} in the last 12 months", f.plural(total, "solve", "solves")),
            (_, true) => format!("{} solve nel {year}", f.count(total)),
            (_, false) => format!("{} in {year}", f.plural(total, "solve", "solves")),
        };

        // -- serie attuale
        let day_set: BTreeSet<i32> = counts.keys().copied().collect();
        let runs = streaks(&day_set, today_n);
        let active = day_set.contains(&today_n);
        let days_text = |n: usize| f.plural(n, f.tr("giorno", "day"), f.tr("giorni", "days"));
        let mut notes = Vec::new();
        if !active {
            notes.push(f.tr("Una solve oggi per accendere la fiamma.", "One solve today to light the flame.").to_owned());
        }
        notes.push(match STREAK_LEVELS.iter().map(|(n, _)| *n).find(|&n| n > runs.current) {
            None => f.tr("Colore massimo raggiunto", "Highest colour reached").to_owned(),
            Some(next) => {
                let left = next - runs.current;
                if it {
                    format!("{} {} al {} colore", if left == 1 { "Manca" } else { "Mancano" }, days_text(left), if runs.current == 0 { "primo" } else { "prossimo" })
                } else {
                    format!("{} until the {} colour", days_text(left), if runs.current == 0 { "first" } else { "next" })
                }
            }
        });
        let streak = StreakPanel { length: runs.current, active, color: streak_color(runs.current, active), days: days_text(runs.current), notes };

        // -- riquadri del periodo scelto
        let span_days = ((last.min(today) - first).num_days() + 1).max(1);
        let share = f.pct(chosen.len() as f64 / span_days as f64 * 100.0);
        // il primo, a parità di solve
        let top = chosen.iter().fold(None, |best: Option<(i32, usize)>, &(day, n)| if best.is_none_or(|(_, m)| n > m) { Some((day, n)) } else { best });
        let tile = |key: &'static str, value: String, sub: String| Tile { key, value, sub, ..Default::default() };
        let tiles = vec![
            tile("n", f.count(total), f.tr("tutti gli eventi", "all events").to_owned()),
            tile(
                "days",
                f.count(chosen.len()),
                if it { format!("su {span_days} giorni ({share})") } else { format!("out of {span_days} days ({share})") },
            ),
            tile(
                "long",
                format!("{} {}", runs.longest, f.tr("g", "d")),
                runs.longest_end.map(|end| format!("{} {}", f.tr("fino al", "until"), f.day_text(day_date(end), false))).unwrap_or_default(),
            ),
            tile(
                "avg",
                if chosen.is_empty() { "-".to_owned() } else { f.count((total as f64 / chosen.len() as f64).round_ties_even() as usize) },
                f.tr("media nei giorni con almeno una solve", "mean on days with at least one solve").to_owned(),
            ),
            match top {
                Some((day, n)) => tile("top", f.count(n), f.day_text(day_date(day), true)),
                None => tile("top", "-".to_owned(), String::new()),
            },
        ];

        // -- solve per giorno della settimana e per ora (tutti gli eventi, periodo scelto)
        let (mut by_weekday, mut by_hour) = (vec![0usize; 7], vec![0usize; 24]);
        for ((&day, &weekday), &hour) in all.days.iter().zip(&all.weekdays).zip(&all.hours) {
            if (o0..=o1).contains(&day) {
                by_weekday[usize::from(weekday) % 7] += 1;
                by_hour[usize::from(hour) % 24] += 1;
            }
        }
        let weekday_labels: Vec<String> = (0..7).map(|d| weekday_short(d, f.lang)).collect();
        let weekday_titles: Vec<String> = weekdays(f.lang)
            .iter()
            .map(|name| {
                let mut letters = name.chars();
                letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
            })
            .collect();
        let hour_labels: Vec<String> = (0..24).map(|h| h.to_string()).collect();
        let hour_titles: Vec<String> = (0..24).map(|h| f.hour_title(h)).collect();
        let bars = |labels: &[String], titles: &[String], values: &[usize]| Bars {
            labels: labels.to_vec(),
            values: values.iter().map(|&n| Some(n as f64)).collect(),
            texts: values.iter().map(|&n| f.count(n)).collect(),
            titles: titles.to_vec(),
            extra: Vec::new(),
        };

        // -- rendimento dell'evento scelto (tutto lo storico)
        let ed = self.pick_event(&data, event);
        ActivityView {
            year,
            heading,
            weeks,
            cells,
            months,
            weekdays: bars(&weekday_labels, &weekday_titles, &by_weekday),
            hours: bars(&hour_labels, &hour_titles, &by_hour),
            perf_event: ed.map_or("", |e| events::get_event(&e.event).short_name()),
            perf_weekdays: ed.map(|ed| performance(&f, ed, &ed.weekdays, weekday_labels.clone(), weekday_titles.clone())),
            perf_hours: ed.map(|ed| performance(&f, ed, &ed.hours, hour_labels.clone(), hour_titles.clone())),
            weekday_labels,
            streak,
            tiles,
        }
    }
}
