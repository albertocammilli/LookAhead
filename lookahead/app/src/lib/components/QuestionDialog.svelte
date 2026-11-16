<script lang="ts">
  // Domanda all'utente (conferma o testo da scrivere) nello stile dell'app.
  import { app, type Question } from "$lib/app.svelte";
  import Dialog from "./Dialog.svelte";

  let { question }: { question: Question } = $props();

  let shell = $state<Dialog>();
  // il testo parte dal valore proposto e poi è di chi scrive
  // svelte-ignore state_referenced_locally
  let value = $state(question.input ?? "");
  // la risposta parte quando la finestra è uscita: finché non si conferma è un no
  let result: string | null = null;

  const asksText = $derived(question.input !== undefined);

  function confirm(e: Event) {
    e.preventDefault();
    result = asksText ? value : "";
    shell?.close();
  }
</script>

<Dialog
  bind:this={shell}
  title={question.title}
  icon={question.danger ? "alert" : asksText ? "pencil" : "help"}
  tone={question.danger ? "danger" : ""}
  width={420}
  onclose={() => app.answer(result)}
>
  <form id="question-form" onsubmit={confirm}>
    {#if question.text}<p>{question.text}</p>{/if}
    {#if asksText}
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" autofocus bind:value aria-label={question.title} onfocus={(e) => e.currentTarget.select()} />
    {/if}
  </form>
  {#snippet footer()}
    <!-- una domanda pericolosa parte dal no; le altre dal sì, così Invio conferma -->
    <!-- svelte-ignore a11y_autofocus -->
    <button type="button" class="ghost" autofocus={Boolean(question.danger) && !asksText} onclick={() => shell?.close()}>{app.t("cancel")}</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button type="submit" form="question-form" class={question.danger ? "danger-fill" : "primary"} autofocus={!question.danger && !asksText}>{question.confirm}</button>
  {/snippet}
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }

  /* senza testo e senza campo il corpo resta vuoto: niente spazio in più sotto il titolo */
  form:empty {
    display: none;
  }

  p {
    color: var(--muted);
    font-size: var(--fs-md);
    line-height: 1.45;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  input {
    width: 100%;
  }
</style>
