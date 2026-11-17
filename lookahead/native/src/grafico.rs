//! Il grafico piccolo sotto la lista (`SessionChart` compatto, `_paint_simple` di
//! `cstimerpro/ui/charts.py`): tutte le solve, i singoli in grigio con ao5 (blu) e ao12
//! (arancio) sopra, la retta di tendenza se scelta, i DNF all'altezza del tempo del timer e i
//! record in giallo come pallini con l'anello. Disegnato con tiny-skia in un'immagine; le scritte
//! degli assi e il tooltip sono elementi di Slint (il mouse non ridisegna mai l'immagine).

use la_core::analysis::linear_trend;
use la_core::model::Lang;
use slint::{Color, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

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
    pub ao5: Color,
    pub ao12: Color,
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
        let tavolozza = if scuro { ["#3987e5", "#d95926", "#199e70", "#9085e9", "#d55181"] } else { ["#2a78d6", "#eb6834", "#1baf7a", "#4a3aa7", "#e87ba4"] };
        Colori {
            testo: colori.get("text"),
            accento: colori.get("accent"),
            record: colori.get("pb"),
            dnf: hex(if scuro { "#ff5c6c" } else { "#d93a44" }),
            superficie: mescola(bg, colori.get("panel"), 0.75),
            ao5: hex(tavolozza[0]),
            ao12: hex(tavolozza[1]),
            tendenza: hex(tavolozza[4]),
            attenuato: colori.get("text_muted"),
            fumetto: mescola(bg, colori.get("panel"), 0.9),
            tavolozza: tavolozza.map(hex),
        }
    }
}

/// `mix` di `ui/theme.py` (senza trasparenza).
pub fn mescola(a: Color, b: Color, t: f64) -> Color {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0) as u8;
    Color::from_rgb_u8(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// I dati di una sessione per il grafico.
pub struct Serie<'a> {
    /// Singoli con le penalità; `None` = DNF.
    pub valori: &'a [Option<i64>],
    pub ao5: &'a [Option<i64>],
    pub ao12: &'a [Option<i64>],
    /// Tempo del timer (dove sta un DNF).
    pub grezzi: &'a [i64],
    pub record: &'a [usize],
}

/// Scala verticale (dipende solo dai dati): estremi, righe della griglia e loro scritte.
pub struct ScalaY {
    pub basso: f64,
    pub alto: f64,
    pub righe: Vec<(f64, String)>,
}

impl ScalaY {
    /// La scritta più lunga, da misurare per il margine sinistro.
    pub fn piu_lunga(&self) -> String {
        self.righe.iter().map(|r| r.1.clone()).max_by_key(|t| t.chars().count()).unwrap_or_default()
    }
}

/// Le misure del carattere piccolo (`small_font(-1.5)`), prese da Slint, in pixel logici.
pub struct Misure {
    /// Margine sinistro: la scritta più larga dell'asse y (almeno "00") più 8.
    pub sinistra: f64,
    /// Altezza di una riga di testo.
    pub riga: f64,
    /// Larghezza di "0000".
    pub quattro: f64,
}

/// Il rettangolo dei dati e la mappa da indice / tempo a pixel logici.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mappa {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub n: usize,
    pub basso: f64,
    pub alto: f64,
}

impl Mappa {
    /// `X(i)` con la vista intera (da -0,5 a n - 0,5).
    pub fn x_di(&self, i: f64) -> f64 {
        self.x + (i + 0.5) / self.n.max(1) as f64 * self.w
    }

    /// `Y(v)` con i tempi fuori scala sul bordo (`clamp=True`).
    pub fn y_di(&self, v: f64) -> f64 {
        let v = v.clamp(self.basso, self.alto);
        self.y + self.h - (v - self.basso) / (self.alto - self.basso) * self.h
    }
}

pub struct Disegno {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub mappa: Mappa,
    /// Scritte dell'asse x: centro in pixel logici e testo.
    pub etichette_x: Vec<(f64, String)>,
    /// Righe della griglia: posizione in pixel logici dall'alto e testo.
    pub etichette_y: Vec<(f64, String)>,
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

/// Estremi e righe dell'asse y: un tempo lunghissimo non schiaccia il resto (98,5° percentile).
pub fn scala_y(valori: &[Option<i64>]) -> ScalaY {
    let mut ok: Vec<f64> = valori.iter().flatten().map(|v| *v as f64).collect();
    let (lo, hi) = if ok.is_empty() {
        (0.0, 1000.0)
    } else {
        ok.sort_by(f64::total_cmp);
        let hi = if ok.len() >= 30 { percentile(&ok, 98.5) } else { ok[ok.len() - 1] };
        (ok[0], hi)
    };
    let margine = ((hi - lo) * 0.08).max(50.0);
    let (basso, alto) = ((lo - margine).max(0.0), hi + margine);
    let (valori, passo) = righe(basso, alto, 3, &PASSI_TEMPO);
    ScalaY { basso, alto, righe: valori.into_iter().map(|v| (v, scritta_tempo(v, passo))).collect() }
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

/// Il grafico su una tela di `w` × `h` pixel logici, `scala` pixel fisici per pixel logico.
#[allow(clippy::too_many_arguments)]
pub fn disegna(s: &Serie, sy: &ScalaY, misure: &Misure, w: f64, h: f64, scala: f64, tendenza: bool, colori: &Colori, lang: Lang) -> Disegno {
    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph).expect("misura del grafico");
    let n = s.valori.len();
    let mappa = Mappa {
        x: misure.sinistra,
        y: 8.0,
        w: (w - misure.sinistra - 8.0).max(10.0),
        h: (h - 16.0 - misure.riga).max(10.0),
        n,
        basso: sy.basso,
        alto: sy.alto,
    };
    let fis = |(x, y): (f64, f64)| (x * scala, y * scala);
    if n == 0 {
        return Disegno { immagine: buffer(&pm), mappa, etichette_x: Vec::new(), etichette_y: Vec::new() };
    }

    // griglia: righe da un pixel logico con le scritte a sinistra (le scrive Slint)
    let griglia = colori.testo;
    let mut etichette_y = Vec::new();
    for (v, testo) in &sy.righe {
        let y = mappa.y_di(*v);
        spezzata(&mut pm, &[fis((mappa.x, y)), fis((mappa.x + mappa.w, y))], griglia, 0.07, scala);
        etichette_y.push((y, testo.clone()));
    }
    // asse x: numeri delle solve, quanti ne stanno
    let conti: Vec<f64> = std::iter::successors(Some(1.0_f64), |k| (k * 10.0 < 1e9).then_some(k * 10.0)).flat_map(|k| [k, 2.0 * k, 5.0 * k]).collect();
    let quante = ((mappa.w / (misure.quattro + 22.0)) as usize).max(2);
    let (xt, _) = righe(1.0, n as f64, quante, &conti);
    let etichette_x = xt.iter().map(|t| (mappa.x_di(t - 1.0), scritta_conto(*t, lang))).collect();

    // i singoli validi (i DNF non hanno un tempo: la linea li scavalca), poi ao12 e ao5 sopra
    let denso = n as f64 > mappa.w * 0.7;
    let linea = |serie: &[Option<i64>]| -> Vec<(f64, f64)> {
        let punti: Vec<(f64, f64)> = serie.iter().enumerate().filter_map(|(i, v)| v.map(|v| fis((mappa.x_di(i as f64), mappa.y_di(v as f64))))).collect();
        if punti.len() as f64 > 3.0 * mappa.w { decima(punti, scala) } else { punti }
    };
    let singoli = linea(s.valori);
    if singoli.len() > 1 {
        spezzata(&mut pm, &singoli, colori.testo, 0.55, if denso { 1.0 } else { scala });
    } else if let Some(p) = singoli.first() {
        pallino(&mut pm, *p, 2.5 * scala, 0.0, colori.accento, colori.superficie);
    }
    for (serie, c) in [(s.ao12, colori.ao12), (s.ao5, colori.ao5)] {
        let punti = linea(serie);
        spezzata(&mut pm, &punti, c, 0.9, if denso { 1.0 } else { 1.7 * scala });
    }
    if tendenza && n >= 2 {
        let x: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let y: Vec<f64> = s.valori.iter().map(|v| v.map_or(f64::INFINITY, |v| v as f64)).collect();
        if let Some((pendenza, quota)) = linear_trend(&x, &y, None, 10) {
            let a = (0.0, quota);
            let b = ((n - 1) as f64, quota + pendenza * (n - 1) as f64);
            let punti = [fis((mappa.x_di(a.0), mappa.y_di(a.1))), fis((mappa.x_di(b.0), mappa.y_di(b.1)))];
            spezzata(&mut pm, &punti, colori.tendenza, 1.0, 1.8 * scala);
        }
    }
    // DNF all'altezza del tempo del timer (in alto se il tempo non c'è), poi i record
    for (i, v) in s.valori.iter().enumerate() {
        if v.is_none() {
            let r = s.grezzi.get(i).copied().unwrap_or(0);
            let y = if r > 0 { mappa.y_di(r as f64) } else { mappa.y };
            pallino(&mut pm, fis((mappa.x_di(i as f64), y)), 2.8 * scala, 1.2 * scala, colori.dnf, colori.superficie);
        }
    }
    let mut record = s.record.to_vec();
    record.sort_unstable();
    for i in record {
        if let Some(Some(v)) = s.valori.get(i) {
            pallino(&mut pm, fis((mappa.x_di(i as f64), mappa.y_di(*v as f64))), 3.2 * scala, 1.2 * scala, colori.record, colori.superficie);
        }
    }
    Disegno { immagine: buffer(&pm), mappa, etichette_x, etichette_y }
}

pub fn buffer(pm: &Pixmap) -> SharedPixelBuffer<Rgba8Pixel> {
    // tiny-skia è premoltiplicato: si torna ai colori diritti per `Image::from_rgba8`
    let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(pm.width(), pm.height());
    for (d, p) in b.make_mut_slice().iter_mut().zip(pm.pixels()) {
        let c = p.demultiply();
        *d = Rgba8Pixel { r: c.red(), g: c.green(), b: c.blue(), a: c.alpha() };
    }
    b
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
    fn scala_e_disegno() {
        let valori: Vec<Option<i64>> = (0..200).map(|i| if i % 37 == 5 { None } else { Some(15000 + (i * 97 % 4000)) }).collect();
        let sy = scala_y(&valori);
        assert!(sy.basso < 15000.0 && sy.alto > 18900.0);
        assert!(!sy.righe.is_empty() && sy.righe.len() <= 4);
        let grezzi = vec![16000; 200];
        let s = Serie { valori: &valori, ao5: &[], ao12: &[], grezzi: &grezzi, record: &[0, 3] };
        let colori = Colori::da(&crate::tema::Colori::da(&la_core::settings::Settings::default()));
        let m = Misure { sinistra: 30.0, riga: 15.0, quattro: 26.0 };
        let d = disegna(&s, &sy, &m, 300.0, 120.0, 1.25, true, &colori, Lang::En);
        assert_eq!((d.immagine.width(), d.immagine.height()), (375, 150));
        assert!(d.immagine.as_slice().iter().any(|p| p.a > 0));
        assert!(!d.etichette_x.is_empty());
        // come `nice_ticks` dell'app Python: il primo multiplo del passo (qui 50), non 1
        assert_eq!(d.etichette_x[0].1, "50");
        // la prima solve sta a mezzo passo dal bordo sinistro
        assert!((d.mappa.x_di(0.0) - (30.0 + 0.5 / 200.0 * d.mappa.w)).abs() < 1e-9);
    }
}
