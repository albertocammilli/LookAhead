<script lang="ts">
  // Le finestre della gara: preparazione del turno, conferma del tentativo, foglio del
  // risultato e storico. Ne è aperta una alla volta.
  import { app } from "$lib/app.svelte";
  import { api, type RoundDefaults, type RoundSummary } from "$lib/api";
  import { dateText } from "$lib/i18n";
  import { scorecardPng, scorecardSvg } from "$lib/scorecard";

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    void [app.roundSetup, app.round?.pending, app.roundResult, app.roundHistory];
    if (dialog && !dialog.open) dialog.showModal();
  });

  // -- preparazione ---------------------------------------------------------------------------------

  let defaults = $state<RoundDefaults | null>(null);
  let form = $state({ event: "", cutoff: "", limit: "", name: "", round_name: "", competitor: "", group: "", competitor_id: "", target: "" });
  let error = $state("");

  function loadDefaults(event: string) {
    api
      .roundDefaults(event)
      .then((d) => {
        defaults = d;
        form.event = d.event;
        form.cutoff = d.cutoff;
        form.limit = d.limit;
      })
      .catch(app.fail);
  }

  $effect(() => {
    if (app.roundSetup && !form.event) {
      form.name = app.t("roundNameDefault");
      form.round_name = app.t("roundRoundDefault");
      loadDefaults(app.roundSetup);
    }
  });

  function start(e: Event) {
    e.preventDefault();
    api
      .startRound({ ...form })
      .then((view) => {
        app.round = view;
        app.display = { text: app.settings.millis ? "0.000" : "0.00", tone: "timer_idle" };
        app.roundSetup = null;
      })
      .catch((message) => (error = String(message)));
  }

  // -- foglio ---------------------------------------------------------------------------------------

  const labels = $derived({
    event: app.t("event"),
    round: app.t("roundRound"),
    group: app.t("roundGroup"),
    id: app.t("roundId"),
    competitor: app.t("roundCompetitor"),
    attempt: app.t("roundAttempt"),
    result: app.t("roundResult"),
    cutoff: "Cutoff",
    limit: app.t("roundLimit"),
    best: app.t("best"),
    average: app.t("average"),
    extra: app.t("roundExtra"),
    none: app.t("roundNone"),
    date: app.t("date"),
  });
  const sheetOf = (round: RoundSummary) => scorecardSvg(round, labels, dateText(app.lang, round.date));

  function download(round: RoundSummary) {
    scorecardPng(sheetOf(round))
      .then((bytes) => api.saveDownload(`${round.name} ${round.event_name} ${round.round_name}.png`, bytes))
      .then((path) => app.notify(app.t("savedTo", path)))
      .catch(app.fail);
  }

  function copy(round: RoundSummary) {
    navigator.clipboard.writeText(round.line).then(() => app.notify(app.t("copied")));
  }

  function closeAll() {
    app.roundSetup = null;
    app.roundResult = null;
    app.roundHistory = null;
    form.event = "";
    error = "";
  }

  // la conferma del tentativo non si chiude con Esc: va confermata
  function onCancel(e: Event) {
    if (app.round?.pending) e.preventDefault();
  }
</script>

<dialog bind:this={dialog} class:wide={Boolean(app.roundResult || app.roundHistory)} oncancel={onCancel} onclose={closeAll}>
  {#if app.round?.pending}
    {@const pending = app.round.pending}
    <div class="box">
      <h2>{app.t("roundAttemptOf", app.round.label, app.round.total)}</h2>
      <p class="muted">{app.t("roundJudge")}</p>
      <div class="time num" class:dnf={pending.time === "DNF"}>{pending.time}</div>
      <p class="muted center">
        {#if pending.over_limit}{app.t("roundOverLimit")}{/if}
        {#if !pending.raw}{app.t("roundNoTime")}{/if}
        {#if pending.raw && pending.pen !== -1}{app.t("rawTime")} {pending.raw}{/if}
      </p>
      <div class="penalties">
        <button class:on={pending.pen === 0} disabled={!pending.raw} onclick={() => app.roundPenalty(0)}>{app.t("roundNoPenalty")}</button>
        <button class:on={pending.pen === 2000} disabled={!pending.raw} onclick={() => app.roundPenalty(2000)}>+2</button>
        <button class:on={pending.pen === -1} onclick={() => app.roundPenalty(-1)}>DNF</button>
      </div>
      <footer>
        <span class="grow"></span>
        <!-- svelte-ignore a11y_autofocus -->
        <button class="primary" autofocus onclick={() => app.roundConfirm()}>{app.t("confirm")}</button>
      </footer>
    </div>
  {:else if app.roundResult}
    {@const round = app.roundResult}
    <div class="box">
      <header>
        <div>
          <h2>{round.name} · {round.event_name}</h2>
          <p class="muted">{round.round_name} · {dateText(app.lang, round.date)}</p>
        </div>
        <div class="main">
          <span class="muted">{round.format === "ao5" ? "ao5" : app.t("roundBestOf3")}</span>
          <strong class="num">{round.format === "ao5" ? round.average : round.best}</strong>
        </div>
      </header>
      <!-- eslint-disable-next-line svelte/no-at-html-tags -->
      <div class="sheet">{@html sheetOf(round)}</div>
      <p class="muted line selectable">{round.line}</p>
      <footer>
        <button onclick={() => copy(round)}>{app.t("copyText")}</button>
        <button onclick={() => download(round)}>{app.t("downloadPng")}</button>
        <button onclick={() => window.print()}>{app.t("printPdf")}</button>
        <span class="grow"></span>
        {#if app.roundHistory}<button class="ghost" onclick={() => (app.roundResult = null)}>{app.t("back")}</button>{/if}
        <button class="primary" onclick={() => dialog?.close()}>{app.t("close")}</button>
      </footer>
    </div>
  {:else if app.roundHistory}
    <div class="box">
      <h2>{app.t("roundHistory")}</h2>
      {#if app.roundHistory.length}
        <div class="history">
          <table class="num">
            <thead>
              <tr><th>{app.t("date")}</th><th>{app.t("event")}</th><th>{app.t("competition")}</th><th>{app.t("roundRound")}</th><th>{app.t("best")}</th><th>{app.t("average")}</th><th></th></tr>
            </thead>
            <tbody>
              {#each app.roundHistory as round (round.id)}
                <tr>
                  <td>{dateText(app.lang, round.date)}</td>
                  <td>{round.event_name}</td>
                  <td class="name">{round.name}</td>
                  <td class="name">{round.round_name}</td>
                  <td>{round.best}</td>
                  <td>{round.format === "ao5" ? round.average : ""}</td>
                  <td class="actions">
                    <button onclick={() => (app.roundResult = round)}>{app.t("roundOpenSheet")}</button>
                    <button class="ghost danger" onclick={() => app.deleteRound(round)}>{app.t("delete")}</button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <p class="muted empty-history">{app.t("roundHistoryEmpty")}</p>
      {/if}
      <footer>
        <span class="grow"></span>
        <button class="primary" onclick={() => dialog?.close()}>{app.t("close")}</button>
      </footer>
    </div>
  {:else if app.roundSetup && defaults}
    <form class="box" onsubmit={start}>
      <h2>{app.t("roundNew")}</h2>
      <p class="muted">{app.t(defaults.format === "bo3" ? "roundFormatBo3" : "roundFormatAo5")} {app.t("roundHow")}</p>
      <label>
        <span>{app.t("event")}</span>
        <select value={form.event} onchange={(e) => loadDefaults(e.currentTarget.value)}>
          {#each app.boot?.events ?? [] as event (event.id)}<option value={event.id}>{event.name}</option>{/each}
        </select>
      </label>
      <h3>{app.t("roundRules")}</h3>
      <label><span>Cutoff</span><input type="text" bind:value={form.cutoff} placeholder={app.t("roundNone")} /></label>
      <p class="muted note">{app.t(defaults.cutoff_attempts > 1 ? "roundCutoffHintMany" : "roundCutoffHintOne", defaults.cutoff_attempts)}</p>
      <label><span>{app.t("roundLimit")}</span><input type="text" bind:value={form.limit} placeholder={app.t("roundNone")} /></label>
      <p class="muted note">{app.t("roundLimitHint")}</p>
      <h3>{app.t("roundWho")}</h3>
      <label><span>{app.t("competition")}</span><input type="text" bind:value={form.name} /></label>
      <label><span>{app.t("roundRound")}</span><input type="text" bind:value={form.round_name} /></label>
      <label><span>{app.t("roundCompetitor")}</span><input type="text" bind:value={form.competitor} /></label>
      <label><span>{app.t("roundGroup")}</span><input type="text" bind:value={form.group} placeholder={app.t("optional")} /></label>
      <label><span>{app.t("roundId")}</span><input type="text" bind:value={form.competitor_id} placeholder={app.t("optional")} /></label>
      {#if defaults.format === "ao5"}
        <label><span>{app.t("roundTarget")}</span><input type="text" bind:value={form.target} placeholder={defaults.target_hint || "12.00"} /></label>
        <p class="muted note">{app.t("roundTargetHint")}</p>
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
      <footer>
        <button type="button" class="ghost" onclick={() => app.openRoundHistory()}>{app.t("roundHistory")}</button>
        <span class="grow"></span>
        <button type="button" class="ghost" onclick={() => dialog?.close()}>{app.t("cancel")}</button>
        <button type="submit" class="primary">{app.t("roundStart")}</button>
      </footer>
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: min(500px, calc(100vw - 48px));
    padding: 0;
  }

  dialog.wide {
    width: min(760px, calc(100vw - 48px));
  }

  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: calc(100vh - 50px);
    padding: 20px;
    overflow-y: auto;
  }

  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }

  .main {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 12px;
  }

  .main strong {
    font-size: 26px;
    line-height: 1.1;
  }

  h2 {
    margin: 0;
    font-size: 18px;
  }

  h3 {
    margin: 10px 0 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  p {
    margin: 0;
  }

  .center {
    min-height: 20px;
    text-align: center;
  }

  .note {
    font-size: 12px;
  }

  .error {
    color: var(--danger);
    font-weight: 600;
  }

  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 36px;
  }

  label input,
  label select {
    width: 240px;
  }

  .time {
    padding: 12px 0 0;
    font-family: var(--font-display);
    font-size: 64px;
    font-weight: 600;
    line-height: 1;
    text-align: center;
  }

  .time.dnf {
    color: var(--danger);
  }

  .penalties {
    display: grid;
    grid-template-columns: 2fr 1fr 1fr;
    gap: 8px;
  }

  .penalties button {
    min-height: 36px;
  }

  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }

  .grow {
    flex: 1;
  }

  .sheet {
    align-self: center;
    width: min(100%, 460px);
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
    overflow: hidden;
    line-height: 0;
  }

  .sheet :global(svg) {
    width: 100%;
    height: auto;
  }

  .line {
    font-size: 12px;
    overflow-wrap: anywhere;
  }

  .selectable {
    user-select: text;
  }

  .history {
    max-height: 420px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  th,
  td {
    padding: 6px 10px;
    text-align: left;
    white-space: nowrap;
  }

  th {
    color: var(--faint);
    font-size: 12px;
    font-weight: 400;
  }

  tbody tr {
    border-top: 1px solid var(--line);
  }

  .name {
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .actions {
    text-align: right;
  }

  .actions button {
    padding: 3px 8px;
    font-size: 12px;
  }

  .empty-history {
    padding: 32px 0;
    text-align: center;
  }

  /* in stampa resta solo il foglio */
  @media print {
    dialog {
      position: static;
      width: auto;
      max-height: none;
      border: 0;
      box-shadow: none;
      background: #fff;
    }

    .box > :not(.sheet) {
      display: none;
    }

    .sheet {
      width: 100%;
      border: 0;
    }
  }
</style>
