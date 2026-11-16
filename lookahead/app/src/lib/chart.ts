// Colori delle serie dei grafici: il colore identifica la serie (tempi, ao5, ao12...), in tutta
// l'app; il giallo resta dei record e il rosso dei DNF.
export const SERIES_COLORS: Record<string, string> = {
  ao5: "#6c8cff",
  ao12: "#34d399",
  ao25: "#f472b6",
  ao50: "#a78bfa",
  ao100: "#fb923c",
  ao1000: "#22d3ee",
};

/** Il tratteggio identifica la sessione: continua quella aperta, poi quelle a confronto. */
export const SESSION_DASHES: number[][] = [[], [7, 4], [2, 3], [11, 3, 2, 3]];

/** Il colore di una serie; i singoli prendono `single` (di solito il grigio del testo). */
export const seriesColor = (kind: string, single: string) => (kind === "single" ? single : (SERIES_COLORS[kind] ?? "#c084fc"));

/** Media, migliore, peggiore e deviazione dei tempi (millisecondi) di un intervallo. */
export function rangeStats(values: (number | null)[], first: number, last: number) {
  const times: number[] = [];
  let missing = 0;
  for (let i = Math.max(0, first); i <= Math.min(values.length - 1, last); i++) {
    const v = values[i];
    if (v === null || v === undefined) missing++;
    else times.push(v);
  }
  if (!times.length) return { count: missing, timed: 0, mean: null, best: null, worst: null, sigma: null };
  const mean = times.reduce((s, v) => s + v, 0) / times.length;
  const sigma = Math.sqrt(times.reduce((s, v) => s + (v - mean) ** 2, 0) / times.length);
  return { count: times.length + missing, timed: times.length, mean, best: Math.min(...times), worst: Math.max(...times), sigma };
}
