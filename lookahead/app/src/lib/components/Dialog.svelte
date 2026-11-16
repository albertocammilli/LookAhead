<script lang="ts">
  // Il guscio di ogni finestra dell'app: intestazione (icona, titolo, sottotitolo, chiudi),
  // corpo che scorre, piè di pagina con i pulsanti. La finestra resta al centro, entra da appena
  // più piccola ed esce più in fretta di come è entrata; Esc e un clic sul velo la chiudono.
  import type { Snippet } from "svelte";
  import { app } from "$lib/app.svelte";
  import { motionMs } from "$lib/theme";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    title,
    subtitle = "",
    icon,
    tone = "",
    width = 480,
    tall = false,
    flush = false,
    locked = false,
    onclose,
    children,
    footer,
    head,
  }: {
    title: string;
    subtitle?: string;
    icon?: IconName;
    /** Colore della pastiglia dell'icona: niente, `danger`, `pb`, `ok`. */
    tone?: "" | "danger" | "pb" | "ok";
    width?: number;
    /** Occupa tutta l'altezza disponibile (impostazioni, profilo, grafico). */
    tall?: boolean;
    /** Il corpo arriva fino ai bordi (liste, pagine con una loro impaginazione). */
    flush?: boolean;
    /** Va data una risposta: niente pulsante di chiusura, Esc e il clic sul velo non la chiudono. */
    locked?: boolean;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    /** Controlli a destra del titolo. */
    head?: Snippet;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let closing = $state(false);

  $effect(() => {
    if (dialog && !dialog.open) dialog.showModal();
  });

  /** Chiude con l'animazione di uscita, poi avvisa chi l'ha aperta. */
  export function close() {
    if (closing) return;
    closing = true;
    window.setTimeout(() => dialog?.close(), motionMs(120));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  class:closing
  class:tall
  style:width="min({width}px, calc(100vw - 48px))"
  oncancel={(e) => {
    e.preventDefault();
    if (!locked) close();
  }}
  onclose={() => {
    // due Esc di fila chiudono una finestra anche se rifiuta la chiusura: se è bloccata si riapre
    if (locked && !closing) dialog?.showModal();
    else onclose();
  }}
  onclick={(e) => e.target === dialog && !locked && close()}
>
  <div class="frame">
    <header>
      {#if icon}<span class="badge {tone}"><Icon name={icon} size={18} /></span>{/if}
      <div class="titles">
        <h2>{title}</h2>
        {#if subtitle}<p>{subtitle}</p>{/if}
      </div>
      {@render head?.()}
      {#if !locked}
        <button class="icon-btn" type="button" aria-label={app.t("close")} title={app.t("close")} onclick={close}><Icon name="x" size={17} /></button>
      {/if}
    </header>
    <div class="body" class:flush>{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</dialog>

<style>
  dialog.tall {
    height: calc(100vh - 48px);
  }

  .frame {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    max-height: calc(100vh - 50px);
    min-height: 0;
  }

  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 14px 14px 20px;
  }

  .badge {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 11px;
    background: var(--hover);
    color: var(--text);
  }

  .badge.danger {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
  }

  .badge.pb {
    background: color-mix(in srgb, var(--pb) 16%, transparent);
    color: var(--pb);
  }

  .badge.ok {
    background: color-mix(in srgb, var(--ok) 16%, transparent);
    color: var(--ok);
  }

  .titles {
    flex: 1;
    min-width: 0;
  }

  h2 {
    font-family: var(--font-display);
    font-size: var(--fs-lg);
    font-weight: 600;
    line-height: 1.25;
    overflow-wrap: anywhere;
  }

  .titles p {
    margin-top: 1px;
    color: var(--muted);
    font-size: var(--fs-sm);
    overflow-wrap: anywhere;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 2px 20px 20px;
  }

  .body.flush {
    display: flex;
    flex-direction: column;
    padding: 0;
    border-top: 1px solid var(--line);
  }

  footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 20px 16px;
    border-top: 1px solid var(--line);
  }
</style>
