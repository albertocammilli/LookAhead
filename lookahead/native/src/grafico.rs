//! I mattoni comuni dei grafici dell'app Python (`cstimerpro/ui/charts.py`), usati dal grafico
//! grande e dal Profilo: colori di `ChartTheme`, passi tondi della griglia, scritte degli assi,
//! spezzate e pallini disegnati con tiny-skia. Il grafico piccolo sotto la lista segue l'app
//! Tauri e sta in `compatto.rs`.

use la_core::model::Lang;
use slint::{Color, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Point, Pixmap, SpreadMode, Stroke, Transform};

/// Passi "tondi" dell'asse dei tempi (`_TIME_STEPS`).
pub const PASSI_TEMPO: [f64; 20] = [
    10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 15000.0, 30000.0, 60000.0, 120000.0, 300000.0,
    600000.0, 1800000.0, 3600000.0,
];

/// I colori di `ChartTheme`.
pub struct Colori {
    pub testo: Color,
    pub accento: Color,
    pub record: Color,
    pub dnf: Color,
    /// `surface`: l'anello intorno ai pallini.
    pub superficie: Color,
    pub tendenza: Color,
    /// `text_muted`.
    pub attenuato: Color,
    /// `tooltip_bg`.
    pub fumetto: Color,
    /// Le cinque tinte delle serie: ao5, ao12, ao50, ao100, tendenza.
    pub tavolozza: [Color; 5],
}

impl Colori {
    /// `ChartTheme(colors)`: tavolozza scura o chiara secondo lo sfondo.
    pub fn da(colori: &crate::tema::Colori) -> Colori {
        let bg = colori.get("bg");
        let scuro = crate::tema::scuro(bg);
        let hex = |s: &str| crate::tema::colore(s).unwrap_or_default();
        let tavolozza = if scuro { ["#4da1ff", "#f07c41", "#2cc990", "#a695ff", "#e86395"] } else { ["#2563eb", "#ea580c", "#0d9488", "#6d28d9", "#db2777"] };
        Colori {
            testo: colori.get("text"),
            accento: colori.get("accent"),
            record: colori.get("pb"),
            dnf: hex(if scuro { "#ff5c6c" } else { "#d93a44" }),
            superficie: mescola(bg, colori.get("panel"), 0.75),
            tendenza: hex(tavolozza[4]),
            attenuato: colori.get("text_muted"),
            fumetto: mescola(bg, colori.get("panel"), 0.92),
            tavolozza: tavolozza.map(hex),
        }
    }
}

/// `mix` di `ui/theme.py` (senza trasparenza).
pub fn mescola(a: Color, b: Color, t: f64) -> Color {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    Color::from_rgb_u8(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// `nice_ticks`: il primo passo che dà al massimo `quante` righe.
pub fn righe(basso: f64, alto: f64, quante: usize, passi: &[f64]) -> (Vec<f64>, f64) {
    let ampiezza = (alto - basso).max(1e-9);
    let passo = passi.iter().copied().find(|p| ampiezza / p <= quante as f64).unwrap_or(*passi.last().unwrap_or(&1.0));
    let mut v = (basso / passo).ceil() * passo;
    let mut out = Vec::new();
    while v <= alto + 1e-9 && out.len() < 100 {
        out.push(v);
        v += passo;
    }
    (out, passo)
}

/// `fmt_tick`: secondi con i decimali che servono al passo, minuti oltre il minuto.
pub fn scritta_tempo(ms: f64, passo: f64) -> String {
    let s = ms / 1000.0;
    let dec = if passo >= 1000.0 { 0 } else if passo >= 100.0 { 1 } else { 2 };
    if s >= 60.0 {
        let (m, r) = ((s / 60.0).floor(), s % 60.0);
        if dec == 0 {
            return format!("{}:{:02}", m as i64, r.round() as i64);
        }
        return format!("{}:{:0w$.p$}", m as i64, r, w = 3 + dec, p = dec);
    }
    format!("{s:.dec$}")
}

/// `fmt_count`: interi con il separatore delle migliaia della lingua.
pub fn scritta_conto(v: f64, lang: Lang) -> String {
    let n = v.round() as i64;
    let cifre = n.abs().to_string();
    let sep = if lang == Lang::It { '.' } else { ',' };
    let mut out = String::new();
    for (i, c) in cifre.chars().enumerate() {
        if i > 0 && (cifre.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// Percentile con l'interpolazione lineare di numpy.
pub fn percentile(ordinati: &[f64], p: f64) -> f64 {
    let pos = p / 100.0 * (ordinati.len() - 1) as f64;
    let (i, f) = (pos.floor() as usize, pos - pos.floor());
    let a = ordinati[i];
    ordinati.get(i + 1).map_or(a, |b| a + (b - a) * f)
}

/// Come [`percentile`] su valori in qualsiasi ordine, senza ordinarli tutti: una selezione
/// (lineare) al posto dell'ordinamento. Riordina `valori`.
pub fn percentile_scelto(valori: &mut [f64], p: f64) -> f64 {
    let pos = p / 100.0 * (valori.len() - 1) as f64;
    let (i, f) = (pos.floor() as usize, pos - pos.floor());
    let (_, a, sopra) = valori.select_nth_unstable_by(i, f64::total_cmp);
    let a = *a;
    match sopra.iter().copied().min_by(f64::total_cmp) {
        Some(b) => a + (b - a) * f,
        None => a,
    }
}

pub fn colore(c: Color, alfa: f64) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c.red(), c.green(), c.blue(), ((c.alpha() as f64) * alfa).round().clamp(0.0, 255.0) as u8)
}

pub fn pennello(c: Color, alfa: f64) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(colore(c, alfa));
    p.anti_alias = true;
    p
}

/// Pennello con sfumatura verticale da `y0` (`a_top`) a `y1` (`a_bot`), per barre e fasce d'area.
pub fn gradiente_verticale(y0: f32, y1: f32, c: Color, a_top: f64, a_bot: f64) -> Paint<'static> {
    let y1 = if (y1 - y0).abs() < 0.5 { y0 + 1.0 } else { y1 };
    let stops = vec![GradientStop::new(0.0, colore(c, a_top)), GradientStop::new(1.0, colore(c, a_bot))];
    if let Some(shader) = LinearGradient::new(Point::from_xy(0.0, y0), Point::from_xy(0.0, y1), stops, SpreadMode::Pad, Transform::identity()) {
        Paint { shader, anti_alias: true, ..Paint::default() }
    } else {
        pennello(c, a_top)
    }
}

/// Una spezzata in pixel fisici: `spessore` 0 = un pixel del dispositivo (il tratto "cosmetico"
/// che Qt usa per le linee dense).
pub fn spezzata(pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, alfa: f64, spessore: f64) {
    if punti.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(punti[0].0 as f32, punti[0].1 as f32);
    for p in &punti[1..] {
        pb.line_to(p.0 as f32, p.1 as f32);
    }
    let Some(path) = pb.finish() else { return };
    let stroke = Stroke { width: spessore.max(1.0) as f32, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    pm.stroke_path(&path, &pennello(c, alfa), &stroke, Transform::identity(), None);
}

/// `ring_dot`: pallino del colore con l'anello del colore della superficie (pixel fisici).
pub fn pallino(pm: &mut Pixmap, (x, y): (f64, f64), r: f64, anello: f64, c: Color, superficie: Color) {
    let Some(cerchio) = PathBuilder::from_circle(x as f32, y as f32, r as f32) else { return };
    pm.fill_path(&cerchio, &pennello(c, 1.0), FillRule::Winding, Transform::identity(), None);
    if anello > 0.0 {
        let stroke = Stroke { width: anello as f32, ..Default::default() };
        pm.stroke_path(&cerchio, &pennello(superficie, 1.0), &stroke, Transform::identity(), None);
    }
}

/// Decimazione M4 (`_decimate`): per ogni colonna di pixel primo, minimo, massimo e ultimo punto.
pub fn decima(punti: Vec<(f64, f64)>, scala: f64) -> Vec<(f64, f64)> {
    let colonna = |p: &(f64, f64)| (p.0 / scala).floor() as i64;
    let mut out = Vec::new();
    let mut i = 0;
    while i < punti.len() {
        let c = colonna(&punti[i]);
        let mut j = i;
        while j + 1 < punti.len() && colonna(&punti[j + 1]) == c {
            j += 1;
        }
        let min = (i..=j).min_by(|a, b| punti[*a].1.total_cmp(&punti[*b].1)).unwrap_or(i);
        let max = (i..=j).max_by(|a, b| punti[*a].1.total_cmp(&punti[*b].1)).unwrap_or(i);
        let mut tieni = vec![i, j, min, max];
        tieni.sort_unstable();
        tieni.dedup();
        out.extend(tieni.into_iter().map(|k| punti[k]));
        i = j + 1;
    }
    out
}

/// I pixel di tiny-skia così come sono, con l'alfa premoltiplicato: vanno mostrati con
/// [`immagine`] (`Image::from_rgba8_premultiplied`). Tornare ai colori diritti costava 8,5 ms a
/// ogni disegno del grafico grande a schermo intero; così è una copia (meno di 1 ms), e anche il
/// disegnatore software di Slint li compone senza un passaggio in più.
pub fn buffer(pm: &Pixmap) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height())
}

/// L'immagine di Slint di un [`buffer`] (alfa premoltiplicato).
pub fn immagine(b: SharedPixelBuffer<Rgba8Pixel>) -> slint::Image {
    slint::Image::from_rgba8_premultiplied(b)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn scritte_come_in_python() {
        assert_eq!(scritta_tempo(20000.0, 5000.0), "20");
        assert_eq!(scritta_tempo(17500.0, 500.0), "17.5");
        assert_eq!(scritta_tempo(65000.0, 5000.0), "1:05");
        assert_eq!(scritta_tempo(65500.0, 500.0), "1:05.5");
        assert_eq!(scritta_conto(1000.0, Lang::En), "1,000");
        assert_eq!(scritta_conto(12345.0, Lang::It), "12.345");
        assert_eq!(scritta_conto(500.0, Lang::It), "500");
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 50.0), 2.5);
    }

    #[test]
    fn percentile_senza_ordinare() {
        let valori: Vec<f64> = (0..997).map(|i| (i * i % 1009) as f64).collect();
        let mut ordinati = valori.clone();
        ordinati.sort_by(f64::total_cmp);
        for p in [0.0, 12.5, 50.0, 98.5, 100.0] {
            let mut v = valori.clone();
            assert_eq!(percentile_scelto(&mut v, p), percentile(&ordinati, p), "{p}");
        }
    }
}
