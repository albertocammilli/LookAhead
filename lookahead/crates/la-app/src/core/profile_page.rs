//! Il Profilo della persona (diverso dalle Statistiche, che stanno in [`super::profile`]): chi
//! è, da quando cuba, quante solve e quanto tempo, i record in vetrina, l'attività dell'ultimo
//! anno con la streak, gli ultimi obiettivi raggiunti e i set di algoritmi che conosce.
//!
//! Le solve contano solo le sessioni normali ("senza algoritmi"); il tempo di cubo, l'attività
//! e la streak anche l'Algorithm trainer. I record in vetrina che la persona non ha scelto sono
//! il singolo degli eventi con più solve.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Local, NaiveDateTime};
use la_core::analysis::{EventData, day_date, kind_label, streaks};
use la_core::events;
use la_core::model::SessionKind;
use la_core::progress::streak_color;
use la_core::stats::Kind;
use la_core::{Ms, Val};
use la_puzzles::cases::{self, CaseSet};
use serde::Serialize;

use super::goals::GoalView;
use super::personal::{SHOWCASE_MAX, ShowcaseItem, wca_url};
use super::profile::EventChoice;
use super::{Core, CoreResult};

/// Settimane dell'attività: un anno intero e la settimana di oggi.
pub const PROFILE_WEEKS: usize = 53;
/// Gli ultimi obiettivi raggiunti mostrati.
const GOALS_SHOWN: usize = 3;

/// Un record in vetrina, già scritto.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ShowcaseView {
    pub event: String,
    pub event_name: &'static str,
    /// Il modello del puzzle (`cube3`, `megaminx`...), per l'anteprima che gira.
    pub puzzle: &'static str,
    pub stat: String,
    /// "Singolo", "ao5"...
    pub stat_label: String,
    /// Il record, o `-` se non c'è ancora.
    pub value: String,
    /// Il giorno del record ("3 set 2026"); vuoto se non c'è.
    pub date: String,
    pub cube: String,
}

/// Un giorno dell'attività, con il riquadro sotto il mouse già scritto.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProfileDay {
    /// `AAAA-MM-GG`.
    pub date: String,
    pub count: usize,
    /// Dopo oggi: la casella resta vuota.
    pub future: bool,
    /// "martedì 17 novembre 2026".
    pub title: String,
    /// "34 solve · 18 min", o che non ci sono solve.
    pub detail: String,
    /// Gli eventi del giorno, i più usati prima: "3x3 20 · 2x2 14 · PLL 6".
    pub events: String,
}

/// Un set di algoritmi: quanti casi si conoscono, quanti ne ha e quanti se ne sono allenati.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AlgView {
    pub set: String,
    pub name: &'static str,
    pub known: usize,
    pub total: usize,
    /// Casi con almeno una solve nell'Algorithm trainer.
    pub trained: usize,
}

/// La streak: giorni di fila, la più lunga e il colore della fiamma.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProfileStreak {
    pub length: usize,
    pub longest: usize,
    /// Oggi c'è già una solve.
    pub active: bool,
    pub color: &'static str,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProfilePage {
    pub name: String,
    pub bio: String,
    pub wca: String,
    pub wca_url: String,
    /// Il giorno della prima solve ("3 set 2021"); vuoto senza solve.
    pub since: String,
    /// Solve delle sessioni normali, già scritte ("12.345").
    pub solves: String,
    /// Tempo di cubo di tutte le sessioni, Algorithm trainer compreso ("123 h 45 min").
    pub time: String,
    /// L'evento principale (vuoto se non si sa ancora) e se l'ha scelto l'app.
    pub main_event: String,
    pub main_event_name: String,
    /// Il cubo dell'evento principale; vuoto se non si dice.
    pub main_cube: String,
    pub main_auto: bool,
    /// Gli eventi con solve, dal più usato: per scegliere evento principale e record.
    pub events: Vec<EventChoice>,
    pub records: Vec<ShowcaseView>,
    /// I record li ha scelti l'app (la persona non ne ha ancora cambiato nessuno).
    pub records_auto: bool,
    /// Icone WCA degli eventi invece dei puzzle 3D.
    pub showcase_icons: bool,
    /// Settimane intere da lunedì a domenica, dalla più vecchia: l'ultima è quella di oggi.
    pub activity: Vec<ProfileDay>,
    /// "1.234 solve nell'ultimo anno".
    pub activity_total: String,
    pub streak: ProfileStreak,
    /// Gli ultimi obiettivi raggiunti, dal più recente.
    pub goals: Vec<GoalView>,
    /// Quanti obiettivi ci sono in tutto (anche nell'archivio).
    pub goals_total: usize,
    pub algs: Vec<AlgView>,
    /// Tutti i set, per aggiungerne uno.
    pub sets: Vec<AlgView>,
}

impl Core {
    /// Il Profilo adesso.
    pub fn profile_page(&self) -> CoreResult<ProfilePage> {
        self.profile_page_at(Local::now().naive_local())
    }

    pub fn profile_page_at(&self, now: NaiveDateTime) -> CoreResult<ProfilePage> {
        let f = self.fmt();
        let doc = self.profile_doc()?;
        let data = self.collected();
        let all = &data.all;

        // gli eventi dal più usato; a parità resta l'ordine delle sessioni
        let mut played: Vec<&EventData> = data.events.iter().collect();
        played.sort_by_key(|e| std::cmp::Reverse(e.n()));
        let events: Vec<EventChoice> = played
            .iter()
            .map(|e| {
                let event = events::get_event(&e.event);
                EventChoice { id: e.event.clone(), name: event.name, short: event.short_name(), count: e.n() }
            })
            .collect();
        let main_auto = doc.main_event.is_empty();
        let main_event = if main_auto { played.first().map(|e| e.event.clone()).unwrap_or_default() } else { doc.main_event.clone() };

        // i record in vetrina
        let histories = Self::histories(&data);
        let records_auto = doc.showcase.is_none();
        let items: Vec<ShowcaseItem> = doc.showcase.clone().unwrap_or_else(|| {
            played.iter().take(SHOWCASE_MAX).map(|e| ShowcaseItem { event: e.event.clone(), stat: "single".into(), cube: String::new() }).collect()
        });
        let records = items
            .iter()
            .map(|item| {
                let kind: Kind = item.stat.parse().unwrap_or(Kind::Single);
                let pb = histories.get(&item.event).and_then(|h| h.iter().find(|(k, _)| *k == kind)).and_then(|(_, r)| r.last());
                let event = events::get_event(&item.event);
                ShowcaseView {
                    event: item.event.clone(),
                    event_name: event.name,
                    puzzle: event.puzzle,
                    stat: kind.to_string(),
                    stat_label: kind_label(kind, f.lang),
                    value: pb.map_or_else(|| "-".to_owned(), |pb| f.for_event(&item.event).time_for(kind, Val::time(pb.value))),
                    date: pb.map(|pb| f.date(pb.date, false)).unwrap_or_default(),
                    cube: item.cube.clone(),
                }
            })
            .collect();

        // attività e streak: tutte le sessioni
        let today = now.date().num_days_from_ce();
        let monday = today - now.date().weekday().num_days_from_monday() as i32;
        let first = monday - 7 * (PROFILE_WEEKS as i32 - 1);
        // il nome di ogni sessione nell'attività: l'evento, o il set dell'Algorithm trainer
        let labels: Vec<&'static str> = all
            .sessions
            .iter()
            .map(|&id| match self.sessions.find(id) {
                Some(s) if s.kind == SessionKind::Training => CaseSet::from_name(&s.training.set).map_or("Algorithm trainer", CaseSet::name),
                Some(s) => events::get_event(&s.event).short_name(),
                None => "-",
            })
            .collect();
        let mut per_day: BTreeMap<i32, (usize, Ms, Vec<(&'static str, usize)>)> = BTreeMap::new();
        for i in 0..all.n() {
            let day = all.days[i];
            if day < first || day > today {
                continue;
            }
            let entry = per_day.entry(day).or_default();
            entry.0 += 1;
            entry.1 += all.raws[i];
            let label = labels.get(all.sess[i]).copied().unwrap_or("-");
            match entry.2.iter_mut().find(|(l, _)| *l == label) {
                Some((_, n)) => *n += 1,
                None => entry.2.push((label, 1)),
            }
        }
        let mut year_count = 0;
        let activity = (first..first + 7 * PROFILE_WEEKS as i32)
            .map(|day| {
                let (count, time, mut by_event) = per_day.remove(&day).unwrap_or_default();
                if day > today - 365 {
                    year_count += count;
                }
                by_event.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
                let mut events: Vec<String> = by_event.iter().take(3).map(|(l, n)| format!("{l} {n}")).collect();
                if by_event.len() > 3 {
                    events.push(format!("+{}", by_event.len() - 3));
                }
                ProfileDay {
                    date: day_date(day).to_string(),
                    count,
                    future: day > today,
                    title: f.day_text(day_date(day), true),
                    detail: if count == 0 {
                        f.tr("Nessuna solve", "No solves").to_owned()
                    } else {
                        format!("{}  \u{b7}  {}", f.plural(count, "solve", f.tr("solve", "solves")), f.span(time))
                    },
                    events: events.join("  \u{b7}  "),
                }
            })
            .collect();
        let days: BTreeSet<i32> = all.days.iter().copied().collect();
        let runs = streaks(&days, today);
        let active = days.contains(&today);

        // gli ultimi obiettivi raggiunti
        let every_goal = self.goals();
        let mut goals: Vec<GoalView> = every_goal.iter().filter(|g| g.reached).cloned().collect();
        goals.sort_by_key(|g| std::cmp::Reverse(g.completed.unwrap_or(0)));
        goals.truncate(GOALS_SHOWN);

        // i set di algoritmi: i casi allenati sono quelli con almeno una solve
        let mut trained: BTreeMap<CaseSet, BTreeSet<&str>> = BTreeMap::new();
        for session in self.sessions.all().iter().filter(|s| s.kind == SessionKind::Training) {
            let Some(set) = CaseSet::from_name(&session.training.set) else { continue };
            let known = trained.entry(set).or_default();
            known.extend(session.solves().iter().filter(|s| !s.case.is_empty()).map(|s| s.case.as_str()));
        }
        let view = |set: CaseSet, known: usize| AlgView {
            set: set.as_str().to_owned(),
            name: set.name(),
            known,
            total: cases::cases_of(set).len(),
            trained: trained.get(&set).map_or(0, BTreeSet::len),
        };
        let algs = doc.algs.iter().filter_map(|a| CaseSet::from_name(&a.set).map(|set| view(set, a.known))).collect();
        let sets = CaseSet::ALL.into_iter().map(|set| view(set, 0)).collect();

        Ok(ProfilePage {
            name: doc.name.clone(),
            bio: doc.bio.clone(),
            wca_url: wca_url(&doc.wca),
            wca: doc.wca.clone(),
            since: all.dates.iter().copied().min().map(|first| f.date(first, false)).unwrap_or_default(),
            solves: f.count(data.events.iter().map(EventData::n).sum()),
            time: f.span(all.raws.iter().sum()),
            main_cube: doc.main_cube.clone(),
            main_event_name: if main_event.is_empty() { String::new() } else { events::get_event(&main_event).name.to_owned() },
            main_event,
            main_auto,
            events,
            records,
            records_auto,
            showcase_icons: doc.showcase_icons,
            activity,
            activity_total: format!("{} {}", f.plural(year_count, "solve", f.tr("solve", "solves")), f.tr("nell'ultimo anno", "in the last year")),
            streak: ProfileStreak { length: runs.current, longest: runs.longest, active, color: streak_color(runs.current, active) },
            goals,
            goals_total: every_goal.len(),
            algs,
            sets,
        })
    }
}
