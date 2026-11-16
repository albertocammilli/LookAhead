<script lang="ts" module>
  /** Il colore di una cella: record, meglio, peggio, attenuata. */
  export type Tone = "pb" | "good" | "bad" | "muted";
  export type TableRow = { cells: string[]; tones?: Record<number, Tone> };
</script>

<script lang="ts">
  // Tabella del Profilo: testi già scritti dal core, la prima colonna a sinistra e le altre a
  // destra (numeri a larghezza fissa). Le tabelle lunghe mostrano le prime righe e un pulsante
  // per vederle tutte: migliaia di righe (un giorno per riga) non si creano finché non servono.
  import { app } from "$lib/app.svelte";

  let {
    head,
    rows,
    strong = -1,
    left = 1,
    limit = 0,
    empty = "",
  }: {
    head: string[];
    rows: TableRow[];
    /** La colonna in grassetto. */
    strong?: number;
    /** Quante colonne, dalla prima, sono allineate a sinistra. */
    left?: number;
    /** Righe mostrate all'inizio (0 = tutte). */
    limit?: number;
    /** Il testo al posto della tabella quando non ci sono righe. */
    empty?: string;
  } = $props();

  let all = $state(false);
  $effect(() => {
    // dati nuovi: di nuovo solo le prime righe
    void rows;
    all = false;
  });
  const shown = $derived(limit && !all ? rows.slice(0, limit) : rows);
</script>

{#if !rows.length && empty}
  <p class="empty">{empty}</p>
{:else}
  <div class="scroll">
    <table class="num">
      <thead>
        <tr>{#each head as title, c (c)}<th class:left={c < left}>{title}</th>{/each}</tr>
      </thead>
      <tbody>
        {#each shown as row, r (r)}
          <tr>
            {#each row.cells as cell, c (c)}
              <td class:left={c < left} class:strong={c === strong} class={row.tones?.[c] ?? ""}>{cell}</td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if limit && !all && rows.length > limit}
    <button class="ghost small more" type="button" onclick={() => (all = true)}>{app.t("profileShowAll", rows.length)}</button>
  {/if}
{/if}

<style>
  .scroll {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 7px 10px;
    text-align: right;
    font-weight: 400;
    white-space: nowrap;
  }

  th:first-child,
  td:first-child {
    padding-left: 0;
  }

  th:last-child,
  td:last-child {
    padding-right: 0;
  }

  .left {
    text-align: left;
  }

  thead th {
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  tbody tr {
    border-top: 1px solid var(--line);
  }

  td.left {
    color: var(--muted);
  }

  .strong {
    font-weight: 600;
  }

  .pb {
    color: var(--pb);
  }

  .good {
    color: var(--ok);
  }

  .bad {
    color: var(--danger);
  }

  .muted {
    color: var(--muted);
  }

  .more {
    align-self: flex-start;
  }

  .empty {
    color: var(--muted);
    font-size: var(--fs-md);
  }
</style>
