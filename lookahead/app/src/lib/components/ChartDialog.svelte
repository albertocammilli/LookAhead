<script lang="ts">
  // Il grafico grande della sessione, impaginato come nell'app Python: in alto le sessioni
  // mostrate, ognuna con le sue serie; a sinistra il grafico (rotella per ingrandire,
  // trascinamento per scorrere); a destra, sopra i numeri dell'intervallo che si vede e sotto
  // la distribuzione dei suoi tempi. Stesso colore per serie, tratteggio per sessione.
  import { app } from "$lib/app.svelte";
  import { api, type ChartSeries, type ChartStats, type Histogram } from "$lib/api";
  import { SESSION_DASHES, seriesColor } from "$lib/chart";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import SessionChart from "./SessionChart.svelte";

  let shell = $state<Dialog>();
  let chart = $state<SessionChart>();
  const data = $derived(app.chart);
  const all = $derived(["single", ...((app.settings.stats_averages as number[]) ?? []).map((n) => `ao${n}`)]);
  const shown = $derived(app.chartKinds);
  const total = $derived(data?.single.length ?? 0);
  let visible = $state<[number, number]>([0, 0]);

  function toggle(kind: string) {
    const next = shown.includes(kind) ? shown.filter((k) => k !== kind) : [...shown, kind];
    if (next.length) app.setSetting("chart_metrics", all.filter((k) => next.includes(k)));
  }

  function pick(index: number) {
    const row = app.rows[index];
    if (!row) return;
    shell?.close();
    app.select(row.id);
  }

  // -- confronto -----------------------------------------------------------------------------------

  let compareIds = $state<string[]>([]);
  // mai modificato sul posto: il grafico legge i numeri senza il controllo profondo
  let others = $state.raw<ChartSeries[]>([]);
  /** Le serie accese di ogni sessione a confronto: all'inizio quelle della sessione aperta. */
  let otherKinds = $state<Record<string, string[]>>({});
  $effect(() => {
    const ids = [...compareIds];
    const kinds = all.filter((kind) => kind !== "single");
    void data;
    if (!ids.length) {
      others = [];
      return;
    }
    api
      .chartCompare(ids, kinds)
      .then((list) => (others = list))
      .catch(app.fail);
  });

  let menu = $state<Menu>();
  let compareButton = $state<HTMLButtonElement>();
  const MAX_COMPARE = SESSION_DASHES.length - 1;
  function flip(id: string) {
    if (compareIds.includes(id)) {
      compareIds = compareIds.filter((other) => other !== id);
      return;
    }
    otherKinds[id] = [...shown];
    compareIds = [...compareIds, id].slice(-MAX_COMPARE);
  }
  const kindsOf = (id: string) => otherKinds[id] ?? shown;
  function toggleOther(id: string, kind: string) {
    const now = kindsOf(id);
    const next = now.includes(kind) ? now.filter((k) => k !== kind) : [...now, kind];
    if (next.length) otherKinds[id] = all.filter((k) => next.includes(k));
  }
  // prima le sessioni dello stesso evento, poi le altre: confrontare eventi diversi resta possibile
  const compareItems = $derived.by<MenuItem[]>(() => {
    const here = app.session?.info;
    const rest = app.sessions.filter((s) => s.id !== here?.id && s.count > 0);
    const item = (s: (typeof rest)[number]): MenuItem => ({ label: s.name, hint: String(s.count), checked: compareIds.includes(s.id), onpick: () => flip(s.id) });
    const same = rest.filter((s) => s.event === here?.event);
    const other = rest.filter((s) => s.event !== here?.event);
    const items: MenuItem[] = same.map(item);
    if (same.length && other.length) items.push({ separator: true });
    items.push(...other.map(item));
    return items.length ? items : [{ label: app.t("chartCompareNone"), disabled: true, onpick: () => {} }];
  });
  const compared = $derived(others.map((other) => ({ name: other.name, data: other.data, kinds: kindsOf(other.id) })));

  // -- numeri dell'intervallo e distribuzione ------------------------------------------------------

  let stats = $state<ChartStats | null>(null);
  let histogram = $state<Histogram | null>(null);
  let run = 0;
  $effect(() => {
    const [from, to] = visible;
    const ids = [...compareIds];
    void [data, app.settings.decimal_sep, app.settings.millis];
    const mine = ++run;
    // mentre si scorre arrivano molti intervalli: si chiede solo l'ultimo
    const timer = window.setTimeout(() => {
      api
        .chartStats(ids, from, to)
        .then((result) => mine === run && (stats = result))
        .catch(() => {});
      api
        .chartHistogram(ids, from, to)
        .then((result) => mine === run && (histogram = result))
        .catch(() => {});
    }, 60);
    return () => window.clearTimeout(timer);
  });

  const peak = $derived(Math.max(1e-9, ...(histogram?.series ?? []).flatMap((s) => (histogram?.percent ? s.shares : s.counts))));
  const markerAt = (ms: number) => {
    const edges = histogram?.edges ?? [];
    if (edges.length < 2) return 0;
    return Math.min(1, Math.max(0, (ms - edges[0]) / (edges[edges.length - 1] - edges[0]))) * 100;
  };
  const labelEvery = $derived(Math.max(1, Math.ceil((histogram?.labels.length ?? 1) / 7)));
  const dashStyle = (session: number) => (SESSION_DASHES[session % SESSION_DASHES.length].length ? SESSION_DASHES[session % SESSION_DASHES.length].join(" ") : "none");
</script>

{#snippet chips(active: string[], kinds: string[], flipKind: (kind: string) => void)}
  <div class="series">
    {#each kinds as kind (kind)}
      <button class="chip" class:on={active.includes(kind)} style:--series={seriesColor(kind, "var(--text)")} aria-pressed={active.includes(kind)} onclick={() => flipKind(kind)}>
        <i></i>{kind === "single" ? app.t("timeColumn") : kind}
      </button>
    {/each}
  </div>
{/snippet}

<Dialog bind:this={shell} title={app.session?.info.name ?? app.t("chart")} subtitle={stats?.range ?? ""} icon="chart" width={2200} tall flush onclose={() => (app.showChart = false)}>
  <!-- le sessioni mostrate, ognuna con le sue serie -->
  <div class="rows">
    <div class="who">
      <svg width="26" height="6" aria-hidden="true"><line x1="0" y1="3" x2="26" y2="3" /></svg>
      <strong>{app.session?.info.name}</strong>
      {#if others.length}<span class="muted">· {app.t("chartCurrent")}</span>{/if}
      {@render chips(shown, all, toggle)}
      <button bind:this={compareButton} class="small" class:on={compareIds.length > 0} onclick={() => menu?.open(compareButton!, { align: "end" })}>
        <Icon name="compare" size={14} />{app.t("chartCompare")}{#if compareIds.length}&nbsp;<b class="num">{compareIds.length}</b>{/if}
      </button>
    </div>
    {#each others as other, i (other.id)}
      <div class="who">
        <svg width="26" height="6" aria-hidden="true"><line x1="0" y1="3" x2="26" y2="3" stroke-dasharray={dashStyle(i + 1)} /></svg>
        <strong title={other.name}>{other.name}</strong>
        {@render chips(kindsOf(other.id), ["single", ...other.data.averages.map(([name]) => name)], (kind) => toggleOther(other.id, kind))}
        <button class="icon-btn" aria-label={app.t("chartCompareRemove")} title={app.t("chartCompareRemove")} onclick={() => flip(other.id)}><Icon name="x" size={14} /></button>
      </div>
    {/each}
  </div>
  <Menu bind:this={menu} items={compareItems} label={app.t("chartCompare")} />

  <div class="main">
    <div class="plot">
      {#if !data || total < 2}
        <div class="empty">{app.t("chartEmpty")}</div>
      {:else}
        <SessionChart bind:this={chart} {data} kinds={shown} others={compared} interactive trend={app.settings.chart_trend !== false} timeLabel={(i) => app.rows[i]?.time} onpick={pick} onrange={(first, last) => (visible = [first, last])} />
        <div class="under">
          <span class="key"><i class="pb"></i>{app.t("chartLegendPb")}</span>
          <span class="key"><Icon name="x" size={11} />DNF</span>
          <span class="key"><i class="dashes"></i>{app.t("chartLegendMean")}</span>
          <label class="check">
            <input class="switch" type="checkbox" checked={app.settings.chart_trend !== false} onchange={(e) => app.setSetting("chart_trend", e.currentTarget.checked)} />
            {app.t("chartTrend")}
          </label>
          <span class="hint">{app.t("chartHint")}</span>
          <button class="small" onclick={() => chart?.showAll()}>{app.t("chartShowAll")}</button>
          <button class="small" disabled={total <= 100} onclick={() => chart?.showLast(100)}>{app.t("chartLast", 100)}</button>
          <button class="small" disabled={total <= 1000} onclick={() => chart?.showLast(1000)}>{app.t("chartLast", 1000)}</button>
        </div>
      {/if}
    </div>

    <aside class="num" class:wide={(stats?.columns.length ?? 1) > 1}>
      <div class="stats">
        {#if stats}
          <h3>{stats.title}</h3>
          <table>
            {#if stats.columns.length > 1}
              <thead>
                <tr>
                  <th></th>
                  {#each stats.columns as column (column.id)}<th title={column.name}>{column.name}</th>{/each}
                </tr>
              </thead>
            {/if}
            <tbody>
              {#each stats.rows as row, i (i)}
                {#if row.head}
                  <tr class="group"><th colspan={stats.columns.length + 1}>{row.label}</th></tr>
                {:else}
                  <tr class:strong={row.strong}>
                    <th>{row.label}</th>
                    {#each row.cells as cell, c (c)}<td>{cell}</td>{/each}
                  </tr>
                {/if}
              {/each}
            </tbody>
          </table>
        {/if}
      </div>

      <!-- la distribuzione dei tempi dell'intervallo visibile, in basso a destra -->
      <div class="dist">
        <h3>{app.t("chartDistTitle")}</h3>
        {#if histogram && histogram.bins.length}
          <div class="hist">
            <div class="columns" style:--bins={histogram.bins.length}>
              {#each histogram.bins as bin, b (b)}
                <div class="bin" title={histogram.series.map((s) => `${histogram!.series.length > 1 ? s.name + ": " : ""}${bin} · ${s.counts[b]}${histogram!.percent ? ` (${s.shares[b].toFixed(1)}%)` : ""}`).join("\n")}>
                  {#each histogram.series as s, k (s.id)}
                    <i class="s{k % SESSION_DASHES.length}" style:height="{((histogram.percent ? s.shares[b] : s.counts[b]) / peak) * 100}%"></i>
                  {/each}
                </div>
              {/each}
              {#each histogram.markers as marker (marker.kind)}
                <div class="marker {marker.kind}" style:left="{markerAt(marker.ms)}%"><span class="num">{marker.text}</span></div>
              {/each}
            </div>
            <div class="axis num">
              {#each histogram.labels as label, i (i)}
                {#if i % labelEvery === 0}<span style:left="{(i / (histogram.labels.length - 1)) * 100}%">{label}</span>{/if}
              {/each}
            </div>
          </div>
        {/if}
      </div>
    </aside>
  </div>
</Dialog>

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    padding: var(--s-3) var(--s-5) var(--s-2);
  }

  .who {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    min-width: 0;
    min-height: 30px;
    font-size: var(--fs-md);
  }

  .who svg {
    flex: none;
  }

  .who line {
    stroke: var(--text);
    stroke-width: 2;
  }

  .who strong {
    max-width: 30%;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .muted {
    color: var(--muted);
    white-space: nowrap;
  }

  .series {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-1);
    min-width: 0;
  }

  .chip {
    gap: 6px;
    padding: 3px 10px;
    border-color: transparent;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .chip i {
    width: 10px;
    height: 3px;
    border-radius: 2px;
    background: var(--faint);
  }

  .chip.on {
    border-color: var(--line);
    background: var(--hover);
    color: var(--text);
  }

  .chip.on i {
    background: var(--series);
  }

  .main {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .plot {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: 0 var(--s-3) var(--s-3);
  }

  .plot :global(.chart) {
    flex: 1 1 0;
    height: auto;
  }

  .empty {
    margin: auto;
    color: var(--muted);
  }

  /* sotto il grafico: cosa vogliono dire i segni, la tendenza, i salti rapidi */
  .under {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-2) var(--s-4);
    padding: var(--s-2) var(--s-2) 0;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .key {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }

  .key :global(svg) {
    color: var(--danger);
  }

  .key .pb {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--pb);
  }

  .key .dashes {
    width: 18px;
    height: 1px;
    background: repeating-linear-gradient(90deg, var(--faint) 0 5px, transparent 5px 9px);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s-2);
  }

  .hint {
    flex: 1;
    min-width: 0;
    color: var(--faint);
    font-size: var(--fs-xs);
    text-align: right;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* -- a destra: numeri sopra, distribuzione sotto -- */

  aside {
    display: flex;
    flex-direction: column;
    width: clamp(340px, 26vw, 440px);
    min-height: 0;
    border-left: 1px solid var(--line);
  }

  aside.wide {
    width: clamp(380px, 34vw, 560px);
  }

  .stats {
    flex: 3 1 0;
    min-height: 0;
    padding: var(--s-2) var(--s-5) var(--s-4);
    overflow-y: auto;
  }

  .dist {
    flex: 2 1 0;
    display: flex;
    flex-direction: column;
    min-height: 200px;
    padding: var(--s-3) var(--s-5) var(--s-3);
    border-top: 1px solid var(--line);
  }

  h3 {
    margin-bottom: var(--s-2);
    font-size: var(--fs-md);
    font-weight: 600;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-md);
  }

  th,
  td {
    padding: 5px 0 5px var(--s-2);
    text-align: right;
    font-weight: 400;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  tbody th {
    padding-left: 0;
    text-align: left;
    color: var(--muted);
    white-space: normal;
  }

  thead th {
    max-width: 110px;
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  .group th {
    padding-top: var(--s-4);
    color: var(--faint);
    font-size: var(--fs-xs);
    font-weight: 600;
  }

  tbody tr:not(.group) + tr:not(.group) {
    border-top: 1px solid color-mix(in srgb, var(--line) 55%, transparent);
  }

  .strong td {
    color: var(--pb);
    font-weight: 600;
  }

  /* -- distribuzione -- */

  .hist {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding-top: var(--s-6);
  }

  .columns {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--bins), minmax(0, 1fr));
    gap: 2px;
    border-bottom: 1px solid var(--line-strong);
  }

  .bin {
    display: flex;
    align-items: flex-end;
    gap: 1px;
    min-width: 0;
  }

  .bin i {
    flex: 1;
    min-height: 1px;
    border-radius: 2px 2px 0 0;
    background: color-mix(in srgb, var(--text) 62%, transparent);
  }

  /* il tratteggio identifica la sessione anche nelle barre */
  .bin i.s1 {
    background: repeating-linear-gradient(45deg, color-mix(in srgb, var(--text) 62%, transparent) 0 3px, transparent 3px 6px);
  }

  .bin i.s2 {
    background: repeating-linear-gradient(90deg, color-mix(in srgb, var(--text) 62%, transparent) 0 2px, transparent 2px 4px);
  }

  .bin i.s3 {
    background: repeating-linear-gradient(-45deg, color-mix(in srgb, var(--text) 62%, transparent) 0 5px, transparent 5px 7px);
  }

  .marker {
    position: absolute;
    top: calc(var(--s-5) * -1);
    bottom: 0;
    width: 0;
    border-left: 1px dashed var(--accent);
    pointer-events: none;
  }

  .marker span {
    position: absolute;
    top: 0;
    left: 5px;
    padding: 0 5px;
    border-radius: 4px;
    background: var(--surface-solid);
    color: var(--muted);
    font-size: var(--fs-xs);
    line-height: 1.3;
    white-space: nowrap;
  }

  .marker.median {
    border-left-style: dotted;
  }

  .marker.median span {
    top: 1.5em;
  }

  .axis {
    position: relative;
    height: 22px;
    color: var(--faint);
    font-size: var(--fs-xs);
  }

  .axis span {
    position: absolute;
    top: 5px;
    transform: translateX(-50%);
    white-space: nowrap;
  }

  /* finestra stretta o bassa: resta il grafico */
  @media (max-width: 1000px) {
    .main {
      grid-template-columns: 1fr;
    }

    aside {
      display: none;
    }
  }

  @media (max-height: 700px) {
    .hint {
      display: none;
    }
  }
</style>
