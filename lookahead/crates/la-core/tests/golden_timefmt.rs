//! `timefmt` contro i risultati dell'app Python (`golden/timefmt.json`).

use la_core::timefmt::{
    IntUnit, format_ms, format_pct, format_solve, format_span, format_value, parse_manual, parse_time_text,
    round_avg, truncate,
};
use la_core::{Penalty, Val};
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    format_ms: Vec<FormatMs>,
    truncate: Vec<Truncate>,
    round_avg: Vec<RoundAvg>,
    format_solve: Vec<FormatSolve>,
    format_value: Vec<FormatValue>,
    format_span: Vec<FormatSpan>,
    format_pct: Vec<FormatPct>,
    parse_time_text: Vec<ParseText>,
    parse_manual: Vec<ParseManual>,
}

#[derive(Deserialize)]
struct FormatMs {
    ms: i64,
    millis: bool,
    sep: String,
    round_half: bool,
    out: String,
}

#[derive(Deserialize)]
struct Truncate {
    ms: i64,
    millis: bool,
    out: i64,
}

#[derive(Deserialize)]
struct RoundAvg {
    sum: i64,
    count: i64,
    millis: bool,
    out: i64,
}

#[derive(Deserialize)]
struct FormatSolve {
    raw: i64,
    penalty: i64,
    millis: bool,
    sep: String,
    out: String,
}

#[derive(Deserialize)]
struct FormatValue {
    value: Val,
    millis: bool,
    sep: String,
    out: String,
}

#[derive(Deserialize)]
struct FormatSpan {
    ms: Option<i64>,
    seconds: bool,
    out: String,
}

#[derive(Deserialize)]
struct FormatPct {
    value: Option<f64>,
    sign: bool,
    symbol: bool,
    decimals: usize,
    out: String,
}

#[derive(Deserialize)]
struct ParseText {
    text: String,
    unit: String,
    out: Option<i64>,
}

#[derive(Deserialize)]
struct ParseManual {
    text: String,
    unit: String,
    out: Option<(i64, i64)>,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/timefmt.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn unit(name: &str) -> IntUnit {
    match name {
        "cs" => IntUnit::Centis,
        "s" => IntUnit::Seconds,
        "ms" => IntUnit::Millis,
        other => panic!("unità sconosciuta: {other}"),
    }
}

#[test]
fn formattazione() {
    let g = golden();
    assert!(g.format_ms.len() > 1000);
    for c in &g.format_ms {
        assert_eq!(format_ms(c.ms, c.millis, &c.sep, c.round_half), c.out, "format_ms({}, {}, {})", c.ms, c.millis, c.round_half);
    }
    for c in &g.truncate {
        assert_eq!(truncate(c.ms, c.millis), c.out, "truncate({})", c.ms);
    }
    for c in &g.format_solve {
        let got = format_solve(c.raw, Penalty::from_code(c.penalty), c.millis, &c.sep);
        assert_eq!(got, c.out, "format_solve({}, {})", c.raw, c.penalty);
    }
    for c in &g.format_value {
        assert_eq!(format_value(c.value, c.millis, &c.sep), c.out, "format_value({:?})", c.value);
    }
    for c in &g.format_span {
        assert_eq!(format_span(c.ms, c.seconds), c.out, "format_span({:?}, {})", c.ms, c.seconds);
    }
}

#[test]
fn arrotondamento_delle_medie() {
    let g = golden();
    assert!(g.round_avg.len() > 800);
    for c in &g.round_avg {
        assert_eq!(round_avg(c.sum, c.count, c.millis), c.out, "round_avg({} / {}, {})", c.sum, c.count, c.millis);
    }
}

#[test]
fn percentuali() {
    let g = golden();
    assert!(g.format_pct.len() > 200);
    for c in &g.format_pct {
        let got = format_pct(c.value, c.sign, c.symbol, c.decimals);
        assert_eq!(got, c.out, "format_pct({:?}, {}, {}, {})", c.value, c.sign, c.symbol, c.decimals);
    }
}

#[test]
fn lettura_dei_tempi() {
    let g = golden();
    assert!(g.parse_time_text.len() > 250);
    for c in &g.parse_time_text {
        assert_eq!(parse_time_text(&c.text, unit(&c.unit)), c.out, "parse_time_text({:?}, {})", c.text, c.unit);
    }
    for c in &g.parse_manual {
        let got = parse_manual(&c.text, unit(&c.unit)).map(|(raw, pen)| (raw, pen.code()));
        assert_eq!(got, c.out, "parse_manual({:?}, {})", c.text, c.unit);
    }
}
