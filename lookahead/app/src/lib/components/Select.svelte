<script lang="ts" module>
  import type { IconName } from "./Icon.svelte";

  export type SelectOption = { value: string; label: string; hint?: string; icon?: IconName; group?: string };
</script>

<script lang="ts">
  // Selettore: un pulsante con il valore scelto che apre un menu dello stile dell'app
  // (l'elenco nativo di Windows non segue il tema e non può mostrare gruppi e conteggi).
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";

  let {
    value,
    options,
    onchange,
    label = "",
    placeholder = "",
    disabled = false,
    icon,
    quiet = false,
  }: {
    value: string;
    options: SelectOption[];
    onchange: (value: string) => void;
    /** Nome per chi usa uno screen reader. */
    label?: string;
    placeholder?: string;
    disabled?: boolean;
    /** Icona davanti al valore. */
    icon?: IconName;
    /** Senza bordo né sfondo: per i selettori dentro una riga di testo. */
    quiet?: boolean;
  } = $props();

  let trigger = $state<HTMLButtonElement>();
  let menu = $state<Menu>();

  const current = $derived(options.find((o) => o.value === value));
  const items = $derived.by(() => {
    const list: MenuItem[] = [];
    let group: string | undefined;
    for (const option of options) {
      if (option.group !== group) {
        group = option.group;
        if (group) list.push({ heading: group });
        else if (list.length) list.push({ separator: true });
      }
      list.push({ label: option.label, hint: option.hint, icon: option.icon, checked: option.value === value, onpick: () => option.value !== value && onchange(option.value) });
    }
    return list;
  });
</script>

<button bind:this={trigger} class="select" class:quiet type="button" {disabled} aria-haspopup="menu" aria-label={label || undefined} onclick={() => trigger && menu?.open(trigger, { match: true })}>
  {#if icon}<Icon name={icon} size={15} />{/if}
  <span class="value" class:empty={!current}>{current?.label ?? placeholder}</span>
  <span class="chevron"><Icon name="chevron-down" size={14} /></span>
</button>
<Menu bind:this={menu} {items} {label} />

<style>
  .select {
    justify-content: flex-start;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
    padding: 7px 8px 7px 11px;
    background: var(--input);
    border-color: var(--input-line);
    color: var(--input-text);
    text-align: left;
  }

  .select:active:not(:disabled) {
    transform: none;
  }

  .select.quiet {
    padding: 3px 4px 3px 7px;
    border-color: transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .value.empty {
    color: var(--faint);
  }

  .chevron {
    color: var(--faint);
  }
</style>
