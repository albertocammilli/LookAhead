//! Un piccolo generatore di PDF (`app/src/lib/pdf.ts` dell'app Tauri): una pagina con linee,
//! rettangoli e testo vero (selezionabile) nei caratteri standard Helvetica e Helvetica-Bold,
//! che ogni lettore ha già, quindi nel file non c'è nessun carattere. Il testo è in WinAnsi
//! (Windows-1252): le lettere accentate italiane ci sono tutte; un carattere che non c'è (emoji,
//! cirillico...) diventa "?".
//!
//! Le misure sono in punti tipografici (1/72 di pollice) dall'angolo in alto a sinistra, con la y
//! verso il basso come a schermo; la y del testo è la linea di base.

/// Il foglio A4 in punti.
pub const A4_LARGO: f64 = 595.28;
pub const A4_ALTO: f64 = 841.89;

/// Dove sta la x rispetto al testo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ancora {
    Inizio,
    Centro,
    Fine,
}

/// I caratteri di Windows-1252 che non hanno lo stesso numero in Unicode (0x80-0x9F).
fn cp1252(c: char) -> Option<u8> {
    Some(match c {
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8a,
        '‹' => 0x8b,
        'Œ' => 0x8c,
        'Ž' => 0x8e,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9a,
        '›' => 0x9b,
        'œ' => 0x9c,
        'ž' => 0x9e,
        'Ÿ' => 0x9f,
        _ => return None,
    })
}

/// Il testo nei byte di WinAnsi; quello che la codifica non ha diventa "?". Le lettere scritte
/// con l'accento a parte (e + ◌̀) non si ricompongono: l'app scrive sempre quelle già composte.
pub fn win_ansi(testo: &str) -> Vec<u8> {
    testo
        .chars()
        .map(|c| {
            let n = c as u32;
            if (32..=126).contains(&n) || (160..=255).contains(&n) { n as u8 } else { cp1252(c).unwrap_or(b'?') }
        })
        .collect()
}

// Larghezze dei caratteri 32-255 in millesimi del corpo, dalle metriche Adobe (AFM) dei due caratteri.
#[rustfmt::skip]
const HELVETICA: [u16; 224] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 350,
    556, 350, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 350, 611, 350,
    350, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 350, 500, 667,
    278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333,
    400, 584, 333, 333, 333, 556, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500,
];
#[rustfmt::skip]
const HELVETICA_BOLD: [u16; 224] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611,
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556,
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611,
    611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584, 350,
    556, 350, 278, 556, 500, 1000, 556, 556, 333, 1000, 667, 333, 1000, 350, 611, 350,
    350, 278, 278, 500, 500, 350, 556, 1000, 333, 1000, 556, 333, 944, 350, 500, 667,
    278, 333, 556, 556, 556, 556, 280, 556, 333, 737, 370, 556, 584, 333, 737, 333,
    400, 584, 333, 333, 333, 611, 556, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278,
    611, 611, 611, 611, 611, 611, 611, 584, 611, 611, 611, 611, 611, 556, 611, 556,
];

/// Quanto è largo un testo, in punti.
pub fn larghezza(testo: &str, corpo: f64, grassetto: bool) -> f64 {
    let tavola = if grassetto { &HELVETICA_BOLD } else { &HELVETICA };
    let somma: f64 = win_ansi(testo).iter().map(|&b| f64::from(tavola.get(usize::from(b).wrapping_sub(32)).copied().unwrap_or(556))).sum();
    somma * corpo / 1000.0
}

/// Un numero come lo vuole il PDF: punto decimale, al centesimo, mai la notazione con
/// l'esponente e mai "-0".
fn num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        return "0".to_owned();
    }
    let testo = format!("{r:.2}");
    testo.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Il colore `#rrggbb` (o `#rgb`) come tre numeri tra 0 e 1.
fn rgb(colore: &str) -> String {
    let hex = colore.trim_start_matches('#');
    let pieno: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_owned() };
    match u32::from_str_radix(&pieno, 16) {
        Ok(v) if pieno.len() == 6 => [(v >> 16) & 255, (v >> 8) & 255, v & 255].iter().map(|&c| num(f64::from(c) / 255.0)).collect::<Vec<_>>().join(" "),
        _ => "0 0 0".to_owned(),
    }
}

fn esadecimale(byte: &[u8]) -> String {
    byte.iter().map(|b| format!("{b:02x}")).collect()
}

/// Una stringa nei dati del documento (titolo): UTF-16 con il segno d'ordine, in esadecimale.
fn stringa_info(testo: &str) -> String {
    let mut out = String::from("<feff");
    for u in testo.encode_utf16() {
        out += &format!("{u:04x}");
    }
    out + ">"
}

/// Un documento PDF di una pagina. Si disegna con `linea`, `rettangolo` e `testo`; `byte` dà il file.
pub struct Pdf {
    largo: f64,
    alto: f64,
    ops: Vec<String>,
}

impl Pdf {
    pub fn new(largo: f64, alto: f64) -> Pdf {
        Pdf { largo, alto, ops: Vec::new() }
    }

    /// Una linea da (x1, y1) a (x2, y2).
    pub fn linea(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, spessore: f64, colore: &str) {
        self.ops.push(format!(
            "{} w {} RG {} {} m {} {} l S",
            num(spessore),
            rgb(colore),
            num(x1),
            num(self.alto - y1),
            num(x2),
            num(self.alto - y2)
        ));
    }

    /// Il contorno di un rettangolo con l'angolo in alto a sinistra in (x, y).
    pub fn rettangolo(&mut self, x: f64, y: f64, w: f64, h: f64, spessore: f64, colore: &str) {
        self.ops.push(format!("{} w {} RG {} {} {} {} re S", num(spessore), rgb(colore), num(x), num(self.alto - y - h), num(w), num(h)));
    }

    /// Una riga di testo con la linea di base in y.
    pub fn testo(&mut self, x: f64, y: f64, testo: &str, corpo: f64, grassetto: bool, ancora: Ancora, colore: &str) {
        let byte = win_ansi(testo);
        if byte.is_empty() {
            return;
        }
        let w = larghezza(testo, corpo, grassetto);
        let sinistra = match ancora {
            Ancora::Inizio => x,
            Ancora::Centro => x - w / 2.0,
            Ancora::Fine => x - w,
        };
        self.ops.push(format!(
            "BT /{} {} Tf {} rg {} {} Td <{}> Tj ET",
            if grassetto { "F2" } else { "F1" },
            num(corpo),
            rgb(colore),
            num(sinistra),
            num(self.alto - y),
            esadecimale(&byte)
        ));
    }

    /// Il file: intestazione, oggetti, tabella delle posizioni (xref) e coda.
    pub fn byte(&self, titolo: &str) -> Vec<u8> {
        let contenuto = self.ops.join("\n");
        let carattere = |nome: &str| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{nome} /Encoding /WinAnsiEncoding >>");
        let oggetti = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>",
                num(self.largo),
                num(self.alto)
            ),
            // il contenuto è tutto ASCII (il testo è in esadecimale): un carattere, un byte
            format!("<< /Length {} >>\nstream\n{contenuto}\nendstream", contenuto.len()),
            carattere("Helvetica"),
            carattere("Helvetica-Bold"),
            format!("<< /Producer (Look Ahead){} >>", if titolo.is_empty() { String::new() } else { format!(" /Title {}", stringa_info(titolo)) }),
        ];
        // la seconda riga, con quattro byte oltre il 127, dice ai programmi che il file è binario
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut posizioni = Vec::new();
        for (i, corpo) in oggetti.iter().enumerate() {
            posizioni.push(out.len());
            out.extend(format!("{} 0 obj\n{corpo}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        let mut coda = format!("xref\n0 {}\n0000000000 65535 f \n", oggetti.len() + 1);
        for p in posizioni {
            coda += &format!("{p:010} 00000 n \n");
        }
        coda += &format!("trailer\n<< /Size {} /Root 1 0 R /Info {} 0 R >>\nstartxref\n{xref}\n%%EOF\n", oggetti.len() + 1, oggetti.len());
        out.extend(coda.bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeri_come_li_vuole_il_pdf() {
        assert_eq!(num(0.0), "0");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(12.0), "12");
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(12.345), "12.35");
        assert_eq!(num(841.89), "841.89");
        assert_eq!(rgb("#ffffff"), "1 1 1");
        assert_eq!(rgb("#000"), "0 0 0");
        assert_eq!(rgb("#6b7280"), "0.42 0.45 0.5");
    }

    #[test]
    fn testo_in_win_ansi() {
        assert_eq!(win_ansi("perché €"), vec![b'p', b'e', b'r', b'c', b'h', 0xe9, b' ', 0x80]);
        assert_eq!(win_ansi("✓"), vec![b'?']);
        // "Ab" in Helvetica: 667 + 556 millesimi
        assert!((larghezza("Ab", 10.0, false) - 12.23).abs() < 1e-9);
    }

    #[test]
    fn file_con_le_posizioni_giuste() {
        let mut pdf = Pdf::new(A4_LARGO, A4_ALTO);
        pdf.linea(0.0, 0.0, 10.0, 10.0, 1.0, "#000000");
        pdf.testo(20.0, 30.0, "Gara di casa", 12.0, true, Ancora::Fine, "#16181d");
        let byte = pdf.byte("Gara · 3x3");
        assert!(byte.starts_with(b"%PDF-1.4\n"));
        assert!(byte.ends_with(b"%%EOF\n"));
        // la seconda riga non è testo: le posizioni si contano in byte
        let xref = byte.windows(5).position(|w| w == b"xref\n").expect("tabella");
        let coda = std::str::from_utf8(&byte[xref..]).expect("coda ASCII");
        for (i, riga) in coda.lines().skip(3).take(7).enumerate() {
            let p: usize = riga[..10].parse().expect("posizione");
            assert!(byte[p..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "oggetto {}", i + 1);
        }
        let startxref: usize = coda.rsplit("startxref\n").next().and_then(|r| r.lines().next()).and_then(|n| n.parse().ok()).expect("startxref");
        assert_eq!(startxref, xref);
        assert!(coda.len() < byte.len() && String::from_utf8_lossy(&byte).contains("/Title <feff"));
    }
}
