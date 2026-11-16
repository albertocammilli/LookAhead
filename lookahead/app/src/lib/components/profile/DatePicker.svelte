<script lang="ts">
  // Calendario a comparsa per scegliere un giorno, nello stile dell'app (quello di Windows non
  // segue il tema). Come i menu sta nello strato più alto della pagina e, finché è aperto, i
  // tasti non arrivano al timer. Le settimane cominciano di lunedì.
  import { app } from "$lib/app.svelte";
  import Icon from "../Icon.svelte";

  let {
    value,
    onpick,
    min = "",
    max = "",
    label = "",
  }: {
    /** Il giorno scelto (`AAAA-MM-GG`). */
    value: string;
    onpick: (date: string) => void;
    /** Primo e ultimo giorno che si possono scegliere; vuoto = nessun limite. */
    min?: string;
    max?: string;
    label?: string;
  } = $props();

  let el = $state<HTMLDivElement>();
  let shown = $state(false);
  let style = $state("");
  /** Il mese mostrato: anno e mese (da 0). */
  let month = $state<[number, number]>([2026, 0]);
  let closedAt = 0;
  let closedBy: unknown = null;

  const iso = (y: number, m: number, d: number) => `${y}-${String(m + 1).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
  const today = () => {
    const now = new Date();
    return iso(now.getFullYear(), now.getMonth(), now.getDate());
  };
  const locale = $derived(app.lang === "it" ? "it-IT" : "en-US");
  const title = $derived(new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(new Date(month[0], month[1], 1)));
  // il primo gennaio 2024 era un lunedì
  const weekdays = $derived(Array.from({ length: 7 }, (_, d) => new Intl.DateTimeFormat(locale, { weekday: "narrow" }).format(new Date(2024, 0, 1 + d))));
  /** Sei settimane intere attorno al mese mostrato. */
  const days = $derived.by(() => {
    const [y, m] = month;
    const offset = (new Date(y, m, 1).getDay() + 6) % 7;
    return Array.from({ length: 42 }, (_, i) => {
      const date = new Date(y, m, 1 - offset + i);
      const text = iso(date.getFullYear(), date.getMonth(), date.getDate());
      return { text, day: date.getDate(), other: date.getMonth() !== m, off: (min !== "" && text < min) || (max !== "" && text > max) };
    });
  });
  const canBack = $derived(!min || iso(month[0], month[1], 1) > min);
  const canForward = $derived.by(() => {
    const next = new Date(month[0], month[1] + 1, 1);
    return !max || iso(next.getFullYear(), next.getMonth(), 1) <= max;
  });

  function shift(by: number) {
    const date = new Date(month[0], month[1] + by, 1);
    month = [date.getFullYear(), date.getMonth()];
  }

  /** Apre il calendario sotto un elemento, sul mese del giorno scelto. */
  export function open(anchor: HTMLElement) {
    if (!el) return;
    // un secondo clic sul pulsante che l'ha aperto lo chiude soltanto
    if (anchor === closedBy && performance.now() - closedAt < 250) return;
    closedBy = anchor;
    const [y, m] = (value || today()).split("-").map(Number);
    month = [y, m - 1];
    el.showPopover();
    const rect = anchor.getBoundingClientRect();
    const [w, h] = [el.offsetWidth, el.offsetHeight];
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - w - 8));
    const below = rect.bottom + 6 + h <= window.innerHeight - 8 || rect.top - 6 - h < 8;
    const top = below ? Math.min(rect.bottom + 6, Math.max(8, window.innerHeight - h - 8)) : rect.top - 6 - h;
    style = `left:${Math.round(left)}px;top:${Math.round(top)}px;transform-origin:${Math.round(rect.left + rect.width / 2 - left)}px ${below ? "top" : "bottom"};`;
  }

  function onToggle(e: ToggleEvent) {
    const now = e.newState === "open";
    if (now === shown) return;
    shown = now;
    app.menus += now ? 1 : -1;
    if (!now) closedAt = performance.now();
  }

  // se il calendario sparisce mentre è aperto il conto dei menu torna giusto
  $effect(() => () => {
    if (shown) app.menus -= 1;
  });

  function pick(date: string) {
    el?.hidePopover();
    if (date !== value) onpick(date);
  }
</script>

<div bind:this={el} class="picker" popover="auto" role="dialog" aria-label={label || app.t("profilePickDay")} {style} ontoggle={onToggle}>
  <header>
    <button class="icon-btn small" type="button" aria-label={app.t("previous")} title={app.t("previous")} disabled={!canBack} onclick={() => shift(-1)}><Icon name="chevron-left" size={16} /></button>
    <strong>{title}</strong>
    <button class="icon-btn small" type="button" aria-label={app.t("next")} title={app.t("next")} disabled={!canForward} onclick={() => shift(1)}><Icon name="chevron-right" size={16} /></button>
  </header>
  <div class="days num">
    {#each weekdays as name, d (d)}<span>{name}</span>{/each}
    {#each days as day (day.text)}
      <button type="button" class:other={day.other} class:on={day.text === value} class:today={day.text === today()} disabled={day.off} aria-pressed={day.text === value} onclick={() => pick(day.text)}>{day.day}</button>
    {/each}
  </div>
</div>

<style>
  .picker {
    position: fixed;
    inset: auto;
    padding: var(--s-3);
    border: 1px solid var(--line-strong);
    border-radius: calc(var(--radius-control) + 3px);
    background: var(--surface-solid);
    color: var(--text);
    box-shadow: var(--shadow-pop);
    opacity: 0;
    transform: scale(0.97);
    transition:
      opacity var(--fast) var(--ease-out),
      transform var(--fast) var(--ease-out),
      overlay var(--fast) allow-discrete,
      display var(--fast) allow-discrete;
  }

  .picker:popover-open {
    opacity: 1;
    transform: scale(1);
    transition-duration: calc(150ms * var(--motion));
  }

  @starting-style {
    .picker:popover-open {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    margin-bottom: var(--s-2);
  }

  header strong {
    font-weight: 600;
    text-transform: capitalize;
  }

  .days {
    display: grid;
    grid-template-columns: repeat(7, 34px);
    gap: 2px;
  }

  .days span {
    display: grid;
    place-items: center;
    height: 24px;
    color: var(--faint);
    font-size: var(--fs-xs);
    text-transform: uppercase;
  }

  .days button {
    height: 32px;
    padding: 0;
    border-color: transparent;
    border-radius: var(--radius-small);
    background: transparent;
    color: var(--text);
    font-size: var(--fs-md);
    transition: none;
  }

  .days button.other {
    color: var(--faint);
  }

  .days button.today {
    border-color: var(--line-strong);
  }

  .days button.on {
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 600;
  }

  @media (hover: hover) and (pointer: fine) {
    .days button:hover:not(:disabled):not(.on) {
      background: var(--hover);
    }
  }
</style>
