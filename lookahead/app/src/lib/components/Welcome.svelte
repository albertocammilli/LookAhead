<script lang="ts">
  // Benvenuto del primo avvio: tre cose da sapere e la lingua. Si vede una volta sola.
  import { app } from "$lib/app.svelte";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";

  let dialog = $state<Dialog>();
</script>

<Dialog bind:this={dialog} title={app.t("welcomeTitle")} width={460} onclose={() => app.closeWelcome()}>
  <ul>
    <li><span class="badge"><Icon name="timer" size={17} /></span><p>{app.t("welcomeTimer")}</p></li>
    <li><span class="badge"><Icon name="cube" size={17} /></span><p>{app.t("welcomeEvent")}</p></li>
    <li><span class="badge"><Icon name="download" size={17} /></span><p>{app.t("welcomeImport")}</p></li>
  </ul>
  {#snippet footer()}
    <div class="lang">
      <Segmented
        small
        value={app.lang === "it" ? "it" : "en"}
        label={app.t("language")}
        options={[
          { value: "it", label: "Italiano" },
          { value: "en", label: "English" },
        ]}
        onchange={(value) => app.setSetting("language", value)}
      />
    </div>
    <span class="grow"></span>
    <button class="primary" onclick={() => dialog?.close()}>{app.t("welcomeStart")}</button>
  {/snippet}
</Dialog>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    margin: 0;
    padding: var(--s-1) 0 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: flex-start;
    gap: var(--s-3);
  }

  .badge {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    flex: none;
    border-radius: 10px;
    background: var(--hover);
  }

  p {
    padding-top: 5px;
    color: var(--muted);
    font-size: var(--fs-md);
  }

  .lang {
    width: 190px;
  }

  .grow {
    flex: 1;
  }
</style>
