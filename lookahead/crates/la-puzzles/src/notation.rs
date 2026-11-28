//! Notazione delle mosse: lettura di algoritmi e ricostruzioni.
//!
//! Gli algoritmi diventano liste di mosse con i nomi dei modelli: `R2'`, `Rw`, `3Rw`, `M`, `x`,
//! `R++`, `BL2'`, `(3,-1)`, `/`. Si accettano le varianti comuni: minuscole per le mosse larghe
//! (`r` = `Rw`), `R3` = `R'`, `R'2` = `R2'`, gruppi tra parentesi ripetuti (`(R U R' U')3`) o
//! invertiti (`(R U)'`), commenti con `//`. Ogni riga della ricostruzione è una fase: il
//! commento ne è il nome.

use std::fmt;

use crate::square1::norm_turn;

/// Un puzzle, cioè un modello con le sue mosse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Puzzle {
    Cube2,
    Cube3,
    Cube4,
    Cube5,
    Cube6,
    Cube7,
    Pyraminx,
    Skewb,
    Megaminx,
    Fto,
    Sq1,
    Clock,
}

impl Puzzle {
    /// Tutti i puzzle.
    pub const ALL: [Puzzle; 12] = [
        Puzzle::Cube2,
        Puzzle::Cube3,
        Puzzle::Cube4,
        Puzzle::Cube5,
        Puzzle::Cube6,
        Puzzle::Cube7,
        Puzzle::Pyraminx,
        Puzzle::Skewb,
        Puzzle::Megaminx,
        Puzzle::Fto,
        Puzzle::Sq1,
        Puzzle::Clock,
    ];

    /// Il nome del modello, come negli eventi.
    pub fn as_str(self) -> &'static str {
        match self {
            Puzzle::Cube2 => "cube2",
            Puzzle::Cube3 => "cube3",
            Puzzle::Cube4 => "cube4",
            Puzzle::Cube5 => "cube5",
            Puzzle::Cube6 => "cube6",
            Puzzle::Cube7 => "cube7",
            Puzzle::Pyraminx => "pyraminx",
            Puzzle::Skewb => "skewb",
            Puzzle::Megaminx => "megaminx",
            Puzzle::Fto => "fto",
            Puzzle::Sq1 => "sq1",
            Puzzle::Clock => "clock",
        }
    }

    pub fn from_name(name: &str) -> Option<Puzzle> {
        Puzzle::ALL.into_iter().find(|p| p.as_str() == name)
    }

    /// Lato del cubo, per i modelli con la notazione dei cubi.
    pub fn cube_size(self) -> Option<usize> {
        match self {
            Puzzle::Cube2 => Some(2),
            Puzzle::Cube3 => Some(3),
            Puzzle::Cube4 => Some(4),
            Puzzle::Cube5 => Some(5),
            Puzzle::Cube6 => Some(6),
            Puzzle::Cube7 => Some(7),
            _ => None,
        }
    }

    /// Modello ad adesivi (tutti tranne Square-1 e Clock).
    pub fn is_geometric(self) -> bool {
        !matches!(self, Puzzle::Sq1 | Puzzle::Clock)
    }

    /// Ha una notazione per le ricostruzioni (tutti tranne il Clock).
    pub fn has_recon(self) -> bool {
        self != Puzzle::Clock
    }
}

/// Mossa non valida: `token` è il pezzo di testo non riconosciuto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotationError {
    pub token: String,
}

impl NotationError {
    pub(crate) fn new(token: &str) -> NotationError {
        NotationError { token: token.to_owned() }
    }

    /// Il messaggio in italiano (`italian`) o in inglese.
    pub fn message(&self, italian: bool) -> String {
        if italian {
            format!("Mossa non riconosciuta: \u{201c}{}\u{201d}", self.token)
        } else {
            format!("Unrecognised move: \u{201c}{}\u{201d}", self.token)
        }
    }
}

impl fmt::Display for NotationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(true))
    }
}

impl std::error::Error for NotationError {}

/// Un algoritmo letto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alg {
    pub moves: Vec<String>,
    /// Una voce per riga non vuota: commento, prima mossa, mossa dopo l'ultima.
    pub lines: Vec<(String, usize, usize)>,
}

/// Nome della mossa per `steps` passi con il segno (`None` se non fa nulla).
fn steps_name(base: &str, steps: i64, order: i64) -> Option<String> {
    let suffix = match (order, steps.rem_euclid(order)) {
        (_, 0) => return None,
        (_, 1) => "",
        (4 | 5, 2) => "2",
        (5, 3) => "2'",
        _ => "'",
    };
    Some(format!("{base}{suffix}"))
}

/// Numero di passi con il segno scritto dopo una mossa (`2`, `'`, `2'`, `'2`, `3`), e la
/// posizione dopo il suffisso. `None` se il numero è troppo grande.
fn amount(text: &[char], pos: usize) -> Option<(i64, usize)> {
    let digits = |from: usize| text[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let first = digits(pos);
    let mut end = pos + first;
    let prime = text.get(end) == Some(&'\'');
    end += usize::from(prime);
    let second = digits(end);
    let number: String = if first > 0 { text[pos..pos + first].iter().collect() } else { text[end..end + second].iter().collect() };
    end += second;
    let n: i64 = if number.is_empty() { 1 } else { number.parse().ok()? };
    Some((if prime { -n } else { n }, end))
}

fn one_of(c: Option<&char>, set: &str) -> Option<char> {
    c.copied().filter(|c| set.contains(*c))
}

/// Mossa che comincia in `pos`: le mosse lette (nessuna se non fa nulla) e la posizione dopo.
/// `Ok(None)` se lì non comincia una mossa.
fn read_move(text: &[char], pos: usize, kind: Puzzle) -> Result<Option<(Vec<String>, usize)>, NotationError> {
    let at = |i: usize| text.get(i);
    let token = |from: usize, to: usize| text[from..to].iter().collect::<String>();
    let too_big = |from: usize| NotationError::new(token(from, text.len()).split_whitespace().next().unwrap_or_default());
    let turned = |base: &str, end: usize, order: i64| -> Result<Option<(Vec<String>, usize)>, NotationError> {
        let (steps, after) = amount(text, end).ok_or_else(|| too_big(pos))?;
        Ok(Some((steps_name(base, steps, order).into_iter().collect(), after)))
    };
    if let Some(n) = kind.cube_size() {
        // prima le mosse larghe con la "w", anche con il numero degli strati davanti
        let digit = at(pos).filter(|c| c.is_ascii_digit());
        let face_at = pos + usize::from(digit.is_some());
        if let Some(face) = one_of(at(face_at), "URFDLB")
            && at(face_at + 1) == Some(&'w')
        {
            let end = face_at + 2;
            let layers = digit.and_then(|d| d.to_digit(10)).map(|d| d as usize).unwrap_or(0);
            let base = if layers > 2 {
                if layers >= n {
                    return Err(NotationError::new(&token(pos, end)));
                }
                format!("{layers}{face}w")
            } else {
                format!("{face}w")
            };
            return turned(&base, end, 4);
        }
        if let Some(face) = one_of(at(pos), "URFDLB") {
            return turned(&face.to_string(), pos + 1, 4);
        }
        if let Some(face) = one_of(at(pos), "urfdlb") {
            return turned(&format!("{}w", face.to_ascii_uppercase()), pos + 1, 4);
        }
        if let Some(slice) = one_of(at(pos), "MES") {
            if n != 3 {
                return Err(NotationError::new(&slice.to_string()));
            }
            return turned(&slice.to_string(), pos + 1, 4);
        }
        if let Some(rotation) = one_of(at(pos), "xyz") {
            return turned(&rotation.to_string(), pos + 1, 4);
        }
        return Ok(None);
    }
    match kind {
        Puzzle::Pyraminx => match one_of(at(pos), "ULRBulrb") {
            Some(tip) => turned(&tip.to_string(), pos + 1, 3),
            None => Ok(None),
        },
        Puzzle::Skewb => {
            if let Some(corner) = one_of(at(pos), "RULB") {
                turned(&corner.to_string(), pos + 1, 3)
            } else if let Some(rotation) = one_of(at(pos), "xyz") {
                turned(&rotation.to_string(), pos + 1, 4)
            } else {
                Ok(None)
            }
        }
        Puzzle::Megaminx => {
            if let Some(face) = one_of(at(pos), "RD") {
                let sign = token(pos + 1, (pos + 3).min(text.len()));
                if sign == "++" || sign == "--" {
                    return Ok(Some((vec![format!("{face}{sign}")], pos + 3)));
                }
            }
            let rest = token(pos, (pos + 3).min(text.len()));
            let face = ["DBR", "DBL", "DR", "DL", "BR", "BL", "U", "F", "R", "L", "D", "B"].into_iter().find(|f| rest.starts_with(f));
            match face {
                Some(face) => turned(face, pos + face.len(), 5),
                None => Ok(None),
            }
        }
        Puzzle::Fto => {
            // notazione di Gottlieb: 8 facce (BR, BL prima di B), mosse larghe con "w", ordine 3
            let rest = token(pos, (pos + 2).min(text.len()));
            if let Some(face) = ["BR", "BL", "U", "D", "F", "B", "R", "L"].into_iter().find(|f| rest.starts_with(f)) {
                let after = pos + face.len();
                let (base, end) = if at(after) == Some(&'w') {
                    (format!("{face}w"), after + 1)
                } else {
                    (face.to_owned(), after)
                };
                return turned(&base, end, 3);
            }
            Ok(None)
        }
        Puzzle::Sq1 => {
            if at(pos) == Some(&'/') {
                return Ok(Some((vec!["/".to_owned()], pos + 1)));
            }
            Ok(read_sq1_turn(text, pos).map(|(top, bottom, end)| {
                let (top, bottom) = (norm_turn(top), norm_turn(bottom));
                (if top != 0 || bottom != 0 { vec![format!("({top},{bottom})")] } else { Vec::new() }, end)
            }))
        }
        _ => Err(NotationError::new(kind.as_str())),
    }
}

/// `(a,b)` con spazi liberi e segni meno: i due numeri e la posizione dopo la parentesi.
fn read_sq1_turn(text: &[char], pos: usize) -> Option<(i64, i64, usize)> {
    let skip = |mut i: usize| {
        while text.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        i
    };
    let number = |i: usize| -> Option<(i64, usize)> {
        let start = i;
        let mut end = i + usize::from(text.get(i) == Some(&'-'));
        let digits_from = end;
        while text.get(end).is_some_and(|c| c.is_ascii_digit()) {
            end += 1;
        }
        if end == digits_from {
            return None;
        }
        Some((text[start..end].iter().collect::<String>().parse().ok()?, end))
    };
    if text.get(pos) != Some(&'(') {
        return None;
    }
    let (top, after_top) = number(skip(pos + 1))?;
    let comma = skip(after_top);
    if text.get(comma) != Some(&',') {
        return None;
    }
    let (bottom, after_bottom) = number(skip(comma + 1))?;
    let close = skip(after_bottom);
    (text.get(close) == Some(&')')).then_some((top, bottom, close + 1))
}

/// L'algoritmo inverso: mosse in ordine opposto, ognuna al contrario.
pub fn invert(moves: &[String]) -> Vec<String> {
    moves.iter().rev().map(|m| invert_move(m)).collect()
}

/// La mossa al contrario.
pub fn invert_move(mv: &str) -> String {
    if mv == "/" {
        return mv.to_owned();
    }
    if let Some(inner) = mv.strip_prefix('(').and_then(|m| m.strip_suffix(')'))
        && let Some((top, bottom)) = inner.split_once(',')
        && let (Ok(top), Ok(bottom)) = (top.trim().parse::<i64>(), bottom.trim().parse::<i64>())
    {
        return format!("({},{})", norm_turn(-top), norm_turn(-bottom));
    }
    if let Some(base) = mv.strip_suffix("++") {
        return format!("{base}--");
    }
    if let Some(base) = mv.strip_suffix("--") {
        return format!("{base}++");
    }
    match mv.strip_suffix('\'') {
        Some(base) => base.to_owned(),
        None => format!("{mv}'"),
    }
}

/// Le righe di un testo, qualunque sia il modo in cui vanno a capo (LF, CR LF o CR).
fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' || bytes[i] == b'\r' {
            lines.push(&text[start..i]);
            i += if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
            start = i;
        } else {
            i += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Legge un algoritmo o una ricostruzione per il modello `kind`.
pub fn parse(text: &str, kind: Puzzle) -> Result<Alg, NotationError> {
    let mut alg = Alg::default();
    for raw_line in split_lines(text) {
        let (body, comment) = raw_line.split_once("//").unwrap_or((raw_line, ""));
        let start = alg.moves.len();
        alg.moves.extend(parse_line(body, kind)?);
        if !body.trim().is_empty() || !comment.trim().is_empty() {
            alg.lines.push((comment.trim().to_owned(), start, alg.moves.len()));
        }
    }
    Ok(alg)
}

fn parse_line(line: &str, kind: Puzzle) -> Result<Vec<String>, NotationError> {
    let text: Vec<char> = line.chars().collect();
    let mut stack: Vec<Vec<String>> = vec![Vec::new()];
    let mut pos = 0;
    while pos < text.len() {
        let ch = text[pos];
        if ch.is_whitespace() || ch == ',' || ch == ';' {
            pos += 1;
            continue;
        }
        if let Some((moves, end)) = read_move(&text, pos, kind)? {
            stack.last_mut().expect("mai vuota").extend(moves);
            pos = end;
            continue;
        }
        if ch == '(' || ch == '[' {
            stack.push(Vec::new());
            pos += 1;
            continue;
        }
        let token_end = (pos..text.len()).find(|&i| text[i].is_whitespace()).unwrap_or(text.len());
        let unknown = || NotationError::new(&text[pos..token_end].iter().collect::<String>());
        if (ch == ')' || ch == ']') && stack.len() > 1 {
            let group = stack.pop().expect("più di una");
            let (steps, end) = amount(&text, pos + 1).ok_or_else(unknown)?;
            let group = if steps < 0 { invert(&group) } else { group };
            let times = usize::try_from(steps.unsigned_abs()).map_err(|_| unknown())?;
            if group.len().saturating_mul(times) > 100_000 {
                return Err(unknown());
            }
            let top = stack.last_mut().expect("mai vuota");
            for _ in 0..times {
                top.extend(group.iter().cloned());
            }
            pos = end;
            continue;
        }
        return Err(unknown());
    }
    if stack.len() > 1 {
        return Err(NotationError::new("("));
    }
    Ok(stack.pop().expect("mai vuota"))
}

/// Rotazione di tutto il puzzle (`x`, `y`, `z` e le loro varianti).
pub fn is_rotation(mv: &str) -> bool {
    mv.starts_with(['x', 'y', 'z'])
}

/// Mossa di fetta centrale del 3x3 (`M`, `E`, `S` e le loro varianti).
pub fn is_slice(mv: &str) -> bool {
    mv.starts_with(['M', 'E', 'S'])
}

/// Mosse in STM: facce, strati larghi e slice contano 1, le rotazioni 0; nello Square-1 ogni
/// `/` e ogni `(x,y)` contano 1.
pub fn stm(moves: &[String]) -> usize {
    moves.iter().filter(|m| !is_rotation(m)).count()
}

/// Mosse in OBTM (regolamento WCA 12a per l'FMC): facce esterne e mosse larghe contano 1,
/// le rotazioni 0, le fette centrali (`M`, `E`, `S`) contano 2.
pub fn obtm(moves: &[String]) -> usize {
    moves
        .iter()
        .map(|m| {
            if is_rotation(m) {
                0
            } else if is_slice(m) {
                2
            } else {
                1
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moves(text: &str, kind: Puzzle) -> Vec<String> {
        parse(text, kind).unwrap().moves
    }

    #[test]
    fn varianti_dei_cubi() {
        assert_eq!(moves("R U2 R' r Rw2' 3Rw x R3 R'2 R4", Puzzle::Cube4), ["R", "U2", "R'", "Rw", "Rw2", "3Rw", "x", "R'", "R2"]);
        assert_eq!(parse("M", Puzzle::Cube4).unwrap_err().token, "M");
        assert_eq!(parse("3Rw", Puzzle::Cube3).unwrap_err().token, "3Rw");
        assert_eq!(parse("R Q2 U", Puzzle::Cube3).unwrap_err().token, "Q2");
        assert_eq!(moves("M2 E' S", Puzzle::Cube3), ["M2", "E'", "S"]);
    }

    #[test]
    fn righe_con_ogni_a_capo() {
        assert_eq!(split_lines("a\nb"), ["a", "b"]);
        assert_eq!(split_lines("a\n"), ["a"]);
        assert_eq!(split_lines("a\r"), ["a"]);
        assert_eq!(split_lines("a\r\nb\rc"), ["a", "b", "c"]);
        assert_eq!(split_lines("\n"), [""]);
        assert!(split_lines("").is_empty());
    }

    #[test]
    fn gruppi_e_righe() {
        assert_eq!(moves("(R U)2 (R U)'", Puzzle::Cube3), ["R", "U", "R", "U", "U'", "R'"]);
        let alg = parse("R U // croce\n\n// solo commento\nx y", Puzzle::Cube3).unwrap();
        assert_eq!(alg.lines, [("croce".to_owned(), 0, 2), ("solo commento".to_owned(), 2, 2), (String::new(), 2, 4)]);
        assert_eq!(stm(&alg.moves), 2);
        assert_eq!(obtm(&moves("R U2 Rw' x y2 M2 E' S", Puzzle::Cube3)), 9);
        assert_eq!(parse("R (U", Puzzle::Cube3).unwrap_err().token, "(");
    }

    #[test]
    fn square_uno_e_megaminx() {
        assert_eq!(moves("(1, 0) / ( -5 , 6 ) (12,0)", Puzzle::Sq1), ["(1,0)", "/", "(-5,6)"]);
        assert_eq!(moves("R++ D-- U2' BL DBR3", Puzzle::Megaminx), ["R++", "D--", "U2'", "BL", "DBR2'"]);
        assert_eq!(invert(&moves("R++ U2'", Puzzle::Megaminx)), ["U2", "R--"]);
        assert_eq!(invert(&moves("(3,-1) / (6,0)", Puzzle::Sq1)), ["(6,0)", "/", "(-3,1)"]);
    }
}
