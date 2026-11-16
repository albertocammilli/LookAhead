<script lang="ts">
  // Anteprima del puzzle dopo lo scramble: net 2D (SVG) o vista 3D che si trascina (canvas).
  // Il Clock è sempre piano. La vista 3D gira piano su se stessa finché non la si tocca.
  import { untrack } from "svelte";
  import { app } from "$lib/app.svelte";
  import {
    draw3d,
    drawSq1,
    faceColors,
    faceFrames,
    facingTarget,
    rotAxis,
    turnBetween,
    fillColor,
    loadModel,
    loadPreview,
    mul,
    orthonormal,
    rotX,
    rotY,
    shrink,
    solidOf,
    sq1TurnFrame,
    turnFrame,
    viewMatrix,
    type M3,
    type Model,
    type Preview,
    type Solid,
    type Turn,
  } from "$lib/puzzle";

  let {
    puzzle,
    scramble,
    faceLetters = "",
    frame = null,
    interactive = true,
    turn = null,
    fraction = 0,
    solid3d = false,
    spin = true,
  }: {
    /** Modello: `cube3`, `pyraminx`, `sq1`... */
    puzzle: string;
    scramble: string;
    /** Le facce del cubo (URFDLB) che colorano le facce del modello: l'orientamento
     *  dell'allenamento. Vuoto = i colori normali. */
    faceLetters?: string;
    /** Uno stato già pronto al posto di quello dello scramble (riproduzione). */
    frame?: Preview | null;
    /** Si può trascinare e gira da sola; falso per i disegni piccoli e fermi. */
    interactive?: boolean;
    /** Una mossa a metà giro (riproduzione): `frame` è lo stato prima della mossa, `fraction`
     *  quanta parte del giro è fatta (0 = niente, 1 = lo stato successivo). Solo in 3D. */
    turn?: Turn | null;
    fraction?: number;
    /** Sempre in 3D, anche con l'anteprima piana nelle impostazioni (il Clock resta piano). */
    solid3d?: boolean;
    /** Falso: non gira da sola anche se si può trascinare. */
    spin?: boolean;
  } = $props();

  const DRAG_DEG_PER_PX = 0.6;

  let model = $state<Model | null>(null);
  let loadedPreview = $state<Preview | null>(null);
  const preview = $derived(frame ?? loadedPreview);
  let loaded = $state("");
  let canvas = $state<HTMLCanvasElement>();
  let width = $state(0);
  let height = $state(0);

  const colors = $derived.by(() => {
    const base = faceColors(puzzle, app.settings);
    if (faceLetters.length !== base.faces.length) return base;
    return { faces: [...faceLetters].map((letter) => base.faces["URFDLB".indexOf(letter)] ?? "#888888"), body: base.body };
  });
  const flat = $derived(puzzle === "clock" || (!solid3d && app.settings.preview_mode === "2d"));
  const solid = $derived<Solid | null>(model ? solidOf(model) : null);

  // orientamento della vista 3D: una matrice, così il trascinamento non ha limiti né blocchi
  let rotation: M3 = viewMatrix(-35, 28);
  let drag: { x: number; y: number } | null = null;
  // fino a quando la vista non gira da sola (dopo un trascinamento o una freccia)
  let holdUntil = 0;
  let turnTimer = 0;
  // le facce con cui si allineano le frecce: quelle del modello, o del cubo per lo Square-1
  let frames = $state<ReturnType<typeof faceFrames>>([]);
  $effect(() => {
    const kind = puzzle === "sq1" ? "cube3" : puzzle;
    loadModel(kind).then((m) => (frames = m ? faceFrames(m) : []));
  });

  /** Porta davanti, dritta, la faccia successiva nella direzione della freccia. */
  function turnView(direction: string) {
    if (flat || !frames.length) return;
    const from = rotation;
    const target = facingTarget(frames, from, direction);
    if (!target) return;
    const { axis, deg } = turnBetween(from, target);
    const duration = Math.max(0, Number(app.settings.preview_arrow_ms ?? 350));
    const started = performance.now();
    holdUntil = started + duration + Number(app.settings.preview_arrow_pause ?? 3) * 1000;
    cancelAnimationFrame(turnTimer);
    const step = () => {
      const t = duration ? Math.min(1, (performance.now() - started) / duration) : 1;
      // parte veloce e rallenta fino a fermarsi; alla fine l'orientamento è esatto
      rotation = t >= 1 ? target : mul(rotAxis(axis, deg * Math.sin((t * Math.PI) / 2)), from);
      paint();
      if (t < 1) turnTimer = requestAnimationFrame(step);
    };
    step();
  }

  // solo le frecce premute da quando l'anteprima esiste
  let seenTick = app.arrow?.tick ?? 0;
  $effect(() => {
    const arrow = app.arrow;
    if (!arrow || arrow.tick === seenTick) return;
    seenTick = arrow.tick;
    if (interactive) turnView(arrow.direction);
  });

  $effect(() => {
    const [kind, text] = [puzzle, scramble];
    let stale = false;
    Promise.all([loadModel(kind), frame ? Promise.resolve(null) : loadPreview(kind, text)])
      .then(([m, p]) => {
        if (stale) return;
        if (loaded !== kind) {
          rotation = viewMatrix(...(m?.view ?? [-35, 28]));
          loaded = kind;
        }
        model = m;
        loadedPreview = p;
      })
      .catch(() => {});
    return () => {
      stale = true;
    };
  });

  function paint() {
    const ctx = canvas?.getContext("2d");
    if (!ctx || !canvas || !preview || !width || !height) return;
    const ratio = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    // una mossa a metà giro: lo strato ruotato, con i tagli e le calotte interne
    const turning = fraction > 0 ? turn : null;
    if (preview.type === "stickers" && model && solid && preview.colors.length === model.stickers.length) {
      const parts = turning?.type === "layer" && turning.sides.length === model.stickers.length ? turnFrame(model, turning, fraction, solid) : null;
      draw3d(ctx, width, height, model, solid, rotation, preview.colors, colors.faces, colors.body, parts);
    } else if (preview.type === "shapes" && preview.pieces.length) {
      const moved = turning?.type === "sq1" ? sq1TurnFrame(preview.pieces, turning, fraction) : null;
      drawSq1(ctx, width, height, moved?.pieces ?? preview.pieces, rotation, colors.faces, colors.body, moved?.slashing);
    }
  }

  // ridisegna quando cambiano stato, giro, colori, misure o modalità
  $effect(() => {
    void [preview, model, colors, width, height, flat, canvas, turn, fraction];
    if (!flat) paint();
  });

  // rotazione automatica attorno all'asse U-D: la faccia sopra resta in vista. Si ferma mentre
  // si trascina e, dopo, per qualche secondo; non gira affatto durante ispezione e solve.
  $effect(() => {
    const speed = Number(app.settings.preview_spin_speed ?? 6);
    if (flat || !interactive || !spin || !app.settings.preview_spin || app.busy) return;
    let last = performance.now();
    const timer = window.setInterval(() => {
      const now = performance.now();
      const elapsed = Math.min(100, now - last) / 1000;
      last = now;
      if (drag || now < holdUntil || document.hidden) return;
      rotation = orthonormal(mul(rotation, rotY(elapsed * speed)));
      paint();
    }, 33);
    return () => clearInterval(timer);
  });

  function onPointerDown(e: PointerEvent) {
    if (!interactive || e.button !== 0) return;
    drag = { x: e.clientX, y: e.clientY };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!drag) return;
    const [dx, dy] = [e.clientX - drag.x, e.clientY - drag.y];
    drag = { x: e.clientX, y: e.clientY };
    // trackball: il puzzle segue il mouse attorno agli assi dello schermo, comunque sia girato
    rotation = orthonormal(mul(mul(rotX(dy * DRAG_DEG_PER_PX), rotY(dx * DRAG_DEG_PER_PX)), rotation));
    holdUntil = performance.now() + 3000;
    paint();
  }

  function onPointerUp() {
    drag = null;
  }

  function resetView() {
    cancelAnimationFrame(turnTimer);
    rotation = viewMatrix(...(model?.view ?? [-35, 28]));
    holdUntil = 0;
    paint();
  }

  // dopo una solve la vista torna quella di partenza (`preview_reset_after_solve`)
  let solves = app.rows.length;
  $effect(() => {
    const now = app.rows.length;
    if (now > solves && interactive && app.settings.preview_reset_after_solve !== false) untrack(resetView);
    solves = now;
  });

  // net 2D: riquadro che contiene tutte le facce
  const box = $derived.by(() => {
    if (!model) return null;
    const points = model.faces2.flat();
    const xs = points.map((p) => p[0]);
    const ys = points.map((p) => p[1]);
    const [x0, y0] = [Math.min(...xs), Math.min(...ys)];
    const [w, h] = [Math.max(...xs) - x0, Math.max(...ys) - y0];
    const m = Math.max(w, h) * 0.02;
    return `${x0 - m} ${y0 - m} ${w + 2 * m} ${h + 2 * m}`;
  });
  const pyra = $derived(puzzle === "pyraminx");
  const pointsText = (points: [number, number][]) => points.map((p) => p.join(",")).join(" ");
</script>

<div class="preview" bind:clientWidth={width} bind:clientHeight={height}>
  {#if preview?.type === "shapes" && (flat || !preview.pieces.length)}
    <svg viewBox="0 0 {preview.width} {preview.height}" role="img" aria-label={app.t("preview")}>
      {#each preview.shapes as s, i (i)}
        {#if s.shape === "polygon"}
          <polygon
            points={pointsText(s.points)}
            fill={fillColor(s.fill, colors.faces, colors.body)}
            stroke={s.stroke ? colors.body : "none"}
            stroke-width="1.2"
            stroke-linejoin="round"
          />
        {:else}
          <circle cx={s.c[0]} cy={s.c[1]} r={s.r} fill={fillColor(s.fill, colors.faces, colors.body)} stroke={s.stroke ? "#000" : "none"} stroke-width="0.9" />
        {/if}
      {/each}
    </svg>
  {:else if flat && preview?.type === "stickers" && model && box && preview.colors.length === model.stickers.length}
    <svg viewBox={box} role="img" aria-label={app.t("preview")}>
      {#each model.faces2 as face, i (i)}
        <polygon points={pointsText(pyra ? shrink(face, -0.04) : face)} fill={colors.body} />
      {/each}
      {#each model.stickers as sticker, i (i)}
        <polygon points={pointsText(shrink(sticker.p2, pyra ? 0.16 : 0.13))} fill={colors.faces[preview.colors[i]] ?? "#888"} />
      {/each}
    </svg>
  {:else if !flat}
    <canvas
      bind:this={canvas}
      class:grab={interactive}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
      ondblclick={resetView}
      title={interactive ? app.t("previewHint") : undefined}
      aria-label={app.t("preview")}
    ></canvas>
  {/if}
</div>

<style>
  .preview {
    position: relative;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
  }

  svg,
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }

  canvas.grab {
    cursor: grab;
    touch-action: none;
  }

  canvas.grab:active {
    cursor: grabbing;
  }
</style>
