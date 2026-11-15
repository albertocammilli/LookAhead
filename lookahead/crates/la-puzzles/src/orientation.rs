//! Colori del cubo fisico per ognuno dei 24 modi di tenerlo (colore sopra e colore davanti).

/// I sei colori, con la direzione della loro faccia nel cubo tenuto come da regolamento
/// (bianco sopra, verde davanti): x = destra, y = su, z = verso chi guarda.
pub const COLORS: [(&str, [i8; 3], char); 6] = [
    ("white", [0, 1, 0], 'U'),
    ("yellow", [0, -1, 0], 'D'),
    ("green", [0, 0, 1], 'F'),
    ("blue", [0, 0, -1], 'B'),
    ("red", [1, 0, 0], 'R'),
    ("orange", [-1, 0, 0], 'L'),
];

/// Nome di un colore nella lingua dell'interfaccia.
pub fn color_name(color: &str, italian: bool) -> &'static str {
    match (color, italian) {
        ("white", true) => "Bianco",
        ("yellow", true) => "Giallo",
        ("green", true) => "Verde",
        ("blue", true) => "Blu",
        ("red", true) => "Rosso",
        ("orange", true) => "Arancione",
        ("white", false) => "White",
        ("yellow", false) => "Yellow",
        ("green", false) => "Green",
        ("blue", false) => "Blue",
        ("red", false) => "Red",
        ("orange", false) => "Orange",
        _ => "",
    }
}

fn vector(color: &str) -> Option<[i8; 3]> {
    COLORS.iter().find(|c| c.0 == color).map(|c| c.1)
}

/// I colori che possono stare davanti con `top` sopra (un colore sconosciuto vale giallo).
pub fn fronts(top: &str) -> Vec<&'static str> {
    let up = vector(top).unwrap_or([0, -1, 0]);
    COLORS.iter().filter(|c| up.iter().zip(c.1).map(|(a, b)| a * b).sum::<i8>() == 0).map(|c| c.0).collect()
}

/// Le facce di partenza nell'ordine URFDLB del modello: la faccia `out[0]` del cubo tenuto
/// come da regolamento è quella che si vede sopra, e così via. Destra = sopra × davanti.
/// `None` se i due colori non sono adiacenti (o non esistono).
pub fn face_order(top: &str, front: &str) -> Option<String> {
    let (up, forward) = (vector(top)?, vector(front)?);
    if !fronts(top).contains(&front) {
        return None;
    }
    let right = [
        up[1] * forward[2] - up[2] * forward[1],
        up[2] * forward[0] - up[0] * forward[2],
        up[0] * forward[1] - up[1] * forward[0],
    ];
    let face = |v: [i8; 3]| COLORS.iter().find(|c| c.1 == v).map(|c| c.2);
    let neg = |v: [i8; 3]| [-v[0], -v[1], -v[2]];
    [up, right, forward, neg(up), neg(right), neg(forward)].into_iter().map(face).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ventiquattro_orientamenti() {
        assert_eq!(face_order("white", "green").as_deref(), Some("URFDLB"));
        assert_eq!(face_order("yellow", "green").as_deref(), Some("DLFURB"));
        assert_eq!(face_order("white", "yellow"), None);
        assert_eq!(face_order("white", "viola"), None);
        let mut seen = std::collections::BTreeSet::new();
        for (top, ..) in COLORS {
            assert_eq!(fronts(top).len(), 4);
            for front in fronts(top) {
                let order = face_order(top, front).unwrap();
                let mut sorted: Vec<char> = order.chars().collect();
                sorted.sort_unstable();
                assert_eq!(sorted.iter().collect::<String>(), "BDFLRU");
                seen.insert(order);
            }
        }
        assert_eq!(seen.len(), 24);
        assert_eq!(fronts("viola"), fronts("yellow"));
        assert_eq!(color_name("orange", true), "Arancione");
        assert_eq!(color_name("orange", false), "Orange");
    }
}
