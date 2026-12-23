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
use slint::{Color, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, LineCap, LineJoin, Path, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform};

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
    #[cfg_attr(not(test), allow(dead_code))]
    pub ms: f64,
}

/// Come [`Disegno`], ma opaco (`Rgb8Pixel`) con lo sfondo già composto sotto al grafico:
/// in Slint evita il blending e consente di bucare gli strati dietro il grafico.
pub struct DisegnoOpaco {
    pub immagine: SharedPixelBuffer<Rgb8Pixel>,
    pub mappa: Mappa,
    pub scritte: Vec<Scritta>,
    /// Durata del disegno, in millisecondi.
    pub ms: f64,
}

/// Tela riusata tra un fotogramma e l'altro del grafico grande: evita di allocare e azzerare
/// un `Pixmap` e un `SharedPixelBuffer` da diversi megabyte a ogni disegno (su Windows evita
/// `VirtualAlloc` e migliaia di page fault a ogni fotogramma).
#[derive(Default)]
pub struct Tela {
    pm: Option<Pixmap>,
    ring: [Option<SharedPixelBuffer<Rgb8Pixel>>; 3],
    slot: usize,
}

impl Tela {
    pub fn svuota(&mut self) {
        self.pm = None;
        self.ring = Default::default();
        self.slot = 0;
    }

    /// Disegna il grafico sopra `sfondo` (RGBA8 opaco, lungo `pw * ph * 4`) e restituisce
    /// un'immagine `Rgb8Pixel` della misura fisica esatta `(pw, ph)`.
    #[allow(clippy::too_many_arguments)]
    pub fn disegna_opaco(
        &mut self,
        serie: &[Serie],
        vista: (f64, f64),
        w: f64,
        h: f64,
        (pw, ph): (u32, u32),
        scala: f64,
        sfondo: &[u8],
        opz: Opzioni,
        colori: &Colori,
        testo: &Testo,
        lang: Lang,
        fmt: &dyn Fn(f64) -> String,
    ) -> DisegnoOpaco {
        let inizio = Instant::now();
        let (pw, ph) = (pw.max(2), ph.max(2));
        if self.pm.as_ref().is_none_or(|p| p.width() != pw || p.height() != ph) {
            self.pm = Some(Pixmap::new(pw, ph).expect("misura del grafico"));
        }
        let pm = self.pm.as_mut().unwrap();
        if sfondo.len() == pm.data().len() {
            pm.data_mut().copy_from_slice(sfondo);
        } else {
            pm.data_mut().fill(0);
        }
        let (mappa, scritte) = dipingi(pm, serie, vista, w, h, scala, opz, colori, testo, lang, fmt);
        let idx = self.slot;
        self.slot = (idx + 1) % self.ring.len();
        let slot = &mut self.ring[idx];
        if slot.as_ref().is_none_or(|b| b.width() != pw || b.height() != ph) {
            *slot = Some(SharedPixelBuffer::<Rgb8Pixel>::new(pw, ph));
        }
        let buf = slot.as_mut().unwrap();
        scrivi_rgb(pm, buf.make_mut_slice());
        let immagine = buf.clone();
        DisegnoOpaco { immagine, mappa, scritte, ms: inizio.elapsed().as_secs_f64() * 1000.0 }
    }
}

/// Copia i canali RGB di un `Pixmap` opaco in una fetta `Rgb8Pixel` già allocata.
fn scrivi_rgb(pm: &Pixmap, dst: &mut [Rgb8Pixel]) {
    for (d, src) in dst.iter_mut().zip(pm.data().chunks_exact(4)) {
        *d = Rgb8Pixel { r: src[0], g: src[1], b: src[2] };
    }
}

#[cfg(test)]
fn rgb_buffer(pm: &Pixmap) -> SharedPixelBuffer<Rgb8Pixel> {
    let mut out = SharedPixelBuffer::<Rgb8Pixel>::new(pm.width(), pm.height());
    scrivi_rgb(pm, out.make_mut_slice());
    out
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
    let inizio = Instant::now();
    let (pw, ph) = ((w * scala).round().max(2.0) as u32, (h * scala).round().max(2.0) as u32);
    let mut pm = Pixmap::new(pw, ph).expect("misura del grafico");
    let (mappa, scritte) = dipingi(&mut pm, serie, vista, w, h, scala, opz, colori, testo, lang, fmt);
    Disegno { immagine: grafico::buffer(&pm), mappa, scritte, ms: inizio.elapsed().as_secs_f64() * 1000.0 }
}

/// Dipinge il grafico su `pm` (già pronto, trasparente oppure riempito con lo sfondo del
/// pannello): nessuna maschera allocata per fotogramma e nessun `stroke_path` sulle medie.
#[allow(clippy::too_many_arguments)]
fn dipingi(
    pm: &mut Pixmap,
    serie: &[Serie],
    vista: (f64, f64),
    w: f64,
    h: f64,
    scala: f64,
    opz: Opzioni,
    colori: &Colori,
    testo: &Testo,
    lang: Lang,
    fmt: &dyn Fn(f64) -> String,
) -> (Mappa, Vec<Scritta>) {
    let tendenza = opz.tendenza;
    let n = serie.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    let mut scritte = Vec::new();
    let fh = testo.h();
    let (x0, x1) = vista;
    let (i0, i1) = visibili(vista, n);
    let (basso, alto) = opz.scala_y.unwrap_or_else(|| scala_tempi(serie, i0, i1));
    let (yt, ystep) = grafico::righe(basso, alto, 8, &PASSI_TEMPO);
    let ylabels: Vec<String> = yt.iter().map(|v| grafico::scritta_tempo(*v, ystep)).collect();
    let ha_dnf: Vec<bool> = serie.iter().map(|s| s.con_dnf()).collect();
    let righe_dnf = ha_dnf.iter().filter(|&&d| d).count().max(1);
    let banda = if opz.dnf { 13.0 * righe_dnf as f64 + 2.0 } else { 0.0 };
    let sinistra = ylabels.iter().map(|t| testo.w(t)).fold(testo.w("00.0"), f64::max) + 10.0;
    // in alto la legenda (se è nell'immagine) e la fascia dei DNF; senza, mezza scritta per la
    // tacca più alta
    let sopra = if opz.legenda { 8.0 + fh + 12.0 } else { fh / 2.0 + 6.0 } + banda;
    let mappa = Mappa { x: sinistra, y: sopra, w: (w - sinistra - 10.0).max(10.0), h: (h - sopra - fh - 10.0).max(10.0), x0, x1, basso, alto, banda, n };
    if n == 0 {
        return (mappa, scritte);
    }
    let r = mappa;
    let f = |(x, y): (f64, f64)| (x * scala, y * scala);
    let trasparente = Color::from_argb_u8(0, 0, 0, 0);
    let scritta = |x: f64, y: f64, w: f64, h: f64, testo: String, colore: Color, fondo: Color, allinea: i32| Scritta { x, y, w, h, testo, colore, fondo, allinea };

    // griglia e asse y (righe orizzontali scritte direttamente nei pixel)
    let (gx0, gx1) = (r.x * scala, (r.x + r.w) * scala);
    for (v, lab) in yt.iter().zip(&ylabels) {
        let y = r.y_di(*v);
        riga_orizzontale(pm, gx0, gx1, y * scala, scala, colori.testo, 0.055);
        scritte.push(scritta(0.0, y - fh / 2.0, (r.x - 6.0).max(0.0), fh, lab.clone(), colori.attenuato, trasparente, 2));
    }
    if banda > 0.0 {
        riga_orizzontale(pm, gx0, gx1, (r.y - 2.0) * scala, scala, colori.testo, 0.06);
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
    riga_orizzontale(pm, gx0, gx1, (r.y + r.h) * scala, scala, colori.testo, 0.15);

    // media della sessione aperta (tratteggiata discreta)
    let prim = &serie[0];
    let mut etichetta_media = None;
    if let Some(m) = prim.media.ms().map(|m| m as f64).filter(|m| basso < *m && *m < alto) {
        let y = r.y_di(m);
        riga_tratteggiata(pm, gx0, gx1, y * scala, scala, colori.testo, 0.30, 5.0 * scala, 4.0 * scala);
        let t = if lang == Lang::It { format!("media sessione {}", fmt(m)) } else { format!("session mean {}", fmt(m)) };
        etichetta_media = Some((t, y));
    }

    // tutto il resto ritagliato nel rettangolo dei dati, fascia compresa (senza `Mask`)
    let clip = (((r.x - 6.0) * scala).floor() as i64, ((r.y - banda) * scala).floor() as i64, ((r.x + r.w + 6.0) * scala).ceil() as i64, ((r.y + r.h + 2.0) * scala).ceil() as i64);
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
            if vis > r.w * 0.5 {
                let base = c.alpha() as f64 / 255.0;
                c = c.with_alpha(base.min((0.18f64).max(base * (r.w * 0.65) / vis)) as f32);
            }
            let mut punti: Vec<(f64, f64)> = (a..=b)
                .filter_map(|i| s.vals[i as usize].ms().filter(|v| (*v as f64) <= alto).map(|v| f((r.x_di(i as f64), r.y_di(v as f64)))))
                .collect();
            if punti.len() as f64 > 3.0 * r.w {
                // uno solo per mezzo pixel logico (i pallini sono larghi 4-6 px)
                uno_per_casella(&mut punti, scala, (r.x, r.y - banda, r.w, r.h + banda));
            }
            let raggio = if vis < r.w / 3.0 { 2.9 } else if vis > r.w * 1.2 { 1.85 } else { 2.2 };
            let t = timbro(raggio * scala, (s.stile != 0).then_some(1.2 * scala));
            t.timbra(pm, &punti, c, clip);
            let mut pb = PathBuilder::new();
            for i in a..=b {
                if s.vals[i as usize].ms().is_some_and(|v| v as f64 > alto) {
                    let x = r.x_di(i as f64);
                    if x < r.x - 3.0 || x > r.x + r.w + 3.0 {
                        continue;
                    }
                    pb.move_to(((x - 3.0) * scala) as f32, ((r.y + 1.0) * scala) as f32);
                    pb.line_to(((x + 3.0) * scala) as f32, ((r.y + 1.0) * scala) as f32);
                    pb.line_to((x * scala) as f32, ((r.y - 4.0) * scala) as f32);
                    pb.close();
                }
            }
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &grafico::pennello(colori.attenuato, 0.8), FillRule::Winding, Transform::identity(), None);
            }
        }
        // medie: gerarchia visiva per frequenza (ao5 più leggera, ao50/ao100 ancore decise) + velo d'area
        let area_m = if k == 0 && s.stile == 0 { (1..5).rev().find(|&m| s.mostra[m]) } else { None };
        let y_fondo_px = (r.y + r.h) * scala;
        let fascia_max_px = (r.h * 0.45 * scala).max(24.0);
        for m in 1..5 {
            if !s.mostra[m] {
                continue;
            }
            let Some(arr) = s.linea(m) else { continue };
            let denso = vis > r.w * DENSO;
            let (alfa_m, sp_denso, sp_rado) = match m {
                1 => (0.82, 1.12, 1.75),
                2 => (0.90, 1.26, 1.95),
                3 => (0.98, 1.45, 2.15),
                _ => (1.0, 1.55, 2.3),
            };
            let c = if s.stile == 0 { alfa(colore_metrica(colori, m), alfa_m) } else { alfa(colore_metrica(colori, m), alfa_m * 0.78) };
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
                if area_m == Some(m) && punti.len() > 1 && vis <= r.w * 2.5 {
                    velo_area(pm, &punti, colore_metrica(colori, m), 0.085, y_fondo_px, fascia_max_px, clip);
                }
                if denso && punti.len() > 1 {
                    let spessore = if s.stile == 0 { sp_denso } else { sp_denso * 0.75 } * scala.max(1.0);
                    colonnine(pm, &punti, c, spessore, s.stile, clip);
                    continue;
                }
                if punti.len() as f64 > 3.0 * r.w {
                    punti = grafico::decima(punti, scala);
                }
                let sp = if s.stile == 0 { sp_rado } else { sp_rado * 0.85 } * scala;
                spezzata_spessa(pm, &punti, c, sp, s.stile, clip);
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
                    let sp = if s.stile == 0 { 2.2 } else { 1.8 } * scala;
                    spezzata_spessa(pm, &[f(pa), f(pb)], c, sp, s.stile, clip);
                    if k == 0 {
                        let segno = if pendenza < 0.0 { "−" } else { "+" };
                        let v = format!("{segno}{}", fmt((pendenza * 100.0).abs()));
                        let t = if lang == Lang::It { format!("tendenza {v} ogni 100 solve") } else { format!("trend {v} per 100 solves") };
                        etichetta_tendenza = Some((t, pa, pb));
                    }
                }
            }
        }
        // record (singoli e medie): pallini gialli con l'anello (timbri in cache)
        for m in 0..5 {
            if !opz.pb || !s.mostra[m] {
                continue;
            }
            let Some(arr) = s.linea(m) else { continue };
            let mut punti_pb = Vec::new();
            for &i in s.record(m) {
                if (i as i64) < a || i as i64 > b {
                    continue;
                }
                if let Some(v) = arr.get(i).and_then(|v| v.ms()).filter(|v| *v as f64 <= alto) {
                    punti_pb.push(f((r.x_di(i as f64), r.y_di(v as f64))));
                }
            }
            if !punti_pb.is_empty() {
                let raggio = if m == 0 { 4.2 } else { 3.2 };
                timbro(raggio * scala, None).timbra(pm, &punti_pb, colori.record, clip);
                timbro(raggio * scala, Some(1.4 * scala)).timbra(pm, &punti_pb, colori.superficie, clip);
            }
        }
        // DNF: crocetta rossa nella fascia, una riga per sessione con DNF
        if opz.dnf && (s.mostra[0] || k == 0) {
            let riga = ha_dnf[..k].iter().filter(|&&d| d).count() as f64;
            let yy = r.y - banda + 7.5 + riga * 13.0;
            let kk = 3.4;
            let sp = if s.stile == 0 { 1.6 } else { 1.1 } * scala;
            for i in a..=b {
                if s.vals[i as usize].is_dnf() {
                    let x = r.x_di(i as f64);
                    for (dy0, dy1) in [(-kk, kk), (kk, -kk)] {
                        spezzata_spessa(pm, &[f((x - kk, yy + dy0)), f((x + kk, yy + dy1))], colori.dnf, sp, 0, clip);
                    }
                }
            }
        }
    }

    // scritte della media e della tendenza, su una pastiglia leggibile sempre dentro l'area dati
    let fondo = alfa(colori.superficie, 0.94);
    let mut riquadro_media = None;
    let y_min = r.y + 4.0;
    if let Some((t, y)) = etichetta_media {
        let lw = (testo.w(&t) * 1.06 + 18.0).min((r.w - 8.0).max(40.0));
        let lh = fh + 6.0;
        let y_max = (r.y + r.h - lh - 4.0).max(y_min);
        let qx = if opz.media_sinistra { r.x + 6.0 } else { (r.x + r.w - lw - 4.0).max(r.x + 4.0) };
        let qy = (if opz.media_sinistra { y - lh - 4.0 } else { y - lh / 2.0 }).clamp(y_min, y_max);
        let q = (qx, qy, lw, lh);
        scritte.push(scritta(q.0, q.1, q.2, q.3, t, colori.attenuato, fondo, 1));
        riquadro_media = Some(q);
    }
    if let Some((t, pa, pb)) = etichetta_tendenza {
        // punto visibile più a destra della retta ritagliata nel rettangolo dei dati:
        // anche con pendenze molto ripide l'etichetta resta vicino alla linea e mai fuori schermo
        let (vx, vy) = punto_tendenza_visibile(pa, pb, r);
        let lw = (testo.w(&t) * 1.06 + 20.0).min((r.w - 8.0).max(40.0));
        let lh = fh + 6.0;
        let x_min = r.x + 4.0;
        let x_max = (r.x + r.w - lw - 4.0).max(x_min);
        let y_max = (r.y + r.h - lh - 4.0).max(y_min);
        let qx = if vx - lw - 6.0 >= x_min { (vx - lw - 6.0).min(x_max) } else { (vx + 8.0).clamp(x_min, x_max) };
        let qy_pref = if vy - lh - 6.0 >= y_min { vy - lh - 6.0 } else { vy + 6.0 };
        let mut q = (qx, qy_pref.clamp(y_min, y_max), lw, lh);
        if let Some(m) = riquadro_media {
            let tocca = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3;
            if tocca(q, m) {
                let sotto = m.1 + m.3 + 4.0;
                let sopra = m.1 - lh - 4.0;
                let (prima, seconda) = if vy >= m.1 + m.3 / 2.0 { (sotto, sopra) } else { (sopra, sotto) };
                if prima >= y_min && prima <= y_max {
                    q.1 = prima;
                } else if seconda >= y_min && seconda <= y_max {
                    q.1 = seconda;
                } else {
                    q.1 = prima.clamp(y_min, y_max);
                }
            }
        }
        scritte.push(scritta(q.0, q.1, q.2, q.3, t, colori.tendenza, fondo, 1));
    }

    if opz.legenda {
        legenda(pm, &mut scritte, serie, tendenza, colori, testo, lang, r.x, scala);
    }
    (mappa, scritte)
}

/// Punto più a destra del segmento `pa -> pb` che cade dentro l'area dati `r` (Liang-Barsky);
/// se la retta sta del tutto fuori, ripiega su `pb` riportato dentro `r`.
fn punto_tendenza_visibile(pa: (f64, f64), pb: (f64, f64), r: Mappa) -> (f64, f64) {
    let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let mut ritaglia = |p: f64, q: f64| -> bool {
        if p.abs() < 1e-12 {
            return q >= 0.0;
        }
        let u = q / p;
        if p < 0.0 {
            if u > t1 {
                return false;
            }
            if u > t0 {
                t0 = u;
            }
        } else {
            if u < t0 {
                return false;
            }
            if u < t1 {
                t1 = u;
            }
        }
        true
    };
    let dentro = ritaglia(-dx, pa.0 - r.x)
        && ritaglia(dx, r.x + r.w - pa.0)
        && ritaglia(-dy, pa.1 - r.y)
        && ritaglia(dy, r.y + r.h - pa.1);
    if dentro && t0 <= t1 {
        (pa.0 + t1 * dx, pa.1 + t1 * dy)
    } else {
        (pb.0.clamp(r.x, r.x + r.w), pb.1.clamp(r.y, r.y + r.h))
    }
}

/// Riga orizzontale sfumata sopra e sotto, scritta direttamente nei pixel del `Pixmap`:
/// sostituisce `tiny_skia::stroke_path` per griglia, asse x e media.
fn riga_orizzontale(pm: &mut Pixmap, x0: f64, x1: f64, y: f64, spessore: f64, c: Color, alfa: f64) {
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    let (xs, xe) = (x0.floor().max(0.0) as i64, x1.ceil().min(w as f64) as i64);
    if xe <= xs {
        return;
    }
    let meta = spessore.max(1.0) * 0.5;
    let (cima, fondo) = ((y - meta).max(0.0), (y + meta).min(h as f64));
    if fondo <= cima {
        return;
    }
    let a = (c.alpha() as f64 / 255.0) * alfa;
    let col = [c.red() as u32, c.green() as u32, c.blue() as u32, 255];
    let dati = pm.data_mut();
    for py in cima.floor() as i64..fondo.ceil() as i64 {
        let cov = (fondo.min(py as f64 + 1.0) - cima.max(py as f64)).clamp(0.0, 1.0);
        let peso = (cov * a * 256.0).round() as u32;
        if peso == 0 {
            continue;
        }
        let inv = 256 - peso;
        let base = (py * w + xs) as usize * 4;
        let fine = (py * w + xe) as usize * 4;
        for px in dati[base..fine].chunks_exact_mut(4) {
            px[0] = ((col[0] * peso + px[0] as u32 * inv + 128) >> 8) as u8;
            px[1] = ((col[1] * peso + px[1] as u32 * inv + 128) >> 8) as u8;
            px[2] = ((col[2] * peso + px[2] as u32 * inv + 128) >> 8) as u8;
            px[3] = ((col[3] * peso + px[3] as u32 * inv + 128) >> 8) as u8;
        }
    }
}

/// Riga orizzontale tratteggiata (media della sessione): scritta direttamente nei pixel.
#[allow(clippy::too_many_arguments)]
fn riga_tratteggiata(pm: &mut Pixmap, x0: f64, x1: f64, y: f64, spessore: f64, c: Color, alfa: f64, on: f64, off: f64) {
    let passo = (on + off).max(2.0);
    let mut x = x0;
    while x < x1 {
        let fine = (x + on).min(x1);
        riga_orizzontale(pm, x, fine, y, spessore, c, alfa);
        x += passo;
    }
}

/// Velo verticale morbido sotto una curva (da `alfa_max` sulla curva a 0 verso il basso):
/// scritto direttamente nei pixel per colonne, senza `tiny-skia` né allocazioni pesanti.
fn velo_area(pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, alfa_max: f64, y_fondo: f64, fascia_max: f64, clip: (i64, i64, i64, i64)) {
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    let (cx0, cy0, cx1, cy1) = (clip.0.max(0), clip.1.max(0), clip.2.min(w), clip.3.min(h));
    if punti.len() < 2 || cx1 <= cx0 || cy1 <= cy0 {
        return;
    }
    let ncol = (cx1 - cx0) as usize;
    let mut top = vec![f64::INFINITY; ncol];
    for coppia in punti.windows(2) {
        let ((xa, ya), (xb, yb)) = (coppia[0], coppia[1]);
        if xb <= xa {
            continue;
        }
        let s = (xa.floor() as i64).max(cx0);
        let e = (xb.ceil() as i64).min(cx1 - 1);
        let inv = 1.0 / (xb - xa);
        for x in s..=e {
            let u = ((x as f64 + 0.5 - xa) * inv).clamp(0.0, 1.0);
            let y = ya + (yb - ya) * u;
            let k = (x - cx0) as usize;
            if y < top[k] {
                top[k] = y;
            }
        }
    }
    let col = [c.red() as u32, c.green() as u32, c.blue() as u32, 255];
    let a_base = (c.alpha() as f64 / 255.0) * alfa_max * 256.0;
    let riga = (w * 4) as usize;
    let y_max_lim = (y_fondo.ceil() as i64).min(cy1);
    let dati = pm.data_mut();
    for k in 0..ncol {
        let yt = top[k];
        if !yt.is_finite() {
            continue;
        }
        let ys = (yt.ceil() as i64).max(cy0);
        let ye = ((yt + fascia_max).ceil() as i64).min(y_max_lim);
        if ye <= ys {
            continue;
        }
        let inv_h = 1.0 / (ye - ys).max(1) as f64;
        let x = cx0 + k as i64;
        let mut o = ((ys * w + x) * 4) as usize;
        for py in ys..ye {
            let t = 1.0 - (py - ys) as f64 * inv_h;
            let peso = (t * t * a_base) as u32;
            if peso > 0 {
                let inv = 256 - peso;
                let px = &mut dati[o..o + 4];
                px[0] = ((col[0] * peso + px[0] as u32 * inv + 128) >> 8) as u8;
                px[1] = ((col[1] * peso + px[1] as u32 * inv + 128) >> 8) as u8;
                px[2] = ((col[2] * peso + px[2] as u32 * inv + 128) >> 8) as u8;
                px[3] = ((col[3] * peso + px[3] as u32 * inv + 128) >> 8) as u8;
            }
            o += riga;
        }
    }
}

/// Spezzata sfumata a spessore fisso scritta direttamente nei pixel (senza `tiny-skia` né
/// `Mask`): con 500-1000 punti su 2560×1440 costa < 0,5 ms invece di 30-50 ms di `stroke_path`
/// con `LineJoin::Round`. Supporta i tratteggi delle sessioni a confronto (`stile`).
fn spezzata_spessa(pm: &mut Pixmap, punti: &[(f64, f64)], c: Color, spessore: f64, stile: usize, clip: (i64, i64, i64, i64)) {
    if punti.is_empty() {
        return;
    }
    if punti.len() == 1 {
        timbro(spessore * 0.5, None).timbra(pm, punti, c, clip);
        return;
    }
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    let (cx0, cy0, cx1, cy1) = (clip.0.max(0), clip.1.max(0), clip.2.min(w), clip.3.min(h));
    if cx1 <= cx0 || cy1 <= cy0 {
        return;
    }
    let meta = (spessore * 0.5).max(0.5);
    let a256 = (c.alpha() as f64 / 255.0) * 256.0;
    let col = [c.red() as u32, c.green() as u32, c.blue() as u32, 255];
    let passi: &[f64] = match stile % 4 {
        0 => &[],
        1 => &[4.0, 2.0],
        2 => &[1.0, 2.0],
        _ => &[4.0, 2.0, 1.0, 2.0],
    };
    let tratti: Vec<f64> = passi.iter().map(|p| p * spessore).collect();
    let giro: f64 = tratti.iter().sum();
    let mut fase = 0.0;
    let dati = pm.data_mut();
    for (idx, coppia) in punti.windows(2).enumerate() {
        let (a, b) = (coppia[0], coppia[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len < 1e-6 {
            continue;
        }
        if tratti.is_empty() {
            segmento_aa(dati, w, (cx0, cy0, cx1, cy1), a, b, meta, col, a256, idx == 0);
        } else {
            // spezza il segmento nei tratti accesi secondo la fase del tratteggio
            let mut pos = 0.0;
            while pos < len {
                let mut t = fase;
                let mut acceso = true;
                let mut resta = giro;
                for (i, &p) in tratti.iter().enumerate() {
                    if t < p {
                        acceso = i % 2 == 0;
                        resta = p - t;
                        break;
                    }
                    t -= p;
                }
                let passo = resta.min(len - pos);
                if acceso && passo > 1e-4 {
                    let s0 = pos / len;
                    let s1 = (pos + passo) / len;
                    let p0 = (a.0 + dx * s0, a.1 + dy * s0);
                    let p1 = (a.0 + dx * s1, a.1 + dy * s1);
                    segmento_aa(dati, w, (cx0, cy0, cx1, cy1), p0, p1, meta, col, a256, true);
                }
                pos += passo;
                fase = (fase + passo).rem_euclid(giro);
            }
        }
    }
}

/// Un segmento sfumato con estremi tondi, visitando solo la fascia stretta lungo l'asse lungo.
#[allow(clippy::too_many_arguments)]
fn segmento_aa(dati: &mut [u8], w: i64, (cx0, cy0, cx1, cy1): (i64, i64, i64, i64), a: (f64, f64), b: (f64, f64), meta: f64, col: [u32; 4], a256: f64, cap_inizio: bool) {
    let margine = meta + 1.0;
    if a.0.max(b.0) + margine < cx0 as f64 || a.0.min(b.0) - margine > cx1 as f64 || a.1.max(b.1) + margine < cy0 as f64 || a.1.min(b.1) - margine > cy1 as f64 {
        return;
    }
    let (ax, ay) = (a.0 as f32, a.1 as f32);
    let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let len2 = dx * dx + dy * dy;
    let inv_len2 = 1.0 / len2;
    let len = len2.sqrt();
    let max_r = (meta + 0.5) as f32;
    let max_r2 = max_r * max_r;
    let a256 = a256 as f32;
    let mut disegna_px = |px: i64, py: i64| {
        let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
        let t_raw = ((fx - ax) * dx + (fy - ay) * dy) * inv_len2;
        if !cap_inizio && t_raw < 0.0 {
            return;
        }
        let t = t_raw.clamp(0.0, 1.0);
        let (ex, ey) = (fx - (ax + t * dx), fy - (ay + t * dy));
        let d2 = ex * ex + ey * ey;
        if d2 >= max_r2 {
            return;
        }
        let cov = (max_r - d2.sqrt()).min(1.0);
        let peso = (cov * a256 + 0.5) as u32;
        if peso == 0 {
            return;
        }
        let o = ((py * w + px) * 4) as usize;
        let dst = &mut dati[o..o + 4];
        if peso >= 256 {
            dst.copy_from_slice(&[col[0] as u8, col[1] as u8, col[2] as u8, 255]);
        } else {
            let inv = 256 - peso;
            dst[0] = ((col[0] * peso + dst[0] as u32 * inv + 128) >> 8) as u8;
            dst[1] = ((col[1] * peso + dst[1] as u32 * inv + 128) >> 8) as u8;
            dst[2] = ((col[2] * peso + dst[2] as u32 * inv + 128) >> 8) as u8;
            dst[3] = ((col[3] * peso + dst[3] as u32 * inv + 128) >> 8) as u8;
        }
    };
    if dx.abs() >= dy.abs() {
        let reach = (margine as f32 * (len / dx.abs())) as f64;
        let xs = (a.0.min(b.0) - margine).floor().max(cx0 as f64) as i64;
        let xe = (a.0.max(b.0) + margine).ceil().min(cx1 as f64) as i64;
        for px in xs..xe {
            let u = ((px as f64 + 0.5 - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            let yc = a.1 + (b.1 - a.1) * u;
            let ys = (yc - reach).floor().max(cy0 as f64) as i64;
            let ye = (yc + reach).ceil().min(cy1 as f64) as i64;
            for py in ys..ye {
                disegna_px(px, py);
            }
        }
    } else {
        let reach = (margine as f32 * (len / dy.abs())) as f64;
        let ys = (a.1.min(b.1) - margine).floor().max(cy0 as f64) as i64;
        let ye = (a.1.max(b.1) + margine).ceil().min(cy1 as f64) as i64;
        for py in ys..ye {
            let u = ((py as f64 + 0.5 - a.1) / (b.1 - a.1)).clamp(0.0, 1.0);
            let xc = a.0 + (b.0 - a.0) * u;
            let xs = (xc - reach).floor().max(cx0 as f64) as i64;
            let xe = (xc + reach).ceil().min(cx1 as f64) as i64;
            for px in xs..xe {
                disegna_px(px, py);
            }
        }
    }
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
        grafico::spezzata(&mut pm, &[f((rx, y)), f((rx + rw, y))], colori.testo, 0.055, scala);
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
                let rr = 3.5f64.min(bw / 2.0).min(alt);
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
                let grad = grafico::gradiente_verticale((ry * scala) as f32, ((ry + rh) * scala) as f32, g.colore, 1.0, 0.68);
                pm.fill_path(&p, &grad, FillRule::Winding, Transform::identity(), None);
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
    grafico::spezzata(&mut pm, &[f((rx, ry + rh)), f((rx + rw, ry + rh))], colori.testo, 0.15, scala);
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
        let is_media = m.colore != colori.record;
        if let Some(p) = percorso(&[f((x, ry)), f((x, ry + rh))]) {
            // contorno discreto del colore della superficie così la linea stacca anche sulle barre chiare
            pm.stroke_path(&p, &grafico::pennello(colori.superficie, 0.85), &Stroke { width: 3.4 * scala as f32, ..Default::default() }, Transform::identity(), None);
            let st = Stroke {
                width: 1.7 * scala as f32,
                dash: if is_media { StrokeDash::new(vec![4.0 * scala as f32, 3.0 * scala as f32], 0.0) } else { None },
                ..Default::default()
            };
            pm.stroke_path(&p, &grafico::pennello(m.colore, 1.0), &st, Transform::identity(), None);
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
        std::hint::black_box(rgb_buffer(&pm));
        eprintln!("rgb_buffer 1875x900: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
    }

    /// La spezzata spessa copre il tratto, rispetta il ritaglio e tratteggia con `stile != 0`.
    #[test]
    fn spezzata_spessa_senza_buchi() {
        let mut pm = Pixmap::new(60, 40).unwrap();
        let bianco = Color::from_rgb_u8(255, 255, 255);
        spezzata_spessa(&mut pm, &[(5.0, 10.0), (25.0, 30.0), (45.0, 10.0)], bianco, 2.0, 0, (0, 0, 40, 40));
        let alfa = |x: u32, y: u32| pm.pixel(x, y).map_or(0, |p| p.alpha());
        for x in 6..25 {
            let y = 10 + (x - 5);
            assert!(alfa(x, y) > 200, "buco in ({x}, {y})");
        }
        // fuori dal ritaglio (x >= 40) nessun pixel
        assert!((0..40).all(|y| alfa(42, y) == 0));
        // tratteggiata: alcuni pixel sulla riga restano vuoti
        let mut pm = Pixmap::new(80, 20).unwrap();
        spezzata_spessa(&mut pm, &[(2.0, 10.0), (78.0, 10.0)], bianco, 2.0, 1, (0, 0, 80, 20));
        let pieni = (2..78).filter(|&x| pm.pixel(x, 10).is_some_and(|p| p.alpha() > 128)).count();
        assert!((35..65).contains(&pieni), "{pieni}");
    }

    #[test]
    fn etichetta_tendenza_resta_leggibile_se_ripida() {
        let colori = Colori::da(&crate::tema::Colori::da(&la_core::settings::Settings::default()));
        let testo = Testo { carattere: None, px: 12.67 };
        let fmt = |v: f64| format!("{:.2}", v / 1000.0);
        // due casi estremi: tempi che peggiorano molto (retta ripida verso l'alto, y < r.y)
        // e tempi che migliorano molto (retta ripida verso il basso, y > r.y + r.h)
        let sale: Vec<Val> = (0..40).map(|i| Val::time(10_000 + i * 2_500)).collect();
        let scende: Vec<Val> = (0..40).map(|i| Val::time(110_000 - i * 2_500)).collect();
        for vals in [sale, scende] {
            let s = Serie { nome: "s", vals: &vals, lines: &[], pb: &[], mostra: [true, false, false, false, false], stile: 0, media: Val::time(50_000) };
            // scala_y stretta attorno ai primi valori così la retta di tendenza esce nettamente
            let mut opz = Opzioni::grande(true, false, false);
            opz.scala_y = Some((20_000.0, 35_000.0));
            let d = disegna(&[s], vista_intera(vals.len()), 640.0, 320.0, 1.0, opz, &colori, &testo, Lang::It, &fmt);
            let r = d.mappa;
            let tend = d.scritte.iter().find(|sc| sc.testo.contains("ogni 100 solve")).expect("etichetta tendenza presente");
            assert!(tend.x >= r.x && tend.x + tend.w <= r.x + r.w + 0.5, "fuori in x: {tend:?} su {r:?}");
            assert!(tend.y >= r.y && tend.y + tend.h <= r.y + r.h + 0.5, "fuori in y: {tend:?} su {r:?}");
        }
    }

    impl Serie<'_> {
        fn clone_ref(&self) -> Serie<'_> {
            Serie { nome: self.nome, vals: self.vals, lines: self.lines, pb: self.pb, mostra: self.mostra, stile: self.stile, media: self.media }
        }
    }
}
