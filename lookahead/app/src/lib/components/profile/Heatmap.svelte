<script lang="ts">
  // Calendario dell'attività: una colonna per settimana (lunedì in alto), una casella per
  // giorno, più scura dove ci sono più solve (i livelli li decide il core). Qualche centinaio di
  // elementi della pagina: il passaggio del mouse accende il bordo con il solo CSS e sposta il
  // riquadro, un clic apre il riepilogo di quel giorno.
  import { app } from "$lib/app.svelte";
  import type { ProfileHeatCell } from "$lib/api";
  import { countText } from "./axis";
  import Tip, { type TipData } from "./Tip.svelte";

  let {
    cells,
    weeks,
    months,
    weekdays,
    label,
    onpick,
  }: {
    cells: ProfileHeatCell[];
    weeks: number;
    /** Etichette dei mesi: colonna e nome. */
    months: [number, string][];
    /** I nomi brevi dei giorni, da lunedì. */
    weekdays: string[];
    label: string;
    /** Clic su un giorno (`AAAA-MM-GG`). */
    onpick?: (date: string) => void;
  } = $props();

  let grid = $state<HTMLDivElement>();
  let width = $state(0);
  let hover = $state<{ index: number; x: number; y: number } | null>(null);

  const tip = $derived.by<TipData | null>(() => {
    if (!hover) return null;
    const cell = cells[hover.index];
    if (!cell || cell.outside) return null;
    return {
      x: hover.x,
      y: hover.y,
      title: cell.title,
      rows: [{ label: app.t("solvesTitle").toLowerCase(), value: countText(cell.count, app.lang) }, ...cell.detail.map(([name, count]) => ({ label: name, value: count }))],
      notes: [],
    };
  });

  const indexOf = (target: EventTarget | null) => {
    const index = target instanceof HTMLElement ? target.dataset.i : undefined;
    return index === undefined ? -1 : Number(index);
  };

  function onOver(e: PointerEvent) {
    const index = indexOf(e.target);
    if (index < 0 || !grid) {
      hover = null;
      return;
    }
    if (hover?.index === index) return;
    const [box, cell] = [grid.getBoundingClientRect(), (e.target as HTMLElement).getBoundingClientRect()];
    hover = { index, x: cell.left + cell.width / 2 - box.left, y: cell.top + cell.height / 2 - box.top };
  }

  function onClick(e: MouseEvent) {
    const cell = cells[indexOf(e.target)];
    if (cell && !cell.outside && !cell.future) onpick?.(cell.date);
  }
</script>

<div class="heat" style:--weeks={weeks}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div class="grid" bind:this={grid} bind:clientWidth={width} role="img" aria-label={label} onpointerover={onOver} onpointerleave={() => (hover = null)} onclick={onClick}>
    {#each months as [column, name] (column)}<span class="month" style:grid-column={column + 2}>{name}</span>{/each}
    {#each [0, 2, 4] as row (row)}<span class="day" style:grid-row={row + 2}>{weekdays[row]}</span>{/each}
    {#each cells as cell, i (cell.date)}
      {#if !cell.outside}
        <i class="l{cell.level}" class:future={cell.future} class:pick={!!onpick && !cell.future} data-i={i} style:grid-column={Math.floor(i / 7) + 2} style:grid-row={(i % 7) + 2}></i>
      {/if}
    {/each}
    <Tip {tip} {width} />
  </div>
  <div class="legend">
    <span>{app.t("profileLess")}</span>
    {#each [0, 1, 2, 3, 4] as level (level)}<i class="l{level}"></i>{/each}
    <span>{app.t("profileMore")}</span>
  </div>
</div>

<style>
  .heat {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    /* le caselle non superano i 26 pixel: oltre, il calendario resta a sinistra */
    max-width: calc(var(--weeks) * 26px + 40px);
  }

  .grid {
    position: relative;
    display: grid;
    grid-template-columns: auto repeat(var(--weeks), minmax(0, 1fr));
    grid-template-rows: 18px repeat(7, auto);
    gap: 3px;
    color: var(--muted);
    font-size: var(--fs-xs);
  }

  .month {
    grid-row: 1;
    white-space: nowrap;
    line-height: 1.2;
    /* il nome sporge sulle colonne dopo senza allargare la sua */
    width: 0;
  }

  .day {
    grid-column: 1;
    align-self: center;
    padding-right: var(--s-1);
    line-height: 1;
  }

  i {
    aspect-ratio: 1;
    border-radius: 18%;
    background: color-mix(in srgb, var(--text) 6%, transparent);
  }

  i.pick {
    cursor: pointer;
  }

  i.future {
    opacity: 0.45;
  }

  /* quattro livelli dello stesso colore: più solve, più pieno */
  i.l1 {
    background: color-mix(in srgb, var(--accent) 30%, transparent);
  }

  i.l2 {
    background: color-mix(in srgb, var(--accent) 52%, transparent);
  }

  i.l3 {
    background: color-mix(in srgb, var(--accent) 76%, transparent);
  }

  i.l4 {
    background: var(--accent);
  }

  @media (hover: hover) and (pointer: fine) {
    .grid i:hover {
      outline: 1.5px solid var(--text);
      outline-offset: 1px;
    }
  }

  .legend {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 3px;
    color: var(--faint);
    font-size: var(--fs-xs);
  }

  .legend i {
    width: 11px;
  }

  .legend span:first-child {
    margin-right: 3px;
  }

  .legend span:last-child {
    margin-left: 3px;
  }
</style>
