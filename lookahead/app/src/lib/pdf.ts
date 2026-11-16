// Un piccolo generatore di PDF: una pagina con linee, rettangoli e testo vero (selezionabile) nei
// font standard Helvetica e Helvetica-Bold, che ogni lettore ha già: nel file non c'è nessun font.
// La codifica del testo è WinAnsi (Windows-1252): le lettere accentate italiane ci sono tutte; un
// carattere che non c'è (emoji, cirillico...) diventa "?".
//
// Le misure sono in punti tipografici (1/72 di pollice) dall'angolo in alto a sinistra, con la y
// verso il basso come a schermo; la y del testo è la linea di base. Nessuna dipendenza e nessun
// import: si prova anche da Node (tests/prova_pdf.mjs).

/** Il foglio A4 in punti. */
export const A4_WIDTH = 595.28;
export const A4_HEIGHT = 841.89;

export type PdfTextStyle = {
  /** Corpo in punti (12 se manca). */
  size?: number;
  bold?: boolean;
  /** Dove sta `x` rispetto al testo: all'inizio, in mezzo o alla fine. */
  anchor?: "start" | "middle" | "end";
  /** Colore `#rrggbb` (nero se manca). */
  color?: string;
};

export type PdfShapeStyle = {
  /** Colore del contorno; senza, niente contorno. */
  stroke?: string;
  /** Colore del riempimento; senza, niente riempimento. */
  fill?: string;
  /** Spessore del contorno (1 se manca). */
  width?: number;
};

// I caratteri di Windows-1252 che non hanno lo stesso numero in Unicode (0x80-0x9F).
const CP1252: Record<string, number> = {
  "€": 0x80,
  "‚": 0x82,
  ƒ: 0x83,
  "„": 0x84,
  "…": 0x85,
  "†": 0x86,
  "‡": 0x87,
  ˆ: 0x88,
  "‰": 0x89,
  Š: 0x8a,
  "‹": 0x8b,
  Œ: 0x8c,
  Ž: 0x8e,
  "‘": 0x91,
  "’": 0x92,
  "“": 0x93,
  "”": 0x94,
  "•": 0x95,
  "–": 0x96,
  "—": 0x97,
  "˜": 0x98,
  "™": 0x99,
  š: 0x9a,
  "›": 0x9b,
  œ: 0x9c,
  ž: 0x9e,
  Ÿ: 0x9f,
};

/** Il testo nei byte di WinAnsi; quello che la codifica non ha diventa "?". */
export function winAnsi(value: string): number[] {
  const bytes: number[] = [];
  for (const char of value.normalize("NFC")) {
    const code = char.codePointAt(0) ?? 63;
    if ((code >= 32 && code <= 126) || (code >= 160 && code <= 255)) bytes.push(code);
    else bytes.push(CP1252[char] ?? 63);
  }
  return bytes;
}

// Larghezze dei caratteri 32-255 in millesimi del corpo, dalle metriche Adobe (AFM) dei due font.
// prettier-ignore
const HELVETICA = [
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
// prettier-ignore
const HELVETICA_BOLD = [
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

/** Quanto è largo un testo, in punti. */
export function textWidth(value: string, size: number, bold = false): number {
  const widths = bold ? HELVETICA_BOLD : HELVETICA;
  return (winAnsi(value).reduce((sum, byte) => sum + (widths[byte - 32] ?? 556), 0) * size) / 1000;
}

/** Un numero come lo vuole il PDF: punto decimale, mai la notazione con l'esponente. */
function num(value: number): string {
  const rounded = Math.round(value * 100) / 100;
  return Number.isFinite(rounded) ? String(rounded === 0 ? 0 : rounded) : "0";
}

/** Il colore `#rrggbb` (o `#rgb`) come tre numeri tra 0 e 1. */
function rgb(color: string): string {
  const hex = color.replace("#", "");
  const full = hex.length === 3 ? [...hex].map((c) => c + c).join("") : hex;
  const value = parseInt(full, 16);
  if (full.length !== 6 || Number.isNaN(value)) return "0 0 0";
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255].map((v) => num(v / 255)).join(" ");
}

const hex = (bytes: number[]) => bytes.map((b) => b.toString(16).padStart(2, "0")).join("");

/** Una stringa nei dati del documento (titolo): UTF-16 con il segno d'ordine, in esadecimale. */
function infoString(value: string): string {
  let out = "feff";
  for (let i = 0; i < value.length; i++) out += value.charCodeAt(i).toString(16).padStart(4, "0");
  return `<${out}>`;
}

/** Un documento PDF di una pagina. Si disegna con `line`, `rect` e `text`; `bytes` dà il file. */
export class Pdf {
  readonly width: number;
  readonly height: number;
  private ops: string[] = [];

  constructor(width = A4_WIDTH, height = A4_HEIGHT) {
    this.width = width;
    this.height = height;
  }

  /** Una linea da (x1, y1) a (x2, y2). */
  line(x1: number, y1: number, x2: number, y2: number, width = 1, color = "#000000") {
    this.ops.push(`${num(width)} w ${rgb(color)} RG ${num(x1)} ${num(this.height - y1)} m ${num(x2)} ${num(this.height - y2)} l S`);
  }

  /** Un rettangolo con l'angolo in alto a sinistra in (x, y). */
  rect(x: number, y: number, w: number, h: number, style: PdfShapeStyle = {}) {
    const paint = style.fill && style.stroke ? "B" : style.fill ? "f" : style.stroke ? "S" : "";
    if (!paint) return;
    const colors = `${style.fill ? `${rgb(style.fill)} rg ` : ""}${style.stroke ? `${num(style.width ?? 1)} w ${rgb(style.stroke)} RG ` : ""}`;
    this.ops.push(`${colors}${num(x)} ${num(this.height - y - h)} ${num(w)} ${num(h)} re ${paint}`);
  }

  /** Una riga di testo con la linea di base in y. */
  text(x: number, y: number, value: string, style: PdfTextStyle = {}) {
    const size = style.size ?? 12;
    const bold = style.bold ?? false;
    const bytes = winAnsi(value);
    if (!bytes.length) return;
    const width = textWidth(value, size, bold);
    const left = style.anchor === "end" ? x - width : style.anchor === "middle" ? x - width / 2 : x;
    this.ops.push(`BT /${bold ? "F2" : "F1"} ${num(size)} Tf ${rgb(style.color ?? "#000000")} rg ${num(left)} ${num(this.height - y)} Td <${hex(bytes)}> Tj ET`);
  }

  /** Il file: intestazione, oggetti, tabella delle posizioni (xref) e coda. */
  bytes(info: { title?: string } = {}): Uint8Array {
    const content = this.ops.join("\n");
    const font = (name: string) => `<< /Type /Font /Subtype /Type1 /BaseFont /${name} /Encoding /WinAnsiEncoding >>`;
    const objects = [
      "<< /Type /Catalog /Pages 2 0 R >>",
      "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${num(this.width)} ${num(this.height)}] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>`,
      // il contenuto è tutto ASCII (il testo è in esadecimale): un carattere, un byte
      `<< /Length ${content.length} >>\nstream\n${content}\nendstream`,
      font("Helvetica"),
      font("Helvetica-Bold"),
      `<< /Producer (Look Ahead)${info.title ? ` /Title ${infoString(info.title)}` : ""} >>`,
    ];
    // la seconda riga, con quattro byte oltre il 127, dice ai programmi che il file è binario
    let out = "%PDF-1.4\n%\xe2\xe3\xcf\xd3\n";
    const offsets: number[] = [];
    objects.forEach((body, i) => {
      offsets.push(out.length);
      out += `${i + 1} 0 obj\n${body}\nendobj\n`;
    });
    const xref = out.length;
    out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
    for (const offset of offsets) out += `${String(offset).padStart(10, "0")} 00000 n \n`;
    out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R /Info ${objects.length} 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
    // ogni carattere della stringa è un byte (Latin-1)
    return Uint8Array.from(out, (char) => char.charCodeAt(0));
  }
}
