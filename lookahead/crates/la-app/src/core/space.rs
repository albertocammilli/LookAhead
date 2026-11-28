//! "Il tuo spazio": la serie di giorni di fila, la giornata rispetto al solito, l'attività
//! delle ultime settimane. Streak e attività contano tutte le sessioni (anche l'allenamento
//! dei casi); il confronto con il solito riguarda le sessioni normali dell'evento aperto.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Local};
use la_core::Val;
use la_core::analysis::{day_date, local_days, streaks};
use la_core::events;
use la_core::model::SessionKind;
use la_core::progress::{Reference, improvement_summary, streak_color};
use la_core::timefmt::{format_pct, format_value_for};
use serde::Serialize;

use super::Core;

/// Settimane mostrate nel riquadro dell'attività.
const ACTIVITY_WEEKS: usize = 17;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct StreakView {
    /// Giorni di fila con almeno una solve (conta anche se oggi non si è ancora cubato).
    pub length: usize,
    /// Oggi c'è già una solve.
    pub active: bool,
    /// Colore della fiamma.
    pub color: &'static str,
    pub longest: usize,
}

/// La giornata contro il riferimento scelto.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ImprovementView {
    /// `prev_day`, `week`, `month`, `year`, `all`.
    pub reference: String,
    pub today: String,
    pub usual: String,
    /// Scarto in percentuale, con il segno: positivo = oggi più veloce. Vuoto se non si sa.
    pub delta: String,
    pub faster: Option<bool>,
    /// Lo scarto come numero (positivo = oggi più veloce), per chi scrive la frase da sé.
    pub delta_value: Option<f64>,
    pub today_count: usize,
    pub usual_count: usize,
    /// Con "il giorno prima": la data del giorno di confronto (`AAAA-MM-GG`).
    pub usual_day: String,
}

/// Un giorno del riquadro dell'attività.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ActivityDay {
    /// `AAAA-MM-GG`.
    pub date: String,
    pub count: usize,
    /// Dopo oggi: la casella resta vuota.
    pub future: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Space {
    pub streak: StreakView,
    pub improvement: ImprovementView,
    /// Settimane intere, da lunedì a domenica, dalla più vecchia; l'ultima è quella di oggi.
    pub activity: Vec<ActivityDay>,
    /// Il giorno più pieno tra quelli mostrati (per l'intensità del colore).
    pub busiest: usize,
    /// Il giorno più pieno di sempre (`MiniActivity` dell'app Python misura su questo).
    pub busiest_ever: usize,
    pub today_count: usize,
}

impl Core {
    /// I numeri de "Il tuo spazio", con `today` come oggi (giorno locale).
    pub fn space_on(&self, today: i32) -> Space {
        self.space_weeks(today, ACTIVITY_WEEKS)
    }

    /// Come [`Core::space_on`], con `weeks` settimane di attività.
    pub fn space_weeks(&self, today: i32, weeks: usize) -> Space {
        let (millis, sep) = (self.millis(), self.sep());
        // attività e streak: tutte le sessioni
        let mut counts: BTreeMap<i32, usize> = BTreeMap::new();
        for session in self.sessions.all() {
            for day in local_days(session.stats().dates(), &Local) {
                *counts.entry(day).or_default() += 1;
            }
        }
        let days: BTreeSet<i32> = counts.keys().copied().collect();
        let runs = streaks(&days, today);
        let active = days.contains(&today);

        // rispetto al solito: le sessioni normali dell'evento aperto
        let event = self.session().event.clone();
        let (mut event_days, mut values): (Vec<i32>, Vec<Val>) = (Vec::new(), Vec::new());
        for session in self.sessions.all().iter().filter(|s| s.event == event && s.kind == SessionKind::Normal) {
            event_days.extend(local_days(session.stats().dates(), &Local));
            values.extend_from_slice(session.stats().vals());
        }
        let reference = self.settings.str("improvement_ref").to_owned();
        let improvement = improvement_summary(&event_days, &values, today, Reference::from_name(&reference));
        let scoring = events::get_event(&event).scoring;
        let time = |mean: Option<f64>| format_value_for(scoring, mean.map_or(Val::NONE, |m| Val::time(m.round() as i64)), false, millis, sep);
        let decimals = if self.settings.bool("pct_decimals") { 2 } else { 0 };

        // le ultime settimane, fino alla domenica di questa
        let monday = today - day_date(today).weekday().num_days_from_monday() as i32;
        let first = monday - 7 * (weeks.max(1) as i32 - 1);
        let activity: Vec<ActivityDay> = (first..first + 7 * weeks.max(1) as i32)
            .map(|day| ActivityDay { date: day_date(day).to_string(), count: counts.get(&day).copied().unwrap_or(0), future: day > today })
            .collect();
        Space {
            streak: StreakView { length: runs.current, active, color: streak_color(runs.current, active), longest: runs.longest },
            improvement: ImprovementView {
                reference,
                today: time(improvement.today_mean),
                usual: time(improvement.base_mean),
                delta: improvement.delta.map(|d| format_pct(Some(d), true, true, decimals)).unwrap_or_default(),
                faster: improvement.delta.map(|d| d > 0.0),
                delta_value: improvement.delta,
                today_count: improvement.today_count,
                usual_count: improvement.base_count,
                usual_day: improvement.base_day.map(|d| day_date(d).to_string()).unwrap_or_default(),
            },
            busiest: activity.iter().map(|d| d.count).max().unwrap_or(0),
            busiest_ever: counts.values().copied().max().unwrap_or(0),
            today_count: counts.get(&today).copied().unwrap_or(0),
            activity,
        }
    }

    /// I numeri de "Il tuo spazio" adesso.
    pub fn space(&self) -> Space {
        self.space_on(Local::now().date_naive().num_days_from_ce())
    }
}
