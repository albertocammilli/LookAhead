<script lang="ts">
  // Statistiche e "Il tuo spazio" nello stesso posto, con una scheda per scegliere: serve quando
  // le statistiche non stanno nella colonna sinistra sopra la lista (finestra bassa, molte
  // medie, tabella dei casi lunga) e nella finestra stretta, dove tutto sta in schede.
  import { app } from "$lib/app.svelte";
  import Segmented from "./Segmented.svelte";
  import SpacePanel from "./SpacePanel.svelte";
  import StatsPanel from "./StatsPanel.svelte";

  // l'altezza che le statistiche vorrebbero, per chi decide dove metterle
  let { natural = $bindable(0) }: { natural?: number } = $props();

  const withSpace = $derived(app.settings.dashboard_show !== false);
  const tab = $derived(withSpace ? app.tab : "stats");
</script>

{#if withSpace}
  <Segmented
    value={tab}
    label={app.t("statistics")}
    options={[
      { value: "stats", label: app.t("statistics") },
      { value: "space", label: app.t("space") },
    ]}
    onchange={(value) => app.openTab(value as "stats" | "space")}
  />
{/if}

{#if tab === "space"}
  <SpacePanel />
{:else}
  <StatsPanel bind:natural fill />
{/if}
