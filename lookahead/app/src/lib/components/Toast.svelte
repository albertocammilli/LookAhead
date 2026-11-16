<script lang="ts">
  // Avviso breve in basso al centro. Sta nello strato più alto della pagina, quindi si vede
  // anche sopra una finestra aperta; entra salendo di poco ed esce sfumando, più in fretta di
  // come è entrato. Durante ispezione e solve (gli avvisi degli 8 e dei 12 secondi) compare e
  // sparisce di colpo: lì niente si muove.
  import { app } from "$lib/app.svelte";

  /** Porta l'avviso nello strato più alto (e ce lo riporta se nel frattempo si è aperta una finestra). */
  function top(node: HTMLElement, _key: string) {
    const show = () => {
      if (node.matches(":popover-open")) node.hidePopover();
      node.showPopover();
    };
    show();
    return { update: show };
  }
</script>

{#if app.toast}
  <div class="toast" class:leaving={app.toast.leaving} class:still={app.busy} popover="manual" role="status" use:top={app.toast.text}>
    <span>{app.toast.text}</span>
    {#if app.toast.action}
      {@const action = app.toast.action}
      <button
        class="small"
        onclick={() => {
          app.dismissToast();
          action.run();
        }}>{action.label}</button
      >
    {/if}
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    inset: auto auto 18px 50%;
    translate: -50% 0;
    display: flex;
    align-items: center;
    gap: var(--s-3);
    max-width: calc(100vw - 48px);
    padding: 9px 16px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--surface-solid);
    color: var(--text);
    font-size: var(--fs-md);
    box-shadow: var(--shadow-pop);
    opacity: 1;
    transition:
      opacity var(--slow) var(--ease-out),
      translate var(--slow) var(--ease-out);
  }

  .toast:has(button) {
    padding-right: 7px;
  }

  @starting-style {
    .toast:popover-open {
      opacity: 0;
      translate: -50% 10px;
    }
  }

  /* l'uscita è una sfumatura sola, con una curva dolce: con quella dell'entrata l'avviso è
     già quasi invisibile dopo tre fotogrammi e sembra sparire di colpo */
  .toast.leaving {
    opacity: 0;
    transition: opacity var(--normal) ease;
  }

  .toast.still {
    transition: none;
  }

  .toast span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
