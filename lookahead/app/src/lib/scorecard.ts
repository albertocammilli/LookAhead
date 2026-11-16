// Il foglio del risultato di un turno di gara. `scorecardSheet` lo descrive una volta sola (testi,
// linee e riquadri con le loro misure); da quella descrizione nascono l'SVG che si mostra a
// schermo e si stampa, l'immagine PNG e il PDF vettoriale in formato A4.
import type { RoundSummary } from "./api";
import { A4_HEIGHT, A4_WIDTH, Pdf } from "./pdf";

export type ScorecardLabels = {
  event: string;
  round: string;
  group: string;
  id: string;
  competitor: string;
  attempt: string;
  result: string;
  cutoff: string;
  limit: string;
  best: string;
  average: string;
  extra: string;
  none: string;
  date: string;
};

export const SHEET_WIDTH = 620;
export const SHEET_HEIGHT = 820;

const INK = "#16181d";
const SOFT = "#6b7280";

type Anchor = "start" | "middle" | "end";

/** Una cosa disegnata sul foglio, nelle misure del foglio (`SHEET_WIDTH` × `SHEET_HEIGHT`). */
export type SheetItem =
  | { kind: "text"; x: number; y: number; value: string; size: number; weight: number; anchor: Anchor; fill: string }
  | { kind: "line"; x1: number; y1: number; x2: number; y2: number; width: number }
  | { kind: "rect"; x: number; y: number; w: number; h: number; width: number };

/** Il foglio: carta bianca, inchiostro scuro, una riga per tentativo e i dati del turno. */
export function scorecardSheet(round: RoundSummary, labels: ScorecardLabels, date: string): SheetItem[] {
  const out: SheetItem[] = [];
  const text = (x: number, y: number, value: string, size = 16, weight = 400, anchor: Anchor = "start", fill = INK) => out.push({ kind: "text", x, y, value, size, weight, anchor, fill });
  const line = (x1: number, y1: number, x2: number, y2: number, width = 1.4) => out.push({ kind: "line", x1, y1, x2, y2, width });
  const box = (x: number, y: number, w: number, h: number, width = 1.6) => out.push({ kind: "rect", x, y, w, h, width });
  const field = (label: string, value: string, x: number, y: number, w: number) => {
    text(x, y, label, 11, 600, "start", SOFT);
    text(x, y + 22, value || "—", 17, 600);
    line(x, y + 30, x + w, y + 30, 1);
  };

  const [left, right] = [40, SHEET_WIDTH - 40];
  text(left, 62, round.name, 26, 700);
  text(right, 62, date, 13, 400, "end", SOFT);
  field(labels.event, round.event_name, left, 96, 250);
  field(labels.round, round.round_name, left + 290, 96, 250);
  field(labels.competitor, round.competitor, left, 156, 250);
  field(labels.group, round.group, left + 290, 156, 110);
  field(labels.id, round.competitor_id, left + 430, 156, 110);

  // tabella dei tentativi
  const top = 236;
  const rowHeight = 62;
  const rows = round.total;
  box(left, top, right - left, 34 + rows * rowHeight, 2);
  text(left + 30, top + 23, "#", 12, 700, "middle", SOFT);
  text(left + 80, top + 23, labels.result, 12, 700, "start", SOFT);
  line(left, top + 34, right, top + 34);
  line(left + 60, top, left + 60, top + 34 + rows * rowHeight);
  for (let i = 0; i < rows; i++) {
    const y = top + 34 + i * rowHeight;
    const attempt = round.attempts[i];
    if (i) line(left, y, right, y, 1);
    text(left + 30, y + 40, String(i + 1), 22, 700, "middle");
    if (attempt) {
      text(left + 80, y + 41, attempt.trimmed ? `(${attempt.result})` : attempt.result, 26, 700);
      if (attempt.label.includes("(")) text(right - 14, y + 40, `${labels.extra} ${attempt.label.replace(/^.*\((.*)\)$/, "$1")}`, 12, 600, "end", SOFT);
    } else {
      text(left + 80, y + 41, "—", 22, 400, "start", SOFT);
    }
  }
  // il cutoff si controlla dopo i primi tentativi: una riga più spessa
  if (round.cutoff) {
    const after = round.format === "ao5" ? 2 : 1;
    const y = top + 34 + after * rowHeight;
    line(left, y, right, y, 3);
    text(right - 14, y - 8, `${labels.cutoff} ${round.cutoff}`, 11, 700, "end", SOFT);
  }

  const bottom = top + 34 + rows * rowHeight + 46;
  field(labels.cutoff, round.cutoff || labels.none, left, bottom, 120);
  field(labels.limit, round.limit || labels.none, left + 150, bottom, 120);
  field(labels.best, round.best, left + 300, bottom, 110);
  field(labels.average, round.format === "ao5" ? round.average : "—", left + 430, bottom, 110);
  text(left, SHEET_HEIGHT - 34, round.line, 11, 400, "start", SOFT);
  return out;
}

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Il foglio come SVG: si mostra a schermo, si stampa e diventa l'immagine PNG. */
export function scorecardSvg(round: RoundSummary, labels: ScorecardLabels, date: string): string {
  const items = scorecardSheet(round, labels, date).map((item) => {
    if (item.kind === "text") return `<text x="${item.x}" y="${item.y}" font-size="${item.size}" font-weight="${item.weight}" text-anchor="${item.anchor}" fill="${item.fill}">${escape(item.value)}</text>`;
    if (item.kind === "line") return `<line x1="${item.x1}" y1="${item.y1}" x2="${item.x2}" y2="${item.y2}" stroke="${INK}" stroke-width="${item.width}"/>`;
    return `<rect x="${item.x}" y="${item.y}" width="${item.w}" height="${item.h}" fill="none" stroke="${INK}" stroke-width="${item.width}"/>`;
  });
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${SHEET_WIDTH} ${SHEET_HEIGHT}" width="${SHEET_WIDTH}" height="${SHEET_HEIGHT}" font-family="Segoe UI, Arial, sans-serif">` +
    `<rect width="${SHEET_WIDTH}" height="${SHEET_HEIGHT}" fill="#ffffff"/>` +
    items.join("") +
    `</svg>`
  );
}

/** Il foglio come PDF vettoriale in A4, con il testo vero (selezionabile): il disegno occupa
 *  tutta la larghezza della pagina, centrato in altezza. I pesi 600 e 700 diventano grassetto. */
export function scorecardPdf(round: RoundSummary, labels: ScorecardLabels, date: string): Uint8Array {
  const pdf = new Pdf(A4_WIDTH, A4_HEIGHT);
  const k = Math.min(A4_WIDTH / SHEET_WIDTH, A4_HEIGHT / SHEET_HEIGHT);
  const [dx, dy] = [(A4_WIDTH - SHEET_WIDTH * k) / 2, (A4_HEIGHT - SHEET_HEIGHT * k) / 2];
  const [x, y] = [(v: number) => dx + v * k, (v: number) => dy + v * k];
  for (const item of scorecardSheet(round, labels, date)) {
    if (item.kind === "text") pdf.text(x(item.x), y(item.y), item.value, { size: item.size * k, bold: item.weight >= 600, anchor: item.anchor, color: item.fill });
    else if (item.kind === "line") pdf.line(x(item.x1), y(item.y1), x(item.x2), y(item.y2), item.width * k, INK);
    else pdf.rect(x(item.x), y(item.y), item.w * k, item.h * k, { stroke: INK, width: item.width * k });
  }
  return pdf.bytes({ title: [round.name, round.event_name, round.round_name].filter(Boolean).join(" · ") });
}

/** Il foglio come immagine PNG (al doppio della misura, per la stampa). */
export async function scorecardPng(svg: string): Promise<Uint8Array> {
  const image = new Image();
  const loaded = new Promise<void>((ok, no) => {
    image.onload = () => ok();
    image.onerror = () => no(new Error("immagine non caricata"));
  });
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  await loaded;
  const canvas = document.createElement("canvas");
  canvas.width = SHEET_WIDTH * 2;
  canvas.height = SHEET_HEIGHT * 2;
  const ctx = canvas.getContext("2d")!;
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, "image/png"));
  if (!blob) throw new Error("immagine non creata");
  return new Uint8Array(await blob.arrayBuffer());
}
