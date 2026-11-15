<script lang="ts">
  // Schermata principale: barra in alto (evento, sessione, modalità), lista dei tempi a sinistra,
  // scramble e tempo al centro, statistiche e dettaglio della solve a destra.
  // Lo stato sta in $lib/app.svelte.ts; qui ci sono l'impaginazione e la tastiera.
  import { app } from "$lib/app.svelte";
  import { api } from "$lib/api";
  import TopBar from "$lib/components/TopBar.svelte";
  import TimesList from "$lib/components/TimesList.svelte";
  import Stage from "$lib/components/Stage.svelte";
  import SidePanel from "$lib/components/SidePanel.svelte";
  import SettingsDialog from "$lib/components/SettingsDialog.svelte";
  import QuestionDialog from "$lib/components/QuestionDialog.svelte";
  import AverageDialog from "$lib/components/AverageDialog.svelte";
  import CasePicker from "$lib/components/CasePicker.svelte";
  import RoundDialogs from "$lib/components/RoundDialogs.svelte";
  import ChartDialog from "$lib/components/ChartDialog.svelte";
  import GoalsDialog from "$lib/components/GoalsDialog.svelte";
  import ProfileDialog from "$lib/components/ProfileDialog.svelte";
  import ReplayDialog from "$lib/components/ReplayDialog.svelte";
  import SessionsDialog from "$lib/components/SessionsDialog.svelte";
  import "../app.css";

  $effect(() => app.start());

  $effect(() => {
    document.documentElement.dataset.theme = app.settings.theme === "light" ? "light" : "dark";
    document.documentElement.lang = app.lang;
  });

  /** Si sta scrivendo in un campo: la barra spaziatrice non deve avviare il timer. */
  function typing(target: EventTarget | null) {
    return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
  }

  function onKeyDown(e: KeyboardEvent) {
    if (app.modal) return;
    const space = e.code === "Space";
    if (e.key === "Escape") {
      if (app.busy) app.timerCall(api.timerCancel);
      else if (typing(e.target)) (e.target as HTMLElement).blur();
      else app.select(null);
      return;
    }
    if (!app.busy && typing(e.target)) return;
    if (!app.busy && (e.ctrlKey || e.metaKey)) {
      if (!app.round && e.key.toLowerCase() === "z") app.undo();
      if (!app.round && e.key.toLowerCase() === "y") app.redo();
      return;
    }
    // frecce: la faccia successiva dell'anteprima davanti
    const arrows: Record<string, string> = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" };
    if (!app.busy && arrows[e.key] && app.settings.preview_arrows !== false) {
      e.preventDefault();
      app.arrow = { direction: arrows[e.key], tick: (app.arrow?.tick ?? 0) + 1 };
      return;
    }
    if (!app.locked && !e.altKey && e.key.toLowerCase() === "f") {
      app.toggleFocus();
      return;
    }
    // a riposo conta solo la barra; durante la solve qualsiasi tasto può fermare il timer
    if (!space && app.timerState !== "running") return;
    e.preventDefault();
    if (e.repeat) return;
    // un pulsante con il focus non deve scattare al rilascio della barra
    if (document.activeElement instanceof HTMLElement && document.activeElement !== document.body) document.activeElement.blur();
    app.sendKey(true, e, space);
  }

  function onKeyUp(e: KeyboardEvent) {
    if (app.modal) return;
    const space = e.code === "Space";
    if (!space && !app.busy) return;
    if (!app.busy && typing(e.target)) return;
    e.preventDefault();
    app.sendKey(false, e, space);
  }

  function onBlur() {
    if (app.busy) app.timerCall(api.timerBlur);
  }
</script>

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} onblur={onBlur} />

{#if app.boot && app.session}
  <div class="app" class:busy={app.busy} class:focus={app.focus || app.round !== null}>
    <TopBar />

    {#if app.boot.legacy}
      <div class="banner">
        <div>
          <strong>{app.t("importTitle")}</strong>
          <span class="muted">{app.t("importText", app.boot.legacy.sessions, app.boot.legacy.solves)}</span>
        </div>
        <button class="primary" onclick={() => app.importLegacy()}>{app.t("importDo")}</button>
        <button class="ghost" onclick={() => app.skipLegacy()}>{app.t("importSkip")}</button>
      </div>
    {/if}

    <aside class="left panel">
      <div class="summary num">
        <span><strong>{app.session.summary.solved}</strong>/{app.session.summary.count} {app.t("solves")}</span>
        <span class="muted">{app.t("mean")} <strong>{app.session.summary.mean}</strong></span>
      </div>
      {#if app.rows.length}
        <div class="search">
          <input
            type="search"
            placeholder={app.t("search")}
            title={app.t("searchHint")}
            aria-label={app.t("search")}
            value={app.query}
            oninput={(e) => app.setQuery(e.currentTarget.value)}
          />
          {#if app.matches}
            <span class="muted num">{app.t("found", app.matches.length, app.rows.length)}</span>
          {/if}
        </div>
        {#if app.matches && !app.matches.length}
          <div class="empty">
            <strong>{app.t("noMatches")}</strong>
            <span class="muted">{app.t("searchHint")}</span>
            <button onclick={() => app.setQuery("")}>{app.t("clearSearch")}</button>
          </div>
        {:else}
          <TimesList
            rows={app.rows}
            visible={app.matches}
            ranks={app.session.ranks}
            selected={app.selected}
            newestFirst={app.settings.list_newest_first !== false}
            highlight={app.settings.highlight_pb !== false}
            caseLabel={app.session.info.kind === "training" ? app.t("caseColumn") : ""}
            timeLabel={app.t("timeColumn")}
            averageHint={app.t("averageHint")}
            onselect={(id) => app.select(app.selected === id ? null : id)}
            onaverage={(kind, index) => app.openAverage(kind, index)}
          />
        {/if}
      {:else}
        <div class="empty">
          <strong>{app.t("noSolves")}</strong>
          <span class="muted">{app.manual ? app.t("manualHint") : app.t("noSolvesHint")}</span>
        </div>
      {/if}
    </aside>

    <Stage />
    <SidePanel />
  </div>

  {#if app.showSettings}
    <SettingsDialog settings={app.settings} onchange={app.setSetting} onclose={() => (app.showSettings = false)} />
  {/if}
  {#if app.showCases && app.training}
    <CasePicker info={app.training} />
  {/if}
  {#if app.welcome && !app.boot.legacy}
    <dialog class="welcome" open>
      <h2>{app.t("welcomeTitle")}</h2>
      <p>{app.t("welcomeTimer")}</p>
      <p>{app.t("welcomeEvent")}</p>
      <p>{app.t("welcomeImport")}</p>
      <label>
        <span class="muted">{app.t("language")}</span>
        <select value={app.lang} onchange={(e) => app.setSetting("language", e.currentTarget.value)}>
          <option value="it">Italiano</option>
          <option value="en">English</option>
        </select>
      </label>
      <button class="primary" onclick={() => app.closeWelcome()}>{app.t("welcomeStart")}</button>
    </dialog>
  {/if}
  {#if app.showSessions}
    <SessionsDialog />
  {/if}
  {#if app.replay}
    <ReplayDialog puzzle={app.replay.puzzle} frames={app.replay.frames} moves={app.replay.moves} />
  {/if}
  {#if app.showProfile}
    <ProfileDialog />
  {/if}
  {#if app.showGoals}
    <GoalsDialog />
  {/if}
  {#if app.showChart}
    <ChartDialog />
  {/if}
  {#if app.roundDialog}
    <RoundDialogs />
  {/if}
  {#if app.average}
    {#key app.average}
      <AverageDialog detail={app.average} />
    {/key}
  {/if}
  {#if app.question}
    {#key app.question}
      <QuestionDialog question={app.question} />
    {/key}
  {/if}
  {#if app.toast}
    <div class="toast" role="status">{app.toast}</div>
  {/if}
{/if}

<style>
  .banner {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
  }

  .banner div {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .summary {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 12px;
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
  }

  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px;
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
    font-size: 12px;
  }

  .search input {
    flex: 1;
    min-width: 0;
  }

  /* benvenuto del primo avvio: una finestra sopra la schermata, senza velo */
  .welcome {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(460px, calc(100vw - 48px));
    margin: auto;
    padding: 22px;
  }

  .welcome h2 {
    margin: 0;
    font-size: 20px;
  }

  .welcome p {
    margin: 0;
    color: var(--muted);
  }

  .welcome label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 6px;
  }

  .welcome button {
    align-self: flex-end;
    margin-top: 6px;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 24px;
    transform: translateX(-50%);
    max-width: calc(100vw - 48px);
    padding: 10px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-2);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
    animation: toast-in var(--normal) var(--ease-out);
  }

  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translate(-50%, 8px);
    }
  }
</style>
