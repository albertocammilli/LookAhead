<script lang="ts">
  // In cima alla colonna sinistra: nome dell'app con profilo e impostazioni, poi evento,
  // sessione, come si inserisce il tempo e le due viste speciali (Gara, Algorithm trainer).
  // Ogni scelta sta in un posto solo.
  import { app } from "$lib/app.svelte";
  import type { TextKey } from "$lib/i18n";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Segmented from "./Segmented.svelte";
  import Select, { type SelectOption } from "./Select.svelte";

  const session = $derived(app.session!);
  const boot = $derived(app.boot!);
  const training = $derived(session.info.kind === "training");

  const eventOptions = $derived<SelectOption[]>(boot.events.map((e) => ({ value: e.id, label: e.name, group: e.wca ? undefined : app.t("nonWca") })));

  // prima le sessioni dell'evento scelto; le altre solo se non c'è il filtro per evento
  const sessionOptions = $derived.by<SelectOption[]>(() => {
    const option = (s: (typeof app.sessions)[number], group?: string): SelectOption => ({ value: s.id, label: s.name, hint: String(s.count), group });
    const here = app.sessions.filter((s) => s.event === session.info.event).map((s) => option(s));
    const elsewhere = app.settings.sessions_filter_event ? [] : app.sessions.filter((s) => s.event !== session.info.event).map((s) => option(s, app.t("otherEvents")));
    return [...here, ...elsewhere];
  });

  let moreMenu = $state<Menu>();
  let moreButton = $state<HTMLButtonElement>();
  const moreItems = $derived<MenuItem[]>([
    { label: app.t("newSession"), icon: "plus", onpick: () => app.newSession() },
    { label: app.t("rename"), icon: "pencil", onpick: () => app.renameSession() },
    { label: app.t("sessionsManage"), icon: "list", onpick: () => (app.showSessions = true) },
    { separator: true },
    { label: app.t("deleteSession"), icon: "trash", danger: true, disabled: app.sessions.length < 2, onpick: () => app.deleteSession() },
  ]);

  let trainerMenu = $state<Menu>();
  let trainerButton = $state<HTMLButtonElement>();
  const sets = $derived(app.event?.training ?? []);
  const trainerItems = $derived<MenuItem[]>([
    ...sets.map((set): MenuItem => ({ label: set.toUpperCase(), checked: training && app.training?.set === set, onpick: () => app.openTraining(set) })),
    ...(training ? ([{ separator: true }, { label: app.t("backToTimer"), icon: "timer", onpick: () => app.selectEvent(session.info.event) }] as MenuItem[]) : []),
  ]);
</script>

<div class="brand">
  <img src="/logo.svg" alt="" width="22" height="22" />
  <strong>{boot.name}</strong>
  <span class="grow"></span>
  <button class="icon-btn" disabled={app.locked} title={app.t("profile")} aria-label={app.t("profile")} onclick={() => (app.showProfile = true)}><Icon name="user" size={17} /></button>
  <button class="icon-btn" disabled={app.busy} title={app.t("settings")} aria-label={app.t("settings")} onclick={() => (app.showSettings = true)}><Icon name="settings" size={17} /></button>
</div>

<section class="panel controls">
  <!-- evento e sessione si spiegano da soli: niente didascalie sopra -->
  <div class="field">
    <Select value={session.info.event} options={eventOptions} disabled={app.locked} icon="cube" label={app.t("event")} onchange={(id) => app.selectEvent(id)} />
  </div>
  <div class="field">
    <div class="line">
      <Select value={session.info.id} options={sessionOptions} disabled={app.locked} label={app.t("session")} onchange={(id) => app.selectSession(id)} />
      <button bind:this={moreButton} class="icon-btn" disabled={app.locked} title={app.t("sessionActions")} aria-label={app.t("sessionActions")} onclick={() => moreButton && moreMenu?.open(moreButton, { align: "end" })}><Icon name="more" /></button>
    </div>
  </div>
  <Menu bind:this={moreMenu} items={moreItems} label={app.t("sessionActions")} />

  <Segmented
    value={app.manual ? "manual" : "space"}
    label={app.t("inputMethod")}
    disabled={app.locked}
    options={[
      { value: "space", label: app.t("timer"), icon: "timer" },
      { value: "manual", label: app.t("inputManualShort"), icon: "keyboard" },
    ]}
    onchange={(value) => app.setSetting("input_method", value)}
  />
  {#if ["ok", "error", "nodevice"].includes(app.stackmatStatus.code) && !app.manual}
    <!-- lo Stackmat si nomina solo quando c'è qualcosa da dire: collegato, o un problema.
         "In ascolto" è lo stato normale e si vede nelle impostazioni -->
    <p class="ear {app.stackmatStatus.code}"><i></i><span>{app.t(`audio_${app.stackmatStatus.code}` as TextKey, app.stackmatStatus.detail)}</span></p>
  {/if}

  <div class="modes">
    <button disabled={app.locked} onclick={() => app.openRoundSetup()}><Icon name="trophy" size={15} />{app.t("competition")}</button>
    <button bind:this={trainerButton} class:on={training} disabled={app.locked || !sets.length} title={sets.length ? undefined : app.t("trainerNone")} onclick={() => trainerButton && trainerMenu?.open(trainerButton, { match: true })}>
      <Icon name="layers" size={15} /><span class="clip">{training && app.training ? app.training.set.toUpperCase() : app.t("trainerShort")}</span>
    </button>
  </div>
  <Menu bind:this={trainerMenu} items={trainerItems} label={app.t("trainer")} />
  {#if training && app.training}
    <button class="cases" disabled={app.busy} onclick={() => (app.showCases = true)}>
      <Icon name="grid" size={15} /><span>{app.t("cases")}</span><span class="grow"></span><span class="num muted">{app.training.selected}/{app.training.total}</span>
    </button>
  {/if}
</section>

<style>
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 34px;
    padding: 0 2px 0 6px;
    flex: none;
  }

  .brand strong {
    font-family: var(--font-display);
    font-size: var(--fs-lg);
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .grow {
    flex: 1;
  }

  .controls {
    flex: none;
    gap: var(--s-3);
    padding: var(--pad);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .field :global(.select) {
    width: 100%;
  }

  .line {
    display: flex;
    gap: 4px;
    min-width: 0;
  }

  .modes {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--s-2);
  }

  .modes button {
    min-width: 0;
  }

  .clip {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cases {
    justify-content: flex-start;
    gap: 8px;
  }

  .ear {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: -4px;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .ear span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ear i {
    width: 7px;
    height: 7px;
    flex: none;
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

  /* finestra bassa: meno aria, più righe per la lista */
  @media (max-height: 760px) {
    .controls {
      gap: var(--s-2);
      padding: var(--s-3);
    }
  }
</style>
