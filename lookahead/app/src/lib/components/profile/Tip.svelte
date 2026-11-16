<script lang="ts" module>
  /** Una riga del riquadro: pallino del colore (se c'è), etichetta e valore. */
  export type TipRow = { color?: string; label: string; value: string };
  export type TipData = { x: number; y: number; title: string; rows: TipRow[]; notes: string[] };
</script>

<script lang="ts">
  // Il riquadro sotto il mouse dei grafici del Profilo: un elemento della pagina spostato con
  // `translate` sopra il disegno, così il mouse non ridisegna mai il grafico. Sta a destra del
  // punto, o a sinistra quando il punto è nella metà destra (`width` = larghezza del grafico).
  let { tip, width }: { tip: TipData | null; width: number } = $props();
</script>

{#if tip}
  <div class="tip num" class:flip={tip.x > width * 0.58} style:translate="{Math.round(tip.x)}px {Math.round(tip.y)}px">
    <div class="box">
      {#if tip.title}<span class="title">{tip.title}</span>{/if}
      {#each tip.rows as row, r (r)}
        <span class="row">{#if row.color}<i style:background={row.color}></i>{/if}{row.label}<b>{row.value}</b></span>
      {/each}
      {#each tip.notes as note, n (n)}<span class="note">{note}</span>{/each}
    </div>
  </div>
{/if}

<style>
  .tip {
    position: absolute;
    top: 0;
    left: 0;
    width: 0;
    height: 0;
    pointer-events: none;
    z-index: 2;
  }

  .box {
    position: absolute;
    top: 10px;
    left: 14px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    max-width: 280px;
    padding: 7px 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-small);
    background: var(--surface-solid);
    color: var(--text);
    font-size: var(--fs-sm);
    box-shadow: var(--shadow-pop);
  }

  .tip.flip .box {
    left: auto;
    right: 14px;
  }

  .title {
    font-weight: 600;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--muted);
  }

  .row i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }

  .row b {
    margin-left: auto;
    padding-left: var(--s-4);
    color: var(--text);
    font-weight: 600;
  }

  .note {
    color: var(--muted);
  }
</style>
