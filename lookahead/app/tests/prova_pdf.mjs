// Prova del foglio della gara in PDF (src/lib/pdf.ts e src/lib/scorecard.ts), senza interfaccia.
//
//   node tests/prova_pdf.mjs [file.pdf]        (da lookahead/app)
//
// Genera il PDF di un foglio di esempio con lettere accentate, controlla la struttura del file
// (intestazione, tabella xref, oggetti, lunghezza del contenuto, font, testi e misure) e, se sul
// PC c'è `pdftotext` (Poppler: sta anche in Git per Windows), fa leggere il file a un programma
// vero e controlla che il testo si ritrovi. Il PDF resta nel file indicato (o nella cartella
// temporanea) per guardarlo.
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { check, done } from "./ts.mjs";

const { scorecardPdf, scorecardSheet, scorecardSvg } = await import("../src/lib/scorecard.ts");
const { A4_HEIGHT, A4_WIDTH, Pdf, textWidth, winAnsi } = await import("../src/lib/pdf.ts");

const labels = {
  event: "Evento",
  round: "Turno",
  group: "Gruppo",
  id: "ID",
  competitor: "Concorrente",
  attempt: "Tentativo",
  result: "Risultato",
  cutoff: "Cutoff",
  limit: "Tempo limite",
  best: "Migliore",
  average: "Media",
  extra: "Riserva",
  none: "nessuno",
  date: "Data",
};
const round = {
  id: "1",
  date: 0,
  event: "333",
  event_name: "3x3x3",
  format: "ao5",
  total: 5,
  name: "Gara di città: più veloce!",
  round_name: "Finale (perché no)",
  competitor: "Niccolò Però",
  group: "A",
  competitor_id: "2019PERO01",
  cutoff: "20.00",
  limit: "1:00.00",
  attempts: [
    { label: "1", result: "12.34", scramble: "", trimmed: false },
    { label: "2 (E1)", result: "9.87", scramble: "", trimmed: true },
    { label: "3", result: "14.02+", scramble: "", trimmed: false },
    { label: "4", result: "DNF", scramble: "", trimmed: true },
    { label: "5", result: "11.50", scramble: "", trimmed: false },
  ],
  best: "9.87",
  average: "12.62",
  made_cutoff: true,
  line: "Gara di città · 3x3x3 · ao5 12.62 — 12.34, (9.87), 14.02+, (DNF), 11.50 · è così",
};
const date = "16 novembre 2026";

const bytes = scorecardPdf(round, labels, date);
const file = Buffer.from(bytes);
const text = file.toString("latin1");
const out = resolve(process.argv[2] ?? join(mkdtempSync(join(tmpdir(), "lookahead-pdf-")), "foglio.pdf"));
writeFileSync(out, file);

// -- struttura ---------------------------------------------------------------------------------------
check(text.startsWith("%PDF-1.4\n"), "intestazione %PDF-1.4");
check(file[10] > 127 && file[11] > 127, "riga binaria dopo l'intestazione");
check(text.endsWith("%%EOF\n"), "fine %%EOF");
const startxref = Number(/startxref\n(\d+)\n%%EOF\n$/.exec(text)?.[1]);
check(text.startsWith("xref\n", startxref), "startxref punta alla tabella xref");
const head = /^xref\n0 (\d+)\n/.exec(text.slice(startxref));
const count = Number(head?.[1]);
check(count === 8, `8 voci nella tabella xref (trovate ${count})`);
const table = text.slice(startxref + (head?.[0].length ?? 0));
check(table.startsWith("0000000000 65535 f \n"), "prima voce: l'oggetto libero");
const objects = [];
for (let i = 1; i < count; i++) {
  const entry = table.slice(i * 20, i * 20 + 20);
  check(/^\d{10} 00000 n \n$/.test(entry), `voce ${i} di 20 byte: ${JSON.stringify(entry)}`);
  const offset = Number(entry.slice(0, 10));
  check(text.startsWith(`${i} 0 obj\n`, offset), `la voce ${i} punta all'oggetto ${i}`);
  const end = text.indexOf("\nendobj\n", offset);
  check(end > offset, `l'oggetto ${i} si chiude`);
  objects[i] = text.slice(offset + `${i} 0 obj\n`.length, end);
}
check(table.slice(count * 20).startsWith("trailer\n"), "dopo le voci c'è il trailer");
const trailer = /trailer\n<< \/Size (\d+) \/Root (\d+) 0 R \/Info (\d+) 0 R >>/.exec(text);
check(Number(trailer?.[1]) === count, "Size del trailer = voci della tabella");
check(objects[Number(trailer?.[2])]?.includes("/Type /Catalog"), "Root è il catalogo");
check(objects[1]?.includes("/Pages 2 0 R") && objects[2]?.includes("/Kids [3 0 R]") && objects[2]?.includes("/Count 1"), "catalogo → pagine → una pagina");
check(objects[3]?.includes(`/MediaBox [0 0 ${A4_WIDTH} ${A4_HEIGHT}]`), "pagina A4 (595.28 × 841.89 punti)");
check(objects[3]?.includes("/Contents 4 0 R") && objects[3]?.includes("/F1 5 0 R") && objects[3]?.includes("/F2 6 0 R"), "la pagina ha contenuto e font");
check(objects[5]?.includes("/BaseFont /Helvetica ") && objects[5]?.includes("/WinAnsiEncoding"), "F1 = Helvetica, WinAnsi");
check(objects[6]?.includes("/BaseFont /Helvetica-Bold ") && objects[6]?.includes("/WinAnsiEncoding"), "F2 = Helvetica-Bold, WinAnsi");
check(objects[Number(trailer?.[3])]?.includes("/Title <feff"), "titolo nei dati del documento");
// ogni riferimento "n 0 R" porta a un oggetto che c'è
for (const ref of text.matchAll(/(\d+) 0 R/g)) check(Number(ref[1]) >= 1 && Number(ref[1]) < count, `riferimento ${ref[0]}`);

const stream = /^<< \/Length (\d+) >>\nstream\n([\s\S]*)\nendstream$/.exec(objects[4] ?? "");
check(stream !== null, "il contenuto è uno stream");
const content = stream?.[2] ?? "";
check(Number(stream?.[1]) === Buffer.byteLength(content, "latin1"), "Length = byte del contenuto");
check(/^[\x20-\x7e\n]*$/.test(content), "contenuto tutto ASCII");

// -- contenuto: gli stessi testi, linee e riquadri della descrizione del foglio ----------------------
const sheet = scorecardSheet(round, labels, date);
const decode = (hex) => new TextDecoder("windows-1252").decode(Buffer.from(hex, "hex"));
const texts = [...content.matchAll(/^BT \/(F[12]) ([\d.]+) Tf ([\d. ]+) rg ([\d.-]+) ([\d.-]+) Td <([0-9a-f]+)> Tj ET$/gm)];
const wanted = sheet.filter((item) => item.kind === "text" && item.value);
check(texts.length === wanted.length, `${wanted.length} testi (trovati ${texts.length})`);
const k = Math.min(A4_WIDTH / 620, A4_HEIGHT / 820);
const dy = (A4_HEIGHT - 820 * k) / 2;
texts.forEach((found, i) => {
  const item = wanted[i];
  if (!item) return;
  const [, font, size, , x, y, hex] = found;
  check(decode(hex) === item.value, `testo ${i}: ${JSON.stringify(decode(hex))} invece di ${JSON.stringify(item.value)}`);
  check((font === "F2") === item.weight >= 600, `testo ${i}: grassetto`);
  check(Math.abs(Number(size) - item.size * k) < 0.01, `testo ${i}: corpo`);
  check(Math.abs(Number(y) - (A4_HEIGHT - (dy + item.y * k))) < 0.01, `testo ${i}: linea di base`);
  const width = textWidth(item.value, item.size * k, item.weight >= 600);
  const left = item.x * k - (item.anchor === "end" ? width : item.anchor === "middle" ? width / 2 : 0);
  check(Math.abs(Number(x) - left) < 0.02, `testo ${i}: posizione (${item.anchor})`);
  check(Number(x) >= 0 && Number(x) + width <= A4_WIDTH + 0.01 && Number(y) >= 0 && Number(y) <= A4_HEIGHT, `testo ${i} dentro la pagina: ${JSON.stringify(item.value)}`);
});
check((content.match(/ l S$/gm) ?? []).length === sheet.filter((item) => item.kind === "line").length, "numero di linee");
check((content.match(/ re S$/gm) ?? []).length === sheet.filter((item) => item.kind === "rect").length, "numero di riquadri");
for (const found of content.matchAll(/([\d.-]+) ([\d.-]+) m ([\d.-]+) ([\d.-]+) l S$/gm)) {
  const [x1, y1, x2, y2] = found.slice(1).map(Number);
  check([x1, x2].every((v) => v >= 0 && v <= A4_WIDTH) && [y1, y2].every((v) => v >= 0 && v <= A4_HEIGHT), `linea dentro la pagina: ${found[0]}`);
}
// l'SVG nasce dalla stessa descrizione
const svg = scorecardSvg(round, labels, date);
check((svg.match(/<text /g) ?? []).length === sheet.filter((item) => item.kind === "text").length, "SVG: stessi testi");
check(svg.includes("Niccolò Però") && svg.includes('text-anchor="end"'), "SVG: testo e allineamento");

// -- codifica e misure del testo --------------------------------------------------------------------
check(JSON.stringify(winAnsi("àèéìòù ÀÈ")) === JSON.stringify([0xe0, 0xe8, 0xe9, 0xec, 0xf2, 0xf9, 0x20, 0xc0, 0xc8]), "accenti in WinAnsi");
check(JSON.stringify(winAnsi("€—…’")) === JSON.stringify([0x80, 0x97, 0x85, 0x92]), "euro, lineetta, puntini, apostrofo");
check(JSON.stringify(winAnsi("è ✓")) === JSON.stringify([0xe8, 0x20, 0x3f]), "accento composto e carattere che non c'è");
check(Math.abs(textWidth("Hello", 10) - 22.78) < 1e-9, "larghezza di Hello in Helvetica");
check(Math.abs(textWidth("Hello", 10, true) - 24.45) < 1e-9, "larghezza di Hello in Helvetica-Bold");
check(Math.abs(textWidth("perché", 1000) - 3057) < 1e-9, "larghezza con l'accento");
// un documento vuoto e forme con riempimento
const plain = new Pdf(200, 100);
plain.rect(10, 10, 50, 20, { fill: "#ff0000" });
plain.rect(10, 40, 50, 20, { fill: "#fff", stroke: "#000000", width: 2 });
plain.text(100, 50, "(a) \\ b", { anchor: "middle" });
const plainText = Buffer.from(plain.bytes()).toString("latin1");
check(plainText.includes("1 0 0 rg 10 70 50 20 re f") && plainText.includes("1 1 1 rg 2 w 0 0 0 RG 10 40 50 20 re B"), "rettangoli pieni");
check(plainText.includes("/MediaBox [0 0 200 100]") && !plainText.includes("/Title"), "pagina di misura libera, senza titolo");

// -- un lettore vero ---------------------------------------------------------------------------------
const reader = spawnSync("pdftotext", ["-enc", "UTF-8", "-layout", out, "-"], { encoding: "utf8" });
const read = reader.error ? "" : reader.stdout;
if (reader.error) console.log("pdftotext non c'è: controllata solo la struttura");
else {
  // un file con la tabella xref o gli oggetti sbagliati fa scrivere errori al lettore
  check(reader.status === 0 && reader.stderr.trim() === "", `pdftotext senza errori: ${reader.stderr.trim()}`);
  for (const value of ["Gara di città: più veloce!", "Niccolò Però", "Finale (perché no)", "2019PERO01", "(9.87)", "14.02+", "(DNF)", "Riserva E1", "Cutoff 20.00", "1:00.00", "12.62", "è così", "16 novembre 2026"]) {
    check(read.includes(value), `pdftotext ritrova ${JSON.stringify(value)}`);
  }
  console.log("pdftotext legge il file: testo ritrovato, accenti compresi");
}

console.log(`PDF di ${file.length} byte in ${out}`);
done("prova_pdf");
