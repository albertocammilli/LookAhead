<script lang="ts">
  // Schermata principale, con l'impaginazione dell'app per PC: a sinistra controlli (evento,
  // sessione, inserimento, Gara e Algorithm trainer), statistiche, lista dei tempi e grafico
  // piccolo; al centro scramble, puzzle e tempo; a destra il dettaglio della solve e, sotto,
  // "Il tuo spazio". Se le statistiche non stanno a sinistra passano a destra, in una scheda
  // accanto a "Il tuo spazio". Lo stato sta in $lib/app.svelte.ts; qui ci sono l'impaginazione
  // e la tastiera.
  import { untrack } from "svelte";
  import { app } from "$lib/app.svelte";
  import { api } from "$lib/api";
  import { applyLook, applyScale } from "$lib/theme";
  import Controls from "$lib/components/Controls.svelte";
  import TimesList from "$lib/components/TimesList.svelte";
  import Stage from "$lib/components/Stage.svelte";
  import SidePanel from "$lib/components/SidePanel.svelte";
  import SpacePanel from "$lib/components/SpacePanel.svelte";
  import StatsPanel from "$lib/components/StatsPanel.svelte";
  import SolveDetail from "$lib/components/SolveDetail.svelte";
  import SessionChart from "$lib/components/SessionChart.svelte";
  import Segmented from "$lib/components/Segmented.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import Welcome from "$lib/components/Welcome.svelte";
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
  import "../look-b.css";

  $effect(() => app.start());

  // l'aspetto scelto nelle impostazioni diventa variabili CSS; la scala è lo zoom della WebView
  $effect(() => applyLook(app.settings, app.bgImage));
  const scale = $derived(app.settings.ui_scale);
  $effect(() => {
    void scale;
    applyScale(app.settings);
  });
  $effect(() => {
    document.documentElement.lang = app.lang;
  });

  // aspetto alternativo in prova: localStorage "la.look" = "b" (vedi look-b.css)
  $effect(() => {
    try {
      document.documentElement.dataset.look = localStorage.getItem("la.look") === "b" ? "b" : "a";
    } catch {
      document.documentElement.dataset.look = "a";
    }
  });

  // finestra stretta: la colonna destra entra nella sinistra come schede
  let innerWidth = $state(1280);
  let innerHeight = $state(800);
  const narrow = $derived(innerWidth <= 1180);
  let leftTab = $state("times");
  // larghezza delle colonne laterali: si trascina il bordo, si salva al rilascio; doppio
  // clic = larghezza predefinita. Durante la solve le colonne non rispondono al mouse.
  // Strette apposta: lo spazio va a tempo e puzzle. La misura è di questo PC e di questa
  // interfaccia (le larghezze dell'app Python, in pixel di Qt, non si portano).
  const WIDTHS = { left: { key: "la.left-width", min: 232, max: 340, base: 272 }, right: { key: "la.right-width", min: 248, max: 380, base: 296 } } as const;
  type Side = keyof typeof WIDTHS;
  const clampWidth = (side: Side, value: unknown) => Math.min(WIDTHS[side].max, Math.max(WIDTHS[side].min, Number(value) || WIDTHS[side].base));
  function stored(side: Side): number {
    try {
      return clampWidth(side, localStorage.getItem(WIDTHS[side].key));
    } catch {
      return WIDTHS[side].base;
    }
  }
  let widths = $state({ left: stored("left"), right: stored("right") });
  function keep(side: Side, width: number) {
    widths[side] = clampWidth(side, width);
    try {
      localStorage.setItem(WIDTHS[side].key, String(Math.round(widths[side])));
    } catch {
      // senza memoria locale la misura vale fino alla chiusura
    }
  }
  let dragging = $state<{ side: Side; x: number; from: number; width: number } | null>(null);
  const widthOf = (side: Side) => (dragging?.side === side ? dragging.width : widths[side]);
  function gripDown(side: Side, e: PointerEvent) {
    if (e.button !== 0) return;
    const from = widthOf(side);
    dragging = { side, x: e.clientX, from, width: from };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function gripMove(e: PointerEvent) {
    if (!dragging) return;
    const shift = (e.clientX - dragging.x) * (dragging.side === "left" ? 1 : -1);
    dragging.width = clampWidth(dragging.side, dragging.from + shift);
  }
  function gripUp() {
    if (!dragging) return;
    const { side, width, from } = dragging;
    dragging = null;
    if (width !== from) keep(side, width);
  }
  const gripReset = (side: Side) => keep(side, WIDTHS[side].base);

  // il grafico piccolo mostra le ultime solve: migliaia di punti in 300 pixel sono solo rumore
  const TAIL = 100;
  const showTimes = $derived(!narrow || leftTab === "times");
  const showChart = $derived(app.settings.chart_show !== false && innerHeight >= 700 && showTimes);

  // -- dove stanno le statistiche ------------------------------------------------------------------
  // Come nell'app per PC: a sinistra, sopra la lista dei tempi, se sotto i controlli c'è posto
  // per loro, per una lista utile e per il grafico piccolo; altrimenti a destra sotto il
  // dettaglio, in una scheda accanto a "Il tuo spazio". Si decide con le altezze misurate (il
  // binario sotto i controlli, il grafico, quanto vorrebbero le statistiche) e si ricontrolla
  // a ogni cambio di misura.
  const TIMES_MIN = 250; // la lista dei tempi non scende mai sotto questa altezza
  const STATS_SLACK = 24; // per tornare a sinistra serve un po' di margine: niente avanti e indietro
  let railNode = $state<HTMLElement>();
  let rail = $state({ height: 0, gap: 0, chart: 0 });
  function readRail() {
    const node = railNode;
    if (!node) return;
    const now = { height: node.clientHeight, gap: parseFloat(getComputedStyle(node).rowGap) || 0, chart: node.querySelector<HTMLElement>(":scope > .trend")?.offsetHeight ?? 0 };
    if (now.height !== rail.height || now.gap !== rail.gap || now.chart !== rail.chart) rail = now;
  }
  $effect(() => {
    const node = railNode;
    if (!node) return;
    const watch = new ResizeObserver(readRail);
    watch.observe(node);
    return () => watch.disconnect();
  });
  // il grafico compare e sparisce (o l'aspetto cambia) senza che il binario cambi altezza
  $effect(() => {
    void showChart;
    readRail();
  });

  /** L'altezza che le statistiche vorrebbero: la misura `StatsPanel`, ovunque si trovi. */
  let statsNatural = $state(0);
  const statsNeed = $derived.by(() => {
    // prima della prima misura si stima dalle righe; la tabella dei casi si può solo misurare
    const stats = statsNatural || (app.session?.info.kind === "training" ? 0 : 44 + 28 * (app.session?.stats.length ?? 0));
    return stats ? stats + rail.gap + TIMES_MIN + (rail.chart ? rail.chart + rail.gap : 0) : Infinity;
  });
  let statsLeft = $state(false);
  $effect(() => {
    const [room, need, wide] = [rail.height, statsNeed, !narrow];
    untrack(() => {
      if (!wide || !room) statsLeft = false;
      else statsLeft = room >= need + (statsLeft ? 0 : STATS_SLACK);
    });
  });
  // con le statistiche a sinistra "Il tuo spazio" si vede sempre: i suoi numeri vanno letti;
  // quando le statistiche tornano a destra la scheda aperta è la loro
  const withSpace = $derived(app.settings.dashboard_show !== false);
  $effect(() => {
    const [left, space] = [statsLeft, withSpace];
    untrack(() => {
      if (!left) app.tab = "stats";
      else if (space) app.openTab("space");
    });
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

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} onblur={onBlur} bind:innerWidth bind:innerHeight />

<div class="backdrop"></div>

{#if app.boot && app.session}
  <div class="app" class:busy={app.busy} class:hide={app.settings.hide_while_timing !== false} class:focus={app.focus || app.round !== null} class:resizing={dragging !== null} style:--left-w="{widthOf('left')}px" style:--right-w="{widthOf('right')}px">
    {#if app.boot.legacy}
      <div class="banner">
        <span class="badge"><Icon name="download" size={18} /></span>
        <div>
          <strong>{app.t("importTitle")}</strong>
          <span class="muted">{app.t("importText", app.boot.legacy.sessions, app.boot.legacy.solves)}</span>
        </div>
        <button class="ghost" onclick={() => app.skipLegacy()}>{app.t("importSkip")}</button>
        <button class="primary" onclick={() => app.importLegacy()}>{app.t("importDo")}</button>
      </div>
    {/if}

    <aside class="column left">
      <div class="grip" aria-hidden="true" onpointerdown={(e) => gripDown("left", e)} onpointermove={gripMove} onpointerup={gripUp} onpointercancel={gripUp} ondblclick={() => gripReset("left")}></div>
      <Controls />

      {#if narrow}
        <Segmented
          value={leftTab}
          label={app.t("times")}
          options={[
            { value: "times", label: app.t("times") },
            { value: "solve", label: app.t("solve") },
            { value: "stats", label: app.t("statistics") },
          ]}
          onchange={(value) => (leftTab = value)}
        />
      {/if}

      {#if showTimes}
        <!-- il binario sotto i controlli: statistiche (se ci stanno), lista dei tempi, grafico piccolo -->
        <div class="rail" bind:this={railNode}>
          {#if statsLeft}
            <StatsPanel bind:natural={statsNatural} />
          {/if}
          <section class="panel times">
            <header>
              <!-- con il riepilogo la parola "Tempi" non serve: la lista si spiega da sola -->
              {#if app.settings.show_summary === false || !app.rows.length}<span class="label">{app.t("times")}</span>{/if}
              {#if app.settings.show_summary !== false && app.rows.length}
                <span class="summary num muted">{app.session.summary.solved}/{app.session.summary.count} · {app.t("mean").toLowerCase()} {app.session.summary.mean}</span>
              {/if}
              <span class="grow"></span>
              {#if app.session.can_undo || app.session.can_redo}
                <button class="icon-btn small" disabled={app.busy || !app.session.can_undo} title="{app.t('undo')} (Ctrl+Z)" aria-label={app.t("undo")} onclick={app.undo}><Icon name="undo" size={15} /></button>
                <button class="icon-btn small" disabled={app.busy || !app.session.can_redo} title="{app.t('redo')} (Ctrl+Y)" aria-label={app.t("redo")} onclick={app.redo}><Icon name="redo" size={15} /></button>
              {/if}
            </header>
            {#if app.rows.length}
              <label class="search">
                <Icon name="search" size={15} />
                <input type="search" placeholder={app.t("search")} title={app.t("searchHint")} aria-label={app.t("search")} value={app.query} oninput={(e) => app.setQuery(e.currentTarget.value)} />
                {#if app.matches}<span class="muted num">{app.t("found", app.matches.length, app.rows.length)}</span>{/if}
              </label>
              {#if app.matches && !app.matches.length}
                <div class="empty">
                  <strong>{app.t("noMatches")}</strong>
                  <span class="muted">{app.t("searchHint")}</span>
                  <button class="small" onclick={() => app.setQuery("")}>{app.t("clearSearch")}</button>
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
                  onselect={(id) => {
                    app.select(app.selected === id ? null : id);
                    if (narrow && app.selected) leftTab = "solve";
                  }}
                  onaverage={(kind, index) => app.openAverage(kind, index)}
                />
              {/if}
            {:else}
              <div class="empty">
                <strong>{app.t("noSolves")}</strong>
                <span class="muted">{app.manual ? app.t("manualHint") : app.t("noSolvesHint")}</span>
              </div>
            {/if}
          </section>

          {#if showChart}
            <section class="panel trend">
              <header>
                <span class="label">{app.t("trends")}</span>
                {#if app.rows.length > TAIL}<span class="summary num muted">{app.t("lastSolves", TAIL)}</span>{/if}
                <span class="grow"></span>
                <button class="icon-btn small" disabled={app.busy} title={app.t("chartOpen")} aria-label={app.t("chartOpen")} onclick={() => app.openChart()}><Icon name="expand" size={14} /></button>
              </header>
              <div class="plot">
                {#if app.chart && app.chart.single.length > 1}
                  <SessionChart data={app.chart} kinds={app.chartKinds} trend={app.settings.chart_trend !== false} tail={TAIL} compact onpick={(i) => app.rows[i] && app.select(app.rows[i].id)} />
                {:else}
                  <span class="muted none">{app.t("chartEmpty")}</span>
                {/if}
              </div>
            </section>
          {/if}
        </div>
      {:else if leftTab === "solve"}
        <SolveDetail />
      {:else}
        <SidePanel bind:natural={statsNatural} />
      {/if}
    </aside>

    <Stage both={!narrow} />

    {#if !narrow}
      <aside class="column right">
        <div class="grip" aria-hidden="true" onpointerdown={(e) => gripDown("right", e)} onpointermove={gripMove} onpointerup={gripUp} onpointercancel={gripUp} ondblclick={() => gripReset("right")}></div>
        <SolveDetail />
        {#if !statsLeft}
          <SidePanel bind:natural={statsNatural} />
        {:else if withSpace}
          <!-- le statistiche sono a sinistra: "Il tuo spazio" si vede e basta, senza schede -->
          <SpacePanel />
        {/if}
      </aside>
    {/if}
  </div>

  {#if app.showSettings}
    <SettingsDialog settings={app.settings} onchange={app.setSetting} onclose={() => (app.showSettings = false)} />
  {/if}
  {#if app.showCases && app.training}
    <CasePicker info={app.training} />
  {/if}
  {#if app.welcome && !app.boot.legacy}
    <Welcome />
  {/if}
  {#if app.showSessions}
    <SessionsDialog />
  {/if}
  {#if app.replay}
    <ReplayDialog puzzle={app.replay.puzzle} frames={app.replay.frames} turns={app.replay.turns} moves={app.replay.moves} />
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
  <Toast />
{/if}

<style>
  /* il bordo tra una colonna e il centro: largo quanto lo spazio tra i pannelli */
  .column {
    position: relative;
  }

  .grip {
    position: absolute;
    top: 0;
    bottom: 0;
    width: var(--gap);
    z-index: 2;
    cursor: col-resize;
    touch-action: none;
  }

  .left .grip {
    right: calc(var(--gap) * -1);
  }

  .right .grip {
    left: calc(var(--gap) * -1);
  }

  .grip::after {
    content: "";
    position: absolute;
    inset: 25% calc(50% - 1px);
    border-radius: 1px;
    background: var(--line-strong);
    opacity: 0;
    transition: opacity var(--fast) ease;
  }

  @media (hover: hover) and (pointer: fine) {
    .grip:hover::after {
      opacity: 1;
    }
  }

  .resizing .grip::after {
    opacity: 1;
    background: var(--accent);
  }

  .resizing {
    cursor: col-resize;
    user-select: none;
  }

  .banner {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: var(--s-3);
    padding: 10px 12px 10px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    backdrop-filter: blur(var(--panel-blur, 0px));
  }

  .banner .badge {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 11px;
    background: var(--hover);
  }

  .banner div {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: var(--fs-md);
  }

  .grow {
    flex: 1;
  }

  .rail {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-width: 0;
    min-height: 0;
  }

  .times {
    flex: 1;
    min-height: 120px;
    overflow: hidden;
  }

  .panel header {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    min-height: 26px;
    padding: var(--s-3) var(--s-3) 0 var(--pad);
  }

  .summary {
    font-size: var(--fs-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    margin: var(--s-2) var(--s-3) var(--s-1);
    padding: 0 10px;
    border: 1px solid var(--input-line);
    border-radius: var(--radius-control);
    background: var(--input);
    color: var(--faint);
    font-size: var(--fs-sm);
    white-space: nowrap;
    cursor: text;
    transition: border-color var(--fast) ease;
  }

  .search:focus-within {
    border-color: color-mix(in srgb, var(--accent) 70%, transparent);
  }

  .search input {
    flex: 1;
    min-width: 0;
    padding: 7px 0;
    border: 0;
    background: transparent;
    outline: none;
  }

  .trend {
    flex: none;
    height: 168px;
  }

  .plot {
    position: relative;
    flex: 1;
    min-height: 0;
    padding: 2px 6px 6px 2px;
  }

  .none {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: var(--fs-sm);
  }

  @media (max-height: 820px) {
    .trend {
      height: 132px;
    }
  }
</style>
