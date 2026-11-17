//! Anteprima del puzzle accanto al tempo: il porting di `ui/puzzle_view.py` (e di
//! `paint_sq1_3d` / `paint_sq1_2d` / `paint_clock` di `ui/puzzle_draw.py`), disegnata con
//! tiny-skia in un'immagine che Slint mostra. Forme e stati vengono da `la_app::preview`.
//!
//! Vista 3D ruotabile (trackball senza limiti, rotazione automatica attorno all'asse U-D, frecce
//! che portano davanti la faccia successiva con un giro sine out) o net 2D; il Clock è solo 2D.

use std::time::{Duration, Instant};

use la_app::preview::{self, Model, Piece3, Preview, Shape};
use la_puzzles::Puzzle;
use tiny_skia::{
    Color, FillRule, GradientStop, LineJoin, Paint, PathBuilder, Pixmap, Point, RadialGradient, SpreadMode, Stroke,
    Transform,
};

type P2 = [f64; 2];
type P3 = [f64; 3];
type M3 = [[f64; 3]; 3];

const DRAG_DEG_PER_PX: f64 = 0.6;
// ombreggiatura del 3D: luce dall'alto a sinistra, davanti; le facce di sbieco scuriscono appena
const LIGHT: P3 = [-0.38, 0.62, 0.69];
const SHADE_MIN: f64 = 0.76;

// -- vettori e matrici -----------------------------------------------------------------------------

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: P3) -> P3 {
    let n = dot(a, a).sqrt();
    if n == 0.0 { a } else { [a[0] / n, a[1] / n, a[2] / n] }
}

fn neg(a: P3) -> P3 {
    [-a[0], -a[1], -a[2]]
}

fn centroid(points: &[P3]) -> P3 {
    let n = points.len().max(1) as f64;
    let mut c = [0.0; 3];
    for p in points {
        for i in 0..3 {
            c[i] += p[i] / n;
        }
    }
    c
}

fn mul(a: &M3, b: &M3) -> M3 {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

fn apply(m: &M3, v: P3) -> P3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn transpose(m: &M3) -> M3 {
    [[m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]]]
}

fn rot_x(deg: f64) -> M3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn rot_y(deg: f64) -> M3 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

/// Orientamento dato da rotazione orizzontale e inclinazione (vista iniziale).
fn view_matrix(view: [f64; 2]) -> M3 {
    mul(&rot_x(view[1]), &rot_y(view[0]))
}

/// Rotazione di `deg` gradi attorno a un asse unitario (formula di Rodrigues).
fn rot_axis(axis: P3, deg: f64) -> M3 {
    let [x, y, z] = axis;
    let (s, c) = deg.to_radians().sin_cos();
    let k = 1.0 - c;
    [
        [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
        [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
        [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
    ]
}

/// Asse e angolo (gradi) della rotazione `m`.
fn axis_angle(m: &M3) -> (P3, f64) {
    let angle = ((m[0][0] + m[1][1] + m[2][2] - 1.0) / 2.0).clamp(-1.0, 1.0).acos();
    if angle < 1e-9 {
        return ([0.0, 1.0, 0.0], 0.0);
    }
    let axis = if std::f64::consts::PI - angle < 1e-6 {
        // mezzo giro: l'asse è la colonna più lunga di (m + I) / 2
        let cols: Vec<P3> = (0..3)
            .map(|j| [(m[0][j] + if j == 0 { 1.0 } else { 0.0 }) / 2.0, (m[1][j] + if j == 1 { 1.0 } else { 0.0 }) / 2.0, (m[2][j] + if j == 2 { 1.0 } else { 0.0 }) / 2.0])
            .collect();
        cols.into_iter().fold([0.0; 3], |a, b| if dot(b, b) > dot(a, a) { b } else { a })
    } else {
        [m[2][1] - m[1][2], m[0][2] - m[2][0], m[1][0] - m[0][1]]
    };
    (unit(axis), angle.to_degrees())
}

/// Riporta la matrice a una rotazione pura: sommando tante piccole rotazioni si deformerebbe.
fn orthonormal(m: &M3) -> M3 {
    let x = unit(m[0]);
    let d = dot(m[1], x);
    let y = unit([m[1][0] - x[0] * d, m[1][1] - x[1] * d, m[1][2] - x[2] * d]);
    [x, y, cross(x, y)]
}

fn ease_out_sine(t: f64) -> f64 {
    (t.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin()
}

fn face_shade(normal: P3) -> f64 {
    let facing = normal[2].max(0.0);
    let lit = dot(normal, unit(LIGHT)).max(0.0);
    SHADE_MIN + (1.0 - SHADE_MIN) * (0.45 * facing + 0.55 * lit).powf(0.8)
}

// -- colori ----------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(s: &str) -> Rgb {
        let h = s.trim().trim_start_matches('#');
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_owned() };
        let n = u32::from_str_radix(h.get(0..6).unwrap_or("888888"), 16).unwrap_or(0x888888);
        Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
    }

    fn shaded(self, k: f64) -> Rgb {
        let c = |v: u8| (v as f64 * k).round().clamp(0.0, 255.0) as u8;
        Rgb(c(self.0), c(self.1), c(self.2))
    }

    fn paint(self) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8(self.0, self.1, self.2, 255);
        p.anti_alias = true;
        p
    }
}

/// Il colore di una figura già pronta: `fN` faccia, `dN` faccia più scura (`darker(160)`),
/// `body` / vuoto il corpo, oppure un colore fisso.
fn fill_color(fill: &str, faces: &[Rgb], body: Rgb) -> Rgb {
    if fill.is_empty() || fill == "body" {
        return body;
    }
    if fill.starts_with('#') {
        return Rgb::hex(fill);
    }
    let face = fill.get(1..).and_then(|n| n.parse::<usize>().ok()).and_then(|i| faces.get(i).copied()).unwrap_or(Rgb(0x88, 0x88, 0x88));
    if fill.starts_with('d') { face.shaded(1.0 / 1.6) } else { face }
}

// -- forma: normali, centri, facce per le frecce ---------------------------------------------------

struct Solido {
    raggio: f64,
    normali: Vec<P3>,
    centri: Vec<P3>,
}

fn solido(model: &Model) -> Solido {
    let raggio = model.faces3.iter().flatten().map(|p| dot(*p, *p).sqrt()).fold(0.0, f64::max);
    let centri: Vec<P3> = model.faces3.iter().map(|f| centroid(f)).collect();
    let normali = model
        .faces3
        .iter()
        .zip(&centri)
        .map(|(poly, c)| {
            let n = unit(cross(sub(poly[1], poly[0]), sub(poly[2], poly[0])));
            if dot(n, *c) > 0.0 { n } else { neg(n) }
        })
        .collect();
    Solido { raggio, normali, centri }
}

/// Per ogni faccia la normale e le direzioni "in su" che la tengono dritta (`face_frames`).
fn face_frames(model: &Model) -> Vec<(P3, Vec<P3>)> {
    model
        .faces3
        .iter()
        .map(|poly| {
            let center = centroid(poly);
            let mut n = unit(cross(sub(poly[1], poly[0]), sub(poly[2], poly[0])));
            if dot(n, center) < 0.0 {
                n = neg(n);
            }
            let mut ups = Vec::new();
            for i in 0..poly.len() {
                let next = poly[(i + 1) % poly.len()];
                let mid = sub([(poly[i][0] + next[0]) / 2.0, (poly[i][1] + next[1]) / 2.0, (poly[i][2] + next[2]) / 2.0], center);
                for u in [mid, neg(mid)] {
                    let a = dot(u, n);
                    ups.push(unit([u[0] - a * n[0], u[1] - a * n[1], u[2] - a * n[2]]));
                }
            }
            (n, ups)
        })
        .collect()
}

/// L'orientamento con la faccia successiva nella direzione della freccia davanti e dritta.
fn facing_target(frames: &[(P3, Vec<P3>)], r: &M3, direction: &str) -> Option<M3> {
    let side: P3 = match direction {
        "right" => [1.0, 0.0, 0.0],
        "left" => [-1.0, 0.0, 0.0],
        "up" => [0.0, 1.0, 0.0],
        "down" => [0.0, -1.0, 0.0],
        _ => return None,
    };
    let mut best: Option<(f64, &(P3, Vec<P3>))> = None;
    for frame in frames {
        let seen = apply(r, frame.0);
        if seen[2] > 0.9999 {
            continue; // è già davanti: si passa alla successiva
        }
        let along = dot(seen, side);
        if along <= 0.05 {
            continue;
        }
        // la faccia più spostata da quella parte, preferendo quelle già visibili
        let score = along + 0.5 * seen[2];
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, frame));
        }
    }
    let (_, (n, ups)) = best?;
    // tra le posizioni "dritte" quella più vicina all'orientamento attuale (giro più corto)
    ups.iter()
        .map(|&up| [cross(up, *n), up, *n])
        .max_by(|a, b| {
            let tr = |t: &M3| (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| t[i][j] * r[i][j]).sum::<f64>();
            tr(a).total_cmp(&tr(b))
        })
}

// -- anteprima -------------------------------------------------------------------------------------

struct Giro {
    inizio: Instant,
    durata: Duration,
    da: M3,
    asse: P3,
    gradi: f64,
    a: M3,
}

pub struct Anteprima {
    kind: Option<Puzzle>,
    model: Option<Model>,
    solido: Option<Solido>,
    frames: Vec<(P3, Vec<P3>)>,
    stato: Option<Preview>,
    facce: Vec<Rgb>,
    corpo: Rgb,
    /// Orientamento della vista 3D: una matrice, così il trascinamento non ha limiti.
    pub rotazione: M3,
    pub piatto: bool,
    /// Opacità dell'ombra: 110 sugli sfondi scuri, 45 sui chiari.
    pub ombra: u8,
    giro: Option<Giro>,
    /// Fino a quando la vista non gira da sola (dopo una freccia).
    ferma_fino: Option<Instant>,
}

impl Default for Anteprima {
    fn default() -> Self {
        Anteprima {
            kind: None,
            model: None,
            solido: None,
            frames: Vec::new(),
            stato: None,
            facce: Vec::new(),
            corpo: Rgb(0x11, 0x11, 0x11),
            rotazione: view_matrix([-35.0, 28.0]),
            piatto: false,
            ombra: 110,
            giro: None,
            ferma_fino: None,
        }
    }
}

impl Anteprima {
    /// Il puzzle (nome del modello: `cube3`, `sq1`...): vista iniziale e forma nuove.
    pub fn puzzle(&mut self, nome: &str) {
        let kind = Puzzle::from_name(nome);
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        self.model = kind.and_then(preview::model);
        self.solido = self.model.as_ref().map(solido);
        // Square-1: in forma di cubo le frecce si comportano come con il cubo
        self.frames = match kind {
            Some(Puzzle::Sq1) => preview::model(Puzzle::Cube3).map(|m| face_frames(&m)).unwrap_or_default(),
            _ => self.model.as_ref().map(face_frames).unwrap_or_default(),
        };
        self.giro = None;
        self.rotazione = view_matrix(kind.map_or([-35.0, 28.0], preview::default_view));
        self.stato = None;
    }

    pub fn scramble(&mut self, scramble: &str) {
        self.stato = self.kind.map(|k| preview::preview(k, scramble));
    }

    pub fn colori(&mut self, facce: Vec<Rgb>, corpo: Rgb) {
        self.facce = facce;
        self.corpo = corpo;
    }

    pub fn ha_3d(&self) -> bool {
        self.kind.is_some_and(|k| k != Puzzle::Clock)
    }

    pub fn in_3d(&self) -> bool {
        !self.piatto && self.ha_3d()
    }

    /// Rotazione automatica: `secondi` trascorsi a `velocita` gradi al secondo. Falso se ferma.
    pub fn gira(&mut self, secondi: f64, velocita: f64) -> bool {
        if self.giro.is_some() || self.ferma_fino.is_some_and(|t| Instant::now() < t) || !self.in_3d() {
            return false;
        }
        // attorno all'asse U-D del puzzle: la faccia sopra resta in vista
        self.rotazione = orthonormal(&mul(&self.rotazione, &rot_y(secondi * velocita)));
        true
    }

    /// Trackball: il puzzle segue il mouse attorno agli assi dello schermo.
    pub fn trascina(&mut self, dx: f64, dy: f64) {
        self.fine_giro();
        let step = mul(&rot_x(dy * DRAG_DEG_PER_PX), &rot_y(dx * DRAG_DEG_PER_PX));
        self.rotazione = orthonormal(&mul(&step, &self.rotazione));
    }

    /// Vista iniziale; con `durata` ci arriva con il giro morbido delle frecce.
    pub fn vista_iniziale(&mut self, durata: Option<Duration>) {
        self.fine_giro();
        self.ferma_fino = None;
        let target = view_matrix(self.kind.map_or([-35.0, 28.0], preview::default_view));
        match durata {
            Some(d) if self.in_3d() => self.anima_verso(target, d),
            _ => self.rotazione = target,
        }
    }

    /// Freccia: la faccia successiva da quella parte, davanti e dritta. Falso se non serve.
    pub fn freccia(&mut self, direzione: &str, durata: Duration, pausa: Duration) -> bool {
        if !self.in_3d() || self.frames.is_empty() {
            return false;
        }
        self.fine_giro();
        let Some(target) = facing_target(&self.frames, &self.rotazione, direzione) else { return false };
        self.anima_verso(target, durata);
        self.ferma_fino = Some(Instant::now() + durata + pausa);
        true
    }

    fn anima_verso(&mut self, target: M3, durata: Duration) {
        let (asse, gradi) = axis_angle(&mul(&target, &transpose(&self.rotazione)));
        if durata.is_zero() || gradi < 1e-6 {
            self.rotazione = target;
            return;
        }
        self.giro = Some(Giro { inizio: Instant::now(), durata, da: self.rotazione, asse, gradi, a: target });
    }

    /// Porta avanti il giro in corso; vero se c'è ancora da animare.
    pub fn passo_giro(&mut self) -> bool {
        let Some(g) = &self.giro else { return false };
        let t = g.inizio.elapsed().as_secs_f64() / g.durata.as_secs_f64();
        if t >= 1.0 {
            self.fine_giro();
            return false;
        }
        self.rotazione = mul(&rot_axis(g.asse, g.gradi * ease_out_sine(t)), &g.da);
        true
    }

    pub fn fine_giro(&mut self) {
        if let Some(g) = self.giro.take() {
            self.rotazione = g.a; // esatta: nessun errore di arrotondamento
        }
    }

    pub fn in_giro(&self) -> bool {
        self.giro.is_some()
    }

    // -- disegno -----------------------------------------------------------------------------------

    /// L'anteprima in un riquadro `w` × `h` (pixel logici) a scala `dpr`.
    pub fn disegna(&self, w: f64, h: f64, dpr: f64) -> Option<Pixmap> {
        let stato = self.stato.as_ref()?;
        if self.facce.is_empty() || w < 2.0 || h < 2.0 {
            return None;
        }
        let mut pm = Pixmap::new((w * dpr).round().max(1.0) as u32, (h * dpr).round().max(1.0) as u32)?;
        let mut tela = Tela { pm: &mut pm, t: Transform::from_scale(dpr as f32, dpr as f32) };
        match stato {
            Preview::Stickers { colors } => {
                let model = self.model.as_ref()?;
                if colors.len() != model.stickers.len() {
                    return None;
                }
                if self.in_3d() {
                    self.disegna_3d(&mut tela, w, h, model, colors);
                } else {
                    self.disegna_2d(&mut tela, w, h, model, colors);
                }
            }
            Preview::Shapes { width, height, shapes, pieces } => {
                if self.in_3d() && !pieces.is_empty() {
                    self.disegna_sq1(&mut tela, w, h, pieces);
                } else {
                    self.disegna_figure(&mut tela, w, h, *width, *height, shapes);
                }
            }
        }
        Some(pm)
    }

    fn colore(&self, f: u8) -> Rgb {
        self.facce.get(f as usize).copied().unwrap_or(Rgb(0x88, 0x88, 0x88))
    }

    fn disegna_2d(&self, tela: &mut Tela, w: f64, h: f64, model: &Model, colors: &[u8]) {
        let points = model.faces2.iter().flatten();
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in points {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            y0 = y0.min(p[1]);
            y1 = y1.max(p[1]);
        }
        let margin = 4.0;
        let scale = ((w - 2.0 * margin) / (x1 - x0)).min((h - 2.0 * margin) / (y1 - y0));
        let ox = (w - (x1 - x0) * scale) / 2.0 - x0 * scale;
        let oy = (h - (y1 - y0) * scale) / 2.0 - y0 * scale;
        let pyra = self.kind == Some(Puzzle::Pyraminx);
        let map = |pts: Vec<P2>| pts.into_iter().map(|[x, y]| [ox + x * scale, oy + y * scale]).collect::<Vec<P2>>();
        for face in &model.faces2 {
            let pts = if pyra { shrink(face, -0.04) } else { face.clone() };
            tela.poligono(&map(pts), self.corpo, None);
        }
        let k = if pyra { 0.16 } else { 0.13 };
        for (i, st) in model.stickers.iter().enumerate() {
            tela.poligono(&map(shrink(&st.p2, k)), self.colore(colors[i]), None);
        }
    }

    fn disegna_3d(&self, tela: &mut Tela, w: f64, h: f64, model: &Model, colors: &[u8]) {
        let Some(sol) = &self.solido else { return };
        let r = &self.rotazione;
        let cam = sol.raggio * 4.2;
        let scale = w.min(h) / (2.3 * sol.raggio);
        tela.ombra(w, h, sol.raggio, scale, self.ombra);
        let eye: P3 = [0.0, 0.0, cam];
        let proj = |v: P3| -> P2 {
            let f = cam / (cam - v[2]);
            [w / 2.0 + v[0] * f * scale, h / 2.0 - v[1] * f * scale]
        };
        // corpo: le facce del solido rivolte verso chi guarda, con un bordo di 2 px
        for (fi, poly) in model.faces3.iter().enumerate() {
            let q: Vec<P3> = poly.iter().map(|&v| apply(r, v)).collect();
            if dot(apply(r, sol.normali[fi]), sub(eye, centroid(&q))) > 0.0 {
                let pts: Vec<P2> = q.into_iter().map(proj).collect();
                tela.poligono(&pts, self.corpo, Some((self.corpo, 2.0)));
            }
        }
        let normali: Vec<P3> = sol.normali.iter().map(|&n| apply(r, n)).collect();
        let visibili: Vec<bool> = normali.iter().zip(&sol.centri).map(|(&n, &c)| dot(n, sub(eye, apply(r, c))) > 0.0).collect();
        let ombre: Vec<f64> = normali.iter().map(|&n| face_shade(n)).collect();
        let k = if model.kind == "pyraminx" { 0.15 } else { 0.11 };
        for (i, st) in model.stickers.iter().enumerate() {
            if !visibili.get(st.face).copied().unwrap_or(false) {
                continue;
            }
            let rot: Vec<P3> = st.p3.iter().map(|&v| apply(r, v)).collect();
            let c = centroid(&rot);
            let pts: Vec<P2> = rot.iter().map(|v| proj([v[0] + (c[0] - v[0]) * k, v[1] + (c[1] - v[1]) * k, v[2] + (c[2] - v[2]) * k])).collect();
            tela.poligono(&pts, self.colore(colors[i]).shaded(ombre[st.face]), None);
        }
    }

    /// Square-1 in 3D (`paint_sq1_3d`): l'ordine usa i piani che separano davvero i pezzi.
    fn disegna_sq1(&self, tela: &mut Tela, w: f64, h: f64, pieces: &[Piece3]) {
        let r = &self.rotazione;
        let s3 = 3f64.sqrt();
        let cam = s3 * 4.2;
        let scale = w.min(h) / (2.4 * s3);
        tela.ombra(w, h, s3, scale, self.ombra);
        let proj = |v: P3| -> P2 {
            let f = cam / (cam - v[2]);
            [w / 2.0 + v[0] * f * scale, h / 2.0 - v[1] * f * scale]
        };
        // chi guarda, nel riferimento del puzzle
        let eye: P3 = [r[2][0] * cam, r[2][1] * cam, r[2][2] * cam];
        let twist: P3 = [75f64.to_radians().sin(), 0.0, 75f64.to_radians().cos()];
        let right_near = dot(eye, twist) > 0.0;
        let layer_rank = |layer: u8, height: f64| -> u8 {
            let l = preview::SQ1_LAYER;
            if height > l {
                [2, 1, 0][layer as usize]
            } else if height < -l {
                layer
            } else {
                [0, 2, 1][layer as usize]
            }
        };
        let mut ordered: Vec<((u8, u8, f64), Vec<(Vec<P3>, &str)>)> = pieces
            .iter()
            .map(|piece| {
                let rotated: Vec<(Vec<P3>, &str)> = piece.faces.iter().map(|f| (f.points.iter().map(|&v| apply(r, v)).collect(), f.fill.as_str())).collect();
                let depth = rotated.iter().map(|(p, _)| centroid(p)[2]).sum::<f64>() / rotated.len().max(1) as f64;
                let near = u8::from(piece.right == right_near);
                ((layer_rank(piece.layer, eye[1]), if piece.layer == 1 { near } else { 0 }, depth), rotated)
            })
            .collect();
        ordered.sort_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.cmp(&b.0.1)).then(a.0.2.total_cmp(&b.0.2)));
        for (_, faces) in ordered {
            for (points, fill) in faces {
                if points.len() < 3 {
                    continue;
                }
                let n = cross(sub(points[1], points[0]), sub(points[2], points[0]));
                let c = centroid(&points);
                if dot(n, sub([0.0, 0.0, cam], c)) <= 0.0 {
                    continue;
                }
                let pts: Vec<P2> = points.iter().map(|&v| proj(v)).collect();
                tela.poligono(&pts, self.corpo, Some((self.corpo, 1.2)));
                if fill.is_empty() {
                    continue;
                }
                let shade = 0.72 + 0.28 * unit(n)[2].max(0.0);
                let inner: Vec<P2> = points.iter().map(|v| proj([v[0] + (c[0] - v[0]) * 0.1, v[1] + (c[1] - v[1]) * 0.1, v[2] + (c[2] - v[2]) * 0.1])).collect();
                tela.poligono(&inner, fill_color(fill, &self.facce, self.corpo).shaded(shade), None);
            }
        }
    }

    /// Square-1 dall'alto e Clock: figure già pronte in un riquadro `bw` × `bh`.
    fn disegna_figure(&self, tela: &mut Tela, w: f64, h: f64, bw: f64, bh: f64, shapes: &[Shape]) {
        let scale = (w / bw).min(h / bh);
        let (ox, oy) = ((w - bw * scale) / 2.0, (h - bh * scale) / 2.0);
        let map = |[x, y]: P2| [ox + x * scale, oy + y * scale];
        for shape in shapes {
            match shape {
                Shape::Polygon { points, fill, stroke } => {
                    let pts: Vec<P2> = points.iter().map(|&p| map(p)).collect();
                    tela.poligono(&pts, fill_color(fill, &self.facce, self.corpo), stroke.then_some((self.corpo, 1.4)));
                }
                Shape::Circle { c, r, fill, stroke } => {
                    let [x, y] = map(*c);
                    tela.cerchio(x, y, r * scale, fill_color(fill, &self.facce, self.corpo), stroke.then_some((Rgb(0, 0, 0), 1.2)));
                }
            }
        }
    }
}

fn shrink(points: &[P2], k: f64) -> Vec<P2> {
    let n = points.len().max(1) as f64;
    let cx = points.iter().map(|p| p[0]).sum::<f64>() / n;
    let cy = points.iter().map(|p| p[1]).sum::<f64>() / n;
    points.iter().map(|&[x, y]| [x + (cx - x) * k, y + (cy - y) * k]).collect()
}

/// Il disegno in pixel logici, scalato a quelli veri.
struct Tela<'a> {
    pm: &'a mut Pixmap,
    t: Transform,
}

impl Tela<'_> {
    fn poligono(&mut self, pts: &[P2], colore: Rgb, bordo: Option<(Rgb, f64)>) {
        let mut pb = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            if i == 0 {
                pb.move_to(p[0] as f32, p[1] as f32);
            } else {
                pb.line_to(p[0] as f32, p[1] as f32);
            }
        }
        pb.close();
        let Some(path) = pb.finish() else { return };
        self.pm.fill_path(&path, &colore.paint(), FillRule::Winding, self.t, None);
        if let Some((c, w)) = bordo {
            let stroke = Stroke { width: w as f32, line_join: LineJoin::Round, ..Stroke::default() };
            self.pm.stroke_path(&path, &c.paint(), &stroke, self.t, None);
        }
    }

    fn cerchio(&mut self, x: f64, y: f64, r: f64, colore: Rgb, bordo: Option<(Rgb, f64)>) {
        let Some(path) = PathBuilder::from_circle(x as f32, y as f32, r as f32) else { return };
        self.pm.fill_path(&path, &colore.paint(), FillRule::Winding, self.t, None);
        if let Some((c, w)) = bordo {
            let stroke = Stroke { width: w as f32, ..Stroke::default() };
            self.pm.stroke_path(&path, &c.paint(), &stroke, self.t, None);
        }
    }

    /// Ombra morbida sotto il puzzle (`_paint_shadow`): un cerchio sfumato schiacciato.
    fn ombra(&mut self, w: f64, h: f64, raggio: f64, scale: f64, alfa: u8) {
        let (cx, cy, r) = (w / 2.0, h / 2.0 + raggio * scale * 0.98, raggio * scale * 0.95);
        let stops = vec![GradientStop::new(0.0, Color::from_rgba8(0, 0, 0, alfa)), GradientStop::new(1.0, Color::from_rgba8(0, 0, 0, 0))];
        let Some(shader) = RadialGradient::new(Point::zero(), 0.0, Point::zero(), r as f32, stops, SpreadMode::Pad, Transform::identity()) else {
            return;
        };
        let Some(path) = PathBuilder::from_circle(0.0, 0.0, r as f32) else { return };
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        let t = self.t.pre_translate(cx as f32, cy as f32).pre_scale(1.0, 0.22);
        self.pm.fill_path(&path, &paint, FillRule::Winding, t, None);
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn disegna_tutti_i_puzzle_in_2d_e_3d() {
        for nome in ["cube2", "cube3", "cube4", "pyraminx", "skewb", "megaminx", "sq1", "clock"] {
            let mut a = Anteprima::default();
            a.puzzle(nome);
            a.scramble("");
            a.colori(vec![Rgb(255, 255, 255), Rgb(255, 0, 0), Rgb(0, 200, 0), Rgb(255, 220, 0), Rgb(255, 140, 0), Rgb(0, 80, 220), Rgb(1, 2, 3), Rgb(4, 5, 6), Rgb(7, 8, 9), Rgb(10, 11, 12), Rgb(13, 14, 15), Rgb(16, 17, 18)], Rgb(17, 17, 17));
            for piatto in [false, true] {
                a.piatto = piatto;
                let pm = a.disegna(200.0, 200.0, 1.25).unwrap_or_else(|| panic!("{nome} non disegnato"));
                // qualcosa è stato disegnato al centro
                let opachi = pm.pixels().iter().filter(|p| p.alpha() > 200).count();
                assert!(opachi > 2000, "{nome} piatto={piatto}: {opachi} pixel");
            }
        }
    }

    #[test]
    fn la_freccia_porta_davanti_una_faccia_dritta() {
        let mut a = Anteprima::default();
        a.puzzle("cube3");
        assert!(a.freccia("right", Duration::ZERO, Duration::ZERO));
        // una faccia del cubo ha la normale verso chi guarda
        let davanti = a.frames.iter().any(|(n, _)| apply(&a.rotazione, *n)[2] > 0.9999);
        assert!(davanti);
        // la vista iniziale torna esatta
        a.vista_iniziale(None);
        assert_eq!(a.rotazione, view_matrix(preview::default_view(Puzzle::Cube3)));
    }
}
