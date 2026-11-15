<script lang="ts">
  // I tempi che compongono una media, con quelli esclusi tra parentesi.
  import { app } from "$lib/app.svelte";
  import type { AverageDetail } from "$lib/api";

  let { detail }: { detail: AverageDetail } = $props();

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  const close = () => (app.average = null);
  const subtitle = $derived(
    app.t("solvesRange", detail.first + 1, detail.last + 1) +
      "  ·  " +
      (detail.trimmed > 1 ? app.t("trimmedMany", detail.trimmed) : detail.trimmed === 1 ? app.t("trimmedOne") : app.t("trimmedNone")),
  );

  function open(id: string) {
    close();
    app.select(id);
  }

  function copy() {
    navigator.clipboard.writeText(detail.text).then(() => app.notify(app.t("copied")));
  }
</script>

<dialog bind:this={dialog} onclose={close}>
  <header>
    <div>
      <h2><span class="kind">{detail.kind}</span> <span class="num">{detail.value}</span></h2>
      <p class="muted">{subtitle}</p>
    </div>
    <button class="ghost" onclick={copy}>{app.t("copy")}</button>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("close")}</button>
  </header>

  <div class="tiles num">
    <div><span class="muted">{app.t("best")}</span><strong class="pb">{detail.best}</strong></div>
    <div><span class="muted">{app.t("worst")}</span><strong>{detail.worst}</strong></div>
    <div><span class="muted">{app.t("deviation")}</span><strong>{detail.sigma}</strong></div>
    <div><span class="muted">{app.t("excluded")}</span><strong>{detail.trimmed * 2}</strong></div>
  </div>

  <div class="rows">
    {#each detail.rows as row (row.id)}
      <button class="row" class:out={row.excluded} title={app.t("openSolve")} onclick={() => open(row.id)}>
        <span class="n num">{row.index + 1}</span>
        <span class="t num" class:pb={row.tag === "best"}>{row.time}</span>
        <span class="tag muted">{row.tag === "best" ? app.t("bestTag") : row.tag === "worst" ? app.t("worstTag") : row.excluded ? app.t("excludedTag") : ""}</span>
        <span class="s">{row.scramble}</span>
      </button>
    {/each}
  </div>
</dialog>

<style>
  dialog {
    width: min(680px, calc(100vw - 48px));
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 16px 16px 8px 20px;
  }

  header div {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 22px;
  }

  .kind {
    color: var(--muted);
    font-weight: 400;
  }

  p {
    margin: 2px 0 0;
    font-size: 13px;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
    padding: 8px 20px 12px;
  }

  .tiles div {
    display: flex;
    flex-direction: column;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-small);
    background: var(--surface-2);
    font-size: 12px;
  }

  .tiles strong {
    font-size: 16px;
  }

  .pb {
    color: var(--pb);
  }

  .rows {
    min-height: 0;
    overflow-y: auto;
    padding: 0 8px 12px;
  }

  .row {
    display: grid;
    grid-template-columns: 48px 86px 70px minmax(0, 1fr);
    align-items: baseline;
    gap: 8px;
    width: 100%;
    padding: 6px 12px;
    border: 0;
    background: transparent;
    text-align: left;
    transition: none;
  }

  .row:hover {
    background: var(--surface-2);
  }

  .row:active:not(:disabled) {
    transform: none;
  }

  .n {
    color: var(--faint);
  }

  .t {
    font-weight: 600;
  }

  .out .t {
    color: var(--muted);
    font-weight: 400;
  }

  .tag {
    font-size: 12px;
  }

  .s {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
