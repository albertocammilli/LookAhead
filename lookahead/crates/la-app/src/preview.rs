//! Quello che serve all'interfaccia per disegnare un puzzle: la forma (una volta per tipo) e lo
//! stato dopo uno scramble.
//!
//! I modelli ad adesivi (cubi, Pyraminx, Skewb, Megaminx) mandano i poligoni nel net e nello
//! spazio: l'interfaccia li colora e, in 3D, li gira da sola. Square-1 e Clock hanno disegni
//! che dipendono dallo stato: qui diventano poligoni e cerchi già pronti (il porting di
//! `ui/puzzle_draw.py`). I colori sono nomi (`f0`... = faccia del modello, `body`, `d0` = la
//! faccia più scura), così i temi li decide l'interfaccia.
//!
//! Azimut in gradi: 0 = davanti (+z), 90 = destra (+x); y verso l'alto.

use la_puzzles::Puzzle;
use la_puzzles::clock::ClockState;
use la_puzzles::geometry::get_puzzle;
use la_puzzles::models::{State, apply_scramble};
use la_puzzles::square1::{self as sq, Square1State};
use serde::Serialize;

type P2 = [f64; 2];
type P3 = [f64; 3];

/// Arrotonda: bastano quattro decimali, e il JSON resta corto.
fn r(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn r2(p: P2) -> P2 {
    [r(p[0]), r(p[1])]
}

fn r3(p: P3) -> P3 {
    [r(p[0]), r(p[1]), r(p[2])]
}

#[derive(Clone, Debug, Serialize)]
pub struct StickerShape {
    pub face: usize,
    pub p2: Vec<P2>,
    pub p3: Vec<P3>,
}

/// La forma di un modello ad adesivi.
#[derive(Clone, Debug, Serialize)]
pub struct Model {
    pub kind: &'static str,
    pub stickers: Vec<StickerShape>,
    /// Contorno di ogni faccia nel net e nello spazio.
    pub faces2: Vec<Vec<P2>>,
    pub faces3: Vec<Vec<P3>>,
    /// Vista iniziale: rotazione orizzontale e inclinazione, in gradi.
    pub view: [f64; 2],
}

/// Vista iniziale di ogni puzzle (sta in `la-puzzles`, la usa anche il telefono).
pub use la_puzzles::geometry::default_view;

/// La forma del puzzle; `None` per Square-1 e Clock.
pub fn model(kind: Puzzle) -> Option<Model> {
    let puzzle = get_puzzle(kind)?;
    Some(Model {
        kind: kind.as_str(),
        stickers: puzzle
            .stickers
            .iter()
            .map(|s| StickerShape { face: s.face, p2: s.poly2.iter().map(|&p| r2(p)).collect(), p3: s.poly3.iter().map(|&p| r3(p)).collect() })
            .collect(),
        faces2: puzzle.face_polys2.iter().map(|f| f.iter().map(|&p| r2(p)).collect()).collect(),
        faces3: puzzle.face_polys3.iter().map(|f| f.iter().map(|&p| r3(p)).collect()).collect(),
        view: default_view(kind),
    })
}

/// Una figura piana già pronta.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Shape {
    Polygon { points: Vec<P2>, fill: String, stroke: bool },
    Circle { c: P2, r: f64, fill: String, stroke: bool },
}

/// Una faccia di un pezzo nello spazio (`fill` vuoto = solo il corpo del puzzle).
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Face3 {
    pub points: Vec<P3>,
    pub fill: String,
}

/// Un pezzo dello Square-1 nello spazio.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Piece3 {
    pub faces: Vec<Face3>,
    /// Sta nella metà destra del taglio.
    pub right: bool,
    /// 0 sopra, 1 centro, 2 sotto.
    pub layer: u8,
}

/// Lo stato di un puzzle da disegnare.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Preview {
    /// Il colore (faccia di partenza) di ogni adesivo del modello.
    Stickers { colors: Vec<u8> },
    /// Disegno piano in un riquadro `width` × `height`; `pieces` per la vista 3D (Square-1).
    Shapes { width: f64, height: f64, shapes: Vec<Shape>, pieces: Vec<Piece3> },
}

/// Lo stato dopo lo scramble (il risolto se lo scramble non si legge).
pub fn preview(kind: Puzzle, scramble: &str) -> Preview {
    of_state(apply_scramble(kind, scramble))
}

/// Uno stato qualsiasi, da disegnare (per la riproduzione delle ricostruzioni).
pub fn of_state(state: State) -> Preview {
    match state {
        State::Stickers(colors) => Preview::Stickers { colors },
        State::Sq1(state) => Preview::Shapes { width: SQ1_W, height: SQ1_H, shapes: sq1_2d(&state), pieces: sq1_pieces(&state) },
        State::Clock(state) => Preview::Shapes { width: CLOCK_W, height: CLOCK_H, shapes: clock_2d(&state), pieces: Vec::new() },
    }
}

// -- Square-1 --------------------------------------------------------------------------------------

/// Metà spessore dello strato centrale (il cubo va da -1 a 1).
pub const SQ1_LAYER: f64 = 0.28;
const SQ1_W: f64 = 230.0;
const SQ1_H: f64 = 135.0;

/// Il colore di una faccia dello Square-1 (colori nell'ordine URFDLB).
fn sq1_fill(face: char) -> String {
    format!("f{}", "URFDLB".find(face).unwrap_or(0))
}

fn dir(az: f64) -> P2 {
    let a = az.to_radians();
    [a.sin(), a.cos()]
}

/// Il punto del bordo del quadrato in direzione `az`.
fn square_point(az: f64) -> P2 {
    let d = dir(az);
    let m = d[0].abs().max(d[1].abs());
    [d[0] / m, d[1] / m]
}

/// Contorno (x, z) del pezzo centrato sull'azimut `center`: nella posizione di riferimento lo
/// spigolo è centrato su 0°, l'angolo su 45° (davanti a destra).
fn piece_outline(corner: bool, center: f64) -> Vec<P2> {
    let (shape, reference): (Vec<P2>, f64) = if corner {
        (vec![[0.0, 0.0], square_point(15.0), [1.0, 1.0], square_point(75.0)], 45.0)
    } else {
        (vec![[0.0, 0.0], square_point(-15.0), square_point(15.0)], 0.0)
    };
    let a = (center - reference).to_radians();
    let (c, s) = (a.cos(), a.sin());
    // come `shape @ [[c, -s], [s, c]]` di numpy
    shape.into_iter().map(|[x, z]| [x * c + z * s, -x * s + z * c]).collect()
}

/// Centro, contorno e colori di un pezzo di uno strato.
fn sq1_piece(piece: u8, slot: usize, layer: usize) -> (bool, Vec<P2>, Vec<char>) {
    let corner = sq::is_corner(piece);
    let span = if corner { 60.0 } else { 30.0 };
    let (lo, hi) = sq::slot_azimuth(slot);
    let center = if layer == 0 { hi - span / 2.0 } else { lo + span / 2.0 };
    (corner, piece_outline(corner, center), sq::piece_colors(piece))
}

/// Strato sopra (visto da sopra) a sinistra e strato sotto (visto da sotto) a destra, come le
/// immagini di TNoodle; sotto, lo strato centrale.
fn sq1_2d(state: &Square1State) -> Vec<Shape> {
    let (w, h) = (SQ1_W, SQ1_H);
    let size = (w / 2.3).min(h / 1.35);
    let ring = 1.32;
    let radius = size / (2.0 * ring * 2f64.sqrt()) * 1.02;
    let centers = [[w / 2.0 - size * 0.56, h / 2.0 - size * 0.08], [w / 2.0 + size * 0.56, h / 2.0 - size * 0.08]];
    let mut shapes = Vec::new();
    for layer in 0..2 {
        let center = centers[layer];
        let mirror = if layer == 1 { -1.0 } else { 1.0 };
        let pt = |v: P2, k: f64| r2([center[0] + mirror * v[0] * radius * k, center[1] + v[1] * radius * k]);
        for (piece, slot) in sq::layer_pieces(state, layer) {
            let (corner, outline, names) = sq1_piece(piece, slot, layer);
            shapes.push(Shape::Polygon { points: outline.iter().map(|&v| pt(v, 1.0)).collect(), fill: sq1_fill(names[0]), stroke: true });
            // lati: bande esterne
            let bands: Vec<(P2, P2, char)> = if corner {
                let (hi_side, lo_side) = if layer == 0 { (names[1], names[2]) } else { (names[2], names[1]) };
                vec![(outline[1], outline[2], lo_side), (outline[2], outline[3], hi_side)]
            } else {
                vec![(outline[1], outline[2], names[1])]
            };
            for (a, b, name) in bands {
                shapes.push(Shape::Polygon { points: vec![pt(a, 1.0), pt(b, 1.0), pt(b, ring), pt(a, ring)], fill: sq1_fill(name), stroke: true });
            }
        }
    }
    // strato centrale
    let (bar_w, bar_h) = (size * 1.1, size * 0.07);
    let y = h / 2.0 + size * 0.5;
    let x = w / 2.0 - bar_w / 2.0;
    let split = bar_w * (1.0 - 15f64.to_radians().tan()) / 2.0;
    let rect = |x0: f64, x1: f64| vec![r2([x0, y]), r2([x1, y]), r2([x1, y + bar_h]), r2([x0, y + bar_h])];
    shapes.push(Shape::Polygon { points: rect(x, x + split), fill: sq1_fill('F'), stroke: true });
    shapes.push(Shape::Polygon { points: rect(x + split, x + bar_w), fill: sq1_fill(if state.slice_solved { 'F' } else { 'B' }), stroke: true });
    shapes
}

/// Facce di un prisma con base `outline` (x, z) tra `y0` e `y1`; `sides`: lato del contorno e
/// suo colore.
fn prism(outline: &[P2], y0: f64, y1: f64, top: Option<char>, bottom: Option<char>, sides: &[(usize, char)]) -> Vec<Face3> {
    let fill = |c: Option<char>| c.map(sq1_fill).unwrap_or_default();
    let n = outline.len();
    let mut faces = vec![
        Face3 { points: outline.iter().map(|&[x, z]| [x, y1, z]).collect(), fill: fill(top) },
        Face3 { points: outline.iter().rev().map(|&[x, z]| [x, y0, z]).collect(), fill: fill(bottom) },
    ];
    for i in 0..n {
        let ([x0, z0], [x1, z1]) = (outline[i], outline[(i + 1) % n]);
        let color = sides.iter().find(|(side, _)| *side == i).map(|&(_, c)| c);
        faces.push(Face3 { points: vec![[x0, y1, z0], [x0, y0, z0], [x1, y0, z1], [x1, y1, z1]], fill: fill(color) });
    }
    faces
}

/// Mezzo giro attorno all'asse orizzontale di `/`.
fn half_turn(p: P3) -> P3 {
    let d = dir(sq::TWIST_AXIS_AZIMUTH);
    let axis = [d[0], 0.0, d[1]];
    let dot = p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2];
    [2.0 * dot * axis[0] - p[0], 2.0 * dot * axis[1] - p[1], 2.0 * dot * axis[2] - p[2]]
}

/// I pezzi dello Square-1 nello spazio.
fn sq1_pieces(state: &Square1State) -> Vec<Piece3> {
    let mut pieces = Vec::new();
    for layer in 0..2 {
        for (piece, slot) in sq::layer_pieces(state, layer) {
            let (corner, outline, names) = sq1_piece(piece, slot, layer);
            // lato esterno: per gli angoli il primo colore laterale sta all'inizio del pezzo
            // nell'ordine delle posizioni (azimut più alto sopra, più basso sotto)
            let sides: Vec<(usize, char)> = if corner {
                let (hi_side, lo_side) = if layer == 0 { (names[1], names[2]) } else { (names[2], names[1]) };
                vec![(2, hi_side), (1, lo_side)]
            } else {
                vec![(1, names[1])]
            };
            let (y0, y1) = if layer == 0 { (SQ1_LAYER, 1.0) } else { (-1.0, -SQ1_LAYER) };
            let (top, bottom) = if layer == 0 { (Some(names[0]), None) } else { (None, Some(names[0])) };
            let right = if layer == 0 { (6..=11).contains(&slot) } else { (12..=17).contains(&slot) };
            pieces.push(Piece3 { faces: prism(&outline, y0, y1, top, bottom, &sides), right, layer: 2 * layer as u8 });
        }
    }
    // strato centrale (contorni in senso antiorario visti da sopra): la metà sinistra resta
    // ferma, la destra è capovolta se `/` è stato fatto un numero dispari di volte
    let left = [square_point(165.0), [-1.0, -1.0], [-1.0, 1.0], square_point(-15.0)];
    let right_half = [square_point(-15.0), [1.0, 1.0], [1.0, -1.0], square_point(165.0)];
    pieces.push(Piece3 { faces: prism(&left, -SQ1_LAYER, SQ1_LAYER, None, None, &[(0, 'B'), (1, 'L'), (2, 'F')]), right: false, layer: 1 });
    let mut right_faces = prism(&right_half, -SQ1_LAYER, SQ1_LAYER, None, None, &[(0, 'F'), (1, 'R'), (2, 'B')]);
    if !state.slice_solved {
        for face in &mut right_faces {
            for p in &mut face.points {
                *p = half_turn(*p);
            }
        }
    }
    pieces.push(Piece3 { faces: right_faces, right: true, layer: 1 });
    for piece in &mut pieces {
        for face in &mut piece.faces {
            for p in &mut face.points {
                *p = r3(*p);
            }
        }
    }
    pieces
}

// -- Clock -----------------------------------------------------------------------------------------

const CLOCK_W: f64 = 215.0;
const CLOCK_H: f64 = 110.0;

/// Le due facce: a sinistra quella rivolta verso chi guarda, a destra l'altra vista da dietro.
/// Ogni quadrante ha 12 tacche e la lancetta; tra i quadranti i 4 pin.
fn clock_2d(state: &ClockState) -> Vec<Shape> {
    let (w, h) = (CLOCK_W, CLOCK_H);
    // `f0` la faccia davanti, `f1` quella dietro
    let (left_face, right_face) = if state.front_is_front { ("f0", "f1") } else { ("f1", "f0") };
    let radius = (w / 4.3).min(h / 2.2);
    let mut shapes = Vec::new();
    for (k, (cx, face, dial_face)) in [(w / 2.0 - radius * 1.08, left_face, right_face), (w / 2.0 + radius * 1.08, right_face, left_face)].into_iter().enumerate() {
        let cy = h / 2.0;
        shapes.push(Shape::Circle { c: r2([cx, cy]), r: r(radius), fill: face.to_owned(), stroke: true });
        let step = radius * 0.6;
        let dr = radius * 0.2;
        for i in 0..9 {
            let c = [cx + (i % 3) as f64 * step - step, cy + (i / 3) as f64 * step - step];
            shapes.push(Shape::Circle { c: r2(c), r: r(dr), fill: dial_face.to_owned(), stroke: true });
            for t in 0..12 {
                let a = (t as f64 * 30.0).to_radians();
                let (fill, size) = if t == 0 { ("#ffcc44", 0.11) } else { (face, 0.07) };
                shapes.push(Shape::Circle { c: r2([c[0] + a.sin() * dr * 1.28, c[1] - a.cos() * dr * 1.28]), r: r(dr * size), fill: fill.to_owned(), stroke: false });
            }
            let a = (f64::from(state.dials[i + 9 * k]) * 30.0).to_radians();
            let tip = [c[0] + a.sin() * dr * 0.85, c[1] - a.cos() * dr * 0.85];
            let side = [a.cos() * dr * 0.14, a.sin() * dr * 0.14];
            shapes.push(Shape::Polygon { points: vec![r2([c[0] + side[0], c[1] + side[1]]), r2(tip), r2([c[0] - side[0], c[1] - side[1]])], fill: face.to_owned(), stroke: false });
            shapes.push(Shape::Circle { c: r2(c), r: r(dr * 0.16), fill: face.to_owned(), stroke: false });
        }
        // i pin: la faccia, più scura
        let dark = format!("d{}", &face[1..]);
        for i in [-1.0, 1.0] {
            for j in [-1.0, 1.0] {
                shapes.push(Shape::Circle { c: r2([cx + j * step / 2.0, cy + i * step / 2.0]), r: r(radius * 0.05), fill: dark.clone(), stroke: false });
            }
        }
    }
    shapes
}

// -- giri (riproduzione delle ricostruzioni) ------------------------------------------------------

/// Il giro di una mossa, per farla vedere mentre gira: l'interfaccia ruota i pezzi dall'angolo 0
/// a quello finale e si ritrova nello stato successivo (c'è un test). Gli angoli sono in gradi.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Turn {
    /// Uno strato di un modello ad adesivi: rotazione di `angle` (regola della mano destra)
    /// attorno ad `axis`, che è unitario. Lo strato sta tra i piani `lower` e `upper` lungo
    /// l'asse (`None` = nessun piano: da quella parte lo strato arriva in fondo; senza `lower`
    /// gira tutto il puzzle).
    Layer {
        axis: P3,
        angle: f64,
        lower: Option<f64>,
        upper: Option<f64>,
        /// Un carattere per adesivo: `1` gira, `0` resta fermo sotto `lower`, `2` fermo sopra
        /// `upper`.
        sides: String,
    },
    /// Square-1: gradi dello strato sopra e di quello sotto attorno all'asse verticale, oppure
    /// il mezzo giro di `/` della metà destra attorno all'asse perpendicolare al taglio.
    Sq1 { top: f64, bottom: f64, slash: bool },
}

/// Gradi dello strato sopra, gradi di quello sotto e se è `/`, per una mossa dello Square-1
/// (`sq1_turn_amounts` dell'app Python). `None` se il testo non è una mossa.
pub fn sq1_turn_amounts(mv: &str) -> Option<(f64, f64, bool)> {
    if mv == "/" {
        return Some((0.0, 0.0, true));
    }
    let (top, bottom) = mv.trim_matches(['(', ')']).split_once(',')?;
    let number = |text: &str| text.trim().parse::<i32>().ok().map(f64::from);
    Some((-30.0 * number(top)?, 30.0 * number(bottom)?, false))
}

/// Il giro della mossa `mv`; `None` per il Clock (non ha una geometria che gira) e per una mossa
/// che non esiste.
pub fn turn(kind: Puzzle, mv: &str) -> Option<Turn> {
    if kind == Puzzle::Sq1 {
        return sq1_turn_amounts(mv).map(|(top, bottom, slash)| Turn::Sq1 { top, bottom, slash });
    }
    let puzzle = get_puzzle(kind)?;
    let (md, steps) = puzzle.turn(mv)?;
    let length = md.axis.iter().map(|v| v * v).sum::<f64>().sqrt();
    let axis = md.axis.map(|v| v / length);
    let along = |p: &P3| -> f64 { p.iter().zip(&axis).map(|(a, b)| a * b).sum() };
    // le rotazioni di tutto il puzzle hanno il piano lontanissimo
    let whole = md.threshold < -1e8;
    let mut sides = String::with_capacity(puzzle.len());
    // fin dove arrivano, lungo l'asse, gli adesivi fermi sotto, quelli che girano e quelli fermi sopra
    let (mut still_below, mut moving, mut still_above) = (f64::NEG_INFINITY, (f64::INFINITY, f64::NEG_INFINITY), f64::INFINITY);
    for (&moves, sticker) in puzzle.moving_mask(md).iter().zip(&puzzle.stickers) {
        let (lo, hi) = sticker.poly3.iter().map(along).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| (lo.min(d), hi.max(d)));
        if moves {
            sides.push('1');
            moving = (moving.0.min(lo), moving.1.max(hi));
        } else if along(&sticker.center) < md.threshold {
            sides.push('0');
            still_below = still_below.max(hi);
        } else {
            sides.push('2');
            still_above = still_above.min(lo);
        }
    }
    // Il piano da disegnare è quello dove gli adesivi dei due pezzi si toccano. La soglia della
    // mossa separa i centri degli adesivi, e nel Megaminx passa in mezzo ad alcuni: con quella
    // (come fa l'app Python) il corpo si taglierebbe un po' più in là del bordo degli adesivi.
    let cut = |still: f64, turning: f64, threshold: f64| if (still - turning).abs() <= 1e-6 { (still + turning) / 2.0 } else { threshold };
    Some(Turn::Layer {
        axis,
        angle: (md.angle * steps as f64).to_degrees(),
        lower: (!whole).then(|| cut(still_below, moving.0, md.threshold)),
        upper: md.upper.is_finite().then(|| cut(still_above, moving.1, md.upper)),
        sides,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modelli_ad_adesivi() {
        for (kind, stickers, faces) in [
            (Puzzle::Cube2, 24, 6),
            (Puzzle::Cube3, 54, 6),
            (Puzzle::Cube4, 96, 6),
            (Puzzle::Cube5, 150, 6),
            (Puzzle::Cube6, 216, 6),
            (Puzzle::Cube7, 294, 6),
            (Puzzle::Pyraminx, 36, 4),
            (Puzzle::Skewb, 30, 6),
            (Puzzle::Megaminx, 132, 12),
            (Puzzle::Fto, 72, 8),
        ] {
            let m = model(kind).expect("modello");
            assert_eq!((m.stickers.len(), m.faces2.len(), m.faces3.len()), (stickers, faces, faces), "{kind:?}");
            assert!(m.stickers.iter().all(|s| s.p2.len() == s.p3.len() && s.p2.len() >= 3));
        }
        assert!(model(Puzzle::Sq1).is_none() && model(Puzzle::Clock).is_none());
    }

    #[test]
    fn stato_dopo_lo_scramble() {
        let Preview::Stickers { colors } = preview(Puzzle::Cube3, "") else { panic!("adesivi") };
        assert_eq!(colors.len(), 54);
        let Preview::Stickers { colors: turned } = preview(Puzzle::Cube3, "R U R' U'") else { panic!("adesivi") };
        assert_ne!(colors, turned);
        // uno scramble che non si legge mostra il puzzle risolto
        assert_eq!(preview(Puzzle::Cube3, "boh"), preview(Puzzle::Cube3, ""));
    }

    #[test]
    fn square1_risolto_e_tagliato() {
        let Preview::Shapes { shapes, pieces, .. } = preview(Puzzle::Sq1, "") else { panic!("figure") };
        // 8 pezzi per strato: 4 angoli (pezzo + 2 bande) e 4 spigoli (pezzo + 1 banda), più la barra
        assert_eq!(shapes.len(), 2 * (4 * 3 + 4 * 2) + 2);
        assert_eq!(pieces.len(), 18);
        // nel risolto la faccia sopra è tutta U, quella sotto tutta D
        let tops: Vec<&str> = pieces.iter().filter(|p| p.layer == 0).map(|p| p.faces[0].fill.as_str()).collect();
        assert!(tops.iter().all(|&f| f == "f0"), "{tops:?}");
        let bottoms: Vec<&str> = pieces.iter().filter(|p| p.layer == 2).map(|p| p.faces[1].fill.as_str()).collect();
        assert!(bottoms.iter().all(|&f| f == "f3"), "{bottoms:?}");
        // ogni pezzo sta dentro il cubo
        assert!(pieces.iter().flat_map(|p| &p.faces).flat_map(|f| &f.points).all(|p| p.iter().all(|v| v.abs() <= 1.0001)));
        // dopo "/" la metà destra del centro è capovolta e i colori sopra si mescolano
        let Preview::Shapes { shapes: cut, pieces: cut_pieces, .. } = preview(Puzzle::Sq1, "/") else { panic!("figure") };
        assert_ne!(shapes.last(), cut.last());
        assert!(cut_pieces.iter().filter(|p| p.layer == 0).any(|p| p.faces[0].fill == "f3"));
        // dopo "/" dal risolto i pezzi non formano più un cubo: angoli e centro capovolto sporgono
        assert!(cut_pieces.iter().filter(|p| p.layer == 1 && p.right).flat_map(|p| &p.faces).flat_map(|f| &f.points).any(|p| p[0] > 1.2));
        // "/" due volte torna al risolto
        assert_eq!(preview(Puzzle::Sq1, "/ /"), preview(Puzzle::Sq1, ""));
    }

    #[test]
    fn clock_con_le_lancette() {
        let Preview::Shapes { shapes, pieces, width, height } = preview(Puzzle::Clock, "") else { panic!("figure") };
        assert!(pieces.is_empty());
        // per faccia: il disco, 9 quadranti con 12 tacche, lancetta e perno, 4 pin
        assert_eq!(shapes.len(), 2 * (1 + 9 * (1 + 12 + 2) + 4));
        let inside = |p: &P2| (0.0..=width).contains(&p[0]) && (0.0..=height).contains(&p[1]);
        assert!(shapes.iter().all(|s| match s {
            Shape::Polygon { points, .. } => points.iter().all(inside),
            Shape::Circle { c, .. } => inside(c),
        }));
        // una mossa sposta le lancette
        assert_ne!(preview(Puzzle::Clock, "UR3+"), preview(Puzzle::Clock, ""));
    }
}
