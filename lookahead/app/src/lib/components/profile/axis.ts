// Assi e colori dei grafici del Profilo: passi "tondi", etichette dei tempi e delle date, i
// colori (un nome mandato dal core) come colori veri. Niente statistiche: solo dove mettere le
// tacche e come scriverle.
import { SERIES_COLORS } from "$lib/chart";

/** Passi dei tempi, in millisecondi (come l'app Python). */
export const TIME_STEPS = [10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10000, 15000, 30000, 60000, 120000, 300000, 600000, 1800000, 3600000];
/** Passi dei conteggi: 1, 2, 5, 10, 20, 50... */
export const COUNT_STEPS = Array.from({ length: 27 }, (_, i) => [1, 2, 5][i % 3] * 10 ** Math.floor(i / 3));
/** Passi delle percentuali del rendimento. */
export const PERCENT_STEPS = [0.5, 1, 2, 5, 10, 20, 50];

/** Le tacche tra `lo` e `hi` con il primo passo che ne dà al più `max`, e il passo scelto. */
export function niceTicks(lo: number, hi: number, max: number, steps: number[]): { ticks: number[]; step: number } {
  const span = Math.max(hi - lo, 1e-9);
  const step = steps.find((s) => span / s <= max) ?? steps[steps.length - 1];
  const ticks: number[] = [];
  for (let k = Math.ceil(lo / step - 1e-9); k * step <= hi + 1e-9; k++) ticks.push(k * step);
  return { ticks, step };
}

/** Un tempo sull'asse: i decimali dipendono dal passo ("10", "10.5", "1:05"). */
export function tickText(ms: number, step: number, sep: string): string {
  const decimals = step >= 1000 ? 0 : step >= 100 ? 1 : 2;
  const scale = 10 ** decimals;
  const units = Math.round((ms / 1000) * scale);
  const whole = Math.floor(units / scale);
  const seconds = whole >= 60 ? `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}` : String(whole);
  return decimals ? `${seconds}${sep}${String(units % scale).padStart(decimals, "0")}` : seconds;
}

/** Un conteggio con i separatori della lingua ("1.234" in italiano). */
export function countText(n: number, lang: string): string {
  return n.toLocaleString(lang === "it" ? "it-IT" : "en-US", { useGrouping: "always", maximumFractionDigits: 1 } as Intl.NumberFormatOptions);
}

const monthNames = new Map<string, string[]>();
/** I nomi brevi dei mesi ("gen", "feb"...). */
export function monthsShort(lang: string): string[] {
  let names = monthNames.get(lang);
  if (!names) {
    const format = new Intl.DateTimeFormat(lang === "it" ? "it-IT" : "en-US", { month: "short" });
    names = Array.from({ length: 12 }, (_, m) => format.format(new Date(2024, m, 1)).replace(".", ""));
    monthNames.set(lang, names);
  }
  return names;
}

/**
 * Le etichette delle date tra due istanti (millisecondi): anni, mesi o giorni secondo
 * l'intervallo, mai più di `max` (come `TimeLineChart._date_ticks` dell'app Python).
 */
export function dateTicks(x0: number, x1: number, max: number, lang: string): { t: number; label: string }[] {
  max = Math.max(1, Math.floor(max));
  const [d0, d1] = [new Date(x0), new Date(x1)];
  const days = (x1 - x0) / 86_400_000;
  const months = monthsShort(lang);
  let out: { t: number; label: string }[] = [];
  if (days > 365 * 2.5 || (days > 75 && days / 30.4 / 12 > max)) {
    for (let y = d0.getFullYear(); y <= d1.getFullYear() + 1; y++) out.push({ t: new Date(y, 0, 1).getTime(), label: String(y) });
  } else if (days > 75 || days / 14 > max) {
    const count = (d1.getFullYear() - d0.getFullYear()) * 12 + d1.getMonth() - d0.getMonth() + 2;
    const step = [1, 2, 3, 6, 12].find((s) => count / s <= max) ?? 12;
    let m = d0.getFullYear() * 12 + d0.getMonth();
    m -= m % step;
    for (; ; m += step) {
      const date = new Date(Math.floor(m / 12), m % 12, 1);
      if (date.getTime() > x1) break;
      const year = date.getMonth() === 0 || step >= 3 ? ` ${String(date.getFullYear() % 100).padStart(2, "0")}` : "";
      out.push({ t: date.getTime(), label: months[date.getMonth()] + year });
    }
  } else {
    const step = [1, 2, 7, 14].find((s) => days / s <= max) ?? 14;
    const date = new Date(d0.getFullYear(), d0.getMonth(), d0.getDate());
    if (step >= 7) date.setDate(date.getDate() - ((date.getDay() + 6) % 7));
    for (; date.getTime() <= x1; date.setDate(date.getDate() + step)) out.push({ t: date.getTime(), label: `${date.getDate()} ${months[date.getMonth()]}` });
  }
  out = out.filter((tick) => tick.t >= x0 && tick.t <= x1);
  if (out.length > max) {
    const every = Math.ceil(out.length / max);
    out = out.filter((_, i) => i % every === 0);
  }
  return out;
}

/**
 * Il colore di un nome mandato dal core, come testo CSS: i token del tema (`accent`, `muted`,
 * `pb`, `text`, `ok`, `danger`, `faint`, `line`), `trend` (il testo, come la retta del grafico della sessione) o
 * il colore di una serie (`ao50`, `ao100`...).
 */
export function cssColor(name: string): string {
  if (name === "trend") return "var(--text)";
  if (["accent", "muted", "pb", "text", "ok", "danger", "faint", "line"].includes(name)) return `var(--${name})`;
  return SERIES_COLORS[name] ?? "var(--accent)";
}

/** Lo stesso colore già risolto, per disegnare su un canvas. */
export function canvasColor(el: Element, name: string): string {
  const css = cssColor(name);
  const token = /^var\((--[\w-]+)\)$/.exec(css);
  return token ? getComputedStyle(el).getPropertyValue(token[1]).trim() || "#888" : css;
}
