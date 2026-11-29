//! Il grafico grande ("Andamento della sessione", `SessionChart._paint_full` di
//! `cstimerpro/ui/charts.py`) e l'istogramma accanto (`HistogramChart`).
//!
//! Come il grafico piccolo: punti, linee e segni sono un'immagine disegnata con tiny-skia, le
//! scritte sono elementi di Slint (`Scritta`), il mouse non ridisegna mai l'immagine (riga
//! verticale, pallini e tooltip li disegna Slint). Le misure dei testi per impaginare vengono
//! dal file del carattere dell'interfaccia (`Carattere::misura`), così l'immagine e le scritte
//! si allineano senza un giro in più.
//!
//! Velocità: i singoli sono timbri (l'immagine di un pallino, 16 varianti al sedicesimo di
//! pixel, sommata a mano nei pixel) e non cerchi uno per uno; le medie dense sono linee da un
//! pixel; oltre tre punti per pixel le linee si decimano (M4) e i pallini uguali al mezzo pixel
//! si saltano, come nell'app Python.

use std::time::Instant;

use la_app::core::Histogram;
use la_core::analysis::linear_trend;
use la_core::model::Lang;
use la_core::value::Val;
use slint::{Color, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform};

use crate::grafico::{self, Colori, PASSI_TEMPO};
use crate::tempo::Carattere;

/// Le serie del grafico grande, nell'ordine dei pulsanti (`METRICS`).
pub const METRICHE: [&str; 5] = ["single", "ao5", "ao12", "ao50", "ao100"];
/// Linee più dense di così (punti per pixel) sono da un pixel (`DENSE_POINTS_PER_PX`).
const DENSO: f64 = 0.6;

/// Una sessione da disegnare.
pub struct Serie<'a> {
    pub nome: &'a str,
    /// Singoli con le penalità (DNF e niente distinti).
    pub vals: &'a [Val],
    /// `ao5`, `ao12`, `ao50`, `ao100`.
    pub lines: &'a [(String, Vec<Val>)],
    /// Record progressivi: `single` e le medie.
    pub pb: &'a [(String, Vec<usize>)],
    /// Quali di [`METRICHE`] si vedono.
    pub mostra: [bool; 5],
    /// 0 = la sessione aperta (tratto continuo), 1-3 = a confronto (tratteggi).
    pub stile: usize,
    pub media: Val,
}

impl Serie<'_> {
    fn linea(&self, m: usize) -> Option<&[Val]> {
        if m == 0 {
            return Some(self.vals);
        }
        self.lines.iter().find(|(n, _)| n == METRICHE[m]).map(|(_, v)| v.as_slice())
    }

    fn record(&self, m: usize) -> &[usize] {
        self.pb.iter().find(|(n, _)| n == METRICHE[m]).map_or(&[], |(_, v)| v.as_slice())
    }

    fn con_dnf(&self) -> bool {
        self.vals.iter().any(|v| v.is_dnf())
    }
}

/// Cosa mostra un disegno oltre alle serie: il Profilo come l'app Python (legenda nell'immagine,
/// tacche fitte, media a destra), il grafico grande come nel ridisegno (legenda fuori, che accende
/// e spegne anche record e DNF).
#[derive(Clone, Copy, Debug)]
pub struct Opzioni {
    pub tendenza: bool,
    /// Pallini dei record.
    pub pb: bool,
    /// Crocette dei DNF nella fascia in alto.
    pub dnf: bool,
    /// La legenda dentro l'immagine.
    pub legenda: bool,
    /// Al massimo tante tacche sull'asse x (7: di 500 in 500 su 3000 solve, di 20 in 20 su 100).
    pub tacche: usize,
    /// La scritta della media a sinistra, sopra la linea.
    pub media_sinistra: bool,
    /// La scala dei tempi (basso, alto) già decisa: durante le animazioni del grafico grande
    /// scivola verso [`scala_y`] invece di saltare. `None` = quella delle solve visibili.
    pub scala_y: Option<(f64, f64)>,
    /// Le solve che vengono prima della prima disegnata: l'asse x conta da `primo + 1`
    /// (l'Andamento limitato a un periodo mostra i numeri veri delle solve).
    pub primo: usize,
}

impl Opzioni {
    /// Il grafico dei progressi del Profilo, come nell'app Python.
    pub fn profilo(tendenza: bool) -> Self {
        Opzioni { tendenza, pb: true, dnf: true, legenda: true, tacche: usize::MAX, media_sinistra: false, scala_y: None, primo: 0 }
    }

    /// Il grafico grande.
    pub fn grande(tendenza: bool, pb: bool, dnf: bool) -> Self {
        Opzioni { tendenza, pb, dnf, legenda: false, tacche: 7, media_sinistra: true, scala_y: None, primo: 0 }
    }
}

/// Misure del carattere piccolo dei grafici, dal file del carattere (o stimate se manca).
pub struct Testo<'a> {
    pub carattere: Option<&'a Carattere>,
    pub px: f32,
}

impl Testo<'_> {
    pub fn w(&self, testo: &str) -> f64 {
        match self.carattere {
            Some(c) => c.misura(testo, self.px) as f64,
            None => testo.chars().count() as f64 * self.px as f64 * 0.55,
        }
    }

    pub fn h(&self) -> f64 {
        match self.carattere {
            Some(c) => c.altezza(self.px) as f64,
            None => self.px as f64 * 1.33,
        }
    }
}

/// Una scritta che disegna Slint: riquadro in pixel logici, colore del testo e del fondo
/// (trasparente se non ha fondo), allineamento (0 sinistra, 1 centro, 2 destra).
#[derive(Clone, Debug, PartialEq)]
pub struct Scritta {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub testo: String,
    pub colore: Color,
    pub fondo: Color,
    pub allinea: i32,
}

/// Il rettangolo dei dati, la vista e la scala dei tempi (pixel logici).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mappa {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub x0: f64,
    pub x1: f64,
    pub basso: f64,
    pub alto: f64,
    /// Fascia sopra ai dati per DNF e tempi fuori scala.
    pub banda: f64,
    pub n: usize,
}

impl Mappa {
    pub fn x_di(&self, i: f64) -> f64 {
        self.x + (i - self.x0) / (self.x1 - self.x0) * self.w
    }

    pub fn y_di(&self, v: f64) -> f64 {
        self.y + self.h - (v - self.basso) / (self.alto - self.basso) * self.h
    }

    /// La solve sotto il mouse (`_hover_index`), se il mouse è sui dati o sulla fascia.
    pub fn indice(&self, mx: f64, my: f64) -> Option<usize> {
        if self.n == 0 || mx < self.x - 4.0 || mx > self.x + self.w + 4.0 || my < self.y - self.banda - 4.0 || my > self.y + self.h + 4.0 {
            return None;
        }
        let i = (self.x0 + (mx - self.x) / self.w * (self.x1 - self.x0)).round();
        Some(i.clamp(0.0, (self.n - 1) as f64) as usize)
    }
}

pub struct Disegno {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub mappa: Mappa,
    pub scritte: Vec<Scritta>,
    /// Durata del disegno, in millisecondi.
    pub ms: f64,
}

/// La vista intera: da -0,5 a n - 0,5.
pub fn vista_intera(n: usize) -> (f64, f64) {
    (-0.5, n.max(1) as f64 - 0.5)
}

/// Le solve visibili (`visible_range`); `i1 < i0` se non ce n'è nessuna.
pub fn visibili((x0, x1): (f64, f64), n: usize) -> (i64, i64) {
    ((x0.ceil() as i64).max(0), (x1.floor() as i64).min(n as i64 - 1))
}

/// `_clamp`: almeno 8 solve, dentro le solve che ci sono; `None` = tutto.
pub fn limita((x0, x1): (f64, f64), n: usize) -> Option<(f64, f64)> {
    let (lo, hi) = vista_intera(n);
    let span = (x1 - x0).max((hi - lo).min(8.0)).min(hi - lo);
    let x0 = x0.max(lo).min(hi - span);
    if (span - (hi - lo)).abs() < 1e-6 { None } else { Some((x0, x0 + span)) }
}

/// I passi dei conteggi (`_COUNT_STEPS[1:]`): 1, 2, 5, 10, 20, 50...
pub fn passi_conto() -> Vec<f64> {
    std::iter::successors(Some(1.0_f64), |k| (k * 10.0 < 1e9).then_some(k * 10.0)).flat_map(|k| [k, 2.0 * k, 5.0 * k]).collect()
}

/// Il colore di una serie (`metric_color`): grigio per i singoli, la tavolozza per le medie.
pub fn colore_metrica(colori: &Colori, m: usize) -> Color {
    if m == 0 { colori.testo.with_alpha(0.55 * colori.testo.alpha() as f32 / 255.0) } else { colori.tavolozza[m - 1] }
}

pub fn alfa(c: Color, a: f64) -> Color {
    c.with_alpha((c.alpha() as f64 / 255.0 * a).clamp(0.0, 1.0) as f32)
}

/// Tratteggi di `DASHES` (continuo, tratteggiato, puntini, tratto e punto), in spessori.
fn tratteggio(stile: usize, spessore: f32) -> Option<StrokeDash> {
    let passi: &[f32] = match stile % 4 {
        0 => return None,
        1 => &[4.0, 2.0],
        2 => &[1.0, 2.0],
        _ => &[4.0, 2.0, 1.0, 2.0],
    };
    StrokeDash::new(passi.iter().map(|p| p * spessore).collect(), 0.0)
}

pub fn tratto(spessore: f32, stile: usize) -> Stroke {
    Stroke { width: spessore, line_cap: LineCap::Round, line_join: LineJoin::Round, dash: tratteggio(stile, spessore), ..Default::default() }
}

pub fn percorso(punti: &[(f64, f64)]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = punti.split_first()?;
    pb.move_to(first.0 as f32, first.1 as f32);
    for p in rest {
        pb.line_to(p.0 as f32, p.1 as f32);
    }
    pb.finish()
}

/// Timbri preparati, con la chiave (raggio e anello, in bit).
type Timbri = Vec<((u64, u64), std::rc::Rc<Timbro>)>;

thread_local! {
    /// I timbri già preparati, per raggio e anello in pixel fisici: durante zoom e trascinamento
    /// il grafico si ridisegna a ogni fotogramma con gli stessi pallini.
    static TIMBRI: std::cell::RefCell<Timbri> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Il timbro di [`Timbro::nuovo`], preparato una volta sola.
fn timbro(r: f64, anello: Option<f64>) -> std::rc::Rc<Timbro> {
    let chiave = (r.to_bits(), anello.map_or(u64::MAX, f64::to_bits));
    TIMBRI.with_borrow_mut(|t| {
        if let Some((_, v)) = t.iter().find(|(k, _)| *k == chiave) {
            return v.clone();
        }
        let v = std::rc::Rc::new(Timbro::nuovo(r, anello));
        // pochi raggi diversi (singoli grandi e piccoli, pieni e ad anello) per ogni scala
        if t.len() >= 16 {
            t.remove(0);
        }
        t.push((chiave, v.clone()));
        v
    })
}

/// Tiene un punto solo per casella di mezzo pixel logico (`punti` in pixel fisici, l'area da
/// `x0` a `x0 + w` e da `y0` a `y0 + h` in pixel logici): una griglia di bit al posto di un
/// insieme di coppie, dieci volte più svelta con 20.000 solve.
fn uno_per_casella(punti: &mut Vec<(f64, f64)>, scala: f64, (x0, y0, w, h): (f64, f64, f64, f64)) {
    let (cw, ch) = ((w * 2.0).ceil() as i64 + 8, (h * 2.0).ceil() as i64 + 8);
    let (ox, oy) = ((x0 * 2.0).round() as i64 - 4, (y0 * 2.0).round() as i64 - 4);
    let mut visti = vec![0u64; ((cw * ch) as usize).div_ceil(64)];
    punti.retain(|(x, y)| {
        let (gx, gy) = ((x / scala * 2.0).round() as i64 - ox, (y / scala * 2.0).round() as i64 - oy);
        if gx < 0 || gy < 0 || gx >= cw || gy >= ch {
            return true;
        }
        let k = (gy * cw + gx) as usize;
        let (parola, bit) = (k / 64, 1u64 << (k % 64));
        let nuovo = visti[parola] & bit == 0;
        visti[parola] |= bit;
        nuovo
    });
}

/// L'immagine di un pallino a 4 × 4 posizioni sotto il pixel: copertura da 0 a 1.
struct Timbro {
    lato: usize,
    centro: f64,
    copertura: Vec<Vec<f32>>,
}

const SOTTO: usize = 4;

impl Timbro {
    /// Pallino pieno di raggio `r` o, con `anello`, solo il bordo di quello spessore (pixel fisici).
    fn nuovo(r: f64, anello: Option<f64>) -> Timbro {
        let margine = anello.unwrap_or(0.0) / 2.0 + 1.5;
        let lato = (2.0 * (r + margine)).ceil() as usize + 1;
        let centro = (lato / 2) as f64;
        let mut copertura = Vec::with_capacity(SOTTO * SOTTO);
        for fy in 0..SOTTO {
            for fx in 0..SOTTO {
                let mut pm = Pixmap::new(lato as u32, lato as u32).expect("timbro");
                let (cx, cy) = (centro + fx as f64 / SOTTO as f64, centro + fy as f64 / SOTTO as f64);
                if let Some(c) = PathBuilder::from_circle(cx as f32, cy as f32, r as f32) {
                    let p = grafico::pennello(Color::from_rgb_u8(255, 255, 255), 1.0);
                    match anello {
                        Some(w) => pm.stroke_path(&c, &p, &Stroke { width: w as f32, ..Default::default() }, Transform::identity(), None),
                        None => pm.fill_path(&c, &p, FillRule::Winding, Transform::identity(), None),
                    }
                }
                copertura.push(pm.pixels().iter().map(|p| p.alpha() as f32 / 255.0).collect());
            }
        }
        Timbro { lato, centro, copertura }
    }

    /// Somma i timbri nei punti (pixel fisici) con il colore, dentro il rettangolo `clip`.
    fn timbra(&self, pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, clip: (i64, i64, i64, i64)) {
        let (w, h) = (pm.width() as i64, pm.height() as i64);
        let (cx0, cy0, cx1, cy1) = (clip.0.max(0), clip.1.max(0), clip.2.min(w), clip.3.min(h));
        let a = c.alpha() as f32 / 255.0;
        // pesi interi da 0 a 256 (copertura per opacità) per ognuna delle 16 posizioni: il
        // miscuglio di ogni pixel diventa una moltiplicazione intera
        let pesi: Vec<Vec<u32>> = self.copertura.iter().map(|cop| cop.iter().map(|k| (k * a * 256.0).round() as u32).collect()).collect();
        let col = [c.red() as u32, c.green() as u32, c.blue() as u32, 255];
        let lato = self.lato as i64;
        let dati = pm.data_mut();
        for &(x, y) in punti {
            let (bx, by) = (x - self.centro, y - self.centro);
            let (mut ix, mut iy) = (bx.floor() as i64, by.floor() as i64);
            let (mut fx, mut fy) = (((bx - ix as f64) * SOTTO as f64).round() as usize, ((by - iy as f64) * SOTTO as f64).round() as usize);
            if fx == SOTTO {
                fx = 0;
                ix += 1;
            }
            if fy == SOTTO {
                fy = 0;
                iy += 1;
            }
            let peso = &pesi[fy * SOTTO + fx];
            // solo le righe e le colonne del timbro dentro il ritaglio
            let (sx0, sx1) = ((cx0 - ix).max(0), (cx1 - ix).min(lato));
            let (sy0, sy1) = ((cy0 - iy).max(0), (cy1 - iy).min(lato));
            for sy in sy0..sy1 {
                let riga = &peso[(sy * lato) as usize..((sy + 1) * lato) as usize];
                let base = ((iy + sy) * w + ix) * 4;
                for sx in sx0..sx1 {
                    let k = riga[sx as usize];
                    if k == 0 {
                        continue;
                    }
                    let o = (base + sx * 4) as usize;
                    let px = &mut dati[o..o + 4];
                    for (d, s) in px.iter_mut().zip(col) {
                        *d = ((s * k + *d as u32 * (256 - k) + 128) >> 8) as u8;
                    }
                }
            }
        }
    }

    /// La versione di prima, per il confronto nei test.
    #[cfg(test)]
    fn timbra_lento(&self, pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, clip: (i64, i64, i64, i64)) {
        let (w, h) = (pm.width() as i64, pm.height() as i64);
        let (cx0, cy0, cx1, cy1) = (clip.0.max(0), clip.1.max(0), clip.2.min(w), clip.3.min(h));
        let a = c.alpha() as f32 / 255.0;
        let col = [c.red() as f32, c.green() as f32, c.blue() as f32, 255.0];
        let dati = pm.data_mut();
        for &(x, y) in punti {
            let (bx, by) = (x - self.centro, y - self.centro);
            let (mut ix, mut iy) = (bx.floor() as i64, by.floor() as i64);
            let (mut fx, mut fy) = (((bx - ix as f64) * SOTTO as f64).round() as usize, ((by - iy as f64) * SOTTO as f64).round() as usize);
            if fx == SOTTO {
                fx = 0;
                ix += 1;
            }
            if fy == SOTTO {
                fy = 0;
                iy += 1;
            }
            let cop = &self.copertura[fy * SOTTO + fx];
            for sy in 0..self.lato as i64 {
                let py = iy + sy;
                if py < cy0 || py >= cy1 {
                    continue;
                }
                let riga = (sy as usize) * self.lato;
                for sx in 0..self.lato as i64 {
                    let px = ix + sx;
                    if px < cx0 || px >= cx1 {
                        continue;
                    }
                    let k = cop[riga + sx as usize] * a;
                    if k <= 0.002 {
                        continue;
                    }
                    let o = ((py * w + px) * 4) as usize;
                    for (ch, s) in col.iter().enumerate() {
                        let d = dati[o + ch] as f32;
                        dati[o + ch] = (s * k + d * (1.0 - k) + 0.5) as u8;
                    }
                }
            }
        }
    }
}

/// `_y_range`: estremi dei tempi visibili, con un tempo lunghissimo che non schiaccia il resto.
fn scala_tempi(serie: &[Serie], i0: i64, i1: i64) -> (f64, f64) {
    let mut singoli = Vec::new();
    let (mut lo, mut hi_singoli, mut hi_medie) = (f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for s in serie {
        for m in 0..5 {
            if !s.mostra[m] {
                continue;
            }
            let Some(arr) = s.linea(m) else { continue };
            let b = i1.min(arr.len() as i64 - 1);
            if b < i0 {
                continue;
            }
            for v in arr[i0 as usize..=b as usize].iter().filter_map(|v| v.ms()) {
                let v = v as f64;
                lo = lo.min(v);
                if m == 0 {
                    hi_singoli = hi_singoli.max(v);
                    singoli.push(v);
                } else {
                    hi_medie = hi_medie.max(v);
                }
            }
        }
    }
    if !lo.is_finite() {
        return (0.0, 1000.0);
    }
    let hi = if singoli.is_empty() {
        hi_medie
    } else {
        let robusto = if singoli.len() >= 30 { grafico::percentile_scelto(&mut singoli, 98.5) } else { hi_singoli };
        robusto.max(hi_medie)
    };
    let pad = ((hi - lo) * 0.07).max(50.0);
    ((lo - pad).max(0.0), hi + pad)
}

/// La scala dei tempi (basso, alto) che il grafico userebbe con la vista `vista`: il traguardo
/// verso cui scivola durante zoom e trascinamento.
pub fn scala_y(serie: &[Serie], vista: (f64, f64)) -> (f64, f64) {
    let n = serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    let (i0, i1) = visibili(vista, n);
    scala_tempi(serie, i0, i1)
}

/// I testi del grafico nella lingua dell'interfaccia.
pub fn parola(lang: Lang, it: &'static str) -> &'static str {
    if lang == Lang::It {
        return it;
    }
    match it {
        "tempi" => "times",
        "tendenza" => "trend",
        "tempo" => "time",
        "media" => "mean",
        "mediana" => "median",
        "PB sessione" => "session PB",
        _ => it,
    }
}

/// Il grafico su una tela di `w` × `h` pixel logici (`scala` pixel fisici per logico), con la
/// vista `vista` (indici delle solve) e la retta di tendenza se `tendenza`. `fmt` scrive un tempo.
#[allow(clippy::too_many_arguments)]
pub fn disegna(serie: &[Serie], vista: (f64, f64), w: f64, h: f64, scala: f64, opz: Opzioni, colori: &Colori, testo: &Testo, lang: Lang, fmt: &dyn Fn(f64) -> String) -> Disegno {
    let tendenza = opz.tendenza;
    let inizio = Instant::now();
    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph).expect("misura del grafico");
    let n = serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    let mut scritte = Vec::new();
    let fh = testo.h();
    let (x0, x1) = vista;
    let (i0, i1) = visibili(vista, n);
    let (basso, alto) = opz.scala_y.unwrap_or_else(|| scala_tempi(serie, i0, i1));
    let (yt, ystep) = grafico::righe(basso, alto, 8, &PASSI_TEMPO);
    let ylabels: Vec<String> = yt.iter().map(|v| grafico::scritta_tempo(*v, ystep)).collect();
    let righe_dnf = serie.iter().filter(|s| s.con_dnf()).count().max(1);
    let banda = if opz.dnf { 13.0 * righe_dnf as f64 + 2.0 } else { 0.0 };
    let sinistra = ylabels.iter().map(|t| testo.w(t)).fold(testo.w("00.0"), f64::max) + 10.0;
    // in alto la legenda (se è nell'immagine) e la fascia dei DNF; senza, mezza scritta per la
    // tacca più alta
    let sopra = if opz.legenda { 8.0 + fh + 12.0 } else { fh / 2.0 + 6.0 } + banda;
    let mappa = Mappa { x: sinistra, y: sopra, w: (w - sinistra - 10.0).max(10.0), h: (h - sopra - fh - 10.0).max(10.0), x0, x1, basso, alto, banda, n };
    if n == 0 {
        return Disegno { immagine: grafico::buffer(&pm), mappa, scritte, ms: 0.0 };
    }
    let r = mappa;
    let s_ = scala as f32;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    let trasparente = Color::from_argb_u8(0, 0, 0, 0);
    let scritta = |x: f64, y: f64, w: f64, h: f64, testo: String, colore: Color, fondo: Color, allinea: i32| Scritta { x, y, w, h, testo, colore, fondo, allinea };

    // griglia e asse y
    for (v, lab) in yt.iter().zip(&ylabels) {
        let y = r.y_di(*v);
        grafico::spezzata(&mut pm, &[f((r.x, y)), f((r.x + r.w, y))], colori.testo, 0.07, scala);
        scritte.push(scritta(0.0, y - fh / 2.0, (r.x - 6.0).max(0.0), fh, lab.clone(), colori.attenuato, trasparente, 2));
    }
    // asse x: numeri delle solve
    let quante = ((r.w / (testo.w("00000") + 16.0)) as usize).clamp(2, opz.tacche.max(2));
    let primo = opz.primo as f64;
    let (xt, _) = grafico::righe((i0 + 1).max(1) as f64 + primo, (i1 + 1) as f64 + primo, quante, &passi_conto());
    for v in xt {
        let lab = grafico::scritta_conto(v, lang);
        let lw = testo.w(&lab);
        let x = (r.x_di(v - 1.0 - primo) - lw / 2.0).max(r.x - 4.0).min(w - lw - 2.0);
        scritte.push(scritta(x, r.y + r.h + 5.0, lw + 1.0, fh, lab, colori.attenuato, trasparente, 0));
    }
    grafico::spezzata(&mut pm, &[f((r.x, r.y + r.h)), f((r.x + r.w, r.y + r.h))], colori.testo, 0.16, scala);

    // media della sessione aperta
    let prim = &serie[0];
    let mut etichetta_media = None;
    if let Some(m) = prim.media.ms().map(|m| m as f64).filter(|m| basso < *m && *m < alto) {
        let y = r.y_di(m);
        grafico::spezzata(&mut pm, &[f((r.x, y)), f((r.x + r.w, y))], colori.testo, 0.28, scala);
        let t = if lang == Lang::It { format!("media sessione {}", fmt(m)) } else { format!("session mean {}", fmt(m)) };
        etichetta_media = Some((t, y));
    }

    // tutto il resto dentro il rettangolo dei dati, fascia compresa
    let clip = (((r.x - 6.0) * scala).floor() as i64, ((r.y - banda) * scala).floor() as i64, ((r.x + r.w + 6.0) * scala).ceil() as i64, ((r.y + r.h + 2.0) * scala).ceil() as i64);
    let maschera = {
        let mut m = Mask::new(pw, ph).expect("maschera");
        if let Some(rect) = Rect::from_ltrb(clip.0 as f32, clip.1 as f32, clip.2 as f32, clip.3 as f32) {
            m.fill_path(&PathBuilder::from_rect(rect), FillRule::Winding, false, Transform::identity());
        }
        m
    };
    let mut etichetta_tendenza = None;
    for (k, s) in serie.iter().enumerate().rev() {
        let a = (i0 - 1).max(0);
        let b = (s.vals.len() as i64 - 1).min(i1 + 1);
        if b < a {
            continue;
        }
        let vis = (b - a + 1) as f64;
        // singoli: pallini (anelli per le sessioni a confronto) e triangoli dei fuori scala
        if s.mostra[0] {
            let mut c = colore_metrica(colori, 0);
            if vis > r.w * 0.8 {
                let base = c.alpha() as f64 / 255.0;
                c = c.with_alpha(base.min((0.25f64).max(base * r.w / vis)) as f32);
            }
            let mut punti: Vec<(f64, f64)> = (a..=b)
                .filter_map(|i| s.vals[i as usize].ms().filter(|v| (*v as f64) <= alto).map(|v| f((r.x_di(i as f64), r.y_di(v as f64)))))
                .collect();
            if punti.len() as f64 > 3.0 * r.w {
                // uno solo per mezzo pixel logico (i pallini sono larghi 4-6 px)
                uno_per_casella(&mut punti, scala, (r.x, r.y - banda, r.w, r.h + banda));
            }
            let raggio = if vis < r.w / 3.0 { 3.0 } else { 2.25 };
            let t = timbro(raggio * scala, (s.stile != 0).then_some(1.2 * scala));
            t.timbra(&mut pm, &punti, c, clip);
            let mut pb = PathBuilder::new();
            for i in a..=b {
                if s.vals[i as usize].ms().is_some_and(|v| v as f64 > alto) {
                    let x = r.x_di(i as f64);
                    pb.move_to(((x - 3.0) * scala) as f32, ((r.y + 1.0) * scala) as f32);
                    pb.line_to(((x + 3.0) * scala) as f32, ((r.y + 1.0) * scala) as f32);
                    pb.line_to((x * scala) as f32, ((r.y - 4.0) * scala) as f32);
                    pb.close();
                }
            }
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &grafico::pennello(colori.attenuato, 0.8), FillRule::Winding, Transform::identity(), Some(&maschera));
            }
        }
        // medie: tratti da 2 px (da 1 px se dense), tratteggiate per le sessioni a confronto
        for m in 1..5 {
            if !s.mostra[m] {
                continue;
            }
            let Some(arr) = s.linea(m) else { continue };
            let denso = vis > r.w * DENSO;
            let c = if s.stile == 0 { colore_metrica(colori, m) } else { alfa(colore_metrica(colori, m), 0.8) };
            let valori = &arr[a as usize..=(b as usize).min(arr.len().saturating_sub(1))];
            let mut j = 0;
            while j < valori.len() {
                if valori[j].ms().is_none() {
                    j += 1;
                    continue;
                }
                let inizio_tratto = j;
                while j < valori.len() && valori[j].ms().is_some() {
                    j += 1;
                }
                // un valore isolato conta solo se è l'ultimo
                if j - inizio_tratto == 1 && j != valori.len() {
                    continue;
                }
                let mut punti: Vec<(f64, f64)> = (inizio_tratto..j)
                    .map(|q| {
                        let v = valori[q].ms().unwrap_or_default() as f64;
                        f((r.x_di((a as usize + q) as f64), r.y_di(v.min(alto * 1.5))))
                    })
                    .collect();
                if denso && punti.len() > 1 {
                    // come la spezzata da un pixel con il secondo passaggio sfalsato di prima
                    let spessore = if s.stile == 0 { 1.3 } else { 0.9 } * scala.max(1.0);
                    colonnine(&mut pm, &punti, c, spessore, s.stile, clip);
                    continue;
                }
                if punti.len() as f64 > 3.0 * r.w {
                    punti = grafico::decima(punti, scala);
                }
                linea(&mut pm, &punti, c, 2.0 * s_, s.stile, &maschera);
            }
        }
        // tendenza: retta dei singoli visibili
        if tendenza && i1 - i0 >= 1 {
            let (ta, tb) = (i0.max(0), i1.min(s.vals.len() as i64 - 1));
            if tb - ta >= 1 {
                let x: Vec<f64> = (ta..=tb).map(|i| i as f64).collect();
                let y: Vec<f64> = (ta..=tb).map(|i| s.vals[i as usize].ms().map_or(f64::INFINITY, |v| v as f64)).collect();
                if let Some((pendenza, quota)) = linear_trend(&x, &y, None, 10) {
                    let c = if s.stile == 0 { colori.tendenza } else { alfa(colori.tendenza, 0.85) };
                    let (pa, pb) = ((r.x_di(ta as f64), r.y_di(quota + pendenza * ta as f64)), (r.x_di(tb as f64), r.y_di(quota + pendenza * tb as f64)));
                    if let Some(p) = percorso(&[f(pa), f(pb)]) {
                        let sp = if s.stile == 0 { 2.2 } else { 1.8 } * s_;
                        pm.stroke_path(&p, &grafico::pennello(c, 1.0), &tratto(sp, s.stile), Transform::identity(), Some(&maschera));
                    }
                    if k == 0 {
                        let segno = if pendenza < 0.0 { "−" } else { "+" };
                        let v = format!("{segno}{}", fmt((pendenza * 100.0).abs()));
                        let t = if lang == Lang::It { format!("tendenza {v} ogni 100 solve") } else { format!("trend {v} per 100 solves") };
                        etichetta_tendenza = Some((t, pb.1, pb.0));
                    }
                }
            }
        }
        // record (singoli e medie): pallini gialli con l'anello
        for m in 0..5 {
            if !opz.pb || !s.mostra[m] {
                continue;
            }
            let Some(arr) = s.linea(m) else { continue };
            let raggio = if m == 0 { 4.2 } else { 3.2 };
            for &i in s.record(m) {
                if (i as i64) < a || i as i64 > b {
                    continue;
                }
                if let Some(v) = arr.get(i).and_then(|v| v.ms()).filter(|v| *v as f64 <= alto) {
                    pallino_clip(&mut pm, f((r.x_di(i as f64), r.y_di(v as f64))), raggio * scala, 1.4 * scala, colori.record, colori.superficie, &maschera);
                }
            }
        }
        // DNF: crocetta rossa nella fascia, una riga per sessione con DNF
        if opz.dnf && (s.mostra[0] || k == 0) {
            let riga = serie[..k].iter().filter(|x| x.con_dnf()).count() as f64;
            let yy = r.y - banda + 7.5 + riga * 13.0;
            let kk = 3.4;
            let mut pb = PathBuilder::new();
            for i in a..=b {
                if s.vals[i as usize].is_dnf() {
                    let x = r.x_di(i as f64);
                    for (dy0, dy1) in [(-kk, kk), (kk, -kk)] {
                        pb.move_to(((x - kk) * scala) as f32, ((yy + dy0) * scala) as f32);
                        pb.line_to(((x + kk) * scala) as f32, ((yy + dy1) * scala) as f32);
                    }
                }
            }
            if let Some(p) = pb.finish() {
                let sp = if s.stile == 0 { 1.6 } else { 1.1 } * s_;
                pm.stroke_path(&p, &grafico::pennello(colori.dnf, 1.0), &tratto(sp, 0), Transform::identity(), Some(&maschera));
            }
        }
    }

    // scritte della media e della tendenza, su un fondo
    let fondo = alfa(colori.superficie, 0.9);
    let mut riquadro_media = None;
    if let Some((t, y)) = etichetta_media {
        let lw = testo.w(&t) + 12.0;
        let q = if opz.media_sinistra { (r.x + 4.0, y - fh - 7.0, lw, fh + 4.0) } else { (r.x + r.w - lw - 2.0, y - fh / 2.0 - 2.0, lw, fh + 4.0) };
        scritte.push(scritta(q.0, q.1, q.2, q.3, t, colori.attenuato, fondo, 1));
        riquadro_media = Some(q);
    }
    if let Some((t, y, x_fine)) = etichetta_tendenza {
        let (lw, lh) = (testo.w(&t) + 12.0, fh + 4.0);
        let sopra = if y - lh - 6.0 >= r.y { y - lh - 6.0 } else { y + 6.0 };
        let mut q = (x_fine.min(r.x + r.w) - lw - 2.0, sopra.min(r.y + r.h - lh), lw, lh);
        if let Some(m) = riquadro_media {
            let tocca = q.0 < m.0 + m.2 && m.0 < q.0 + q.2 && q.1 < m.1 + m.3 && m.1 < q.1 + q.3;
            if tocca {
                q.1 = if y >= m.1 + m.3 / 2.0 { m.1 + m.3 + 4.0 } else { m.1 - lh - 4.0 };
            }
        }
        scritte.push(scritta(q.0, q.1, q.2, q.3, t, colori.tendenza, fondo, 1));
    }

    if opz.legenda {
        legenda(&mut pm, &mut scritte, serie, tendenza, colori, testo, lang, r.x, scala);
    }
    Disegno { immagine: grafico::buffer(&pm), mappa, scritte, ms: inizio.elapsed().as_secs_f64() * 1000.0 }
}

/// Una linea in pixel fisici del suo spessore e tratteggio (le medie con pochi punti per pixel;
/// quelle dense sono [`colonnine`]).
fn linea(pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, spessore: f32, stile: usize, maschera: &Mask) {
    let paint = grafico::pennello(c, 1.0);
    if punti.len() == 1 {
        pallino_clip(pm, punti[0], spessore as f64 / 2.0, 0.0, c, c, maschera);
        return;
    }
    let Some(p) = percorso(punti) else { return };
    pm.stroke_path(&p, &paint, &tratto(spessore, stile), Transform::identity(), Some(maschera));
}

/// Una linea densa (`punti` in pixel fisici, x crescenti) come colonnine da un pixel: per ogni
/// colonna dello schermo il tratto va dal punto più alto al più basso della spezzata in quella
/// colonna, più lo `spessore`, con i bordi sopra e sotto sfumati. Ogni pixel si scrive una volta
/// sola: con 20.000 solve una media frastagliata costava 90 ms come spezzata (migliaia di
/// segmenti verticali sovrapposti), così meno di 1 ms. Le sessioni a confronto (`stile`) hanno
/// il tratteggio di prima, misurato lungo l'asse x.
fn colonnine(pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, spessore: f64, stile: usize, clip: (i64, i64, i64, i64)) {
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    let (cx0, cy0, cx1, cy1) = (clip.0.max(0), clip.1.max(0), clip.2.min(w), clip.3.min(h));
    if punti.len() < 2 || cx1 <= cx0 || cy1 <= cy0 {
        return;
    }
    let ncol = (cx1 - cx0) as usize;
    let mut lo = vec![f64::INFINITY; ncol];
    let mut hi = vec![f64::NEG_INFINITY; ncol];
    let mut segna = |colonna: i64, y: f64| {
        let k = colonna - cx0;
        if k >= 0 && (k as usize) < ncol {
            let k = k as usize;
            lo[k] = lo[k].min(y);
            hi[k] = hi[k].max(y);
        }
    };
    for coppia in punti.windows(2) {
        let ((xa, ya), (xb, yb)) = (coppia[0], coppia[1]);
        segna(xa.floor() as i64, ya);
        segna(xb.floor() as i64, yb);
        if xb > xa {
            // dove il segmento passa da una colonna all'altra: il punto vale per tutte e due
            let primo = (xa.floor() as i64 + 1).max(cx0);
            let ultimo = (xb.ceil() as i64 - 1).min(cx1);
            for bordo in primo..=ultimo {
                let y = ya + (yb - ya) * (bordo as f64 - xa) / (xb - xa);
                segna(bordo - 1, y);
                segna(bordo, y);
            }
        }
    }
    let passi: &[f64] = match stile % 4 {
        0 => &[],
        1 => &[4.0, 2.0],
        2 => &[1.0, 2.0],
        _ => &[4.0, 2.0, 1.0, 2.0],
    };
    let giro: f64 = passi.iter().sum();
    let acceso = |x: i64| {
        if passi.is_empty() {
            return true;
        }
        let mut t = (x as f64 + 0.5).rem_euclid(giro);
        for (i, p) in passi.iter().enumerate() {
            if t < *p {
                return i % 2 == 0;
            }
            t -= p;
        }
        true
    };
    let a = c.alpha() as f64 / 255.0;
    let col = [c.red() as u32, c.green() as u32, c.blue() as u32, 255];
    let pieno = (a * 256.0).round() as u32;
    let meta = spessore / 2.0;
    let riga = (w * 4) as usize;
    let dati = pm.data_mut();
    let mescola = |px: &mut [u8], peso: u32| {
        for (d, s) in px.iter_mut().zip(col) {
            *d = ((s * peso + *d as u32 * (256 - peso) + 128) >> 8) as u8;
        }
    };
    for k in 0..ncol {
        if lo[k] > hi[k] {
            continue;
        }
        let x = cx0 + k as i64;
        if !acceso(x) {
            continue;
        }
        let (cima, fondo) = ((lo[k] - meta).max(cy0 as f64), (hi[k] + meta).min(cy1 as f64));
        if fondo <= cima {
            continue;
        }
        let (y0, y1) = (cima.floor() as i64, fondo.ceil() as i64);
        let peso_di = |y: i64| ((fondo.min(y as f64 + 1.0) - cima.max(y as f64)).clamp(0.0, 1.0) * a * 256.0).round() as u32;
        let mut o = ((y0 * w + x) * 4) as usize;
        for y in y0..y1 {
            // sfumati solo il primo e l'ultimo pixel, quelli in mezzo sono pieni
            let peso = if y == y0 || y == y1 - 1 { peso_di(y) } else { pieno };
            if peso >= 256 {
                dati[o..o + 4].copy_from_slice(&[col[0] as u8, col[1] as u8, col[2] as u8, 255]);
            } else if peso > 0 {
                mescola(&mut dati[o..o + 4], peso);
            }
            o += riga;
        }
    }
}

/// `ring_dot` dentro la maschera (pixel fisici).
fn pallino_clip(pm: &mut Pixmap, (x, y): (f64, f64), r: f64, anello: f64, c: Color, superficie: Color, maschera: &Mask) {
    let Some(cerchio) = PathBuilder::from_circle(x as f32, y as f32, r as f32) else { return };
    pm.fill_path(&cerchio, &grafico::pennello(c, 1.0), FillRule::Winding, Transform::identity(), Some(maschera));
    if anello > 0.0 {
        let stroke = Stroke { width: anello as f32, ..Default::default() };
        pm.stroke_path(&cerchio, &grafico::pennello(superficie, 1.0), &stroke, Transform::identity(), Some(maschera));
    }
}

/// `_draw_legend`: segni nell'immagine, testi a Slint.
#[allow(clippy::too_many_arguments)]
fn legenda(pm: &mut Pixmap, scritte: &mut Vec<Scritta>, serie: &[Serie], tendenza: bool, colori: &Colori, testo: &Testo, lang: Lang, x0: f64, scala: f64) {
    let fh = testo.h();
    let y = 4.0 + fh / 2.0;
    let mut x = x0;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    let s_ = scala as f32;
    let paint = |c: Color| grafico::pennello(c, 1.0);
    let segmento = |pm: &mut Pixmap, a: (f64, f64), b: (f64, f64), c: Color, w: f32, stile: usize| {
        if let Some(p) = percorso(&[f(a), f(b)]) {
            pm.stroke_path(&p, &paint(c), &tratto(w * s_, stile), Transform::identity(), None);
        }
    };
    let mut voce = |pm: &mut Pixmap, scritte: &mut Vec<Scritta>, testo_voce: String, colore: Color, segno: &dyn Fn(&mut Pixmap, f64)| {
        segno(pm, x);
        let lw = testo.w(&testo_voce);
        scritte.push(Scritta { x: x + 22.0, y: y - fh / 2.0, w: lw + 1.0, h: fh, testo: testo_voce, colore, fondo: Color::from_argb_u8(0, 0, 0, 0), allinea: 0 });
        x += 22.0 + lw + 16.0;
    };
    for m in 0..5 {
        if !serie.iter().any(|s| s.mostra[m]) {
            continue;
        }
        let nome = if m == 0 { parola(lang, "tempi").to_owned() } else { METRICHE[m].to_owned() };
        let c = colore_metrica(colori, m);
        voce(pm, scritte, nome, colori.testo, &|pm, x| {
            if m == 0 {
                grafico::pallino(pm, f((x + 8.0, y)), 3.2 * scala, 0.0, c, c);
            } else {
                segmento(pm, (x + 1.0, y), (x + 15.0, y), c, 2.4, 0);
            }
        });
    }
    if serie.len() > 1 {
        for s in serie {
            let stile = s.stile;
            voce(pm, scritte, s.nome.to_owned(), colori.attenuato, &|pm, x| segmento(pm, (x, y), (x + 16.0, y), alfa(colori.testo, 0.7), 1.8, stile));
        }
    }
    if tendenza {
        voce(pm, scritte, parola(lang, "tendenza").to_owned(), colori.testo, &|pm, x| segmento(pm, (x + 1.0, y), (x + 15.0, y), colori.tendenza, 2.2, 0));
    }
    voce(pm, scritte, "PB".to_owned(), colori.testo, &|pm, x| grafico::pallino(pm, f((x + 8.0, y)), 4.0 * scala, 1.4 * scala, colori.record, colori.superficie));
    if serie.iter().any(|s| s.con_dnf()) {
        let k = 3.4;
        voce(pm, scritte, "DNF".to_owned(), colori.testo, &|pm, x| {
            segmento(pm, (x + 8.0 - k, y - k), (x + 8.0 + k, y + k), colori.dnf, 1.6, 0);
            segmento(pm, (x + 8.0 - k, y + k), (x + 8.0 + k, y - k), colori.dnf, 1.6, 0);
        });
    }
}

/// L'istogramma disegnato: immagine, scritte e geometria per il mouse.
pub struct Isto {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub scritte: Vec<Scritta>,
    /// Rettangolo dei dati (pixel logici) e larghezza di una classe.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub classi: usize,
}

/// Un gruppo dell'istogramma: nome, colore e valore di ogni classe (solve o percentuale).
pub struct GruppoIsto {
    pub nome: String,
    pub colore: Color,
    pub valori: Vec<f64>,
}

/// Una linea verticale dell'istogramma: posizione da 0 (primo bordo) a 1 (ultimo), colore e
/// scritta della legenda.
pub struct SegnoIsto {
    pub at: f64,
    pub colore: Color,
    pub testo: String,
}

/// L'istogramma del grafico grande (`HistogramChart` con le sessioni a confronto). Senza
/// `legenda` le linee di media e mediana non hanno la loro voce nell'immagine (con una sessione
/// sola la legenda sta nel titolo del riquadro, ridisegno del 18 novembre).
#[allow(clippy::too_many_arguments)]
pub fn istogramma(isto: &Histogram, w: f64, h: f64, scala: f64, colori: &Colori, testo: &Testo, lang: Lang, legenda: bool) -> Isto {
    let nb = isto.edges.len().saturating_sub(1);
    if nb < 1 || isto.series.is_empty() || isto.series.iter().all(|s| s.n == 0) {
        return istogramma_gruppi(&[], &[], isto.percent, &[], w, h, scala, colori, testo, lang);
    }
    let colore_serie = |k: usize| if k == 0 { colori.accento } else { colori.tavolozza[k % 5] };
    let gruppi: Vec<GruppoIsto> = isto
        .series
        .iter()
        .enumerate()
        .map(|(k, s)| GruppoIsto {
            nome: s.name.clone(),
            colore: colore_serie(k),
            valori: if isto.percent { s.shares.clone() } else { s.counts.iter().map(|&c| c as f64).collect() },
        })
        .collect();
    let (lo, hi) = (isto.edges[0] as f64, isto.edges[nb] as f64);
    let segni: Vec<SegnoIsto> = isto
        .markers
        .iter()
        .filter(|m| lo <= m.ms as f64 && m.ms as f64 <= hi)
        .map(|m| SegnoIsto {
            at: (m.ms as f64 - lo) / (hi - lo),
            colore: if m.kind == "mean" { alfa(colori.testo, 0.85) } else { colori.record },
            testo: if legenda { m.text.clone() } else { String::new() },
        })
        .collect();
    istogramma_gruppi(&gruppi, &isto.labels, isto.percent, &segni, w, h, scala, colori, testo, lang)
}

/// `HistogramChart.paintEvent` senza il mouse: barre (o poligoni con più di due gruppi),
/// griglia, bordi delle classi (`etichette`, una in più delle classi), linee verticali con la
/// legenda (le linee senza testo non hanno voce).
#[allow(clippy::too_many_arguments)]
pub fn istogramma_gruppi(gruppi: &[GruppoIsto], etichette: &[String], percent: bool, segni: &[SegnoIsto], w: f64, h: f64, scala: f64, colori: &Colori, testo: &Testo, lang: Lang) -> Isto {
    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph).expect("misura dell'istogramma");
    let mut scritte = Vec::new();
    let nb = gruppi.iter().map(|g| g.valori.len()).max().unwrap_or(0);
    let trasparente = Color::from_argb_u8(0, 0, 0, 0);
    if nb < 1 || gruppi.iter().all(|g| g.valori.iter().all(|v| *v <= 0.0)) {
        return Isto { immagine: grafico::buffer(&pm), scritte: Vec::new(), x: 0.0, y: 0.0, w, h, classi: 0 };
    }
    let valore = |g: &GruppoIsto, k: usize| g.valori.get(k).copied().unwrap_or(0.0);
    let vmax = gruppi.iter().flat_map(|g| g.valori.iter().copied()).fold(0.0, f64::max);
    let vmax = if vmax > 0.0 { vmax } else { 1.0 };
    let passi: Vec<f64> = if percent { vec![0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0] } else { passi_conto() };
    let (yt, _) = grafico::righe(0.0, vmax * 1.08, 5, &passi);
    let fh = testo.h();
    let ylabels: Vec<String> = yt.iter().map(|v| format!("{}{}", conto(*v, lang), if percent { "%" } else { "" })).collect();
    let sinistra = ylabels.iter().map(|t| testo.w(t)).fold(0.0, f64::max) + 10.0;
    // la legenda (gruppi, poi le linee verticali) va a capo se non sta su una riga
    let mut voci: Vec<f64> = Vec::new();
    if gruppi.len() > 1 {
        voci.extend(gruppi.iter().map(|g| 14.0 + testo.w(&g.nome)));
    }
    voci.extend(segni.iter().filter(|m| !m.testo.is_empty()).map(|m| 16.0 + testo.w(&m.testo)));
    let posti = a_capo(&voci, sinistra, w - 4.0, fh + 4.0);
    let righe_legenda = posti.iter().map(|p| p.1).fold(None, |a: Option<f64>, y| Some(a.map_or(y, |a| a.max(y))));
    let sopra = 10.0 + righe_legenda.map_or(0.0, |y| y + fh + 6.0);
    let (rx, ry, rw, rh) = (sinistra, sopra, (w - sinistra - 8.0).max(10.0), (h - sopra - fh - 12.0).max(10.0));
    let ytop = yt.last().copied().unwrap_or(0.0).max(vmax * 1.08);
    let y_di = |v: f64| ry + rh - v / ytop * rh;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    for (v, lab) in yt.iter().zip(&ylabels) {
        let y = y_di(*v);
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, 0.07, scala);
        scritte.push(Scritta { x: 0.0, y: y - fh / 2.0, w: (rx - 6.0).max(0.0), h: fh, testo: lab.clone(), colore: colori.attenuato, fondo: trasparente, allinea: 2 });
    }
    let slot = rw / nb as f64;
    let ng = gruppi.len();
    if ng <= 2 {
        let bw = 24.0f64.min(((slot - 2.0) / ng as f64 - if ng > 1 { 1.0 } else { 0.0 }).max(2.0));
        for (gi, g) in gruppi.iter().enumerate() {
            let mut pb = PathBuilder::new();
            for k in 0..nb {
                let v = valore(g, k);
                if v <= 0.0 {
                    continue;
                }
                let cx = rx + slot * k as f64 + slot / 2.0 + (gi as f64 - (ng as f64 - 1.0) / 2.0) * (bw + 1.0);
                let top = y_di(v);
                let alt = ry + rh - top;
                let rr = 3.0f64.min(bw / 2.0).min(alt);
                let (l, rt, b) = ((cx - bw / 2.0) * scala, (cx + bw / 2.0) * scala, (ry + rh) * scala);
                let (t, rr) = (top * scala, rr * scala);
                pb.move_to(l as f32, b as f32);
                pb.line_to(l as f32, (t + rr) as f32);
                pb.quad_to(l as f32, t as f32, (l + rr) as f32, t as f32);
                pb.line_to((rt - rr) as f32, t as f32);
                pb.quad_to(rt as f32, t as f32, rt as f32, (t + rr) as f32);
                pb.line_to(rt as f32, b as f32);
                pb.close();
            }
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &grafico::pennello(g.colore, 1.0), FillRule::Winding, Transform::identity(), None);
            }
        }
    } else {
        for g in gruppi {
            let punti: Vec<(f64, f64)> = (0..nb).map(|k| f((rx + slot * k as f64 + slot / 2.0, y_di(valore(g, k))))).collect();
            if let Some(p) = percorso(&punti) {
                pm.stroke_path(&p, &grafico::pennello(g.colore, 1.0), &tratto(2.0 * scala as f32, 0), Transform::identity(), None);
            }
        }
    }
    grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.16, scala);
    // bordi delle classi sotto l'asse, quanti ne stanno
    let ogni = (((testo.w("00.0") + 14.0) / slot).ceil() as usize).max(1);
    for k in (0..=nb).step_by(ogni) {
        let lab = etichette.get(k).cloned().unwrap_or_default();
        let lw = testo.w(&lab);
        let x = (rx + slot * k as f64 - lw / 2.0).max(0.0).min(w - lw);
        scritte.push(Scritta { x, y: ry + rh + 5.0, w: lw + 1.0, h: fh, testo: lab, colore: colori.attenuato, fondo: trasparente, allinea: 0 });
    }
    // legenda dei gruppi, poi le linee verticali
    let mut posti = posti.into_iter().map(|(x, y)| (x, 6.0 + y));
    if ng > 1 {
        for g in gruppi {
            let Some((lx, ly)) = posti.next() else { break };
            if let Some(rr) = Rect::from_xywh((lx * scala) as f32, ((ly + fh / 2.0 - 4.0) * scala) as f32, (10.0 * scala) as f32, (8.0 * scala) as f32) {
                pm.fill_rect(rr, &grafico::pennello(g.colore, 1.0), Transform::identity(), None);
            }
            let lw = testo.w(&g.nome);
            scritte.push(Scritta { x: lx + 14.0, y: ly, w: lw + 1.0, h: fh, testo: g.nome.clone(), colore: colori.testo, fondo: trasparente, allinea: 0 });
        }
    }
    for m in segni {
        let x = rx + m.at.clamp(0.0, 1.0) * rw;
        if let Some(p) = percorso(&[f((x, ry)), f((x, ry + rh))]) {
            pm.stroke_path(&p, &grafico::pennello(m.colore, 1.0), &Stroke { width: 1.4 * scala as f32, ..Default::default() }, Transform::identity(), None);
        }
        if m.testo.is_empty() {
            continue;
        }
        let Some((lx, ly)) = posti.next() else { break };
        if let Some(rr) = Rect::from_xywh((lx * scala) as f32, ((ly + fh / 2.0 - 1.2) * scala) as f32, (12.0 * scala) as f32, (2.4 * scala) as f32) {
            pm.fill_rect(rr, &grafico::pennello(m.colore, 1.0), Transform::identity(), None);
        }
        let lw = testo.w(&m.testo);
        scritte.push(Scritta { x: lx + 16.0, y: ly, w: lw + 1.0, h: fh, testo: m.testo.clone(), colore: colori.testo, fondo: trasparente, allinea: 0 });
    }
    Isto { immagine: grafico::buffer(&pm), scritte, x: rx, y: ry, w: rw, h: rh, classi: nb }
}

/// Dove va ogni voce di una legenda larga `larghe` (segno e testo), da `x0` a `x1` con 14 px tra
/// una voce e l'altra: a capo (di `passo`) quando la voce non sta più nella riga.
fn a_capo(larghe: &[f64], x0: f64, x1: f64, passo: f64) -> Vec<(f64, f64)> {
    let (mut x, mut y) = (x0, 0.0);
    larghe
        .iter()
        .map(|&lw| {
            if x > x0 && x + lw > x1 {
                x = x0;
                y += passo;
            }
            let posto = (x, y);
            x += lw + 14.0;
            posto
        })
        .collect()
}

/// `fmt_count` con i decimali (0,5 nei passi delle percentuali).
pub fn conto(v: f64, lang: Lang) -> String {
    if (v - v.round()).abs() < 1e-9 {
        return grafico::scritta_conto(v, lang);
    }
    let s = format!("{v:.1}");
    if lang == Lang::It { s.replace('.', ",") } else { s }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn la_vista_resta_nelle_solve() {
        assert_eq!(limita((-10.0, 5.0), 100), Some((-0.5, 14.5)));
        assert_eq!(limita((90.0, 92.0), 100), Some((90.0, 98.0)));
        assert_eq!(limita((97.0, 120.0), 100), Some((76.5, 99.5)));
        assert_eq!(limita((-5.0, 200.0), 100), None);
        assert_eq!(visibili((-0.5, 99.5), 100), (0, 99));
        assert_eq!(visibili((10.2, 20.7), 100), (11, 20));
    }

    #[test]
    fn la_legenda_va_a_capo() {
        assert_eq!(a_capo(&[50.0, 50.0], 10.0, 200.0, 20.0), [(10.0, 0.0), (74.0, 0.0)]);
        assert_eq!(a_capo(&[100.0, 100.0, 30.0], 10.0, 200.0, 20.0), [(10.0, 0.0), (10.0, 20.0), (124.0, 20.0)]);
        // una voce più larga della riga resta sulla sua riga, senza righe vuote
        assert_eq!(a_capo(&[400.0, 20.0], 10.0, 200.0, 20.0), [(10.0, 0.0), (10.0, 20.0)]);
    }

    #[test]
    fn la_scala_ignora_i_tempi_lunghissimi() {
        let vals: Vec<Val> = (0..100).map(|i| Val::time(if i == 50 { 600_000 } else { 10_000 + i * 10 })).collect();
        let s = Serie { nome: "s", vals: &vals, lines: &[], pb: &[], mostra: [true, false, false, false, false], stile: 0, media: Val::NONE };
        let (lo, hi) = scala_tempi(&[s], 0, 99);
        assert!(lo < 10_000.0 && hi < 20_000.0, "{lo} {hi}");
    }

    /// Il disegno di 3000 solve con tre medie deve stare sotto i 60 ms dell'anteprima
    /// (`PREVIEW_AFTER_MS`) anche in debug; in release è molto meno.
    #[test]
    fn disegno_veloce() {
        let n = 3000;
        let vals: Vec<Val> = (0..n).map(|i| if i % 60 == 7 { Val::DNF } else { Val::time(15_000 + ((i * 7919) % 6000) as i64) }).collect();
        let media = |k: usize| -> Vec<Val> { (0..n).map(|i| if i + 1 < k { Val::NONE } else { Val::time(17_000 + (i % 400) as i64) }).collect() };
        let lines = vec![("ao5".to_owned(), media(5)), ("ao12".to_owned(), media(12)), ("ao50".to_owned(), media(50))];
        let pb = vec![("single".to_owned(), vec![0, 10, 400]), ("ao5".to_owned(), vec![4, 900])];
        let s = Serie { nome: "s", vals: &vals, lines: &lines, pb: &pb, mostra: [true, true, true, true, false], stile: 0, media: Val::time(18_000) };
        let colori = Colori::da(&crate::tema::Colori::da(&la_core::settings::Settings::default()));
        let testo = Testo { carattere: None, px: 12.67 };
        let fmt = |v: f64| format!("{:.2}", v / 1000.0);
        let mut migliore = f64::INFINITY;
        for _ in 0..3 {
            let d = disegna(&[s.clone_ref()], vista_intera(n), 1100.0, 560.0, 1.25, Opzioni::profilo(true), &colori, &testo, Lang::It, &fmt);
            migliore = migliore.min(d.ms);
            assert!(d.scritte.iter().any(|t| t.testo.starts_with("media sessione")));
            assert!(d.scritte.iter().any(|t| t.testo.starts_with("tendenza")));
        }
        eprintln!("grafico grande, 3000 solve: {migliore:.1} ms");
        // il grafico grande: niente legenda nell'immagine, tacche rade, senza record e DNF
        let d = disegna(&[s.clone_ref()], vista_intera(n), 1100.0, 560.0, 1.0, Opzioni::grande(true, false, false), &colori, &testo, Lang::En, &fmt);
        let tacche: Vec<&str> = d.scritte.iter().filter(|t| t.y > d.mappa.y + d.mappa.h).map(|t| t.testo.as_str()).collect();
        assert_eq!(tacche, ["500", "1,000", "1,500", "2,000", "2,500", "3,000"]);
        assert!(!d.scritte.iter().any(|t| t.testo == "ao5"), "legenda nell'immagine");
        assert_eq!(d.mappa.banda, 0.0);
        assert!(migliore < if cfg!(debug_assertions) { 400.0 } else { 60.0 }, "{migliore} ms");
    }

    /// I timbri con i pesi interi danno gli stessi pixel di quelli con i decimali (al più 1 di
    /// differenza per canale), anche tagliati dal ritaglio.
    #[test]
    fn timbri_come_prima() {
        for anello in [None, Some(1.5)] {
            let t = Timbro::nuovo(3.75, anello);
            let punti: Vec<(f64, f64)> = (0..40).map(|i| (3.0 + i as f64 * 1.37, 2.0 + (i * 7 % 13) as f64 * 1.11)).collect();
            for c in [Color::from_argb_u8(140, 200, 90, 30), Color::from_rgb_u8(255, 255, 255)] {
                let mut a = Pixmap::new(64, 24).unwrap();
                let mut b = Pixmap::new(64, 24).unwrap();
                a.fill(tiny_skia::Color::from_rgba8(20, 30, 40, 255));
                b.fill(tiny_skia::Color::from_rgba8(20, 30, 40, 255));
                t.timbra(&mut a, &punti, c, (4, 3, 60, 20));
                t.timbra_lento(&mut b, &punti, c, (4, 3, 60, 20));
                let peggiore = a.data().iter().zip(b.data()).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
                assert!(peggiore <= 1, "differenza {peggiore}");
            }
        }
    }

    /// Le colonnine coprono la spezzata intera: niente buchi tra un punto e l'altro, ogni
    /// colonna dal punto più alto al più basso, fuori dal ritaglio niente.
    #[test]
    fn colonnine_senza_buchi() {
        let mut pm = Pixmap::new(60, 40).unwrap();
        let bianco = Color::from_rgb_u8(255, 255, 255);
        // da (5, 10) a (25, 30) in un segmento solo, poi un salto verticale nella colonna 40
        colonnine(&mut pm, &[(5.0, 10.0), (25.0, 30.0), (40.2, 30.0), (40.6, 5.0), (55.0, 5.0)], bianco, 1.0, 0, (0, 0, 50, 40));
        let alfa = |x: u32, y: u32| pm.pixel(x, y).map_or(0, |p| p.alpha());
        for x in 5..25 {
            let colonna: Vec<u32> = (0..40).filter(|y| alfa(x, *y) > 0).collect();
            assert!(!colonna.is_empty(), "buco nella colonna {x}");
            // la retta passa per y = 10 + (x - 5) dentro la colonna
            let y = 10 + (x - 5);
            assert!(colonna.contains(&y), "colonna {x}: {colonna:?}");
        }
        // il salto da 30 a 5 è tutto pieno
        assert!((6..30).all(|y| alfa(40, y) == 255));
        // il ritaglio taglia a x = 50
        assert!((0..40).all(|y| alfa(52, y) == 0));
        // tratteggiata: alcune colonne restano vuote
        let mut pm = Pixmap::new(60, 20).unwrap();
        colonnine(&mut pm, &[(0.0, 10.0), (59.0, 10.0)], bianco, 1.0, 1, (0, 0, 60, 20));
        let piene = (0..60).filter(|x| pm.pixel(*x, 10).is_some_and(|p| p.alpha() > 0)).count();
        assert!((30..50).contains(&piene), "{piene}");
    }

    #[test]
    fn un_punto_per_casella() {
        let mut p = vec![(10.0, 10.0), (10.2, 10.1), (12.5, 10.0), (500.0, 500.0), (10.1, 10.0)];
        uno_per_casella(&mut p, 1.0, (0.0, 0.0, 100.0, 100.0));
        // il punto fuori dalla griglia resta, i doppioni nella stessa casella no
        assert_eq!(p, [(10.0, 10.0), (12.5, 10.0), (500.0, 500.0)]);
    }

    /// Misure del grafico grande a schermo intero (`cargo test --release -p lookahead-native
    /// misura_grafico_grande -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn misura_grafico_grande() {
        let colori = Colori::da(&crate::tema::Colori::da(&la_core::settings::Settings::default()));
        let testo = Testo { carattere: None, px: 12.67 };
        let fmt = |v: f64| format!("{:.2}", v / 1000.0);
        for n in [3000usize, 20000] {
            let vals: Vec<Val> = (0..n).map(|i| if i % 60 == 7 { Val::DNF } else { Val::time(15_000 + ((i * 7919) % 6000) as i64) }).collect();
            let media = |k: usize| -> Vec<Val> { (0..n).map(|i| if i + 1 < k { Val::NONE } else { Val::time(17_000 + ((i * 31) % 900) as i64) }).collect() };
            let lines = vec![("ao5".to_owned(), media(5)), ("ao12".to_owned(), media(12)), ("ao50".to_owned(), media(50)), ("ao100".to_owned(), media(100))];
            let pb = vec![("single".to_owned(), vec![0, 10, 400]), ("ao5".to_owned(), vec![4, 900])];
            let s = Serie { nome: "s", vals: &vals, lines: &lines, pb: &pb, mostra: [true, true, true, false, false], stile: 0, media: Val::time(18_000) };
            for (nome, vista) in [("tutte", vista_intera(n)), ("1000", ((n - 1000) as f64 - 0.5, n as f64 - 0.5)), ("100", ((n - 100) as f64 - 0.5, n as f64 - 0.5))] {
                for scala in [1.25, 1.5] {
                    let mut tempi = Vec::new();
                    for k in 0..12 {
                        let v = (vista.0 + k as f64 * 0.37, vista.1 + k as f64 * 0.37);
                        let t = Instant::now();
                        let d = disegna(&[s.clone_ref()], v, 1500.0, 720.0, scala, Opzioni::grande(true, true, true), &colori, &testo, Lang::It, &fmt);
                        std::hint::black_box(&d);
                        tempi.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    tempi.sort_by(f64::total_cmp);
                    eprintln!("n {n:>6} vista {nome:>5} scala {scala}: mediana {:.2} ms, min {:.2} ms", tempi[tempi.len() / 2], tempi[0]);
                }
            }
        }
        // le parti, con 20.000 solve tutte visibili
        let n = 20000;
        let vals: Vec<Val> = (0..n).map(|i| if i % 60 == 7 { Val::DNF } else { Val::time(15_000 + ((i * 7919) % 6000) as i64) }).collect();
        let media = |k: usize| -> Vec<Val> { (0..n).map(|i| if i + 1 < k { Val::NONE } else { Val::time(17_000 + ((i * 31) % 900) as i64) }).collect() };
        let lines = vec![("ao5".to_owned(), media(5)), ("ao12".to_owned(), media(12)), ("ao50".to_owned(), media(50))];
        for (nome, mostra, opz) in [
            ("niente", [false; 5], Opzioni::grande(false, false, false)),
            ("singoli", [true, false, false, false, false], Opzioni::grande(false, false, false)),
            ("medie", [false, true, true, true, false], Opzioni::grande(false, false, false)),
            ("dnf", [false; 5], Opzioni::grande(false, false, true)),
            ("tendenza", [false; 5], Opzioni::grande(true, false, false)),
        ] {
            let s = Serie { nome: "s", vals: &vals, lines: &lines, pb: &[], mostra, stile: 0, media: Val::time(18_000) };
            let mut tempi: Vec<f64> = (0..8)
                .map(|_| {
                    let t = Instant::now();
                    std::hint::black_box(disegna(&[s.clone_ref()], vista_intera(n), 1500.0, 720.0, 1.25, opz, &colori, &testo, Lang::It, &fmt));
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            tempi.sort_by(f64::total_cmp);
            eprintln!("parte {nome:>9}: {:.2} ms", tempi[tempi.len() / 2]);
        }
        let pm = Pixmap::new(1875, 900).unwrap();
        let t = Instant::now();
        std::hint::black_box(grafico::buffer(&pm));
        eprintln!("buffer 1875x900: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        std::hint::black_box(Timbro::nuovo(3.0 * 1.25, None));
        eprintln!("timbro: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        std::hint::black_box(Mask::new(1875, 900));
        eprintln!("maschera: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
    }

    impl Serie<'_> {
        fn clone_ref(&self) -> Serie<'_> {
            Serie { nome: self.nome, vals: self.vals, lines: self.lines, pb: self.pb, mostra: self.mostra, stile: self.stile, media: self.media }
        }
    }
}
