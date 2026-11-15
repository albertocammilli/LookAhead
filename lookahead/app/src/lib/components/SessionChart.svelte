<script lang="ts">
  // Grafico dei tempi della sessione: singoli e medie, record e DNF, retta di tendenza.
  // Il colore identifica la serie; il giallo è dei record, il rosso dei DNF. Con molte solve
  // per pixel ogni colonna disegna il suo minimo e il suo massimo: la forma resta leggibile.
  import { app } from "$lib/app.svelte";
  import type { ChartData } from "$lib/api";
  import { seriesColor } from "$lib/chart";

  let {
    data,
    kinds,
    interactive = false,
    trend = false,
    onpick,
    onrange,
  }: {
    data: ChartData;
    /** Le serie da disegnare: `single`, `ao5`... */
    kinds: string[];
    /** Rotella per ingrandire, trascinamento per scorrere, doppio clic per tornare a tutto. */
    interactive?: boolean;
    trend?: boolean;
    onpick?: (index: number) => void;
    /** L'intervallo di solve a schermo (posizioni, estremi compresi). */
    onrange?: (first: number, last: number) => void;
  } = $props();

  const colorOf = seriesColor;

  const PAD = { left: 46, right: 10, top: 10, bottom: 20 };

  let canvas = $state<HTMLCanvasElement>();
  let width = $state(0);
  let height = $state(0);
  // intervallo visibile, in posizioni (può avere la virgola mentre si scorre)
  let view = $state<[number, number] | null>(null);
  let hover = $state<number | null>(null);
  let drag: { x: number; from: [number, number]; moved: boolean } | null = null;

  const count = $derived(data.single.length);
  const range = $derived<[number, number]>(view ?? [0, Math.max(1, count - 1)]);

  $effect(() => {
    // dati nuovi (un'altra sessione): si torna a vedere tutto
    void data;
    view = null;
    hover = null;
  });

  $effect(() => {
    onrange?.(Math.max(0, Math.ceil(range[0])), Math.min(count - 1, Math.floor(range[1])));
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

  type Series = { kind: string; values: (number | null)[] };
  const series = $derived<Series[]>(
    kinds.flatMap((kind) => {
      if (kind === "single") return [{ kind, values: data.single }];
      const found = data.averages.find(([name]) => name === kind);
      return found ? [{ kind, values: found[1] }] : [];
    }),
  );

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
    if (plot.w < 20 || plot.h < 20 || !count) return;

    const [x0, x1] = range;
    const first = Math.max(0, Math.floor(x0));
    const last = Math.min(count - 1, Math.ceil(x1));
    // altezza: dai valori visibili di tutte le serie disegnate
    let [low, high] = [Infinity, -Infinity];
    for (const s of series) {
      for (let i = first; i <= last; i++) {
        const v = s.values[i];
        if (v !== null && v !== undefined) {
          if (v < low) low = v;
          if (v > high) high = v;
        }
      }
    }
    if (!Number.isFinite(low)) return;
    if (high - low < 200) [low, high] = [low - 100, high + 100];
    const margin = (high - low) * 0.06;
    [low, high] = [Math.max(0, low - margin), high + margin];
    const px = (i: number) => plot.x + ((i - x0) / Math.max(1e-9, x1 - x0)) * plot.w;
    const py = (v: number) => plot.y + plot.h - ((v - low) / (high - low)) * plot.h;

    // griglia e tempi a sinistra
    ctx.font = "11px 'Segoe UI', sans-serif";
    ctx.textBaseline = "middle";
    ctx.textAlign = "right";
    const step = niceStep(high - low, Math.max(2, Math.floor(plot.h / 44)));
    const decimals = step < 100 ? 2 : step < 1000 ? 1 : 0;
    for (let v = Math.ceil(low / step) * step; v <= high; v += step) {
      ctx.strokeStyle = line;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(plot.x, Math.round(py(v)) + 0.5);
      ctx.lineTo(plot.x + plot.w, Math.round(py(v)) + 0.5);
      ctx.stroke();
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
    const dense = last - first > plot.w * 2;
    for (const s of series) {
      ctx.strokeStyle = colorOf(s.kind, muted);
      ctx.lineWidth = s.kind === "single" ? 1 : 1.8;
      ctx.lineJoin = "round";
      ctx.beginPath();
      if (dense) {
        // una colonna per pixel: dal minimo al massimo dei valori che ci cadono
        const columns = Math.ceil(plot.w);
        let previous: number | null = null;
        for (let c = 0; c < columns; c++) {
          const from = Math.max(first, Math.floor(x0 + (c / columns) * (x1 - x0)));
          const to = Math.min(last, Math.floor(x0 + ((c + 1) / columns) * (x1 - x0)));
          let [lo, hi] = [Infinity, -Infinity];
          for (let i = from; i <= to; i++) {
            const v = s.values[i];
            if (v !== null && v !== undefined) {
              if (v < lo) lo = v;
              if (v > hi) hi = v;
            }
          }
          if (!Number.isFinite(lo)) {
            previous = null;
            continue;
          }
          const x = plot.x + c + 0.5;
          if (previous !== null) ctx.lineTo(x, py(hi));
          else ctx.moveTo(x, py(hi));
          ctx.lineTo(x, py(lo));
          previous = lo;
        }
      } else {
        let open = false;
        for (let i = first; i <= last; i++) {
          const v = s.values[i];
          if (v === null || v === undefined) {
            open = false;
            continue;
          }
          if (open) ctx.lineTo(px(i), py(v));
          else ctx.moveTo(px(i), py(v));
          open = true;
        }
      }
      ctx.stroke();
    }

    // retta di tendenza dei singoli visibili
    if (trend && kinds.includes("single")) {
      let [n, sx, sy, sxx, sxy] = [0, 0, 0, 0, 0];
      for (let i = first; i <= last; i++) {
        const v = data.single[i];
        if (v === null || v === undefined) continue;
        n++;
        sx += i;
        sy += v;
        sxx += i * i;
        sxy += i * v;
      }
      const spread = n * sxx - sx * sx;
      if (n > 2 && spread > 0) {
        const slope = (n * sxy - sx * sy) / spread;
        const base = (sy - slope * sx) / n;
        ctx.strokeStyle = text;
        ctx.globalAlpha = 0.55;
        ctx.lineWidth = 1.4;
        ctx.setLineDash([6, 5]);
        ctx.beginPath();
        ctx.moveTo(px(first), py(base + slope * first));
        ctx.lineTo(px(last), py(base + slope * last));
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.globalAlpha = 1;
      }
    }

    // record progressivi (gialli) e DNF (rossi, in alto)
    if (kinds.includes("single")) {
      ctx.fillStyle = pb;
      for (const i of data.pb) {
        const v = data.single[i];
        if (i < first || i > last || v === null || v === undefined) continue;
        ctx.beginPath();
        ctx.arc(px(i), py(v), dense ? 2.2 : 3, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.strokeStyle = danger;
      ctx.lineWidth = 1.5;
      for (const i of data.dnf) {
        if (i < first || i > last) continue;
        const x = px(i);
        ctx.beginPath();
        ctx.moveTo(x - 3, plot.y + 3);
        ctx.lineTo(x + 3, plot.y + 9);
        ctx.moveTo(x + 3, plot.y + 3);
        ctx.lineTo(x - 3, plot.y + 9);
        ctx.stroke();
      }
    }
    ctx.restore();

    // la solve sotto il mouse
    if (hover !== null && hover >= first && hover <= last) {
      const x = px(hover);
      ctx.strokeStyle = faint;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(Math.round(x) + 0.5, plot.y);
      ctx.lineTo(Math.round(x) + 0.5, plot.y + plot.h);
      ctx.stroke();
      const lines = [`#${hover + 1}`];
      for (const s of series) {
        const v = s.values[hover];
        const label = s.kind === "single" ? "" : `${s.kind} `;
        if (v !== null && v !== undefined) {
          lines.push(label + timeText(v));
          ctx.fillStyle = colorOf(s.kind, text);
          ctx.beginPath();
          ctx.arc(x, py(v), 3, 0, Math.PI * 2);
          ctx.fill();
        } else if (s.kind === "single" && data.dnf.includes(hover)) {
          lines.push("DNF");
        }
      }
      ctx.font = "12px 'Segoe UI', sans-serif";
      const boxWidth = Math.max(...lines.map((l) => ctx.measureText(l).width)) + 16;
      const boxHeight = lines.length * 16 + 10;
      const bx = x + 10 + boxWidth > plot.x + plot.w ? x - 10 - boxWidth : x + 10;
      const by = plot.y + 6;
      ctx.fillStyle = css("--surface-2");
      ctx.strokeStyle = line;
      ctx.beginPath();
      ctx.roundRect(bx, by, boxWidth, boxHeight, 6);
      ctx.fill();
      ctx.stroke();
      ctx.textAlign = "left";
      ctx.textBaseline = "top";
      lines.forEach((l, i) => {
        ctx.fillStyle = i ? text : muted;
        ctx.fillText(l, bx + 8, by + 6 + i * 16);
      });
    }
  }

  $effect(() => {
    void [data, series, range, hover, width, height, trend, app.settings.theme, canvas];
    paint();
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

  function onMove(e: PointerEvent) {
    if (drag && interactive) {
      const shift = ((drag.x - e.clientX) / Math.max(1, width - PAD.left - PAD.right)) * (drag.from[1] - drag.from[0]);
      if (Math.abs(drag.x - e.clientX) > 3) drag.moved = true;
      view = clamp(drag.from[0] + shift, drag.from[1] + shift);
      return;
    }
    const i = Math.round(indexAt(e.clientX));
    hover = i >= 0 && i < count ? i : null;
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
    const at = indexAt(e.clientX);
    const factor = e.deltaY > 0 ? 1.25 : 0.8;
    view = clamp(at - (at - range[0]) * factor, at + (range[1] - at) * factor);
    if (view[1] - view[0] >= count - 1) view = null;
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
    ondblclick={() => (view = null)}
    aria-label={app.t("chart")}
  ></canvas>
</div>

<style>
  .chart {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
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
</style>
