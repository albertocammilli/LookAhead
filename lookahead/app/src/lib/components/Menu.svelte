<script lang="ts" module>
  import type { IconName } from "./Icon.svelte";

  /** Una voce di menu, un titolo di gruppo o una riga di separazione. */
  export type MenuItem =
    | { label: string; hint?: string; icon?: IconName; checked?: boolean; danger?: boolean; disabled?: boolean; onpick: () => void }
    | { heading: string }
    | { separator: true };
</script>

<script lang="ts">
  // Menu a comparsa: elenco di un selettore, menu "altro" e menu del tasto destro.
  // Sta nello strato più alto della pagina (popover), quindi anche sopra le finestre; si chiude
  // con un clic fuori o con Esc. Nasce dal punto da cui è stato aperto (non dal centro) e solo
  // con opacità e scala: è una cosa che si apre di rado, quindi un'animazione breve va bene.
  import { app } from "$lib/app.svelte";
  import Icon from "./Icon.svelte";

  let { items, label = "" }: { items: MenuItem[]; label?: string } = $props();

  let el = $state<HTMLDivElement>();
  let shown = $state(false);
  let style = $state("");
  let closedAt = 0;
  let closedBy: unknown = null;

  /** Apre il menu sotto un elemento (o in un punto, per il tasto destro). */
  export function open(anchor: HTMLElement | { x: number; y: number }, options: { match?: boolean; align?: "start" | "end" } = {}) {
    if (!el) return;
    // un secondo clic sul pulsante che l'ha aperto lo chiude soltanto
    if (anchor === closedBy && performance.now() - closedAt < 250) return;
    closedBy = anchor;
    const rect = anchor instanceof HTMLElement ? anchor.getBoundingClientRect() : new DOMRect(anchor.x, anchor.y, 0, 0);
    style = options.match ? `min-width:${Math.round(rect.width)}px;` : "";
    el.showPopover();
    const [w, h] = [el.offsetWidth, el.offsetHeight];
    const [vw, vh] = [window.innerWidth, window.innerHeight];
    const gap = anchor instanceof HTMLElement ? 6 : 2;
    let left = options.align === "end" ? rect.right - w : rect.left;
    left = Math.max(8, Math.min(left, vw - w - 8));
    // sotto se ci sta, altrimenti sopra
    const below = rect.bottom + gap + h <= vh - 8 || rect.top - gap - h < 8;
    const top = below ? Math.min(rect.bottom + gap, Math.max(8, vh - h - 8)) : rect.top - gap - h;
    const originX = Math.round(Math.min(w, Math.max(0, rect.left + rect.width / 2 - left)));
    style += `left:${Math.round(left)}px;top:${Math.round(top)}px;transform-origin:${originX}px ${below ? "top" : "bottom"};`;
    const buttons = [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    (buttons.find((b) => b.dataset.checked === "true") ?? buttons[0])?.focus({ preventScroll: false });
  }

  export function close() {
    if (shown) el?.hidePopover();
  }

  function onToggle(e: ToggleEvent) {
    const now = e.newState === "open";
    if (now === shown) return;
    shown = now;
    // finché un menu è aperto i tasti non vanno al timer
    app.menus += now ? 1 : -1;
    if (!now) closedAt = performance.now();
  }

  // se il menu sparisce mentre è aperto (cambia la vista) il conto torna giusto
  $effect(() => () => {
    if (shown) app.menus -= 1;
  });

  function pick(item: Extract<MenuItem, { label: string }>) {
    close();
    item.onpick();
  }

  function onKeyDown(e: KeyboardEvent) {
    const buttons = [...(el?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
    if (!buttons.length) return;
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    let next = -1;
    if (e.key === "ArrowDown") next = (at + 1) % buttons.length;
    else if (e.key === "ArrowUp") next = (at - 1 + buttons.length) % buttons.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = buttons.length - 1;
    else if (e.key === "Tab") {
      e.preventDefault();
      close();
      return;
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey && e.key !== " ") {
      // una lettera porta alla prima voce che comincia così, a partire da quella dopo
      const letter = e.key.toLowerCase();
      const order = [...buttons.slice(at + 1), ...buttons.slice(0, at + 1)];
      next = buttons.indexOf(order.find((b) => (b.textContent ?? "").trim().toLowerCase().startsWith(letter)) as HTMLButtonElement);
    }
    if (next < 0) return;
    e.preventDefault();
    buttons[next].focus();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div bind:this={el} class="menu" popover="auto" role="menu" tabindex="-1" aria-label={label || undefined} {style} ontoggle={onToggle} onkeydown={onKeyDown} oncontextmenu={(e) => e.preventDefault()}>
  {#each items as item, i (i)}
    {#if "separator" in item}
      <hr />
    {:else if "heading" in item}
      <div class="heading">{item.heading}</div>
    {:else}
      <button role="menuitem" class:danger={item.danger} disabled={item.disabled} data-checked={item.checked === true} onclick={() => pick(item)}>
        {#if item.icon}<Icon name={item.icon} size={15} />{/if}
        <span class="text">{item.label}</span>
        {#if item.hint}<span class="hint num">{item.hint}</span>{/if}
        {#if item.checked !== undefined}
          <span class="tick">{#if item.checked}<Icon name="check" size={14} stroke={2.2} />{/if}</span>
        {/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    inset: auto;
    min-width: 180px;
    max-width: min(420px, calc(100vw - 16px));
    max-height: min(520px, calc(100vh - 16px));
    padding: 5px;
    overflow-y: auto;
    border: 1px solid var(--line-strong);
    border-radius: calc(var(--radius-control) + 3px);
    background: var(--surface-solid);
    box-shadow: var(--shadow-pop);
    opacity: 0;
    transform: scale(0.97);
    transition:
      opacity var(--fast) var(--ease-out),
      transform var(--fast) var(--ease-out),
      overlay var(--fast) allow-discrete,
      display var(--fast) allow-discrete;
  }

  .menu:popover-open {
    opacity: 1;
    transform: scale(1);
    transition-duration: calc(150ms * var(--motion));
  }

  @starting-style {
    .menu:popover-open {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  .menu button {
    display: flex;
    justify-content: flex-start;
    gap: 9px;
    width: 100%;
    padding: 7px 9px;
    border: 0;
    border-radius: calc(var(--radius-control) - 2px);
    background: transparent;
    color: var(--text);
    font-size: var(--fs-md);
    text-align: left;
    transition: none;
  }

  .menu button:hover:not(:disabled),
  .menu button:focus-visible {
    background: var(--hover);
    outline: none;
  }

  .menu button:active:not(:disabled) {
    transform: none;
    background: var(--pressed);
  }

  .menu button.danger {
    color: var(--danger);
  }

  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .hint {
    color: var(--faint);
    font-size: var(--fs-sm);
  }

  .tick {
    width: 14px;
    flex: none;
    color: var(--muted);
  }

  .heading {
    padding: 8px 9px 4px;
    color: var(--faint);
    font-size: var(--fs-xs);
    font-weight: 600;
  }

  hr {
    height: 1px;
    margin: 5px 4px;
    border: 0;
    background: var(--line);
  }
</style>
