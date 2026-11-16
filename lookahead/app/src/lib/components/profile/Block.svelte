<script lang="ts">
  // Un pezzo di una pagina del Profilo: titolo (testo normale, niente maiuscoletto), eventuali
  // controlli a destra e il contenuto. Niente bordo: i pezzi si separano con lo spazio.
  import type { Snippet } from "svelte";

  let {
    title,
    plot = 0,
    children,
    extra,
  }: {
    title: string;
    /** Altezza fissa del contenuto, in pixel: per i grafici, che riempiono lo spazio che trovano. */
    plot?: number;
    children: Snippet;
    /** Controlli a destra del titolo. */
    extra?: Snippet;
  } = $props();
</script>

<section>
  <header>
    <h3>{title}</h3>
    {@render extra?.()}
  </header>
  {#if plot}
    <div class="plot" style:height="{plot}px">{@render children()}</div>
  {:else}
    {@render children()}
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    min-width: 0;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--s-2) var(--s-4);
    min-height: 26px;
  }

  h3 {
    font-size: var(--fs-md);
    font-weight: 600;
  }

  .plot {
    display: flex;
    min-height: 0;
  }
</style>
