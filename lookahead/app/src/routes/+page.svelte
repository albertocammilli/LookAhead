<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";

  type AppInfo = { name: string; version: string };

  let info = $state<AppInfo | null>(null);

  $effect(() => {
    invoke<AppInfo>("app_info").then((value) => (info = value));
  });
</script>

<main>
  {#if info}
    <h1>{info.name}</h1>
    <p>Versione {info.version}</p>
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #14161a;
    color: #f2f4f7;
    font-family: system-ui, sans-serif;
  }

  main {
    min-height: 100vh;
    display: grid;
    place-content: center;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 2rem;
  }

  p {
    margin: 0.5rem 0 0;
    color: #a3adba;
    font-variant-numeric: tabular-nums;
  }
</style>
