<script lang="ts">
  // Domanda all'utente (conferma o testo da scrivere) nello stile dell'app.
  import { app, type Question } from "$lib/app.svelte";

  let { question }: { question: Question } = $props();

  let dialog = $state<HTMLDialogElement>();
  // il testo parte dal valore proposto e poi è di chi scrive
  // svelte-ignore state_referenced_locally
  let value = $state(question.input ?? "");
  let field = $state<HTMLInputElement>();

  $effect(() => {
    dialog?.showModal();
    field?.select();
  });

  function confirm(e: Event) {
    e.preventDefault();
    app.answer(question.input === undefined ? "" : value);
  }
</script>

<dialog bind:this={dialog} oncancel={() => app.answer(null)} onclose={() => app.answer(null)}>
  <form onsubmit={confirm}>
    <h2>{question.title}</h2>
    {#if question.text}<p class="muted">{question.text}</p>{/if}
    {#if question.input !== undefined}
      <input type="text" bind:this={field} bind:value aria-label={question.title} />
    {/if}
    <footer>
      <button type="button" class="ghost" onclick={() => app.answer(null)}>{app.t("cancel")}</button>
      <button type="submit" class={question.danger ? "danger-fill" : "primary"}>{question.confirm}</button>
    </footer>
  </form>
</dialog>

<style>
  dialog {
    width: min(420px, calc(100vw - 48px));
    padding: 20px;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  input {
    width: 100%;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
</style>
