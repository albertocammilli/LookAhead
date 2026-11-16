<script lang="ts">
  // Profilo: chi sei (immagine, nome, una riga), poi una pagina alla volta: riepilogo di un
  // periodo con le frasi sui dati, record, andamento, confronto tra due intervalli, attività.
  // I numeri arrivano già scritti dal guscio (core/profile.rs). Pochi riquadri: i numeri stanno
  // in righe senza bordi, i bordi restano a ciò che è davvero un gruppo (un evento, una tabella).
  import { app } from "$lib/app.svelte";
  import { api, type DescribeView, type ProfileData } from "$lib/api";
  import { dateText, type TextKey } from "$lib/i18n";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";
  import SessionChart from "./SessionChart.svelte";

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

  // -- chi sei -------------------------------------------------------------------------------------

  let picker = $state<HTMLInputElement>();
  let menu = $state<Menu>();
  let avatar = $state<HTMLButtonElement>();
  const initial = $derived((app.profile.name.trim()[0] ?? "").toUpperCase());
  const avatarItems = $derived<MenuItem[]>([
    { label: app.t("profileImageChange"), icon: "image", onpick: () => picker?.click() },
    { label: app.t("profileImageRemove"), icon: "trash", danger: true, onpick: () => app.setProfileImage("") },
  ]);
  function pickImage() {
    const file = picker?.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => app.setProfileImage(String(reader.result));
    reader.readAsDataURL(file);
    picker!.value = "";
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

  type Fact = { label: string; value: string | number; note?: string; pb?: boolean };
  const describe = (d: DescribeView): Fact[] => [
    { label: app.t("solvesTitle"), value: d.n },
    { label: app.t("mean"), value: d.mean },
    { label: app.t("median"), value: d.median },
    { label: app.t("best"), value: d.best, pb: true },
    { label: app.t("deviation"), value: d.sd },
    { label: app.t("successRate"), value: d.success || "-" },
    { label: app.t("timeSpent"), value: d.time },
  ];
</script>

{#snippet facts(list: Fact[])}
  <dl class="facts num">
    {#each list as fact (fact.label)}
      <div>
        <dt>{fact.label}</dt>
        <dd class:pb={fact.pb}>{fact.value}</dd>
        {#if fact.note}<small>{fact.note}</small>{/if}
      </div>
    {/each}
  </dl>
{/snippet}

{#snippet bars(values: number[], labels: (string | number)[], every = 1)}
  <div class="bars" style:--columns={values.length}>
    {#each values as n, i (i)}
      <div class="bar" title="{labels[i]}: {n}"><i style:height="{(n / peak(values)) * 100}%"></i><span>{i % every === 0 ? labels[i] : ""}</span></div>
    {/each}
  </div>
{/snippet}

<Dialog title={app.t("profile")} icon="user" width={1040} tall flush onclose={() => (app.showProfile = false)}>
  {#snippet head()}
    {#if data?.events.length}
      <div class="event">
        <Select value={query.event} label={app.t("event")} icon="cube" options={data.events.map((e) => ({ value: e.id, label: e.name, hint: String(e.count) }))} onchange={(value) => (query.event = value)} />
      </div>
    {/if}
  {/snippet}

  <div class="who">
    <button bind:this={avatar} class="avatar" aria-label={app.t("profileImageChange")} title={app.t("profileImageChange")} onclick={() => (app.profile.image ? menu?.open(avatar!) : picker?.click())}>
      {#if app.profile.image}<img src={app.profile.image} alt="" />{:else if initial}<span>{initial}</span>{:else}<Icon name="user" size={26} />{/if}
    </button>
    <input bind:this={picker} type="file" accept="image/png,image/jpeg,image/webp" hidden onchange={pickImage} />
    <div class="names">
      <input class="name" type="text" maxlength="80" placeholder={app.t("profileName")} aria-label={app.t("profileName")} value={app.profile.name} onchange={(e) => app.saveProfile(e.currentTarget.value, app.profile.bio)} />
      <input class="bio" type="text" maxlength="180" placeholder={app.t("profileBio")} aria-label={app.t("profileBio")} value={app.profile.bio} onchange={(e) => app.saveProfile(app.profile.name, e.currentTarget.value)} />
    </div>
    <div class="tabs">
      <Segmented value={page} label={app.t("profile")} options={PAGES.map((p) => ({ value: p, label: app.t(`profile_${p}` as TextKey) }))} onchange={(value) => (page = value as Page)} />
    </div>
  </div>
  <Menu bind:this={menu} items={avatarItems} />

  <div class="page">
    {#if !data}
      <p class="empty">…</p>
    {:else if !data.event && page !== "activity"}
      <p class="empty">{app.t("profileEmpty")}</p>
    {:else if page === "summary"}
      {@const report = data.report}
      <div class="bar-row">
        <div class="periods">
          <Segmented small value={query.period} label={app.t("groupBy")} options={PERIODS.map((kind) => ({ value: kind, label: app.t(`period_${kind}` as TextKey) }))} onchange={(value) => ((query.period = value), (query.start = ""))} />
        </div>
        <div class="stepper">
          <button class="icon-btn" aria-label={app.t("previous")} title={app.t("previous")} onclick={() => (query.start = report.prev_start)}><Icon name="chevron-left" size={17} /></button>
          <strong>{report.label}</strong>
          <button class="icon-btn" aria-label={app.t("next")} title={app.t("next")} disabled={report.is_current || report.in_future} onclick={() => (query.start = report.next_start)}><Icon name="chevron-right" size={17} /></button>
        </div>
      </div>

      <div class="overview">
        {@render facts([
          { label: app.t("solvesTitle"), value: report.n, note: `${report.prev_label}: ${report.prev_n}` },
          { label: app.t("timeSpent"), value: report.time, note: `${report.prev_label}: ${report.prev_time}` },
          { label: app.t("daysActive"), value: report.days_active },
          { label: app.t("streakTitle"), value: report.streak },
          ...(report.busiest_day ? [{ label: app.t("busiestDay"), value: report.busiest_day[1], note: report.busiest_day[0] }] : []),
        ])}
        {#if report.activity.some((n) => n)}
          {@render bars(report.activity, report.activity_labels, report.activity.length > 16 ? 5 : 1)}
        {/if}
      </div>

      {#each report.events as event (event.id)}
        <section class="card">
          <header>
            <h3>{event.name}</h3>
            <span class="muted num">{event.n} {app.t("solvesTitle").toLowerCase()} · {report.prev_label}: {event.prev_n}</span>
            {#if event.vs_usual}
              <span class="vs num" class:fast={event.faster === true} class:slow={event.faster === false}>{app.t("vsUsual", event.vs_usual, event.usual_mean)}</span>
            {/if}
          </header>
          {#if event.n}
            {@render facts(describe(event.stats).slice(1))}
            {#if event.best_avgs.length || event.stats.subx.length || event.pbs.length || event.steadier}
              <div class="chips num">
                {#each event.pbs as pb, i (i)}<span class="chip pb"><Icon name="trophy" size={12} />{pb.kind} <b>{pb.value}</b></span>{/each}
                {#each event.best_avgs as [kind, value] (kind)}<span class="chip">{kind} <b>{value}</b></span>{/each}
                {#each event.stats.subx as [label, count] (label)}<span class="chip">{label} <b>{count}</b></span>{/each}
                {#if event.steadier}<span class="chip">{app.t("steadier", event.steadier)}</span>{/if}
              </div>
            {/if}
          {/if}
        </section>
      {:else}
        <p class="empty">{app.t("periodEmpty")}</p>
      {/each}

      <section>
        <h3>{app.t("whatDataSay")}</h3>
        {#each families as family (family.title)}
          <h4>{family.title}</h4>
          <ul class="insights">
            {#each family.items as insight, i (i)}
              <li class={insight.tone}><i></i><span>{#each parts(insight.text) as part, k (k)}{#if part.bold}<strong>{part.piece}</strong>{:else}{part.piece}{/if}{/each}</span></li>
            {/each}
          </ul>
        {:else}
          <p class="muted">{app.t("insightsNone")}</p>
        {/each}
      </section>
    {:else if page === "records"}
      {@render facts(describe(data.overall))}
      <table class="num">
        <thead><tr><th></th><th>{app.t("recordTitle")}</th><th>{app.t("date")}</th><th>{app.t("recordPrevious")}</th><th></th></tr></thead>
        <tbody>
          {#each data.records as record (record.kind)}
            <tr>
              <th>{record.kind === "single" ? app.t("single") : record.kind}</th>
              <td class="pb strong">{record.value}</td>
              <td>{dateText(app.lang, record.date)} <span class="muted">· {ago(record.date)}</span></td>
              <td class="muted">{record.previous || "-"}</td>
              <td>
                <button class="ghost small" aria-expanded={open === record.kind} onclick={() => (open = open === record.kind ? null : record.kind)}>
                  {app.t("recordHistory", record.history.length)}<Icon name={open === record.kind ? "chevron-up" : "chevron-down"} size={14} />
                </button>
              </td>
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
      <div class="bar-row">
        <h3>{app.t("groupBy")}</h3>
        <div class="periods">
          <Segmented small value={query.group} label={app.t("groupBy")} options={PERIODS.map((kind) => ({ value: kind, label: app.t(`period_${kind}` as TextKey) }))} onchange={(value) => (query.group = value)} />
        </div>
      </div>
      <table class="num">
        <thead><tr><th></th><th>{app.t("solvesTitle")}</th><th>{app.t("mean")}</th><th></th><th>{app.t("median")}</th><th>{app.t("best")}</th><th>σ</th><th>DNF</th><th>{app.t("timeSpent")}</th></tr></thead>
        <tbody>
          {#each [...data.trend].reverse() as row (row.label)}
            <tr>
              <th>{row.label}</th><td>{row.n}</td><td class="strong">{row.mean}</td>
              <td class="meter"><i style:width="{((row.mean_ms ?? 0) / trendPeak) * 100}%"></i></td>
              <td>{row.median}</td><td class="pb">{row.best}</td><td>{row.sd}</td><td class="muted">{row.dnf || ""}</td><td class="muted">{row.time}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else if page === "compare"}
      <div class="ranges">
        <label><b>A</b><input type="date" bind:value={ranges.a[0]} /><Icon name="chevron-right" size={14} /><input type="date" bind:value={ranges.a[1]} /></label>
        <label><b>B</b><input type="date" bind:value={ranges.b[0]} /><Icon name="chevron-right" size={14} /><input type="date" bind:value={ranges.b[1]} /></label>
      </div>
      {#if compared}
        <table class="num compare">
          <thead><tr><th></th><th>A</th><th>B</th></tr></thead>
          <tbody>
            {#each COMPARE_ROWS as [label, key] (key)}
              <tr><th>{app.t(label)}</th><td class:strong={key === "mean"}>{compared[0][key] || "-"}</td><td class:strong={key === "mean"}>{compared[1][key] || "-"}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {:else}
      {@const activity = data.activity}
      {@render facts([
        { label: app.t("solvesTitle"), value: activity.total },
        { label: app.t("timeSpent"), value: activity.time },
        { label: app.t("daysActive"), value: activity.days_active, note: activity.first_day },
        { label: app.t("streakTitle"), value: activity.streak },
        { label: app.t("streakLongestTitle"), value: activity.longest },
      ])}
      <section>
        <h3>{app.t("lastYear")}</h3>
        <div class="year">
          {#each activity.days as [date, count, future] (date)}
            <i class:future style:--level={count && activity.busiest ? 0.25 + 0.75 * Math.min(1, count / activity.busiest) : 0} title={future ? undefined : app.t("activityDay", date, count)}></i>
          {/each}
        </div>
      </section>
      <div class="split">
        <section>
          <h3>{app.t("byWeekday")}</h3>
          {@render bars(activity.weekdays, weekdayNames)}
        </section>
        <section>
          <h3>{app.t("byHour")}</h3>
          {@render bars(
            activity.hours,
            activity.hours.map((_, i) => i),
            3,
          )}
        </section>
      </div>
    {/if}
  </div>
</Dialog>

<style>
  .event {
    width: 220px;
  }

  /* -- chi sei -- */

  .who {
    display: flex;
    align-items: center;
    gap: var(--s-4);
    padding: var(--s-4) var(--s-6);
    border-bottom: 1px solid var(--line);
  }

  .avatar {
    width: 56px;
    height: 56px;
    flex: none;
    padding: 0;
    border-radius: 50%;
    background: var(--hover);
    color: var(--muted);
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 600;
    overflow: hidden;
  }

  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .names {
    display: flex;
    flex-direction: column;
    flex: 1 1 200px;
    min-width: 0;
  }

  /* nome e riga di presentazione si scrivono sul posto: sembrano testo finché non ci si entra */
  .names input {
    width: 100%;
    padding: 2px 6px;
    margin-left: -6px;
    border-color: transparent;
    background: transparent;
    text-overflow: ellipsis;
  }

  .names input:hover {
    background: var(--hover);
  }

  .names input:focus {
    border-color: color-mix(in srgb, var(--accent) 70%, transparent);
    background: var(--input);
  }

  .name {
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .bio {
    color: var(--muted);
    font-size: var(--fs-md);
  }

  .tabs {
    flex: 0 1 520px;
    min-width: 0;
  }

  /* -- pagina -- */

  .page {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--s-5);
    padding: var(--s-5) var(--s-6) var(--s-8);
    container-type: inline-size;
  }

  /* la pagina scorre: i suoi pezzi non si schiacciano */
  .page > :global(*) {
    flex-shrink: 0;
  }

  .bar-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-4);
  }

  .periods {
    width: 340px;
    max-width: 100%;
  }

  .stepper {
    display: flex;
    align-items: center;
    gap: var(--s-1);
  }

  .stepper strong {
    min-width: 190px;
    text-align: center;
    font-weight: 600;
  }

  /* i numeri: etichetta piccola sopra, valore grande sotto, niente riquadri */
  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(112px, 1fr));
    gap: var(--s-4) var(--s-5);
    margin: 0;
  }

  .facts div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .facts dt {
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .facts dd {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.25;
  }

  .facts small {
    color: var(--faint);
    font-size: var(--fs-xs);
  }

  .overview {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    align-items: end;
    gap: var(--s-6);
  }

  .overview .facts {
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
  }

  @container (max-width: 760px) {
    .overview {
      grid-template-columns: 1fr;
    }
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
    gap: var(--s-3);
  }

  .card {
    gap: var(--s-4);
    padding: var(--s-4) var(--s-5);
    border: 1px solid var(--line);
    border-radius: var(--radius-control);
    background: var(--surface-2);
  }

  .card header {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: var(--s-1) var(--s-3);
    font-size: var(--fs-sm);
  }

  .vs {
    margin-left: auto;
    font-size: var(--fs-md);
  }

  h3 {
    font-size: var(--fs-md);
    font-weight: 600;
  }

  h4 {
    margin-top: var(--s-1);
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 600;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 9px;
    border-radius: 999px;
    background: var(--hover);
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .chip b {
    color: var(--text);
    font-weight: 600;
  }

  .chip.pb {
    background: color-mix(in srgb, var(--pb) 14%, transparent);
    color: var(--pb);
  }

  .chip.pb b {
    color: var(--pb);
  }

  .insights {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    margin: 0;
    padding: 0;
    list-style: none;
    max-width: 78ch;
  }

  .insights li {
    display: flex;
    align-items: baseline;
    gap: var(--s-3);
    line-height: 1.45;
  }

  .insights li i {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
    background: var(--faint);
    transform: translateY(-1px);
  }

  .insights li.good i {
    background: var(--ok);
  }

  .insights li.bad i {
    background: var(--danger);
  }

  .bars {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: 3px;
    height: 100px;
  }

  .bar {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    gap: 4px;
    min-width: 0;
    color: var(--faint);
    font-size: var(--fs-xs);
  }

  .bar i {
    width: 100%;
    min-height: 2px;
    border-radius: 3px 3px 1px 1px;
    background: color-mix(in srgb, var(--accent) 75%, transparent);
  }

  .bar span {
    flex: none;
    height: 1.4em;
    line-height: 1.4;
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 8px 10px;
    text-align: right;
    font-weight: 400;
    white-space: nowrap;
  }

  thead th {
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  tbody th {
    padding-left: 0;
    text-align: left;
    color: var(--muted);
  }

  tbody tr {
    border-top: 1px solid var(--line);
  }

  td:last-child {
    padding-right: 0;
  }

  .strong {
    font-weight: 600;
  }

  .history td {
    padding-block: 5px;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  tr.history {
    border-top-color: transparent;
  }

  .meter {
    width: 22%;
    padding-inline: 0;
  }

  .meter i {
    display: block;
    height: 6px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--accent) 60%, transparent);
  }

  .plot {
    height: 300px;
    display: flex;
  }

  .ranges {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-3) var(--s-8);
  }

  .ranges label {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    color: var(--faint);
  }

  .ranges b {
    width: 1.2em;
    color: var(--text);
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
    max-width: 860px;
  }

  .year i {
    aspect-ratio: 1;
    border-radius: 3px;
    background: color-mix(in srgb, var(--accent) calc(var(--level) * 100%), var(--hover));
  }

  .year i.future {
    background: transparent;
  }

  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);
    gap: var(--s-6);
  }
</style>
