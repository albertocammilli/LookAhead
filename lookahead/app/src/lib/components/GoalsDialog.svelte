<script lang="ts">
  // Obiettivi: crearne uno nuovo, vedere quelli in corso e l'archivio (completati e scaduti).
  import { app } from "$lib/app.svelte";
  import type { GoalForm, GoalView } from "$lib/api";
  import type { TextKey } from "$lib/i18n";

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  let page = $state<"new" | "active" | "archive">(app.goals.some((g) => g.place !== "archive") ? "active" : "new");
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
</script>

{#snippet row(goal: GoalView)}
  <li class:missed={goal.place === "missed"}>
    <div class="line">
      <strong>{goal.title}</strong>
      <span class="muted num">{goal.place === "missed" ? app.t("goalMissed") : goal.countdown}</span>
    </div>
    <span class="muted small">{goal.scope}{goal.place === "archive" ? "  ·  " + goal.archive : goal.progress ? "  ·  " + goal.progress : ""}</span>
    {#if goal.fraction !== null}
      <div class="bar"><i style:width="{Math.round(goal.fraction * 100)}%" class:full={goal.fraction >= 1}></i></div>
    {/if}
    <div class="buttons">
      {#if goal.place === "active" && !goal.measurable}
        <button onclick={() => app.goalAction("done", goal)}>{app.t("goalDone")}</button>
      {/if}
      {#if goal.place === "missed"}
        <button onclick={() => app.goalAction("archive", goal)}>{app.t("goalClose")}</button>
      {/if}
      <button onclick={() => app.goalAction("restart", goal)}>{app.t(goal.place === "active" ? "goalRestart" : "goalRetry")}</button>
      <button class="ghost danger" onclick={() => app.goalAction("delete", goal)}>{app.t("delete")}</button>
    </div>
  </li>
{/snippet}

<dialog bind:this={dialog} onclose={() => (app.showGoals = false)}>
  <header>
    <h2>{app.t("goals")}</h2>
    <div class="pages">
      <button class="ghost" class:on={page === "active"} onclick={() => (page = "active")}>{app.t("goalsActive")} · {active.length}</button>
      <button class="ghost" class:on={page === "new"} onclick={() => (page = "new")}>{app.t("goalNew")}</button>
      <button class="ghost" class:on={page === "archive"} onclick={() => (page = "archive")}>{app.t("goalsArchive")} · {archive.length}</button>
    </div>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("close")}</button>
  </header>

  <div class="body">
    {#if page === "new"}
      <form onsubmit={create}>
        <label>
          <span>{app.t("goalKind")}</span>
          <select bind:value={form.kind}>
            {#each KINDS as kind (kind)}<option value={kind}>{app.t(`goalKind_${kind}` as TextKey)}</option>{/each}
          </select>
        </label>
        <p class="muted small">{app.t(`goalHint_${form.kind}` as TextKey)}</p>
        {#if form.kind === "text"}
          <label><span>{app.t("goalText")}</span><input type="text" bind:value={form.text} /></label>
        {/if}
        <label>
          <span>{app.t("event")}</span>
          <select bind:value={form.event}>
            <option value="">{app.t("allEvents")}</option>
            {#each app.boot?.events ?? [] as event (event.id)}<option value={event.id}>{event.name}</option>{/each}
          </select>
        </label>
        {#if form.event && form.event === app.session?.info.event}
          <label class="check"><input type="checkbox" bind:checked={form.session_only} /><span>{app.t("goalSessionOnly", app.session.info.name)}</span></label>
        {/if}
        {#if hasMetric}
          <label>
            <span>{app.t("goalMetric")}</span>
            <select bind:value={form.metric}>
              {#each metrics as metric (metric)}<option value={metric}>{metric === "single" ? app.t("single") : metric}</option>{/each}
            </select>
          </label>
        {/if}
        {#if hasTarget}
          <label><span>{app.t("goalTarget")}</span><input type="text" bind:value={form.target} placeholder={form.kind === "record" || form.kind === "daymean" ? "15.00" : app.t("optional")} /></label>
        {/if}
        {#if hasCount}
          <label><span>{countLabel}</span><input type="number" min="1" bind:value={form.count} /></label>
        {/if}
        {#if hasDays}
          <label><span>{app.t("goalDays")}</span><input type="number" min="1" bind:value={form.days} /></label>
          <label class="check"><input type="checkbox" bind:checked={form.consecutive} /><span>{app.t("goalConsecutive")}</span></label>
        {/if}
        {#if form.kind === "success"}
          <label><span>{app.t("goalPct")}</span><input type="number" min="1" max="100" bind:value={form.pct} /></label>
        {/if}
        <label>
          <span>{app.t("goalPeriod")}</span>
          <select bind:value={form.period}>
            <option value="day">{app.t("goalPeriod_day")}</option>
            <option value="week">{app.t("goalPeriod_week")}</option>
            <option value="month">{app.t("goalPeriod_month")}</option>
            <option value="duration">{app.t("goalPeriod_duration")}</option>
          </select>
        </label>
        {#if form.period === "duration"}
          <label><span>{app.t("goalDaysLong")}</span><input type="number" min="0.1" step="any" bind:value={form.days_long} /></label>
        {/if}
        {#if error}<p class="error">{error}</p>{/if}
        <footer><button type="submit" class="primary">{app.t("goalCreate")}</button></footer>
      </form>
    {:else}
      {@const list = page === "active" ? active : archive}
      {#if list.length}
        <ul>
          {#each list as goal (goal.id)}{@render row(goal)}{/each}
        </ul>
      {:else}
        <p class="muted empty">{app.t(page === "active" ? "goalsNone" : "goalsArchiveNone")}</p>
      {/if}
    {/if}
  </div>
</dialog>

<style>
  dialog {
    width: min(620px, calc(100vw - 48px));
    height: min(680px, calc(100vh - 48px));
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
    gap: 2px;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 20px 20px;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 36px;
  }

  label.check {
    justify-content: flex-start;
    gap: 10px;
  }

  label input[type="text"],
  label input[type="number"],
  label select {
    width: 260px;
  }

  .small {
    font-size: 12px;
  }

  p {
    margin: 0;
  }

  .error {
    color: var(--danger);
    font-weight: 600;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    margin-top: 8px;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
    background: var(--surface-2);
  }

  li.missed {
    border-color: var(--danger);
  }

  .line {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }

  .line strong {
    overflow-wrap: anywhere;
  }

  .line span {
    white-space: nowrap;
  }

  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface);
    overflow: hidden;
  }

  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width var(--normal) var(--ease-out);
  }

  .bar i.full {
    background: var(--ok);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }

  .buttons button {
    padding: 3px 9px;
    font-size: 12px;
  }

  .empty {
    padding: 40px 0;
    text-align: center;
  }
</style>
