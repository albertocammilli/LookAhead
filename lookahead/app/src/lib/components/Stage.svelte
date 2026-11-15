<script lang="ts">
  // Il centro: scramble in alto, tempo grande, azioni sull'ultima solve, anteprima del puzzle.
  // Durante ispezione e solve resta solo il tempo; tutto il resto tiene il suo posto (non si
  // vede ma occupa spazio), così le cifre non si spostano tra fermo e in corsa.
  import { app } from "$lib/app.svelte";
  import { api } from "$lib/api";
  import PuzzlePreview from "./PuzzlePreview.svelte";
  import CaseIcon from "./CaseIcon.svelte";

  const session = $derived(app.session!);
  const round = $derived(app.round);
  // in gara le azioni sull'ultima solve non valgono: i tentativi si confermano a parte
  const last = $derived(round ? null : app.lastRow);
  const scramble = $derived(round ? round.scramble : session.scramble.text);
  const puzzle = $derived(round ? round.puzzle : (app.event?.puzzle ?? ""));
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
</script>

<main class="center">
  {#if round}
    <!-- la barra della gara: dove siamo nel turno e cosa serve -->
    <div class="round-bar num">
      <strong>{app.t("competition")}</strong>
      <span>{round.event_name}</span>
      <span>{app.t("roundBar", round.label, round.total)}</span>
      {#if round.cutoff}<span class="muted">{app.t("roundCutoff", round.cutoff)}</span>{/if}
      {#if round.limit}<span class="muted">{app.t("roundLimitShort", round.limit)}</span>{/if}
      {#if round.results.length}<span class="muted">{app.t("roundTimes")} <b>{round.results.join("  ")}</b></span>{/if}
      {#if round.bpa}<span>BPA <b>{round.bpa}</b> · WPA <b>{round.wpa}</b></span>{/if}
      {#if needText}<span class="need">{needText}</span>{/if}
      <span class="grow"></span>
      {#if round.extras_left}
        <button disabled={app.busy} onclick={() => app.roundExtra()}>{app.t("roundWrong", 3 - round.extras_left)}</button>
      {/if}
    </div>
  {/if}
  <div class="scramble-box">
    {#if app.stackmatLive}
      <!-- solo mentre arriva il segnale di uno Stackmat: se il timer non parte non c'è un tempo a cui dare il DNF -->
      <button class="dnf-now" disabled={app.busy} title={app.t("dnfNoTimeHint")} onclick={() => (round ? app.roundDnf() : app.addDnf())}>{app.t("dnf")}</button>
    {/if}
    <button class="ghost arrow" class:hidden={Boolean(round)} disabled={app.busy || !session.scramble.has_previous} title={app.t("previousScramble")} aria-label={app.t("previousScramble")} onclick={() => app.scramble(false)}>‹</button>
    <button class="scramble" disabled={app.busy} title={app.t("copyScramble")} onclick={() => app.scrambleClick(scramble)}>{scramble}</button>
    <button class="ghost arrow" class:hidden={Boolean(round)} disabled={app.busy} title={app.t("nextScramble")} aria-label={app.t("nextScramble")} onclick={() => app.scramble(true)}>›</button>
  </div>
  {#if round}
    <!-- in gara niente caso né suggerimenti -->
  {:else if session.scramble.case_name}
    <!-- il nome del caso si vede solo a timer fermo: durante la solve sarebbe un aiuto -->
    <div class="case muted" class:hidden={app.busy}>
      <span class="case-icon"><CaseIcon cells={session.scramble.case_cells} view={session.scramble.case_view} size={session.scramble.case_size} rings={session.scramble.case_rings} faces={session.scramble.faces} /></span>
      <span>{app.t("caseLabel")}: <strong>{session.scramble.case_name}</strong></span>
    </div>
  {:else if app.event?.hint}
    <div class="case muted">{app.event.hint}</div>
  {/if}

  <!-- sopra il resto, senza spostare il tempo -->
  <div class="records-anchor">
    {#if app.records.length}
      <button class="records" title={app.t("dismiss")} onclick={() => app.showRecords([])}>
        {#each app.records as line, i (i)}<span>{line}</span>{/each}
      </button>
    {/if}
  </div>

  <div class="stage">
    {#if app.manual && !app.busy}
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
      <div class="hint muted" class:bad={manualError}>{manualError ? app.t("invalidTime") : app.t("manualHint")}</div>
    {:else}
      <div class="time num" style:color="var(--{app.display.tone.replaceAll('_', '-')})">{app.display.text}</div>
    {/if}

    <div class="under" class:hidden={app.busy || !last}>
      <!-- il tempo del timer si mostra solo quando è diverso da quello finale -->
      <span class="raw muted num" class:hidden={!last || last.pen === 0 || !last.raw}>{app.t("rawTime")} {last?.raw}</span>
      <div class="actions">
        <button class:on={last?.pen === 0} disabled={!last} onclick={() => last && app.penalty(last, 0)}>{app.t("ok")}</button>
        <button class:on={last?.pen === 2000} disabled={!last?.raw} onclick={() => last && app.penalty(last, 2000)}>{app.t("plus2")}</button>
        <button class:on={last?.pen === -1} disabled={!last} onclick={() => last && app.penalty(last, -1)}>{app.t("dnf")}</button>
        <button class="danger" disabled={!last} onclick={() => last && app.remove(last)}>{app.t("delete")}</button>
      </div>
      <div class="averages num muted" class:hidden={app.focus || session.info.kind === "training"}>
        <button class="ghost" disabled={!last?.ao5} title={app.t("averageHint")} onclick={() => app.openAverage("ao5", app.rows.length - 1)}>ao5 <strong>{last?.ao5 || "-"}</strong></button>
        <button class="ghost" disabled={!last?.ao12} title={app.t("averageHint")} onclick={() => app.openAverage("ao12", app.rows.length - 1)}>ao12 <strong>{last?.ao12 || "-"}</strong></button>
      </div>
    </div>
  </div>

  {#if app.settings.preview_show !== false && puzzle}
    <div class="preview-box" class:hidden={app.busy}>
      <PuzzlePreview {puzzle} {scramble} faceLetters={round ? "" : session.scramble.faces} />
      {#if puzzle !== "clock"}
        <button class="ghost mode" title={app.t(flat ? "show3d" : "show2d")} onclick={() => app.setSetting("preview_mode", flat ? "3d" : "2d")}>{flat ? "3D" : "2D"}</button>
      {/if}
    </div>
  {/if}
</main>

<style>
  .center {
    grid-row: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
    min-height: 0;
  }

  .round-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    width: 100%;
    margin-bottom: 8px;
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    font-size: 13px;
  }

  .round-bar b {
    color: var(--text);
  }

  .round-bar .need {
    color: var(--pb);
  }

  .round-bar .grow {
    flex: 1;
  }

  .round-bar button {
    padding: 4px 10px;
    font-size: 12px;
  }

  .scramble-box {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
  }

  .scramble {
    flex: 1;
    min-width: 0;
    border-color: transparent;
    background: transparent;
    font-family: var(--font-mono);
    font-size: clamp(15px, 1.7vw, 24px);
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    text-align: center;
  }

  .scramble:active:not(:disabled) {
    transform: none;
  }

  .scramble:disabled {
    opacity: 1;
    cursor: default;
  }

  .arrow {
    padding: 4px 10px;
    font-size: 18px;
  }

  .dnf-now {
    font-size: 12px;
  }

  .case {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin-top: 4px;
    font-size: 13px;
    text-align: center;
  }

  .case-icon {
    width: 44px;
    height: 44px;
  }

  .stage {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    min-height: 0;
  }

  .time {
    font-family: var(--font-display);
    font-size: clamp(64px, min(13vw, 24vh), 180px);
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
    white-space: nowrap;
  }

  .manual {
    width: min(520px, 80%);
    padding: 12px 16px;
    font-family: var(--font-display);
    font-size: 64px;
    font-weight: 600;
    text-align: center;
  }

  .manual.error {
    border-color: var(--danger);
  }

  .hint {
    font-size: 13px;
  }

  .hint.bad {
    color: var(--danger);
  }

  .under {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }

  .hidden {
    visibility: hidden;
  }

  .raw {
    font-size: 13px;
  }

  .actions {
    display: flex;
    gap: 6px;
  }

  .actions button {
    min-width: 64px;
  }

  .averages {
    display: flex;
    gap: 8px;
    font-size: 15px;
  }

  .averages button {
    color: inherit;
  }

  .averages button:disabled {
    opacity: 1;
  }

  /* i record fatti con l'ultima solve: compaiono sotto lo scramble e spariscono da soli */
  .records-anchor {
    position: relative;
    width: 100%;
    height: 0;
    z-index: 1;
  }

  .records {
    position: absolute;
    top: 8px;
    left: 50%;
    translate: -50% 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    max-width: 100%;
    padding: 8px 16px;
    border-color: var(--pb);
    background: color-mix(in srgb, var(--pb) 12%, var(--surface));
    color: var(--pb);
    font-weight: 600;
    animation: records-in var(--normal) var(--ease-out);
  }

  @keyframes records-in {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
  }

  .averages strong {
    color: var(--text);
  }

  .preview-box {
    position: relative;
    width: min(100%, 360px);
    height: clamp(110px, 24vh, 230px);
    flex: none;
  }

  .mode {
    position: absolute;
    right: 0;
    bottom: 0;
    padding: 2px 8px;
    font-size: 12px;
    color: var(--muted);
    opacity: 0;
    transition: opacity var(--fast) ease;
  }

  .preview-box:hover .mode,
  .mode:focus-visible {
    opacity: 1;
  }
</style>
