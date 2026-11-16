<script lang="ts">
  // Gestione delle sessioni: ordine, nome, eliminazione, apertura.
  import { app } from "$lib/app.svelte";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";

  let shell = $state<Dialog>();
  // quello che si fa quando la finestra è uscita: aprire una sessione o crearne una
  let after: (() => void) | null = null;

  const eventName = (id: string) => app.boot?.events.find((e) => e.id === id)?.short ?? id;

  function closed() {
    app.showSessions = false;
    after?.();
  }

  function leave(then: () => void) {
    after = then;
    shell?.close();
  }
</script>

<Dialog bind:this={shell} title={app.t("sessions")} icon="layers" width={520} onclose={closed}>
  <ul>
    {#each app.sessions as session, i (session.id)}
      {@const current = session.id === app.session?.info.id}
      <li class:current>
        <span class="moves">
          <button class="icon-btn small" disabled={i === 0} title={app.t("moveUp")} aria-label={app.t("moveUp")} onclick={() => app.moveSession(session.id, -1)}><Icon name="chevron-up" size={15} /></button>
          <button class="icon-btn small" disabled={i === app.sessions.length - 1} title={app.t("moveDown")} aria-label={app.t("moveDown")} onclick={() => app.moveSession(session.id, 1)}><Icon name="chevron-down" size={15} /></button>
        </span>
        <button class="open" title={app.t("sessionOpen")} aria-current={current} onclick={() => leave(() => app.selectSession(session.id))}>
          <span class="name" title={session.name}>{session.name}</span>
          <span class="meta num">{eventName(session.event)}{session.kind === "training" ? ` · ${app.t("trainerShort")}` : ""} · {session.count}</span>
        </button>
        <button class="icon-btn small" title={app.t("rename")} aria-label={app.t("rename")} onclick={() => app.renameSession(session)}><Icon name="pencil" size={14} /></button>
        <button class="icon-btn small danger" disabled={app.sessions.length < 2} title={app.t("delete")} aria-label={app.t("delete")} onclick={() => app.deleteSession(session)}><Icon name="trash" size={14} /></button>
      </li>
    {/each}
  </ul>

  {#snippet footer()}
    <button class="primary" onclick={() => leave(() => app.newSession())}><Icon name="plus" size={15} />{app.t("newSession")}</button>
  {/snippet}
</Dialog>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 calc(var(--s-2) * -1);
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--s-1);
    min-height: 40px;
    padding: 0 var(--s-2) 0 var(--s-1);
    border-radius: var(--radius-control);
  }

  li.current {
    background: var(--selection);
  }

  .moves {
    display: flex;
    flex: none;
  }

  /* le frecce dell'ordine restano in secondo piano finché non servono */
  .moves button {
    color: var(--faint);
  }

  /* la riga apre la sessione: nome a sinistra, evento e numero di solve a destra */
  .open {
    flex: 1;
    justify-content: space-between;
    gap: var(--s-3);
    min-width: 0;
    min-height: 36px;
    padding: 0 var(--s-2);
    border: 0;
    background: transparent;
    color: var(--text);
    text-align: left;
    transition: none;
  }

  @media (hover: hover) and (pointer: fine) {
    .open:hover:not(:disabled) {
      background: var(--hover);
    }

    .danger:hover:not(:disabled) {
      background: color-mix(in srgb, var(--danger) 14%, transparent);
      color: var(--danger);
    }
  }

  .open:active:not(:disabled) {
    transform: none;
    background: var(--pressed);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 500;
  }

  .current .name {
    font-weight: 600;
  }

  .meta {
    flex: none;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
</style>
