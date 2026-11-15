<script lang="ts">
  // Gestione delle sessioni: ordine, nome, eliminazione, apertura.
  import { app } from "$lib/app.svelte";

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  const eventName = (id: string) => app.boot?.events.find((e) => e.id === id)?.short ?? id;

  function open(id: string) {
    dialog?.close();
    app.selectSession(id);
  }
</script>

<dialog bind:this={dialog} onclose={() => (app.showSessions = false)}>
  <header>
    <h2>{app.t("sessions")}</h2>
    <button onclick={() => (dialog?.close(), app.newSession())}>{app.t("newSession")}</button>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("close")}</button>
  </header>
  <ul>
    {#each app.sessions as session, i (session.id)}
      <li class:current={session.id === app.session?.info.id}>
        <span class="moves">
          <button class="ghost" disabled={i === 0} title={app.t("moveUp")} aria-label={app.t("moveUp")} onclick={() => app.moveSession(session.id, -1)}>↑</button>
          <button class="ghost" disabled={i === app.sessions.length - 1} title={app.t("moveDown")} aria-label={app.t("moveDown")} onclick={() => app.moveSession(session.id, 1)}>↓</button>
        </span>
        <span class="name">{session.name}</span>
        <span class="muted num">{eventName(session.event)}{session.kind === "training" ? " · trainer" : ""} · {session.count}</span>
        <button onclick={() => open(session.id)}>{app.t("sessionOpen")}</button>
        <button class="ghost" onclick={() => app.renameSession(session)}>{app.t("rename")}</button>
        <button class="ghost danger" disabled={app.sessions.length < 2} onclick={() => app.deleteSession(session)}>{app.t("delete")}</button>
      </li>
    {/each}
  </ul>
</dialog>

<style>
  dialog {
    width: min(720px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px 12px 20px;
    border-bottom: 1px solid var(--line);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 16px;
  }

  ul {
    min-height: 0;
    overflow-y: auto;
    margin: 0;
    padding: 8px 12px 12px;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-radius: var(--radius-small);
    font-size: 13px;
  }

  li.current {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }

  .moves {
    display: flex;
  }

  .moves button {
    padding: 2px 7px;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }

  li button {
    padding: 3px 9px;
    font-size: 12px;
  }
</style>
