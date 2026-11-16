<script lang="ts">
  // Il centro: scramble in alto, il tempo esattamente in mezzo con il puzzle alla sua sinistra,
  // ao5 e ao12 in basso. Il tempo è il centro di tutto: il puzzle gli sta accanto senza
  // spostarlo, e durante ispezione e solve tutto il resto tiene il suo posto (non si vede ma
  // occupa spazio), così le cifre non si muovono di un pixel tra fermo, pronto, in corsa e fermato.
  import { app } from "$lib/app.svelte";
  import { api } from "$lib/api";
  import CaseIcon from "./CaseIcon.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import PuzzlePreview from "./PuzzlePreview.svelte";

  // `both`: ci sono le due colonne laterali. Sono larghe diversamente, quindi il centro della
  // colonna non è il centro della finestra: il tempo va su quello della finestra.
  let { both = false }: { both?: boolean } = $props();

  const session = $derived(app.session!);
  const round = $derived(app.round);
  // in gara le azioni sull'ultima solve non valgono: i tentativi si confermano a parte
  const last = $derived(round ? null : app.lastRow);
  const scramble = $derived(round ? round.scramble : session.scramble.text);
  const puzzle = $derived(round ? round.puzzle : (app.event?.puzzle ?? ""));
  const training = $derived(session.info.kind === "training" && !round);
  const needText = $derived(
    !round?.needed
      ? ""
      : round.needed.kind === "below"
        ? app.t("roundNeedBelow", round.needed.target, round.needed.time)
        : app.t(round.needed.kind === "anything" ? "roundNeedAnything" : "roundNeedImpossible", round.needed.target),
  );

  let manual = $state("");
  let manualError = $state(false);

  function submitManual() {
    if (!manual.trim()) return;
    const done = () => {
      manual = "";
      manualError = false;
    };
    if (round) {
      app.roundManual(manual).then(done).catch(() => (manualError = true));
      return;
    }
    api
      .manualEntry(manual)
      .then((patch) => {
        app.applyPatch(patch);
        done();
      })
      .catch(() => (manualError = true));
  }

  const flat = $derived(app.settings.preview_mode === "2d");
  // lo scramble riempie la larghezza: il carattere dipende dalla riga più lunga (negli scramble
  // a righe fisse, come il Megaminx, contano anche gli spazi, più larghi di un carattere: senza,
  // ogni riga andava a capo)
  const scrambleFit = $derived(scramble.includes("\n") ? Math.max(26, ...scramble.split("\n").map((line) => line.length + Math.ceil((line.split(" ").length - 1) * 0.3))) : Math.max(22, Math.ceil(scramble.length / (scramble.length > 110 ? 3 : scramble.length > 30 ? 2 : 1)) + 2));
  const showPreview = $derived(app.settings.preview_show !== false && Boolean(puzzle));
  // il disegno in 3D (non il Clock, che è sempre piatto) ha un margine dentro il suo riquadro
  const deep = $derived(showPreview && !flat && puzzle !== "clock");
  const entry = $derived(app.manual && !app.busy);
  // il suggerimento su come partire serve a chi comincia, non a chi usa l'app da anni
  const showHint = $derived(!round && !app.focus && app.rows.length < 5);

  // -- dove sta il centro -------------------------------------------------------------------------

  // di quanto il centro della finestra sta a destra del centro della colonna (misurato: le
  // colonne laterali cedono spazio in modo diverso quando la finestra è piccola)
  let centre = $state<HTMLElement>();
  let shift = $state(0);
  $effect(() => {
    const node = centre;
    const wanted = both;
    if (!node) return;
    const read = () => {
      const box = node.getBoundingClientRect();
      const value = wanted ? document.documentElement.clientWidth / 2 - (box.left + box.width / 2) : 0;
      // uno spostamento enorme vuol dire che la colonna non è tra due colonne: resta al suo centro
      shift = Math.abs(value) * 8 < box.width ? Math.round(value * 2) / 2 : 0;
    };
    const watch = new ResizeObserver(read);
    watch.observe(node);
    window.addEventListener("resize", read);
    read();
    return () => {
      watch.disconnect();
      window.removeEventListener("resize", read);
    };
  });

  // La sagoma del tempo: le cifre sono larghe uguali, quindi "17.30", "9.87" e "0.00" (portati a
  // cinque caratteri) occupano lo stesso spazio. Da lei, e non dal testo, dipendono la grandezza
  // del tempo e quella del puzzle: non cambiano da una solve all'altra né tra fermo e in corsa.
  const shape = $derived.by(() => {
    const zeros = app.display.text.replace(/\d/g, "0");
    return zeros.length >= 5 ? zeros : "00.00";
  });
  // larghezza della sagoma in em, misurata con il carattere e il peso scelti per il tempo
  let timeEm = $state(2.4);
  function measureEm(node: HTMLElement) {
    const read = () => {
      const width = node.getBoundingClientRect().width;
      if (width) timeEm = Math.round(width * 10) / 1000;
    };
    const watch = new ResizeObserver(read);
    watch.observe(node);
    read();
    return { destroy: () => watch.disconnect() };
  }

  // menu del tasto destro sullo scramble
  let scrambleMenu = $state<Menu>();
  const scrambleItems = $derived<MenuItem[]>(
    round
      ? [{ label: app.t("copyScramble"), icon: "copy", onpick: () => app.copyScramble(scramble) }]
      : [
          { label: app.t("copyScramble"), icon: "copy", onpick: () => app.copyScramble(scramble) },
          { separator: true },
          { label: app.t("nextScramble"), icon: "refresh", onpick: () => app.scramble(true) },
          { label: app.t("previousScramble"), icon: "back", disabled: !session.scramble.has_previous, onpick: () => app.scramble(false) },
        ],
  );

  function onScrambleMenu(e: MouseEvent) {
    e.preventDefault();
    if (!app.busy) scrambleMenu?.open({ x: e.clientX, y: e.clientY });
  }
</script>

<main class="center" class:busy={app.busy} bind:this={centre} style:--shift="{shift}px">
  <div class="head">
    {#if round}
      <!-- la barra della gara: dove siamo nel turno e cosa serve -->
      <div class="round-bar num">
        <span class="round-title"><Icon name="trophy" size={15} />{round.event_name}</span>
        <span>{app.t("roundBar", round.label, round.total)}</span>
        {#if round.cutoff}<span class="muted">{app.t("roundCutoff", round.cutoff)}</span>{/if}
        {#if round.limit}<span class="muted">{app.t("roundLimitShort", round.limit)}</span>{/if}
        {#if round.results.length}<span class="muted">{app.t("roundTimes")} <b>{round.results.join("  ")}</b></span>{/if}
        {#if round.bpa}<span class="muted">BPA <b>{round.bpa}</b> · WPA <b>{round.wpa}</b></span>{/if}
        {#if needText}<span class="need">{needText}</span>{/if}
        <span class="grow"></span>
        {#if round.extras_left}
          <button class="small" disabled={app.busy} onclick={() => app.roundExtra()}>{app.t("roundWrong", 3 - round.extras_left)}</button>
        {/if}
        <button class="small danger" disabled={app.busy} onclick={() => app.cancelRound()}>{app.t("roundQuit")}</button>
      </div>
    {/if}

    <div class="top">
      <div class="edge">
        {#if app.stackmatLive}
          <!-- solo mentre arriva il segnale di uno Stackmat: se il timer non parte non c'è un tempo a cui dare il DNF -->
          <button class="small" disabled={app.busy} title={app.t("dnfNoTimeHint")} onclick={() => (round ? app.roundDnf() : app.addDnf())}>{app.t("dnf")}</button>
        {/if}
      </div>
      <!-- lo spazio è sempre quello di tre righe; il testo ne occupa quante ne ha -->
      <div class="slot" style:--fit={scrambleFit}>
        <div class="fit">
          <button class="scramble" disabled={app.busy} title={app.settings.scramble_click === "next" ? app.t("nextScramble") : app.settings.scramble_click === "none" ? undefined : app.t("copyScramble")} onclick={() => app.scrambleClick(scramble)} oncontextmenu={onScrambleMenu} class:waiting={!scramble}>{scramble || app.t("scrambleWait")}</button>
          <!-- i record dell'ultima solve: appesi sotto l'ultima riga vera dello scramble, sopra
               il resto, nello stesso punto anche quando lo scramble non si vede -->
          {#if app.records.length}
            <button class="records" class:leaving={app.recordsLeaving} title={app.t("dismiss")} onclick={() => app.hideRecords()}>
              <Icon name="trophy" size={16} />
              <span class="lines">{#each app.records as line, i (i)}<span>{line}</span>{/each}</span>
            </button>
          {/if}
        </div>
      </div>
      <div class="edge tools" class:hidden={app.busy}>
        {#if !round}
          <button class="icon-btn" title={app.t("previousScramble")} aria-label={app.t("previousScramble")} disabled={!session.scramble.has_previous} onclick={() => app.scramble(false)}><Icon name="back" /></button>
          <button class="icon-btn" title={app.t("nextScramble")} aria-label={app.t("nextScramble")} onclick={() => app.scramble(true)}><Icon name="refresh" /></button>
          <button class="icon-btn" class:lit={app.focus} title={app.t("focusHint")} aria-label={app.t("focus")} aria-pressed={app.focus} onclick={() => app.toggleFocus()}><Icon name="focus" /></button>
        {/if}
      </div>
    </div>
    <Menu bind:this={scrambleMenu} items={scrambleItems} label={app.t("scramble")} />

    <div class="context" class:hidden={app.busy}>
      {#if round}
        <!-- in gara niente caso né suggerimenti -->
      {:else if training && session.scramble.case_name}
        <!-- il nome del caso si vede solo a timer fermo: durante la solve sarebbe un aiuto -->
        <span class="case-icon"><CaseIcon cells={session.scramble.case_cells} view={session.scramble.case_view} size={session.scramble.case_size} rings={session.scramble.case_rings} faces={session.scramble.faces} /></span>
        <span class="muted">{app.t("caseLabel")} <strong>{session.scramble.case_name}</strong></span>
      {:else if app.event?.hint}
        <span class="muted">{app.event.hint}</span>
      {/if}
    </div>
  </div>

  <!-- la riga di mezzo: due colonne uguali ai lati del tempo, il puzzle in quella di sinistra -->
  <div class="hero" class:solo={!showPreview} class:deep class:entry style:--time-em={timeEm}>
    <span class="probe num" aria-hidden="true" use:measureEm>{shape}</span>
    {#if showPreview}
      <div class="preview-box" class:hidden={app.busy}>
        <PuzzlePreview {puzzle} {scramble} faceLetters={round ? "" : session.scramble.faces} />
        {#if puzzle !== "clock"}
          <button class="small ghost mode" title={app.t(flat ? "show3d" : "show2d")} onclick={() => app.setSetting("preview_mode", flat ? "3d" : "2d")}>{flat ? "3D" : "2D"}</button>
        {/if}
      </div>
    {/if}
    <div class="readout">
      {#if entry}
        <input
          class="manual num"
          class:error={manualError}
          type="text"
          inputmode="decimal"
          placeholder={app.display.text}
          bind:value={manual}
          oninput={() => (manualError = false)}
          onkeydown={(e) => e.key === "Enter" && submitManual()}
          aria-label={app.t("manualHint")}
        />
        <div class="under" class:bad={manualError}>{manualError ? app.t("invalidTime") : app.t("manualHint")}</div>
      {:else}
        <div class="time num" class:live={app.busy} style:color="var(--{app.display.tone.replaceAll('_', '-')})">{app.display.text}</div>
        <!-- il tempo del timer si mostra solo quando è diverso da quello finale -->
        <div class="under num" class:hidden={app.busy || !last || last.pen === 0 || !last.raw}>{app.t("rawTime")} {last?.raw}</div>
      {/if}
      {#if app.focus && !round}
        <!-- in concentrazione le colonne non ci sono: le penalità dell'ultima solve stanno qui,
             sotto il tempo e senza spostarlo -->
        <div class="quick" class:hidden={app.busy || !last}>
          <button class="small" class:on={last?.pen === 2000} disabled={!last?.raw} onclick={() => last && app.penalty(last, 2000)}>{app.t("plus2")}</button>
          <button class="small" class:on={last?.pen === -1} disabled={!last} onclick={() => last && app.penalty(last, -1)}>{app.t("dnf")}</button>
          <button class="small icon-btn" title={app.t("delete")} aria-label={app.t("delete")} disabled={!last} onclick={() => last && app.remove(last)}><Icon name="trash" size={15} /></button>
        </div>
      {/if}
    </div>
  </div>

  <div class="bottom" class:hidden={app.busy}>
    {#if !training && !round && !app.focus}
      <div class="averages num">
        <button class="avg" disabled={!last?.ao5} title={app.t("averageHint")} onclick={() => app.openAverage("ao5", app.rows.length - 1)}><span>ao5</span><strong>{last?.ao5 || "–"}</strong></button>
        <button class="avg" disabled={!last?.ao12} title={app.t("averageHint")} onclick={() => app.openAverage("ao12", app.rows.length - 1)}><span>ao12</span><strong>{last?.ao12 || "–"}</strong></button>
      </div>
    {/if}
    {#if showHint}
      <p class="hint">{app.manual ? app.t("manualHint") : app.t("noSolvesHint")}</p>
    {/if}
  </div>
</main>

<style>
  .center {
    --edge: 4px;
    /* --shift (lo misura lo script): di quanto il centro della finestra sta a destra di quello
       della colonna. Il tempo si sposta di tanto; scramble, caso e medie lo seguono togliendo
       due volte lo scarto dal lato giusto, così i pulsanti ai bordi restano dove sono */
    --off: var(--shift, 0px);
    --off-l: max(0px, 2 * var(--off));
    --off-r: max(0px, -2 * var(--off));
    grid-row: 2;
    container-type: inline-size;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    /* due righe uguali sopra e sotto quella del tempo: il tempo sta a metà altezza. Se il blocco
       in alto è più alto della sua parte, il tempo scende invece di finirci sotto */
    grid-template-rows: 1fr auto 1fr;
    min-width: 0;
    min-height: 0;
    padding: 2px var(--edge);
  }

  .hidden {
    visibility: hidden;
  }

  .head {
    align-self: start;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  /* -- gara -- */

  .round-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    margin-bottom: var(--s-3);
    padding: 8px 10px 8px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    backdrop-filter: blur(var(--panel-blur, 0px));
    font-size: var(--fs-md);
  }

  .round-title {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-weight: 600;
  }

  .round-bar b {
    color: var(--text);
    font-weight: 600;
  }

  .round-bar .need {
    color: var(--pb);
  }

  .grow {
    flex: 1;
  }

  /* -- scramble -- */

  .top {
    display: grid;
    grid-template-columns: minmax(calc(104px + var(--off-l)), auto) minmax(0, 1fr) minmax(calc(104px + var(--off-r)), auto);
    align-items: start;
    gap: var(--s-2);
  }

  .edge {
    display: flex;
    align-items: center;
    min-height: 34px;
  }

  .tools {
    justify-content: flex-end;
    gap: 2px;
  }

  .tools .lit {
    background: var(--hover);
    color: var(--text);
  }

  .slot {
    min-width: 0;
    font-family: var(--font-scramble);
    /* una riga di --fit caratteri occupa la larghezza disponibile (0,62 em per carattere) */
    font-size: clamp(var(--scramble-min, 12px), calc((100cqw - 240px - var(--off-l) - var(--off-r)) / (var(--fit, 40) * 0.62)), var(--scramble-max, 26px));
    font-weight: var(--scramble-weight, 500);
    line-height: 1.5;
    /* fino a tre righe lo spazio resta lo stesso: il tempo non cambia posto da uno scramble all'altro */
    min-height: calc(4.5em + 8px);
  }

  /* alto quanto il testo vero: sotto il suo bordo si appendono i record */
  .fit {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
  }

  .scramble {
    min-width: 0;
    padding: 4px 8px;
    border-color: transparent;
    background: transparent;
    color: var(--text);
    font: inherit;
    letter-spacing: 0.01em;
    word-spacing: 0.18em;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    text-wrap: balance;
    align-items: flex-start;
    text-align: var(--scramble-align, center);
    justify-content: var(--scramble-align, center);
  }

  .scramble:hover:not(:disabled) {
    background: var(--hover);
  }

  .scramble:active:not(:disabled) {
    transform: none;
  }

  .scramble:disabled {
    opacity: 1;
    cursor: default;
  }

  /* al primo avvio, finché lo scramble non arriva */
  .scramble.waiting {
    color: var(--muted);
  }

  /* durante la solve lo scramble non serve più */
  .busy .scramble {
    visibility: hidden;
  }

  .context {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 22px;
    margin-top: var(--s-1);
    padding: 0 var(--off-r) 0 var(--off-l);
    font-size: var(--fs-md);
    text-align: center;
  }

  .context strong {
    color: var(--text);
    font-weight: 600;
  }

  .case-icon {
    width: 40px;
    height: 40px;
  }

  /* -- record fatti con l'ultima solve: compaiono sotto lo scramble e spariscono da soli -- */

  .records {
    position: absolute;
    top: 100%;
    left: 50%;
    translate: -50% 0;
    gap: 10px;
    width: max-content;
    max-width: 100%;
    margin-top: var(--s-1);
    padding: 9px 16px 9px 13px;
    border-color: color-mix(in srgb, var(--pb) 45%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--pb) 14%, var(--surface-solid));
    color: var(--pb);
    font-family: var(--font);
    font-size: var(--fs-md);
    font-weight: 600;
    line-height: 1.3;
    white-space: normal;
    opacity: 1;
    transition:
      opacity var(--slow) var(--ease-out),
      translate var(--slow) var(--ease-out);
  }

  @starting-style {
    .records {
      opacity: 0;
      translate: -50% -8px;
    }
  }

  /* esce sfumando, più in fretta di come è entrato (anche quando lo si chiude con un clic) */
  .records.leaving {
    opacity: 0;
    transition: opacity var(--normal) ease;
  }

  /* dalla pressione della barra alla fine della solve niente si muove */
  .busy .records {
    transition: none;
  }

  .records:hover:not(:disabled) {
    background: color-mix(in srgb, var(--pb) 20%, var(--surface-solid));
  }

  .lines {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    text-align: left;
  }

  /* -- puzzle e tempo -- */

  .hero {
    /* tra puzzle e tempo (il disegno del puzzle ha già il suo margine dentro il riquadro) */
    --gap-h: clamp(8px, 1.25cqw, 20px);
    /* dal centro del tempo al bordo della colonna: dal lato del puzzle, e dal lato più vicino */
    --room: calc(50cqw + var(--off));
    --tight: calc(50cqw - max(var(--off), -1 * var(--off)));
    /* il puzzle: grande quanto vorrebbe, e il minimo sotto cui non scende */
    --cube-pref: calc(clamp(120px, min(27cqw, 34vh), 340px) * var(--preview-scale, 1));
    --cube-min: min(max(120px, 19cqw), var(--cube-pref));
    /* il tempo: grande quanto si può. Sta al centro, quindi può essere largo due volte ciò che
       resta su un lato: tolti il puzzle (al suo minimo) e lo spazio accanto dal lato del puzzle,
       fino al bordo dall'altro. --time-em è la larghezza della sagoma in em */
    --time-size: min(calc(clamp(56px, min(25cqw, 30vh), 280px) * var(--timer-scale, 1)), calc(2 * (var(--room) - var(--gap-h) - var(--cube-min)) / var(--time-em, 2.4)), calc(2 * var(--tight) / var(--time-em, 2.4)));
    --readout-w: calc(var(--time-size) * var(--time-em, 2.4));
    /* prima del tempo si rimpicciolisce il puzzle: prende ciò che resta sul suo lato */
    --preview: min(var(--cube-pref), calc(var(--room) - var(--gap-h) - var(--readout-w) / 2));
    position: relative;
    left: var(--off);
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    min-width: 0;
  }

  /* in 3D il disegno lascia un margine dentro il suo riquadro (almeno il 5% per lato): il
     riquadro può entrare di poco nello spazio del tempo, e il puzzle resta più grande */
  .hero.deep {
    --gap-h: calc(-0.025 * var(--cube-pref));
  }

  .hero.solo {
    --gap-h: 0px;
    --cube-min: 0px;
  }

  /* casella manuale: il suo posto è quello del tempo */
  .hero.entry {
    --readout-w: min(560px, 76cqw, calc(2 * (var(--room) - var(--gap-h) - var(--cube-min))), calc(2 * var(--tight)));
  }

  .preview-box {
    position: relative;
    grid-column: 1;
    justify-self: end;
    width: var(--preview);
    margin-right: var(--gap-h);
    aspect-ratio: 1;
  }

  .mode {
    position: absolute;
    right: 0;
    bottom: -4px;
    opacity: 0;
    transition: opacity var(--fast) ease;
  }

  .preview-box:hover .mode,
  .mode:focus-visible {
    opacity: 1;
  }

  /* largo quanto la sagoma, non quanto il testo: il puzzle non si sposta se il tempo ha una
     cifra in meno; un testo più largo esce in parti uguali dai due lati */
  .readout {
    position: relative;
    grid-column: 2;
    display: flex;
    flex-direction: column;
    align-items: center;
    width: var(--readout-w);
  }

  .time,
  .probe {
    /* le lettere strette tolgono spazio anche dopo l'ultima cifra: lo si restituisce, così il
       centro del riquadro è il centro delle cifre */
    --tracking: var(--timer-tracking, -0.02em);
    padding-inline-end: calc(-1 * var(--tracking));
    font-family: var(--font-timer);
    font-weight: var(--timer-weight, 600);
    line-height: 1;
    letter-spacing: var(--tracking);
    white-space: nowrap;
  }

  .time {
    font-size: var(--time-size);
    /* il riquadro va dalla cima delle cifre alla linea di base: il suo centro è quello che si vede */
    text-box: trim-both cap alphabetic;
  }

  /* la sagoma, a 100 px: la sua larghezza diviso cento è --time-em */
  .probe {
    position: absolute;
    top: 0;
    left: 0;
    font-size: 100px;
    visibility: hidden;
    pointer-events: none;
  }

  /* un alone leggero a timer fermo; durante la solve le cifre cambiano a ogni fotogramma e
     devono costare il meno possibile */
  :global(:root[data-timer-glow="on"]) .time:not(.live) {
    text-shadow: 0 0 48px color-mix(in srgb, currentColor 28%, transparent);
  }

  .under {
    position: absolute;
    top: 100%;
    margin-top: var(--s-4);
    color: var(--muted);
    font-size: var(--fs-md);
    white-space: nowrap;
  }

  .entry .under {
    margin-top: var(--s-2);
  }

  .under.bad {
    color: var(--danger);
  }

  .manual {
    width: 100%;
    padding: 10px 16px;
    border-radius: var(--radius);
    font-family: var(--font-timer);
    font-size: calc(clamp(44px, min(9cqw, 16vh), 96px) * var(--timer-scale, 1));
    font-weight: var(--timer-weight, 600);
    text-align: center;
  }

  .manual.error {
    border-color: var(--danger);
  }

  .quick {
    position: absolute;
    top: 100%;
    display: flex;
    gap: 6px;
    margin-top: calc(var(--s-8) + var(--s-5));
  }

  /* centro stretto: il puzzle va sotto il tempo */
  @container (max-width: 480px) {
    .hero {
      --gap-h: 0px;
      --cube-min: 0px;
      --preview: calc(clamp(96px, 20vh, 180px) * var(--preview-scale, 1));
      grid-template-columns: minmax(0, 1fr);
      justify-items: center;
      row-gap: var(--s-6);
    }

    .readout {
      grid-area: 1 / 1;
    }

    .preview-box {
      grid-area: 2 / 1;
      justify-self: center;
      margin-right: 0;
    }

    /* sotto il tempo c'è il puzzle: le penalità stanno tra i due */
    .quick {
      position: static;
      margin-top: var(--s-5);
    }
  }

  /* -- in basso: ao5 e ao12 -- */

  .bottom {
    align-self: end;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s-2);
    min-height: 64px;
    padding: 0 var(--off-r) 0 var(--off-l);
  }

  .averages {
    display: flex;
    gap: var(--s-2);
  }

  .avg {
    gap: 9px;
    padding: 7px 16px;
    border-radius: 999px;
    background: var(--surface);
    backdrop-filter: blur(var(--panel-blur, 0px));
    color: var(--muted);
    font-size: var(--fs-base);
  }

  .avg strong {
    color: var(--text);
    font-size: var(--fs-lg);
    font-weight: 600;
  }

  .avg:disabled {
    opacity: 1;
    cursor: default;
  }

  .avg:disabled strong {
    color: var(--faint);
  }

  .hint {
    color: var(--faint);
    font-size: var(--fs-sm);
  }
</style>
