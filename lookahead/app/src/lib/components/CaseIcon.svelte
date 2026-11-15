<script lang="ts">
  // Disegno di un caso dell'Algorithm trainer: visto dall'alto con le strisce dei lati (EG:
  // anche lo strato sotto), oppure le facce U, F e R con lo slot davanti a destra (ZBLS).
  // Gli adesivi arrivano dal guscio come una riga di caratteri (src-tauri/src/core/training.rs).
  import { app } from "$lib/app.svelte";

  let {
    cells,
    view,
    size,
    rings,
    faces,
  }: {
    cells: string;
    view: string;
    size: number;
    rings: number;
    /** Le facce del cubo (URFDLB) che colorano le facce del modello. */
    faces: string;
  } = $props();

  const GRAY = "#5b6070";
  const palette = $derived((app.settings.puzzle_colors ?? {}) as Record<string, string>);
  const body = $derived(palette.puzzle_body ?? "#111111");
  const color = (c: string) => (c === "g" ? GRAY : (palette[`cube_${faces[Number(c)]}`] ?? "#888888"));

  type Rect = { x: number; y: number; w: number; h: number; r: number; fill: string };

  const top = $derived.by(() => {
    const n = size;
    const unit = 100 / (n + 0.9 + 0.8 * (rings - 1));
    const strip = unit * 0.32;
    const o = (100 - unit * n) / 2;
    const gap = unit * 0.07;
    const rects: Rect[] = [{ x: o - gap, y: o - gap, w: unit * n + 2 * gap, h: unit * n + 2 * gap, r: gap * 2, fill: body }];
    for (let r = 0; r < n; r++) {
      for (let c = 0; c < n; c++) {
        rects.push({ x: o + c * unit + gap, y: o + r * unit + gap, w: unit - 2 * gap, h: unit - 2 * gap, r: gap * 1.5, fill: color(cells[r * n + c]) });
      }
    }
    let off = strip + gap * 2;
    for (let ring = 0; ring < rings; ring++) {
      const base = n * n + ring * 4 * n;
      for (let k = 0; k < n; k++) {
        const long = unit - 2 * gap;
        // dietro, destra (dal davanti), davanti, sinistra
        rects.push({ x: o + k * unit + gap, y: o - off, w: long, h: strip, r: gap, fill: color(cells[base + k]) });
        rects.push({ x: o + n * unit + off - strip, y: o + (n - 1 - k) * unit + gap, w: strip, h: long, r: gap, fill: color(cells[base + n + k]) });
        rects.push({ x: o + k * unit + gap, y: o + n * unit + off - strip, w: long, h: strip, r: gap, fill: color(cells[base + 2 * n + k]) });
        rects.push({ x: o - off, y: o + k * unit + gap, w: strip, h: long, r: gap, fill: color(cells[base + 3 * n + k]) });
      }
      off += strip + gap;
    }
    return rects;
  });

  const slot = $derived.by(() => {
    const u = 20;
    const ox = (100 - 4.5 * u) / 2;
    const oy = (100 - 4.5 * u) / 2 + 1.5 * u;
    // x verso destra, d verso il fondo, y verso il basso
    const pt = (x: number, d: number, y: number): [number, number] => [ox + x * u + d * 0.5 * u, oy - d * 0.5 * u + y * u];
    const text = (points: [number, number][]) => points.map((p) => p.join(",")).join(" ");
    const shrink = (points: [number, number][]) => {
      const cx = points.reduce((s, p) => s + p[0], 0) / 4;
      const cy = points.reduce((s, p) => s + p[1], 0) / 4;
      return points.map(([x, y]) => [x + (cx - x) * 0.14, y + (cy - y) * 0.14] as [number, number]);
    };
    const outlines = [
      [pt(0, 0, 0), pt(3, 0, 0), pt(3, 3, 0), pt(0, 3, 0)],
      [pt(0, 0, 0), pt(3, 0, 0), pt(3, 0, 3), pt(0, 0, 3)],
      [pt(3, 0, 0), pt(3, 3, 0), pt(3, 3, 3), pt(3, 0, 3)],
    ].map(text);
    const quads: { points: string; fill: string }[] = [];
    for (let r = 0; r < 3; r++) {
      for (let c = 0; c < 3; c++) {
        const i = r * 3 + c;
        quads.push({ points: text(shrink([pt(c, 3 - r, 0), pt(c + 1, 3 - r, 0), pt(c + 1, 2 - r, 0), pt(c, 2 - r, 0)])), fill: color(cells[i]) });
        quads.push({ points: text(shrink([pt(c, 0, r), pt(c + 1, 0, r), pt(c + 1, 0, r + 1), pt(c, 0, r + 1)])), fill: color(cells[9 + i]) });
        quads.push({ points: text(shrink([pt(3, c, r), pt(3, c + 1, r), pt(3, c + 1, r + 1), pt(3, c, r + 1)])), fill: color(cells[18 + i]) });
      }
    }
    return { outlines, quads, stroke: u * 0.12 };
  });
</script>

<svg viewBox="0 0 100 100" aria-hidden="true">
  {#if !cells}
    <!-- caso sconosciuto: niente disegno -->
  {:else if view === "slot"}
    {#each slot.outlines as points, i (i)}
      <polygon {points} fill={body} stroke={body} stroke-width={slot.stroke} stroke-linejoin="round" />
    {/each}
    {#each slot.quads as quad, i (i)}
      <polygon points={quad.points} fill={quad.fill} />
    {/each}
  {:else}
    {#each top as rect, i (i)}
      <rect x={rect.x} y={rect.y} width={rect.w} height={rect.h} rx={rect.r} fill={rect.fill} />
    {/each}
  {/if}
</svg>

<style>
  svg {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
