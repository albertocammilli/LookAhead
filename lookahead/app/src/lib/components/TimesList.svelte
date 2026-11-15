<script lang="ts">
  // Lista dei tempi: a schermo esistono solo le righe visibili, anche con 100.000 solve.
  // La più recente sta in alto.
  import type { Row } from "$lib/api";

  let {
    rows,
    selected,
    timeLabel,
    onselect,
  }: {
    rows: Row[];
    selected: string | null;
    /** Intestazione della colonna dei tempi, nella lingua dell'interfaccia. */
    timeLabel: string;
    onselect: (id: string) => void;
  } = $props();

  const ROW = 30;
  const EXTRA = 6;

  let viewport = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let height = $state(400);

  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - EXTRA));
  const last = $derived(Math.min(rows.length, Math.ceil((scrollTop + height) / ROW) + EXTRA));
  // posizione a schermo k (0 = in alto) → solve numero rows.length - k
  const visible = $derived(
    Array.from({ length: Math.max(0, last - first) }, (_, i) => {
      const k = first + i;
      const index = rows.length - 1 - k;
      return { k, index, row: rows[index] };
    }),
  );

  $effect(() => {
    if (!viewport) return;
    const observer = new ResizeObserver(() => (height = viewport!.clientHeight));
    observer.observe(viewport);
    return () => observer.disconnect();
  });

  // una solve nuova riporta la lista in cima
  let count = 0;
  $effect(() => {
    if (rows.length > count && viewport) viewport.scrollTop = 0;
    count = rows.length;
  });
</script>

<div class="head num">
  <span class="n">#</span>
  <span class="t">{timeLabel}</span>
  <span>ao5</span>
  <span>ao12</span>
</div>
<div class="viewport" bind:this={viewport} onscroll={() => (scrollTop = viewport!.scrollTop)}>
  <div class="space" style:height="{rows.length * ROW}px">
    {#each visible as item (item.row.id)}
      <button
        class="row num"
        class:selected={item.row.id === selected}
        class:dnf={item.row.pen === -1}
        style:transform="translateY({item.k * ROW}px)"
        onclick={() => onselect(item.row.id)}
        tabindex="-1"
      >
        <span class="n">{item.index + 1}</span>
        <span class="t" class:pb={item.row.pb}>{item.row.time}</span>
        <span>{item.row.ao5}</span>
        <span>{item.row.ao12}</span>
        {#if item.row.comment}<span class="dot" title={item.row.comment}></span>{/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .head,
  .row {
    display: grid;
    grid-template-columns: 52px 1fr 1fr 1fr;
    align-items: center;
    padding: 0 12px;
    text-align: right;
  }

  .head {
    height: 28px;
    color: var(--faint);
    font-size: 12px;
    border-bottom: 1px solid var(--line);
  }

  .viewport {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
  }

  .space {
    position: relative;
  }

  .row {
    position: absolute;
    inset: 0 0 auto 0;
    height: 30px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    /* niente transizioni: scorrere la lista deve essere immediato */
    transition: none;
  }

  .row:hover {
    background: var(--surface-2);
  }

  .row:active {
    transform: none;
  }

  .row.selected {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .n {
    text-align: left;
    color: var(--faint);
  }

  .t {
    color: var(--text);
    font-weight: 600;
  }

  .t.pb {
    color: var(--pb);
  }

  .dnf .t {
    color: var(--danger);
  }

  .dot {
    position: absolute;
    right: 4px;
    top: 12px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--accent);
  }
</style>
