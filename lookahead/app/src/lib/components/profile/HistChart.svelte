<script lang="ts">
  // Distribuzione dei tempi di uno o più gruppi sulle stesse classi, in percentuale delle solve
  // di ogni gruppo (periodo e solito, un anno accanto all'altro, periodo A e periodo B). Classi,
  // percentuali e testi arrivano dal core.
  //
  // Le barre sono elementi della pagina (qualche decina di classi per pochi gruppi): il mouse
  // sposta solo la colonna accesa e il riquadro.
  import { app } from "$lib/app.svelte";
  import type { ProfileHist } from "$lib/api";
  import { PERCENT_STEPS, countText, cssColor, niceTicks } from "./axis";
  import Tip, { type TipData } from "./Tip.svelte";

  let { hist, label }: { hist: ProfileHist; label: string } = $props();

  let width = $state(0);
  let plot = $state<HTMLDivElement>();
  let hover = $state<{ index: number; y: number } | null>(null);

  const classes = $derived(hist.bins.length);
  const empty = $derived(!hist.groups.some((g) => g.n > 0));
  const top = $derived(Math.max(1, ...hist.groups.flatMap((g) => g.shares)) * 1.1);
  const ticks = $derived(niceTicks(0, top, 4, [...PERCENT_STEPS, 100]).ticks);
  // un'etichetta ogni tante classi, quante ce ne stanno
  const every = $derived(Math.max(1, Math.ceil(hist.ticks.length / Math.max(2, Math.floor(width / 56)))));

  const tip = $derived.by<(TipData & { left: number }) | null>(() => {
    if (!hover || !classes) return null;
    const k = hover.index;
    const slot = width / classes;
    return {
      x: slot * (k + 0.5),
      y: hover.y,
      title: hist.bins[k],
      rows: hist.groups.map((g) => ({ color: cssColor(g.color), label: g.label, value: `${g.texts[k]}  ·  ${countText(g.counts[k], app.lang)}` })),
      notes: [],
      left: slot * k,
    };
  });

  function onMove(e: PointerEvent) {
    if (!plot || !classes) return;
    const box = plot.getBoundingClientRect();
    const index = Math.floor(((e.clientX - box.left) / box.width) * classes);
    const y = e.clientY - box.top;
    if (index < 0 || index >= classes) hover = null;
    else if (!hover || hover.index !== index || Math.abs(hover.y - y) > 12) hover = { index, y: Math.min(y, box.height - 60) };
  }
</script>

<div class="hist">
  {#if empty}
    <p class="none">{app.t("profileNoData")}</p>
  {:else}
    {#if hist.groups.length > 1 || hist.markers.length}
      <div class="legend num">
        {#each hist.groups as group (group.label)}
          <span><i style:background={cssColor(group.color)}></i>{group.label}<small>{countText(group.n, app.lang)}</small></span>
        {/each}
        {#each hist.markers as marker (marker.label)}
          <span><i class="rule"></i>{marker.label}<b>{marker.text}</b></span>
        {/each}
      </div>
    {/if}
    <div class="body">
      <div class="yaxis num">
        {#each ticks as tick (tick)}<span style:bottom="{(tick / top) * 100}%">{countText(tick, app.lang)}%</span>{/each}
      </div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="plot" bind:this={plot} bind:clientWidth={width} role="img" aria-label={label} onpointermove={onMove} onpointerleave={() => (hover = null)}>
        {#each ticks as tick (tick)}<i class="grid" style:bottom="{(tick / top) * 100}%"></i>{/each}
        <div class="bins" style:--classes={classes}>
          {#each hist.bins as bin, k (bin)}
            <div class="bin">
              {#each hist.groups as group (group.label)}
                <i style:height="{(group.shares[k] / top) * 100}%" style:background={cssColor(group.color)}></i>
              {/each}
            </div>
          {/each}
        </div>
        {#each hist.markers as marker (marker.label)}<i class="marker" style:left="{marker.at * 100}%"></i>{/each}
        {#if tip}<i class="column" style:translate="{tip.left}px 0" style:width="{width / classes}px"></i>{/if}
        <Tip {tip} {width} />
      </div>
      <span></span>
      <div class="xaxis num">
        {#each hist.ticks as tick, i (i)}
          {#if i % every === 0}<span style:left="{(i / classes) * 100}%">{tick}</span>{/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .hist {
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

  .legend i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }

  .legend i.rule {
    width: 0;
    height: 12px;
    border-left: 2px dashed var(--text);
    border-radius: 0;
  }

  .legend small {
    color: var(--faint);
    font-size: var(--fs-xs);
  }

  .legend b {
    color: var(--text);
    font-weight: 600;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) 20px;
    column-gap: var(--s-2);
    padding-top: var(--s-2);
  }

  .yaxis,
  .xaxis {
    position: relative;
    color: var(--muted);
    font-size: var(--fs-xs);
  }

  .yaxis {
    min-width: 30px;
  }

  .yaxis span {
    position: absolute;
    right: 0;
    translate: 0 50%;
    line-height: 1;
  }

  .xaxis span {
    position: absolute;
    top: 5px;
    translate: -50% 0;
    line-height: 1;
    white-space: nowrap;
  }

  .plot {
    position: relative;
    border-bottom: 1px solid var(--line);
  }

  .grid {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: color-mix(in srgb, var(--line) 60%, transparent);
  }

  .bins {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: repeat(var(--classes), minmax(0, 1fr));
  }

  .bin {
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: 1px;
    min-width: 0;
    padding-inline: 12%;
  }

  .bin i {
    flex: 1 1 0;
    min-width: 0;
    max-width: 18px;
    border-radius: 2px 2px 0 0;
    opacity: 0.9;
  }

  .marker {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 0;
    border-left: 2px dashed var(--text);
    opacity: 0.75;
    pointer-events: none;
  }

  .column {
    position: absolute;
    top: 0;
    bottom: 0;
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
