<script lang="ts">
  // Le finestre della gara: preparazione del turno, conferma del tentativo, foglio del
  // risultato e storico. Ne è aperta una alla volta, dentro lo stesso guscio.
  import { app } from "$lib/app.svelte";
  import { api, type RoundDefaults, type RoundSummary } from "$lib/api";
  import { dateText } from "$lib/i18n";
  import { scorecardPdf, scorecardPng, scorecardSvg } from "$lib/scorecard";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Menu from "./Menu.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

  let shell = $state<Dialog>();

  // -- preparazione ---------------------------------------------------------------------------------

  let defaults = $state<RoundDefaults | null>(null);
  let form = $state({ event: "", cutoff: "", limit: "", name: "", round_name: "", competitor: "", group: "", competitor_id: "", target: "" });
  let error = $state("");
  /** I dati che finiscono solo sul foglio (gara, turno, concorrente) stanno dietro un'apertura. */
  let details = $state(false);

  function loadDefaults(event: string) {
    api
      .roundDefaults(event)
      .then((d) => {
        defaults = d;
        form.event = d.event;
        form.cutoff = d.cutoff;
        form.limit = d.limit;
        // il nome del profilo è la proposta per il concorrente, finché non se ne scrive un altro
        if (!form.competitor) form.competitor = d.competitor ?? "";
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
        // la finestra esce e, uscita, azzera la preparazione (closeAll)
        if (shell) shell.close();
        else app.roundSetup = null;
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

  /** Il foglio come PDF vero (vettoriale, A4) nella cartella Download. */
  function downloadPdf(round: RoundSummary) {
    api
      .saveDownload(`${round.name} ${round.event_name} ${round.round_name}.pdf`, scorecardPdf(round, labels, dateText(app.lang, round.date)))
      .then((path) => app.notify(app.t("savedTo", path)))
      .catch(app.fail);
  }

  function copy(round: RoundSummary) {
    navigator.clipboard.writeText(round.line).then(() => app.notify(app.t("copied")));
  }

  let saveMenu = $state<Menu>();
  const saveItems = $derived.by(() => {
    const round = app.roundResult;
    if (!round) return [];
    return [
      { label: app.t("downloadPng"), icon: "image" as const, onpick: () => download(round) },
      { label: app.t("downloadPdf"), icon: "file" as const, onpick: () => downloadPdf(round) },
      { label: app.t("printPdf"), icon: "printer" as const, onpick: () => window.print() },
    ];
  });

  function closeAll() {
    app.roundSetup = null;
    app.roundResult = null;
    app.roundHistory = null;
    form.event = "";
    error = "";
  }

  // -- quale finestra ---------------------------------------------------------------------------------

  // la conferma del tentativo viene prima di tutto e non si chiude: va confermata
  const view = $derived(app.round?.pending ? "pending" : app.roundResult ? "result" : app.roundHistory ? "history" : app.roundSetup && defaults ? "setup" : "");

  const title = $derived.by(() => {
    if (view === "pending" && app.round) return app.t("roundAttemptOf", app.round.label, app.round.total);
    if (view === "result" && app.roundResult) return `${app.roundResult.name} · ${app.roundResult.event_name}`;
    if (view === "history") return app.t("roundHistory");
    return app.t("roundNew");
  });
  const subtitle = $derived.by(() => {
    if (view === "pending") return app.t("roundJudge");
    if (view === "result" && app.roundResult) return `${app.roundResult.round_name} · ${dateText(app.lang, app.roundResult.date)}`;
    if (view === "setup" && defaults) return app.t(defaults.format === "bo3" ? "roundFormatBo3" : "roundFormatAo5");
    return "";
  });
</script>

{#if view}
  <Dialog
    bind:this={shell}
    {title}
    {subtitle}
    icon={view === "history" ? "history" : view === "pending" ? "timer" : "trophy"}
    width={view === "result" || view === "history" ? 760 : 560}
    locked={view === "pending"}
    onclose={closeAll}
  >
    {#snippet head()}
      {#if view === "result" && app.roundResult}
        {@const round = app.roundResult}
        <div class="main">
          <span>{round.format === "ao5" ? "ao5" : app.t("roundBestOf3")}</span>
          <strong class="num">{round.format === "ao5" ? round.average : round.best}</strong>
        </div>
      {/if}
    {/snippet}

    {#if view === "pending" && app.round?.pending}
      {@const pending = app.round.pending}
      <div class="attempt">
        <div class="time num" class:dnf={pending.time === "DNF"}>{pending.time}</div>
        <p class="note num">
          {#if pending.over_limit}{app.t("roundOverLimit")}{/if}
          {#if !pending.raw}{app.t("roundNoTime")}{/if}
          {#if pending.raw && pending.pen !== -1}{app.t("rawTime")} {pending.raw}{/if}
        </p>
        <!-- senza un tempo del timer il tentativo resta DNF: niente da scegliere -->
        {#if pending.raw}
          <Segmented
            value={String(pending.pen)}
            label={app.t("roundResult")}
            options={[
              { value: "0", label: app.t("roundNoPenalty") },
              { value: "2000", label: "+2" },
              { value: "-1", label: "DNF" },
            ]}
            onchange={(value) => app.roundPenalty(Number(value))}
          />
        {/if}
      </div>
    {:else if view === "result" && app.roundResult}
      {@const round = app.roundResult}
      <!-- eslint-disable-next-line svelte/no-at-html-tags -->
      <div class="sheet round-print">{@html sheetOf(round)}</div>
      <Menu bind:this={saveMenu} items={saveItems} label={app.t("roundSaveSheet")} />
    {:else if view === "history" && app.roundHistory}
      {#if app.roundHistory.length}
        <table class="num">
          <thead>
            <tr><th>{app.t("date")}</th><th>{app.t("event")}</th><th>{app.t("competition")}</th><th>{app.t("roundRound")}</th><th class="n">{app.t("best")}</th><th class="n">{app.t("average")}</th><th></th></tr>
          </thead>
          <tbody>
            {#each app.roundHistory as round (round.id)}
              <tr>
                <td class="muted">{dateText(app.lang, round.date)}</td>
                <td>{round.event_name}</td>
                <td class="name" title={round.name}>{round.name}</td>
                <td class="name" title={round.round_name}>{round.round_name}</td>
                <td class="n">{round.best}</td>
                <td class="n strong">{round.format === "ao5" ? round.average : ""}</td>
                <td class="actions">
                  <span>
                    <button class="small" onclick={() => (app.roundResult = round)}>{app.t("roundOpenSheet")}</button>
                    <button class="icon-btn small danger" aria-label={app.t("delete")} title={app.t("delete")} onclick={() => app.deleteRound(round)}><Icon name="trash" size={14} /></button>
                  </span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <div class="empty"><span class="muted">{app.t("roundHistoryEmpty")}</span></div>
      {/if}
    {:else if view === "setup" && defaults}
      <form id="round-form" onsubmit={start}>
        <div class="row">
          <span class="text">{app.t("event")}</span>
          <div class="control wide">
            <Select value={form.event} label={app.t("event")} icon="cube" options={(app.boot?.events ?? []).map((event) => ({ value: event.id, label: event.name }))} onchange={(value) => loadDefaults(value)} />
          </div>
        </div>
        <label class="row">
          <span class="text">
            <span>Cutoff</span>
            <small>{app.t(defaults.cutoff_attempts > 1 ? "roundCutoffHintMany" : "roundCutoffHintOne", defaults.cutoff_attempts)}</small>
          </span>
          <span class="control"><input class="num" type="text" bind:value={form.cutoff} placeholder={app.t("roundNone")} /></span>
        </label>
        <label class="row">
          <span class="text">
            <span>{app.t("roundLimit")}</span>
            <small>{app.t("roundLimitHint")}</small>
          </span>
          <span class="control"><input class="num" type="text" bind:value={form.limit} placeholder={app.t("roundNone")} /></span>
        </label>
        {#if defaults.format === "ao5"}
          <label class="row">
            <span class="text">
              <span>{app.t("roundTarget")}</span>
              <small>{app.t("roundTargetHint")}</small>
            </span>
            <span class="control"><input class="num" type="text" bind:value={form.target} placeholder={defaults.target_hint || "12.00"} /></span>
          </label>
        {/if}

        <button type="button" class="more" class:open={details} aria-expanded={details} onclick={() => (details = !details)}>
          <Icon name="chevron-right" size={15} />
          <span>{app.t("roundWho")}</span>
          {#if !details}<span class="summary">{[form.name, form.round_name, form.competitor].filter((part) => part.trim()).join(" · ")}</span>{/if}
        </button>
        {#if details}
          <div class="details">
            <label class="row"><span class="text">{app.t("competition")}</span><span class="control wide"><input type="text" bind:value={form.name} /></span></label>
            <label class="row"><span class="text">{app.t("roundRound")}</span><span class="control wide"><input type="text" bind:value={form.round_name} /></span></label>
            <label class="row"><span class="text">{app.t("roundCompetitor")}</span><span class="control wide"><input type="text" bind:value={form.competitor} /></span></label>
            <label class="row"><span class="text">{app.t("roundGroup")}</span><span class="control wide"><input type="text" bind:value={form.group} placeholder={app.t("optional")} /></span></label>
            <label class="row"><span class="text">{app.t("roundId")}</span><span class="control wide"><input type="text" bind:value={form.competitor_id} placeholder={app.t("optional")} /></span></label>
          </div>
        {/if}

        <p class="how">{app.t("roundHow")}</p>
        {#if error}<p class="error" role="alert">{error}</p>{/if}
      </form>
    {/if}

    {#snippet footer()}
      {#if view === "pending"}
        <!-- svelte-ignore a11y_autofocus -->
        <button class="primary" autofocus onclick={() => app.roundConfirm()}><Icon name="check" size={15} />{app.t("confirm")}</button>
      {:else if view === "result" && app.roundResult}
        {@const round = app.roundResult}
        <button onclick={() => copy(round)}><Icon name="copy" size={15} />{app.t("copyText")}</button>
        <button aria-haspopup="menu" onclick={(e) => saveMenu?.open(e.currentTarget)}><Icon name="download" size={15} />{app.t("roundSaveSheet")}<Icon name="chevron-down" size={14} /></button>
        <span class="grow"></span>
        {#if app.roundHistory}<button class="ghost" onclick={() => (app.roundResult = null)}><Icon name="chevron-left" size={15} />{app.t("back")}</button>{/if}
        <button onclick={() => shell?.close()}>{app.t("close")}</button>
      {:else if view === "history"}
        <button onclick={() => shell?.close()}>{app.t("close")}</button>
      {:else}
        <button type="button" class="ghost" onclick={() => app.openRoundHistory()}><Icon name="history" size={15} />{app.t("roundHistory")}</button>
        <span class="grow"></span>
        <button type="button" class="ghost" onclick={() => shell?.close()}>{app.t("cancel")}</button>
        <button type="submit" form="round-form" class="primary">{app.t("roundStart")}</button>
      {/if}
    {/snippet}
  </Dialog>
{/if}

<style>
  .grow {
    flex: 1;
  }

  /* -- preparazione: etichetta (e spiegazione) a sinistra, controllo a destra -- */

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

  .control input {
    width: 112px;
  }

  .control.wide {
    width: 220px;
  }

  .control.wide :global(.select),
  .control.wide input {
    width: 100%;
  }

  /* i dati del foglio: chiusi finché non servono */
  .more {
    justify-content: flex-start;
    gap: var(--s-2);
    width: calc(100% + var(--s-2) * 2);
    min-height: 40px;
    margin: var(--s-2) calc(var(--s-2) * -1) 0;
    padding: 0 var(--s-2);
    border: 0;
    background: transparent;
    color: var(--text);
    text-align: left;
    transition: none;
  }

  @media (hover: hover) and (pointer: fine) {
    .more:hover:not(:disabled) {
      background: var(--hover);
    }

    .danger:hover:not(:disabled) {
      background: color-mix(in srgb, var(--danger) 14%, transparent);
      color: var(--danger);
    }
  }

  .more:active:not(:disabled) {
    transform: none;
    background: var(--pressed);
  }

  .more :global(svg) {
    color: var(--faint);
    transition: transform var(--fast) var(--ease-out);
  }

  .more.open :global(svg) {
    transform: rotate(90deg);
  }

  .summary {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--fs-sm);
    text-align: right;
    text-overflow: ellipsis;
  }

  .details {
    padding-left: var(--s-6);
  }

  .how {
    margin-top: var(--s-3);
    color: var(--faint);
    font-size: var(--fs-sm);
    line-height: 1.45;
  }

  .error {
    margin-top: var(--s-3);
    color: var(--danger);
    font-size: var(--fs-md);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  /* -- conferma del tentativo -- */

  .attempt {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    padding-top: var(--s-4);
  }

  .time {
    font-family: var(--font-display);
    font-size: calc(var(--fs-2xl) * 2.25);
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: 1;
    text-align: center;
  }

  .time.dnf {
    color: var(--danger);
  }

  .note {
    min-height: 1.4em;
    margin-bottom: var(--s-2);
    color: var(--muted);
    font-size: var(--fs-md);
    text-align: center;
  }

  /* -- risultato -- */

  .main {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    flex: none;
    margin-right: var(--s-2);
    color: var(--muted);
    font-size: var(--fs-sm);
    line-height: 1.2;
  }

  .main strong {
    color: var(--text);
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  /* il foglio sta intero nella finestra finché l'altezza lo permette */
  .sheet {
    width: min(100%, 460px, max(280px, (100vh - 232px) * 0.75));
    margin: var(--s-2) auto 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
    overflow: hidden;
    line-height: 0;
  }

  .sheet :global(svg) {
    width: 100%;
    height: auto;
  }

  /* -- storico -- */

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-md);
  }

  th,
  td {
    padding: 7px var(--s-2);
    text-align: left;
    font-weight: 400;
    white-space: nowrap;
  }

  th:first-child,
  td:first-child {
    padding-left: var(--s-1);
  }

  thead th {
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  tbody tr {
    border-top: 1px solid var(--line);
  }

  .n {
    text-align: right;
  }

  .strong {
    font-weight: 600;
  }

  .name {
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .actions {
    width: 1%;
    padding-right: 0;
  }

  .actions span {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--s-1);
  }

  /* in stampa resta solo il foglio, su carta bianca */
  @media print {
    :global(dialog:has(.round-print)) {
      position: static;
      width: auto !important;
      max-height: none;
      border: 0;
      box-shadow: none;
      background: #fff;
    }

    :global(dialog:has(.round-print) .frame) {
      max-height: none;
    }

    :global(dialog:has(.round-print) header),
    :global(dialog:has(.round-print) footer) {
      display: none;
    }

    :global(dialog:has(.round-print) .body) {
      padding: 0;
      overflow: visible;
    }

    .sheet {
      width: 100%;
      margin: 0;
      border: 0;
    }
  }
</style>
