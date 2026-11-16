<script lang="ts">
  // Dettaglio di una solve: l'ultima, o quella scelta dalla lista. Tempo, penalità (un altro
  // clic le toglie), data, scramble, commento e ricostruzione. I campi vuoti non occupano
  // spazio: la ricostruzione si apre solo quando serve.
  import { app } from "$lib/app.svelte";
  import { dateText } from "$lib/i18n";
  import Icon from "./Icon.svelte";

  const session = $derived(app.session!);
  const row = $derived(app.detailRow);
  const picked = $derived(Boolean(app.selectedRow));
  const number = $derived(row ? session.rows.indexOf(row) + 1 : 0);
  const rank = $derived.by(() => {
    if (!row) return "";
    const place = session.ranks.single.find(([index]) => index === number - 1)?.[1];
    return !place ? "" : place === 1 ? "PB" : `PB${place}`;
  });

  let commentDraft = $state("");
  let reconDraft = $state("");
  let reconOpen = $state(false);
  $effect(() => {
    commentDraft = row?.comment ?? "";
    reconDraft = row?.recon ?? "";
    reconOpen = Boolean(row?.recon);
  });

  /** Il campo cresce con il testo, fino a un massimo: poi scorre. */
  function grow(node: HTMLTextAreaElement, _value: string) {
    const fit = () => {
      node.style.height = "auto";
      node.style.height = `${Math.min(node.scrollHeight + 2, 160)}px`;
    };
    fit();
    return { update: fit };
  }
</script>

<section class="panel detail">
  {#if row}
    <header>
      <span class="label">{app.t(picked ? "solve" : "latestSolve")} <span class="num">#{number}</span></span>
      {#if picked}
        <button class="small ghost" title={app.t("backToLatest")} onclick={() => app.select(null)}><Icon name="x" size={13} />{app.t("latestSolve")}</button>
      {/if}
    </header>

    <div class="head">
      <div class="big num" class:pb={rank === "PB"} class:dnf={row.pen === -1}>{row.time}</div>
      {#if rank}<span class="rank">{rank}</span>{/if}
      {#if row.pen !== 0 && row.raw}<span class="raw muted num">{app.t("rawTime")} {row.raw}</span>{/if}
    </div>

    <div class="actions">
      <button class:on={row.pen === 2000} disabled={!row.raw} aria-pressed={row.pen === 2000} onclick={() => app.penalty(row, 2000)}>{app.t("plus2")}</button>
      <button class:on={row.pen === -1} aria-pressed={row.pen === -1} onclick={() => app.penalty(row, -1)}>{app.t("dnf")}</button>
      <span class="grow"></span>
      <button class="icon-btn danger" title={app.t("delete")} aria-label={app.t("delete")} onclick={() => app.remove(row)}><Icon name="trash" /></button>
    </div>

    <div class="facts">
      <div class="fact"><Icon name="calendar" size={14} /><span class="num">{dateText(app.lang, row.date)}</span></div>
      {#if row.case}
        <div class="fact"><Icon name="grid" size={14} /><span>{row.case}</span></div>
      {/if}
      {#if row.scramble}
        <button class="fact scramble" title={app.t("copyScramble")} onclick={() => app.copyScramble(row.scramble)}>
          <Icon name="hash" size={14} /><span class="mono">{row.scramble}</span>
        </button>
      {/if}
    </div>

    <textarea class="comment" rows="1" placeholder={app.t("commentHint")} aria-label={app.t("comment")} bind:value={commentDraft} use:grow={commentDraft} onblur={() => app.comment(row, commentDraft)}></textarea>

    {#if app.recon?.available}
      {@const info = app.recon}
      {#if reconOpen}
        <div class="recon">
          <div class="recon-head">
            <span class="label">{app.t("recon")}</span>
            <button class="small" disabled={!info.moves.length || Boolean(info.error)} onclick={() => app.openReplay(row)}><Icon name="play" size={12} />{app.t("replayOpen")}</button>
          </div>
          <textarea class="mono" rows="2" placeholder={app.t("reconHint")} aria-label={app.t("recon")} bind:value={reconDraft} use:grow={reconDraft} onblur={() => app.saveRecon(row, reconDraft)}></textarea>
          {#if info.error}
            <span class="recon-info bad">{info.error}</span>
          {:else if info.stm}
            <span class="recon-info num">
              {app.t("reconMoves", info.stm)}{info.tps ? " · " + app.t("reconTps", info.tps) : ""} ·
              <b class:good={info.solved} class:bad={!info.solved}>{app.t(info.solved ? "reconSolves" : "reconNot")}</b>
              {#each info.lines.filter(([name]) => name) as [name, count], i (i)}<span class="muted"> · {name} {count}</span>{/each}
            </span>
          {/if}
        </div>
      {:else}
        <button class="small ghost add" onclick={() => (reconOpen = true)}><Icon name="plus" size={13} />{app.t("reconAdd")}</button>
      {/if}
    {/if}
  {:else}
    <div class="empty">
      <strong>{app.t("noSolves")}</strong>
      <span class="muted">{app.manual ? app.t("manualHint") : app.t("noSolvesHint")}</span>
    </div>
  {/if}
</section>

<style>
  .detail {
    flex: none;
    gap: var(--s-3);
    max-height: 62%;
    padding: var(--pad);
    overflow-y: auto;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 24px;
    margin-bottom: -4px;
  }

  header button {
    margin-right: -6px;
  }

  .head {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 2px 10px;
  }

  .big {
    font-family: var(--font-timer);
    font-size: 2.7rem;
    font-weight: 650;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }

  .big.pb {
    color: var(--pb);
  }

  .big.dnf {
    color: var(--danger);
  }

  .rank {
    padding: 1px 7px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--pb) 16%, transparent);
    color: var(--pb);
    font-size: var(--fs-xs);
    font-weight: 700;
    translate: 0 -8px;
  }

  .raw {
    font-size: var(--fs-sm);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .actions button:not(.icon-btn) {
    min-width: 58px;
  }

  .grow {
    flex: 1;
  }

  .facts {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 -6px;
    font-size: var(--fs-md);
  }

  .fact {
    display: flex;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 9px;
    padding: 4px 6px;
    color: var(--text);
    text-align: left;
  }

  .fact :global(.icon) {
    margin-top: 2px;
    color: var(--faint);
  }

  button.fact {
    border: 0;
    border-radius: var(--radius-small);
    background: transparent;
    font-size: inherit;
    white-space: normal;
  }

  button.fact:active:not(:disabled) {
    transform: none;
  }

  .mono {
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
    line-height: 1.5;
    overflow-wrap: anywhere;
    user-select: text;
  }

  textarea.mono {
    font-size: var(--fs-sm);
  }

  .comment {
    min-height: 34px;
  }

  .add {
    align-self: flex-start;
    margin: -4px 0 -4px -6px;
  }

  .recon {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .recon-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .recon-info {
    font-size: var(--fs-sm);
  }

  .good {
    color: var(--ok);
  }

  .bad {
    color: var(--danger);
  }
</style>
