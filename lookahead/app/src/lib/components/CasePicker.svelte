<script lang="ts">
  // Scelta dei casi da allenare: gruppi e sottogruppi con una casella ciascuno e i disegni dei
  // casi. Sotto ogni caso il numero di solve e la media nella sessione. Nei set grandi i gruppi
  // partono chiusi e i disegni si fanno quando si aprono.
  import { app } from "$lib/app.svelte";
  import type { CaseItem, TrainingInfo } from "$lib/api";
  import type { TextKey } from "$lib/i18n";
  import CaseIcon from "./CaseIcon.svelte";

  let { info }: { info: TrainingInfo } = $props();

  const BIG_SET = 60;
  const COLORS = ["white", "yellow", "green", "blue", "red", "orange"];

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });

  // la scelta sta qui finché non si conferma
  // svelte-ignore state_referenced_locally
  let chosen = $state(new Set(info.groups.flatMap((g) => g.subs.flatMap((s) => s.cases.filter((c) => c.selected).map((c) => c.id)))));
  let open = $state(new Set<string>());

  const big = $derived(info.total > BIG_SET);
  const all = $derived(info.groups.flatMap((g) => g.subs.flatMap((s) => s.cases)));

  const count = (cases: CaseItem[]) => cases.filter((c) => chosen.has(c.id)).length;
  const label = (name: string, cases: CaseItem[]) => {
    const n = count(cases);
    return n > 0 && n < cases.length ? `${name}  (${n}/${cases.length})` : `${name}  (${cases.length})`;
  };

  function apply(cases: CaseItem[], on: boolean) {
    const next = new Set(chosen);
    for (const c of cases) on ? next.add(c.id) : next.delete(c.id);
    chosen = next;
  }

  // un clic sulla casella: tutti, a meno che ci siano già tutti
  const toggle = (cases: CaseItem[]) => apply(cases, count(cases) < cases.length);

  function toggleOpen(name: string) {
    const next = new Set(open);
    next.has(name) ? next.delete(name) : next.add(name);
    open = next;
  }

  const close = () => (app.showCases = false);

  function confirm() {
    app.setTrainingCases(all.filter((c) => chosen.has(c.id)).map((c) => c.id));
    close();
  }

  const colorName = (color: string) => app.t(`color_${color}` as TextKey);
</script>

<dialog bind:this={dialog} onclose={close}>
  <header>
    <div class="title">
      <h2>{app.t("casesTitle", info.set_name)}</h2>
      <p class="muted">{app.t("casesHint")}</p>
    </div>
    <label>
      <span class="muted">{app.t("pickOrder")}</span>
      <select value={info.pick} onchange={(e) => app.setTrainingSetting("training_pick", e.currentTarget.value)}>
        <option value="deck">{app.t("pickDeck")}</option>
        <option value="random">{app.t("pickRandom")}</option>
        <option value="real">{app.t("pickReal")}</option>
        <option value="adaptive">{app.t("pickAdaptive")}</option>
      </select>
    </label>
    <label>
      <span class="muted">{app.t("colorTop")}</span>
      <select value={info.top} onchange={(e) => app.setTrainingSetting("training_top", e.currentTarget.value)}>
        {#each COLORS as color (color)}<option value={color}>{colorName(color)}</option>{/each}
      </select>
    </label>
    <label>
      <span class="muted">{app.t("colorFront")}</span>
      <select value={info.front} onchange={(e) => app.setTrainingSetting("training_front", e.currentTarget.value)}>
        {#each info.fronts as color (color)}<option value={color}>{colorName(color)}</option>{/each}
      </select>
    </label>
  </header>

  <div class="body">
    {#each info.groups as group (group.name)}
      {@const cases = group.subs.flatMap((s) => s.cases)}
      {@const n = count(cases)}
      {@const shown = !big || open.has(group.name)}
      <section>
        <div class="group">
          {#if big}
            <button class="ghost arrow" aria-expanded={shown} title={app.t("showCases")} onclick={() => toggleOpen(group.name)}>{shown ? "▾" : "▸"}</button>
          {/if}
          <label class="check strong">
            <input type="checkbox" checked={n === cases.length} indeterminate={n > 0 && n < cases.length} onchange={() => toggle(cases)} />
            <span>{label(group.name, cases)}</span>
          </label>
        </div>
        {#if shown}
          {#each group.subs as sub (sub.name)}
            {#if sub.name && group.subs.length > 1}
              {@const m = count(sub.cases)}
              <label class="check sub">
                <input type="checkbox" checked={m === sub.cases.length} indeterminate={m > 0 && m < sub.cases.length} onchange={() => toggle(sub.cases)} />
                <span>{label(sub.name, sub.cases)}</span>
              </label>
            {/if}
            <div class="tiles">
              {#each sub.cases as item (item.id)}
                <button class="tile" class:on={chosen.has(item.id)} aria-pressed={chosen.has(item.id)} title="{item.name}&#10;{item.alg}" onclick={() => apply([item], !chosen.has(item.id))}>
                  <span class="icon"><CaseIcon cells={item.cells} view={info.view} size={info.size} rings={info.rings} faces={info.faces} /></span>
                  <span class="name">{item.name}</span>
                  <span class="stat muted num">{item.count ? `${item.count} · ${item.mean}` : " "}</span>
                </button>
              {/each}
            </div>
          {/each}
        {/if}
      </section>
    {/each}
  </div>

  <footer>
    <button onclick={() => apply(all, true)}>{app.t("allCases")}</button>
    <button onclick={() => apply(all, false)}>{app.t("noCases")}</button>
    <span class="muted num">{app.t(chosen.size === 1 ? "caseChosen" : "casesChosen", chosen.size)}</span>
    <span class="grow"></span>
    <button class="ghost" onclick={() => dialog?.close()}>{app.t("cancel")}</button>
    <button class="primary" disabled={!chosen.size} onclick={confirm}>{app.t("trainThese")}</button>
  </footer>
</dialog>

<style>
  dialog {
    width: min(1000px, calc(100vw - 48px));
    height: min(780px, calc(100vh - 48px));
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--line);
  }

  .title {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 18px;
  }

  p {
    margin: 2px 0 0;
    font-size: 13px;
  }

  header label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  section {
    padding: 8px 12px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-2);
  }

  .group {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .arrow {
    padding: 2px 8px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    cursor: pointer;
  }

  .strong {
    font-weight: 600;
  }

  .sub {
    margin-top: 6px;
    color: var(--muted);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(118px, 1fr));
    gap: 6px;
    margin-top: 6px;
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 8px 4px 6px;
    background: var(--surface);
    border-color: var(--line);
    opacity: 0.55;
    transition:
      opacity var(--fast) ease,
      border-color var(--fast) ease;
  }

  .tile.on {
    opacity: 1;
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
    color: var(--text);
  }

  .tile:hover:not(.on) {
    opacity: 0.8;
  }

  .icon {
    width: 76px;
    height: 76px;
  }

  .name {
    max-width: 100%;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .stat {
    min-height: 16px;
    font-size: 11px;
    white-space: pre;
  }

  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 20px;
    border-top: 1px solid var(--line);
  }

  .grow {
    flex: 1;
  }
</style>
