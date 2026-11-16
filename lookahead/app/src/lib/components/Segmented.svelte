<script lang="ts">
  // Controllo a pillola: poche scelte, una accesa. La pillola scorre da una scelta all'altra
  // (si sposta sullo schermo: curva entrata-uscita); il colore del testo cambia insieme.
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    value,
    options,
    onchange,
    label = "",
    disabled = false,
    small = false,
  }: {
    value: string;
    options: { value: string; label: string; icon?: IconName; title?: string }[];
    onchange: (value: string) => void;
    label?: string;
    disabled?: boolean;
    small?: boolean;
  } = $props();

  const index = $derived(options.findIndex((o) => o.value === value));
</script>

<div class="seg" class:small class:none={index < 0} role="radiogroup" aria-label={label || undefined} style:--n={options.length} style:--i={Math.max(0, index)}>
  <span class="pill"></span>
  {#each options as option (option.value)}
    <button type="button" role="radio" aria-checked={option.value === value} class:on={option.value === value} title={option.title} {disabled} onclick={() => option.value !== value && onchange(option.value)}>
      {#if option.icon}<Icon name={option.icon} size={small ? 13 : 15} />{/if}
      <span>{option.label}</span>
    </button>
  {/each}
</div>

<style>
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: calc(var(--radius-control) + 3px);
    background: var(--input);
  }

  .pill {
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc((100% - 6px) / var(--n));
    border-radius: var(--radius-control);
    background: var(--accent);
    transform: translateX(calc(var(--i) * 100%));
    transition: transform var(--normal) var(--ease-in-out);
  }

  .none .pill {
    display: none;
  }

  .seg button {
    position: relative;
    min-width: 0;
    padding: 6px 8px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-md);
    font-weight: 500;
    transition: color var(--normal) ease;
  }

  .seg button span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .seg.small button {
    padding: 3px 8px;
    font-size: var(--fs-sm);
  }

  .seg button:hover:not(:disabled) {
    background: transparent;
    color: var(--text);
  }

  .seg button.on,
  .seg button.on:hover:not(:disabled) {
    background: transparent;
    color: var(--accent-ink);
    font-weight: 600;
  }

  .seg button:active:not(:disabled) {
    transform: none;
  }
</style>
