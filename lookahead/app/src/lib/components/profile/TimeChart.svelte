<script lang="ts">
  // Valori nel tempo su un asse di date: linee, punti e gradini (lo storico di un record, la
  // media per periodo). I valori, i loro testi e le note arrivano dal core; qui si decide solo
  // la scala e si disegna.
  //
  // Come il grafico della sessione: le linee sono colonnine piene (una spezzata lunga con
  // `stroke()` costa millisecondi a serie), i punti immaginette preparate una volta per colore,
  // e il mouse non ridisegna niente: il punto acceso e il riquadro sono elementi della pagina.
  import { app } from "$lib/app.svelte";
  import type { ProfileTimeSeries } from "$lib/api";
  import { dateText } from "$lib/i18n";
  import { TIME_STEPS, canvasColor, cssColor, dateTicks, niceTicks, tickText } from "./axis";
  import Tip, { type TipData } from "./Tip.svelte";

  let {
    series,
    label,
    end,
    robust = true,
    dated = false,
  }: {
    series: ProfileTimeSeries[];
    /** Nome del grafico per chi usa uno screen reader. */
    label: string;
    /** I gradini arrivano fin qui (adesso), in millisecondi. */
    end?: number;
    /** La scala si ferma poco sopra il 97° percentile: un valore lontanissimo non schiaccia il resto. */
    robust?: boolean;
    /** Nel riquadro sotto il mouse, la data del punto come titolo. */
    dated?: boolean;
  } = $props();

  const DAY = 86_400_000;
  let canvas = $state<HTMLCanvasElement>();
  let width = $state(0);
  let height = $state(0);
  let hover = $state<number | null>(null);
  let painted = $state(0);
  /** I punti a schermo (non reattivi: li riscrive ogni disegno): serie, indice, x e y in pixel. */
  let hits: { s: number; i: number; x: number; y: number }[] = [];
  // svelte-ignore non_reactive_update
  let area = { x: 0, y: 0, w: 0, h: 0 };

  const sep = $derived(String(app.settings.decimal_sep ?? "."));
  const shown = $derived(series.filter((s) => s.points.some((p) => p.v !== null)));

  const sprites = new Map<string, HTMLCanvasElement>();
  /** Un pallino di `size` pixel, disegnato una volta per colore e densità dello schermo. */
  function dot(color: string, size: number, ratio: number): HTMLCanvasElement {
    const key = `${color}|${size}|${ratio}`;
    let image = sprites.get(key);
    if (!image) {
      image = document.createElement("canvas");
      image.width = image.height = Math.ceil(size * ratio);
      const ctx = image.getContext("2d")!;
      ctx.scale(ratio, ratio);
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(size / 2, size / 2, size / 2 - 0.5, 0, Math.PI * 2);
      ctx.fill();
      sprites.set(key, image);
    }
    return image;
  }

  /** Un tratto di linea come colonnine piene, una per pixel. */
  function segment(ctx: CanvasRenderingContext2D, xa: number, ya: number, xb: number, yb: number, thick: number) {
    const slope = xb - xa > 1e-9 ? (yb - ya) / (xb - xa) : 0;
    for (let c = Math.floor(xa); c < Math.max(Math.ceil(xb), Math.floor(xa) + 1); c++) {
      const y1 = ya + slope * (Math.max(xa, c) - xa);
      const y2 = xb - xa > 1e-9 ? ya + slope * (Math.min(xb, c + 1) - xa) : yb;
      ctx.fillRect(c, Math.min(y1, y2) - thick / 2, 1, Math.abs(y2 - y1) + thick);
    }
  }

  function paint() {
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const ratio = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    hits = [];
    area = { x: 0, y: 0, w: 0, h: 0 };
    const values: number[] = [];
    let [x0, x1] = [Infinity, end ?? -Infinity];
    for (const s of shown) {
      for (const p of s.points) {
        if (p.v === null) continue;
        values.push(p.v);
        x0 = Math.min(x0, p.t);
        x1 = Math.max(x1, p.t);
      }
    }
    if (!values.length || width < 80 || height < 60) return;
    if (x1 - x0 < DAY) [x0, x1] = [x0 - DAY / 2, x1 + DAY / 2];
    const margin = (x1 - x0) * 0.02;
    [x0, x1] = [x0 - margin, x1 + margin];
    values.sort((a, b) => a - b);
    let [lo, hi] = [values[0], values[values.length - 1]];
    if (robust && values.length >= 12) {
      const at = (values.length - 1) * 0.97;
      const below = values[Math.floor(at)];
      hi = Math.min(hi, (below + (values[Math.ceil(at)] - below) * (at - Math.floor(at))) * 1.08);
    }
    const pad = Math.max((hi - lo) * 0.08, 50);
    [lo, hi] = [Math.max(0, lo - pad), hi + pad];

    const [line, muted, ground] = [canvasColor(canvas, "line"), canvasColor(canvas, "muted"), getComputedStyle(canvas).getPropertyValue("--surface-solid").trim()];
    const { ticks, step } = niceTicks(lo, hi, 6, TIME_STEPS);
    const tickLabels = ticks.map((v) => tickText(v, step, sep));
    ctx.font = "11px 'Segoe UI', sans-serif";
    ctx.textBaseline = "middle";
    const left = Math.ceil(Math.max(...tickLabels.map((t) => ctx.measureText(t).width))) + 10;
    area = { x: left, y: 8, w: width - left - 10, h: height - 8 - 22 };
    const px = (t: number) => area.x + ((t - x0) / (x1 - x0)) * area.w;
    const py = (v: number) => area.y + area.h - ((Math.min(v, hi) - lo) / (hi - lo)) * area.h;

    // griglia, tempi a sinistra, date sotto
    ctx.textAlign = "right";
    ticks.forEach((tick, i) => {
      const y = Math.round(py(tick));
      ctx.globalAlpha = 0.6;
      ctx.fillStyle = line;
      ctx.fillRect(area.x, y, area.w, 1);
      ctx.globalAlpha = 1;
      ctx.fillStyle = muted;
      ctx.fillText(tickLabels[i], left - 6, y);
    });
    ctx.fillStyle = line;
    ctx.fillRect(area.x, Math.round(area.y + area.h), area.w, 1);
    ctx.textAlign = "center";
    for (const tick of dateTicks(x0, x1, area.w / 72, app.lang)) {
      const x = Math.round(px(tick.t));
      ctx.fillStyle = line;
      ctx.fillRect(x, area.y + area.h, 1, 4);
      ctx.fillStyle = muted;
      ctx.fillText(tick.label, Math.min(Math.max(x, area.x + 14), area.x + area.w - 14), area.y + area.h + 13);
    }

    ctx.save();
    ctx.beginPath();
    ctx.rect(area.x, area.y - 4, area.w, area.h + 8);
    ctx.clip();
    shown.forEach((s, k) => {
      const color = canvasColor(canvas!, s.color);
      const points = s.points.map((p, i) => ({ i, t: p.t, v: p.v })).filter((p): p is { i: number; t: number; v: number } => p.v !== null);
      ctx.fillStyle = color;
      if (s.style === "dash") {
        // un solo tratto: qui `stroke()` non costa niente
        ctx.strokeStyle = color;
        ctx.globalAlpha = 0.7;
        ctx.lineWidth = 1.6;
        ctx.setLineDash([6, 5]);
        ctx.beginPath();
        points.forEach((p, n) => (n ? ctx.lineTo(px(p.t), py(p.v)) : ctx.moveTo(px(p.t), py(p.v))));
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.globalAlpha = 1;
        return;
      }
      if (s.style === "step") {
        points.forEach((p, n) => {
          const next = points[n + 1];
          const [from, to] = [px(p.t), next ? px(next.t) : px(end ?? p.t)];
          ctx.fillRect(from, py(p.v) - 1, Math.max(1, to - from), 2);
          if (next) ctx.fillRect(to - 1, Math.min(py(p.v), py(next.v)) - 1, 2, Math.abs(py(next.v) - py(p.v)) + 2);
        });
      } else if (s.style.startsWith("line")) {
        const thick = k === 0 ? 2.2 : 1.6;
        for (let n = 1; n < points.length; n++) {
          const [a, b] = [points[n - 1], points[n]];
          if (s.gap && b.t - a.t > s.gap) continue;
          segment(ctx, px(a.t), py(a.v), px(b.t), py(b.v), thick);
        }
      }
      if (s.style !== "line") {
        const size = s.style === "dots" ? 6 : 7;
        const image = dot(color, size, ratio);
        // un bordo del colore dello sfondo stacca i punti dalla linea
        const rim = dot(ground, size + 3, ratio);
        for (const p of points) {
          if (s.style !== "dots") ctx.drawImage(rim, px(p.t) - (size + 3) / 2, py(p.v) - (size + 3) / 2, size + 3, size + 3);
          ctx.drawImage(image, px(p.t) - size / 2, py(p.v) - size / 2, size, size);
        }
      }
      for (const p of points) hits.push({ s: k, i: p.i, x: px(p.t), y: py(p.v) });
    });
    ctx.restore();
  }

  // un disegno per fotogramma, anche se cambiano più cose insieme
  let queued = 0;
  $effect(() => {
    void [shown, end, robust, width, height, sep, app.settings.theme, app.settings.colors, app.lang, canvas];
    cancelAnimationFrame(queued);
    queued = requestAnimationFrame(() => {
      paint();
      painted++;
    });
    return () => cancelAnimationFrame(queued);
  });

  /** Il punto più vicino al mouse (per ascissa), con quelli delle altre serie nello stesso istante. */
  const tip = $derived.by<(TipData & { marks: { x: number; y: number; color: string }[] }) | null>(() => {
    void painted;
    if (hover === null || !hits[hover]) return null;
    const near = hits[hover];
    const t = shown[near.s].points[near.i].t;
    const marks: { x: number; y: number; color: string }[] = [];
    const rows: TipData["rows"] = [];
    let notes: string[] = [];
    for (const hit of hits) {
      const s = shown[hit.s];
      const point = s.points[hit.i];
      if (point.t !== t) continue;
      marks.push({ x: hit.x, y: hit.y, color: cssColor(s.color) });
      rows.push({ color: cssColor(s.color), label: s.label, value: point.text });
      if (!notes.length && point.note) notes = point.note.split("\n");
    }
    return { x: near.x, y: Math.min(near.y, area.y + area.h - 70), title: dated ? dateText(app.lang, t) : "", rows, notes, marks };
  });

  function onMove(e: PointerEvent) {
    if (!canvas) return;
    const box = canvas.getBoundingClientRect();
    const [x, y] = [e.clientX - box.left, e.clientY - box.top];
    let [best, at] = [Infinity, -1];
    hits.forEach((hit, n) => {
      if (shown[hit.s].style === "dash") return;
      // conta soprattutto l'ascissa: a parità (più serie nello stesso periodo) il punto più vicino
      const distance = Math.abs(hit.x - x) * 4 + Math.abs(hit.y - y);
      if (distance < best) [best, at] = [distance, n];
    });
    const next = at >= 0 && Math.abs(hits[at].x - x) < 48 ? at : null;
    if (next !== hover) hover = next;
  }
</script>

<div class="wrap">
  {#if shown.length > 1}
    <div class="legend">
      {#each shown as s (s.label)}
        <span><i class:dash={s.style === "dash"} class:dots={s.style === "dots"} style:color={cssColor(s.color)}></i>{s.label}</span>
      {/each}
    </div>
  {/if}
  <div class="chart" bind:clientWidth={width} bind:clientHeight={height}>
    {#if !shown.length}
      <p class="none">{app.t("profileNoData")}</p>
    {:else}
      <canvas bind:this={canvas} aria-label={label} onpointermove={onMove} onpointerleave={() => (hover = null)}></canvas>
      {#if tip}
        <i class="cross" style:translate="{Math.round(tip.x)}px 0" style:top="{area.y}px" style:height="{area.h}px"></i>
        {#each tip.marks as mark, m (m)}<i class="mark" style:translate="{mark.x}px {mark.y}px" style:background={mark.color}></i>{/each}
      {/if}
      <Tip {tip} {width} />
    {/if}
  </div>
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    width: 100%;
    height: 100%;
    min-height: 0;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-1) var(--s-4);
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  /* il campione prende la forma della serie: linea, tratteggio o punto */
  .legend i {
    width: 14px;
    height: 0;
    border-top: 2px solid currentColor;
  }

  .legend i.dash {
    border-top-style: dashed;
  }

  .legend i.dots {
    width: 7px;
    height: 7px;
    border: 0;
    border-radius: 50%;
    background: currentColor;
  }

  .chart {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }

  .cross,
  .mark {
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
    width: 9px;
    height: 9px;
    margin: -4.5px 0 0 -4.5px;
    border: 1.5px solid var(--surface-solid);
    border-radius: 50%;
  }

  .none {
    display: grid;
    place-items: center;
    height: 100%;
    color: var(--faint);
    font-size: var(--fs-sm);
  }
</style>
