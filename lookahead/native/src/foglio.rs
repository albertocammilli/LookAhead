//! Il foglio del risultato di un turno di gara (`app/src/lib/scorecard.ts` dell'app Tauri).
//! `segni` lo descrive una volta sola (testi, linee e riquadri nelle misure del foglio,
//! 620 × 820); da quella descrizione nascono l'immagine che si mostra a schermo, il PNG al doppio
//! della misura e il PDF vettoriale in A4.

use la_app::core::RoundSummary;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, Stroke, Transform};

use crate::pdf::{A4_ALTO, A4_LARGO, Ancora, Pdf};
use crate::tempo::Carattere;

pub const LARGO: f32 = 620.0;
pub const ALTO: f32 = 820.0;

const INCHIOSTRO: &str = "#16181d";
const TENUE: &str = "#6b7280";

/// I nomi dei campi del foglio, nella lingua dell'app.
pub struct Etichette {
    pub evento: String,
    pub turno: String,
    pub gruppo: String,
    pub id: String,
    pub concorrente: String,
    pub risultato: String,
    pub cutoff: String,
    pub limite: String,
    pub migliore: String,
    pub media: String,
    pub riserva: String,
    pub nessuno: String,
}

/// Una cosa disegnata sul foglio, nelle sue misure (`LARGO` × `ALTO`); la y del testo è la
/// linea di base.
#[derive(Clone, Debug, PartialEq)]
pub enum Segno {
    Testo { x: f32, y: f32, testo: String, corpo: f32, peso: u16, ancora: Ancora, colore: &'static str },
    Linea { x1: f32, y1: f32, x2: f32, y2: f32, spessore: f32 },
    Riquadro { x: f32, y: f32, w: f32, h: f32, spessore: f32 },
}

/// Il foglio (`scorecardSheet`): carta bianca, inchiostro scuro, una riga per tentativo e i dati
/// del turno.
pub fn segni(r: &RoundSummary, e: &Etichette, data: &str) -> Vec<Segno> {
    let mut out = Vec::new();
    let testo = |out: &mut Vec<Segno>, x: f32, y: f32, t: &str, corpo: f32, peso: u16, ancora: Ancora, colore: &'static str| {
        out.push(Segno::Testo { x, y, testo: t.to_owned(), corpo, peso, ancora, colore });
    };
    let linea = |out: &mut Vec<Segno>, x1: f32, y1: f32, x2: f32, y2: f32, spessore: f32| out.push(Segno::Linea { x1, y1, x2, y2, spessore });
    let campo = |out: &mut Vec<Segno>, nome: &str, valore: &str, x: f32, y: f32, w: f32| {
        testo(out, x, y, nome, 11.0, 600, Ancora::Inizio, TENUE);
        testo(out, x, y + 22.0, if valore.is_empty() { "—" } else { valore }, 17.0, 600, Ancora::Inizio, INCHIOSTRO);
        linea(out, x, y + 30.0, x + w, y + 30.0, 1.0);
    };

    let (sinistra, destra) = (40.0, LARGO - 40.0);
    testo(&mut out, sinistra, 62.0, &r.name, 26.0, 700, Ancora::Inizio, INCHIOSTRO);
    testo(&mut out, destra, 62.0, data, 13.0, 400, Ancora::Fine, TENUE);
    campo(&mut out, &e.evento, r.event_name, sinistra, 96.0, 250.0);
    campo(&mut out, &e.turno, &r.round_name, sinistra + 290.0, 96.0, 250.0);
    campo(&mut out, &e.concorrente, &r.competitor, sinistra, 156.0, 250.0);
    campo(&mut out, &e.gruppo, &r.group, sinistra + 290.0, 156.0, 110.0);
    campo(&mut out, &e.id, &r.competitor_id, sinistra + 430.0, 156.0, 110.0);

    // tabella dei tentativi
    let alto = 236.0;
    let riga = 62.0;
    let righe = r.total as f32;
    out.push(Segno::Riquadro { x: sinistra, y: alto, w: destra - sinistra, h: 34.0 + righe * riga, spessore: 2.0 });
    testo(&mut out, sinistra + 30.0, alto + 23.0, "#", 12.0, 700, Ancora::Centro, TENUE);
    testo(&mut out, sinistra + 80.0, alto + 23.0, &e.risultato, 12.0, 700, Ancora::Inizio, TENUE);
    linea(&mut out, sinistra, alto + 34.0, destra, alto + 34.0, 1.4);
    linea(&mut out, sinistra + 60.0, alto, sinistra + 60.0, alto + 34.0 + righe * riga, 1.4);
    for i in 0..r.total {
        let y = alto + 34.0 + i as f32 * riga;
        if i > 0 {
            linea(&mut out, sinistra, y, destra, y, 1.0);
        }
        testo(&mut out, sinistra + 30.0, y + 40.0, &(i + 1).to_string(), 22.0, 700, Ancora::Centro, INCHIOSTRO);
        match r.attempts.get(i) {
            Some(a) => {
                let valore = if a.trimmed { format!("({})", a.result) } else { a.result.clone() };
                testo(&mut out, sinistra + 80.0, y + 41.0, &valore, 26.0, 700, Ancora::Inizio, INCHIOSTRO);
                // "3 (E1)": il tentativo fatto con uno scramble di riserva
                if let Some(riserva) = a.label.rsplit_once('(').and_then(|(_, r)| r.strip_suffix(')')) {
                    testo(&mut out, destra - 14.0, y + 40.0, &format!("{} {riserva}", e.riserva), 12.0, 600, Ancora::Fine, TENUE);
                }
            }
            None => testo(&mut out, sinistra + 80.0, y + 41.0, "—", 22.0, 400, Ancora::Inizio, TENUE),
        }
    }
    // il cutoff si controlla dopo i primi tentativi: una riga più spessa
    if !r.cutoff.is_empty() {
        let dopo = if r.format == "ao5" { 2.0 } else { 1.0 };
        let y = alto + 34.0 + dopo * riga;
        linea(&mut out, sinistra, y, destra, y, 3.0);
        testo(&mut out, destra - 14.0, y - 8.0, &format!("{} {}", e.cutoff, r.cutoff), 11.0, 700, Ancora::Fine, TENUE);
    }

    let basso = alto + 34.0 + righe * riga + 46.0;
    let o_niente = |v: &str| if v.is_empty() { e.nessuno.clone() } else { v.to_owned() };
    campo(&mut out, &e.cutoff, &o_niente(&r.cutoff), sinistra, basso, 120.0);
    campo(&mut out, &e.limite, &o_niente(&r.limit), sinistra + 150.0, basso, 120.0);
    campo(&mut out, &e.migliore, &r.best, sinistra + 300.0, basso, 110.0);
    campo(&mut out, &e.media, if r.format == "ao5" || r.format == "mo3" { &r.average } else { "—" }, sinistra + 430.0, basso, 110.0);
    testo(&mut out, sinistra, ALTO - 34.0, &r.line, 11.0, 400, Ancora::Inizio, TENUE);
    out
}

fn colore(esadecimale: &str) -> tiny_skia::Color {
    let v = u32::from_str_radix(esadecimale.trim_start_matches('#'), 16).unwrap_or(0);
    tiny_skia::Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}

/// I due caratteri del foglio: normale (400) e grassetto (600 e 700, come nel PDF).
pub struct Caratteri {
    pub normale: Carattere,
    pub grassetto: Carattere,
}

impl Caratteri {
    pub fn trova() -> Option<Caratteri> {
        Some(Caratteri { normale: Carattere::trova("Segoe UI", 400.0)?, grassetto: Carattere::trova("Segoe UI", 700.0)? })
    }
}

/// Il foglio come immagine larga `largo` pixel (alta in proporzione), su carta bianca.
pub fn immagine(segni: &[Segno], car: &Caratteri, largo: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let k = largo as f32 / LARGO;
    let alto = (ALTO * k).round() as u32;
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(largo.max(1), alto.max(1));
    let mut pm = PixmapMut::from_bytes(buf.make_mut_bytes(), largo.max(1), alto.max(1))?;
    pm.fill(tiny_skia::Color::WHITE);
    let t = Transform::from_scale(k, k);
    let mut pennello = Paint { anti_alias: true, ..Paint::default() };
    pennello.set_color(colore(INCHIOSTRO));
    for s in segni {
        match s {
            Segno::Testo { x, y, testo, corpo, peso, ancora, colore: c } => {
                let car = if *peso >= 600 { &car.grassetto } else { &car.normale };
                let w = car.misura(testo, *corpo);
                let x = match ancora {
                    Ancora::Inizio => *x,
                    Ancora::Centro => x - w / 2.0,
                    Ancora::Fine => x - w,
                };
                let mut pb = PathBuilder::new();
                car.scrivi(&mut pb, testo, *corpo, x, *y);
                if let Some(path) = pb.finish() {
                    let mut p = pennello.clone();
                    p.set_color(colore(c));
                    pm.fill_path(&path, &p, FillRule::Winding, t, None);
                }
            }
            Segno::Linea { x1, y1, x2, y2, spessore } => {
                let mut pb = PathBuilder::new();
                pb.move_to(*x1, *y1);
                pb.line_to(*x2, *y2);
                if let Some(path) = pb.finish() {
                    pm.stroke_path(&path, &pennello, &Stroke { width: *spessore, ..Stroke::default() }, t, None);
                }
            }
            Segno::Riquadro { x, y, w, h, spessore } => {
                if let Some(path) = tiny_skia::Rect::from_xywh(*x, *y, *w, *h).map(PathBuilder::from_rect) {
                    pm.stroke_path(&path, &pennello, &Stroke { width: *spessore, ..Stroke::default() }, t, None);
                }
            }
        }
    }
    Some(buf)
}

/// Il foglio come PNG al doppio della misura (per la stampa).
pub fn png(segni: &[Segno], car: &Caratteri) -> Result<Vec<u8>, String> {
    let img = immagine(segni, car, (LARGO * 2.0) as u32).ok_or("immagine non creata")?;
    // carta bianca e opaca: i colori premoltiplicati sono già quelli veri
    let mut out = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, img.as_bytes(), img.width(), img.height(), image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Il foglio come PDF vettoriale in A4, con il testo vero (selezionabile): il disegno occupa
/// tutta la larghezza della pagina, centrato in altezza. I pesi 600 e 700 diventano grassetto.
pub fn pdf(segni: &[Segno], r: &RoundSummary) -> Vec<u8> {
    let mut pdf = Pdf::new(A4_LARGO, A4_ALTO);
    let k = (A4_LARGO / LARGO as f64).min(A4_ALTO / ALTO as f64);
    let (dx, dy) = ((A4_LARGO - LARGO as f64 * k) / 2.0, (A4_ALTO - ALTO as f64 * k) / 2.0);
    let (x, y) = (|v: f32| dx + v as f64 * k, |v: f32| dy + v as f64 * k);
    for s in segni {
        match s {
            Segno::Testo { x: tx, y: ty, testo, corpo, peso, ancora, colore } => {
                pdf.testo(x(*tx), y(*ty), testo, *corpo as f64 * k, *peso >= 600, *ancora, colore)
            }
            Segno::Linea { x1, y1, x2, y2, spessore } => pdf.linea(x(*x1), y(*y1), x(*x2), y(*y2), *spessore as f64 * k, INCHIOSTRO),
            Segno::Riquadro { x: rx, y: ry, w, h, spessore } => {
                pdf.rettangolo(x(*rx), y(*ry), *w as f64 * k, *h as f64 * k, *spessore as f64 * k, INCHIOSTRO)
            }
        }
    }
    pdf.byte(&titolo(r))
}

/// "Gara · 3x3 · Primo turno": il titolo del PDF.
pub fn titolo(r: &RoundSummary) -> String {
    [r.name.as_str(), r.event_name, r.round_name.as_str()].into_iter().filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Il nome proposto per il file salvato: "Gara 3x3 Primo turno.png", senza i caratteri che
/// Windows non accetta nei nomi.
pub fn nome_file(r: &RoundSummary, estensione: &str) -> String {
    let nome = [r.name.as_str(), r.event_name, r.round_name.as_str()].into_iter().filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join(" ");
    let pulito: String = nome.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '-' } else { c }).collect();
    let pulito = pulito.trim().trim_end_matches('.');
    format!("{}.{estensione}", if pulito.is_empty() { "foglio" } else { pulito })
}

#[cfg(test)]
mod test {
    use super::*;
    use la_app::core::AttemptView;

    fn turno() -> RoundSummary {
        let tentativo = |label: &str, result: &str, trimmed: bool| AttemptView { label: label.into(), result: result.into(), scramble: String::new(), trimmed };
        RoundSummary {
            id: "r1".into(),
            date: 0,
            event: "333".into(),
            event_name: "3x3",
            format: "ao5",
            total: 5,
            name: "Gara: prova/1".into(),
            round_name: "Primo turno".into(),
            competitor: "Alberto".into(),
            group: String::new(),
            competitor_id: String::new(),
            cutoff: "1:00".into(),
            limit: "10:00".into(),
            attempts: vec![tentativo("1", "12.50", false), tentativo("2", "11.02", true), tentativo("3 (E1)", "13.01", false)],
            best: "11.02".into(),
            average: "-".into(),
            made_cutoff: true,
            line: "3x3: 12.50 (11.02) 13.01".into(),
        }
    }

    fn etichette() -> Etichette {
        let e = |s: &str| s.to_owned();
        Etichette {
            evento: e("Evento"),
            turno: e("Turno"),
            gruppo: e("Gruppo"),
            id: e("ID"),
            concorrente: e("Concorrente"),
            risultato: e("Risultato"),
            cutoff: e("Cutoff"),
            limite: e("Limite"),
            migliore: e("Migliore"),
            media: e("Media"),
            riserva: e("Riserva"),
            nessuno: e("nessuno"),
        }
    }

    fn testi(s: &[Segno]) -> Vec<&str> {
        s.iter().filter_map(|s| if let Segno::Testo { testo, .. } = s { Some(testo.as_str()) } else { None }).collect()
    }

    #[test]
    fn il_foglio_ha_i_tentativi_e_le_righe_vuote() {
        let s = segni(&turno(), &etichette(), "19/11/2026, 15:33");
        let t = testi(&s);
        assert!(t.contains(&"12.50"));
        // escluso dalla media: tra parentesi
        assert!(t.contains(&"(11.02)"));
        // la riserva usata, a destra della riga
        assert!(t.contains(&"Riserva E1"));
        // due tentativi non ancora fatti: un trattino ciascuno
        assert_eq!(t.iter().filter(|v| **v == "—").count(), 4, "2 righe vuote + gruppo e ID vuoti");
        // il cutoff dopo il secondo tentativo, con la riga spessa
        assert!(s.iter().any(|s| matches!(s, Segno::Linea { spessore, y1, .. } if *spessore == 3.0 && *y1 == 236.0 + 34.0 + 2.0 * 62.0)));
        assert!(t.contains(&"Cutoff 1:00"));
        // la media non si può calcolare: il trattino del core
        assert!(t.contains(&"-"));
    }

    #[test]
    fn nome_del_file_senza_caratteri_vietati() {
        assert_eq!(nome_file(&turno(), "png"), "Gara- prova-1 3x3 Primo turno.png");
        assert_eq!(titolo(&turno()), "Gara: prova/1 · 3x3 · Primo turno");
    }

    #[test]
    fn pdf_e_png_si_creano() {
        let r = turno();
        let s = segni(&r, &etichette(), "19/11/2026, 15:33");
        let pdf = pdf(&s, &r);
        assert!(pdf.starts_with(b"%PDF-"));
        let Some(normale) = crate::tempo::da_file("C:/Windows/Fonts/segoeui.ttf", "Segoe UI", 400.0) else { return };
        let Some(grassetto) = crate::tempo::da_file("C:/Windows/Fonts/segoeuib.ttf", "Segoe UI", 700.0) else { return };
        let car = Caratteri { normale, grassetto };
        let img = immagine(&s, &car, 310).unwrap();
        assert_eq!((img.width(), img.height()), (310, 410));
        // carta bianca con qualcosa di scuro sopra
        let px = img.as_slice();
        assert_eq!(px[0], Rgba8Pixel { r: 255, g: 255, b: 255, a: 255 });
        assert!(px.iter().any(|p| p.r < 100));
        let png = png(&s, &car).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }
}
