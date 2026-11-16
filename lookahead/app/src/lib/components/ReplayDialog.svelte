<script lang="ts">
  // Riproduzione di una ricostruzione: il puzzle dopo lo scramble e poi mossa per mossa, con lo
  // strato che gira (il calcolo del giro è in $lib/puzzle: turnFrame, sq1TurnFrame).
  // Barra o clic su Riproduci: avanti da solo; frecce ← →: una mossa alla volta (indietro gira al
  // contrario); clic su una mossa: si salta lì e gira solo quella.
  import { app } from "$lib/app.svelte";
  import { easeInOut, turnDuration, type Preview, type Turn } from "$lib/puzzle";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import PuzzlePreview from "./PuzzlePreview.svelte";
  import Select from "./Select.svelte";

  let {
    puzzle,
    frames,
    turns = [],
    moves,
  }: {
    puzzle: string;
    /** Gli stati: dopo lo scramble e dopo ogni mossa. */
    frames: Preview[];
    /** Il giro di ogni mossa (`turns[i]` porta da `frames[i]` a `frames[i + 1]`); dove manca
     *  si salta da uno stato al successivo. */
    turns?: (Turn | null)[];
    moves: string[];
  } = $props();

  const SPEEDS = [0.5, 1, 1.5, 2, 3, 5];

  /** Le mosse fatte: durante un giro è già la posizione di arrivo. */
  let step = $state(0);
  let playing = $state(false);
  let speed = $state(1);
  // quello che si vede: lo stato `base` con la sua mossa fatta per la frazione `fraction`
  let base = $state(0);
  let fraction = $state(0);
  const last = $derived(frames.length - 1);

  // il giro in corso (fotogrammi) o l'attesa tra due stati quando non si anima
  let raf = 0;
  let timer = 0;

  const clamp = (to: number) => Math.min(last, Math.max(0, Math.round(to)));
  const still = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  /** Ferma il giro in corso portandolo subito alla fine. */
  function settle() {
    cancelAnimationFrame(raf);
    clearTimeout(timer);
    raf = timer = 0;
    base = step;
    fraction = 0;
  }

  /** Una mossa avanti o indietro, girando lo strato; `then` quando il giro è finito. */
  function turnTo(to: number, then?: () => void) {
    settle();
    if (to === step || to < 0 || to > last) return;
    const forward = to > step;
    const index = forward ? step : to; // la mossa che gira
    const turn = turns[index] ?? null;
    const duration = turnDuration(turn, speed);
    step = to;
    if (!turn || still()) {
      // niente rotazione: si salta di stato (movimento ridotto, o puzzle senza giri)
      base = step;
      if (then) timer = window.setTimeout(then, duration);
      return;
    }
    base = index;
    fraction = forward ? 0 : 1;
    const started = performance.now();
    const tick = (now: number) => {
      const t = Math.max(0, Math.min(1, (now - started) / duration));
      if (t < 1) {
        fraction = forward ? easeInOut(t) : 1 - easeInOut(t);
        raf = requestAnimationFrame(tick);
        return;
      }
      settle();
      then?.();
    };
    raf = requestAnimationFrame(tick);
  }

  function playNext() {
    if (!playing) return;
    if (step >= last) playing = false;
    else turnTo(step + 1, playNext);
  }

  function toggle() {
    if (playing) {
      playing = false;
      settle();
      return;
    }
    if (step >= last) jump(0);
    playing = true;
    playNext();
  }

  /** Un passo (o più) con il giro dell'ultima mossa. */
  function go(to: number) {
    playing = false;
    turnTo(clamp(to));
  }

  /** Salta a una posizione senza girare niente. */
  function jump(to: number) {
    playing = false;
    step = clamp(to);
    settle();
  }

  /** Clic su una mossa: si salta a prima di quella mossa e la si vede girare. */
  function show(index: number) {
    jump(index);
    turnTo(clamp(index + 1));
  }

  function onKey(e: KeyboardEvent) {
    // con il menu della velocità aperto i tasti sono suoi
    if (app.menus > 0) return;
    if (e.key === "ArrowRight") go(step + 1);
    else if (e.key === "ArrowLeft") go(step - 1);
    else if (e.key === "Home") jump(0);
    else if (e.key === "End") jump(last);
    else if (e.code === "Space") toggle();
    else return;
    e.preventDefault();
  }

  $effect(() => {
    // per le prove (tools/guarda_app.mjs js "__replay.pose(3, 0.5)"): ferma la riproduzione con
    // la mossa `index` (da 0) fatta per la frazione `t`, così si può fotografare un giro a metà
    const hook = window as unknown as { __replay?: { pose: (index: number, t?: number) => void } };
    hook.__replay = {
      pose(index, t = 0.5) {
        jump(index);
        fraction = Math.max(0, Math.min(1, t));
      },
    };
    return () => {
      delete hook.__replay;
      cancelAnimationFrame(raf);
      clearTimeout(timer);
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<Dialog title={app.t("replay")} icon="play" width={760} onclose={() => (app.replay = null)}>
  {#snippet head()}
    <span class="count num">{step} / {last}</span>
  {/snippet}

  <div class="view">
    <PuzzlePreview {puzzle} scramble="" frame={frames[base]} turn={turns[base] ?? null} {fraction} solid3d spin={false} />
  </div>
  <div class="moves num">
    {#each moves as move, i (i)}
      <button class="move" class:done={i < step} class:now={i === step - 1} disabled={i >= last} onclick={() => show(i)}>{move}</button>
    {/each}
  </div>

  {#snippet footer()}
    <button class="icon-btn" onclick={() => jump(0)} aria-label={app.t("replayStart")} title={app.t("replayStart")}><Icon name="skip-back" size={16} /></button>
    <button class="icon-btn" onclick={() => go(step - 1)} aria-label={app.t("previous")} title={app.t("previous")}><Icon name="chevron-left" size={18} /></button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="primary play" autofocus onclick={toggle}><Icon name={playing ? "pause" : "play"} size={15} />{app.t(playing ? "replayPause" : "replayPlay")}</button>
    <button class="icon-btn" onclick={() => go(step + 1)} aria-label={app.t("next")} title={app.t("next")}><Icon name="chevron-right" size={18} /></button>
    <button class="icon-btn" onclick={() => jump(last)} aria-label={app.t("replayEnd")} title={app.t("replayEnd")}><Icon name="skip-forward" size={16} /></button>
    <input type="range" min="0" max={last} value={step} oninput={(e) => jump(Number(e.currentTarget.value))} aria-label={app.t("replay")} />
    <div class="speed">
      <span>{app.t("replaySpeed")}</span>
      <Select quiet value={String(speed)} label={app.t("replaySpeed")} options={SPEEDS.map((value) => ({ value: String(value), label: `${value}×` }))} onchange={(value) => (speed = Number(value))} />
    </div>
  {/snippet}
</Dialog>

<style>
  .count {
    color: var(--muted);
    font-size: var(--fs-md);
    white-space: nowrap;
  }

  .view {
    height: min(360px, 42vh);
  }

  .moves {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    max-height: 104px;
    margin: var(--s-3) calc(var(--s-1) * -1) 0;
    overflow-y: auto;
    font-family: var(--font-mono);
  }

  .move {
    min-width: 2em;
    padding: 2px 6px;
    border-color: transparent;
    border-radius: var(--radius-small);
    background: transparent;
    color: var(--faint);
    font-size: var(--fs-md);
    transition: none;
  }

  .move:disabled {
    opacity: 1;
  }

  @media (hover: hover) and (pointer: fine) {
    .move:hover:not(:disabled) {
      background: var(--hover);
    }
  }

  .move.done {
    color: var(--text);
  }

  .move.now,
  .move.now:hover:not(:disabled) {
    background: var(--selection);
    color: var(--text);
  }

  input[type="range"] {
    flex: 1;
    min-width: 0;
    margin: 0 var(--s-2);
  }

  /* la scritta cambia (Riproduci / Pausa) ma il pulsante resta largo uguale */
  .play {
    min-width: 7.5rem;
  }

  .speed {
    display: flex;
    align-items: center;
    color: var(--faint);
    font-size: var(--fs-sm);
    white-space: nowrap;
  }

  .speed :global(.select.quiet) {
    color: var(--text);
  }
</style>
