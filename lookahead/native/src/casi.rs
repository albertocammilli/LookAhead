//! Il disegno di un caso dell'Algorithm trainer (`CaseIcon.svelte` dell'app Tauri), con
//! tiny-skia: visto dall'alto con le strisce dei lati (EG: anche lo strato sotto), oppure le
//! facce U, F e R con lo slot davanti a destra (ZBLS, WV). Pyraminx, Megaminx e Skewb sono visti
//! dall'alto con i contorni del loro modello (`la_puzzles::cases_geo::top_view`). Gli adesivi arrivano dal core come una
//! riga di caratteri (`la_app::core::training`): `0`...`5` = faccia del modello, `g` = grigio.

use la_puzzles::Puzzle;
use la_puzzles::cases_geo::{self, TopSticker};
use tiny_skia::{FillRule, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::puzzle::Rgb;

/// Il grigio degli adesivi che non contano per il set.
const GRIGIO: Rgb = Rgb(0x5b, 0x60, 0x70);

/// Come si disegnano i casi di un set: vista (`top`, `slot` o il nome di un modello che non è un
/// cubo), lato del cubo, giri di lati.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forma<'a> {
    pub vista: &'a str,
    pub lato: usize,
    pub giri: usize,
}

fn pennello(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, 255);
    p.anti_alias = true;
    p
}

fn rettangolo(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r <= 0.0 {
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            pb.push_rect(rect);
        }
        return;
    }
    // angoli arrotondati con quarti di cerchio approssimati (come `rx` dell'SVG)
    let k = 0.552_284_8 * r;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
}

fn riempi(pm: &mut Pixmap, t: Transform, colore: Rgb, disegna: impl FnOnce(&mut PathBuilder)) {
    let mut pb = PathBuilder::new();
    disegna(&mut pb);
    if let Some(path) = pb.finish() {
        pm.fill_path(&path, &pennello(colore), FillRule::Winding, t, None);
    }
}

/// Il caso in un quadrato di `px` pixel veri. `facce` colora le facce del modello (nell'ordine
/// delle cifre degli adesivi), `corpo` è la plastica. `None` senza adesivi.
pub fn disegna(adesivi: &str, forma: Forma, facce: &[Rgb], corpo: Rgb, px: u32) -> Option<Pixmap> {
    if adesivi.is_empty() || px == 0 {
        return None;
    }
    let mut pm = Pixmap::new(px, px)?;
    let t = Transform::from_scale(px as f32 / 100.0, px as f32 / 100.0);
    let celle: Vec<char> = adesivi.chars().collect();
    let colore = |i: usize| -> Rgb {
        match celle.get(i) {
            Some('g') | None => GRIGIO,
            Some(c) => c.to_digit(10).and_then(|d| facce.get(d as usize).copied()).unwrap_or(Rgb(0x88, 0x88, 0x88)),
        }
    };
    let modello = Puzzle::from_name(forma.vista).map(cases_geo::top_view).unwrap_or_default();
    if forma.vista == "slot" {
        slot(&mut pm, t, &colore, corpo);
    } else if !modello.is_empty() {
        dal_modello(&mut pm, t, &colore, corpo, modello);
    } else {
        sopra(&mut pm, t, &colore, corpo, forma.lato.max(1), forma.giri.max(1));
    }
    Some(pm)
}

/// Vista dall'alto: lo strato sopra e, per ogni giro, le strisce dietro, a destra, davanti e a
/// sinistra.
fn sopra(pm: &mut Pixmap, t: Transform, colore: &dyn Fn(usize) -> Rgb, corpo: Rgb, n: usize, giri: usize) {
    let nf = n as f32;
    let unit = 100.0 / (nf + 0.9 + 0.8 * (giri as f32 - 1.0));
    let striscia = unit * 0.32;
    let o = (100.0 - unit * nf) / 2.0;
    let gap = unit * 0.07;
    riempi(pm, t, corpo, |pb| rettangolo(pb, o - gap, o - gap, unit * nf + 2.0 * gap, unit * nf + 2.0 * gap, gap * 2.0));
    for r in 0..n {
        for c in 0..n {
            let (x, y) = (o + c as f32 * unit + gap, o + r as f32 * unit + gap);
            riempi(pm, t, colore(r * n + c), |pb| rettangolo(pb, x, y, unit - 2.0 * gap, unit - 2.0 * gap, gap * 1.5));
        }
    }
    let lungo = unit - 2.0 * gap;
    let mut off = striscia + gap * 2.0;
    for giro in 0..giri {
        let base = n * n + giro * 4 * n;
        for k in 0..n {
            let kf = k as f32;
            // dietro, destra (dal davanti), davanti, sinistra
            let pezzi = [
                (o + kf * unit + gap, o - off, lungo, striscia, base + k),
                (o + nf * unit + off - striscia, o + (nf - 1.0 - kf) * unit + gap, striscia, lungo, base + n + k),
                (o + kf * unit + gap, o + nf * unit + off - striscia, lungo, striscia, base + 2 * n + k),
                (o - off, o + kf * unit + gap, striscia, lungo, base + 3 * n + k),
            ];
            for (x, y, w, h, i) in pezzi {
                riempi(pm, t, colore(i), |pb| rettangolo(pb, x, y, w, h, gap));
            }
        }
        off += striscia + gap;
    }
}

/// Un puzzle visto dall'alto con gli adesivi del suo modello: prima la plastica, poi gli adesivi
/// un po' più stretti, così resta una riga scura tra l'uno e l'altro.
fn dal_modello(pm: &mut Pixmap, t: Transform, colore: &dyn Fn(usize) -> Rgb, corpo: Rgb, modello: &[TopSticker]) {
    let bordo = 0.8f32;
    let tratto = Stroke { width: bordo * 2.0, line_join: LineJoin::Round, ..Default::default() };
    let contorno = |s: &TopSticker| {
        let mut pb = PathBuilder::new();
        for (i, p) in s.outline.iter().enumerate() {
            if i == 0 { pb.move_to(p[0] as f32, p[1] as f32) } else { pb.line_to(p[0] as f32, p[1] as f32) }
        }
        pb.close();
        pb.finish()
    };
    let contorni: Vec<_> = modello.iter().map(contorno).collect();
    for path in contorni.iter().flatten() {
        pm.fill_path(path, &pennello(corpo), FillRule::Winding, t, None);
    }
    for (i, path) in contorni.iter().enumerate() {
        let Some(path) = path else { continue };
        pm.fill_path(path, &pennello(colore(i)), FillRule::Winding, t, None);
    }
    // le righe sopra i colori: metà del tratto cade in ognuno dei due adesivi vicini
    for path in contorni.iter().flatten() {
        pm.stroke_path(path, &pennello(corpo), &tratto, t, None);
    }
}

/// ZBLS e WV: le facce U, F e R in prospettiva, con lo slot davanti a destra.
fn slot(pm: &mut Pixmap, t: Transform, colore: &dyn Fn(usize) -> Rgb, corpo: Rgb) {
    let u = 20.0f32;
    let ox = (100.0 - 4.5 * u) / 2.0;
    let oy = (100.0 - 4.5 * u) / 2.0 + 1.5 * u;
    // x verso destra, d verso il fondo, y verso il basso
    let pt = |x: f32, d: f32, y: f32| -> (f32, f32) { (ox + x * u + d * 0.5 * u, oy - d * 0.5 * u + y * u) };
    let poligono = |pb: &mut PathBuilder, punti: &[(f32, f32)]| {
        pb.move_to(punti[0].0, punti[0].1);
        for p in &punti[1..] {
            pb.line_to(p.0, p.1);
        }
        pb.close();
    };
    let stringi = |punti: [(f32, f32); 4]| -> [(f32, f32); 4] {
        let cx = punti.iter().map(|p| p.0).sum::<f32>() / 4.0;
        let cy = punti.iter().map(|p| p.1).sum::<f32>() / 4.0;
        punti.map(|(x, y)| (x + (cx - x) * 0.14, y + (cy - y) * 0.14))
    };
    let contorni = [
        [pt(0.0, 0.0, 0.0), pt(3.0, 0.0, 0.0), pt(3.0, 3.0, 0.0), pt(0.0, 3.0, 0.0)],
        [pt(0.0, 0.0, 0.0), pt(3.0, 0.0, 0.0), pt(3.0, 0.0, 3.0), pt(0.0, 0.0, 3.0)],
        [pt(3.0, 0.0, 0.0), pt(3.0, 3.0, 0.0), pt(3.0, 3.0, 3.0), pt(3.0, 0.0, 3.0)],
    ];
    let tratto = Stroke { width: u * 0.12, line_join: LineJoin::Round, ..Default::default() };
    for c in &contorni {
        let mut pb = PathBuilder::new();
        poligono(&mut pb, c);
        if let Some(path) = pb.finish() {
            pm.fill_path(&path, &pennello(corpo), FillRule::Winding, t, None);
            pm.stroke_path(&path, &pennello(corpo), &tratto, t, None);
        }
    }
    for r in 0..3 {
        for c in 0..3 {
            let (rf, cf) = (r as f32, c as f32);
            let i = r * 3 + c;
            let su = stringi([pt(cf, 3.0 - rf, 0.0), pt(cf + 1.0, 3.0 - rf, 0.0), pt(cf + 1.0, 2.0 - rf, 0.0), pt(cf, 2.0 - rf, 0.0)]);
            let davanti = stringi([pt(cf, 0.0, rf), pt(cf + 1.0, 0.0, rf), pt(cf + 1.0, 0.0, rf + 1.0), pt(cf, 0.0, rf + 1.0)]);
            let destra = stringi([pt(3.0, cf, rf), pt(3.0, cf + 1.0, rf), pt(3.0, cf + 1.0, rf + 1.0), pt(3.0, cf, rf + 1.0)]);
            riempi(pm, t, colore(i), |pb| poligono(pb, &su));
            riempi(pm, t, colore(9 + i), |pb| poligono(pb, &davanti));
            riempi(pm, t, colore(18 + i), |pb| poligono(pb, &destra));
        }
    }
}

/// Il disegno come immagine di Slint (tiny-skia è premoltiplicato come `from_rgba8_premultiplied`).
pub fn immagine(pm: &Pixmap) -> slint::Image {
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height());
    slint::Image::from_rgba8_premultiplied(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACCE: [Rgb; 6] = [Rgb(255, 255, 0), Rgb(255, 0, 0), Rgb(0, 160, 0), Rgb(255, 255, 255), Rgb(255, 128, 0), Rgb(0, 0, 255)];

    fn pixel(pm: &Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
        let p = pm.pixel(x, y).expect("dentro").demultiply();
        (p.red(), p.green(), p.blue(), p.alpha())
    }

    #[test]
    fn vista_dall_alto() {
        // PLL: nove adesivi gialli sopra, i lati con i colori delle facce
        let adesivi = format!("000000000{}", "123412341234");
        let pm = disegna(&adesivi, Forma { vista: "top", lato: 3, giri: 1 }, &FACCE, Rgb(17, 17, 17), 100).expect("disegno");
        assert_eq!(pixel(&pm, 50, 50), (255, 255, 0, 255), "il centro è giallo");
        assert_eq!(pixel(&pm, 1, 1).3, 0, "gli angoli sono trasparenti");
        // la striscia davanti (in basso) del primo giro: 2 = verde... la terza serie di adesivi
        let davanti = pixel(&pm, 50, 96);
        assert_eq!(davanti.3, 255);
        assert_ne!((davanti.0, davanti.1, davanti.2), (255, 255, 0));
    }

    #[test]
    fn altri_puzzle_dall_alto() {
        let nove = [FACCE.as_slice(), &[Rgb(1, 2, 3); 6]].concat();
        for (vista, adesivi) in [("pyraminx", 27), ("megaminx", 26), ("skewb", 17)] {
            let pm = disegna(&"0".repeat(adesivi), Forma { vista, lato: 0, giri: 0 }, &nove, Rgb(17, 17, 17), 100).expect("disegno");
            // lo Skewb visto dall'alto è un quadrato e riempie il riquadro, gli altri no
            assert_eq!(pixel(&pm, 1, 1).3 == 0, vista != "skewb", "{vista}: angoli del riquadro");
            let gialli = (0..100).flat_map(|x| (0..100).map(move |y| (x, y))).filter(|&(x, y)| pixel(&pm, x, y) == (255, 255, 0, 255)).count();
            assert!(gialli > 1500, "{vista}: {gialli} pixel colorati");
        }
    }

    #[test]
    fn grigio_e_slot() {
        let pm = disegna(&"g".repeat(21), Forma { vista: "top", lato: 3, giri: 1 }, &FACCE, Rgb(0, 0, 0), 60).expect("disegno");
        let c = pixel(&pm, 30, 30);
        assert_eq!((c.0, c.1, c.2), (GRIGIO.0, GRIGIO.1, GRIGIO.2));
        // ZBLS: tre facce, il centro del disegno è pieno
        let pm = disegna(&"0".repeat(27), Forma { vista: "slot", lato: 3, giri: 0 }, &FACCE, Rgb(0, 0, 0), 100).expect("disegno");
        assert_eq!(pixel(&pm, 50, 50).3, 255);
        // niente adesivi: niente disegno
        assert!(disegna("", Forma { vista: "top", lato: 3, giri: 1 }, &FACCE, Rgb(0, 0, 0), 50).is_none());
    }
}
