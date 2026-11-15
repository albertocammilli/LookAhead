<script lang="ts">
  // Schermata principale: barra in alto (evento, sessione, modalità), lista dei tempi a sinistra,
  // scramble e tempo al centro, statistiche e dettaglio della solve a destra.
  // Tutti i conti li fa il guscio Rust: qui si mostrano testi già pronti e si inoltrano i tasti
  // con l'istante in cui sono stati premuti.
  import { listen } from "@tauri-apps/api/event";
  import { api, type Boot, type KeyOut, type Patch, type Row, type SessionInfo, type SessionState, type Settings, type TimerOut } from "$lib/api";
  import { dateText, kindLabel, text, type TextKey } from "$lib/i18n";
  import TimesList from "$lib/components/TimesList.svelte";
  import SettingsDialog from "$lib/components/SettingsDialog.svelte";
  import "../app.css";

  let boot = $state<Boot | null>(null);
  let settings = $state<Settings>({});
  let sessions = $state<SessionInfo[]>([]);
  let session = $state<SessionState | null>(null);
  let display = $state({ text: "", tone: "timer_idle" });
  let timerState = $state("idle");
  let selected = $state<string | null>(null);
  let tab = $state<"stats" | "solve">("stats");
  let showSettings = $state(false);
  let toast = $state("");
  let manual = $state("");
  let manualError = $state(false);
  let commentDraft = $state("");

  const lang = $derived(String(settings.language ?? "en"));
  const t = (key: TextKey, ...values: (string | number)[]) => text(lang, key, ...values);
  const busy = $derived(timerState !== "idle");
  const rows = $derived(session?.rows ?? []);
  const lastRow = $derived(rows.length ? rows[rows.length - 1] : null);
  const selectedRow = $derived(rows.find((r) => r.id === selected) ?? null);
  // le azioni sotto il tempo valgono per la solve scelta, o per l'ultima
  const actionRow = $derived(selectedRow ?? lastRow);
  const currentEvent = $derived(boot?.events.find((e) => e.id === session?.info.event) ?? null);
  const isManual = $derived(settings.input_method === "manual");
  const eventSessions = $derived(sessions.filter((s) => s.event === session?.info.event));

  let toastTimer = 0;
  function notify(message: string) {
    toast = message;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (toast = ""), 3200);
  }

  function fail(error: unknown) {
    notify(String(error));
  }

  function applyBoot(value: Boot) {
    boot = value;
    settings = value.settings;
    sessions = value.sessions;
    session = value.session;
    display = value.display;
    selected = null;
  }

  function applySession(value: SessionState | null) {
    if (!value) return;
    session = value;
    selected = null;
    const last = value.rows[value.rows.length - 1];
    display = { text: last ? last.time : settings.millis ? "0.000" : "0.00", tone: "timer_idle" };
    api.sessionList().then((list) => (sessions = list));
  }

  function applyPatch(patch: Patch) {
    if (!session) return;
    session.rows.splice(patch.from, session.rows.length - patch.from, ...patch.rows);
    session.stats = patch.stats;
    session.summary = patch.summary;
    session.scramble = patch.scramble;
    session.can_undo = patch.can_undo;
    session.can_redo = patch.can_redo;
    session.info.count = patch.count;
    display = patch.display;
    if (selected && !session.rows.some((r) => r.id === selected)) selected = null;
    const info = sessions.find((s) => s.id === session!.info.id);
    if (info) info.count = patch.count;
  }

  function applyTimer(events: TimerOut[]) {
    for (const event of events) {
      if (event.type === "display") display = { text: event.text, tone: event.tone };
      else if (event.type === "state") timerState = event.state;
      else if (event.type === "stackmat_lost") notify(t("stackmatLost"));
      else if (event.type === "stackmat_rejected") notify(t("stackmatRejected", event.time));
    }
  }

  function applyKey(out: KeyOut) {
    applyTimer(out.events);
    if (out.patch) {
      applyPatch(out.patch);
      selected = null;
    }
  }

  $effect(() => {
    api.boot().then(applyBoot).catch(fail);
    const stop = listen<TimerOut[]>("timer", (event) => applyTimer(event.payload));
    return () => {
      stop.then((off) => off());
    };
  });

  $effect(() => {
    document.documentElement.dataset.theme = settings.theme === "light" ? "light" : "dark";
    document.documentElement.lang = lang;
  });

  $effect(() => {
    commentDraft = selectedRow?.comment ?? "";
  });

  // -- tastiera ----------------------------------------------------------------------------------

  /** Si sta scrivendo in un campo: la barra spaziatrice non deve avviare il timer. */
  function typing(target: EventTarget | null) {
    return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
  }

  function onKeyDown(e: KeyboardEvent) {
    if (showSettings) return;
    const space = e.code === "Space";
    if (e.key === "Escape") {
      if (busy) api.timerCancel().then(applyKey);
      else selected = null;
      return;
    }
    if (!busy && typing(e.target)) return;
    if (!busy && (e.ctrlKey || e.metaKey)) {
      if (e.key.toLowerCase() === "z") api.undoDelete().then(applySession).catch(fail);
      if (e.key.toLowerCase() === "y") api.redoDelete().then(applySession).catch(fail);
      return;
    }
    // a riposo conta solo la barra; durante la solve qualsiasi tasto può fermare il timer
    if (!space && timerState !== "running") return;
    e.preventDefault();
    if (e.repeat) return;
    api.timerKey(true, e.keyCode, space, e.timeStamp / 1000).then(applyKey);
  }

  function onKeyUp(e: KeyboardEvent) {
    if (showSettings) return;
    const space = e.code === "Space";
    if (!space && !busy) return;
    if (!busy && typing(e.target)) return;
    e.preventDefault();
    api.timerKey(false, e.keyCode, space, e.timeStamp / 1000).then(applyKey);
  }

  function onBlur() {
    if (busy) api.timerBlur().then(applyKey);
  }

  // -- azioni ------------------------------------------------------------------------------------

  function penalty(row: Row, code: number) {
    // un altro clic sullo stesso pulsante toglie la penalità
    api.setPenalty(row.id, row.pen === code ? 0 : code).then(applyPatch).catch(fail);
  }

  function remove(row: Row) {
    api.deleteSolve(row.id).then(applyPatch).catch(fail);
  }

  function submitManual() {
    if (!manual.trim()) return;
    api
      .manualEntry(manual)
      .then((patch) => {
        applyPatch(patch);
        manual = "";
        manualError = false;
      })
      .catch(() => (manualError = true));
  }

  function saveComment() {
    if (selectedRow && commentDraft.trim() !== selectedRow.comment) {
      api.setComment(selectedRow.id, commentDraft).then(applyPatch).catch(fail);
    }
  }

  function copyScramble() {
    if (!session) return;
    navigator.clipboard.writeText(session.scramble.text).then(() => notify(t("copied")));
  }

  function scramble(next: boolean) {
    (next ? api.nextScramble() : api.previousScramble()).then((info) => session && (session.scramble = info)).catch(fail);
  }

  function changeSetting(key: string, value: unknown) {
    api
      .setSetting(key, value)
      .then((out) => {
        settings = out.settings;
        const keep = selected;
        applySession(out.session);
        selected = keep;
      })
      .catch(fail);
  }

  function renameSession() {
    if (!session) return;
    const name = window.prompt(t("rename"), session.info.name);
    if (name && name.trim()) {
      api
        .renameSession(session.info.id, name)
        .then((list) => {
          sessions = list;
          session!.info.name = name.trim();
        })
        .catch(fail);
    }
  }

  function deleteSession() {
    if (session && window.confirm(t("deleteSessionAsk", session.info.name, session.info.count))) {
      api.deleteSession(session.info.id).then(applySession).catch(fail);
    }
  }

  function importLegacy() {
    api
      .importLegacy()
      .then((out) => {
        applyBoot(out.boot);
        notify(t("imported", out.sessions, out.solves));
      })
      .catch(fail);
  }

  function skipLegacy() {
    api.dismissLegacy().then(() => boot && (boot.legacy = null));
  }
</script>

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} onblur={onBlur} />

{#if boot && session}
  <div class="app" class:busy>
    <header class="bar">
      <strong class="brand">{boot.name}</strong>
      <select
        aria-label={t("event")}
        value={session.info.event}
        disabled={busy}
        onchange={(e) => api.selectEvent(e.currentTarget.value).then(applySession).catch(fail)}
      >
        <optgroup label="WCA">
          {#each boot.events.filter((e) => e.wca) as event (event.id)}
            <option value={event.id}>{event.name}</option>
          {/each}
        </optgroup>
        <optgroup label={t("nonWca")}>
          {#each boot.events.filter((e) => !e.wca) as event (event.id)}
            <option value={event.id}>{event.name}</option>
          {/each}
        </optgroup>
      </select>
      <select
        class="session"
        aria-label={t("session")}
        value={session.info.id}
        disabled={busy}
        onchange={(e) => api.selectSession(e.currentTarget.value).then(applySession).catch(fail)}
      >
        {#each eventSessions as s (s.id)}
          <option value={s.id}>{s.name} · {s.count}</option>
        {/each}
        <optgroup label="—">
          {#each sessions.filter((s) => s.event !== session?.info.event) as s (s.id)}
            <option value={s.id}>{s.name} · {s.count}</option>
          {/each}
        </optgroup>
      </select>
      <button class="ghost" disabled={busy} title={t("newSession")} onclick={() => api.newSession(null, null).then(applySession).catch(fail)}>＋</button>
      <button class="ghost" disabled={busy} onclick={renameSession}>{t("rename")}</button>
      <button class="ghost danger" disabled={busy} onclick={deleteSession}>{t("delete")}</button>

      <span class="grow"></span>

      {#if currentEvent && currentEvent.training.length}
        <select
          aria-label={t("trainer")}
          disabled={busy}
          value={session.info.kind === "training" ? "" : "timer"}
          onchange={(e) => {
            const value = e.currentTarget.value;
            if (value === "timer") api.selectEvent(session!.info.event).then(applySession).catch(fail);
            else if (value) api.openTraining(value).then(applySession).catch(fail);
          }}
        >
          <option value="timer">{t("timer")}</option>
          {#if session.info.kind === "training"}<option value="">{t("trainer")}</option>{/if}
          <optgroup label={t("trainer")}>
            {#each currentEvent.training as set (set)}
              <option value={set}>{set.toUpperCase()}</option>
            {/each}
          </optgroup>
        </select>
      {/if}
      <button class="ghost" disabled={busy} onclick={() => (showSettings = true)}>{t("settings")}</button>
    </header>

    {#if boot.legacy}
      <div class="banner">
        <div>
          <strong>{t("importTitle")}</strong>
          <span class="muted">{t("importText", boot.legacy.sessions, boot.legacy.solves)}</span>
        </div>
        <button class="primary" onclick={importLegacy}>{t("importDo")}</button>
        <button class="ghost" onclick={skipLegacy}>{t("importSkip")}</button>
      </div>
    {/if}

    <aside class="left panel">
      <div class="summary num">
        <span><strong>{session.summary.solved}</strong>/{session.summary.count} {t("solves")}</span>
        <span class="muted">{t("mean")} <strong>{session.summary.mean}</strong></span>
      </div>
      {#if rows.length}
        <TimesList {rows} {selected} timeLabel={t("timeColumn")} onselect={(id) => ((selected = selected === id ? null : id), (tab = selected ? "solve" : "stats"))} />
      {:else}
        <div class="empty">
          <strong>{t("noSolves")}</strong>
          <span class="muted">{isManual ? t("manualHint") : t("noSolvesHint")}</span>
        </div>
      {/if}
    </aside>

    <main class="center">
      <div class="scramble-box">
        <button class="ghost small" disabled={busy || !session.scramble.has_previous} title={t("previousScramble")} onclick={() => scramble(false)}>‹</button>
        <button class="scramble" disabled={busy} title={t("copyScramble")} onclick={copyScramble}>{session.scramble.text}</button>
        <button class="ghost small" disabled={busy} title={t("nextScramble")} onclick={() => scramble(true)}>›</button>
      </div>
      {#if session.scramble.case_name}
        <div class="case muted">{t("caseLabel")}: <strong>{session.scramble.case_name}</strong></div>
      {:else if currentEvent?.hint}
        <div class="case muted">{currentEvent.hint}</div>
      {/if}

      <div class="stage">
        {#if isManual && !busy}
          <input
            class="manual num"
            class:error={manualError}
            type="text"
            inputmode="decimal"
            placeholder={display.text}
            bind:value={manual}
            oninput={() => (manualError = false)}
            onkeydown={(e) => e.key === "Enter" && submitManual()}
            aria-label={t("manualHint")}
          />
          <div class="hint muted">{manualError ? t("invalidTime") : t("manualHint")}</div>
        {:else}
          <div class="time num" style:color="var(--{display.tone.replaceAll('_', '-')})">{display.text}</div>
        {/if}

        {#if !busy && actionRow}
          <div class="under">
            <!-- il tempo del timer si mostra solo quando è diverso da quello finale -->
            {#if actionRow.pen !== 0 && actionRow.raw}
              <span class="raw muted num">{t("rawTime")} {actionRow.raw}</span>
            {/if}
            <div class="actions">
              <button class:on={actionRow.pen === 0} onclick={() => penalty(actionRow!, 0)}>{t("ok")}</button>
              <button class:on={actionRow.pen === 2000} disabled={!actionRow.raw} onclick={() => penalty(actionRow!, 2000)}>{t("plus2")}</button>
              <button class:on={actionRow.pen === -1} onclick={() => penalty(actionRow!, -1)}>{t("dnf")}</button>
              <button class="danger" onclick={() => remove(actionRow!)}>{t("delete")}</button>
            </div>
            <div class="averages num muted">
              <span>ao5 <strong>{lastRow?.ao5 || "-"}</strong></span>
              <span>ao12 <strong>{lastRow?.ao12 || "-"}</strong></span>
            </div>
          </div>
        {/if}
      </div>
    </main>

    <aside class="right panel">
      <div class="tabs">
        <button class="ghost" class:on={tab === "stats"} onclick={() => (tab = "stats")}>{t("statistics")}</button>
        <button class="ghost" class:on={tab === "solve"} onclick={() => (tab = "solve")}>{t("solve")}</button>
        <span class="grow"></span>
        <button class="ghost small" disabled={busy || !session.can_undo} title="{t('undo')} (Ctrl+Z)" onclick={() => api.undoDelete().then(applySession).catch(fail)}>↶</button>
        <button class="ghost small" disabled={busy || !session.can_redo} title="{t('redo')} (Ctrl+Y)" onclick={() => api.redoDelete().then(applySession).catch(fail)}>↷</button>
      </div>
      {#if tab === "stats"}
        <table class="stats num">
          <thead>
            <tr><th></th><th>{t("current")}</th><th>{t("best")}</th></tr>
          </thead>
          <tbody>
            {#each session.stats as stat (stat.kind)}
              <tr>
                <th>{kindLabel(lang, stat.kind)}</th>
                <td>{stat.current}</td>
                <td class="best">{stat.best}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else if selectedRow}
        <div class="detail">
          <div class="big num" class:pb={selectedRow.pb}>{selectedRow.time}</div>
          <dl>
            <dt>{t("date")}</dt>
            <dd class="num">{dateText(lang, selectedRow.date)}</dd>
            {#if selectedRow.pen !== 0 && selectedRow.raw}
              <dt>{t("rawTime")}</dt>
              <dd class="num">{selectedRow.raw}</dd>
            {/if}
            {#if selectedRow.case}
              <dt>{t("caseLabel")}</dt>
              <dd>{selectedRow.case}</dd>
            {/if}
            <dt>{t("scramble")}</dt>
            <dd class="mono selectable">{selectedRow.scramble || "-"}</dd>
          </dl>
          <label class="comment">
            <span class="muted">{t("comment")}</span>
            <textarea rows="3" placeholder={t("commentHint")} bind:value={commentDraft} onblur={saveComment}></textarea>
          </label>
        </div>
      {:else}
        <div class="empty"><span class="muted">{t("noSolveSelected")}</span></div>
      {/if}
    </aside>
  </div>

  {#if showSettings}
    <SettingsDialog {settings} onchange={changeSetting} onclose={() => (showSettings = false)} />
  {/if}
  {#if toast}
    <div class="toast" role="status">{toast}</div>
  {/if}
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr) 320px;
    grid-template-rows: auto auto minmax(0, 1fr);
    gap: var(--gap);
    height: 100vh;
    padding: var(--gap);
  }

  .bar {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .brand {
    margin-right: 8px;
    font-family: var(--font-display);
    font-size: 16px;
  }

  .session {
    max-width: 260px;
  }

  .grow {
    flex: 1;
  }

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
  }

  .panel {
    grid-row: 3;
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    /* durante ispezione e solve i pannelli si spengono: resta il tempo */
    transition: opacity var(--normal) ease;
  }

  .busy .panel,
  .busy .bar {
    opacity: 0.25;
    pointer-events: none;
  }

  .summary {
    display: flex;
    justify-content: space-between;
    padding: 12px;
    border-bottom: 1px solid var(--line);
  }

  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 24px;
    text-align: center;
  }

  .center {
    grid-row: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
    min-height: 0;
  }

  .scramble-box {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
  }

  .scramble {
    flex: 1;
    border-color: transparent;
    background: transparent;
    font-family: var(--font-mono);
    font-size: clamp(15px, 1.7vw, 24px);
    line-height: 1.45;
    white-space: pre-wrap;
    text-align: center;
  }

  .scramble:active:not(:disabled) {
    transform: none;
  }

  .scramble:disabled {
    opacity: 1;
  }

  .small {
    padding: 4px 10px;
    font-size: 18px;
  }

  .case {
    margin-top: 4px;
    font-size: 13px;
    text-align: center;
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
    font-size: clamp(72px, 13vw, 180px);
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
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

  .under {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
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
    gap: 24px;
    font-size: 15px;
  }

  .averages strong {
    color: var(--text);
  }

  .tabs {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px;
    border-bottom: 1px solid var(--line);
  }

  .stats {
    width: 100%;
    border-collapse: collapse;
  }

  .stats th,
  .stats td {
    padding: 7px 14px;
    text-align: right;
    font-weight: 400;
  }

  .stats thead th {
    color: var(--faint);
    font-size: 12px;
  }

  .stats tbody th {
    text-align: left;
    color: var(--muted);
  }

  .stats tbody tr + tr {
    border-top: 1px solid var(--line);
  }

  .stats .best {
    color: var(--pb);
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    overflow-y: auto;
  }

  .big {
    font-family: var(--font-display);
    font-size: 40px;
    font-weight: 600;
  }

  .big.pb {
    color: var(--pb);
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    text-align: right;
  }

  .mono {
    font-family: var(--font-mono);
    font-size: 13px;
    text-align: left;
    grid-column: 1 / -1;
    white-space: pre-wrap;
  }

  .selectable {
    user-select: text;
  }

  .comment {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  textarea {
    resize: vertical;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 24px;
    transform: translateX(-50%);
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

  /* finestra stretta: il pannello di destra va sotto la lista */
  @media (max-width: 1100px) {
    .app {
      grid-template-columns: 280px minmax(0, 1fr);
      grid-template-rows: auto auto minmax(0, 1fr) minmax(0, 0.8fr);
    }

    .left {
      grid-row: 3;
    }

    .right {
      grid-row: 4;
      grid-column: 1;
    }

    .center {
      grid-row: 3 / 5;
    }
  }
</style>
