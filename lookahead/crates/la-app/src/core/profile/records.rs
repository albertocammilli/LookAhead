//! Profilo → Record: i sette record dell'evento (singolo, mo3, ao5, ao12, ao50, ao100, ao1000),
//! lo storico di ognuno (grafico a gradini e tabella) e i record di tutti gli eventi.

use chrono::{Local, NaiveDateTime};
use la_core::Val;
use la_core::analysis::{PB_KINDS, kind_label};
use la_core::events;
use la_core::model::Lang;
use serde::Serialize;

use super::{Core, Tile, TimePoint, count_ok, local_ms};

/// Il riquadro di un record.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RecordCard {
    pub kind: String,
    pub label: String,
    /// `-` se il record non c'è ancora.
    pub value: String,
    /// "3 set 2026 · 12 giorni fa".
    pub when: String,
    /// "Sessione 2, solve 31 · migliorato 4 volte", oppure quante solve servono.
    pub sub: String,
}

/// Lo storico di un record, in ordine di data.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RecordHistory {
    pub kind: String,
    pub label: String,
    /// I record, dal più vecchio: per il grafico a gradini.
    pub points: Vec<TimePoint>,
    /// Dal più recente: data e ora, tempo, miglioramento, sessione, numero della solve.
    pub rows: Vec<[String; 5]>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AllRecordsRow {
    pub id: String,
    pub event: &'static str,
    /// Un record per statistica, nell'ordine dei riquadri.
    pub cells: Vec<String>,
    pub solves: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RecordsView {
    pub event: String,
    pub event_name: &'static str,
    pub cards: Vec<RecordCard>,
    /// Solve totali dell'evento: quante, i DNF, il tempo e le sessioni.
    pub total: Tile,
    pub histories: Vec<RecordHistory>,
    /// Adesso: i gradini del grafico arrivano fin qui.
    pub now: i64,
    /// Le statistiche delle colonne di `all`.
    pub kinds: Vec<String>,
    pub all: Vec<AllRecordsRow>,
}

impl Core {
    /// I record dell'evento adesso.
    pub fn profile_records(&self, event: &str) -> RecordsView {
        self.profile_records_at(event, Local::now().naive_local())
    }

    pub fn profile_records_at(&self, event: &str, now: NaiveDateTime) -> RecordsView {
        let f = self.fmt();
        let it = f.lang == Lang::It;
        let data = self.collected();
        let histories = Self::histories(&data);
        let ed = self.pick_event(&data, event);
        let event_id = ed.map(|e| e.event.clone()).unwrap_or_default();
        let empty = Vec::new();
        let history = histories.get(&event_id).unwrap_or(&empty);
        let today = now.date();

        let mut cards = Vec::new();
        let mut lists = Vec::new();
        for kind in PB_KINDS {
            let records = history.iter().find(|(k, _)| *k == kind).map_or(&[][..], |(_, r)| r.as_slice());
            let label = kind_label(kind, f.lang);
            let place = |pb: &la_core::analysis::Pb| format!("{}, solve {}", ed.map_or_else(|| "-".to_owned(), |ed| self.session_name(ed, pb.session)), pb.pos + 1);
            cards.push(match records.last() {
                Some(last) => RecordCard {
                    kind: kind.to_string(),
                    label: label.clone(),
                    value: f.time(Val::time(last.value)),
                    when: format!("{}  \u{b7}  {}", f.date(last.date, false), f.ago(last.date, today)),
                    sub: if it {
                        format!("{}  \u{b7}  migliorato {} {}", place(last), records.len(), if records.len() == 1 { "volta" } else { "volte" })
                    } else {
                        format!("{}  \u{b7}  improved {} {}", place(last), records.len(), if records.len() == 1 { "time" } else { "times" })
                    },
                },
                None => RecordCard {
                    kind: kind.to_string(),
                    label: label.clone(),
                    value: "-".to_owned(),
                    when: String::new(),
                    sub: if kind.size() == 1 {
                        String::new()
                    } else if it {
                        format!("servono {} solve di fila in una sessione", kind.size())
                    } else {
                        format!("{} consecutive solves in one session needed", kind.size())
                    },
                },
            });
            let gain = |pb: &la_core::analysis::Pb| pb.prev.map(|prev| f.time(Val::time(prev - pb.value)));
            lists.push(RecordHistory {
                kind: kind.to_string(),
                label,
                points: records
                    .iter()
                    .map(|pb| TimePoint {
                        t: pb.date,
                        v: Some(pb.value),
                        text: f.time(Val::time(pb.value)),
                        note: format!(
                            "{}\n{}",
                            match gain(pb) {
                                Some(gain) => format!("{} {gain}", f.tr("migliorato di", "improved by")),
                                None => f.tr("primo record", "first record").to_owned(),
                            },
                            place(pb)
                        ),
                    })
                    .collect(),
                rows: records
                    .iter()
                    .rev()
                    .map(|pb| {
                        [
                            f.date(pb.date, true),
                            f.time(Val::time(pb.value)),
                            gain(pb).map_or_else(|| f.tr("primo", "first").to_owned(), |gain| format!("\u{2212}{gain}")),
                            ed.map_or_else(|| "-".to_owned(), |ed| self.session_name(ed, pb.session)),
                            (pb.pos + 1).to_string(),
                        ]
                    })
                    .collect(),
            });
        }

        let total = match ed {
            Some(ed) => {
                let used = ed.sessions.iter().filter(|&&id| self.sessions.find(id).is_some_and(|s| !s.stats().is_empty())).count();
                Tile {
                    key: "total",
                    value: f.count(ed.n()),
                    delta: format!("{} DNF", f.count(ed.n() - count_ok(&ed.vals))),
                    sub: format!(
                        "{} {}  \u{b7}  {}",
                        f.span(ed.raws.iter().sum()),
                        f.tr("di risoluzione", "of solving"),
                        f.plural(used, f.tr("sessione", "session"), f.tr("sessioni", "sessions"))
                    ),
                    ..Default::default()
                }
            }
            None => Tile { key: "total", value: "-".to_owned(), ..Default::default() },
        };

        let all = data
            .events
            .iter()
            .map(|e| {
                let history = histories.get(&e.event).unwrap_or(&empty);
                AllRecordsRow {
                    id: e.event.clone(),
                    event: events::get_event(&e.event).name,
                    cells: PB_KINDS
                        .iter()
                        .map(|kind| {
                            history.iter().find(|(k, _)| k == kind).and_then(|(_, r)| r.last()).map_or_else(|| "-".to_owned(), |pb| f.time(Val::time(pb.value)))
                        })
                        .collect(),
                    solves: f.count(e.n()),
                }
            })
            .collect();

        RecordsView {
            event_name: if event_id.is_empty() { "" } else { events::get_event(&event_id).name },
            event: event_id,
            cards,
            total,
            histories: lists,
            now: local_ms(now),
            kinds: PB_KINDS.iter().map(|&k| kind_label(k, f.lang)).collect(),
            all,
        }
    }
}
