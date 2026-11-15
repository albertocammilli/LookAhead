//! Il decoder contro quello dell'app Python (`golden/stackmat.json` e `golden/stackmat.bin`):
//! gli stessi campioni, negli stessi blocchi, devono dare gli stessi stati.

use la_stackmat::{Decoder, Protocol, StackmatState};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    sample_rate: u32,
    block: usize,
    protocol: String,
    use_header: bool,
    offset: usize,
    samples: usize,
    states: Vec<StateRow>,
}

#[derive(Deserialize)]
struct StateRow {
    on: bool,
    time_ms: u32,
    unit: u32,
    head: char,
    running: bool,
    green: bool,
    left: bool,
    right: bool,
    noise: f64,
    stamp: f64,
}

fn golden_dir() -> String {
    format!("{}/../../golden", env!("CARGO_MANIFEST_DIR"))
}

fn cases() -> (Vec<Case>, Vec<i16>) {
    let dir = golden_dir();
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/stackmat.json")).unwrap()).unwrap();
    let raw = std::fs::read(format!("{dir}/stackmat.bin")).unwrap();
    let samples = raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    (cases, samples)
}

fn decode(case: &Case, all: &[i16]) -> Vec<StackmatState> {
    // come l'ingresso audio: da 16 bit a virgola mobile
    let x: Vec<f32> = all[case.offset..case.offset + case.samples].iter().map(|&v| f32::from(v) / 32768.0).collect();
    let mut dec = Decoder::new(case.sample_rate, Protocol::from_name(&case.protocol), case.use_header);
    let mut out = Vec::new();
    let mut at = 0;
    while at < x.len() {
        let end = at.saturating_add(case.block).min(x.len());
        out.extend(dec.process(&x[at..end], end as f64 / f64::from(case.sample_rate)));
        at = end;
    }
    out
}

#[test]
fn stessi_stati_dell_app_python() {
    let (cases, samples) = cases();
    assert!(cases.len() >= 30);
    let mut packets = 0;
    for case in &cases {
        let got = decode(case, &samples);
        assert_eq!(got.len(), case.states.len(), "numero di stati, {}", case.name);
        for (i, (g, w)) in got.iter().zip(&case.states).enumerate() {
            let what = format!("{}, stato {i}", case.name);
            assert_eq!(
                (g.on, g.time_ms, g.unit, g.head, g.running, g.green, g.left, g.right),
                (w.on, w.time_ms, w.unit, w.head, w.running, w.green, w.left, w.right),
                "{what}"
            );
            assert!((g.noise - w.noise).abs() <= 1e-12, "rumore, {what}: {} invece di {}", g.noise, w.noise);
            assert!((g.stamp - w.stamp).abs() <= 1e-9, "istante, {what}: {} invece di {}", g.stamp, w.stamp);
            packets += usize::from(g.on);
        }
    }
    assert!(packets >= 300, "pochi pacchetti nei dati d'oro: {packets}");
}

/// Cambiare la frequenza a metà riparte dall'audio senza inventare pacchetti.
#[test]
fn cambio_di_frequenza() {
    let (cases, samples) = cases();
    let a = cases.iter().find(|c| c.name == "quadra 48000 +1").unwrap();
    let b = cases.iter().find(|c| c.name == "quadra 44100 +1").unwrap();
    let mut dec = Decoder::new(a.sample_rate, Protocol::Stackmat, true);
    let x: Vec<f32> = samples[a.offset..a.offset + a.samples].iter().map(|&v| f32::from(v) / 32768.0).collect();
    let first = dec.process(&x, 1.0);
    assert_eq!(first.iter().filter(|s| s.on).count(), a.states.len());
    dec.set_sample_rate(b.sample_rate);
    assert_eq!(dec.sample_rate(), 44_100);
    let y: Vec<f32> = samples[b.offset..b.offset + b.samples].iter().map(|&v| f32::from(v) / 32768.0).collect();
    // in un blocco solo più lungo di un secondo l'ultimo stato è "segnale perso", come in Python
    let second: Vec<StackmatState> = dec.process(&y, 3.0).into_iter().filter(|s| s.on).collect();
    assert_eq!(second.len(), b.states.len());
    assert_eq!(second.iter().filter(|s| s.running).count(), 6);
    assert_eq!(second.last().unwrap().time_ms, 610);
}
