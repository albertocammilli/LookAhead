<script lang="ts" module>
  /** Un numero in evidenza: didascalia, valore, confronto (verde o rosso) e una riga sotto. */
  export type TileItem = { key: string; label: string; value: string; delta?: string; good?: boolean | null; sub?: string; pb?: boolean; title?: string };
</script>

<script lang="ts">
  // I numeri in testa a una pagina del Profilo: etichetta piccola attenuata, valore grande,
  // niente riquadri. Con `onpick` ogni numero è un pulsante e quello scelto resta acceso (i
  // record: si sceglie di quale vedere lo storico).
  let {
    tiles,
    min = 150,
    selected,
    onpick,
  }: {
    tiles: TileItem[];
    /** Larghezza minima di una colonna, in pixel. */
    min?: number;
    selected?: string;
    onpick?: (key: string) => void;
  } = $props();
</script>

{#snippet body(tile: TileItem)}
  <span class="label">{tile.label}</span>
  <strong class:pb={tile.pb}>{tile.value}</strong>
  {#if tile.delta}<span class="delta" class:good={tile.good === true} class:bad={tile.good === false}>{tile.delta}</span>{/if}
  {#if tile.sub}<small>{tile.sub}</small>{/if}
{/snippet}

<div class="tiles num" class:pick={!!onpick} style:--min="{min}px">
  {#each tiles as tile (tile.key)}
    {#if onpick}
      <button type="button" class="tile" class:on={tile.key === selected} aria-pressed={tile.key === selected} title={tile.title} onclick={() => onpick(tile.key)}>{@render body(tile)}</button>
    {:else}
      <div class="tile">{@render body(tile)}</div>
    {/if}
  {/each}
</div>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(var(--min), 1fr));
    gap: var(--s-4) var(--s-5);
  }

  .tiles.pick {
    gap: var(--s-2);
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 1px;
    min-width: 0;
    text-align: left;
    white-space: normal;
  }

  button.tile {
    padding: var(--s-3);
    border-color: transparent;
    background: transparent;
    color: inherit;
    font-size: inherit;
  }

  button.tile.on {
    border-color: var(--line-strong);
    background: var(--selection);
  }

  @media (hover: hover) and (pointer: fine) {
    button.tile:hover:not(.on) {
      background: var(--hover);
    }
  }

  .label {
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  strong {
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.25;
  }

  strong.pb {
    color: var(--pb);
  }

  .delta {
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .delta.good {
    color: var(--ok);
  }

  .delta.bad {
    color: var(--danger);
  }

  small {
    color: var(--faint);
    font-size: var(--fs-xs);
    line-height: 1.35;
  }
</style>
