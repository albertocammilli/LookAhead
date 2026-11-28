//! Modelli geometrici dei puzzle.
//!
//! Ogni puzzle è descritto da adesivi con un poligono nello spazio e un poligono nel net. Le
//! mosse sono rotazioni rigide di tutti gli adesivi che stanno da una parte di un piano di
//! taglio: la permutazione degli adesivi viene ricavata dalla geometria. Lo stesso modello
//! alimenta il net 2D, la vista 3D e (per 2x2, Pyraminx e Skewb) le tabelle dei risolutori,
//! quindi lo stato mostrato corrisponde per costruzione allo scramble applicato.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::OnceLock;

use crate::notation::Puzzle;

/// Punto o vettore nello spazio.
pub type V3 = [f64; 3];
/// Punto nel net.
pub type V2 = [f64; 2];
/// Matrice di rotazione, per righe.
pub type M3 = [[f64; 3]; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> V3 {
    scale(a, 1.0 / norm(a))
}

fn mean(points: &[V3]) -> V3 {
    let mut sum = [0.0; 3];
    for p in points {
        sum = add(sum, *p);
    }
    scale(sum, 1.0 / points.len() as f64)
}

/// Applica una rotazione a un punto.
pub fn rotate(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

/// Matrice di rotazione (regola della mano destra) attorno ad `axis`.
pub fn rotation_matrix(axis: V3, angle: f64) -> M3 {
    let [x, y, z] = unit(axis);
    let (s, c) = angle.sin_cos();
    let k = 1.0 - c;
    [
        [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
        [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
        [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
    ]
}

/// Un adesivo.
#[derive(Clone, Debug, PartialEq)]
pub struct Sticker {
    /// Indice della faccia (e del colore) di partenza.
    pub face: usize,
    /// Vertici nello spazio.
    pub poly3: Vec<V3>,
    /// Vertici nel net.
    pub poly2: Vec<V2>,
    pub center: V3,
}

impl Sticker {
    fn new(face: usize, poly3: Vec<V3>, poly2: Vec<V2>) -> Sticker {
        let center = mean(&poly3);
        Sticker { face, poly3, poly2, center }
    }
}

/// Suffissi delle mosse secondo l'ordine della rotazione: suffisso e passi con il segno.
fn suffixes(order: usize) -> &'static [(&'static str, i64)] {
    match order {
        3 => &[("", 1), ("'", -1), ("2", -1)],
        4 => &[("", 1), ("2", 2), ("'", -1), ("2'", -2)],
        _ => &[("", 1), ("2", 2), ("2'", -2), ("'", -1)],
    }
}

/// Mossa base: rotazione di `angle` attorno ad `axis` degli adesivi il cui centro, proiettato
/// sull'asse, sta tra `threshold` e `upper`.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveDef {
    pub axis: V3,
    pub threshold: f64,
    pub angle: f64,
    /// Quante volte va ripetuta per tornare all'identità.
    pub order: usize,
    pub upper: f64,
    /// Al posto dei suffissi dell'ordine: i passi dell'unica mossa (`++` e `--` del Megaminx).
    pub only_steps: Option<i64>,
}

impl MoveDef {
    fn new(axis: V3, threshold: f64, angle: f64, order: usize) -> MoveDef {
        MoveDef { axis, threshold, angle, order, upper: f64::INFINITY, only_steps: None }
    }
}

/// Puzzle definito geometricamente.
#[derive(Clone, Debug)]
pub struct GeoPuzzle {
    pub kind: Puzzle,
    pub face_names: Vec<&'static str>,
    pub stickers: Vec<Sticker>,
    /// Piani di taglio: normale e distanza dal centro.
    pub cut_planes: Vec<(V3, f64)>,
    /// Contorno di ogni faccia nello spazio (per il corpo nero) e nel net.
    pub face_polys3: Vec<Vec<V3>>,
    pub face_polys2: Vec<Vec<V2>>,
    /// La faccia di ogni adesivo nel puzzle risolto.
    pub solved: Vec<u8>,
    move_defs: Vec<MoveDef>,
    perms: HashMap<String, Vec<u16>>,
    /// Mossa → mossa base e passi con il segno: serve all'animazione dei giri.
    turns: HashMap<String, (usize, i64)>,
}

impl GeoPuzzle {
    fn new(
        kind: Puzzle,
        face_names: Vec<&'static str>,
        stickers: Vec<Sticker>,
        moves: Vec<(String, MoveDef)>,
        cut_planes: Vec<(V3, f64)>,
        face_polys3: Vec<Vec<V3>>,
        face_polys2: Vec<Vec<V2>>,
    ) -> GeoPuzzle {
        let solved = stickers.iter().map(|s| s.face as u8).collect();
        let mut puzzle = GeoPuzzle {
            kind,
            face_names,
            stickers,
            cut_planes,
            face_polys3,
            face_polys2,
            solved,
            move_defs: Vec::new(),
            perms: HashMap::new(),
            turns: HashMap::new(),
        };
        for (name, md) in moves {
            let p = puzzle.compute_perm(&md);
            let n = p.len();
            // potenze della mossa base: una volta, due volte...
            let mut powers: Vec<Vec<u16>> = vec![(0..n as u16).collect()];
            for _ in 1..md.order {
                let last = powers.last().expect("almeno l'identità");
                powers.push(last.iter().map(|&i| p[usize::from(i)]).collect());
            }
            let index = puzzle.move_defs.len();
            let single;
            let list: &[(&str, i64)] = match md.only_steps {
                Some(steps) => {
                    single = [("", steps)];
                    &single
                }
                None => suffixes(md.order),
            };
            for &(suffix, steps) in list {
                let full = format!("{name}{suffix}");
                puzzle.perms.insert(full.clone(), powers[steps.rem_euclid(md.order as i64) as usize].clone());
                puzzle.turns.insert(full, (index, steps));
            }
            puzzle.move_defs.push(md);
        }
        puzzle
    }

    /// Numero di adesivi.
    pub fn len(&self) -> usize {
        self.stickers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stickers.is_empty()
    }

    /// Adesivi mossi da una mossa base.
    pub fn moving_mask(&self, md: &MoveDef) -> Vec<bool> {
        let axis = unit(md.axis);
        self.stickers
            .iter()
            .map(|s| {
                let d = dot(s.center, axis);
                d > md.threshold && d < md.upper
            })
            .collect()
    }

    fn compute_perm(&self, md: &MoveDef) -> Vec<u16> {
        let rotation = rotation_matrix(md.axis, md.angle);
        let moving = self.moving_mask(md);
        let mut perm: Vec<u16> = (0..self.len() as u16).collect();
        for (i, sticker) in self.stickers.iter().enumerate().filter(|(i, _)| moving[*i]) {
            let target = rotate(&rotation, sticker.center);
            let (j, distance) = self
                .stickers
                .iter()
                .enumerate()
                .map(|(j, other)| (j, norm(sub(other.center, target))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .expect("almeno un adesivo");
            assert!(distance <= 1e-6, "{}: rotazione non chiusa", self.kind.as_str());
            perm[i] = j as u16;
        }
        let mut seen = vec![false; self.len()];
        for &j in &perm {
            assert!(!std::mem::replace(&mut seen[usize::from(j)], true), "{}: permutazione non valida", self.kind.as_str());
        }
        perm
    }

    /// I nomi di tutte le mosse.
    pub fn move_names(&self) -> impl Iterator<Item = &str> {
        self.perms.keys().map(String::as_str)
    }

    /// La permutazione di una mossa: l'adesivo `i` finisce al posto `perm[i]`.
    pub fn perm(&self, mv: &str) -> Option<&[u16]> {
        self.perms.get(mv).map(Vec::as_slice)
    }

    /// La mossa base di una mossa e i passi con il segno.
    pub fn turn(&self, mv: &str) -> Option<(&MoveDef, i64)> {
        self.turns.get(mv).map(|&(index, steps)| (&self.move_defs[index], steps))
    }

    /// Adesivi mossi da `mv` e rotazione dopo la frazione `fraction` del giro.
    pub fn turn_rotation(&self, mv: &str, fraction: f64) -> Option<(Vec<bool>, M3)> {
        let (md, steps) = self.turn(mv)?;
        Some((self.moving_mask(md), rotation_matrix(md.axis, md.angle * steps as f64 * fraction)))
    }

    /// Lo stato risolto: per ogni adesivo la sua faccia.
    pub fn solved_state(&self) -> Vec<u8> {
        self.solved.clone()
    }

    /// Lo stato dopo una mossa; `None` se la mossa non esiste.
    pub fn apply_move(&self, state: &[u8], mv: &str) -> Option<Vec<u8>> {
        let p = self.perm(mv)?;
        let mut new = vec![0; state.len()];
        for (i, &to) in p.iter().enumerate() {
            new[usize::from(to)] = state[i];
        }
        Some(new)
    }

    /// Lo stato dopo una serie di mosse; in errore la prima mossa che non esiste.
    pub fn apply<S: AsRef<str>>(&self, state: &[u8], moves: &[S]) -> Result<Vec<u8>, String> {
        let mut state = state.to_vec();
        for mv in moves {
            state = self.apply_move(&state, mv.as_ref()).ok_or_else(|| mv.as_ref().to_owned())?;
        }
        Ok(state)
    }
}

// ---------------------------------------------------------------------------------------------
// Cubi NxNxN (2x2, 3x3 e 4x4)
// ---------------------------------------------------------------------------------------------
// Assi: x = R, y = U, z = F (terna destrorsa, z verso chi guarda). Per ogni faccia: normale,
// vettore "destra" e "su" come la si vede nel net standard (U sopra F, D sotto F, fila L F R B).

/// Facce dei cubi nell'ordine di Kociemba.
pub const CUBE_FACE_ORDER: [&str; 6] = ["U", "R", "F", "D", "L", "B"];
/// Spazio tra le facce del net, in adesivi.
pub const NET_GAP: f64 = 0.12;

/// Normale, "destra" e "su" di una faccia del cubo.
fn cube_face(name: &str) -> (V3, V3, V3) {
    match name {
        "U" => ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        "R" => ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        "F" => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        "D" => ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        "L" => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        _ => ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    }
}

/// Angolo in alto a sinistra della faccia nel net a croce (facce di lato `size`).
pub fn net_origin(face: &str, size: f64) -> (f64, f64) {
    let (col, row) = match face {
        "U" => (1.0, 0.0),
        "L" => (0.0, 1.0),
        "F" => (1.0, 1.0),
        "R" => (2.0, 1.0),
        "B" => (3.0, 1.0),
        _ => (1.0, 2.0),
    };
    (col * (size + NET_GAP), row * (size + NET_GAP))
}

/// Rotazioni di tutto il puzzle attorno agli assi dei cubi.
fn cube_rotations() -> Vec<(String, MoveDef)> {
    [("x", "R"), ("y", "U"), ("z", "F")]
        .into_iter()
        .map(|(rotation, face)| (rotation.to_owned(), MoveDef::new(cube_face(face).0, -1e9, -PI / 2.0, 4)))
        .collect()
}

fn build_cube(kind: Puzzle, n: usize) -> GeoPuzzle {
    let size = n as f64;
    let h = size / 2.0;
    let mut stickers = Vec::new();
    let (mut face_polys3, mut face_polys2) = (Vec::new(), Vec::new());
    for (fi, name) in CUBE_FACE_ORDER.into_iter().enumerate() {
        let (normal, right, up) = cube_face(name);
        let (ox, oy) = net_origin(name, size);
        let at = |u: f64, v: f64| add(add(scale(normal, h), scale(right, u)), scale(up, v));
        face_polys3.push(vec![at(-h, h), at(h, h), at(h, -h), at(-h, -h)]);
        face_polys2.push(vec![[ox, oy], [ox + size, oy], [ox + size, oy + size], [ox, oy + size]]);
        for r in 0..n {
            for c in 0..n {
                let (r, c) = (r as f64, c as f64);
                let (u0, v0) = (c - h, h - r);
                let poly3 = vec![at(u0, v0), at(u0 + 1.0, v0), at(u0 + 1.0, v0 - 1.0), at(u0, v0 - 1.0)];
                let poly2 = vec![[ox + c, oy + r], [ox + c + 1.0, oy + r], [ox + c + 1.0, oy + r + 1.0], [ox + c, oy + r + 1.0]];
                stickers.push(Sticker::new(fi, poly3, poly2));
            }
        }
    }
    let mut moves = Vec::new();
    for name in CUBE_FACE_ORDER {
        let normal = cube_face(name).0;
        // orario visto dall'esterno = rotazione negativa attorno alla normale uscente
        moves.push((name.to_owned(), MoveDef::new(normal, h - 1.0 + 1e-6, -PI / 2.0, 4)));
        moves.push((format!("{name}w"), MoveDef::new(normal, h - 2.0 + 1e-6, -PI / 2.0, 4)));
        for layers in 3..n {
            moves.push((format!("{layers}{name}w"), MoveDef::new(normal, h - layers as f64 + 1e-6, -PI / 2.0, 4)));
        }
    }
    moves.extend(cube_rotations());
    if n == 3 {
        // strato centrale: M come L, E come D, S come F
        for (slice, face) in [("M", "L"), ("E", "D"), ("S", "F")] {
            let md = MoveDef { upper: 0.5, ..MoveDef::new(cube_face(face).0, -0.5, -PI / 2.0, 4) };
            moves.push((slice.to_owned(), md));
        }
    }
    let mut planes = Vec::new();
    for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        for k in 1..n {
            planes.push((axis, -h + k as f64));
        }
    }
    let faces = CUBE_FACE_ORDER.to_vec();
    GeoPuzzle::new(kind, faces, stickers, moves, planes, face_polys3, face_polys2)
}

// ---------------------------------------------------------------------------------------------
// Pyraminx
// ---------------------------------------------------------------------------------------------

fn build_pyraminx() -> GeoPuzzle {
    let s3 = 3.0_f64.sqrt();
    let height = 6.0_f64.sqrt(); // altezza del tetraedro di spigolo 3
    let raw = [("U", [0.0, height, 0.0]), ("L", [-1.5, 0.0, s3 / 2.0]), ("R", [1.5, 0.0, s3 / 2.0]), ("B", [0.0, 0.0, -s3])];
    let mut center = [0.0; 3];
    for (_, v) in raw {
        center = add(center, v);
    }
    let center = scale(center, 1.0 / 4.0);
    let vertex = |name: &str| sub(raw.iter().find(|(n, _)| *n == name).expect("vertice").1, center);
    let h2 = 3.0 * s3 / 2.0;
    let (u2, l2, r2) = ([0.0, 0.0], [-1.5, h2], [1.5, h2]);
    // net: F al centro con la punta in alto, L e R ai lati (punta in basso), D sotto
    let faces: [(&str, [&str; 3], [V2; 3]); 4] = [
        ("F", ["U", "L", "R"], [u2, l2, r2]),
        ("L", ["U", "B", "L"], [u2, [-3.0, 0.0], l2]),
        ("R", ["U", "R", "B"], [u2, r2, [3.0, 0.0]]),
        ("D", ["L", "B", "R"], [l2, [0.0, 2.0 * h2], r2]),
    ];
    let mut stickers = Vec::new();
    let (mut face_polys3, mut face_polys2) = (Vec::new(), Vec::new());
    for (fi, (_, corners, [a2, b2, c2])) in faces.into_iter().enumerate() {
        let (a, b, c) = (vertex(corners[0]), vertex(corners[1]), vertex(corners[2]));
        face_polys3.push(vec![a, b, c]);
        face_polys2.push(vec![a2, b2, c2]);
        let p3 = |(i, j): (usize, usize)| add(add(a, scale(sub(b, a), i as f64 / 3.0)), scale(sub(c, a), j as f64 / 3.0));
        let p2 = |(i, j): (usize, usize)| {
            let (fi, fj) = (i as f64 / 3.0, j as f64 / 3.0);
            [a2[0] + fi * (b2[0] - a2[0]) + fj * (c2[0] - a2[0]), a2[1] + fi * (b2[1] - a2[1]) + fj * (c2[1] - a2[1])]
        };
        for i in 0..3 {
            for j in 0..3 - i {
                let mut triangles = vec![[(i, j), (i + 1, j), (i, j + 1)]];
                if i + j <= 1 {
                    triangles.push([(i + 1, j), (i + 1, j + 1), (i, j + 1)]);
                }
                for tri in triangles {
                    stickers.push(Sticker::new(fi, tri.map(p3).to_vec(), tri.map(p2).to_vec()));
                }
            }
        }
    }
    let mut moves = Vec::new();
    let mut planes = Vec::new();
    for name in ["U", "L", "R", "B"] {
        let v = vertex(name);
        let (axis, tip) = (unit(v), norm(v));
        moves.push((name.to_owned(), MoveDef::new(axis, tip - 2.0 * height / 3.0 + 1e-6, -2.0 * PI / 3.0, 3)));
        moves.push((name.to_lowercase(), MoveDef::new(axis, tip - height / 3.0 + 1e-6, -2.0 * PI / 3.0, 3)));
        planes.push((axis, tip - height / 3.0));
        planes.push((axis, tip - 2.0 * height / 3.0));
    }
    GeoPuzzle::new(Puzzle::Pyraminx, vec!["F", "L", "R", "D"], stickers, moves, planes, face_polys3, face_polys2)
}

// ---------------------------------------------------------------------------------------------
// Skewb
// ---------------------------------------------------------------------------------------------
// Notazione WCA (regolamento 12h, orientamento 4d5): bianco sopra, verde davanti. Le mosse
// girano la metà attorno a un vertice: R = DRB, U = UBL, L = DFL, B = DBL.

fn build_skewb() -> GeoPuzzle {
    let mut stickers = Vec::new();
    let (mut face_polys3, mut face_polys2) = (Vec::new(), Vec::new());
    for (fi, name) in CUBE_FACE_ORDER.into_iter().enumerate() {
        let (normal, right, up) = cube_face(name);
        let (ox, oy) = net_origin(name, 2.0);
        let p3 = |(u, v): (f64, f64)| add(add(normal, scale(right, u)), scale(up, v));
        let p2 = |(u, v): (f64, f64)| [ox + (u + 1.0), oy + (1.0 - v)];
        let outline = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        face_polys3.push(outline.map(p3).to_vec());
        face_polys2.push(outline.map(p2).to_vec());
        let pieces: [&[(f64, f64)]; 5] = [
            &[(-1.0, 0.0), (0.0, 1.0), (1.0, 0.0), (0.0, -1.0)], // centro (quadrato ruotato)
            &[(-1.0, 1.0), (0.0, 1.0), (-1.0, 0.0)],             // angolo in alto a sinistra
            &[(1.0, 1.0), (1.0, 0.0), (0.0, 1.0)],               // in alto a destra
            &[(-1.0, -1.0), (-1.0, 0.0), (0.0, -1.0)],           // in basso a sinistra
            &[(1.0, -1.0), (0.0, -1.0), (1.0, 0.0)],             // in basso a destra
        ];
        for points in pieces {
            stickers.push(Sticker::new(fi, points.iter().copied().map(p3).collect(), points.iter().copied().map(p2).collect()));
        }
    }
    let mut moves = Vec::new();
    let mut planes = Vec::new();
    for (name, axis) in [("R", [1.0, -1.0, -1.0]), ("U", [-1.0, 1.0, -1.0]), ("L", [-1.0, -1.0, 1.0]), ("B", [-1.0, -1.0, -1.0])] {
        let axis = scale(axis, 1.0 / 3.0_f64.sqrt());
        moves.push((name.to_owned(), MoveDef::new(axis, 1e-6, -2.0 * PI / 3.0, 3)));
        planes.push((axis, 0.0));
    }
    moves.extend(cube_rotations());
    GeoPuzzle::new(Puzzle::Skewb, CUBE_FACE_ORDER.to_vec(), stickers, moves, planes, face_polys3, face_polys2)
}

// ---------------------------------------------------------------------------------------------
// Megaminx
// ---------------------------------------------------------------------------------------------
// Facce e notazione di TNoodle: U sopra, F davanti; attorno a U in senso orario (visto da
// sopra) F, L, BL, BR, R; sotto le facce opposte. Pochmann (regolamento 12d): "R++" gira di 2/5
// tutto tranne lo strato di L attorno all'asse di DBR, "D++" tutto tranne lo strato di U.

/// Facce del Megaminx, nell'ordine dei colori.
pub const MINX_FACE_ORDER: [&str; 12] = ["U", "BL", "BR", "R", "F", "L", "D", "DR", "DBR", "B", "DBL", "DL"];
/// Spazio tra le facce nel net, in raggi di faccia.
pub const MINX_GAP: f64 = 0.06;

fn minx_normals() -> HashMap<&'static str, V3> {
    let tilt = (1.0 / 5.0_f64.sqrt()).acos(); // angolo tra le normali di due facce vicine
    let mut normals = HashMap::from([("U", [0.0, 1.0, 0.0])]);
    // attorno a U: azimut in gradi, da +z verso +x
    for (face, azimuth) in [("F", 0.0_f64), ("L", -72.0), ("BL", -144.0), ("BR", 144.0), ("R", 72.0)] {
        let a = azimuth.to_radians();
        normals.insert(face, [tilt.sin() * a.sin(), tilt.cos(), tilt.sin() * a.cos()]);
    }
    for (face, opposite) in [("U", "D"), ("F", "B"), ("L", "DBR"), ("BL", "DR"), ("BR", "DL"), ("R", "DBL")] {
        normals.insert(opposite, scale(normals[face], -1.0));
    }
    normals
}

/// Due assi nel piano della faccia con e1 × e2 = n.
fn face_basis(n: V3) -> (V3, V3) {
    let reference = if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let e1 = unit(cross(reference, n));
    (e1, cross(n, e1))
}

/// Intersezione delle rette p1-p2 e p3-p4 nel piano.
fn line_intersection(p1: V2, p2: V2, p3: V2, p4: V2) -> V2 {
    let cross2 = |a: V2, b: V2| a[0] * b[1] - a[1] * b[0];
    let (d1, d2) = ([p2[0] - p1[0], p2[1] - p1[1]], [p4[0] - p3[0], p4[1] - p3[1]]);
    let t = cross2([p3[0] - p1[0], p3[1] - p1[1]], d2) / cross2(d1, d2);
    [p1[0] + t * d1[0], p1[1] + t * d1[1]]
}

/// Gli 11 adesivi di una faccia come nelle immagini di TNoodle: angoli (aquiloni) e spigoli
/// (trapezi) alternati attorno al pentagono centrale.
fn minx_face_stickers(pent: &[V2]) -> Vec<Vec<V2>> {
    let mix = |a: V2, b: V2, k: f64| [k * a[0] + (1.0 - k) * b[0], k * a[1] + (1.0 - k) * b[1]];
    let mut xs: Vec<V2> = (0..5).map(|i| mix(pent[i], pent[(i + 1) % 5], 0.6)).collect();
    xs.extend((0..5).map(|i| mix(pent[i], pent[(i + 1) % 5], 0.4)));
    let inner: Vec<V2> = (0..5).map(|i| line_intersection(xs[i], xs[5 + (3 + i) % 5], xs[(i + 1) % 5], xs[5 + (4 + i) % 5])).collect();
    let mut out = Vec::new();
    for i in 0..5 {
        out.push(vec![pent[i], xs[i], inner[i], xs[5 + (4 + i) % 5]]);
        out.push(vec![xs[i], xs[i + 5], inner[(i + 1) % 5], inner[i]]);
    }
    out.push(inner);
    out
}

/// Soluzione del sistema di tre equazioni `rows · v = 1`.
fn solve_ones(rows: [V3; 3]) -> V3 {
    let det = dot(rows[0], cross(rows[1], rows[2]));
    let ones = [1.0, 1.0, 1.0];
    let column = |k: usize| [rows[0][k], rows[1][k], rows[2][k]];
    let replaced = |k: usize| {
        let mut columns = [column(0), column(1), column(2)];
        columns[k] = ones;
        dot(columns[0], cross(columns[1], columns[2]))
    };
    [replaced(0) / det, replaced(1) / det, replaced(2) / det]
}

fn close(a: V3, b: V3) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-8 + 1e-5 * b[k].abs())
}

fn build_megaminx() -> GeoPuzzle {
    let normals = minx_normals();
    let names = MINX_FACE_ORDER;
    let n = |face: &str| normals[face];
    // vertici: ogni vertice è comune a tre facce vicine (piani a distanza 1 dal centro)
    let near: HashMap<&str, Vec<&str>> = names
        .iter()
        .map(|&f| (f, names.iter().copied().filter(|&g| g != f && (dot(n(f), n(g)) - 1.0 / 5.0_f64.sqrt()).abs() < 1e-6).collect()))
        .collect();
    let mut face_vertices: HashMap<&str, Vec<V3>> = HashMap::new();
    for f in names {
        let mut vertices = Vec::new();
        for &g in &near[f] {
            for &h in &near[f] {
                if g < h && near[g].contains(&h) {
                    vertices.push(solve_ones([n(f), n(g), n(h)]));
                }
            }
        }
        let (e1, e2) = face_basis(n(f));
        let c = n(f);
        // in senso antiorario visto da fuori
        let angle = |v: &V3| dot(sub(*v, c), e2).atan2(dot(sub(*v, c), e1));
        vertices.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
        face_vertices.insert(f, vertices);
    }
    let radius = norm(sub(face_vertices["U"][0], n("U")));

    // net: due "fiori", U visto da sopra e D visto da sotto, con il retro in alto
    let unfold = |center: &str, f: &str| -> Vec<V3> {
        let points = &face_vertices[f];
        if f == center {
            return points.clone();
        }
        let shared = *points.iter().find(|v| face_vertices[center].iter().any(|w| close(**v, *w))).expect("facce vicine");
        let axis = unit(cross(n(f), n(center)));
        let rotation = rotation_matrix(axis, dot(n(f), n(center)).clamp(-1.0, 1.0).acos());
        points.iter().map(|v| add(rotate(&rotation, sub(*v, shared)), shared)).collect()
    };
    let flowers: [(&str, f64, [&str; 6]); 2] =
        [("U", 1.0, ["U", "F", "L", "BL", "BR", "R"]), ("D", -1.0, ["D", "B", "DBR", "DBL", "DR", "DL"])];
    let mut flat: HashMap<&str, Vec<V2>> = HashMap::new();
    for (center, flip, faces) in flowers {
        // D visto da sotto: destra e sinistra scambiate
        for f in faces {
            let mut points: Vec<V2> = unfold(center, f).iter().map(|v| [flip * v[0], v[2]]).collect();
            if f != center {
                // un po' di spazio attorno alla faccia centrale
                let k = points.len() as f64;
                let away = [points.iter().map(|p| p[0]).sum::<f64>() / k, points.iter().map(|p| p[1]).sum::<f64>() / k];
                let length = (away[0] * away[0] + away[1] * away[1]).sqrt();
                for p in &mut points {
                    p[0] += away[0] / length * MINX_GAP * radius;
                    p[1] += away[1] / length * MINX_GAP * radius;
                }
            }
            flat.insert(f, points);
        }
    }
    let xs = |faces: [&str; 6]| faces.into_iter().flat_map(|f| flat[f].iter().map(|p| p[0])).collect::<Vec<f64>>();
    let u_right = xs(flowers[0].2).into_iter().fold(f64::NEG_INFINITY, f64::max);
    let d_left = xs(flowers[1].2).into_iter().fold(f64::INFINITY, f64::min);
    for f in flowers[1].2 {
        for p in flat.get_mut(f).expect("faccia del fiore") {
            p[0] += u_right - d_left + 3.0 * MINX_GAP * radius;
        }
    }

    let mut stickers = Vec::new();
    let (mut face_polys3, mut face_polys2) = (Vec::new(), Vec::new());
    for (fi, f) in names.into_iter().enumerate() {
        let pent = &face_vertices[f];
        let c = n(f);
        let (e1, e2) = face_basis(c);
        let in_plane = |v: V3| [dot(sub(v, c), e1), dot(sub(v, c), e2)];
        let pent2: Vec<V2> = pent.iter().map(|&v| in_plane(v)).collect();
        // trasformazione affine faccia → net, ricavata da tre vertici (i punti sono complanari)
        let net = &flat[f];
        let (o, a, b) = (pent2[0], pent2[1], pent2[2]);
        let (ax, ay, bx, by) = (a[0] - o[0], a[1] - o[1], b[0] - o[0], b[1] - o[1]);
        let det = ax * by - ay * bx;
        let p2 = |q: V2| -> V2 {
            let (x, y) = (q[0] - o[0], q[1] - o[1]);
            let (s, t) = ((x * by - y * bx) / det, (ax * y - ay * x) / det);
            [net[0][0] + s * (net[1][0] - net[0][0]) + t * (net[2][0] - net[0][0]), net[0][1] + s * (net[1][1] - net[0][1]) + t * (net[2][1] - net[0][1])]
        };
        face_polys3.push(pent.clone());
        face_polys2.push(pent2.iter().map(|&q| p2(q)).collect());
        // adesivi costruiti nel piano della faccia, poi riportati nello spazio
        for poly in minx_face_stickers(&pent2) {
            let points3 = poly.iter().map(|q| add(add(c, scale(e1, q[0])), scale(e2, q[1]))).collect();
            stickers.push(Sticker::new(fi, points3, poly.iter().map(|&q| p2(q)).collect()));
        }
    }

    // soglia dello strato di una faccia: i 15 adesivi delle facce vicine che girano con lei
    let mut depths: Vec<f64> = stickers.iter().filter(|s| s.face != 0).map(|s| dot(s.center, n("U"))).collect();
    depths.sort_by(|a, b| b.total_cmp(a));
    assert!(depths[14] - depths[15] >= 1e-6, "megaminx: strati non separati");
    let layer = (depths[14] + depths[15]) / 2.0;
    let mut moves: Vec<(String, MoveDef)> =
        names.iter().map(|&f| (f.to_owned(), MoveDef::new(n(f), layer, -2.0 * PI / 5.0, 5))).collect();
    // Pochmann: tutto tranne lo strato opposto, 2/5 di giro ("R++", "R--", "D++", "D--")
    for (name, axis_face) in [("R", "DBR"), ("D", "D")] {
        for (sign, steps) in [("++", 2), ("--", -2)] {
            let md = MoveDef { only_steps: Some(steps), ..MoveDef::new(n(axis_face), -layer, -2.0 * PI / 5.0, 5) };
            moves.push((format!("{name}{sign}"), md));
        }
    }
    let planes = names.iter().map(|&f| (n(f), layer)).collect();
    GeoPuzzle::new(Puzzle::Megaminx, names.to_vec(), stickers, moves, planes, face_polys3, face_polys2)
}

// ---------------------------------------------------------------------------------------------
// FTO (Face-Turning Octahedron)
// ---------------------------------------------------------------------------------------------
// Ottaedro regolare con U orizzontale sopra (normale +y) e F davanti in basso, orientamento
// Corner-in-Front (notazione di Gottlieb: U, F, R, L, D, B, BR, BL; coppie opposte U-D, F-B,
// R-BL, L-BR). Ogni faccia ha 9 adesivi triangolari (griglia 3x3, 72 in tutto).

/// Facce dell'FTO, nell'ordine dei colori.
pub const FTO_FACE_ORDER: [&str; 8] = ["U", "F", "R", "L", "D", "B", "BR", "BL"];

fn build_fto() -> GeoPuzzle {
    let s2 = 2.0_f64.sqrt();
    let s3 = 3.0_f64.sqrt();
    let s6 = 6.0_f64.sqrt();
    let y = 1.0 / s3;
    // vertici dell'ottaedro regolare di spigolo sqrt(2), con U a y = +1/sqrt(3) e D a -1/sqrt(3)
    let vf = [0.0, y, s2 / s3];
    let vul = [-1.0 / s2, y, -1.0 / s6];
    let vur = [1.0 / s2, y, -1.0 / s6];
    let vb = [0.0, -y, -s2 / s3];
    let vdl = [-1.0 / s2, -y, 1.0 / s6];
    let vdr = [1.0 / s2, -y, 1.0 / s6];
    let vertex = |name: &str| match name {
        "VF" => vf,
        "VUL" => vul,
        "VUR" => vur,
        "VB" => vb,
        "VDL" => vdl,
        _ => vdr,
    };
    // net: due fiori da 4 triangoli (F con L, R, D a sinistra; B con U, BR, BL a destra)
    let h2 = 3.0 * s3 / 2.0;
    let dx = 6.4;
    let faces: [(&str, [&str; 3], [V2; 3]); 8] = [
        // destra: B al centro (punta in basso) con U sopra, BR a sinistra e BL a destra
        ("U", ["VUL", "VF", "VUR"], [[dx + 1.5, h2], [dx, 0.0], [dx - 1.5, h2]]),
        // sinistra: F al centro (punta in alto) con L, R ai lati e D sotto
        ("F", ["VF", "VDL", "VDR"], [[0.0, 0.0], [-1.5, h2], [1.5, h2]]),
        ("R", ["VF", "VDR", "VUR"], [[0.0, 0.0], [1.5, h2], [3.0, 0.0]]),
        ("L", ["VF", "VUL", "VDL"], [[0.0, 0.0], [-3.0, 0.0], [-1.5, h2]]),
        ("D", ["VDL", "VB", "VDR"], [[-1.5, h2], [0.0, 2.0 * h2], [1.5, h2]]),
        ("B", ["VB", "VUL", "VUR"], [[dx, 2.0 * h2], [dx + 1.5, h2], [dx - 1.5, h2]]),
        ("BR", ["VB", "VUR", "VDR"], [[dx, 2.0 * h2], [dx - 1.5, h2], [dx - 3.0, 2.0 * h2]]),
        ("BL", ["VB", "VDL", "VUL"], [[dx, 2.0 * h2], [dx + 3.0, 2.0 * h2], [dx + 1.5, h2]]),
    ];
    let mut stickers = Vec::new();
    let (mut face_polys3, mut face_polys2) = (Vec::new(), Vec::new());
    let mut normals: HashMap<&str, V3> = HashMap::new();
    for (fi, (name, corners, [a2, b2, c2])) in faces.into_iter().enumerate() {
        let (a, b, c) = (vertex(corners[0]), vertex(corners[1]), vertex(corners[2]));
        let center = mean(&[a, b, c]);
        let mut n = unit(cross(sub(b, a), sub(c, a)));
        if dot(n, center) < 0.0 {
            n = scale(n, -1.0);
        }
        normals.insert(name, n);
        face_polys3.push(vec![a, b, c]);
        face_polys2.push(vec![a2, b2, c2]);
        let p3 = |(i, j): (usize, usize)| add(add(a, scale(sub(b, a), i as f64 / 3.0)), scale(sub(c, a), j as f64 / 3.0));
        let p2 = |(i, j): (usize, usize)| {
            let (fi, fj) = (i as f64 / 3.0, j as f64 / 3.0);
            [a2[0] + fi * (b2[0] - a2[0]) + fj * (c2[0] - a2[0]), a2[1] + fi * (b2[1] - a2[1]) + fj * (c2[1] - a2[1])]
        };
        for i in 0..3 {
            for j in 0..3 - i {
                let mut triangles = vec![[(i, j), (i + 1, j), (i, j + 1)]];
                if i + j <= 1 {
                    triangles.push([(i + 1, j), (i + 1, j + 1), (i, j + 1)]);
                }
                for tri in triangles {
                    stickers.push(Sticker::new(fi, tri.map(p3).to_vec(), tri.map(p2).to_vec()));
                }
            }
        }
    }
    // due piani di taglio per asse, a +-1 / (3 * sqrt(3)) dal centro
    let cut = 1.0 / (3.0 * s3);
    let mut moves = Vec::new();
    for name in FTO_FACE_ORDER {
        let axis = normals[name];
        moves.push((name.to_owned(), MoveDef::new(axis, cut + 1e-6, -2.0 * PI / 3.0, 3)));
        moves.push((format!("{name}w"), MoveDef::new(axis, -cut + 1e-6, -2.0 * PI / 3.0, 3)));
    }
    let mut planes = Vec::new();
    for name in ["U", "F", "R", "L"] {
        let axis = normals[name];
        planes.push((axis, cut));
        planes.push((axis, -cut));
    }
    GeoPuzzle::new(Puzzle::Fto, FTO_FACE_ORDER.to_vec(), stickers, moves, planes, face_polys3, face_polys2)
}

/// Il modello di un puzzle ad adesivi (costruito la prima volta che serve); `None` per
/// Square-1 e Clock, che hanno modelli propri.
pub fn get_puzzle(kind: Puzzle) -> Option<&'static GeoPuzzle> {
    static CACHE: [OnceLock<GeoPuzzle>; 10] = [const { OnceLock::new() }; 10];
    let (slot, build): (usize, fn() -> GeoPuzzle) = match kind {
        Puzzle::Cube2 => (0, || build_cube(Puzzle::Cube2, 2)),
        Puzzle::Cube3 => (1, || build_cube(Puzzle::Cube3, 3)),
        Puzzle::Cube4 => (2, || build_cube(Puzzle::Cube4, 4)),
        Puzzle::Cube5 => (3, || build_cube(Puzzle::Cube5, 5)),
        Puzzle::Cube6 => (4, || build_cube(Puzzle::Cube6, 6)),
        Puzzle::Cube7 => (5, || build_cube(Puzzle::Cube7, 7)),
        Puzzle::Pyraminx => (6, build_pyraminx),
        Puzzle::Skewb => (7, build_skewb),
        Puzzle::Megaminx => (8, build_megaminx),
        Puzzle::Fto => (9, build_fto),
        Puzzle::Sq1 | Puzzle::Clock => return None,
    };
    Some(CACHE[slot].get_or_init(build))
}

/// Vista iniziale in 3D di ogni puzzle, in gradi: rotazione orizzontale (0 = davanti) e
/// inclinazione dall'alto. Si vedono U, F e R.
pub fn default_view(kind: Puzzle) -> [f64; 2] {
    match kind {
        Puzzle::Skewb => [-40.0, 30.0],
        Puzzle::Pyraminx => [-28.0, 24.0],
        Puzzle::Megaminx => [-20.0, 32.0],
        Puzzle::Fto => [-8.0, 18.0],
        _ => [-35.0, 28.0],
    }
}
