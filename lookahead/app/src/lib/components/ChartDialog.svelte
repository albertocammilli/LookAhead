<script lang="ts">
  // Il grafico grande della sessione: serie da accendere e spegnere, rotella per ingrandire,
  // trascinamento per scorrere, numeri dell'intervallo che si vede.
  import { app } from "$lib/app.svelte";
  import { rangeStats, seriesColor } from "$lib/chart";
  import SessionChart from "./SessionChart.svelte";

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  const data = $derived(app.chart);
  const all = $derived(["single", ...((app.settings.stats_averages as number[]) ?? []).map((n) => `ao${n}`)]);
  const shown = $derived(app.chartKinds);
  let visible = $state<[number, number]>([0, 0]);

  const stats = $derived(data ? rangeStats(data.single, visible[0], visible[1]) : null);
  const sep = $derived(String(app.settings.decimal_sep ?? "."));
  const time = (ms: number | null) => {
    if (ms === null) return "-";
    const total = ms / 1000;
    const minutes = Math.floor(total / 60);
    const text = minutes ? `${minutes}:${(total - minutes * 60).toFixed(2).padStart(5, "0")}` : total.toFixed(2);
    return text.replace(".", sep);
  };

  function toggle(kind: string) {
    const next = shown.includes(kind) ? shown.filter((k) => k !== kind) : [...shown, kind];
    if (next.length) app.setSetting("chart_metrics", all.filter((k) => next.includes(k)));
  }

  function pick(index: number) {
    const row = app.rows[index];
    if (!row) return;
    dialog?.close();
    app.select(row.id);
  }
</script>

<dialog bind:this={dialog} onclose={() => (app.showChart = false)}>
  <header>
    <h2>{app.session?.info.name}</h2>
    <div class="series">
      {#each all as kind (kind)}
        <button class="chip" class:on={shown.includes(kind)} style:--series={seriesColor(kind, "var(--muted)")} aria-pressed={shown.includes(kind)} onclick={() => toggle(kind)}>
          <i></i>{kind === "single" ? app.t("timeColumn") : kind}
        </button>
      {/each}
      <label class="check">
        <input type="checkbox" checked={app.settings.chart_trend !== false} onchange={(e) => app.setSetting("chart_trend", e.currentTarget.checked)} />
        {app.t("chartTrend")}
      </label>
    </div>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("close")}</button>
  </header>
  <div class="plot">
    {#if data && data.single.length > 1}
      <SessionChart {data} kinds={shown} interactive trend={app.settings.chart_trend !== false} onpick={pick} onrange={(first, last) => (visible = [first, last])} />
    {:else}
      <div class="empty"><span class="muted">{app.t("chartEmpty")}</span></div>
    {/if}
  </div>
  {#if stats}
    <footer class="num">
      <span class="muted">{app.t("solvesRange", visible[0] + 1, visible[1] + 1)}</span>
      <span>{app.t("mean")} <b>{time(stats.mean)}</b></span>
      <span>{app.t("best")} <b class="pb">{time(stats.best)}</b></span>
      <span>{app.t("worst")} <b>{time(stats.worst)}</b></span>
      <span>σ <b>{time(stats.sigma)}</b></span>
      <span class="grow"></span>
      <span class="muted">{app.t("chartHint")}</span>
    </footer>
  {/if}
</dialog>

<style>
  dialog {
    width: calc(100vw - 48px);
    height: calc(100vh - 48px);
    max-width: 1500px;
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 16px 8px 20px;
  }

  h2 {
    margin: 0;
    font-size: 16px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .series {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .chip {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 12px;
    color: var(--muted);
    background: transparent;
  }

  .chip i {
    width: 10px;
    height: 3px;
    border-radius: 2px;
    background: var(--faint);
  }

  .chip.on {
    background: var(--surface-2);
    border-color: var(--line);
    color: var(--text);
  }

  .chip.on i {
    background: var(--series);
  }

  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: 8px;
    font-size: 12px;
    color: var(--muted);
  }

  .plot {
    flex: 1;
    min-height: 0;
    padding: 0 12px;
    display: flex;
  }

  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 18px;
    padding: 10px 20px 14px;
    font-size: 13px;
  }

  .pb {
    color: var(--pb);
  }

  .grow {
    flex: 1;
  }
</style>
