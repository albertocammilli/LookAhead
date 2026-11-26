//! Statistiche → Analisi (Insights): rendimento relativo per giorno e per ora più quattro
//! quadranti di segnali brevi e leggibili (ritmo e orari, sedute e costanza, progressi e
//! traguardi, penalità e trainer). I test statistici usano lo stesso rigore di
//! `la_core::insights` (Welch, p < 0,01, effetto >= 1,5 punti) ma con stati in più e righe
//! compatte (`etichetta` + `valore`).

use chrono::{Duration, Local, NaiveDateTime};
use la_core::analysis::{
    EventData, Period, describe, group_stats, monthly_slope, relative_performance, relative_speed, weekday_short, weekdays,
};
use la_core::events;
use la_core::insights::{MIN_EFFECT, MIN_GROUP, PAUSE_DAYS, SITTING_GAP, case_means, compare};
use la_core::model::{Lang, SessionKind};
use la_core::stats::{Kind, pb_indices};
use la_core::{Penalty, Val};
use la_puzzles::cases::CaseSet;
use serde::Serialize;

use super::{Bars, Core, Fmt, local_ms, mean_of};

const PERFORMANCE_MIN: usize = 15;
const ITEMS_PER_GROUP: usize = 4;

/// Una singola riga compatta di un quadrante di Analisi.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InsightItem {
    /// Etichetta breve ("Ora migliore", "Riscaldamento", "PLL lenti"...).
    pub label: String,
    /// Valore in evidenza ("18:00–19:00 · −3%", "+4% prime 5", "Gc, Nb, V"...).
    pub value: String,
    /// `good`, `bad`, `neutral`.
    pub tone: &'static str,
    pub weight: f64,
}

/// Un quadrante di Analisi (`timing`, `sessions`, `progress`, `penalties`).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InsightCardGroup {
    pub id: &'static str,
    pub title: &'static str,
    pub items: Vec<InsightItem>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct InsightsView {
    pub event: String,
    pub event_name: &'static str,
    pub event_short: &'static str,
    pub solves: usize,
    /// Quante solve mancano per avere abitudini affidabili (0 se ce ne sono abbastanza).
    pub needed: usize,
    pub perf_weekdays: Option<Bars>,
    pub perf_hours: Option<Bars>,
    pub groups: Vec<InsightCardGroup>,
}

fn pick(rel: &[Option<f64>], mask: &[bool]) -> Vec<f64> {
    rel.iter().zip(mask).filter(|(_, m)| **m).filter_map(|(r, _)| *r).collect()
}

fn against_rest(rel: &[Option<f64>], group: &[bool], min_n: usize) -> Option<f64> {
    let rest: Vec<bool> = group.iter().map(|m| !m).collect();
    compare(&pick(rel, group), &pick(rel, &rest), min_n)
}

fn count_true(mask: &[bool]) -> usize {
    mask.iter().filter(|m| **m).count()
}

fn weight(diff: f64, n: usize) -> f64 {
    diff.abs() * (n as f64).sqrt()
}

fn extreme<T: Copy>(found: &[(f64, T, usize)], best: bool) -> Option<(f64, T, usize)> {
    found.iter().copied().reduce(|a, b| if (b.0 >= a.0) == best { b } else { a })
}

fn gaps(ed: &EventData) -> Vec<f64> {
    let seconds: Vec<f64> = ed.dates.iter().map(|&d| d as f64 / 1000.0).collect();
    (0..ed.n()).map(|i| if i == 0 { f64::NAN } else { seconds[i] - seconds[i - 1] }).collect()
}

fn sittings(ed: &EventData) -> Vec<usize> {
    let g = gaps(ed);
    let mut pos = vec![0usize; ed.n()];
    let mut k = 0usize;
    for i in 0..ed.n() {
        if i == 0 || g[i] > SITTING_GAP {
            k = 1;
        } else {
            k += 1;
        }
        pos[i] = k;
    }
    pos
}

fn after_pause(ed: &EventData, first: usize) -> Vec<bool> {
    let mut out = vec![false; ed.n()];
    let g = gaps(ed);
    for (i, &gap) in g.iter().enumerate().skip(1) {
        if gap > PAUSE_DAYS * 86_400.0 {
            for slot in out.iter_mut().take((i + first).min(ed.n())).skip(i) {
                *slot = true;
            }
        }
    }
    out
}

fn milestone(mean_ms: f64) -> f64 {
    let step = if mean_ms < 60_000.0 {
        1000.0
    } else if mean_ms < 180_000.0 {
        5000.0
    } else {
        10_000.0
    };
    let x = (mean_ms / step).floor() * step;
    if x >= mean_ms { x - step } else { x }
}

fn sub_label(f: &Fmt, x: f64) -> String {
    let s = f.time_f(Some(x));
    let trimmed = if let Some(dot) = s.rfind(&f.sep) {
        if s[dot + f.sep.len()..].chars().all(|c| c == '0') { &s[..dot] } else { &s }
    } else {
        &s
    };
    format!("sub-{trimmed}")
}

/// Segno del rendimento: `d > 0` = più veloce (`−3%`), `d < 0` = più lento (`+3%`).
fn speed_delta(f: &Fmt, d: f64) -> String {
    let sign = if d > 0.0 { "\u{2212}" } else { "+" };
    format!("{sign}{}", f.pct(d.abs()))
}

fn performance_bars(f: &Fmt, ed: &EventData, group: &[u8], labels: Vec<String>, titles: Vec<String>) -> Bars {
    let rows = relative_performance(ed, group, labels.len(), PERFORMANCE_MIN);
    Bars {
        labels,
        values: rows.iter().map(|(v, _)| *v).collect(),
        texts: rows.iter().map(|(v, _)| v.map_or_else(|| f.tr("poche solve", "too few solves").to_owned(), |v| f.pct_signed(v))).collect(),
        titles,
        extra: rows.iter().map(|(_, n)| format!("{} {}", f.count(*n), f.tr("solve", "solves"))).collect(),
    }
}

fn group_title(id: &'static str, lang: Lang) -> &'static str {
    match (id, lang) {
        ("timing", Lang::It) => "RITMO E ORARI",
        ("timing", Lang::En) => "TIMING & PACE",
        ("sessions", Lang::It) => "SEDUTE E COSTANZA",
        ("sessions", Lang::En) => "SESSIONS & CONSISTENCY",
        ("progress", Lang::It) => "PROGRESSI E TRAGUARDI",
        ("progress", Lang::En) => "PROGRESS & MILESTONES",
        ("penalties", Lang::It) => "PENALITÀ E TRAINER",
        ("penalties", Lang::En) => "PENALTIES & TRAINER",
        _ => id,
    }
}

impl Core {
    pub fn profile_insights(&self, event: &str) -> InsightsView {
        self.profile_insights_at(event, Local::now().naive_local())
    }

    pub fn profile_insights_at(&self, event: &str, now: NaiveDateTime) -> InsightsView {
        let f = self.fmt();
        let it = f.lang == Lang::It;
        let data = self.collected();
        let Some(ed) = self.pick_event(&data, event) else {
            return InsightsView {
                event: String::new(),
                event_name: "",
                event_short: "",
                solves: 0,
                needed: 60,
                perf_weekdays: None,
                perf_hours: None,
                groups: Vec::new(),
            };
        };
        let ev = events::get_event(&ed.event);
        let weekday_labels: Vec<String> = (0..7).map(|d| weekday_short(d, f.lang)).collect();
        let weekday_titles: Vec<String> = weekdays(f.lang)
            .iter()
            .map(|name| {
                let mut ch = name.chars();
                ch.next().map(|c| c.to_uppercase().chain(ch).collect()).unwrap_or_default()
            })
            .collect();
        let hour_labels: Vec<String> = (0..24).map(|h| h.to_string()).collect();
        let hour_titles: Vec<String> = (0..24).map(|h| f.hour_title(h)).collect();
        let perf_weekdays = Some(performance_bars(&f, ed, &ed.weekdays, weekday_labels, weekday_titles.clone()));
        let perf_hours = Some(performance_bars(&f, ed, &ed.hours, hour_labels, hour_titles));

        let rel = relative_speed(ed);
        let pos = sittings(ed);

        // -- 1. RITMO E ORARI ---------------------------------------------------------------------
        let mut timing = Vec::new();
        let band_names = if it { ["Notte", "Mattina", "Pomeriggio", "Sera"] } else { ["Night", "Morning", "Afternoon", "Evening"] };
        let mut bands = Vec::new();
        for (b, (lo, hi)) in [(0u8, 6u8), (6, 12), (12, 18), (18, 24)].into_iter().enumerate() {
            let m: Vec<bool> = ed.hours.iter().map(|&h| h >= lo && h < hi).collect();
            if let Some(d) = against_rest(&rel, &m, MIN_GROUP) {
                bands.push((d, band_names[b], count_true(&m)));
            }
        }
        if let Some((d, name, n)) = extreme(&bands, true).filter(|x| x.0 > 0.0) {
            timing.push(InsightItem {
                label: f.tr("Fascia migliore", "Best time of day").to_owned(),
                value: format!("{name} \u{b7} {}", speed_delta(&f, d)),
                tone: "good",
                weight: weight(d, n),
            });
        }
        if let Some((d, name, n)) = extreme(&bands, false).filter(|x| x.0 < 0.0) {
            timing.push(InsightItem {
                label: f.tr("Fascia più lenta", "Slowest time of day").to_owned(),
                value: format!("{name} \u{b7} {}", speed_delta(&f, d)),
                tone: "bad",
                weight: weight(d, n),
            });
        }
        let mut hours = Vec::new();
        for h in 0..24u8 {
            let m: Vec<bool> = ed.hours.iter().map(|&x| x == h).collect();
            if let Some(d) = against_rest(&rel, &m, 60).filter(|&d| d > 0.0) {
                hours.push((d, h, count_true(&m)));
            }
        }
        if let Some((d, h, n)) = extreme(&hours, true) {
            timing.push(InsightItem {
                label: f.tr("Ora d'oro", "Golden hour").to_owned(),
                value: format!("{h:02}:00\u{2013}{:02}:00 \u{b7} {}", (h + 1) % 24, speed_delta(&f, d)),
                tone: "good",
                weight: weight(d, n) * 0.85,
            });
        }
        let mut days = Vec::new();
        for wd in 0..7u8 {
            let m: Vec<bool> = ed.weekdays.iter().map(|&x| x == wd).collect();
            if let Some(d) = against_rest(&rel, &m, MIN_GROUP) {
                days.push((d, wd as usize, count_true(&m)));
            }
        }
        if let Some((d, wd, n)) = extreme(&days, true).filter(|x| x.0 > 0.0) {
            timing.push(InsightItem {
                label: f.tr("Giorno migliore", "Best day").to_owned(),
                value: format!("{} \u{b7} {}", weekday_titles[wd], speed_delta(&f, d)),
                tone: "good",
                weight: weight(d, n),
            });
        }
        if let Some((d, wd, n)) = extreme(&days, false).filter(|x| x.0 < 0.0) {
            timing.push(InsightItem {
                label: f.tr("Giorno più lento", "Slowest day").to_owned(),
                value: format!("{} \u{b7} {}", weekday_titles[wd], speed_delta(&f, d)),
                tone: "bad",
                weight: weight(d, n) * 0.9,
            });
        }
        let after = after_pause(ed, 10);
        if let Some(d) = against_rest(&rel, &after, 30) {
            timing.push(InsightItem {
                label: f.tr("Dopo 2+ giorni di pausa", "After 2+ day break").to_owned(),
                value: speed_delta(&f, d),
                tone: if d > 0.0 { "good" } else { "bad" },
                weight: weight(d, count_true(&after)),
            });
        }
        // ritmo tra solve
        let raw_gaps = gaps(ed);
        let mut quick = vec![false; ed.n()];
        let mut calm = vec![false; ed.n()];
        for i in 1..ed.n() {
            let rest = raw_gaps[i] - ed.raws[i] as f64 / 1000.0;
            if rest < 25.0 {
                quick[i] = true;
            } else if rest > 60.0 && rest < SITTING_GAP {
                calm[i] = true;
            }
        }
        if let Some(d) = compare(&pick(&rel, &calm), &pick(&rel, &quick), MIN_GROUP) {
            timing.push(InsightItem {
                label: if d > 0.0 {
                    f.tr("Ritmo calmo (>60 s)", "Calm pace (>60s)")
                } else {
                    f.tr("Ritmo serrato (<25 s)", "Quick pace (<25s)")
                }
                .to_owned(),
                value: speed_delta(&f, d.abs()),
                tone: "neutral",
                weight: weight(d, count_true(&calm).min(count_true(&quick))),
            });
        }

        // -- 2. SEDUTE E COSTANZA -----------------------------------------------------------------
        let mut sessions = Vec::new();
        let warm: Vec<bool> = pos.iter().map(|&p| p <= 5).collect();
        let steady: Vec<bool> = pos.iter().map(|&p| p > 5 && p <= 25).collect();
        if let Some(d) = compare(&pick(&rel, &warm), &pick(&rel, &steady), MIN_GROUP) {
            sessions.push(InsightItem {
                label: f.tr("Riscaldamento (prime 5)", "Warm-up (first 5)").to_owned(),
                value: speed_delta(&f, d),
                tone: if d > 0.0 { "good" } else { "bad" },
                weight: weight(d, count_true(&warm)),
            });
        }
        // finestra di picco nella seduta e soglia di fatica
        let bins: [(usize, usize, &str); 4] = [(6, 25, "6\u{2013}25"), (26, 50, "26\u{2013}50"), (51, 100, "51\u{2013}100"), (101, usize::MAX, "100+")];
        let mut peak_bins = Vec::new();
        for &(lo, hi, name) in &bins {
            let m: Vec<bool> = pos.iter().map(|&p| p >= lo && p <= hi).collect();
            if let Some(d) = against_rest(&rel, &m, MIN_GROUP).filter(|&d| d > 0.0) {
                peak_bins.push((d, name, count_true(&m)));
            }
        }
        if let Some((d, name, n)) = extreme(&peak_bins, true) {
            sessions.push(InsightItem {
                label: f.tr("Finestra migliore", "Peak sitting window").to_owned(),
                value: format!("solve {name} \u{b7} {}", speed_delta(&f, d)),
                tone: "good",
                weight: weight(d, n) * 0.9,
            });
        }
        for &(lo, hi, _) in &bins[1..] {
            let m: Vec<bool> = pos.iter().map(|&p| p >= lo && p <= hi).collect();
            if let Some(d) = compare(&pick(&rel, &m), &pick(&rel, &steady), MIN_GROUP) {
                if d < 0.0 {
                    sessions.push(InsightItem {
                        label: if it { format!("Fatica dopo ~{} solve", lo - 1) } else { format!("Fatigue after ~{} solves", lo - 1) },
                        value: speed_delta(&f, d),
                        tone: "bad",
                        weight: weight(d, count_true(&m)),
                    });
                    break;
                }
            }
        }
        // dopo PB, DNF o solve andata male
        let pbs = pb_indices(&ed.vals);
        let dnfs: Vec<usize> = ed.vals.iter().enumerate().filter(|(_, v)| v.is_dnf()).map(|(i, _)| i).collect();
        let bads: Vec<usize> = rel.iter().enumerate().filter(|(_, r)| r.is_some_and(|v| v < -20.0)).map(|(i, _)| i).collect();
        for (label_it, label_en, indices, span, min_n) in [
            ("Dopo un PB (5 solve)", "After a PB (5 solves)", &pbs, 5usize, 20usize),
            ("Dopo un DNF", "After a DNF", &dnfs, 1, 30),
            ("Dopo una solve lenta", "After a bad solve", &bads, 1, 30),
        ] {
            let mut m = vec![false; ed.n()];
            for &i in indices {
                for slot in m.iter_mut().take((i + 1 + span).min(ed.n())).skip(i + 1) {
                    *slot = true;
                }
            }
            if let Some(d) = against_rest(&rel, &m, min_n) {
                sessions.push(InsightItem {
                    label: f.tr(label_it, label_en).to_owned(),
                    value: speed_delta(&f, d),
                    tone: if d > 0.0 { "good" } else { "bad" },
                    weight: weight(d, count_true(&m)),
                });
            }
        }
        // deriva della costanza (σ ultimi 30g vs 30g precedenti)
        let now_ms = local_ms(now) + 1000;
        let t30 = local_ms(now - Duration::days(30));
        let t60 = local_ms(now - Duration::days(60));
        let r30 = ed.range(t30, now_ms);
        let r60 = ed.range(t60, t30);
        let d30 = describe(&ed.vals[r30.clone()], f.millis, None, None, None, false);
        let d60 = describe(&ed.vals[r60.clone()], f.millis, None, None, None, false);
        if d30.ok >= 30 && d60.ok >= 30 {
            if let (Some(sd1), Some(sd0)) = (d30.sd, d60.sd) {
                if sd0 > 0.0 {
                    let ch = (sd1 - sd0) / sd0 * 100.0;
                    if ch.abs() >= 8.0 {
                        sessions.push(InsightItem {
                            label: f.tr("Costanza (σ, 30g)", "Consistency (σ, 30d)").to_owned(),
                            value: format!("{} ({})", f.time_f(Some(sd1)), f.pct_signed(ch)),
                            tone: if ch < 0.0 { "good" } else { "bad" },
                            weight: ch.abs() * 0.6,
                        });
                    }
                }
            }
        }
        // solve fuori controllo (>25% più lente della ao100) negli ultimi 100
        let tail_start = ed.n().saturating_sub(100);
        let tail_rel: Vec<f64> = rel[tail_start..].iter().flatten().copied().collect();
        if tail_rel.len() >= 50 {
            let blowouts = tail_rel.iter().filter(|&&r| r < -25.0).count();
            let pct = blowouts as f64 / tail_rel.len() as f64 * 100.0;
            if pct >= 4.0 {
                sessions.push(InsightItem {
                    label: f.tr("Picchi lenti (>25%)", "Blowouts (>25% slow)").to_owned(),
                    value: format!("{} {}", f.pct(pct), f.tr("(ultime 100)", "(last 100)")),
                    tone: if pct >= 8.0 { "bad" } else { "neutral" },
                    weight: pct * 0.5,
                });
            }
        }

        // -- 3. PROGRESSI E TRAGUARDI -------------------------------------------------------------
        let mut progress = Vec::new();
        let monthly = group_stats(ed, Period::Month, f.millis, &Local);
        let slope = monthly_slope(&monthly, 6);
        let recent_mean = mean_of(&ed.vals[r30.clone()]);
        if let (Some(sl), Some(cur)) = (slope, recent_mean.filter(|_| d30.ok >= 20)) {
            if sl < 0.0 {
                let target = milestone(cur);
                let months_left = (cur - target) / -sl;
                if (0.25..=36.0).contains(&months_left) {
                    let eta = if months_left < 2.0 {
                        format!("~{} {}", (months_left * 4.35).round() as usize, f.tr("sett.", "wks"))
                    } else {
                        format!("~{} {}", months_left.round() as usize, f.tr("mesi", "mo"))
                    };
                    progress.push(InsightItem {
                        label: format!("{} {}", f.tr("Stima", "ETA"), sub_label(&f, target)),
                        value: format!("{eta} ({}/{})", f.signed_time(sl), f.tr("mese", "mo")),
                        tone: "good",
                        weight: 8.0,
                    });
                }
            } else if sl > 0.0 {
                progress.push(InsightItem {
                    label: f.tr("Tendenza 6 mesi", "6-month trend").to_owned(),
                    value: format!("{}/{}", f.signed_time(sl), f.tr("mese", "mo")),
                    tone: "bad",
                    weight: 6.0,
                });
            }
        }
        // quota sub-X ultimi 30g vs 30g prima
        if d30.ok >= 20 && d60.ok >= 20 {
            if let Some(cur) = recent_mean {
                let x = milestone(cur);
                let share = |r: std::ops::Range<usize>| {
                    let ok: Vec<f64> = ed.vals[r].iter().filter_map(|v| v.ms()).map(|ms| ms as f64).collect();
                    if ok.is_empty() { 0.0 } else { ok.iter().filter(|&&v| v < x).count() as f64 / ok.len() as f64 * 100.0 }
                };
                let (s_now, s_old) = (share(r30.clone()), share(r60.clone()));
                if (s_now - s_old).abs() >= 4.0 {
                    progress.push(InsightItem {
                        label: format!("{} (30g)", sub_label(&f, x)),
                        value: format!("{} ({} {})", f.pct(s_now), f.tr("era", "was"), f.pct(s_old)),
                        tone: if s_now > s_old { "good" } else { "bad" },
                        weight: (s_now - s_old).abs(),
                    });
                }
            }
        }
        // rispetto a un anno fa (30g adesso vs 30g di un anno fa)
        let y_ago_end = local_ms(now - Duration::days(365));
        let y_ago_start = local_ms(now - Duration::days(395));
        let r_ago = ed.range(y_ago_start, y_ago_end);
        if d30.ok >= 15 {
            if let (Some(cur), Some(old)) = (recent_mean, mean_of(&ed.vals[r_ago.clone()])) {
                let ok_ago = ed.vals[r_ago].iter().filter(|v| v.ms().is_some()).count();
                if ok_ago >= 15 && old > 0.0 {
                    let diff = old - cur;
                    let pct = diff / old * 100.0;
                    if pct.abs() >= MIN_EFFECT {
                        progress.push(InsightItem {
                            label: f.tr("Vs 1 anno fa", "Vs 1 year ago").to_owned(),
                            value: format!("{} ({})", f.signed_time(-diff), speed_delta(&f, pct)),
                            tone: if diff > 0.0 { "good" } else { "bad" },
                            weight: pct.abs() * 1.2,
                        });
                    }
                }
            }
        }
        // forma attuale ao100 rispetto al PB ao100
        let ao100 = ed.series(Kind::Ao(100));
        if let (Some(last_ao), Some(best_ao)) = (ao100.iter().rev().find_map(|v| v.ms()), ao100.iter().filter_map(|v| v.ms()).min()) {
            let diff = last_ao - best_ao;
            let val = if diff <= 0 {
                format!("{} ({})", f.time(Val::time(last_ao)), f.tr("PB", "PB"))
            } else {
                format!("{} (+{})", f.time(Val::time(last_ao)), f.time(Val::time(diff)))
            };
            progress.push(InsightItem {
                label: f.tr("Forma ao100 vs PB", "Current ao100 vs PB").to_owned(),
                value: val,
                tone: if diff <= best_ao / 40 { "good" } else { "neutral" },
                weight: 4.5,
            });
        }
        // da quanto resiste il PB singolo
        if let Some(&last_pb_idx) = pbs.last() {
            let days_old = ((local_ms(now) - ed.dates[last_pb_idx]) / 86_400_000).max(0);
            if days_old >= 30 {
                progress.push(InsightItem {
                    label: f.tr("Età PB singolo", "Single PB age").to_owned(),
                    value: format!("{} \u{b7} {} {}", f.time(ed.vals[last_pb_idx]), days_old, f.tr("g", "d")),
                    tone: "neutral",
                    weight: 2.0,
                });
            }
        }

        // -- 4. PENALITÀ E TRAINER ----------------------------------------------------------------
        let mut penalties = Vec::new();
        if ed.n() >= 30 {
            let dnf_all = ed.vals.iter().filter(|v| v.is_dnf()).count();
            let p2_all = ed.pens.iter().filter(|&&p| p == Penalty::Plus2).count();
            let dnf_pct = dnf_all as f64 / ed.n() as f64 * 100.0;
            let p2_pct = p2_all as f64 / ed.n() as f64 * 100.0;
            if d30.n >= 30 && d60.n >= 30 {
                let d_now = d30.dnf as f64 / d30.n as f64 * 100.0;
                let d_old = d60.dnf as f64 / d60.n as f64 * 100.0;
                if (d_now - d_old).abs() >= 1.5 {
                    penalties.push(InsightItem {
                        label: f.tr("Tasso DNF (30g)", "DNF rate (30d)").to_owned(),
                        value: format!("{} ({} {})", f.pct(d_now), f.tr("era", "was"), f.pct(d_old)),
                        tone: if d_now < d_old { "good" } else { "bad" },
                        weight: (d_now - d_old).abs() * 2.0,
                    });
                }
            }
            if penalties.is_empty() && dnf_all > 0 {
                penalties.push(InsightItem {
                    label: f.tr("Tasso DNF", "DNF rate").to_owned(),
                    value: format!("{} ({})", f.pct(dnf_pct), f.count(dnf_all)),
                    tone: if dnf_pct >= 5.0 { "bad" } else { "neutral" },
                    weight: 2.5,
                });
            }
            // +2 nelle sedute lunghe (dopo 30 solve di fila vs prime 30)
            let (mut early_n, mut early_p2, mut late_n, mut late_p2) = (0usize, 0usize, 0usize, 0usize);
            for (&p, &pen) in pos.iter().zip(&ed.pens) {
                if p <= 30 {
                    early_n += 1;
                    if pen == Penalty::Plus2 {
                        early_p2 += 1;
                    }
                } else {
                    late_n += 1;
                    if pen == Penalty::Plus2 {
                        late_p2 += 1;
                    }
                }
            }
            if early_n >= 40 && late_n >= 40 {
                let r_early = early_p2 as f64 / early_n as f64 * 100.0;
                let r_late = late_p2 as f64 / late_n as f64 * 100.0;
                if r_late - r_early >= 2.0 && r_late >= r_early * 1.4 {
                    penalties.push(InsightItem {
                        label: f.tr("+2 dopo 30 solve", "+2 after 30 solves").to_owned(),
                        value: format!("{} (vs {})", f.pct(r_late), f.pct(r_early)),
                        tone: "bad",
                        weight: (r_late - r_early) * 2.0,
                    });
                }
            }
            if p2_all > 0 && penalties.iter().all(|i| !i.label.starts_with("+2")) {
                penalties.push(InsightItem {
                    label: f.tr("Tasso +2", "+2 rate").to_owned(),
                    value: format!("{} ({})", f.pct(p2_pct), f.count(p2_all)),
                    tone: if p2_pct >= 5.0 { "bad" } else { "neutral" },
                    weight: 2.0,
                });
            }
        }
        // casi dell'Algorithm trainer per questo evento
        for s in self.sessions.all() {
            let v = s.view();
            let Some(training) = &v.training else { continue };
            if v.event != ed.event || v.kind != SessionKind::Training || v.cases.is_empty() {
                continue;
            }
            let set_name = CaseSet::from_name(&training.set).map_or(f.tr("Trainer", "Trainer"), CaseSet::name);
            let means = case_means(&v.cases, v.stats.vals(), f.lang);
            let mut enough: Vec<(&str, f64)> = means.iter().filter_map(|c| c.mean.filter(|_| c.count >= 3).map(|m| (c.name.as_str(), m))).collect();
            if enough.len() >= 3 {
                enough.sort_by(|a, b| b.1.total_cmp(&a.1));
                let names: Vec<&str> = enough.iter().take(3).map(|(name, _)| *name).collect();
                penalties.push(InsightItem {
                    label: format!("{set_name} {}", f.tr("più lenti", "slowest")),
                    value: names.join(", "),
                    tone: "bad",
                    weight: 5.0,
                });
            }
            let missing = training.cases.len().saturating_sub(means.len());
            if missing > 0 && !means.is_empty() {
                penalties.push(InsightItem {
                    label: format!("{set_name} {}", f.tr("mai fatti", "unpracticed")),
                    value: format!("{missing} {}", f.tr("casi", "cases")),
                    tone: "neutral",
                    weight: 1.8,
                });
            }
        }

        let build = |id: &'static str, mut items: Vec<InsightItem>| -> Option<InsightCardGroup> {
            items.sort_by(|a, b| b.weight.total_cmp(&a.weight));
            items.truncate(ITEMS_PER_GROUP);
            (!items.is_empty()).then(|| InsightCardGroup { id, title: group_title(id, f.lang), items })
        };
        let groups: Vec<InsightCardGroup> = [
            build("timing", timing),
            build("sessions", sessions),
            build("progress", progress),
            build("penalties", penalties),
        ]
        .into_iter()
        .flatten()
        .collect();

        let needed = if groups.is_empty() { 60usize.saturating_sub(ed.n()) } else { 0 };
        InsightsView {
            event: ed.event.clone(),
            event_name: ev.name,
            event_short: ev.short_name(),
            solves: ed.n(),
            needed,
            perf_weekdays,
            perf_hours,
            groups,
        }
    }
}
