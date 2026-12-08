//! Il grafico piccolo sotto la lista, come `SessionChart.svelte` in modo compatto: le ultime
//! 100 solve, i singoli come linea sottile attenuata, ao5 e ao12 colorate sopra con una velatura
//! verticale leggera sotto la media principale, la retta di tendenza tratteggiata, i record in
//! giallo (pallini con contorno sui singoli, anelli sulle medie) e i DNF come croci rosse in alto.
//! Per finestre compatte (<= 400 solve) disegna spezzate morbide anti-alias; oltre 400 solve passa
//! alle colonnine per pixel. Le scritte degli assi e il riquadro sotto il mouse sono elementi di
//! Slint: il mouse non ridisegna niente.

use slint::{Color, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{
    Color as SkiaColor, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode, Stroke, StrokeDash,
    Transform,
};

/// Margini intorno ai dati (`PAD` compatto).
pub const SINISTRA: f64 = 38.0;
pub const DESTRA: f64 = 8.0;
pub const SOPRA: f64 = 8.0;
pub const SOTTO: f64 = 18.0;
/// Quante solve mostra (`TAIL` della pagina).
pub const CODA: usize = 100;

/// Il colore di una serie (`SERIES_COLORS` di `lib/chart.ts`).
pub fn colore_serie(kind: &str, singolo: Color) -> Color {
    let hex = match kind {
        "single" => return singolo,
        "ao5" => 0x6c8cff,
        "ao12" => 0x34d399,
        "ao25" => 0xf472b6,
        "ao50" => 0xa78bfa,
        "ao100" => 0xfb923c,
        "ao1000" => 0x22d3ee,
        _ => 0xc084fc,
    };
    Color::from_argb_encoded(0xff00_0000 | hex)
}

/// Passo "tondo" tra le righe (`niceStep`).
pub fn passo_tondo(ampiezza: f64, righe: f64) -> f64 {
    let grezzo = ampiezza / righe;
    let potenza = 10f64.powf(grezzo.log10().floor());
    let unita = grezzo / potenza;
    (if unita < 1.5 {
        1.0
    } else if unita < 3.5 {
        2.0
    } else if unita < 7.5 {
        5.0
    } else {
        10.0
    }) * potenza
}

/// Un tempo come `timeText`: "12.34", "1:02.50"; `sep` è il separatore dei decimali.
#[cfg(test)]
pub fn testo_tempo(ms: f64, decimali: usize, sep: &str) -> String {
    testo_valore(ms, decimali, sep, false)
}

/// Come [`testo_tempo`], ma con `mosse = true` non converte i valori >= 60 in minuti (`65` resta `"65"`).
pub fn testo_valore(ms: f64, decimali: usize, sep: &str, mosse: bool) -> String {
    let totale = ms.max(0.0) / 1000.0;
    if mosse {
        return format!("{totale:.decimali$}").replacen('.', sep, 1);
    }
    let minuti = (totale / 60.0).floor();
    let secondi = totale - minuti * 60.0;
    let testo = if minuti > 0.0 {
        let larghezza = if decimali > 0 { decimali + 3 } else { 2 };
        format!("{}:{:0>larghezza$}", minuti as i64, format!("{secondi:.decimali$}"))
    } else {
        format!("{secondi:.decimali$}")
    };
    testo.replacen('.', sep, 1)
}

/// Una serie: `single`, `ao5`...; `None` = niente (DNF o media che non c'è).
pub struct Serie<'a> {
    pub kind: &'a str,
    pub valori: &'a [Option<i64>],
}

pub struct Colori {
    #[allow(dead_code)]
    pub linea: Color,
    pub attenuato: Color,
    pub testo: Color,
    pub record: Color,
    pub pericolo: Color,
}

/// Dove sta il disegno: per le scritte e per i segni sotto il mouse.
#[derive(Clone, Copy, Debug, Default)]
pub struct Geometria {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub x0: f64,
    pub x1: f64,
    pub basso: f64,
    pub alto: f64,
}

impl Geometria {
    pub fn px(&self, i: f64) -> f64 {
        self.x + (i - self.x0) / (self.x1 - self.x0).max(1e-9) * self.w
    }

    pub fn py(&self, v: f64) -> f64 {
        self.y + self.h - (v - self.basso) / (self.alto - self.basso).max(1e-9) * self.h
    }
}

pub struct Disegno {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub geometria: Geometria,
    /// Righe della griglia: altezza e tempo.
    pub etichette_y: Vec<(f64, String)>,
    /// Numeri delle solve in basso: centro orizzontale e testo.
    pub etichette_x: Vec<(f64, String)>,
}

/// Minimo e massimo della serie per ogni colonna di pixel (`columns`): i punti che ci cadono e,
/// ai due bordi, il valore della retta tra i punti vicini, così le colonne si toccano.
fn colonne(valori: &[Option<i64>], x0: f64, x1: f64, larghe: usize) -> Vec<Option<(f64, f64)>> {
    let scala = (x1 - x0) / larghe as f64;
    let n = valori.len();
    let v = |i: usize| valori[i].map(|ms| ms as f64);
    let a = |x: f64| -> Option<f64> {
        if x < 0.0 {
            return None;
        }
        let i = x.floor() as usize;
        if i >= n {
            return None;
        }
        let f = x - i as f64;
        let base = v(i)?;
        if f < 1e-9 {
            Some(base)
        } else if i + 1 < n {
            Some(base + (v(i + 1)? - base) * f)
        } else {
            None
        }
    };
    let mut bordo = a(x0);
    (0..larghe)
        .map(|c| {
            let da = x0 + c as f64 * scala;
            let fino = da + scala;
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            if let Some(e) = bordo {
                lo = e;
                hi = e;
            }
            bordo = a(fino);
            if let Some(e) = bordo {
                lo = lo.min(e);
                hi = hi.max(e);
            }
            let mut i = da.ceil().max(0.0) as usize;
            while (i as f64) < fino && i < n {
                if let Some(x) = v(i) {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
                i += 1;
            }
            (lo.is_finite()).then_some((lo, hi))
        })
        .collect()
}

/// Le posizioni in cui una serie batte il suo minimo precedente (`recordsOf`).
fn record_di(valori: &[Option<i64>]) -> Vec<usize> {
    let mut meglio = i64::MAX;
    let mut fuori = Vec::new();
    for (i, v) in valori.iter().enumerate() {
        if let Some(v) = *v
            && v < meglio
        {
            meglio = v;
            fuori.push(i);
        }
    }
    fuori
}

fn pittura(c: Color, alfa: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.red(), c.green(), c.blue(), (c.alpha() as f32 * alfa).round() as u8);
    p.anti_alias = true;
    p
}

/// L'intervallo mostrato: le ultime `CODA` solve.
pub fn intervallo(n: usize) -> (f64, f64) {
    let x0 = if n > CODA { (n - CODA) as f64 } else { 0.0 };
    (x0, (n.max(2) - 1) as f64)
}

/// I valori estremi delle serie nell'intervallo, con il margine (`paint`, senza i punti).
pub fn scala(serie: &[Serie], x0: f64, x1: f64, larghe: usize) -> Option<(f64, f64, Vec<Vec<Option<(f64, f64)>>>)> {
    let colonne: Vec<_> = serie.iter().map(|s| colonne(s.valori, x0, x1, larghe)).collect();
    let (mut basso, mut alto) = (f64::INFINITY, f64::NEG_INFINITY);
    for (lo, hi) in colonne.iter().flatten().flatten() {
        basso = basso.min(*lo);
        alto = alto.max(*hi);
    }
    if !basso.is_finite() {
        return None;
    }
    if alto - basso < 200.0 {
        basso -= 100.0;
        alto += 100.0;
    }
    let margine = (alto - basso) * 0.06;
    Some(((basso - margine).max(0.0), alto + margine, colonne))
}

/// Disegna il grafico in `w × h` pixel logici con `s` pixel per pixel logico.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn disegna(serie: &[Serie], record: &[usize], dnf: &[usize], tendenza: bool, w: f64, h: f64, s: f64, colori: &Colori, sep: &str) -> Disegno {
    disegna_con(serie, record, dnf, tendenza, w, h, s, colori, sep, false)
}

#[allow(clippy::too_many_arguments)]
pub fn disegna_con(
    serie: &[Serie],
    record: &[usize],
    dnf: &[usize],
    tendenza: bool,
    w: f64,
    h: f64,
    s: f64,
    colori: &Colori,
    sep: &str,
    mosse: bool,
) -> Disegno {
    let pw = (w * s).round().max(1.0) as u32;
    let ph = (h * s).round().max(1.0) as u32;
    let mut pm = Pixmap::new(pw, ph).expect("misure positive");
    let mut g = Geometria { x: SINISTRA, y: SOPRA, w: w - SINISTRA - DESTRA, h: h - SOPRA - SOTTO, x0: 0.0, x1: 1.0, basso: 0.0, alto: 1.0 };
    let n = serie.iter().map(|s| s.valori.len()).max().unwrap_or(0);
    let vuoto = |pm: Pixmap, g| Disegno { immagine: immagine(pm), geometria: g, etichette_y: Vec::new(), etichette_x: Vec::new() };
    if g.w < 20.0 || g.h < 20.0 || n == 0 {
        return vuoto(pm, g);
    }
    let (x0, x1) = intervallo(n);
    let larghe = g.w.ceil() as usize;
    let Some((basso, alto, colonne)) = scala(serie, x0, x1, larghe) else { return vuoto(pm, g) };
    g = Geometria { x0, x1, basso, alto, ..g };
    let t = Transform::from_scale(s as f32, s as f32);
    let rettangolo = |pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, p: &Paint| {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            pm.fill_rect(r, p, t, None);
        }
    };

    // griglia: righe leggere e tempi a sinistra
    let passo = passo_tondo(alto - basso, (g.h / 40.0).floor().max(2.0));
    let decimali = if passo < 100.0 {
        2
    } else if passo < 1000.0 {
        1
    } else {
        0
    };
    let mut etichette_y = Vec::new();
    let riga = pittura(colori.testo, 0.07);
    let mut v = (basso / passo).ceil() * passo;
    while v <= alto {
        let y = g.py(v).round();
        rettangolo(&mut pm, g.x, y, g.w, 1.0, &riga);
        etichette_y.push((g.py(v), testo_valore(v, decimali, sep, mosse)));
        v += passo;
    }
    // numeri delle solve in basso
    let tacche = (g.w / 90.0).floor().max(2.0);
    let passo_x = passo_tondo((x1 - x0).max(1.0), tacche).round().max(1.0);
    let mut etichette_x = Vec::new();
    let mut i = (x0 / passo_x).ceil() * passo_x;
    while i <= x1 {
        if i >= 0.0 && (i as usize) < n {
            etichette_x.push((g.px(i), format!("{}", i as usize + 1)));
        }
        i += passo_x;
    }

    let compatto = x1 - x0 <= 400.0;
    let (primo_vis, ultimo_vis) = (x0.floor().max(0.0) as usize, x1.ceil().max(0.0) as usize);

    // velatura verticale morbida sotto la media principale (ao12, altrimenti ao5, altra media o singoli)
    if compatto {
        let ha_tratto = |s: &Serie| -> bool {
            let fine = ultimo_vis.min(s.valori.len().saturating_sub(1));
            primo_vis <= fine && s.valori[primo_vis..=fine].iter().filter(|v| v.is_some()).count() >= 2
        };
        let principale = serie
            .iter()
            .position(|s| s.kind == "ao12" && ha_tratto(s))
            .or_else(|| serie.iter().position(|s| s.kind == "ao5" && ha_tratto(s)))
            .or_else(|| serie.iter().rposition(|s| s.kind != "single" && ha_tratto(s)))
            .or_else(|| serie.iter().position(|s| s.kind == "single" && ha_tratto(s)));
        if let Some(k) = principale {
            let col = colore_serie(serie[k].kind, colori.attenuato);
            velatura_area(&mut pm, serie[k].valori, primo_vis, ultimo_vis, g, col, t);
        }
    }

    // i singoli sotto (attenuati), le medie sopra: spezzate morbide per finestre compatte,
    // colonnine per pixel oltre 400 solve
    let mut ordine: Vec<usize> = (0..serie.len()).collect();
    ordine.sort_by_key(|&k| serie[k].kind != "single");
    for k in ordine {
        let singolo = serie[k].kind == "single";
        let alfa = if singolo { 0.48 } else { 1.0 };
        let col = colore_serie(serie[k].kind, colori.attenuato);
        if compatto {
            let spesso = if singolo { 1.15 } else { 1.85 };
            let p = pittura(col, alfa);
            spezzata_serie(&mut pm, serie[k].valori, primo_vis, ultimo_vis, g, &p, spesso, t);
        } else {
            let spesso = if singolo { 1.2 } else { 2.0 };
            let p = pittura(col, alfa);
            for (c, col_val) in colonne[k].iter().enumerate() {
                let Some((lo, hi)) = *col_val else { continue };
                let cima = g.py(hi);
                rettangolo(&mut pm, g.x + c as f64 - (spesso - 1.0) / 2.0, cima - spesso / 2.0, spesso, (g.py(lo) - cima + spesso).max(spesso), &p);
            }
        }
    }

    // retta di tendenza dei singoli visibili
    if tendenza && let Some(singoli) = serie.iter().find(|s| s.kind == "single") {
        let (primo, ultimo) = (x0.floor().max(0.0) as usize, (x1.ceil() as usize).min(singoli.valori.len().saturating_sub(1)));
        let (mut m, mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for i in primo..=ultimo {
            if let Some(v) = singoli.valori.get(i).copied().flatten() {
                let (x, y) = (i as f64, v as f64);
                m += 1.0;
                sx += x;
                sy += y;
                sxx += x * x;
                sxy += x * y;
            }
        }
        let spread = m * sxx - sx * sx;
        if m >= 3.0 && spread > 0.0 {
            let pendenza = (m * sxy - sx * sy) / spread;
            let base = (sy - pendenza * sx) / m;
            let mut pb = PathBuilder::new();
            pb.move_to(g.px(primo as f64) as f32, g.py(base + pendenza * primo as f64) as f32);
            pb.line_to(g.px(ultimo as f64) as f32, g.py(base + pendenza * ultimo as f64) as f32);
            if let Some(path) = pb.finish() {
                let tratto = Stroke { width: 1.3, line_cap: LineCap::Round, dash: StrokeDash::new(vec![5.0, 4.0], 0.0), ..Stroke::default() };
                pm.stroke_path(&path, &pittura(colori.testo, 0.48), &tratto, t, None);
            }
        }
    }

    // record: pallini dorati con sottile contorno di stacco sui singoli, anelli sulle medie
    let giallo = pittura(colori.record, 1.0);
    let scuro = (colori.testo.red() as u32 + colori.testo.green() as u32 + colori.testo.blue() as u32) > 384;
    let contorno = pittura(if scuro { Color::from_argb_u8(150, 12, 14, 18) } else { Color::from_argb_u8(215, 255, 255, 255) }, 1.0);
    let dentro = |i: usize| (i as f64) >= x0.floor() && (i as f64) <= x1.ceil();
    for serie in serie {
        let singolo = serie.kind == "single";
        let segni = if singolo { record.to_vec() } else { record_di(serie.valori) };
        for i in segni {
            let Some(v) = serie.valori.get(i).copied().flatten() else { continue };
            if !dentro(i) || (v as f64) > alto || (v as f64) < basso {
                continue;
            }
            let (cx, cy) = (g.px(i as f64) as f32, g.py(v as f64) as f32);
            if singolo {
                if let Some(c) = PathBuilder::from_circle(cx, cy, 3.8) {
                    pm.fill_path(&c, &contorno, FillRule::Winding, t, None);
                }
                if let Some(c) = PathBuilder::from_circle(cx, cy, 2.8) {
                    pm.fill_path(&c, &giallo, FillRule::Winding, t, None);
                }
            } else if let Some(c) = PathBuilder::from_circle(cx, cy, 2.8) {
                pm.stroke_path(&c, &giallo, &Stroke { width: 1.4, ..Stroke::default() }, t, None);
            }
        }
    }

    // DNF: croci rosse arrotondate in alto
    let rosso = pittura(colori.pericolo, 0.85);
    let croce = Stroke { width: 1.4, line_cap: LineCap::Round, ..Stroke::default() };
    for &i in dnf {
        if !dentro(i) {
            continue;
        }
        let (x, y) = (g.px(i as f64) as f32 - 4.0, g.y as f32 + 2.0);
        let mut pb = PathBuilder::new();
        pb.move_to(x + 1.0, y + 1.0);
        pb.line_to(x + 7.0, y + 7.0);
        pb.move_to(x + 7.0, y + 1.0);
        pb.line_to(x + 1.0, y + 7.0);
        if let Some(path) = pb.finish() {
            pm.stroke_path(&path, &rosso, &croce, t, None);
        }
    }

    Disegno { immagine: immagine(pm), geometria: g, etichette_y, etichette_x }
}

/// Velatura verticale sfumata (13% -> 0%) sotto i tratti continui della serie principale.
fn velatura_area(pm: &mut Pixmap, valori: &[Option<i64>], primo: usize, ultimo: usize, g: Geometria, colore: Color, t: Transform) {
    let fine = ultimo.min(valori.len().saturating_sub(1));
    if primo > fine {
        return;
    }
    let base_y = (g.y + g.h) as f32;
    let mut pb = PathBuilder::new();
    let mut tratto: Vec<(f32, f32)> = Vec::new();
    let chiudi_tratto = |pb: &mut PathBuilder, punti: &mut Vec<(f32, f32)>| {
        if punti.len() >= 2 {
            let (x_inizio, y_inizio) = punti[0];
            let (x_fine, _) = punti[punti.len() - 1];
            pb.move_to(x_inizio, y_inizio);
            for &(x, y) in &punti[1..] {
                pb.line_to(x, y);
            }
            pb.line_to(x_fine, base_y);
            pb.line_to(x_inizio, base_y);
            pb.close();
        }
        punti.clear();
    };
    for i in primo..=fine {
        if let Some(v) = valori[i] {
            tratto.push((g.px(i as f64) as f32, g.py(v as f64) as f32));
        } else {
            chiudi_tratto(&mut pb, &mut tratto);
        }
    }
    chiudi_tratto(&mut pb, &mut tratto);
    let Some(path) = pb.finish() else { return };
    let alfa_cima = (colore.alpha() as f32 * 0.13).round() as u8;
    let cima = SkiaColor::from_rgba8(colore.red(), colore.green(), colore.blue(), alfa_cima);
    let fondo = SkiaColor::from_rgba8(colore.red(), colore.green(), colore.blue(), 0);
    let Some(grad) = LinearGradient::new(
        Point::from_xy(0.0, g.y as f32),
        Point::from_xy(0.0, base_y),
        vec![GradientStop::new(0.0, cima), GradientStop::new(1.0, fondo)],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let paint = Paint { shader: grad, anti_alias: true, ..Paint::default() };
    pm.fill_path(&path, &paint, FillRule::Winding, t, None);
}

/// Spezzata anti-alias con giunzioni arrotondate per finestre compatte (gestisce anche buchi e punti isolati).
#[allow(clippy::too_many_arguments)]
fn spezzata_serie(pm: &mut Pixmap, valori: &[Option<i64>], primo: usize, ultimo: usize, g: Geometria, paint: &Paint, spesso: f32, t: Transform) {
    let fine = ultimo.min(valori.len().saturating_sub(1));
    if primo > fine {
        return;
    }
    let mut pb = PathBuilder::new();
    let mut iniziato = false;
    let mut ultimo_punto: Option<(f32, f32)> = None;
    let mut lunghezza = 0usize;
    for i in primo..=fine {
        if let Some(v) = valori[i] {
            let (x, y) = (g.px(i as f64) as f32, g.py(v as f64) as f32);
            if !iniziato {
                pb.move_to(x, y);
                iniziato = true;
                lunghezza = 1;
            } else {
                pb.line_to(x, y);
                lunghezza += 1;
            }
            ultimo_punto = Some((x, y));
        } else {
            if lunghezza == 1
                && let Some((x, y)) = ultimo_punto
            {
                pb.line_to(x + 0.01, y);
            }
            iniziato = false;
            lunghezza = 0;
            ultimo_punto = None;
        }
    }
    if lunghezza == 1
        && let Some((x, y)) = ultimo_punto
    {
        pb.line_to(x + 0.01, y);
    }
    let Some(path) = pb.finish() else { return };
    let tratto = Stroke { width: spesso, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    pm.stroke_path(&path, paint, &tratto, t, None);
}

/// I pixel di tiny-skia come sono (alfa premoltiplicato, `Image::from_rgba8_premultiplied`).
fn immagine(pm: Pixmap) -> SharedPixelBuffer<Rgba8Pixel> {
    crate::grafico::buffer(&pm)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn passi_e_tempi_come_la_pagina() {
        assert_eq!(passo_tondo(1000.0, 4.0), 200.0);
        assert_eq!(passo_tondo(3000.0, 2.0), 2000.0);
        assert_eq!(testo_tempo(12340.0, 2, "."), "12.34");
        assert_eq!(testo_tempo(62500.0, 1, ","), "1:02,5");
        assert_eq!(testo_tempo(65000.0, 0, "."), "1:05");
        assert_eq!(intervallo(250), (150.0, 249.0));
        assert_eq!(intervallo(1), (0.0, 1.0));
    }

    #[test]
    fn colonne_toccano_i_vicini() {
        let v = [Some(1000), Some(2000), None, Some(3000)];
        let c = colonne(&v, 0.0, 3.0, 3);
        assert_eq!(c[0], Some((1000.0, 2000.0)));
        assert_eq!(c[1], Some((2000.0, 2000.0)));
        assert_eq!(record_di(&v), vec![0]);
    }

    #[test]
    fn il_disegno_ha_la_misura_giusta() {
        let v: Vec<Option<i64>> = (0..150).map(|i| if i % 17 == 0 { None } else { Some(10_000 + (i * 37 % 900) as i64) }).collect();
        let colori = Colori { linea: Color::from_rgb_u8(40, 40, 40), attenuato: Color::from_rgb_u8(128, 128, 128), testo: Color::from_rgb_u8(255, 255, 255), record: Color::from_rgb_u8(255, 181, 71), pericolo: Color::from_rgb_u8(255, 93, 108) };
        let d = disegna(&[Serie { kind: "single", valori: &v }], &[1, 5], &[17, 34], true, 220.0, 130.0, 1.25, &colori, ".");
        assert_eq!((d.immagine.width(), d.immagine.height()), (275, 163));
        assert_eq!(d.geometria.x0, 50.0);
        assert!(!d.etichette_y.is_empty() && !d.etichette_x.is_empty());
    }

    #[test]
    fn spezzata_e_velatura_disegnano_le_medie() {
        let singoli: Vec<Option<i64>> = (0..40).map(|i| if i == 15 { None } else { Some(12_000 + ((i * 53) % 700) as i64) }).collect();
        let ao5: Vec<Option<i64>> = (0..40).map(|i| if i < 4 || i == 15 { None } else { Some(12_300 - i as i64 * 4) }).collect();
        let ao12: Vec<Option<i64>> = (0..40).map(|i| if i < 11 { None } else { Some(12_250 - i as i64 * 2) }).collect();
        let colori = Colori {
            linea: Color::from_rgb_u8(210, 210, 210),
            attenuato: Color::from_rgb_u8(110, 110, 110),
            testo: Color::from_rgb_u8(24, 24, 28),
            record: Color::from_rgb_u8(217, 119, 6),
            pericolo: Color::from_rgb_u8(220, 38, 38),
        };
        let d = disegna(
            &[Serie { kind: "single", valori: &singoli }, Serie { kind: "ao5", valori: &ao5 }, Serie { kind: "ao12", valori: &ao12 }],
            &[0, 12],
            &[15],
            true,
            260.0,
            140.0,
            1.0,
            &colori,
            ".",
        );
        let accesi = d.immagine.as_slice().iter().filter(|p| p.a > 0).count();
        assert!(accesi > 100);
    }
}
