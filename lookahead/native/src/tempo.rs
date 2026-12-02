//! Il tempo grande, disegnato da sé come `TimerDisplay` dell'app Python (`ui/widgets.py`):
//! ogni carattere in una cella a larghezza fissa (le cifre non ballano mentre il timer
//! scorre), cifre a sette segmenti facoltative, tempo del timer accanto e alone sfocato del
//! colore dello stato (barra premuta, pronto, ispezione).
//!
//! È un'immagine e non un `Text` di Slint perché il carattere predefinito, "Segoe UI Variable
//! Display" a 600, è un carattere variabile: fontique (che Slint usa per i caratteri) trova il
//! file ma non le coordinate delle sue istanze con nome, e il tempo usciva più sottile e con la
//! grandezza ottica sbagliata. Qui il file si legge con skrifa alle coordinate giuste (spessore
//! scelto e grandezza ottica dell'istanza "Display") e si disegna con tiny-skia. Serve anche per
//! l'alone, che in Slint non si può fare.

use skrifa::instance::{Location, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider, Tag};
use slint::fontique_012::fontique;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, Transform};

/// Distanza (in pixel logici) a cui l'alone scende a 2/255 (`GLOW_RADIUS`).
const RAGGIO_ALONE: f32 = 80.0;
/// L'alone si sfoca a un quarto della risoluzione (`GLOW_SCALE`).
const SCALA_ALONE: f32 = 4.0;
/// Riferimento della larghezza: il tempo occupa almeno quanto "00.00" (`TimerDisplay.REF`).
const RIF: &str = "00.00";

/// Il carattere del tempo, alle coordinate scelte.
pub struct Carattere {
    blob: fontique::Blob<u8>,
    indice: u32,
    luogo: Location,
}

impl Carattere {
    /// Cerca la famiglia tra i caratteri del sistema (come Slint) e sceglie lo spessore; se è
    /// variabile, prende le altre coordinate dall'istanza con nome che corrisponde al nome
    /// chiesto ("Segoe UI Variable Display" → le istanze "Display ..." del file).
    pub fn trova(famiglia: &str, peso: f32) -> Option<Carattere> {
        let peso = peso_qt(peso);
        let mut raccolta = slint::fontique_012::shared_collection();
        let fam = raccolta.family_by_name(famiglia).or_else(|| raccolta.family_by_name("Segoe UI"))?;
        let info = fam.match_font(fontique::FontWidth::NORMAL, fontique::FontStyle::Normal, fontique::FontWeight::new(peso), true)?;
        let blob = info.load(None)?;
        let indice = info.index();
        let font = FontRef::from_index(blob.as_ref(), indice).ok()?;
        let luogo = coordinate(&font, famiglia, peso);
        Some(Carattere { blob, indice, luogo })
    }

    fn font(&self) -> FontRef<'_> {
        FontRef::from_index(self.blob.as_ref(), self.indice).expect("carattere già letto")
    }
}

/// Lo spessore che l'app Python otteneva davvero. Qt su Windows vede le famiglie come GDI:
/// "Segoe UI Variable Display" ha solo Regular (400) e Bold (700), e lo spessore chiesto va al
/// più vicino dei due. Il predefinito, 600, era quindi il Bold: verificato a fianco della
/// schermata Python (`docs/ui-attuale/01-timer.png`), mentre il vero 600 esce più sottile.
fn peso_qt(peso: f32) -> f32 {
    if peso >= 550.0 { 700.0 } else { 400.0 }
}

/// Coordinate del carattere variabile: lo spessore chiesto e, per gli altri assi (grandezza
/// ottica), i valori dell'istanza con nome più vicina tra quelle il cui nome completa quello
/// della famiglia chiesta.
fn coordinate(font: &FontRef, famiglia: &str, peso: f32) -> Location {
    let assi = font.axes();
    if assi.is_empty() {
        return Location::default();
    }
    let nome = |id: StringId| font.localized_strings(id).english_or_first().map(|s| s.to_string()).unwrap_or_default();
    let fam_file = [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]
        .into_iter()
        .map(nome)
        .find(|n| !n.is_empty())
        .unwrap_or_default();
    let resto = famiglia
        .strip_prefix(fam_file.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let wght = Tag::new(b"wght");
    let pos_wght = assi.iter().position(|a| a.tag() == wght);
    let istanza = if resto.is_empty() {
        None
    } else {
        font.named_instances()
            .iter()
            .filter(|i| nome(i.subfamily_name_id()).to_lowercase().split_whitespace().any(|p| p == resto))
            .min_by(|a, b| {
                let d = |i: &skrifa::NamedInstance| pos_wght.and_then(|k| i.user_coords().nth(k)).map_or(0.0, |w| (w - peso).abs());
                d(a).total_cmp(&d(b))
            })
    };
    let impostazioni: Vec<(Tag, f32)> = assi
        .iter()
        .enumerate()
        .map(|(k, asse)| {
            let v = if asse.tag() == wght {
                peso
            } else {
                istanza.as_ref().and_then(|i| i.user_coords().nth(k)).unwrap_or(asse.default_value())
            };
            (asse.tag(), v)
        })
        .collect();
    assi.location(impostazioni)
}

/// Cosa disegnare.
pub struct Richiesta<'a> {
    pub testo: &'a str,
    pub colore: slint::Color,
    /// Tempo del timer accanto (vuoto: niente).
    pub grezzo: &'a str,
    pub colore_grezzo: slint::Color,
    /// Alone del colore indicato (`None`: niente alone).
    pub alone: Option<slint::Color>,
    pub sette: bool,
    /// Grandezza del carattere in pixel logici e scala dello schermo.
    pub px: f32,
    pub dpr: f32,
}

/// Un disegno pronto: l'immagine (premoltiplicata) e, in pixel logici, dove stanno l'inizio
/// della casella del tempo e la sua riga di mezzo, e quanto è grande.
pub struct Disegno {
    pub immagine: SharedPixelBuffer<Rgba8Pixel>,
    pub ax: f32,
    pub ay: f32,
    pub largo: f32,
    pub alto: f32,
}

/// Larghezze per pixel di carattere, per la disposizione: il testo, "00.00" e il tempo del
/// timer (già al 30%, senza lo spazio prima).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Misure {
    pub testo: f32,
    pub rif: f32,
    pub grezzo: f32,
}

/// Il display a sette segmenti vale per tempi, ispezione e DNF; una parola come "solve" usa il
/// carattere (con i segmenti la V si leggerebbe come una U).
fn a_segmenti(testo: &str, sette: bool) -> bool {
    sette && !testo.chars().any(|c| c.is_alphabetic() && !"DNF".contains(c.to_ascii_uppercase()))
}

impl Carattere {
    fn avanzamento(&self, font: &FontRef, c: char, px: f32) -> f32 {
        let gid = font.charmap().map(c).unwrap_or_default();
        font.glyph_metrics(Size::new(px), &self.luogo).advance_width(gid).unwrap_or(px * 0.5)
    }

    fn larghezza(&self, testo: &str, px: f32) -> f32 {
        let font = self.font();
        testo.chars().map(|c| self.avanzamento(&font, c, px)).sum()
    }

    /// Larghezza di un testo a `px` pixel (`QFontMetricsF.horizontalAdvance`), per impaginare i
    /// grafici prima di sapere dove Slint scriverà.
    pub fn misura(&self, testo: &str, px: f32) -> f32 {
        self.larghezza(testo, px)
    }

    /// Aggiunge al percorso una riga di testo a `px` pixel con l'inizio in (x, linea di base),
    /// lettera dopo lettera (senza crenatura): il foglio della gara.
    pub fn scrivi(&self, pb: &mut PathBuilder, testo: &str, px: f32, x: f32, base: f32) {
        let font = self.font();
        let mut x = x;
        for c in testo.chars() {
            self.glifo(&font, pb, c, px, x, base);
            x += self.avanzamento(&font, c, px);
        }
    }

    /// Altezza di una riga a `px` pixel (`QFontMetricsF.height`: ascendente più discendente).
    pub fn altezza(&self, px: f32) -> f32 {
        let m = self.font().metrics(Size::new(px), &self.luogo);
        (m.ascent - m.descent).max(px)
    }

    /// Larghezza di ogni cella (`_cells`).
    fn celle(&self, testo: &str, px: f32, sette: bool) -> Vec<f32> {
        if a_segmenti(testo, sette) {
            let hh = px * 0.72;
            return testo.chars().map(|c| if ".,:".contains(c) { hh * 0.22 } else { hh * 0.52 * 1.18 }).collect();
        }
        let font = self.font();
        let cifra = ('0'..='9').map(|c| self.avanzamento(&font, c, px)).fold(0.0f32, f32::max);
        testo
            .chars()
            .map(|c| {
                if c.is_ascii_digit() {
                    cifra
                } else if ".,:".contains(c) {
                    self.avanzamento(&font, c, px) * 1.05
                } else {
                    self.avanzamento(&font, c, px)
                }
            })
            .collect()
    }

    pub fn misure(&self, testo: &str, grezzo: &str, sette: bool) -> Misure {
        let k = 100.0;
        Misure {
            testo: self.celle(testo, k, sette).iter().sum::<f32>() / k,
            rif: self.celle(RIF, k, sette).iter().sum::<f32>() / k,
            grezzo: if grezzo.is_empty() { 0.0 } else { self.larghezza(grezzo, k * 0.30) / k },
        }
    }

    fn altezza_maiuscole(&self, font: &FontRef, px: f32) -> f32 {
        font.metrics(Size::new(px), &self.luogo).cap_height.filter(|c| *c > 0.0).unwrap_or(px * 0.7)
    }

    /// Aggiunge al percorso il glifo di `c` con l'origine in (x, linea di base).
    fn glifo(&self, font: &FontRef, pb: &mut PathBuilder, c: char, px: f32, x: f32, base: f32) {
        let Some(gid) = font.charmap().map(c) else { return };
        let Some(glifo) = font.outline_glyphs().get(gid) else { return };
        let mut penna = Penna { pb, x, y: base };
        let _ = glifo.draw(DrawSettings::unhinted(Size::new(px), &self.luogo), &mut penna);
    }

    /// Disegna il tempo (`_paint_content` e `_glow_layer`).
    pub fn disegna(&self, r: &Richiesta) -> Option<Disegno> {
        let p = (r.px * r.dpr).max(4.0);
        let font = self.font();
        let sette = a_segmenti(r.testo, r.sette);
        let celle = self.celle(r.testo, p, r.sette);
        let somma: f32 = celle.iter().sum();
        let larga = somma.max(self.celle(RIF, p, r.sette).iter().sum());
        let pg = p * 0.30;
        let lg = if r.grezzo.is_empty() { 0.0 } else { self.larghezza(r.grezzo, pg) };
        let pad = if r.alone.is_some() { RAGGIO_ALONE * r.dpr } else { (p * 0.08 + 2.0 * r.dpr).ceil() };
        let x0 = pad + (larga - somma) / 2.0;
        let destra = if r.grezzo.is_empty() { pad + larga } else { (x0 + somma + p * 0.2 + lg).max(pad + larga) };
        let w = (destra + pad).ceil().max(1.0) as u32;
        let h = (p + 2.0 * pad).ceil().max(1.0) as u32;
        let cy = pad + p * 0.5;

        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
        let mut pm = PixmapMut::from_bytes(buf.make_mut_bytes(), w, h)?;
        let mut pennello = Paint { anti_alias: true, ..Paint::default() };
        let base = if sette {
            let hh = p * 0.72;
            let y = cy - hh / 2.0;
            let mut acceso = PathBuilder::new();
            let mut spento = PathBuilder::new();
            let mut x = x0;
            for (c, cw) in r.testo.chars().zip(&celle) {
                segmenti(&mut acceso, &mut spento, c, x, y, *cw, hh);
                x += cw;
            }
            if let Some(path) = spento.finish() {
                pennello.set_color(colore(r.colore, 0.07));
                pm.fill_path(&path, &pennello, FillRule::Winding, Transform::identity(), None);
            }
            if let Some(path) = acceso.finish() {
                pennello.set_color(colore(r.colore, 1.0));
                pm.fill_path(&path, &pennello, FillRule::Winding, Transform::identity(), None);
            }
            y + hh
        } else {
            let base = cy + self.altezza_maiuscole(&font, p) / 2.0;
            let mut pb = PathBuilder::new();
            let mut x = x0;
            for (c, cw) in r.testo.chars().zip(&celle) {
                let aw = self.avanzamento(&font, c, p);
                self.glifo(&font, &mut pb, c, p, x + (cw - aw) / 2.0, base);
                x += cw;
            }
            if let Some(path) = pb.finish() {
                pennello.set_color(colore(r.colore, 1.0));
                pm.fill_path(&path, &pennello, FillRule::Winding, Transform::identity(), None);
            }
            base
        };
        if !r.grezzo.is_empty() {
            let mut pb = PathBuilder::new();
            let mut x = x0 + somma + p * 0.2;
            for c in r.grezzo.chars() {
                self.glifo(&font, &mut pb, c, pg, x, base);
                x += self.avanzamento(&font, c, pg);
            }
            if let Some(path) = pb.finish() {
                pennello.set_color(colore(r.colore_grezzo, 1.0));
                pm.fill_path(&path, &pennello, FillRule::Winding, Transform::identity(), None);
            }
        }
        if let Some(c) = r.alone {
            alone(pm.data_mut(), w as usize, h as usize, (SCALA_ALONE * r.dpr).round().max(1.0) as usize, c);
        }
        // l'ancora è l'inizio del testo, non della casella larga quanto "00.00": la finestra
        // centra il testo, quindi un tempo più corto (1.58) non scivola a destra di mezza cifra
        Some(Disegno { immagine: buf, ax: x0 / r.dpr, ay: cy / r.dpr, largo: w as f32 / r.dpr, alto: h as f32 / r.dpr })
    }
}

fn colore(c: slint::Color, alfa: f32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c.red(), c.green(), c.blue(), ((c.alpha() as f32) * alfa).round().clamp(0.0, 255.0) as u8)
}

struct Penna<'a> {
    pb: &'a mut PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Penna<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(self.x + x, self.y - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(self.x + x, self.y - y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.pb.quad_to(self.x + cx0, self.y - cy0, self.x + x, self.y - y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.pb.cubic_to(self.x + cx0, self.y - cy0, self.x + cx1, self.y - cy1, self.x + x, self.y - y);
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

/// Segmenti accesi per carattere (`_SEG`).
fn accesi(c: char) -> &'static str {
    match c.to_ascii_uppercase() {
        '0' => "abcdef",
        '1' => "bc",
        '2' => "abged",
        '3' => "abgcd",
        '4' => "fgbc",
        '5' => "afgcd",
        '6' => "afgedc",
        '7' => "abc",
        '8' => "abcdefg",
        '9' => "abcdfg",
        '-' => "g",
        'D' => "bcdeg",
        'N' => "ceg",
        'F' => "aefg",
        'S' => "afgcd",
        'P' => "abefg",
        _ => "",
    }
}

/// Un carattere a sette segmenti nella sua cella (`_paint_seven` e `_digit`).
fn segmenti(acceso: &mut PathBuilder, spento: &mut PathBuilder, c: char, x: f32, y: f32, cw: f32, hh: f32) {
    let dw = hh * 0.52;
    let th = hh * 0.11;
    let tondo = |pb: &mut PathBuilder, cx: f32, cy: f32| {
        if let Some(r) = tiny_skia::Rect::from_xywh(cx - th * 0.6, cy - th * 0.6, th * 1.2, th * 1.2) {
            pb.push_oval(r);
        }
    };
    match c {
        '.' | ',' => tondo(acceso, x + cw / 2.0, y + hh - th * 0.6),
        ':' => {
            tondo(acceso, x + cw / 2.0, y + hh * 0.3);
            tondo(acceso, x + cw / 2.0, y + hh * 0.7);
        }
        '+' => {
            let (cx, cy, l) = (x + cw / 2.0, y + hh / 2.0, dw * 0.3);
            for r in [
                tiny_skia::Rect::from_ltrb(cx - l - th / 2.0, cy - th / 2.0, cx + l + th / 2.0, cy + th / 2.0),
                tiny_skia::Rect::from_ltrb(cx - th / 2.0, cy - l - th / 2.0, cx + th / 2.0, cy + l + th / 2.0),
            ]
            .into_iter()
            .flatten()
            {
                acceso.push_rect(r);
            }
        }
        _ => {
            let (x, w, h, t) = (x + (cw - dw) / 2.0, dw, hh, th);
            let sk = w * 0.08;
            let (l, r) = (x + t / 2.0, x + w - t / 2.0);
            let (top, mid, bot) = (y + t / 2.0, y + h / 2.0, y + h - t / 2.0);
            let k = |yy: f32| sk * (1.0 - (yy - y) / h);
            let on = accesi(c);
            let segs = [
                ('a', l + k(top), top, r + k(top), top),
                ('b', r + k(top), top, r + k(mid), mid),
                ('c', r + k(mid), mid, r + k(bot), bot),
                ('d', l + k(bot), bot, r + k(bot), bot),
                ('e', l + k(mid), mid, l + k(bot), bot),
                ('f', l + k(top), top, l + k(mid), mid),
                ('g', l + k(mid), mid, r + k(mid), mid),
            ];
            for (nome, x0, y0, x1, y1) in segs {
                let pb = if on.contains(nome) { &mut *acceso } else { &mut *spento };
                if (y1 - y0).abs() < 1e-6 {
                    pb.move_to(x0 + t / 2.0, y0);
                    pb.line_to(x0 + t, y0 - t / 2.0);
                    pb.line_to(x1 - t, y1 - t / 2.0);
                    pb.line_to(x1 - t / 2.0, y1);
                    pb.line_to(x1 - t, y1 + t / 2.0);
                    pb.line_to(x0 + t, y0 + t / 2.0);
                } else {
                    pb.move_to(x0, y0 + t / 2.0);
                    pb.line_to(x0 + t / 2.0, y0 + t);
                    pb.line_to(x1 + t / 2.0, y1 - t);
                    pb.line_to(x1, y1 - t / 2.0);
                    pb.line_to(x1 - t / 2.0, y1 - t);
                    pb.line_to(x0 - t / 2.0, y0 + t);
                }
                pb.close();
            }
        }
    }
}

/// Sfocatura esponenziale come `exp_blur` (e `qt_blurImage`): il filtro a un polo avanti e
/// indietro, prima sulle righe e poi sulle colonne. `raggio` è la distanza a cui un punto
/// pieno scende a 2/255.
fn sfoca(v: &mut [f32], w: usize, h: usize, raggio: f32) {
    let a = 1.0 - (2.0f32 / 255.0).powf(1.0 / raggio.max(1e-5));
    for riga in v.chunks_mut(w) {
        let mut z = 0.0;
        for x in riga.iter_mut() {
            z += a * (*x - z);
            *x = z;
        }
        for x in riga.iter_mut().rev().skip(1) {
            z += a * (*x - z);
            *x = z;
        }
    }
    let mut z = vec![0.0f32; w];
    for y in 0..h {
        for (x, zz) in z.iter_mut().enumerate() {
            *zz += a * (v[y * w + x] - *zz);
            v[y * w + x] = *zz;
        }
    }
    for y in (0..h.saturating_sub(1)).rev() {
        for (x, zz) in z.iter_mut().enumerate() {
            *zz += a * (v[y * w + x] - *zz);
            v[y * w + x] = *zz;
        }
    }
}

/// Mette sotto il disegno (RGBA premoltiplicato) l'alone del colore `c`: la trasparenza del
/// disegno ridotta di `k` volte, sfocata e riportata alla misura piena.
fn alone(dati: &mut [u8], w: usize, h: usize, k: usize, c: slint::Color) {
    let (sw, sh) = (w.div_ceil(k), h.div_ceil(k));
    let mut piccolo = vec![0.0f32; sw * sh];
    for y in 0..h {
        let riga = &dati[y * w * 4..(y + 1) * w * 4];
        let dest = &mut piccolo[(y / k) * sw..(y / k + 1) * sw];
        for x in 0..w {
            dest[x / k] += riga[x * 4 + 3] as f32;
        }
    }
    let norma = 1.0 / (255.0 * (k * k) as f32);
    piccolo.iter_mut().for_each(|v| *v *= norma);
    sfoca(&mut piccolo, sw, sh, RAGGIO_ALONE / SCALA_ALONE);
    let forza = c.alpha() as f32 / 255.0;
    piccolo.iter_mut().for_each(|v| *v = (*v * forza).clamp(0.0, 1.0));
    // Ingrandimento bilineare separabile: prima le colonne di ogni riga piccola, poi tra due
    // righe. Pesi e indici delle colonne si calcolano una volta sola.
    let kf = k as f32;
    let posto = |i: usize, n: usize| -> (usize, usize, f32) {
        let s = ((i as f32 + 0.5) / kf - 0.5).clamp(0.0, (n - 1) as f32);
        let i0 = s as usize;
        (i0, (i0 + 1).min(n - 1), s - i0 as f32)
    };
    let colonne: Vec<(usize, usize, f32)> = (0..w).map(|x| posto(x, sw)).collect();
    let mut larghe = vec![0.0f32; sh * w];
    for (sy, riga) in larghe.chunks_mut(w).enumerate() {
        let sorgente = &piccolo[sy * sw..(sy + 1) * sw];
        for (v, &(x0, x1, f)) in riga.iter_mut().zip(&colonne) {
            *v = sorgente[x0] + (sorgente[x1] - sorgente[x0]) * f;
        }
    }
    // Colore premoltiplicato in 0..=255 con 8 bit di frazione: g in 0..=256.
    let (cr, cg, cb) = (c.red() as u32, c.green() as u32, c.blue() as u32);
    for y in 0..h {
        let (y0, y1, fy) = posto(y, sh);
        let (a, b) = (&larghe[y0 * w..(y0 + 1) * w], &larghe[y1 * w..(y1 + 1) * w]);
        let riga = &mut dati[y * w * 4..(y + 1) * w * 4];
        for ((px, &va), &vb) in riga.chunks_exact_mut(4).zip(a).zip(b) {
            let ga = va + (vb - va) * fy;
            if ga <= 0.002 || px[3] == 255 {
                continue;
            }
            // g = ga * (1 - alfa del disegno), in 256esimi.
            let g = (ga * (255 - px[3] as u32) as f32 * (256.0 / 255.0) + 0.5) as u32;
            px[0] = (px[0] as u32 + ((cr * g + 128) >> 8)).min(255) as u8;
            px[1] = (px[1] as u32 + ((cg * g + 128) >> 8)).min(255) as u8;
            px[2] = (px[2] as u32 + ((cb * g + 128) >> 8)).min(255) as u8;
            px[3] = (px[3] as u32 + ((255 * g + 128) >> 8)).min(255) as u8;
        }
    }
}

/// Il carattere dal file (senza Slint), per le prove.
#[cfg(test)]
pub(crate) fn da_file(percorso: &str, famiglia: &str, peso: f32) -> Option<Carattere> {
    let dati = std::fs::read(percorso).ok()?;
    let blob = fontique::Blob::new(std::sync::Arc::new(dati));
    let font = FontRef::from_index(blob.as_ref(), 0).ok()?;
    let luogo = coordinate(&font, famiglia, peso_qt(peso));
    Some(Carattere { blob, indice: 0, luogo })
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn la_sfocatura_si_allarga_e_resta_simmetrica() {
        let (w, h) = (21, 21);
        let mut v = vec![0.0f32; w * h];
        v[10 * w + 10] = 1.0;
        sfoca(&mut v, w, h, 5.0);
        assert!(v[10 * w + 10] > v[10 * w + 13]);
        assert!(v[10 * w + 13] > 0.0);
        assert!((v[10 * w + 7] - v[10 * w + 13]).abs() < v[10 * w + 13] * 0.5);
    }

    /// Quanto costa un disegno durante la solve (senza alone) e con l'alone (barra premuta):
    /// `cargo test --release -p lookahead-native costo -- --nocapture`.
    #[test]
    fn costo_del_disegno() {
        let Some(car) = da_file("C:/Windows/Fonts/SegUIVar.ttf", "Segoe UI Variable Display", 600.0) else { return };
        let bianco = slint::Color::from_rgb_u8(240, 240, 240);
        for (alone, px) in [(None, 400.0), (Some(slint::Color::from_argb_u8(140, 60, 220, 150)), 250.0)] {
            let r = Richiesta { testo: "12.34", colore: bianco, grezzo: "", colore_grezzo: bianco, alone, sette: false, px, dpr: 1.25 };
            let inizio = std::time::Instant::now();
            let n = 50;
            for _ in 0..n {
                let d = car.disegna(&r).unwrap();
                assert!(d.largo > 0.0);
            }
            eprintln!("disegno a {px} px, alone {}: {:.2} ms", alone.is_some(), inizio.elapsed().as_secs_f64() * 1000.0 / n as f64);
        }
    }

    #[test]
    fn sette_segmenti_solo_per_tempi() {
        assert!(a_segmenti("12.34", true));
        assert!(a_segmenti("DNF", true));
        assert!(!a_segmenti("solve", true));
        assert!(!a_segmenti("12.34", false));
        assert_eq!(accesi('8'), "abcdefg");
    }
}
