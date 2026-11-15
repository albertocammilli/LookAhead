// Il foglio del risultato di un turno di gara, come SVG: lo stesso disegno si mostra a schermo,
// si stampa (PDF) e si salva come immagine PNG.
import type { RoundSummary } from "./api";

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

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Il foglio: carta bianca, inchiostro scuro, una riga per tentativo e i due scramble di riserva. */
export function scorecardSvg(round: RoundSummary, labels: ScorecardLabels, date: string): string {
  const ink = "#16181d";
  const soft = "#6b7280";
  const out: string[] = [];
  const text = (x: number, y: number, value: string, size = 16, weight = 400, anchor = "start", fill = ink) =>
    out.push(`<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" text-anchor="${anchor}" fill="${fill}">${escape(value)}</text>`);
  const line = (x1: number, y1: number, x2: number, y2: number, width = 1.4) =>
    out.push(`<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${ink}" stroke-width="${width}"/>`);
  const box = (x: number, y: number, w: number, h: number, width = 1.6) =>
    out.push(`<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="none" stroke="${ink}" stroke-width="${width}"/>`);
  const field = (label: string, value: string, x: number, y: number, w: number) => {
    text(x, y, label, 11, 600, "start", soft);
    text(x, y + 22, value || "—", 17, 600);
    line(x, y + 30, x + w, y + 30, 1);
  };

  const [left, right] = [40, SHEET_WIDTH - 40];
  text(left, 62, round.name, 26, 700);
  text(right, 62, date, 13, 400, "end", soft);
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
  text(left + 30, top + 23, "#", 12, 700, "middle", soft);
  text(left + 80, top + 23, labels.result, 12, 700, "start", soft);
  line(left, top + 34, right, top + 34);
  line(left + 60, top, left + 60, top + 34 + rows * rowHeight);
  for (let i = 0; i < rows; i++) {
    const y = top + 34 + i * rowHeight;
    const attempt = round.attempts[i];
    if (i) line(left, y, right, y, 1);
    text(left + 30, y + 40, String(i + 1), 22, 700, "middle");
    if (attempt) {
      text(left + 80, y + 41, attempt.trimmed ? `(${attempt.result})` : attempt.result, 26, 700);
      if (attempt.label.includes("(")) text(right - 14, y + 40, `${labels.extra} ${attempt.label.replace(/^.*\((.*)\)$/, "$1")}`, 12, 600, "end", soft);
    } else {
      text(left + 80, y + 41, "—", 22, 400, "start", soft);
    }
  }
  // il cutoff si controlla dopo i primi tentativi: una riga più spessa
  if (round.cutoff) {
    const after = round.format === "ao5" ? 2 : 1;
    const y = top + 34 + after * rowHeight;
    line(left, y, right, y, 3);
    text(right - 14, y - 8, `${labels.cutoff} ${round.cutoff}`, 11, 700, "end", soft);
  }

  const bottom = top + 34 + rows * rowHeight + 46;
  field(labels.cutoff, round.cutoff || labels.none, left, bottom, 120);
  field(labels.limit, round.limit || labels.none, left + 150, bottom, 120);
  field(labels.best, round.best, left + 300, bottom, 110);
  field(labels.average, round.format === "ao5" ? round.average : "—", left + 430, bottom, 110);
  text(left, SHEET_HEIGHT - 34, round.line, 11, 400, "start", soft);

  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${SHEET_WIDTH} ${SHEET_HEIGHT}" width="${SHEET_WIDTH}" height="${SHEET_HEIGHT}" font-family="Segoe UI, Arial, sans-serif">` +
    `<rect width="${SHEET_WIDTH}" height="${SHEET_HEIGHT}" fill="#ffffff"/>` +
    out.join("") +
    `</svg>`
  );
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
