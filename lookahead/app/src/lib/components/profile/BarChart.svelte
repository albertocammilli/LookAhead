<script lang="ts">
  // Barre per categoria (attività, solve per periodo, giorni della settimana, ore) con l'asse
  // dei valori. Con `diverging` le barre partono da zero verso l'alto (verde: meglio) o verso
  // il basso (rosso: peggio).
  //
  // Si disegna una volta per dati e misura, con soli rettangoli pieni (anche con migliaia di
  // barre, più strette di un pixel, resta un disegno da pochi millisecondi). Il mouse non
  // ridisegna niente: la colonna accesa e il riquadro sono elementi della pagina sopra il disegno.
  import { app } from "$lib/app.svelte";
  import type { ProfileBars } from "$lib/api";
  import { COUNT_STEPS, PERCENT_STEPS, canvasColor, countText, niceTicks } from "./axis";
  import Tip, { type TipData } from "./Tip.svelte";

  let {
    bars,
    label,
    diverging = false,
    unit = "",
    color = "accent",
    valueLabel = "",
  }: {
    bars: ProfileBars;
    /** Nome del grafico per chi usa uno screen reader. */
    label: string;
    diverging?: boolean;
    /** Dopo i numeri dell'asse ("%"). */
    unit?: string;
    color?: string;
    /** Davanti al valore, nel riquadro sotto il mouse. */
    valueLabel?: string;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let width = $state(0);
  let height = $state(0);
  let hover = $state<{ index: number; y: number } | null>(null);
  /** Cambia a ogni disegno: i segni sotto il mouse si rimettono al posto giusto. */
  let painted = $state(0);
  /** Dove sta il disegno (non reattivo: lo riscrive ogni disegno). */
  let plot = { x: 0, y: 0, w: 0, h: 0, slot: 0 };

  const empty = $derived(!bars.values.some((v) => v !== null));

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
    plot = { x: 0, y: 0, w: 0, h: 0, slot: 0 };
    const values = bars.values;
    const numbers = values.filter((v): v is number => v !== null);
    if (!numbers.length || width < 60 || height < 50) return;

    const [line, muted] = [canvasColor(canvas, "line"), canvasColor(canvas, "muted")];
    const [good, bad, fill] = [canvasColor(canvas, "ok"), canvasColor(canvas, "danger"), canvasColor(canvas, color)];
    let [lo, hi] = [0, Math.max(...numbers) * 1.1 || 1];
    if (diverging) {
      const most = Math.max(...numbers.map(Math.abs)) || 1;
      [lo, hi] = [-most * 1.1, most * 1.1];
    }
    const { ticks } = niceTicks(lo, hi, 4, diverging ? PERCENT_STEPS : COUNT_STEPS);
    const tickLabels = ticks.map((v) => countText(v, app.lang) + unit);
    ctx.font = "11px 'Segoe UI', sans-serif";
    ctx.textBaseline = "middle";
    const left = Math.ceil(Math.max(...tickLabels.map((t) => ctx.measureText(t).width))) + 10;
    const n = values.length;
    const area = { x: left, y: 8, w: width - left - 8, h: height - 8 - 22 };
    const slot = area.w / n;
    plot = { ...area, slot };
    const py = (v: number) => area.y + area.h - ((v - lo) / (hi - lo)) * area.h;

    // griglia e numeri dell'asse
    ctx.textAlign = "right";
    ticks.forEach((tick, i) => {
      const y = Math.round(py(tick));
      ctx.globalAlpha = diverging && tick === 0 ? 1 : 0.6;
      ctx.fillStyle = line;
      ctx.fillRect(area.x, y, area.w, 1);
      ctx.globalAlpha = 1;
      ctx.fillStyle = muted;
      ctx.fillText(tickLabels[i], left - 6, y);
    });

    // barre: larghe al più 24 pixel; quando sono più fitte dei pixel si sovrappongono, e vince la più alta
    const wide = slot >= 5 ? Math.min(24, slot - 3) : Math.max(1, slot);
    const base = diverging ? py(0) : area.y + area.h;
    const round = n <= 120 && wide >= 5;
    for (let k = 0; k < n; k++) {
      const v = values[k];
      if (v === null || v === 0) continue;
      const y = py(v);
      const [top, bottom] = y < base ? [y, base] : [base, y];
      const x = area.x + slot * (k + 0.5) - wide / 2;
      ctx.fillStyle = diverging ? (v > 0 ? good : bad) : fill;
      const tall = Math.max(1, bottom - top);
      if (round) {
        const radius = Math.min(3, wide / 2, tall / 2);
        ctx.beginPath();
        ctx.roundRect(x, top, wide, tall, y < base ? [radius, radius, 0, 0] : [0, 0, radius, radius]);
        ctx.fill();
      } else {
        ctx.fillRect(slot >= 2 ? x : Math.floor(x), top, wide, tall);
      }
    }
    if (!diverging) {
      ctx.fillStyle = line;
      ctx.fillRect(area.x, Math.round(area.y + area.h), area.w, 1);
    }

    // etichette sotto: una ogni tante, quante ce ne stanno
    const widest = Math.max(...bars.labels.map((t) => ctx.measureText(t).width));
    const every = Math.max(1, Math.ceil((widest + 8) / slot));
    ctx.fillStyle = muted;
    ctx.textAlign = "center";
    for (let k = 0; k < n; k += every) ctx.fillText(bars.labels[k], area.x + slot * (k + 0.5), area.y + area.h + 12);
  }

  // un disegno per fotogramma, anche se cambiano più cose insieme
  let queued = 0;
  $effect(() => {
    void [bars, width, height, diverging, unit, color, app.settings.theme, app.settings.colors, app.lang, canvas];
    cancelAnimationFrame(queued);
    queued = requestAnimationFrame(() => {
      paint();
      painted++;
    });
    return () => cancelAnimationFrame(queued);
  });

  const tip = $derived.by<(TipData & { left: number; wide: number; top: number; tall: number }) | null>(() => {
    void painted;
    if (!hover || !plot.slot) return null;
    const k = hover.index;
    if (k < 0 || k >= bars.values.length) return null;
    return {
      x: plot.x + plot.slot * (k + 0.5),
      y: Math.min(hover.y, plot.y + plot.h - 40),
      title: bars.titles[k] || bars.labels[k],
      rows: [{ label: valueLabel, value: bars.texts[k] ?? "" }],
      notes: bars.extra[k] ? [bars.extra[k]] : [],
      left: plot.x + plot.slot * k,
      wide: Math.max(1, plot.slot),
      top: plot.y,
      tall: plot.h,
    };
  });

  function onMove(e: PointerEvent) {
    if (!canvas || !plot.slot) return;
    const box = canvas.getBoundingClientRect();
    const index = Math.floor((e.clientX - box.left - plot.x) / plot.slot);
    const inside = index >= 0 && index < bars.values.length;
    const y = e.clientY - box.top;
    // il riquadro segue il mouse a scatti di qualche pixel: dentro la stessa barra non cambia niente
    if (!inside) hover = null;
    else if (!hover || hover.index !== index || Math.abs(hover.y - y) > 12) hover = { index, y };
  }
</script>

<div class="chart" bind:clientWidth={width} bind:clientHeight={height}>
  {#if empty}
    <p class="none">{app.t("profileNoData")}</p>
  {:else}
    <canvas bind:this={canvas} aria-label={label} onpointermove={onMove} onpointerleave={() => (hover = null)}></canvas>
    {#if tip}<i class="column" style:translate="{tip.left}px {tip.top}px" style:width="{tip.wide}px" style:height="{tip.tall}px"></i>{/if}
    <Tip {tip} {width} />
  {/if}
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

  .column {
    position: absolute;
    top: 0;
    left: 0;
    background: color-mix(in srgb, var(--text) 6%, transparent);
    pointer-events: none;
  }

  .none {
    display: grid;
    place-items: center;
    height: 100%;
    color: var(--faint);
    font-size: var(--fs-sm);
  }
</style>
