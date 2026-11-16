<script lang="ts">
  // Lista dei tempi: a schermo esistono solo le righe visibili, anche con 100.000 solve.
  // Con una ricerca attiva si vedono solo le solve trovate; il numero resta quello vero.
  import type { Ranks, Row } from "$lib/api";

  let {
    rows,
    visible = null,
    ranks,
    selected,
    newestFirst = true,
    highlight = true,
    caseLabel = "",
    timeLabel,
    averageHint,
    onselect,
    onaverage,
  }: {
    rows: Row[];
    /** Posizioni delle solve da mostrare (in ordine); `null` = tutte. */
    visible?: number[] | null;
    ranks: Ranks;
    selected: string | null;
    newestFirst?: boolean;
    /** Colora i record progressivi. */
    highlight?: boolean;
    /** Con un testo: al posto delle medie la colonna del caso (Algorithm trainer). */
    caseLabel?: string;
    /** Intestazione della colonna dei tempi, nella lingua dell'interfaccia. */
    timeLabel: string;
    /** Suggerimento sulle celle delle medie. */
    averageHint: string;
    onselect: (id: string) => void;
    onaverage: (kind: string, index: number) => void;
  } = $props();

  const ROW = 30;
  const EXTRA = 6;

  let viewport = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let height = $state(400);

  const count = $derived(visible ? visible.length : rows.length);
  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - EXTRA));
  const last = $derived(Math.min(count, Math.ceil((scrollTop + height) / ROW) + EXTRA));
  // posizione a schermo k (0 = in alto) → posizione della solve nella sessione
  const shown = $derived(
    Array.from({ length: Math.max(0, last - first) }, (_, i) => {
      const k = first + i;
      const at = newestFirst ? count - 1 - k : k;
      const index = visible ? visible[at] : at;
      return { k, index, row: rows[index] };
    }).filter((item) => item.row),
  );

  const rankMaps = $derived({
    single: new Map(ranks.single),
    ao5: new Map(ranks.ao5),
    ao12: new Map(ranks.ao12),
  });
  const label = (rank: number | undefined) => (!rank ? "" : rank === 1 ? "PB" : `PB${rank}`);

  $effect(() => {
    if (!viewport) return;
    const observer = new ResizeObserver(() => (height = viewport!.clientHeight));
    observer.observe(viewport);
    return () => observer.disconnect();
  });

  // una solve nuova riporta la lista dove sta l'ultima solve
  let seen = 0;
  $effect(() => {
    if (rows.length > seen && viewport) viewport.scrollTop = newestFirst ? 0 : viewport.scrollHeight;
    seen = rows.length;
  });

  function average(e: MouseEvent, kind: string, index: number, value: string) {
    if (!value) return;
    e.stopPropagation();
    onaverage(kind, index);
  }
</script>

<div class="head num">
  <span class="n">#</span>
  <span>{timeLabel}</span>
  {#if caseLabel}
    <span class="wide">{caseLabel}</span>
  {:else}
    <span>ao5</span>
    <span>ao12</span>
  {/if}
</div>
<div class="viewport" bind:this={viewport} onscroll={() => (scrollTop = viewport!.scrollTop)}>
  <div class="space" style:height="{count * ROW}px">
    {#each shown as item (item.row.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="row num"
        class:selected={item.row.id === selected}
        class:dnf={item.row.pen === -1}
        style:transform="translateY({item.k * ROW}px)"
        onclick={() => onselect(item.row.id)}
      >
        <span class="n">{item.index + 1}</span>
        <span class="t" class:pb={highlight && item.row.pb}>
          {item.row.time}{#if item.row.comment || item.row.recon}<i class="note" title={item.row.comment}>*</i>{/if}
          {#if rankMaps.single.get(item.index)}<b class="rank">{label(rankMaps.single.get(item.index))}</b>{/if}
        </span>
        {#if caseLabel}
          <span class="wide case">{item.row.case_label}</span>
        {:else}
        <span class="a" class:pb={highlight && item.row.pb5} class:link={item.row.ao5} title={item.row.ao5 ? averageHint : undefined} onclick={(e) => average(e, "ao5", item.index, item.row.ao5)}>
          {item.row.ao5}
          {#if rankMaps.ao5.get(item.index)}<b class="rank">{label(rankMaps.ao5.get(item.index))}</b>{/if}
        </span>
        <span class="a" class:pb={highlight && item.row.pb12} class:link={item.row.ao12} title={item.row.ao12 ? averageHint : undefined} onclick={(e) => average(e, "ao12", item.index, item.row.ao12)}>
          {item.row.ao12}
          {#if rankMaps.ao12.get(item.index)}<b class="rank">{label(rankMaps.ao12.get(item.index))}</b>{/if}
        </span>
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .head,
  .row {
    display: grid;
    /* minmax(0, …): ogni riga è una griglia a sé, e senza lo zero le colonne cambierebbero
       larghezza da una riga all'altra secondo il contenuto */
    grid-template-columns: 40px minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 1fr);
    align-items: center;
    padding: 0 14px 0 16px;
    text-align: right;
  }

  .head {
    height: 26px;
    color: var(--faint);
    font-size: var(--fs-sm);
    border-bottom: 1px solid var(--line);
  }

  .viewport {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .space {
    position: relative;
  }

  .row {
    position: absolute;
    inset: 0 0 auto 0;
    height: 30px;
    color: var(--muted);
    cursor: pointer;
    white-space: nowrap;
  }

  /* niente transizioni: scorrere la lista deve essere immediato */
  .row:hover {
    background: var(--hover);
  }

  .row.selected {
    background: var(--selection);
  }

  .n {
    text-align: left;
    color: var(--faint);
  }

  .t {
    color: var(--text);
    font-weight: 600;
  }

  .pb {
    color: var(--pb);
  }

  .dnf .t {
    color: var(--danger);
  }

  .wide {
    grid-column: span 2;
  }

  .case {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .link:hover {
    text-decoration: underline;
  }

  /* l'etichetta del record sta in uno spazio suo a destra del numero: i numeri restano
     incolonnati e due etichette vicine non si toccano nemmeno con la colonna stretta */
  .head span:not(:first-child),
  .t,
  .a {
    position: relative;
    padding-right: 18px;
  }

  .rank {
    position: absolute;
    top: -3px;
    right: 0;
    width: 17px;
    font-size: 9px;
    font-weight: 700;
    color: var(--pb);
    text-align: left;
    line-height: 1;
  }

  .note {
    margin-left: 1px;
    color: var(--muted);
    font-style: normal;
  }
</style>
