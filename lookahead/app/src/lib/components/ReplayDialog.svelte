<script lang="ts">
  // Riproduzione di una ricostruzione: il puzzle dopo lo scramble e poi mossa per mossa.
  // Barra o clic su Riproduci: avanti da solo; frecce ← →: una mossa alla volta.
  import { app } from "$lib/app.svelte";
  import type { Preview } from "$lib/puzzle";
  import PuzzlePreview from "./PuzzlePreview.svelte";

  let { puzzle, frames, moves }: { puzzle: string; frames: Preview[]; moves: string[] } = $props();

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  let step = $state(0);
  let playing = $state(false);
  let speed = $state(3);
  const last = $derived(frames.length - 1);

  $effect(() => {
    if (!playing) return;
    const timer = window.setInterval(() => {
      if (step >= last) playing = false;
      else step += 1;
    }, 1000 / speed);
    return () => clearInterval(timer);
  });

  function toggle() {
    if (!playing && step >= last) step = 0;
    playing = !playing;
  }

  function go(to: number) {
    playing = false;
    step = Math.min(last, Math.max(0, to));
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowRight") go(step + 1);
    else if (e.key === "ArrowLeft") go(step - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(last);
    else if (e.code === "Space") toggle();
    else return;
    e.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} onclose={() => (app.replay = null)} onkeydown={onKey}>
  <header>
    <h2>{app.t("replay")}</h2>
    <span class="muted num">{step} / {last}</span>
    <span class="grow"></span>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("close")}</button>
  </header>
  <div class="view">
    <PuzzlePreview {puzzle} scramble="" frame={frames[step]} />
  </div>
  <div class="moves num">
    {#each moves as move, i (i)}
      <button class="move" class:done={i < step} class:now={i === step - 1} onclick={() => go(i + 1)}>{move}</button>
    {/each}
  </div>
  <footer>
    <button onclick={() => go(0)} aria-label={app.t("replayStart")}>⏮</button>
    <button onclick={() => go(step - 1)} aria-label={app.t("previous")}>‹</button>
    <button class="primary play" onclick={toggle}>{app.t(playing ? "replayPause" : "replayPlay")}</button>
    <button onclick={() => go(step + 1)} aria-label={app.t("next")}>›</button>
    <input type="range" min="0" max={last} value={step} oninput={(e) => go(Number(e.currentTarget.value))} aria-label={app.t("replay")} />
    <label class="muted">
      {app.t("replaySpeed")}
      <select bind:value={speed}>
        {#each [1, 2, 3, 5, 8, 12] as tps (tps)}<option value={tps}>{tps}/s</option>{/each}
      </select>
    </label>
  </footer>
</dialog>

<style>
  dialog {
    width: min(720px, calc(100vw - 48px));
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header,
  footer {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 16px 12px 20px;
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  .grow {
    flex: 1;
  }

  .view {
    height: min(360px, 42vh);
    padding: 0 20px;
  }

  .moves {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    max-height: 110px;
    overflow-y: auto;
    padding: 8px 20px;
    font-family: var(--font-mono);
  }

  .move {
    padding: 2px 6px;
    border-color: transparent;
    background: transparent;
    color: var(--faint);
    font-size: 13px;
  }

  .move.done {
    color: var(--text);
  }

  .move.now {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  footer input {
    flex: 1;
    min-width: 0;
  }

  .play {
    min-width: 96px;
  }

  label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    white-space: nowrap;
  }
</style>
