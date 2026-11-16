<script lang="ts">
  // Scelta dei casi da allenare: gruppi e sottogruppi con una casella ciascuno e i disegni dei
  // casi. Sotto ogni caso il numero di solve e la media nella sessione. Nei set grandi i gruppi
  // partono chiusi e i disegni si fanno quando si aprono.
  import { app } from "$lib/app.svelte";
  import type { CaseItem, TrainingInfo } from "$lib/api";
  import type { TextKey } from "$lib/i18n";
  import CaseIcon from "./CaseIcon.svelte";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";

  let { info }: { info: TrainingInfo } = $props();

  const BIG_SET = 60;
  const COLORS = ["white", "yellow", "green", "blue", "red", "orange"];
  const PICKS: [string, TextKey][] = [
    ["deck", "pickDeck"],
    ["random", "pickRandom"],
    ["real", "pickReal"],
    ["adaptive", "pickAdaptive"],
  ];

  let shell = $state<Dialog>();

  // la scelta sta qui finché non si conferma
  // svelte-ignore state_referenced_locally
  let chosen = $state(new Set(info.groups.flatMap((g) => g.subs.flatMap((s) => s.cases.filter((c) => c.selected).map((c) => c.id)))));
  let open = $state(new Set<string>());

  const big = $derived(info.total > BIG_SET);
  const all = $derived(info.groups.flatMap((g) => g.subs.flatMap((s) => s.cases)));
  // la riga con solve e media sotto il nome c'è solo se almeno un caso è stato provato
  const measured = $derived(all.some((c) => c.count > 0));

  const count = (cases: CaseItem[]) => cases.filter((c) => chosen.has(c.id)).length;
  /** Quanti casi del gruppo: "3/8" se scelti solo in parte, altrimenti il totale. */
  const tally = (cases: CaseItem[]) => {
    const n = count(cases);
    return n > 0 && n < cases.length ? `${n}/${cases.length}` : `${cases.length}`;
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

  function confirm() {
    app.setTrainingCases(all.filter((c) => chosen.has(c.id)).map((c) => c.id));
    shell?.close();
  }

  const colorName = (color: string) => app.t(`color_${color}` as TextKey);
  const colorOptions = (colors: string[]) => colors.map((color) => ({ value: color, label: colorName(color) }));
</script>

<Dialog bind:this={shell} title={app.t("casesTitle", info.set_name)} subtitle={app.t("casesHint")} icon="grid" width={900} tall flush onclose={() => (app.showCases = false)}>
  <div class="bar">
    <button class="small" onclick={() => apply(all, true)}>{app.t("allCases")}</button>
    <button class="small" onclick={() => apply(all, false)}>{app.t("noCases")}</button>
    <span class="grow"></span>
    <div class="option">
      <span>{app.t("pickOrder")}</span>
      <Select quiet value={info.pick} label={app.t("pickOrder")} options={PICKS.map(([value, key]) => ({ value, label: app.t(key) }))} onchange={(value) => app.setTrainingSetting("training_pick", value)} />
    </div>
    <div class="option">
      <span>{app.t("colorTop")}</span>
      <Select quiet value={info.top} label={app.t("colorTop")} options={colorOptions(COLORS)} onchange={(value) => app.setTrainingSetting("training_top", value)} />
    </div>
    <div class="option">
      <span>{app.t("colorFront")}</span>
      <Select quiet value={info.front} label={app.t("colorFront")} options={colorOptions(info.fronts)} onchange={(value) => app.setTrainingSetting("training_front", value)} />
    </div>
  </div>

  <div class="groups">
    {#each info.groups as group (group.name)}
      {@const cases = group.subs.flatMap((s) => s.cases)}
      {@const n = count(cases)}
      {@const shown = !big || open.has(group.name)}
      <section>
        <div class="group">
          <label class="check">
            <input type="checkbox" checked={n === cases.length} indeterminate={n > 0 && n < cases.length} onchange={() => toggle(cases)} />
            <span class="title">{group.name}</span>
            <span class="tally num">{tally(cases)}</span>
          </label>
          {#if big}
            <button class="icon-btn small" class:open={shown} aria-expanded={shown} aria-label={app.t("showCases")} title={app.t("showCases")} onclick={() => toggleOpen(group.name)}><Icon name="chevron-down" size={16} /></button>
          {/if}
        </div>
        {#if shown}
          {#each group.subs as sub (sub.name)}
            {#if sub.name && group.subs.length > 1}
              {@const m = count(sub.cases)}
              <label class="check sub">
                <input type="checkbox" checked={m === sub.cases.length} indeterminate={m > 0 && m < sub.cases.length} onchange={() => toggle(sub.cases)} />
                <span>{sub.name}</span>
                <span class="tally num">{tally(sub.cases)}</span>
              </label>
            {/if}
            <div class="tiles">
              {#each sub.cases as item (item.id)}
                <button class="tile" class:on={chosen.has(item.id)} aria-pressed={chosen.has(item.id)} title="{item.name}&#10;{item.alg}" onclick={() => apply([item], !chosen.has(item.id))}>
                  <span class="icon"><CaseIcon cells={item.cells} view={info.view} size={info.size} rings={info.rings} faces={info.faces} /></span>
                  <span class="name">{item.name}</span>
                  {#if measured}<span class="stat num">{item.count ? `${item.count} · ${item.mean}` : " "}</span>{/if}
                </button>
              {/each}
            </div>
          {/each}
        {/if}
      </section>
    {/each}
  </div>

  {#snippet footer()}
    <span class="chosen num">{app.t(chosen.size === 1 ? "caseChosen" : "casesChosen", chosen.size)}</span>
    <button class="ghost" onclick={() => shell?.close()}>{app.t("cancel")}</button>
    <button class="primary" disabled={!chosen.size} onclick={confirm}>{app.t("trainThese")}</button>
  {/snippet}
</Dialog>

<style>
  /* -- barra: tutti / nessuno a sinistra, ordine e colori a destra -- */

  .bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--s-2) var(--s-2);
    padding: var(--s-2) var(--s-5);
    border-bottom: 1px solid var(--line);
  }

  .grow {
    flex: 1;
  }

  .option {
    display: flex;
    align-items: center;
    min-width: 0;
    margin-left: var(--s-3);
    color: var(--faint);
    font-size: var(--fs-sm);
    white-space: nowrap;
  }

  .option :global(.select.quiet) {
    color: var(--text);
  }

  /* -- gruppi -- */

  .groups {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--s-2) var(--s-5) var(--s-5);
  }

  section {
    padding: var(--s-2) 0 var(--s-3);
  }

  section + section {
    border-top: 1px solid var(--line);
  }

  .group {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    min-height: 36px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    min-width: 0;
    min-height: 32px;
    cursor: pointer;
  }

  .group .check {
    flex: 1;
  }

  .title {
    min-width: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .tally {
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  .sub {
    margin-top: var(--s-2);
    color: var(--muted);
    font-size: var(--fs-md);
  }

  /* scelti solo in parte: una lineetta al posto del segno di spunta */
  input[type="checkbox"]:indeterminate {
    border-color: var(--accent);
    background:
      linear-gradient(var(--accent-ink), var(--accent-ink)) center / 10px 2px no-repeat,
      var(--accent);
  }

  .icon-btn :global(svg) {
    transform: rotate(-90deg);
    transition: transform var(--fast) var(--ease-out);
  }

  .icon-btn.open :global(svg) {
    transform: none;
  }

  /* -- casi -- */

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
    gap: var(--s-2);
    margin-top: var(--s-2);
  }

  .tile {
    position: relative;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: var(--s-2) var(--s-1) 6px;
    border-color: transparent;
    background: transparent;
    color: var(--muted);
    transition: transform var(--fast) var(--ease-out);
  }

  /* il disegno di un caso non scelto si spegne: cambia solo l'opacità */
  .tile .icon {
    opacity: 0.4;
    transition: opacity var(--fast) ease;
  }

  .tile.on {
    border-color: color-mix(in srgb, var(--accent) 70%, transparent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--text);
    font-weight: 400;
  }

  .tile.on .icon {
    opacity: 1;
  }

  @media (hover: hover) and (pointer: fine) {
    .tile:hover:not(:disabled) {
      background: var(--hover);
    }

    .tile.on:hover:not(:disabled) {
      background: color-mix(in srgb, var(--accent) 18%, transparent);
    }

    .tile:hover:not(.on) .icon {
      opacity: 0.75;
    }
  }

  .icon {
    width: 72px;
    height: 72px;
  }

  .name {
    max-width: 100%;
    font-size: var(--fs-sm);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .stat {
    min-height: 1.4em;
    color: var(--faint);
    font-size: var(--fs-xs);
    white-space: pre;
  }

  .chosen {
    margin-right: auto;
    color: var(--muted);
    font-size: var(--fs-md);
  }
</style>
