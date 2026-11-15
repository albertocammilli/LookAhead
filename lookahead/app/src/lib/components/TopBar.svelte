<script lang="ts">
  // Barra in alto: evento, sessione, modalità (Timer o Algorithm trainer) e impostazioni.
  // Le modalità stanno in un posto solo.
  import { app } from "$lib/app.svelte";
  import type { TextKey } from "$lib/i18n";

  const session = $derived(app.session!);
  const boot = $derived(app.boot!);
  const here = $derived(app.sessions.filter((s) => s.event === session.info.event));
  // con "solo le sessioni dell'evento scelto" le altre non compaiono nell'elenco
  const elsewhere = $derived(app.settings.sessions_filter_event ? [] : app.sessions.filter((s) => s.event !== session.info.event));

  function changeMode(value: string) {
    if (value === "timer") app.selectEvent(session.info.event);
    else if (value) app.openTraining(value);
  }
</script>

<header class="bar">
  <strong class="brand">{boot.name}</strong>
  <select aria-label={app.t("event")} value={session.info.event} disabled={app.locked} onchange={(e) => app.selectEvent(e.currentTarget.value)}>
    <optgroup label="WCA">
      {#each boot.events.filter((e) => e.wca) as event (event.id)}
        <option value={event.id}>{event.name}</option>
      {/each}
    </optgroup>
    <optgroup label={app.t("nonWca")}>
      {#each boot.events.filter((e) => !e.wca) as event (event.id)}
        <option value={event.id}>{event.name}</option>
      {/each}
    </optgroup>
  </select>
  <select class="session" aria-label={app.t("session")} value={session.info.id} disabled={app.locked} onchange={(e) => app.selectSession(e.currentTarget.value)}>
    {#each here as s (s.id)}
      <option value={s.id}>{s.name} · {s.count}</option>
    {/each}
    {#if elsewhere.length}
      <optgroup label={app.t("otherEvents")}>
        {#each elsewhere as s (s.id)}
          <option value={s.id}>{s.name} · {s.count}</option>
        {/each}
      </optgroup>
    {/if}
  </select>
  <button class="ghost icon" disabled={app.locked} title={app.t("newSession")} aria-label={app.t("newSession")} onclick={app.newSession}>+</button>
  <button class="ghost" disabled={app.locked} title={app.t("sessionsManage")} onclick={() => (app.showSessions = true)}>{app.t("sessions")}</button>

  <span class="grow"></span>

  {#if app.event?.training.length}
    <select aria-label={app.t("mode")} disabled={app.locked} value={session.info.kind === "training" ? "" : "timer"} onchange={(e) => changeMode(e.currentTarget.value)}>
      <option value="timer">{app.t("timer")}</option>
      {#if session.info.kind === "training"}<option value="">{app.t("trainer")}</option>{/if}
      <optgroup label={app.t("trainer")}>
        {#each app.event.training as set (set)}
          <option value={set}>{set.toUpperCase()}</option>
        {/each}
      </optgroup>
    </select>
  {/if}
  {#if app.stackmatStatus.code !== "off"}
    <!-- l'ingresso audio è in ascolto: verde con il timer collegato -->
    <span class="ear {app.stackmatStatus.code}" title={app.t(`audio_${app.stackmatStatus.code}` as TextKey, app.stackmatStatus.detail)}>
      <i></i>Stackmat
    </span>
  {/if}
  {#if app.round}
    <button class="danger" disabled={app.busy} onclick={() => app.cancelRound()}>{app.t("roundQuit")}</button>
  {:else}
    <button class="ghost" disabled={app.busy} onclick={() => app.openRoundSetup()}>{app.t("competition")}</button>
  {/if}
  {#if app.training && !app.round}
    <button disabled={app.busy} onclick={() => (app.showCases = true)}>{app.t("cases")} <span class="num muted">{app.training.selected}/{app.training.total}</span></button>
  {/if}
  <button class="ghost" disabled={app.locked} onclick={() => (app.showProfile = true)}>{app.t("profile")}</button>
  <button class="ghost" class:on={app.focus} disabled={app.busy} title={app.t("focusHint")} aria-pressed={app.focus} onclick={() => app.toggleFocus()}>{app.t("focus")}</button>
  <button class="ghost" disabled={app.busy} onclick={() => (app.showSettings = true)}>{app.t("settings")}</button>
</header>

<style>
  .bar {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .bar :global(button) {
    white-space: nowrap;
  }

  .brand {
    margin-right: 8px;
    font-family: var(--font-display);
    font-size: 16px;
    white-space: nowrap;
  }

  select {
    min-width: 0;
  }

  .session {
    flex: 0 1 240px;
    text-overflow: ellipsis;
  }

  .icon {
    padding: 6px 10px;
    font-size: 16px;
    line-height: 1;
  }

  .grow {
    flex: 1;
  }

  .ear {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 6px;
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
  }

  .ear i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--timer-inspect);
  }

  .ear.ok i {
    background: var(--ok);
  }

  .ear.error i,
  .ear.nodevice i {
    background: var(--danger);
  }
</style>
