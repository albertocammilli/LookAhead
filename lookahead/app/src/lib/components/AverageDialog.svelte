<script lang="ts">
  // I tempi che compongono una media, con quelli esclusi tra parentesi.
  import { app } from "$lib/app.svelte";
  import type { AverageDetail } from "$lib/api";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";

  let { detail }: { detail: AverageDetail } = $props();

  let shell = $state<Dialog>();
  // la solve scelta si apre quando la finestra è uscita
  let picked: string | null = null;

  const subtitle = $derived(
    app.t("solvesRange", detail.first + 1, detail.last + 1) +
      " · " +
      (detail.trimmed > 1 ? app.t("trimmedMany", detail.trimmed) : detail.trimmed === 1 ? app.t("trimmedOne") : app.t("trimmedNone")),
  );

  function closed() {
    app.average = null;
    if (picked) app.select(picked);
  }

  function open(id: string) {
    picked = id;
    shell?.close();
  }

  function copy() {
    navigator.clipboard.writeText(detail.text).then(() => app.notify(app.t("copied")));
  }

  const tagOf = (tag: string, excluded: boolean) => (tag === "best" ? app.t("bestTag") : tag === "worst" ? app.t("worstTag") : excluded ? app.t("excludedTag") : "");
</script>

<Dialog bind:this={shell} title={detail.kind} {subtitle} icon="bars" width={460} onclose={closed}>
  <div class="summary num">
    <strong class="value">{detail.value}</strong>
    <dl>
      <div><dt>{app.t("best")}</dt><dd class="pb">{detail.best}</dd></div>
      <div><dt>{app.t("worst")}</dt><dd>{detail.worst}</dd></div>
      <div><dt>{app.t("deviation")}</dt><dd>{detail.sigma}</dd></div>
    </dl>
  </div>

  <ul>
    {#each detail.rows as row (row.id)}
      <li>
        <button class="row" class:out={row.excluded} title={app.t("openSolve")} onclick={() => open(row.id)}>
          <span class="n num">{row.index + 1}</span>
          <span class="t num" class:pb={row.tag === "best"}>{row.time}</span>
          <span class="s">{row.scramble}</span>
          <span class="tag">{tagOf(row.tag, row.excluded)}</span>
        </button>
      </li>
    {/each}
  </ul>

  {#snippet footer()}
    <button onclick={copy}><Icon name="copy" size={15} />{app.t("copy")}</button>
  {/snippet}
</Dialog>

<style>
  .summary {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--s-2) var(--s-5);
    padding-bottom: var(--s-4);
  }

  .value {
    font-family: var(--font-display);
    font-size: var(--fs-2xl);
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.1;
  }

  dl {
    display: flex;
    gap: var(--s-5);
    margin: 0;
  }

  dl div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  dt {
    color: var(--muted);
    font-size: var(--fs-sm);
    white-space: nowrap;
  }

  dd {
    margin: 0;
    font-weight: 600;
  }

  .pb {
    color: var(--pb);
  }

  ul {
    margin: 0 calc(var(--s-2) * -1);
    padding: var(--s-2) 0 0;
    border-top: 1px solid var(--line);
    list-style: none;
  }

  .row {
    display: grid;
    grid-template-columns: 2.6rem 4.6rem minmax(0, 1fr) auto;
    align-items: baseline;
    justify-content: stretch;
    gap: var(--s-3);
    width: 100%;
    min-height: 32px;
    padding: 6px var(--s-2);
    border: 0;
    border-radius: var(--radius-small);
    background: transparent;
    color: var(--text);
    text-align: left;
    white-space: normal;
    transition: none;
  }

  @media (hover: hover) and (pointer: fine) {
    .row:hover:not(:disabled) {
      background: var(--hover);
    }
  }

  .row:active:not(:disabled) {
    transform: none;
    background: var(--pressed);
  }

  .n {
    color: var(--faint);
    font-size: var(--fs-sm);
    text-align: right;
  }

  .t {
    font-weight: 600;
  }

  .out .t {
    color: var(--muted);
    font-weight: 400;
  }

  .s {
    min-width: 0;
    color: var(--muted);
    font-family: var(--font-scramble);
    font-size: var(--fs-sm);
    line-height: 1.45;
    overflow-wrap: anywhere;
  }

  .tag {
    color: var(--faint);
    font-size: var(--fs-sm);
    white-space: nowrap;
  }
</style>
