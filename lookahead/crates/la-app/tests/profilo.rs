//! Il Profilo: intestazione, riepilogo, record, andamento, confronto e attività su uno storico
//! costruito apposta, con "adesso" fisso (lunedì 16 novembre 2026, mezzogiorno). I numeri attesi
//! sono calcolati a mano, nei commenti accanto a ogni controllo.
//!
//! Lo storico (importato come export di csTimer, così ogni solve ha la sua data):
//! - 3x3, sessione "Gara", 100 solve:
//!   - marzo 2025, giorni 1–10, 4 al giorno: 20.00, 19.90 ... 16.10 (media 18.05);
//!   - 5 settembre 2026: 12 solve 15.00, 15.10, 15.20 a rotazione (media 15.10);
//!   - ottobre 2026, giorni 1–15, 2 al giorno: 14.00, 13.95 ... 12.55 (media 13.275);
//!   - martedì 10 novembre: 10 solve da 12.00, la quarta DNF e la sesta con il +2 (14.00);
//!   - sabato 14 novembre: 11.00, 11.50, 12.00, 12.50, 10.00;
//!   - oggi alle 9: tre solve da 13.00.
//! - 2x2, sessione "Piccolo": sabato 14 novembre, 3.00, 4.00, 5.00, 2.00.

use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
use la_store::db::Db;
use la_app::core::{Core, RangeSpec};
use serde_json::{Value, json};

fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(year, month, day).unwrap().and_hms_opt(hour, minute, 0).unwrap()
}

/// Secondi dall'epoca Unix di un'ora locale.
fn stamp(when: NaiveDateTime) -> i64 {
    Local.from_local_datetime(&when).earliest().unwrap().timestamp()
}

fn now() -> NaiveDateTime {
    at(2026, 11, 16, 12, 0)
}

fn history() -> Core {
    let mut big: Vec<Value> = Vec::new();
    let mut add = |penalty: i64, ms: i64, when: NaiveDateTime| big.push(json!([[penalty, ms], "R U R' U'", "", stamp(when)]));
    for i in 0..40 {
        add(0, 20_000 - 100 * i64::from(i), at(2025, 3, 1 + i / 4, 10, i % 4));
    }
    for i in 0..12 {
        add(0, 15_000 + 100 * i64::from(i % 3), at(2026, 9, 5, 10, i));
    }
    for i in 0..30 {
        add(0, 14_000 - 50 * i64::from(i), at(2026, 10, 1 + i / 2, 10, i % 2));
    }
    for i in 0..10 {
        add(if i == 3 { -1 } else if i == 5 { 2000 } else { 0 }, 12_000, at(2026, 11, 10, 10, i));
    }
    for (i, ms) in [11_000, 11_500, 12_000, 12_500, 10_000].into_iter().enumerate() {
        add(0, ms, at(2026, 11, 14, 10, i as u32));
    }
    for i in 0..3 {
        add(0, 13_000, at(2026, 11, 16, 9, i));
    }
    let small: Vec<Value> = [3000, 4000, 5000, 2000].into_iter().enumerate().map(|(i, ms)| json!([[0, ms], "R U", "", stamp(at(2026, 11, 14, 10, 30 + i as u32))])).collect();
    let session_data = json!({"1": {"name": "Gara", "opt": {}}, "2": {"name": "Piccolo", "opt": {"scrType": "222so"}}});
    let export = json!({"session1": big, "session2": small, "properties": {"sessionData": session_data.to_string()}});

    let mut core = Core::with_db(Db::open_in_memory().unwrap(), None).unwrap();
    core.set_setting("language", json!("it")).unwrap();
    let out = core.import_cstimer(&export.to_string()).unwrap();
    assert_eq!((out.sessions, out.solves), (2, 104));
    core
}

fn tile<'a>(tiles: &'a [la_app::core::Tile], key: &str) -> &'a la_app::core::Tile {
    tiles.iter().find(|t| t.key == key).unwrap_or_else(|| panic!("manca il riquadro {key}"))
}

#[test]
fn senza_solve_niente_si_rompe() {
    let mut core = Core::with_db(Db::open_in_memory().unwrap(), None).unwrap();
    core.set_setting("language", json!("it")).unwrap();
    let head = core.profile_head_at("", now());
    assert_eq!((head.event.as_str(), head.events.len(), head.facts.len(), head.since.as_str()), ("", 0, 0, "Ancora nessuna solve registrata"));
    assert_eq!((head.first_day.as_str(), head.today.as_str(), head.years.len()), ("", "2026-11-16", 0));
    let summary = core.profile_summary_at("", "", "", now());
    assert_eq!((summary.kind, summary.n, summary.label.as_str(), summary.lead.as_str()), ("month", 0, "Novembre 2026", "Questo mese: nessuna solve"));
    assert_eq!(summary.notes, ["Nessuna solve in questo periodo."]);
    assert!(summary.events.is_empty() && summary.insights.is_empty() && summary.hist.is_none() && summary.pbs.is_empty());
    assert_eq!(tile(&summary.tiles, "mean").value, "-");
    let records = core.profile_records_at("", now());
    assert_eq!((records.cards.len(), records.cards[0].value.as_str(), records.all.len(), records.total.value.as_str()), (7, "-", 0, "-"));
    let trend = core.profile_trend_at("", "week", now());
    assert!(trend.tiles.is_empty() && trend.rows.is_empty() && trend.hist.is_none() && trend.chart.single.is_empty());
    let spec = |preset: &str| RangeSpec { preset: preset.to_owned(), ..Default::default() };
    let compare = core.profile_compare_at("", &spec("month"), &spec("prevmonth"), now()).unwrap();
    assert_eq!((compare.n, compare.tiles.len(), compare.tiles[0].value.as_str()), ((0, 0), 6, "-"));
    let activity = core.profile_activity_at("", 0, now());
    assert_eq!((activity.cells.len(), activity.weeks, activity.heading.as_str()), (53 * 7, 53, "0 solve negli ultimi 12 mesi"));
    assert_eq!((activity.streak.length, activity.streak.active, activity.streak.days.as_str()), (0, false, "0 giorni"));
    assert_eq!(activity.streak.notes, ["Una solve oggi per accendere la fiamma.", "Manca 1 giorno al primo colore"]);
    assert!(activity.perf_weekdays.is_none() && activity.perf_hours.is_none());
}

#[test]
fn intestazione() {
    let core = history();
    let head = core.profile_head_at("", now());
    assert_eq!(head.events.iter().map(|e| (e.id.as_str(), e.short, e.count)).collect::<Vec<_>>(), [("333", "3x3", 100), ("222", "2x2", 4)]);
    assert_eq!(head.since, "Cubi dal 1 mar 2025  \u{b7}  2 eventi");
    // tempo: 722.000 + 181.200 + 398.250 + 120.000 + 57.000 + 39.000 + 14.000 ms = 25 min 31 s
    // giorni attivi: 10 + 1 + 15 + 3; serie: oggi sì e ieri no = 1, la più lunga 1–15 ottobre
    let facts: Vec<_> = head.facts.iter().map(|f| (f.key, f.value.as_str(), f.note.as_str())).collect();
    assert_eq!(facts, [("solves", "104", ""), ("time", "25 min", ""), ("days", "29", ""), ("streak", "1 giorno", "record 15")]);
    assert_eq!((head.first_day.as_str(), head.today.as_str(), head.years.clone()), ("2025-03-01", "2026-11-16", vec![2026, 2025]));
    // l'evento chiesto, se esiste; altrimenti quello della sessione aperta
    assert_eq!(core.profile_head_at("222", now()).event, "222");
    assert!(!core.profile_head_at("444", now()).event.is_empty());
}

#[test]
fn riepilogo_del_mese() {
    let core = history();
    let s = core.profile_summary_at("333", "month", "", now());
    assert_eq!((s.kind, s.label.as_str(), s.start.as_str(), s.prev_start.as_str(), s.next_start.as_str()), ("month", "Novembre 2026", "2026-11-01", "2026-10-01", "2026-12-01"));
    assert_eq!((s.n, s.is_current, s.can_next), (22, true, false));

    // 22 solve contro le 30 di ottobre: −26,7%
    let solves = tile(&s.tiles, "solves");
    assert_eq!((solves.value.as_str(), solves.delta.as_str(), solves.good, solves.sub.as_str()), ("22", "\u{2212}27% vs periodo precedente", Some(false), "prima: 30"));
    // novembre: 120 + 57 + 39 + 14 s = 3 min 50 s; ottobre 398,25 s = 6 min 38 s
    let time = tile(&s.tiles, "time");
    assert_eq!((time.value.as_str(), time.sub.as_str()), ("3 min", "prima: 6 min"));
    let days = tile(&s.tiles, "days");
    assert_eq!((days.value.as_str(), days.sub.as_str()), ("3 / 30", "2 sessioni usate"));
    // media del 3x3: (8 × 12.00 + 14.00 + 57.00 + 39.00) / 17 = 12.1176; il solito sono i 180
    // giorni prima del mese (settembre e ottobre): 579.450 / 42 = 13.7964 → 12,2% meglio
    let mean = tile(&s.tiles, "mean");
    assert_eq!((mean.tag.as_str(), mean.value.as_str(), mean.delta.as_str(), mean.good, mean.sub.as_str()), ("3x3", "12.12", "12% meglio del solito", Some(true), "solito 13.79"));
    let pbs = tile(&s.tiles, "pbs");
    assert!(pbs.sub.starts_with("Singolo, mo3, ao5, ao12"), "{}", pbs.sub);

    assert_eq!(s.lead, "Da notare");
    // sotto 13.7964: le 8 da 12.00, le 5 di sabato e le 3 di oggi = 16 su 17; il 2x2 ha meno di 5 solve
    assert_eq!(s.notes[0], "sul 3x3 **16 solve** sotto la tua media abituale (94%)");
    assert!(s.notes.contains(&"giornata più attiva: **martedì 10 novembre 2026** con 10 solve".to_owned()), "{:?}", s.notes);
    assert_eq!(s.notes.last().unwrap(), "DNF: 1 (5%), +2: 1");
    assert!(s.notes.iter().all(|n| !n.contains("2x2")));

    // tabella per evento: 3x3 e 2x2, nell'ordine degli eventi
    assert_eq!(s.events.iter().map(|e| e.name).collect::<Vec<_>>(), ["3x3", "2x2"]);
    let cube = &s.events[0];
    assert_eq!((cube.cells[0].as_str(), cube.cells[1].as_str(), cube.cells[4].as_str(), cube.single_pb), ("18", "12.12", "10.00", true));
    assert_eq!((cube.vs.as_str(), cube.vs_good), ("+12%", Some(true)));
    let small = &s.events[1];
    // 2x2: media 3.50, mediana 3.50, singolo 2.00; con meno di 5 solve niente confronto
    assert_eq!((small.cells[0].as_str(), small.cells[1].as_str(), small.cells[2].as_str(), small.cells[4].as_str(), small.vs.as_str(), small.vs_good), ("4", "3.50", "3.50", "2.00", "-", None));

    // attività: un valore per giorno del mese
    assert_eq!(s.activity.values.len(), 30);
    assert_eq!((s.activity.values[9], s.activity.values[13], s.activity.values[15], s.activity.values[0]), (Some(10.0), Some(9.0), Some(3.0), Some(0.0)));
    assert_eq!((s.activity.labels[9].as_str(), s.activity.titles[9].as_str(), s.activity.texts[9].as_str()), ("10", "martedì 10 novembre 2026", "10"));

    // distribuzione: il periodo (17 tempi) e il solito (42), con la media del periodo
    let hist = s.hist.as_ref().expect("c'è la distribuzione");
    assert_eq!(s.hist_event, "3x3");
    assert_eq!(hist.groups.iter().map(|g| (g.label.as_str(), g.color, g.n)).collect::<Vec<_>>(), [("periodo", "accent", 17), ("solito", "muted", 42)]);
    assert_eq!(hist.ticks.len(), hist.bins.len() + 1);
    for group in &hist.groups {
        assert_eq!(group.counts.iter().sum::<u64>() as usize, group.n);
        assert!((group.shares.iter().sum::<f64>() - 100.0).abs() < 1e-9);
    }
    assert_eq!((hist.markers.len(), hist.markers[0].label.as_str(), hist.markers[0].text.as_str()), (1, "media periodo", "12.12"));
    assert!(hist.markers[0].at > 0.0 && hist.markers[0].at < 1.0);

    // record battuti: il singolo del 3x3 è sceso da 12.55 a 12.00, 11.00 e 10.00
    let single = s.pbs.iter().find(|r| r.event == "3x3" && r.kind == "Singolo").unwrap();
    assert_eq!((single.value.as_str(), single.before.as_str(), single.gain.as_str(), single.times, single.last.as_str()), ("10.00", "12.55", "\u{2212}2.55", 3, "14 nov 2026, 10:04"));
    // quello del 2x2 è nato nel periodo: 3.00, poi 2.00
    let small = s.pbs.iter().find(|r| r.event == "2x2" && r.kind == "Singolo").unwrap();
    assert_eq!((small.value.as_str(), small.before.as_str(), small.gain.as_str(), small.times), ("2.00", "primo", "-", 2));

    // le frasi: al massimo quattro per famiglia, dalla più forte
    assert_eq!(s.insights_event, "3x3");
    assert!(s.insights.iter().all(|g| !g.items.is_empty() && g.items.len() <= 4));
}

#[test]
fn riepilogo_periodi_vuoti_e_navigazione() {
    let core = history();
    // aprile 2025: niente, ma a marzo c'erano 40 solve
    let april = core.profile_summary_at("333", "month", "2025-04-20", now());
    assert_eq!((april.n, april.start.as_str(), april.lead.as_str(), april.can_next, april.is_current), (0, "2025-04-01", "A aprile 2025: nessuna solve", true, false));
    assert_eq!(april.notes, ["Nessuna solve in questo periodo. Nel periodo precedente (marzo 2025) ne avevi fatte 40."]);
    assert!(april.events.is_empty() && april.pbs.is_empty() && april.hist.is_none());
    assert_eq!(tile(&april.tiles, "solves").delta, "\u{2212}100% vs periodo precedente");
    // ieri: una frase sua
    let yesterday = core.profile_summary_at("333", "day", "2026-11-15", now());
    assert_eq!((yesterday.lead.as_str(), yesterday.label.as_str(), yesterday.can_next), ("Ieri: nessuna solve", "Domenica 15 novembre 2026", true));
    assert_eq!(tile(&yesterday.tiles, "days").value, "no");
    // oggi: 24 ore, le tre solve alle 9
    let today = core.profile_summary_at("333", "day", "", now());
    assert_eq!((today.n, today.activity.values.len(), today.activity.values[9], today.activity.titles[9].as_str()), (3, 24, Some(3.0), "ore 9:00\u{2013}9:59"));
    assert_eq!((tile(&today.tiles, "days").value.as_str(), today.can_next), ("sì", false));
    // la settimana comincia di lunedì; quella scorsa ha le solve di martedì e sabato
    let week = core.profile_summary_at("333", "week", "2026-11-12", now());
    assert_eq!((week.start.as_str(), week.next_start.as_str(), week.n, week.label.as_str()), ("2026-11-09", "2026-11-16", 19, "9\u{2013}15 novembre 2026"));
    assert_eq!(week.activity.labels, ["lun", "mar", "mer", "gio", "ven", "sab", "dom"]);
    // l'anno: dodici mesi
    let year = core.profile_summary_at("222", "year", "2025-06-01", now());
    assert_eq!((year.start.as_str(), year.n, year.activity.values.len(), year.activity.values[2], year.activity.titles[2].as_str()), ("2025-01-01", 40, 12, Some(40.0), "marzo 2025"));
    // il 2x2 non ha solve nel 2025: la media è dell'evento con più solve nel periodo
    assert_eq!(tile(&year.tiles, "mean").tag, "3x3");
    // in inglese
    let mut english = history();
    english.set_setting("language", json!("en")).unwrap();
    let s = english.profile_summary_at("333", "month", "2025-04-20", now());
    assert_eq!((s.lead.as_str(), s.notes[0].as_str()), ("April 2025: no solves", "No solves this period. In the previous period (March 2025), you completed 40."));
}

#[test]
fn record() {
    let core = history();
    let r = core.profile_records_at("333", now());
    assert_eq!((r.event.as_str(), r.event_name), ("333", "3x3"));
    assert_eq!(r.cards.iter().map(|c| c.kind.as_str()).collect::<Vec<_>>(), ["single", "mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"]);
    // singolo: 40 record a marzo (sempre più veloce), 1 a settembre, 30 a ottobre, 12.00,
    // 11.00 e 10.00 a novembre = 74; l'ultimo è la solve numero 97, due giorni fa
    let single = &r.cards[0];
    assert_eq!((single.label.as_str(), single.value.as_str(), single.when.as_str()), ("Singolo", "10.00", "14 nov 2026  \u{b7}  2 giorni fa"));
    assert_eq!(single.sub, "Gara, solve 97  \u{b7}  migliorato 74 volte");
    let last = &r.cards[6];
    assert_eq!((last.value.as_str(), last.when.as_str(), last.sub.as_str()), ("-", "", "servono 1000 solve di fila in una sessione"));
    // ao100: una sola finestra di 100 solve
    assert_eq!(r.cards[5].sub, "Gara, solve 100  \u{b7}  migliorato 1 volta");

    // 100 solve, 1 DNF, 1.517.450 ms = 25 min 17 s, una sessione
    assert_eq!((r.total.value.as_str(), r.total.delta.as_str(), r.total.sub.as_str()), ("100", "1 DNF", "25 min di risoluzione  \u{b7}  1 sessione"));

    let history = &r.histories[0];
    assert_eq!((history.kind.as_str(), history.points.len(), history.rows.len()), ("single", 74, 74));
    assert_eq!(history.rows[0], ["14 nov 2026, 10:04", "10.00", "\u{2212}1.00", "Gara", "97"].map(String::from));
    assert_eq!(history.rows[73], ["1 mar 2025, 10:00", "20.00", "primo", "Gara", "1"].map(String::from));
    let (first, newest) = (&history.points[0], &history.points[73]);
    assert_eq!((first.v, first.text.as_str(), first.note.as_str()), (Some(20_000), "20.00", "primo record\nGara, solve 1"));
    assert_eq!((newest.v, newest.note.as_str()), (Some(10_000), "migliorato di 1.00\nGara, solve 97"));
    assert_eq!(newest.t, stamp(at(2026, 11, 14, 10, 4)) * 1000);
    assert!(history.points.windows(2).all(|w| w[0].t <= w[1].t && w[0].v > w[1].v));
    assert_eq!(r.now, stamp(now()) * 1000);
    assert!(r.histories[6].points.is_empty() && r.histories[6].rows.is_empty() && r.histories[6].top.is_empty());

    // classifica dei migliori (PB, PB2, PB3...): singolo ha 20 voci (da 10.00 a 12.00)
    assert_eq!(history.top.len(), 20);
    assert_eq!(history.top[0], ["PB", "10.00", "-", "14 nov 2026, 10:04", "Gara", "97"].map(String::from));
    assert_eq!(history.top[1], ["PB2", "11.00", "+1.00", "14 nov 2026, 10:00", "Gara", "93"].map(String::from));
    assert_eq!(history.top[2], ["PB3", "11.50", "+1.50", "14 nov 2026, 10:01", "Gara", "94"].map(String::from));
    // PB4 è la prima delle 12.00 (10 novembre, solve 83), prima della 12.00 del 14 novembre (solve 95)
    assert_eq!(history.top[3], ["PB4", "12.00", "+2.00", "10 nov 2026, 10:00", "Gara", "83"].map(String::from));
    assert_eq!(history.top[4], ["PB5", "12.00", "+2.00", "10 nov 2026, 10:01", "Gara", "84"].map(String::from));
    // mo3 e ao5: almeno PB..PB5, con PB che coincide con la scheda in alto
    for (idx, expected_len) in [(1, 20), (2, 20), (3, 20), (4, 20), (5, 1)] {
        assert_eq!(r.histories[idx].top.len(), expected_len);
        assert_eq!(r.histories[idx].top[0][0], "PB");
        assert_eq!(r.histories[idx].top[0][1], r.cards[idx].value);
        assert_eq!(r.histories[idx].top[0][2], "-");
        if expected_len >= 2 {
            assert_eq!(r.histories[idx].top[1][0], "PB2");
            assert!(r.histories[idx].top[1][2].starts_with('+'));
        }
    }

    // tutti gli eventi: il 2x2 ha singolo 2.00 e mo3 (4 + 5 + 2) / 3 = 3.67
    assert_eq!(r.kinds, ["Singolo", "mo3", "ao5", "ao12", "ao50", "ao100", "ao1000"]);
    assert_eq!(r.all.iter().map(|row| (row.event, row.cells[0].as_str(), row.solves.as_str())).collect::<Vec<_>>(), [("3x3", "10.00", "100"), ("2x2", "2.00", "4")]);
    assert_eq!((r.all[1].cells[1].as_str(), r.all[1].cells[2].as_str(), r.all[1].cells.len()), ("3.67", "-", 7));
    // un altro evento: i suoi record (2x2 ha 4 singoli e 2 mo3)
    let small = core.profile_records_at("222", now());
    assert_eq!((small.cards[0].value.as_str(), small.cards[0].sub.as_str()), ("2.00", "Piccolo, solve 4  \u{b7}  migliorato 2 volte"));
    assert_eq!(small.histories[0].top.iter().map(|t| (t[0].as_str(), t[1].as_str(), t[2].as_str())).collect::<Vec<_>>(), [
        ("PB", "2.00", "-"),
        ("PB2", "3.00", "+1.00"),
        ("PB3", "4.00", "+2.00"),
        ("PB4", "5.00", "+3.00"),
    ]);
    assert_eq!(small.histories[1].top.iter().map(|t| (t[0].as_str(), t[1].as_str())).collect::<Vec<_>>(), [
        ("PB", "3.67"),
        ("PB2", "4.00"),
    ]);
    assert!(small.histories[2].top.is_empty());
}

#[test]
fn andamento() {
    let core = history();
    let t = core.profile_trend_at("333", "month", now());
    assert_eq!((t.event.as_str(), t.group), ("333", "month"));
    // ultimi 30 giorni: i 17 tempi di novembre (12.1176) contro ottobre (13.275): 8,7% meglio
    let recent = tile(&t.tiles, "recent");
    assert_eq!((recent.value.as_str(), recent.delta.as_str(), recent.good, recent.sub.as_str()), ("12.11", "9% meglio dei 30 giorni prima", Some(true), "17 solve  \u{b7}  prima 13.27"));
    // tendenza: retta su (marzo 2025, 18.05), (settembre, 15.10), (ottobre, 13.28), (novembre,
    // 12.12) con i mesi come ascisse 0, 18, 19, 20: −67.817,5 / 272,75 = −248,6 ms al mese
    let slope = tile(&t.tiles, "slope");
    assert_eq!((slope.value.as_str(), slope.delta.as_str(), slope.good), ("\u{2212}0.24 al mese", "stai migliorando", Some(true)));
    // periodo migliore tra i mesi con almeno 30 tempi: ottobre (novembre ne ha 17)
    let best = tile(&t.tiles, "best");
    assert_eq!((best.value.as_str(), best.delta.as_str(), best.sub.as_str()), ("13.28", "ottobre 2026", "media su 30 solve"));
    // ultimi 12 mesi: 785.450 / 59 = 13.3127 contro marzo 2025 (18.05): 26,2% meglio
    let year = tile(&t.tiles, "year");
    assert_eq!((year.value.as_str(), year.delta.as_str(), year.good, year.sub.as_str()), ("13.31", "26% meglio dell'anno prima", Some(true), "59 solve  \u{b7}  anno prima 18.05"));

    // media, mediana e miglior singolo: un punto per mese con solve
    assert_eq!(t.means.iter().map(|s| (s.label.as_str(), s.style, s.color, s.points.len())).collect::<Vec<_>>(), [("media", "line+dots", "accent", 4), ("mediana", "line", "ao50", 4), ("miglior singolo", "dots", "pb", 4)]);
    let november = t.means[0].points.last().unwrap();
    assert_eq!((november.v, november.text.as_str(), november.note.as_str()), (Some(12_120), "12.12", "18 solve  \u{b7}  novembre 2026"));
    // il punto sta a metà del mese
    assert_eq!(november.t, (stamp(at(2026, 11, 1, 0, 0)) + stamp(at(2026, 12, 1, 0, 0))) * 500);
    assert_eq!(t.means[2].points[0].v, Some(16_100));
    // tra marzo 2025 e settembre 2026 la linea si interrompe: più di 45 giorni
    assert_eq!(t.means[0].gap, 45 * 86_400_000);
    let trend = t.trend.as_ref().expect("con quattro mesi c'è la retta");
    assert!(trend.label.starts_with("tendenza \u{2212}") && trend.label.ends_with(" al mese"), "{}", trend.label);
    assert_eq!((trend.style, trend.points.len(), trend.points[0].t, trend.points[1].t), ("dash", 2, t.means[0].points[0].t, november.t));
    assert!(trend.points[0].v > trend.points[1].v);

    // tutte le solve in fila, con ao5, ao12, ao50 e ao100
    assert_eq!((t.chart.single.len(), t.chart.dnf.clone(), t.chart.dates.len()), (100, vec![85], 100));
    assert_eq!(t.chart.averages.iter().map(|(name, values)| (name.as_str(), values.len())).collect::<Vec<_>>(), [("ao5", 100), ("ao12", 100), ("ao50", 100), ("ao100", 100)]);
    assert_eq!(t.chart.pb.len(), 74);

    // solve per mese, da marzo 2025 a novembre 2026, con i mesi vuoti
    assert_eq!(t.counts.values.len(), 21);
    assert_eq!((t.counts.labels[0].as_str(), t.counts.titles[0].as_str(), t.counts.values[0], t.counts.extra[0].as_str()), ("mar 25", "marzo 2025", Some(40.0), "media 18.05"));
    assert_eq!((t.counts.values[1], t.counts.extra[1].as_str(), t.counts.texts[1].as_str()), (Some(0.0), "nessuna solve", "0"));
    assert_eq!((t.counts.labels[20].as_str(), t.counts.values[20], t.counts.extra[20].as_str()), ("nov 26", Some(18.0), "media 12.12"));

    // distribuzione per anno: 2025 (40 tempi) e 2026 (59)
    let hist = t.hist.as_ref().unwrap();
    assert_eq!(hist.groups.iter().map(|g| (g.label.as_str(), g.color, g.n)).collect::<Vec<_>>(), [("2025", "ao50", 40), ("2026", "accent", 59)]);

    // dettaglio, dal più recente: novembre 12.12 contro ottobre 13.28 = −1.16
    assert_eq!(t.rows.len(), 4);
    let row = &t.rows[0];
    assert_eq!((row.cells.len(), row.cells[0].as_str(), row.cells[1].as_str(), row.cells[2].as_str(), row.cells[3].as_str(), row.good), (11, "novembre 2026", "18", "12.12", "\u{2212}1.16", Some(true)));
    // ottobre: mediana 13.275 → 13.27, miglior singolo 12.55, 6 min di risoluzione
    assert_eq!((t.rows[1].cells[4].as_str(), t.rows[1].cells[6].as_str(), t.rows[1].cells[10].as_str()), ("13.27", "12.55", "6 min"));
    assert_eq!((t.rows[3].cells[0].as_str(), t.rows[3].cells[3].as_str(), t.rows[3].good), ("marzo 2025", "-", None));

    // per settimana: quella del 9 novembre e quella di oggi; per anno due righe
    let weekly = core.profile_trend_at("333", "week", now());
    assert_eq!((weekly.rows[0].cells[0].as_str(), weekly.rows[0].cells[1].as_str(), weekly.rows[1].cells[0].as_str(), weekly.rows[1].cells[1].as_str()), ("16\u{2013}22 novembre 2026", "3", "9\u{2013}15 novembre 2026", "15"));
    assert_eq!(weekly.counts.labels.last().unwrap(), "16/11");
    let yearly = core.profile_trend_at("333", "year", now());
    assert_eq!((yearly.rows.len(), yearly.counts.labels.clone(), yearly.trend.is_none()), (2, vec!["2025".to_owned(), "2026".to_owned()], true));
    // poche solve: niente tendenza, niente distribuzione
    let small = core.profile_trend_at("222", "month", now());
    assert_eq!((tile(&small.tiles, "slope").value.as_str(), tile(&small.tiles, "best").sub.as_str(), small.hist.is_none(), small.trend.is_none()), ("-", "pochi dati per periodo", true, true));
}

#[test]
fn andamento_in_un_periodo() {
    let core = history();
    let spec = |preset: &str| RangeSpec { preset: preset.to_owned(), ..Default::default() };
    let custom = |from: &str, to: &str| RangeSpec { preset: "custom".to_owned(), from: from.to_owned(), to: to.to_owned() };
    // tutto lo storico (anche senza scelta) è l'andamento di sempre, dalla prima solve a oggi
    let all = core.profile_trend_in_at("333", "month", &spec("all"), now()).unwrap();
    assert_eq!(all, core.profile_trend_at("333", "month", now()));
    assert_eq!(core.profile_trend_in_at("333", "month", &spec(""), now()).unwrap(), all);
    assert_eq!((all.range.preset.as_str(), all.range.from.as_str(), all.range.to.as_str(), all.first_solve), ("all", "2025-03-01", "2026-11-16", 0));

    // ultimi 90 giorni: dal 19 agosto, fuori le 40 solve di marzo 2025
    let t = core.profile_trend_in_at("333", "month", &spec("last90"), now()).unwrap();
    assert_eq!((t.range.from.as_str(), t.range.to.as_str(), t.range.label.as_str()), ("2026-08-19", "2026-11-16", "19 ago 2026 \u{2013} 16 nov 2026"));
    assert_eq!((t.first_solve, t.chart.single.len(), t.chart.dates.len(), t.chart.dnf.clone()), (40, 60, 60, vec![45]));
    assert!(t.chart.averages.iter().all(|(_, v)| v.len() == 60));
    // le medie restano quelle delle sessioni intere: la prima ao5 dell'intervallo c'è già
    assert!(t.chart.averages.iter().find(|(k, _)| k == "ao5").unwrap().1[0].is_some());
    // i record sono quelli veri: 74 in tutto, 34 dopo marzo 2025
    assert_eq!((t.chart.pb.len(), t.chart.pb[0]), (34, 0));
    // settembre, ottobre e novembre
    assert_eq!(t.rows.iter().map(|r| r.cells[0].as_str()).collect::<Vec<_>>(), ["novembre 2026", "ottobre 2026", "settembre 2026"]);
    assert_eq!(t.periods.len(), 3);
    assert_eq!(t.counts.labels, ["set 26", "ott 26", "nov 26"]);
    // senza marzo 2025 la distribuzione ha un anno solo
    let hist = t.hist.as_ref().unwrap();
    assert_eq!(hist.groups.iter().map(|g| (g.label.as_str(), g.n)).collect::<Vec<_>>(), [("2026", 59)]);
    // i riquadri da adesso non cambiano; il periodo migliore è dell'intervallo
    for key in ["recent", "slope", "year"] {
        assert_eq!(tile(&t.tiles, key), tile(&all.tiles, key), "{key}");
    }
    assert_eq!(tile(&t.tiles, "best").delta, "ottobre 2026");

    // un giorno solo con tre 13.00: nessun record vero, anche se è la prima solve dell'intervallo
    let today = core.profile_trend_in_at("333", "day", &custom("2026-11-16", "2026-11-16"), now()).unwrap();
    assert_eq!((today.first_solve, today.chart.single.len(), today.chart.pb.len(), today.rows.len()), (97, 3, 0, 1));
    // date al contrario: si scambiano
    let back = core.profile_trend_in_at("333", "month", &custom("2026-11-16", "2026-08-19"), now()).unwrap();
    assert_eq!((back.range.from.as_str(), back.rows.len()), ("2026-08-19", 3));
    // un intervallo senza solve: niente periodi, niente grafici, e nessun errore
    let empty = core.profile_trend_in_at("333", "month", &custom("2024-01-01", "2024-12-31"), now()).unwrap();
    assert!(empty.rows.is_empty() && empty.periods.is_empty() && empty.chart.single.is_empty() && empty.hist.is_none() && empty.trend.is_none());
    assert_eq!((tile(&empty.tiles, "best").value.as_str(), tile(&empty.tiles, "recent").value.as_str()), ("-", "12.11"));
    // date che non si leggono
    assert!(core.profile_trend_in_at("333", "month", &custom("ieri", "oggi"), now()).is_err());
}

#[test]
fn confronto() {
    let core = history();
    let spec = |preset: &str| RangeSpec { preset: preset.to_owned(), ..Default::default() };
    let custom = |from: &str, to: &str| RangeSpec { preset: "custom".to_owned(), from: from.to_owned(), to: to.to_owned() };
    let c = core.profile_compare_at("333", &spec("month"), &spec("prevmonth"), now()).unwrap();
    assert_eq!((c.a.from.as_str(), c.a.to.as_str(), c.a.label.as_str()), ("2026-11-01", "2026-11-16", "1 nov 2026 \u{2013} 16 nov 2026"));
    assert_eq!((c.b.from.as_str(), c.b.to.as_str(), c.b.label.as_str(), c.b.preset.as_str()), ("2026-10-01", "2026-10-31", "1 ott 2026 \u{2013} 31 ott 2026", "prevmonth"));
    assert_eq!((c.n, c.empty.as_str()), ((18, 30), ""));
    // media 12.12 contro 13.28: −1.16, (13280 − 12120) / 13280 = 8,7%
    assert_eq!(c.tiles.iter().map(|t| t.key).collect::<Vec<_>>(), ["mean", "median", "best", "ao5", "ao12", "sd"]);
    let mean = tile(&c.tiles, "mean");
    assert_eq!((mean.value.as_str(), mean.delta.as_str(), mean.good, mean.sub.as_str()), ("12.12", "\u{2212}1.16  (9% meglio)", Some(true), "B: 13.28"));
    // singolo 10.00 contro 12.55: 2.55 / 12.55 = 20,3%
    let best = tile(&c.tiles, "best");
    assert_eq!((best.value.as_str(), best.delta.as_str(), best.sub.as_str()), ("10.00", "\u{2212}2.55  (20% meglio)", "B: 12.55"));
    // novembre è meno regolare di ottobre: la differenza della σ è rossa
    assert_eq!(tile(&c.tiles, "sd").good, Some(false));

    let row = |label: &str| c.rows.iter().find(|r| r.label == label).unwrap_or_else(|| panic!("manca la riga {label}"));
    assert_eq!((row("Solve").a.as_str(), row("Solve").b.as_str(), row("Solve").diff.as_str()), ("18", "30", ""));
    assert_eq!((row("Giorni attivi").a.as_str(), row("Giorni attivi").b.as_str()), ("3", "15"));
    // 1 DNF su 18 = 5,6%
    assert_eq!((row("DNF").a.as_str(), row("DNF").b.as_str(), row("+2").a.as_str(), row("+2").b.as_str()), ("1 (6%)", "0 (0%)", "1", "0"));
    assert_eq!((row("Peggior singolo").a.as_str(), row("Peggior singolo").b.as_str(), row("Peggior singolo").good), ("14.00", "14.00", Some(true)));
    assert_eq!((row("Miglior singolo").diff.as_str(), row("Miglior singolo").good), ("\u{2212}2.55  (20% meglio)", Some(true)));
    assert_eq!((row("Tempo di risoluzione").a.as_str(), row("Tempo di risoluzione").b.as_str()), ("3 min", "6 min"));
    // l'unica ao100 dello storico finisce con l'ultima solve, che è di novembre
    assert!(row("Miglior ao100").a != "-" && row("Miglior ao100").b == "-" && row("Miglior ao100").diff.is_empty());
    let labels: Vec<&str> = c.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels[..18], ["Solve", "Giorni attivi", "DNF", "+2", "Miglior singolo", "Peggior singolo", "Media", "Media con esclusione 5%", "Mediana", "Deviazione standard", "1° quartile", "3° quartile", "Miglior ao5", "Miglior ao12", "Miglior ao100", "Coeff. di variazione", "Costanza (±10% mediana)", "Tempo di risoluzione"]);
    // sei soglie sub-X, con la differenza in punti
    let subs: Vec<_> = c.rows.iter().filter(|r| r.label.starts_with("sub-")).collect();
    assert_eq!(subs.len(), 6);
    assert!(subs.iter().all(|r| r.diff.ends_with(" punti") && r.good.is_some() && r.a.ends_with('%')), "{subs:?}");
    // sotto 13: in novembre tutte tranne il +2 (13 delle 17... le tre da 13.00 non sono sotto):
    // 8 + 5 = 13 su 17 = 76%; in ottobre da 12.95 in giù: 9 su 30 = 30%
    let sub13 = row("sub-13");
    assert_eq!((sub13.a.as_str(), sub13.b.as_str(), sub13.diff.as_str(), sub13.good), ("76%", "30%", "+46 punti", Some(true)));

    assert_eq!(c.hist.groups.iter().map(|g| (g.label.as_str(), g.color, g.n)).collect::<Vec<_>>(), [("A \u{b7} 1 nov 2026 \u{2013} 16 nov 2026", "accent", 17), ("B \u{b7} 1 ott 2026 \u{2013} 31 ott 2026", "ao100", 30)]);

    // "il periodo prima di A, della stessa durata": 16–31 ottobre, senza solve
    let previous = core.profile_compare_at("333", &spec("month"), &spec("prev"), now()).unwrap();
    assert_eq!((previous.b.from.as_str(), previous.b.to.as_str(), previous.n), ("2026-10-16", "2026-10-31", (18, 0)));
    assert_eq!(previous.empty, "Nessuna solve di 3x3 nel periodo B: scegli altre date.");
    assert_eq!((tile(&previous.tiles, "mean").delta.as_str(), tile(&previous.tiles, "mean").good, tile(&previous.tiles, "mean").sub.as_str()), ("", None, "B: -"));
    let both = core.profile_compare_at("333", &custom("2026-01-01", "2026-01-31"), &spec("prev"), now()).unwrap();
    assert_eq!(both.empty, "Nessuna solve di 3x3 nel periodo A e nel periodo B: scegli altre date.");
    assert_eq!((both.b.from.as_str(), both.b.to.as_str()), ("2025-12-01", "2025-12-31"));

    // le scelte rapide, con oggi lunedì 16 novembre 2026
    let range = |preset: &str| {
        let view = core.profile_compare_at("333", &spec(preset), &spec("all"), now()).unwrap();
        (view.a.from, view.a.to)
    };
    let days = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    assert_eq!(range("last7"), days("2026-11-10", "2026-11-16"));
    assert_eq!(range("last30"), days("2026-10-18", "2026-11-16"));
    assert_eq!(range("last90"), days("2026-08-19", "2026-11-16"));
    assert_eq!(range("week"), days("2026-11-16", "2026-11-16"));
    assert_eq!(range("prevweek"), days("2026-11-09", "2026-11-15"));
    assert_eq!(range("month"), days("2026-11-01", "2026-11-16"));
    assert_eq!(range("prevmonth"), days("2026-10-01", "2026-10-31"));
    assert_eq!(range("year"), days("2026-01-01", "2026-11-16"));
    assert_eq!(range("prevyear"), days("2025-01-01", "2025-12-31"));
    assert_eq!(range("all"), days("2025-03-01", "2026-11-16"));

    // date scritte a mano: al contrario si scambiano, sbagliate sono un errore
    let swapped = core.profile_compare_at("333", &custom("2026-11-14", "2026-11-10"), &spec("all"), now()).unwrap();
    assert_eq!((swapped.a.from.as_str(), swapped.a.to.as_str(), swapped.n), ("2026-11-10", "2026-11-14", (15, 100)));
    assert_eq!(core.profile_compare_at("333", &custom("boh", "2026-11-10"), &spec("all"), now()).err().as_deref(), Some("Data non valida"));
}

#[test]
fn attivita() {
    let core = history();
    let a = core.profile_activity_at("333", 0, now());
    // dal 17 novembre 2025 (un lunedì) a oggi: 12 + 30 + 10 + 5 + 3 del 3x3 e 4 del 2x2
    assert_eq!((a.year, a.heading.as_str(), a.weeks, a.cells.len()), (0, "64 solve negli ultimi 12 mesi", 53, 371));
    assert_eq!((a.cells[0].date.as_str(), a.cells[0].outside, a.cells[364].date.as_str(), a.cells[364].outside, a.cells[365].outside), ("2025-11-17", false, "2026-11-16", false, true));
    let cell = |date: &str| a.cells.iter().find(|c| c.date == date).unwrap();
    let saturday = cell("2026-11-14");
    assert_eq!((saturday.count, saturday.title.as_str(), saturday.detail.clone()), (9, "sabato 14 novembre 2026", vec![("3x3", "5".to_owned()), ("2x2", "4".to_owned())]));
    // i giorni attivi hanno 2 solve (quindici volte), 3, 9, 10 e 12: i quartili sono tutti 2
    assert_eq!((cell("2026-10-01").level, cell("2026-11-16").level, cell("2026-11-10").level, cell("2026-11-11").level), (1, 4, 4, 0));
    assert_eq!((cell("2026-11-16").count, cell("2026-11-16").future), (3, false));
    // un mese ha l'etichetta sulla prima colonna che comincia nei suoi primi sette giorni: il 17
    // novembre 2025 non lo è, il primo dicembre (terza colonna) sì
    assert_eq!(a.months[0], (2, "dic".to_owned()));
    assert_eq!(a.months.iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["dic", "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov"]);
    assert_eq!(a.weekday_labels, ["lun", "mar", "mer", "gio", "ven", "sab", "dom"]);

    // la serie: oggi sì, ieri no; al prossimo colore (3 giorni) ne mancano 2
    assert_eq!((a.streak.length, a.streak.active, a.streak.color, a.streak.days.as_str()), (1, true, "#ffd54f", "1 giorno"));
    assert_eq!(a.streak.notes, ["Mancano 2 giorni al prossimo colore"]);

    // 19 giorni attivi su 365 = 5,2%; 64 / 19 = 3,4 solve per giorno attivo
    let values: Vec<_> = a.tiles.iter().map(|t| (t.key, t.value.as_str(), t.sub.as_str())).collect();
    assert_eq!(
        values,
        [
            ("n", "64", "tutti gli eventi"),
            ("days", "19", "su 365 giorni (5%)"),
            ("long", "15 g", "fino al 15 ottobre 2026"),
            ("avg", "3", "media nei giorni con almeno una solve"),
            ("top", "12", "sabato 5 settembre 2026"),
        ]
    );

    // per giorno della settimana: lun 4 + 3, mar 4 + 10, mer 4, gio 6, ven 4, sab 12 + 4 + 9, dom 4
    assert_eq!(a.weekdays.values, [7.0, 14.0, 4.0, 6.0, 4.0, 25.0, 4.0].map(Some));
    assert_eq!((a.weekdays.labels[5].as_str(), a.weekdays.titles[5].as_str(), a.weekdays.texts[5].as_str()), ("sab", "Sabato", "25"));
    let mut hours = [Some(0.0); 24];
    (hours[9], hours[10]) = (Some(3.0), Some(61.0));
    assert_eq!(a.hours.values, hours);
    assert_eq!(a.hours.titles[10], "ore 10:00\u{2013}10:59");

    // rendimento del 3x3: sette giorni e 24 ore; dove ci sono meno di 15 solve non c'è la barra
    let (by_day, by_hour) = (a.perf_weekdays.as_ref().unwrap(), a.perf_hours.as_ref().unwrap());
    assert_eq!((a.perf_event, by_day.values.len(), by_hour.values.len()), ("3x3", 7, 24));
    assert_eq!((by_hour.values[9], by_hour.texts[9].as_str(), by_hour.extra[9].as_str()), (None, "poche solve", "3 solve"));
    assert!(by_hour.values[10].is_some() && by_hour.texts[10].ends_with('%'));
    assert_eq!(by_day.titles[0], "Lunedì");

    // un anno intero: il 2025 comincia di mercoledì, la prima colonna parte da lunedì 30 dicembre
    let year = core.profile_activity_at("333", 2025, now());
    assert_eq!((year.heading.as_str(), year.weeks, year.cells[0].date.as_str(), year.cells[0].outside, year.cells[2].date.as_str(), year.cells[2].outside), ("40 solve nel 2025", 53, "2024-12-30", true, "2025-01-01", false));
    assert_eq!(year.months[0], (0, "gen".to_owned()));
    // 10 giorni attivi su 365 = 2,7%; la serie più lunga resta quella di tutto lo storico
    assert_eq!((tile(&year.tiles, "days").sub.as_str(), tile(&year.tiles, "long").value.as_str(), tile(&year.tiles, "avg").value.as_str()), ("su 365 giorni (3%)", "15 g", "4"));
    assert_eq!(year.weekdays.values.iter().flatten().sum::<f64>(), 40.0);
    // l'anno in corso: i giorni dopo oggi sono futuri, e i giorni del periodo arrivano a oggi
    let current = core.profile_activity_at("333", 2026, now());
    let future = current.cells.iter().find(|c| c.date == "2026-11-17").unwrap();
    assert_eq!((future.future, future.outside, future.count), (true, false, 0));
    // 19 giorni attivi sui 320 dal primo gennaio a oggi = 5,9%
    assert_eq!(tile(&current.tiles, "days").sub, "su 320 giorni (6%)");
}
