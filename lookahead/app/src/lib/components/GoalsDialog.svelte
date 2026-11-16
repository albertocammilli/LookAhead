<script lang="ts">
  // Obiettivi: crearne uno nuovo, vedere quelli in corso e l'archivio (completati e scaduti).
  import { tick } from "svelte";
  import { app } from "$lib/app.svelte";
  import type { GoalForm, GoalView } from "$lib/api";
  import type { TextKey } from "$lib/i18n";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

  type Page = "new" | "active" | "archive";

  let shell = $state<Dialog>();
  let page = $state<Page>(app.goals.some((g) => g.place !== "archive") ? "active" : "new");
  let error = $state("");
  let form = $state<GoalForm>({
    kind: "count",
    text: "",
    event: app.session?.info.event ?? "",
    session_only: false,
    period: "week",
    days_long: 7,
    metric: "single",
    target: "",
    count: 10,
    days: 3,
    consecutive: false,
    pct: 80,
  });

  const KINDS = ["count", "record", "pb", "streak", "daily", "daymean", "success", "text"];
  const PERIODS = ["day", "week", "month", "duration"];
  const metrics = $derived(["single", "mo3", ...((app.settings.stats_averages as number[]) ?? []).map((n) => `ao${n}`)]);
  const hasMetric = $derived(["record", "count", "pb"].includes(form.kind));
  const hasTarget = $derived(form.kind !== "pb" && form.kind !== "text");
  const hasCount = $derived(["count", "streak", "daily", "daymean", "success"].includes(form.kind));
  const hasDays = $derived(form.kind === "daily" || form.kind === "daymean");

  const active = $derived(app.goals.filter((g) => g.place !== "archive"));
  const archive = $derived(app.goals.filter((g) => g.place === "archive").reverse());

  function create(e: Event) {
    e.preventDefault();
    app
      .addGoal({ ...form })
      .then(() => {
        error = "";
        form.text = "";
        page = "active";
      })
      .catch((message) => (error = String(message)));
  }

  const countLabel = $derived(
    app.t(
      ({ count: "goalCountTimes", streak: "goalCountRow", daily: "goalCountDaily", daymean: "goalCountAtLeast", success: "goalCountAttempts" } as Record<string, TextKey>)[form.kind] ?? "goalCountTimes",
    ),
  );

  // un menu solo per tutte le righe: le voci sono quelle dell'obiettivo su cui si apre
  let menu = $state<Menu>();
  let menuGoal = $state<GoalView | null>(null);
  const menuItems = $derived.by(() => {
    const goal = menuGoal;
    if (!goal) return [];
    const items: MenuItem[] = [];
    if (goal.place === "missed") items.push({ label: app.t("goalClose"), icon: "x", onpick: () => app.goalAction("archive", goal) });
    items.push({ label: app.t(goal.place === "active" ? "goalRestart" : "goalRetry"), icon: "refresh", onpick: () => app.goalAction("restart", goal) });
    items.push({ separator: true });
    items.push({ label: app.t("delete"), icon: "trash", danger: true, onpick: () => app.goalAction("delete", goal) });
    return items;
  });

  async function openMenu(anchor: HTMLElement, goal: GoalView) {
    menuGoal = goal;
    await tick();
    menu?.open(anchor, { align: "end" });
  }
</script>

{#snippet row(goal: GoalView)}
  <li>
    <div class="line">
      <strong>{goal.title}</strong>
      <span class="when num" class:missed={goal.place === "missed"}>{goal.place === "missed" ? app.t("goalMissed") : goal.countdown}</span>
      {#if goal.place === "active" && !goal.measurable}
        <button class="small" onclick={() => app.goalAction("done", goal)}><Icon name="check" size={13} />{app.t("goalDone")}</button>
      {/if}
      <button class="icon-btn small" aria-haspopup="menu" aria-label={app.t("goalActions")} title={app.t("goalActions")} onclick={(e) => openMenu(e.currentTarget, goal)}><Icon name="more" size={16} /></button>
    </div>
    <span class="meta">{goal.scope}{goal.place === "archive" ? " · " + goal.archive : goal.progress ? " · " + goal.progress : ""}</span>
    {#if goal.fraction !== null}
      <div class="bar"><i style:transform="scaleX({Math.max(0, Math.min(1, goal.fraction))})" class:full={goal.fraction >= 1}></i></div>
    {/if}
  </li>
{/snippet}

<Dialog bind:this={shell} title={app.t("goals")} icon="target" width={640} onclose={() => (app.showGoals = false)}>
  {#snippet footer()}
    {#if page === "new"}
      <button type="submit" form="goal-form" class="primary">{app.t("goalCreate")}</button>
    {:else}
      <button onclick={() => shell?.close()}>{app.t("close")}</button>
    {/if}
  {/snippet}

  {#snippet head()}
    <div class="pages">
      <Segmented
        small
        value={page}
        label={app.t("goals")}
        options={[
          { value: "active", label: `${app.t("goalsActive")} · ${active.length}` },
          { value: "new", label: app.t("goalNew") },
          { value: "archive", label: `${app.t("goalsArchive")} · ${archive.length}` },
        ]}
        onchange={(value) => (page = value as Page)}
      />
    </div>
  {/snippet}

  <div class="page">
    {#if page === "new"}
      <form id="goal-form" onsubmit={create}>
        <div class="row">
          <div class="text">
            <span>{app.t("goalKind")}</span>
            <small>{app.t(`goalHint_${form.kind}` as TextKey)}</small>
          </div>
          <div class="control wide">
            <Select value={form.kind} label={app.t("goalKind")} options={KINDS.map((kind) => ({ value: kind, label: app.t(`goalKind_${kind}` as TextKey) }))} onchange={(value) => (form.kind = value)} />
          </div>
        </div>
        {#if form.kind === "text"}
          <label class="row">
            <span class="text">{app.t("goalText")}</span>
            <span class="control wide"><input type="text" bind:value={form.text} /></span>
          </label>
        {/if}
        <div class="row">
          <span class="text">{app.t("event")}</span>
          <div class="control wide">
            <Select
              value={form.event}
              label={app.t("event")}
              options={[{ value: "", label: app.t("allEvents") }, ...(app.boot?.events ?? []).map((event) => ({ value: event.id, label: event.name }))]}
              onchange={(value) => (form.event = value)}
            />
          </div>
        </div>
        {#if form.event && form.event === app.session?.info.event}
          <label class="row">
            <span class="text">{app.t("goalSessionOnly", app.session.info.name)}</span>
            <span class="control"><input class="switch" type="checkbox" bind:checked={form.session_only} /></span>
          </label>
        {/if}
        {#if hasMetric}
          <div class="row">
            <span class="text">{app.t("goalMetric")}</span>
            <div class="control wide">
              <Select value={form.metric} label={app.t("goalMetric")} options={metrics.map((metric) => ({ value: metric, label: metric === "single" ? app.t("single") : metric }))} onchange={(value) => (form.metric = value)} />
            </div>
          </div>
        {/if}
        {#if hasTarget}
          <label class="row">
            <span class="text">{app.t("goalTarget")}</span>
            <span class="control"><input class="short num" type="text" bind:value={form.target} placeholder={form.kind === "record" || form.kind === "daymean" ? "15.00" : app.t("optional")} /></span>
          </label>
        {/if}
        {#if hasCount}
          <label class="row">
            <span class="text">{countLabel}</span>
            <span class="control"><input class="num" type="number" min="1" bind:value={form.count} /></span>
          </label>
        {/if}
        {#if hasDays}
          <label class="row">
            <span class="text">{app.t("goalDays")}</span>
            <span class="control"><input class="num" type="number" min="1" bind:value={form.days} /></span>
          </label>
          <label class="row">
            <span class="text">{app.t("goalConsecutive")}</span>
            <span class="control"><input class="switch" type="checkbox" bind:checked={form.consecutive} /></span>
          </label>
        {/if}
        {#if form.kind === "success"}
          <label class="row">
            <span class="text">{app.t("goalPct")}</span>
            <span class="control"><input class="num" type="number" min="1" max="100" bind:value={form.pct} /></span>
          </label>
        {/if}
        <div class="row">
          <span class="text">{app.t("goalPeriod")}</span>
          <div class="control wide">
            <Select value={form.period} label={app.t("goalPeriod")} options={PERIODS.map((period) => ({ value: period, label: app.t(`goalPeriod_${period}` as TextKey) }))} onchange={(value) => (form.period = value)} />
          </div>
        </div>
        {#if form.period === "duration"}
          <label class="row">
            <span class="text">{app.t("goalDaysLong")}</span>
            <span class="control"><input class="num" type="number" min="0.1" step="any" bind:value={form.days_long} /></span>
          </label>
        {/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
      </form>
    {:else}
      {@const list = page === "active" ? active : archive}
      {#if list.length}
        <ul>
          {#each list as goal (goal.id)}{@render row(goal)}{/each}
        </ul>
      {:else}
        <div class="empty">
          <span class="muted">{app.t(page === "active" ? "goalsNone" : "goalsArchiveNone")}</span>
          {#if page === "active"}
            <button class="small" onclick={() => (page = "new")}><Icon name="plus" size={13} />{app.t("goalNew")}</button>
          {/if}
        </div>
      {/if}
    {/if}
  </div>
  <Menu bind:this={menu} items={menuItems} label={app.t("goalActions")} />
</Dialog>

<style>
  .pages {
    width: 330px;
    max-width: 60%;
  }

  /* le tre pagine hanno la stessa altezza minima: cambiando pagina la finestra non salta */
  .page {
    display: flex;
    flex-direction: column;
    min-height: min(380px, 50vh);
    padding-top: var(--s-2);
  }

  /* -- nuovo obiettivo: etichetta a sinistra, controllo a destra -- */

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-5);
    min-height: 46px;
    padding: 6px 0;
  }

  .row + .row {
    border-top: 1px solid color-mix(in srgb, var(--line) 55%, transparent);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1 1 200px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .text small {
    max-width: 44ch;
    color: var(--muted);
    font-size: var(--fs-sm);
    line-height: 1.35;
  }

  .control {
    display: flex;
    justify-content: flex-end;
    flex: none;
    min-width: 0;
  }

  .control.wide {
    width: 240px;
  }

  .control.wide :global(.select),
  .control.wide input {
    width: 100%;
  }

  input[type="number"],
  input.short {
    width: 96px;
  }

  .error {
    margin-top: var(--s-3);
    color: var(--danger);
    font-size: var(--fs-md);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  /* -- elenco -- */

  ul {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    padding: var(--s-3) 0;
  }

  li + li {
    border-top: 1px solid var(--line);
  }

  /* con un titolo su più righe scadenza e pulsanti restano all'altezza della prima */
  .line {
    display: flex;
    align-items: flex-start;
    gap: var(--s-2);
  }

  .line strong {
    flex: 1;
    min-width: 0;
    padding: 2px 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .when {
    display: flex;
    align-items: center;
    flex: none;
    min-height: 26px;
    margin-right: var(--s-1);
    color: var(--muted);
    font-size: var(--fs-sm);
    white-space: nowrap;
  }

  .when.missed {
    color: var(--danger);
  }

  .meta {
    color: var(--muted);
    font-size: var(--fs-sm);
    overflow-wrap: anywhere;
  }

  .bar {
    height: 6px;
    margin-top: var(--s-1);
    border-radius: 3px;
    background: var(--hover);
    overflow: hidden;
  }

  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform var(--normal) var(--ease-out);
  }

  .bar i.full {
    background: var(--ok);
  }
</style>
