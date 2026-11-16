<script lang="ts">
  // Grafico dei tempi della sessione: singoli e medie, record e DNF, media e retta di tendenza.
  // Il colore identifica la serie, il tratteggio la sessione; il giallo è dei record, il rosso
  // dei DNF.
  //
  // Velocità (misurata nella WebView, novembre 2026): una spezzata lunga con `stroke()` costa
  // 5-7 ms a serie e a pezzi corti blocca il disegno per decimi di secondo; rettangoli e
  // immagini piccole restano sotto i 7 ms a fotogramma con sette serie su 2000 pixel. Quindi:
  // - le linee sono colonnine piene, una per pixel, dal minimo al massimo dei valori che ci
  //   cadono (tra due punti lontani il valore è quello della retta che li unisce);
  // - punti, anelli e croci sono immaginette preparate una volta per colore;
  // - il mouse non ridisegna niente: la riga verticale, i pallini e il riquadro sono elementi
  //   della pagina sopra il disegno.
  import { app } from "$lib/app.svelte";
  import type { ChartData } from "$lib/api";
  import { SESSION_DASHES, seriesColor } from "$lib/chart";
  import { dateText } from "$lib/i18n";
  import { motionMs } from "$lib/theme";

  type Other = { name: string; data: ChartData; kinds?: string[] };

  let {
    data,
    kinds,
    interactive = false,
    trend = false,
    tail = 0,
    compact = false,
    others = [],
    timeLabel,
    onpick,
    onrange,
  }: {
    data: ChartData;
    /** Le serie da disegnare: `single`, `ao5`... */
    kinds: string[];
    /** Rotella per ingrandire, trascinamento per scorrere, doppio clic per tornare a tutto. */
    interactive?: boolean;
    trend?: boolean;
    /** Mostra solo le ultime `tail` solve (0 = tutte): il grafico piccolo resta leggibile. */
    tail?: number;
    /** Margini stretti, poche etichette e i singoli come linea: per i riquadri piccoli. */
    compact?: boolean;
    /** Sessioni a confronto, ognuna con le sue serie (se mancano valgono `kinds`). */
    others?: Other[];
    /** Il tempo di una solve già scritto dal core ("12.34+"), per il riquadro sotto il mouse. */
    timeLabel?: (index: number) => string | undefined;
    onpick?: (index: number) => void;
    /** L'intervallo di solve a schermo (posizioni, estremi compresi). */
    onrange?: (first: number, last: number) => void;
  } = $props();

  const PAD = $derived(compact ? { left: 38, right: 8, top: 8, bottom: 18 } : { left: 48, right: 12, top: 10, bottom: 22 });
  /** Oltre questo numero di solve a schermo i singoli diventano colonnine invece di punti. */
  const MAX_DOTS = 6000;

  let canvas = $state<HTMLCanvasElement>();
  let width = $state(0);
  let height = $state(0);
  // intervallo visibile, in posizioni (può avere la virgola mentre si scorre)
  let view = $state<[number, number] | null>(null);
  let hover = $state<number | null>(null);
  /** Cambia a ogni disegno: i segni sotto il mouse si rimettono al posto giusto. */
  let painted = $state(0);
  let drag: { x: number; from: [number, number]; moved: boolean } | null = null;

  const count = $derived(Math.max(data.single.length, ...others.map((other) => other.data.single.length)));
  const full = $derived<[number, number]>([tail && count > tail ? count - tail : 0, Math.max(1, count - 1)]);
  const range = $derived<[number, number]>(view ?? full);

  $effect(() => {
    // dati nuovi (un'altra sessione): si torna a vedere tutto
    void data;
    cancelAnimationFrame(tween);
    view = null;
    hover = null;
  });

  $effect(() => {
    onrange?.(Math.max(0, Math.ceil(range[0])), Math.min(count - 1, Math.floor(range[1])));
  });

  // -- numeri pronti da disegnare -----------------------------------------------------------------

  // I valori diventano vettori di numeri (NaN = niente) una volta sola per elenco: leggere
  // migliaia di volte un elenco reattivo, a ogni disegno, costa molto di più.
  const typedCache = new WeakMap<object, Float64Array>();
  function typed(values: (number | null)[]): Float64Array {
    let out = typedCache.get(values);
    if (!out) {
      out = new Float64Array(values.length);
      for (let i = 0; i < out.length; i++) out[i] = values[i] ?? NaN;
      typedCache.set(values, out);
    }
    return out;
  }

  /** Le posizioni in cui una serie batte il suo minimo precedente (i record di quella media). */
  const recordCache = new WeakMap<Float64Array, number[]>();
  function recordsOf(values: Float64Array): number[] {
    let out = recordCache.get(values);
    if (!out) {
      out = [];
      let best = Infinity;
      for (let i = 0; i < values.length; i++) {
        if (values[i] < best) {
          best = values[i];
          out.push(i);
        }
      }
      recordCache.set(values, out);
    }
    return out;
  }

  /** `session`: 0 la sessione aperta, poi quelle a confronto (decide il tratteggio). */
  type Series = { kind: string; values: Float64Array; session: number; name: string };
  type Source = { name: string; data: ChartData; kinds: string[]; single: Float64Array; dnf: Set<number> };
  const sources = $derived<Source[]>(
    [{ name: "", data, kinds }, ...others.map((other) => ({ name: other.name, data: other.data, kinds: other.kinds ?? kinds }))].map((source) => ({
      ...source,
      single: typed(source.data.single),
      dnf: new Set(source.data.dnf),
    })),
  );
  const series = $derived<Series[]>(
    sources.flatMap((source, session) =>
      source.kinds.flatMap((kind) => {
        if (kind === "single") return [{ kind, values: source.single, session, name: source.name }];
        const found = source.data.averages.find(([name]) => name === kind);
        return found ? [{ kind, values: typed(found[1]), session, name: source.name }] : [];
      }),
    ),
  );
  /** La media di tutti i singoli della sessione aperta (DNF esclusi). */
  const sessionMean = $derived.by(() => {
    const values = sources[0].single;
    let [n, sum] = [0, 0];
    for (let i = 0; i < values.length; i++) {
      if (values[i] === values[i]) {
        n++;
        sum += values[i];
      }
    }
    return n > 1 ? sum / n : NaN;
  });

  const sep = $derived(String(app.settings.decimal_sep ?? "."));
  function timeText(ms: number, decimals = 2): string {
    const total = Math.max(0, ms) / 1000;
    const minutes = Math.floor(total / 60);
    const seconds = total - minutes * 60;
    const text = minutes ? `${minutes}:${seconds.toFixed(decimals).padStart(decimals ? decimals + 3 : 2, "0")}` : seconds.toFixed(decimals);
    return text.replace(".", sep);
  }

  /** Passo "tondo" tra le linee orizzontali, in millisecondi. */
  function niceStep(span: number, lines: number): number {
    const raw = span / lines;
    const power = 10 ** Math.floor(Math.log10(raw));
    const unit = raw / power;
    return (unit < 1.5 ? 1 : unit < 3.5 ? 2 : unit < 7.5 ? 5 : 10) * power;
  }

  // -- immaginette --------------------------------------------------------------------------------

  type Shape = "dot" | "ring" | "cross" | "up" | "down";
  const sprites = new Map<string, HTMLCanvasElement>();
  /** Un segno di `size` pixel, disegnato una volta per forma, colore e densità dello schermo. */
  function sprite(shape: Shape, color: string, size: number, ratio: number): HTMLCanvasElement {
    const key = `${shape}|${color}|${size}|${ratio}`;
    let image = sprites.get(key);
    if (image) return image;
    image = document.createElement("canvas");
    image.width = image.height = Math.ceil(size * ratio);
    const ctx = image.getContext("2d")!;
    ctx.scale(ratio, ratio);
    const half = size / 2;
    ctx.fillStyle = ctx.strokeStyle = color;
    if (shape === "dot") {
      ctx.beginPath();
      ctx.arc(half, half, half - 0.5, 0, Math.PI * 2);
      ctx.fill();
    } else if (shape === "ring") {
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.arc(half, half, half - 1.1, 0, Math.PI * 2);
      ctx.stroke();
    } else if (shape === "cross") {
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(1, 1);
      ctx.lineTo(size - 1, size - 1);
      ctx.moveTo(size - 1, 1);
      ctx.lineTo(1, size - 1);
      ctx.stroke();
    } else {
      const [tip, base] = shape === "up" ? [1, size - 1] : [size - 1, 1];
      ctx.beginPath();
      ctx.moveTo(half, tip);
      ctx.lineTo(size - 1, base);
      ctx.lineTo(1, base);
      ctx.closePath();
      ctx.fill();
    }
    sprites.set(key, image);
    return image;
  }

  // -- disegno ------------------------------------------------------------------------------------

  /** Dove sta il disegno, per i segni sotto il mouse (non reattivo: lo riscrive ogni disegno). */
  let geometry = { x: 0, y: 0, w: 0, h: 0, x0: 0, x1: 1, low: 0, high: 1 };
  // minimi e massimi per colonna, riusati da un disegno all'altro
  let lows: Float32Array[] = [];
  let highs: Float32Array[] = [];

  /**
   * Per ogni colonna di pixel, il minimo e il massimo della serie: i punti che ci cadono e, ai
   * due bordi, il valore della retta tra i punti vicini (così le colonne si toccano).
   */
  function columns(values: Float64Array, x0: number, x1: number, lo: Float32Array, hi: Float32Array, wide: number) {
    const scale = (x1 - x0) / wide;
    const n = values.length;
    const at = (x: number) => {
      const i = Math.floor(x);
      if (i < 0 || i >= n) return NaN;
      const a = values[i];
      const f = x - i;
      return f < 1e-9 ? a : i + 1 < n ? a + (values[i + 1] - a) * f : NaN;
    };
    let edge = at(x0);
    for (let c = 0; c < wide; c++) {
      const from = x0 + c * scale;
      const to = from + scale;
      let [min, max] = [Infinity, -Infinity];
      if (edge === edge) min = max = edge;
      edge = at(to);
      if (edge === edge) {
        if (edge < min) min = edge;
        if (edge > max) max = edge;
      }
      for (let i = Math.max(0, Math.ceil(from)); i < to && i < n; i++) {
        const v = values[i];
        if (v === v) {
          if (v < min) min = v;
          if (v > max) max = v;
        }
      }
      lo[c] = min === Infinity ? NaN : min;
      hi[c] = max === -Infinity ? NaN : max;
    }
  }

  function paint() {
    const ctx = canvas?.getContext("2d");
    if (!ctx || !canvas || !width || !height) return;
    const ratio = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    const style = getComputedStyle(canvas);
    const css = (name: string) => style.getPropertyValue(name).trim();
    const [line, faint, muted, text, pb, danger] = ["--line", "--faint", "--muted", "--text", "--pb", "--danger"].map(css);
    const plot = { x: PAD.left, y: PAD.top, w: width - PAD.left - PAD.right, h: height - PAD.top - PAD.bottom };
    geometry = { ...plot, x0: 0, x1: 1, low: 0, high: 1 };
    if (plot.w < 20 || plot.h < 20 || !count) return;

    const [x0, x1] = range;
    const first = Math.max(0, Math.floor(x0));
    const last = Math.min(count - 1, Math.ceil(x1));
    const wide = Math.ceil(plot.w);
    const dots = !compact && last - first <= MAX_DOTS;
    const asDots = (s: Series) => dots && s.kind === "single";

    // colonne delle serie disegnate come linea
    while (lows.length < series.length) {
      lows.push(new Float32Array(0));
      highs.push(new Float32Array(0));
    }
    series.forEach((s, k) => {
      if (asDots(s)) return;
      if (lows[k].length < wide) {
        lows[k] = new Float32Array(wide);
        highs[k] = new Float32Array(wide);
      }
      columns(s.values, x0, x1, lows[k], highs[k], wide);
    });

    // altezza: dai valori visibili. Un singolo lontanissimo dagli altri non schiaccia tutto il
    // resto: la scala si ferma al 98,5° percentile dei singoli e chi sta sopra è un triangolo.
    let [low, high] = [Infinity, -Infinity];
    let [lineLow, lineHigh] = [Infinity, -Infinity];
    const sample: number[] = [];
    series.forEach((s, k) => {
      if (asDots(s)) {
        const step = Math.max(1, Math.ceil((last - first + 1) / 3000));
        for (let i = first; i <= last && i < s.values.length; i++) {
          const v = s.values[i];
          if (v !== v) continue;
          if (v < low) low = v;
          if (v > high) high = v;
          if ((i - first) % step === 0) sample.push(v);
        }
        return;
      }
      for (let c = 0; c < wide; c++) {
        const [a, b] = [lows[k][c], highs[k][c]];
        if (a !== a) continue;
        if (a < low) low = a;
        if (b > high) high = b;
        if (a < lineLow) lineLow = a;
        if (b > lineHigh) lineHigh = b;
      }
    });
    if (!Number.isFinite(low)) return;
    let clipped = false;
    if (sample.length > 40) {
      sample.sort((a, b) => a - b);
      const top = Math.max(sample[Math.floor(sample.length * 0.985)], lineHigh);
      const bottom = Math.min(sample[Math.floor(sample.length * 0.015)], lineLow);
      const span = Math.max(1, top - bottom);
      if (high > top + span * 0.6) {
        high = top;
        clipped = true;
      }
      if (low < bottom - span * 0.6) {
        low = bottom;
        clipped = true;
      }
    }
    if (high - low < 200) [low, high] = [low - 100, high + 100];
    const margin = (high - low) * 0.06;
    [low, high] = [Math.max(0, low - margin), high + margin];
    geometry = { ...plot, x0, x1, low, high };
    const px = (i: number) => plot.x + ((i - x0) / Math.max(1e-9, x1 - x0)) * plot.w;
    const py = (v: number) => plot.y + plot.h - ((v - low) / (high - low)) * plot.h;

    // griglia e tempi a sinistra
    ctx.font = "11px 'Segoe UI', sans-serif";
    ctx.textBaseline = "middle";
    ctx.textAlign = "right";
    const step = niceStep(high - low, Math.max(2, Math.floor(plot.h / (compact ? 40 : 64))));
    const decimals = step < 100 ? 2 : step < 1000 ? 1 : 0;
    for (let v = Math.ceil(low / step) * step; v <= high; v += step) {
      ctx.fillStyle = line;
      ctx.fillRect(plot.x, Math.round(py(v)), plot.w, 1);
      ctx.fillStyle = faint;
      ctx.fillText(timeText(v, decimals), plot.x - 6, py(v));
    }
    // numeri delle solve in basso
    ctx.textAlign = "center";
    ctx.textBaseline = "top";
    const ticks = Math.max(2, Math.floor(plot.w / 90));
    const tickStep = Math.max(1, Math.round(niceStep(Math.max(1, x1 - x0), ticks)));
    for (let i = Math.ceil(x0 / tickStep) * tickStep; i <= x1; i += tickStep) {
      if (i >= 0 && i < count) ctx.fillText(String(i + 1), px(i), plot.y + plot.h + 5);
    }

    ctx.save();
    ctx.beginPath();
    ctx.rect(plot.x, plot.y, plot.w, plot.h);
    ctx.clip();

    // la media della sessione aperta: una riga tratteggiata con il suo valore
    const labels: { text: string; x: number; y: number }[] = [];
    if (!compact && kinds.includes("single") && sessionMean > low && sessionMean < high) {
      ctx.fillStyle = faint;
      const y = Math.round(py(sessionMean));
      for (let x = plot.x; x < plot.x + plot.w; x += 9) ctx.fillRect(x, y, 5, 1);
      labels.push({ text: app.t("chartMeanLine", timeText(sessionMean)), x: plot.x + 8, y: y - 8 });
    }

    // i singoli sotto, le medie sopra
    const order = series.map((s, k) => k).sort((a, b) => Number(series[b].kind === "single") - Number(series[a].kind === "single"));
    for (const k of order) {
      const s = series[k];
      const color = s.kind === "single" ? (compact ? muted : text) : seriesColor(s.kind, text);
      if (asDots(s)) {
        const size = last - first > plot.w ? 3 : last - first > plot.w / 4 ? 4 : 5;
        const image = sprite(s.session ? "ring" : "dot", color, s.session ? size + 1 : size, ratio);
        const up = sprite("up", color, 7, ratio);
        const down = sprite("down", color, 7, ratio);
        const half = (s.session ? size + 1 : size) / 2;
        ctx.globalAlpha = s.session ? 0.5 : 0.72;
        for (let i = first; i <= last && i < s.values.length; i++) {
          const v = s.values[i];
          if (v !== v) continue;
          if (v > high) ctx.drawImage(up, px(i) - 3.5, plot.y + 12 + s.session * 9, 7, 7);
          else if (v < low) ctx.drawImage(down, px(i) - 3.5, plot.y + plot.h - 9, 7, 7);
          else ctx.drawImage(image, px(i) - half, py(v) - half, half * 2, half * 2);
        }
        ctx.globalAlpha = 1;
        continue;
      }
      // linea a colonnine: larga quanto il tratto, tratteggiata per le sessioni a confronto
      const thick = s.kind === "single" ? 1.2 : 2;
      const dash = SESSION_DASHES[s.session % SESSION_DASHES.length];
      const period = dash.reduce((sum, part) => sum + part, 0);
      ctx.fillStyle = color;
      const [lo, hi] = [lows[k], highs[k]];
      for (let c = 0; c < wide; c++) {
        if (lo[c] !== lo[c]) continue;
        if (period) {
          let at = c % period;
          let on = true;
          for (const part of dash) {
            if (at < part) break;
            at -= part;
            on = !on;
          }
          if (!on) continue;
        }
        const top = py(hi[c]);
        ctx.fillRect(plot.x + c - (thick - 1) / 2, top - thick / 2, thick, Math.max(thick, py(lo[c]) - top + thick));
      }
    }

    // retta di tendenza dei singoli visibili, una per sessione
    if (trend) {
      sources.forEach((source, session) => {
        if (!source.kinds.includes("single")) return;
        const values = source.single;
        let [n, sx, sy, sxx, sxy] = [0, 0, 0, 0, 0];
        for (let i = first; i <= last && i < values.length; i++) {
          const v = values[i];
          if (v !== v) continue;
          n++;
          sx += i;
          sy += v;
          sxx += i * i;
          sxy += i * v;
        }
        const spread = n * sxx - sx * sx;
        if (n < 3 || spread <= 0) return;
        const slope = (n * sxy - sx * sy) / spread;
        const base = (sy - slope * sx) / n;
        const end = Math.min(last, values.length - 1);
        ctx.strokeStyle = text;
        ctx.globalAlpha = session ? 0.4 : 0.6;
        ctx.lineWidth = 1.4;
        ctx.setLineDash(session ? [3, 5] : [6, 5]);
        ctx.beginPath();
        ctx.moveTo(px(first), py(base + slope * first));
        ctx.lineTo(px(end), py(base + slope * end));
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.globalAlpha = 1;
        if (!compact && !session) {
          const per100 = slope * 100;
          const amount = `${per100 > 0 ? "+" : per100 < 0 ? "−" : ""}${timeText(Math.abs(per100))}`;
          labels.push({ text: app.t("chartTrendPer100", amount), x: plot.x + plot.w - 8, y: Math.min(plot.y + plot.h - 12, Math.max(plot.y + 24, py(base + slope * end) - 12)) });
        }
      });
    }

    // record: pieni sui singoli, anelli sulle medie (solo la sessione aperta)
    const pbDot = sprite("dot", pb, dots ? 7 : 6, ratio);
    const pbRing = sprite("ring", pb, 7, ratio);
    const pbDown = sprite("down", pb, 8, ratio);
    for (const s of series) {
      if (s.session) continue;
      const marks = s.kind === "single" ? data.pb : recordsOf(s.values);
      const [image, size] = s.kind === "single" ? [pbDot, dots ? 7 : 6] : [pbRing, 7];
      for (const i of marks) {
        const v = s.values[i];
        if (i < first || i > last || v !== v || v > high) continue;
        if (v < low) ctx.drawImage(pbDown, px(i) - 4, plot.y + plot.h - 10, 8, 8);
        else ctx.drawImage(image, px(i) - size / 2, py(v) - size / 2, size, size);
      }
    }
    // DNF: croci rosse in alto, una riga per sessione
    const cross = sprite("cross", danger, 8, ratio);
    sources.forEach((source, session) => {
      if (!source.kinds.includes("single")) return;
      ctx.globalAlpha = session ? 0.6 : 1;
      for (const i of source.data.dnf) {
        if (i >= first && i <= last) ctx.drawImage(cross, px(i) - 4, plot.y + 2 + session * 9, 8, 8);
      }
    });
    ctx.globalAlpha = 1;

    // le scritte sopra tutto, su una pastiglia che le stacca dalle linee
    ctx.font = "11px 'Segoe UI', sans-serif";
    ctx.textBaseline = "middle";
    const ground = css("--surface-solid");
    for (const label of labels) {
      const right = label.x > plot.x + plot.w / 2;
      const size = ctx.measureText(label.text).width;
      const x = right ? label.x - size : label.x;
      ctx.globalAlpha = 0.78;
      ctx.fillStyle = ground;
      ctx.fillRect(x - 4, label.y - 8, size + 8, 16);
      ctx.globalAlpha = 1;
      ctx.fillStyle = muted;
      ctx.textAlign = "left";
      ctx.fillText(label.text, x, label.y);
    }
    if (clipped) {
      ctx.fillStyle = faint;
      ctx.textAlign = "right";
      ctx.fillText(app.t("chartOffScale"), plot.x + plot.w - 8, plot.y + 28);
    }
    ctx.restore();
  }

  // un disegno per fotogramma, anche se cambiano più cose insieme
  let queued = 0;
  $effect(() => {
    void [data, series, sources, range, width, height, trend, compact, sessionMean, app.settings.theme, app.settings.colors, app.lang, sep, canvas];
    cancelAnimationFrame(queued);
    queued = requestAnimationFrame(() => {
      paint();
      painted++;
    });
    return () => cancelAnimationFrame(queued);
  });

  // -- sotto il mouse -----------------------------------------------------------------------------

  type Mark = { x: number; y: number; color: string };
  type TipLine = { label: string; value: string; color: string; head: boolean };
  const tip = $derived.by(() => {
    void painted;
    const g = geometry;
    if (hover === null || !g.w || hover < Math.floor(g.x0) || hover > Math.ceil(g.x1)) return null;
    const i = hover;
    const x = g.x + ((i - g.x0) / Math.max(1e-9, g.x1 - g.x0)) * g.w;
    if (x < g.x - 1 || x > g.x + g.w + 1) return null;
    const marks: Mark[] = [];
    const lines: TipLine[] = [];
    sources.forEach((source, session) => {
      if (sources.length > 1) lines.push({ label: session ? source.name : (app.session?.info.name ?? ""), value: "", color: "", head: true });
      for (const s of series) {
        if (s.session !== session) continue;
        const v = s.values[i];
        const color = seriesColor(s.kind, "var(--text)");
        const label = s.kind === "single" ? app.t("timeColumn") : s.kind;
        if (v === v) {
          lines.push({ label, value: (s.kind === "single" && !session && timeLabel?.(i)) || timeText(v), color, head: false });
          if (v <= g.high && v >= g.low) marks.push({ x, y: g.y + g.h - ((v - g.low) / (g.high - g.low)) * g.h, color });
        } else if (s.kind === "single" && source.dnf.has(i)) {
          lines.push({ label, value: "DNF", color: "var(--danger)", head: false });
        }
      }
    });
    const date = data.dates?.[i];
    return { x, marks, lines, title: `#${i + 1}${date && !others.length ? ` · ${dateText(app.lang, date)}` : ""}`, flip: x > g.x + g.w * 0.62 };
  });

  const indexAt = (clientX: number) => {
    const box = canvas!.getBoundingClientRect();
    const share = (clientX - box.left - PAD.left) / Math.max(1, width - PAD.left - PAD.right);
    return range[0] + share * (range[1] - range[0]);
  };

  function clamp(from: number, to: number): [number, number] {
    const all = Math.max(1, count - 1);
    const span = Math.min(all, Math.max(4, to - from));
    const start = Math.min(all - span, Math.max(0, from));
    return [start, start + span];
  }

  // -- spostamenti --------------------------------------------------------------------------------

  let tween = 0;
  /** Porta l'intervallo visibile a `target` (`null` = quello di partenza), scorrendo se si può. */
  function moveTo(target: [number, number] | null) {
    cancelAnimationFrame(tween);
    const from: [number, number] = [...range];
    const to = target ?? full;
    const duration = motionMs(220);
    if (!duration || (Math.abs(from[0] - to[0]) < 1 && Math.abs(from[1] - to[1]) < 1)) {
      view = target;
      return;
    }
    const start = performance.now();
    const step = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - (1 - t) ** 3;
      view = t < 1 ? [from[0] + (to[0] - from[0]) * eased, from[1] + (to[1] - from[1]) * eased] : target;
      if (t < 1) tween = requestAnimationFrame(step);
    };
    tween = requestAnimationFrame(step);
  }

  /** Tutte le solve. */
  export function showAll() {
    moveTo(tail ? [0, Math.max(1, count - 1)] : null);
  }

  /** Le ultime `n` solve. */
  export function showLast(n: number) {
    const all = Math.max(1, count - 1);
    moveTo(n >= count ? (tail ? [0, all] : null) : [all - Math.max(4, n - 1), all]);
  }

  function onMove(e: PointerEvent) {
    if (drag && interactive) {
      const shift = ((drag.x - e.clientX) / Math.max(1, width - PAD.left - PAD.right)) * (drag.from[1] - drag.from[0]);
      if (Math.abs(drag.x - e.clientX) > 3) drag.moved = true;
      if (drag.moved) {
        cancelAnimationFrame(tween);
        view = clamp(drag.from[0] + shift, drag.from[1] + shift);
      }
    }
    const i = Math.round(indexAt(e.clientX));
    const next = i >= 0 && i < count ? i : null;
    if (next !== hover) hover = next;
  }

  function onDown(e: PointerEvent) {
    if (e.button !== 0) return;
    drag = { x: e.clientX, from: [...range] as [number, number], moved: false };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onUp(e: PointerEvent) {
    const moved = drag?.moved;
    drag = null;
    if (moved) return;
    const i = Math.round(indexAt(e.clientX));
    if (i >= 0 && i < count) onpick?.(i);
  }

  function onWheel(e: WheelEvent) {
    if (!interactive) return;
    e.preventDefault();
    cancelAnimationFrame(tween);
    const at = indexAt(e.clientX);
    const factor = e.deltaY > 0 ? 1.25 : 0.8;
    const next = clamp(at - (at - range[0]) * factor, at + (range[1] - at) * factor);
    view = next[1] - next[0] >= count - 1 ? null : next;
  }
</script>

<div class="chart" bind:clientWidth={width} bind:clientHeight={height}>
  <canvas
    bind:this={canvas}
    class:grab={interactive}
    onpointermove={onMove}
    onpointerdown={onDown}
    onpointerup={onUp}
    onpointerleave={() => (hover = null)}
    onwheel={onWheel}
    ondblclick={() => interactive && moveTo(null)}
    aria-label={app.t("chart")}
  ></canvas>
  {#if tip}
    <i class="cross" style:translate="{Math.round(tip.x)}px 0" style:top="{PAD.top}px" style:bottom="{PAD.bottom}px"></i>
    {#each tip.marks as mark, m (m)}
      <i class="mark" style:translate="{mark.x}px {mark.y}px" style:background={mark.color}></i>
    {/each}
    <div class="tip num" class:flip={tip.flip} style:translate="{Math.round(tip.x)}px 0" style:top="{PAD.top + 6}px">
      <div class="box">
        <span class="title">{tip.title}</span>
        {#each tip.lines as line, l (l)}
          {#if line.head}
            <span class="who">{line.label}</span>
          {:else}
            <span class="row"><i style:background={line.color}></i>{line.label}<b>{line.value}</b></span>
          {/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .chart {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }

  canvas.grab {
    cursor: crosshair;
    touch-action: none;
  }

  /* i segni sotto il mouse: si spostano senza ridisegnare il grafico */
  .cross,
  .mark,
  .tip {
    position: absolute;
    left: 0;
    pointer-events: none;
  }

  .cross {
    width: 1px;
    background: var(--faint);
  }

  .mark {
    top: 0;
    width: 8px;
    height: 8px;
    margin: -4px 0 0 -4px;
    border: 1.5px solid var(--surface-solid);
    border-radius: 50%;
  }

  .tip {
    width: 0;
  }

  .box {
    position: absolute;
    top: 0;
    left: 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    max-width: 260px;
    padding: 7px 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-small);
    background: var(--surface-solid);
    color: var(--text);
    font-size: var(--fs-sm);
    box-shadow: var(--shadow-pop);
  }

  .tip.flip .box {
    left: auto;
    right: 12px;
  }

  .title,
  .who {
    color: var(--muted);
  }

  .who {
    margin-top: 3px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--muted);
  }

  .row i {
    flex: none;
    width: 8px;
    height: 3px;
    border-radius: 2px;
  }

  .row b {
    margin-left: auto;
    padding-left: var(--s-4);
    color: var(--text);
    font-weight: 600;
  }
</style>
