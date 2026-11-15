<script lang="ts">
  // Profilo: riepilogo di un periodo con le frasi sui dati, record, andamento, confronto tra
  // due intervalli, attività. I numeri arrivano già scritti dal guscio (core/profile.rs).
  import { app } from "$lib/app.svelte";
  import { api, type DescribeView, type ProfileData } from "$lib/api";
  import { dateText, type TextKey } from "$lib/i18n";
  import SessionChart from "./SessionChart.svelte";

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  type Page = "summary" | "records" | "trend" | "compare" | "activity";
  const PAGES: Page[] = ["summary", "records", "trend", "compare", "activity"];
  const PERIODS = ["day", "week", "month", "year"];

  let page = $state<Page>("summary");
  let query = $state({ event: "", period: "week", start: "", group: "month" });
  let data = $state<ProfileData | null>(null);
  let open = $state<string | null>(null);

  let run = 0;
  function load() {
    const mine = ++run;
    api
      .profile({ ...query })
      .then((result) => {
        if (mine !== run) return;
        data = result;
        if (!query.event) query.event = result.event;
      })
      .catch(app.fail);
  }
  $effect(() => {
    void [query.event, query.period, query.start, query.group];
    load();
  });

  // le frasi hanno i numeri tra **: diventano grassetto (il resto del testo si mostra com'è)
  const parts = (text: string) => text.split("**").map((piece, i) => ({ piece, bold: i % 2 === 1 }));
  const families = $derived.by(() => {
    const groups: { title: string; items: ProfileData["insights"] }[] = [];
    for (const insight of data?.insights ?? []) {
      const group = groups.find((g) => g.title === insight.title);
      if (group) group.items.push(insight);
      else groups.push({ title: insight.title, items: [insight] });
    }
    return groups;
  });

  /** "oggi", "ieri", "N giorni fa": giorni di calendario, non blocchi di 24 ore. */
  function ago(ms: number): string {
    const day = (d: Date) => Math.floor((d.getTime() - d.getTimezoneOffset() * 60_000) / 86_400_000);
    const days = day(new Date()) - day(new Date(ms));
    return days <= 0 ? app.t("today") : days === 1 ? app.t("yesterday") : app.t("daysAgo", days);
  }

  // -- confronto -----------------------------------------------------------------------------------

  const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  const daysBack = (n: number) => iso(new Date(Date.now() - n * 86_400_000));
  let ranges = $state({ a: [daysBack(29), daysBack(0)], b: [daysBack(59), daysBack(30)] });
  let compared = $state<[DescribeView, DescribeView] | null>(null);
  $effect(() => {
    if (page !== "compare" || !query.event) return;
    const { a, b } = ranges;
    if (a.some((d) => !d) || b.some((d) => !d)) return;
    api
      .profileCompare(query.event, [a[0], a[1]], [b[0], b[1]])
      .then((result) => (compared = result))
      .catch(() => (compared = null));
  });
  const COMPARE_ROWS: [TextKey, keyof DescribeView][] = [
    ["solvesTitle", "n"],
    ["mean", "mean"],
    ["median", "median"],
    ["best", "best"],
    ["worst", "worst"],
    ["deviation", "sd"],
    ["consistency", "consistency"],
    ["successRate", "success"],
    ["dnf", "dnf"],
    ["timeSpent", "time"],
  ];

  const peak = (values: number[]) => Math.max(1, ...values);
  const trendPeak = $derived(Math.max(1, ...(data?.trend ?? []).map((r) => r.mean_ms ?? 0)));
  const weekdayNames = $derived(app.lang === "it" ? ["lun", "mar", "mer", "gio", "ven", "sab", "dom"] : ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
</script>

{#snippet stats(d: DescribeView)}
  <div class="tiles num">
    <div><span class="muted">{app.t("solvesTitle")}</span><strong>{d.n}</strong></div>
    <div><span class="muted">{app.t("mean")}</span><strong>{d.mean}</strong></div>
    <div><span class="muted">{app.t("median")}</span><strong>{d.median}</strong></div>
    <div><span class="muted">{app.t("best")}</span><strong class="pb">{d.best}</strong></div>
    <div><span class="muted">{app.t("deviation")}</span><strong>{d.sd}</strong></div>
    <div><span class="muted">{app.t("successRate")}</span><strong>{d.success || "-"}</strong></div>
    <div><span class="muted">{app.t("timeSpent")}</span><strong>{d.time}</strong></div>
  </div>
{/snippet}

<dialog bind:this={dialog} onclose={() => (app.showProfile = false)}>
  <header>
    <h2>{app.t("profile")}</h2>
    <select aria-label={app.t("event")} bind:value={query.event}>
      {#each data?.events ?? [] as event (event.id)}<option value={event.id}>{event.name} · {event.count}</option>{/each}
    </select>
    <div class="pages">
      {#each PAGES as p (p)}
        <button class="ghost" class:on={page === p} onclick={() => (page = p)}>{app.t(`profile_${p}` as TextKey)}</button>
      {/each}
    </div>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("close")}</button>
  </header>

  <div class="body">
    {#if !data}
      <p class="muted empty">…</p>
    {:else if !data.event && page !== "activity"}
      <p class="muted empty">{app.t("profileEmpty")}</p>
    {:else if page === "summary"}
      {@const report = data.report}
      <div class="period">
        <div class="seg">
          {#each PERIODS as kind (kind)}
            <button class="ghost" class:on={query.period === kind} onclick={() => ((query.period = kind), (query.start = ""))}>{app.t(`period_${kind}` as TextKey)}</button>
          {/each}
        </div>
        <button class="ghost" aria-label={app.t("previous")} onclick={() => (query.start = report.prev_start)}>‹</button>
        <strong>{report.label}</strong>
        <button class="ghost" aria-label={app.t("next")} disabled={report.is_current || report.in_future} onclick={() => (query.start = report.next_start)}>›</button>
      </div>
      <div class="tiles num">
        <div><span class="muted">{app.t("solvesTitle")}</span><strong>{report.n}</strong><span class="muted">{report.prev_label}: {report.prev_n}</span></div>
        <div><span class="muted">{app.t("timeSpent")}</span><strong>{report.time}</strong><span class="muted">{report.prev_label}: {report.prev_time}</span></div>
        <div><span class="muted">{app.t("daysActive")}</span><strong>{report.days_active}</strong></div>
        <div><span class="muted">{app.t("sessionsUsed")}</span><strong>{report.sessions}</strong></div>
        <div><span class="muted">{app.t("streakTitle")}</span><strong>{report.streak}</strong></div>
        {#if report.busiest_day}<div><span class="muted">{app.t("busiestDay")}</span><strong>{report.busiest_day[1]}</strong><span class="muted">{report.busiest_day[0]}</span></div>{/if}
      </div>
      {#if report.activity.some((n) => n)}
        <div class="bars" style:--columns={report.activity.length}>
          {#each report.activity as n, i (i)}
            <div class="bar" title="{report.activity_labels[i]}: {n}"><i style:height="{(n / peak(report.activity)) * 100}%"></i><span>{report.activity_labels[i]}</span></div>
          {/each}
        </div>
      {/if}

      {#each report.events as event (event.id)}
        <section>
          <h3>{event.name} <span class="muted num">{event.n} · {report.prev_label}: {event.prev_n}</span></h3>
          {#if event.n}
            {@render stats(event.stats)}
            <p class="num">
              {#if event.vs_usual}
                <span class:fast={event.faster === true} class:slow={event.faster === false}>{app.t("vsUsual", event.vs_usual, event.usual_mean)}</span>
              {/if}
              {#if event.steadier}<span class="muted"> · {app.t("steadier", event.steadier)}</span>{/if}
            </p>
            {#if event.best_avgs.length}
              <p class="num muted">{app.t("bestAverages")}: {#each event.best_avgs as [kind, value] (kind)}<span class="chip">{kind} <b>{value}</b></span>{/each}</p>
            {/if}
            {#if event.stats.subx.length}
              <p class="num muted">{#each event.stats.subx as [label, count] (label)}<span class="chip">{label} <b>{count}</b></span>{/each}</p>
            {/if}
            {#if event.pbs.length}
              <p class="num">{app.t("recordsBeaten")}: {#each event.pbs as pb, i (i)}<span class="chip pb">{pb.kind} <b>{pb.value}</b></span>{/each}</p>
            {/if}
          {/if}
        </section>
      {:else}
        <p class="muted empty">{app.t("periodEmpty")}</p>
      {/each}

      <section>
        <h3>{app.t("whatDataSay")}</h3>
        {#each families as family (family.title)}
          <h4>{family.title}</h4>
          <ul class="insights">
            {#each family.items as insight, i (i)}
              <li class={insight.tone}>{#each parts(insight.text) as part, k (k)}{#if part.bold}<strong>{part.piece}</strong>{:else}{part.piece}{/if}{/each}</li>
            {/each}
          </ul>
        {:else}
          <p class="muted">{app.t("insightsNone")}</p>
        {/each}
      </section>
    {:else if page === "records"}
      {@render stats(data.overall)}
      <table class="num">
        <thead><tr><th></th><th>{app.t("recordTitle")}</th><th>{app.t("date")}</th><th>{app.t("recordPrevious")}</th><th></th></tr></thead>
        <tbody>
          {#each data.records as record (record.kind)}
            <tr>
              <th>{record.kind === "single" ? app.t("single") : record.kind}</th>
              <td class="pb strong">{record.value}</td>
              <td>{dateText(app.lang, record.date)} <span class="muted">· {ago(record.date)}</span></td>
              <td>{record.previous || "-"}</td>
              <td><button class="ghost small" onclick={() => (open = open === record.kind ? null : record.kind)}>{app.t("recordHistory", record.history.length)}</button></td>
            </tr>
            {#if open === record.kind}
              {#each record.history as [value, date, gain], i (i)}
                <tr class="history"><th></th><td>{value}</td><td>{dateText(app.lang, date)}</td><td class="fast">{gain}</td><td></td></tr>
              {/each}
            {/if}
          {/each}
        </tbody>
      </table>
    {:else if page === "trend"}
      <div class="plot">
        {#if data.chart.single.length > 1}
          <SessionChart data={data.chart} kinds={["single", ...data.chart.averages.map(([name]) => name)]} interactive trend />
        {/if}
      </div>
      <div class="period">
        <span class="muted">{app.t("groupBy")}</span>
        <div class="seg">
          {#each PERIODS as kind (kind)}
            <button class="ghost" class:on={query.group === kind} onclick={() => (query.group = kind)}>{app.t(`period_${kind}` as TextKey)}</button>
          {/each}
        </div>
      </div>
      <table class="num">
        <thead><tr><th></th><th>{app.t("solvesTitle")}</th><th>{app.t("mean")}</th><th></th><th>{app.t("median")}</th><th>{app.t("best")}</th><th>σ</th><th>DNF</th><th>{app.t("timeSpent")}</th></tr></thead>
        <tbody>
          {#each [...data.trend].reverse() as row (row.label)}
            <tr>
              <th>{row.label}</th><td>{row.n}</td><td class="strong">{row.mean}</td>
              <td class="meter"><i style:width="{((row.mean_ms ?? 0) / trendPeak) * 100}%"></i></td>
              <td>{row.median}</td><td class="pb">{row.best}</td><td>{row.sd}</td><td>{row.dnf || ""}</td><td>{row.time}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else if page === "compare"}
      <div class="ranges">
        <label><strong>A</strong><input type="date" bind:value={ranges.a[0]} /><span>→</span><input type="date" bind:value={ranges.a[1]} /></label>
        <label><strong>B</strong><input type="date" bind:value={ranges.b[0]} /><span>→</span><input type="date" bind:value={ranges.b[1]} /></label>
      </div>
      {#if compared}
        <table class="num compare">
          <thead><tr><th></th><th>A</th><th>B</th></tr></thead>
          <tbody>
            {#each COMPARE_ROWS as [label, key] (key)}
              <tr><th>{app.t(label)}</th><td>{compared[0][key] || "-"}</td><td>{compared[1][key] || "-"}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {:else}
      {@const activity = data.activity}
      <div class="tiles num">
        <div><span class="muted">{app.t("solvesTitle")}</span><strong>{activity.total}</strong></div>
        <div><span class="muted">{app.t("timeSpent")}</span><strong>{activity.time}</strong></div>
        <div><span class="muted">{app.t("daysActive")}</span><strong>{activity.days_active}</strong><span class="muted">{activity.first_day}</span></div>
        <div><span class="muted">{app.t("streakTitle")}</span><strong>{activity.streak}</strong></div>
        <div><span class="muted">{app.t("streakLongestTitle")}</span><strong>{activity.longest}</strong></div>
      </div>
      <section>
        <h3>{app.t("lastYear")}</h3>
        <div class="year">
          {#each activity.days as [date, count, future] (date)}
            <i class:future style:--level={count && activity.busiest ? 0.25 + 0.75 * Math.min(1, count / activity.busiest) : 0} title={future ? undefined : app.t("activityDay", date, count)}></i>
          {/each}
        </div>
      </section>
      <section>
        <h3>{app.t("byWeekday")}</h3>
        <div class="bars" style:--columns="7">
          {#each activity.weekdays as n, i (i)}
            <div class="bar" title="{weekdayNames[i]}: {n}"><i style:height="{(n / peak(activity.weekdays)) * 100}%"></i><span>{weekdayNames[i]}</span></div>
          {/each}
        </div>
      </section>
      <section>
        <h3>{app.t("byHour")}</h3>
        <div class="bars" style:--columns="24">
          {#each activity.hours as n, i (i)}
            <div class="bar" title="{i}:00 · {n}"><i style:height="{(n / peak(activity.hours)) * 100}%"></i><span>{i}</span></div>
          {/each}
        </div>
      </section>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    width: min(1100px, calc(100vw - 48px));
    height: calc(100vh - 48px);
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px 12px 20px;
    border-bottom: 1px solid var(--line);
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  .pages {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px 20px 24px;
  }

  /* la pagina scorre: i suoi pezzi non si schiacciano */
  .body > :global(*) {
    flex-shrink: 0;
  }

  .period,
  .seg {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .seg {
    gap: 2px;
    margin-right: 10px;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
    gap: 8px;
  }

  .tiles div {
    display: flex;
    flex-direction: column;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
    background: var(--surface-2);
    font-size: 12px;
  }

  .tiles strong {
    font-size: 18px;
  }

  .pb {
    color: var(--pb);
  }

  .fast {
    color: var(--ok);
  }

  .slow {
    color: var(--danger);
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h3 {
    margin: 6px 0 0;
    font-size: 14px;
  }

  h3 span {
    margin-left: 8px;
    font-size: 12px;
    font-weight: 400;
  }

  h4 {
    margin: 4px 0 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  p {
    margin: 0;
    font-size: 13px;
  }

  .chip {
    display: inline-block;
    margin: 0 6px 4px 0;
    padding: 1px 8px;
    border: 1px solid var(--line);
    border-radius: 999px;
  }

  .chip b {
    color: var(--text);
  }

  .chip.pb b {
    color: var(--pb);
  }

  .insights {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
  }

  .insights li {
    padding: 6px 10px;
    border-left: 3px solid var(--line);
    background: var(--surface-2);
    border-radius: 0 var(--radius-small) var(--radius-small) 0;
  }

  .insights li.good {
    border-left-color: var(--ok);
  }

  .insights li.bad {
    border-left-color: var(--danger);
  }

  .bars {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: 3px;
    height: 110px;
  }

  .bar {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    gap: 3px;
    min-width: 0;
    font-size: 10px;
    color: var(--faint);
  }

  .bar i {
    width: 100%;
    min-height: 1px;
    border-radius: 3px 3px 0 0;
    background: var(--accent);
  }

  .bar span {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th,
  td {
    padding: 6px 10px;
    text-align: right;
    font-weight: 400;
    white-space: nowrap;
  }

  thead th {
    color: var(--faint);
    font-size: 12px;
  }

  tbody th {
    text-align: left;
    color: var(--muted);
  }

  tbody tr {
    border-top: 1px solid var(--line);
  }

  .strong {
    font-weight: 600;
  }

  .history td {
    color: var(--muted);
  }

  .small {
    padding: 2px 8px;
    font-size: 12px;
  }

  .meter {
    width: 22%;
    padding: 6px 0;
  }

  .meter i {
    display: block;
    height: 8px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--accent) 60%, transparent);
  }

  .plot {
    height: 300px;
    flex: none;
    display: flex;
  }

  .ranges {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 28px;
  }

  .ranges label {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ranges input {
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
    padding: 5px 8px;
  }

  .compare {
    max-width: 520px;
  }

  .year {
    display: grid;
    grid-template-rows: repeat(7, 1fr);
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 3px;
    max-width: 900px;
  }

  .year i {
    aspect-ratio: 1;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) calc(var(--level) * 100%), var(--surface-2));
  }

  .year i.future {
    background: transparent;
  }

  .empty {
    padding: 40px 0;
    text-align: center;
  }
</style>
