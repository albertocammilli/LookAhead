<script lang="ts">
  // Le statistiche della sessione (singolo, mo3 e le medie scelte: attuale e migliore) oppure,
  // nell'Algorithm trainer, le medie per caso. Sta nella colonna sinistra sopra la lista dei
  // tempi quando c'è posto, altrimenti a destra sotto il dettaglio: lo decide la pagina con
  // l'altezza che il contenuto vorrebbe (`natural`), misurata qui.
  import { app } from "$lib/app.svelte";
  import { kindLabel } from "$lib/i18n";
  import Icon from "./Icon.svelte";

  // `fill`: il riquadro prende tutto lo spazio che resta (a destra, o in una scheda) e scorre;
  // senza, è alto quanto il contenuto (a sinistra, sopra la lista)
  let { natural = $bindable(0), fill = false }: { natural?: number; fill?: boolean } = $props();

  const session = $derived(app.session!);

  /** Altezza del contenuto e di una riga della tabella, misurate. */
  let content = $state({ height: 0, row: 28 });
  function measure(node: HTMLElement) {
    const read = () => {
      const row = node.querySelector("tbody tr")?.getBoundingClientRect().height || content.row;
      content = { height: node.getBoundingClientRect().height, row };
    };
    const watch = new ResizeObserver(read);
    watch.observe(node);
    read();
    return { destroy: () => watch.disconnect() };
  }

  // Algorithm trainer: la tabella cresce di una riga per ogni caso nuovo. Si conta già lo
  // spazio dei casi scelti e non ancora misurati (e delle due righe "più veloce / più lento"),
  // così il riquadro non cambia colonna a metà allenamento.
  const pending = $derived.by(() => {
    const info = app.training;
    if (!info) return 0;
    const rows = Math.max(0, info.selected - info.measured) + (info.fastest && info.slowest ? 0 : 2);
    return rows * content.row;
  });
  // l'altezza che il riquadro vorrebbe: il contenuto (con ciò che deve ancora arrivare) più i due bordi
  $effect(() => {
    natural = content.height ? Math.ceil(content.height + pending) + 2 : 0;
  });
</script>

<section class="panel stats-panel" class:fill aria-label={app.t("statistics")}>
  <div class="scroll">
    <div class="content" use:measure>
      {#if app.training}
        {@const info = app.training}
        <div class="set num" title={app.t("caseTableHint")}>
          <span class="muted">{app.t("setMean")}</span><strong>{info.baseline}</strong>
          <span class="muted">{app.t("casesMeasured", info.measured, info.total)}</span>
        </div>
        {#if info.fastest && info.slowest}
          <div class="extremes num">
            <span class="muted">{app.t("fastest")}</span><span>{info.fastest.name}</span><span>{info.fastest.mean}</span><span class="fast">{info.fastest.delta}</span>
            <span class="muted">{app.t("slowest")}</span><span>{info.slowest.name}</span><span>{info.slowest.mean}</span><span class="slow">{info.slowest.delta}</span>
          </div>
        {/if}
        {#if info.measured}
          <table class="stats case-table num">
            <thead>
              <tr><th>{app.t("caseLabel")}</th><th>{app.t("mean")}</th><th>Δ</th><th>n</th><th>DNF</th></tr>
            </thead>
            <tbody>
              {#each info.groups as group (group.name)}
                {#each group.subs as sub (sub.name)}
                  {#each sub.cases.filter((c) => c.count) as item (item.id)}
                    <tr title={item.name}>
                      <th>{item.label}</th>
                      <td>{item.mean}</td>
                      <td class:fast={item.delta.startsWith("−")} class:slow={item.delta.startsWith("+")}>{item.delta}</td>
                      <td>{item.count}</td>
                      <td>{item.dnf || ""}</td>
                    </tr>
                  {/each}
                {/each}
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="nothing muted">{app.t("noCaseTimes")}</p>
        {/if}
      {:else}
        <table class="stats num">
          <thead>
            <tr>
              <th></th>
              <th>{app.t("current")}</th>
              <th>{app.t("best")}</th>
              <th class="tool"><button class="cell add" title={app.t("averageAdd")} aria-label={app.t("averageAdd")} onclick={() => app.addAverage()}><Icon name="plus" size={14} /></button></th>
            </tr>
          </thead>
          <tbody>
            {#each session.stats as stat (stat.kind)}
              <tr>
                <th>{kindLabel(app.lang, stat.kind)}</th>
                <td>
                  {#if stat.current !== "-"}
                    <button class="cell" title={app.t("averageHint")} onclick={() => app.openAverage(stat.kind, session.rows.length - 1)}>{stat.current}</button>
                  {:else}<span class="none">–</span>{/if}
                </td>
                <td class="best">
                  {#if stat.best_at !== null}
                    <button class="cell" title={app.t("averageHint")} onclick={() => app.openAverage(stat.kind, stat.best_at!)}>{stat.best}</button>
                  {:else}<span class="none">–</span>{/if}
                </td>
                <td class="tool">
                  {#if stat.kind.startsWith("ao")}
                    <button class="cell remove" title={app.t("averageRemove", stat.kind)} aria-label={app.t("averageRemove", stat.kind)} onclick={() => app.setAverage(Number(stat.kind.slice(2)), false)}><Icon name="x" size={13} /></button>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </div>
  </div>
</section>

<style>
  /* a sinistra: alto quanto il contenuto; se per un attimo non ci sta, scorre */
  .stats-panel {
    flex: 0 1 auto;
    overflow: hidden;
  }

  .stats-panel.fill {
    flex: 1;
  }

  .scroll {
    min-height: 0;
    overflow: hidden auto;
  }

  .content {
    display: flex;
    flex-direction: column;
    padding: var(--s-2) 0;
  }

  /* -- tabella delle statistiche: le righe non vanno mai a capo, così l'altezza non dipende
     dalla larghezza della colonna (si legge anche a 232 px) -- */

  .stats {
    width: 100%;
    border-collapse: collapse;
  }

  .stats th,
  .stats td {
    padding: 4px 0 4px 10px;
    text-align: right;
    font-weight: 400;
    white-space: nowrap;
  }

  .stats thead th {
    padding-top: 2px;
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  .stats tbody th,
  .stats thead th:first-child {
    padding-left: var(--pad);
    text-align: left;
    color: var(--muted);
  }

  .stats td {
    font-weight: 500;
  }

  .stats .best {
    color: var(--pb);
  }

  .stats .tool {
    width: 30px;
    padding: 0 6px 0 2px;
    text-align: center;
  }

  .none {
    color: var(--faint);
  }

  .cell {
    display: inline-flex;
    padding: 1px 5px;
    margin: -1px -5px;
    border: 0;
    border-radius: var(--radius-small);
    background: none;
    color: inherit;
    font: inherit;
    font-variant-numeric: tabular-nums;
  }

  .cell:hover:not(:disabled) {
    background: var(--hover);
  }

  .add,
  .remove {
    margin: 0;
    padding: 3px;
    color: var(--faint);
  }

  .add:hover:not(:disabled) {
    color: var(--text);
  }

  /* la × compare passando sulla riga */
  .remove {
    opacity: 0;
  }

  tr:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }

  .remove:hover:not(:disabled) {
    color: var(--danger);
  }

  /* -- medie per caso -- */

  .set {
    display: flex;
    align-items: baseline;
    gap: var(--s-2);
    padding: var(--s-1) var(--pad) 6px;
    white-space: nowrap;
  }

  .set strong {
    font-size: var(--fs-xl);
    font-weight: 600;
  }

  .set span:last-child {
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    font-size: var(--fs-sm);
    text-overflow: ellipsis;
  }

  .extremes {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    gap: 2px 10px;
    padding: 0 var(--pad) 10px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-md);
    white-space: nowrap;
  }

  .extremes span:nth-child(4n + 2) {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fast {
    color: var(--ok);
  }

  .slow {
    color: var(--danger);
  }

  .case-table {
    margin-top: var(--s-1);
  }

  .case-table th,
  .case-table td {
    padding: 4px 0 4px 8px;
  }

  .case-table td:last-child,
  .case-table th:last-child {
    padding-right: var(--s-3);
  }

  .nothing {
    padding: var(--s-3) var(--pad);
    font-size: var(--fs-md);
    text-align: center;
  }
</style>
