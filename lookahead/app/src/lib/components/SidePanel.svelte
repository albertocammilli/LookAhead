<script lang="ts">
  // Pannello di destra a schede: statistiche della sessione, dettaglio della solve scelta.
  import { app } from "$lib/app.svelte";
  import { dateText, kindLabel, type TextKey } from "$lib/i18n";
  import SessionChart from "./SessionChart.svelte";

  const session = $derived(app.session!);
  const row = $derived(app.selectedRow);

  let commentDraft = $state("");
  let reconDraft = $state("");
  $effect(() => {
    commentDraft = row?.comment ?? "";
    reconDraft = row?.recon ?? "";
  });
</script>

<aside class="right panel">
  <div class="tabs">
    <button class="ghost" class:on={app.tab === "stats"} onclick={() => app.openTab("stats")}>{app.t("statistics")}</button>
    <button class="ghost" class:on={app.tab === "solve"} onclick={() => app.openTab("solve")}>{app.t("solve")}</button>
    <button class="ghost" class:on={app.tab === "chart"} onclick={() => app.openTab("chart")}>{app.t("chart")}</button>
    <button class="ghost" class:on={app.tab === "space"} title={app.t("space")} onclick={() => app.openTab("space")}>{app.t("spaceShort")}</button>
    <span class="grow"></span>
    <button class="ghost arrow" disabled={app.busy || !session.can_undo} title="{app.t('undo')} (Ctrl+Z)" aria-label={app.t("undo")} onclick={app.undo}>↶</button>
    <button class="ghost arrow" disabled={app.busy || !session.can_redo} title="{app.t('redo')} (Ctrl+Y)" aria-label={app.t("redo")} onclick={app.redo}>↷</button>
  </div>
  {#if app.tab === "space"}
    {#if app.space}
      {@const space = app.space}
      {@const usual = space.improvement}
      <div class="space">
        <section class="streak">
          <span class="flame" style:background={space.streak.color}></span>
          <div>
            <strong>{space.streak.length === 0 ? app.t("streakNone") : space.streak.length === 1 ? app.t("streakDay") : app.t("streakDays", space.streak.length)}</strong>
            <span class="muted">{app.t(space.streak.active ? "streakToday" : space.streak.length ? "streakKeep" : "streakStart")}</span>
          </div>
          {#if space.streak.longest > 1}<span class="muted longest num">{app.t("streakLongest", space.streak.longest)}</span>{/if}
        </section>

        <section>
          <header>
            <h3>{app.t("usual")}</h3>
            <select aria-label={app.t("usual")} value={usual.reference} onchange={(e) => app.setSetting("improvement_ref", e.currentTarget.value)}>
              {#each ["prev_day", "week", "month", "year", "all"] as ref (ref)}
                <option value={ref}>{app.t(`usualRef_${ref}` as TextKey)}</option>
              {/each}
            </select>
          </header>
          {#if !usual.today_count}
            <p class="muted">{app.t("usualNoToday")}</p>
          {:else if !usual.usual_count}
            <p class="muted">{app.t("usualNoBase")}</p>
          {:else}
            <div class="usual num">
              <div><span class="muted">{app.t("usualToday")} · {usual.today_count}</span><strong>{usual.today}</strong></div>
              <div><span class="muted">{app.t("usualBase")} · {usual.usual_count}</span><strong>{usual.usual}</strong></div>
              <div class="delta" class:fast={usual.faster === true} class:slow={usual.faster === false}>
                <strong>{usual.delta}</strong>
                <span>{app.t(usual.faster ? "usualFaster" : "usualSlower")}</span>
              </div>
            </div>
          {/if}
        </section>

        <section>
          <header>
            <h3>{app.t("activity")}</h3>
            <span class="muted num">{app.t("activityToday", space.today_count)}</span>
          </header>
          <div class="activity">
            {#each space.activity as day (day.date)}
              <i
                class:future={day.future}
                style:--level={day.count && space.busiest ? 0.25 + 0.75 * Math.min(1, day.count / space.busiest) : 0}
                title={day.future ? undefined : app.t("activityDay", day.date, day.count)}
              ></i>
            {/each}
          </div>
        </section>

        <section>
          <header>
            <h3>{app.t("goals")}</h3>
            <button class="manage" onclick={() => app.openGoals()}>{app.t("goalsOpen")}</button>
          </header>
          {#each app.goals.filter((g) => g.place !== "archive") as goal (goal.id)}
            <div class="goal" class:missed={goal.place === "missed"}>
              <div class="goal-line">
                <strong>{goal.title}</strong>
                <span class="muted num">{goal.place === "missed" ? app.t("goalMissed") : goal.countdown}</span>
              </div>
              {#if goal.fraction !== null}
                <div class="goal-bar"><i style:width="{Math.round(goal.fraction * 100)}%"></i></div>
              {/if}
              {#if goal.progress}<span class="muted goal-text">{goal.progress}</span>{/if}
            </div>
          {:else}
            <p class="muted">{app.t("goalsNone")}</p>
          {/each}
        </section>
      </div>
    {/if}
  {:else if app.tab === "chart"}
    <div class="chart-tab">
      {#if app.chart && app.chart.single.length > 1}
        <div class="plot">
          <SessionChart data={app.chart} kinds={app.chartKinds} trend={app.settings.chart_trend !== false} onpick={(i) => app.rows[i] && app.select(app.rows[i].id)} />
        </div>
        <button onclick={() => app.openChart()}>{app.t("chartOpen")}</button>
      {:else}
        <div class="empty"><span class="muted">{app.t("chartEmpty")}</span></div>
      {/if}
    </div>
  {:else if app.tab === "stats" && app.training}
    {@const info = app.training}
    <div class="cases">
      <div class="set num" title={app.t("caseTableHint")}>
        <span class="muted">{app.t("setMean")}</span><strong>{info.baseline}</strong>
        <span class="muted">{app.t("casesMeasured", info.measured, info.total)}</span>
      </div>
      {#if info.fastest && info.slowest}
        <div class="extremes num">
          <span class="muted">{app.t("fastest")}</span><span>{info.fastest.name}</span><span>{info.fastest.mean}</span><span class="fast">{info.fastest.delta}</span>
          <span class="muted">{app.t("slowest")}</span><span>{info.slowest.name}</span><span>{info.slowest.mean}</span><span class="slow">{info.slowest.delta}</span>
        </div>
      {/if}
      {#if info.measured}
        <table class="stats case-table num">
          <thead>
            <tr><th>{app.t("caseLabel")}</th><th>{app.t("mean")}</th><th>Δ</th><th>n</th><th>DNF</th></tr>
          </thead>
          <tbody>
            {#each info.groups as group (group.name)}
              {#each group.subs as sub (sub.name)}
                {#each sub.cases.filter((c) => c.count) as item (item.id)}
                  <tr title={item.name}>
                    <th>{item.label}</th>
                    <td>{item.mean}</td>
                    <td class:fast={item.delta.startsWith("−")} class:slow={item.delta.startsWith("+")}>{item.delta}</td>
                    <td>{item.count}</td>
                    <td>{item.dnf || ""}</td>
                  </tr>
                {/each}
              {/each}
            {/each}
          </tbody>
        </table>
      {:else}
        <div class="empty"><span class="muted">{app.t("noCaseTimes")}</span></div>
      {/if}
    </div>
  {:else if app.tab === "stats"}
    <table class="stats num">
      <thead>
        <tr>
          <th><button class="cell add" title={app.t("averageAdd")} aria-label={app.t("averageAdd")} onclick={() => app.addAverage()}>+</button></th>
          <th>{app.t("current")}</th><th>{app.t("best")}</th>
        </tr>
      </thead>
      <tbody>
        {#each session.stats as stat (stat.kind)}
          <tr>
            <th>
              {kindLabel(app.lang, stat.kind)}
              {#if stat.kind.startsWith("ao")}
                <button class="cell remove" title={app.t("averageRemove", stat.kind)} aria-label={app.t("averageRemove", stat.kind)} onclick={() => app.setAverage(Number(stat.kind.slice(2)), false)}>×</button>
              {/if}
            </th>
            <td>
              {#if stat.current !== "-"}
                <button class="cell" title={app.t("averageHint")} onclick={() => app.openAverage(stat.kind, session.rows.length - 1)}>{stat.current}</button>
              {:else}-{/if}
            </td>
            <td class="best">
              {#if stat.best_at !== null}
                <button class="cell" title={app.t("averageHint")} onclick={() => app.openAverage(stat.kind, stat.best_at!)}>{stat.best}</button>
              {:else}-{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if row}
    <div class="detail">
      <div class="head">
        <div class="big num" class:pb={row.pb} class:dnf={row.pen === -1}>{row.time}</div>
        <span class="muted num">#{session.rows.indexOf(row) + 1}</span>
      </div>
      <div class="actions">
        <button class:on={row.pen === 0} onclick={() => app.penalty(row, 0)}>{app.t("ok")}</button>
        <button class:on={row.pen === 2000} disabled={!row.raw} onclick={() => app.penalty(row, 2000)}>{app.t("plus2")}</button>
        <button class:on={row.pen === -1} onclick={() => app.penalty(row, -1)}>{app.t("dnf")}</button>
        <button class="danger" onclick={() => app.remove(row)}>{app.t("delete")}</button>
      </div>
      <dl>
        <dt>{app.t("date")}</dt>
        <dd class="num">{dateText(app.lang, row.date)}</dd>
        {#if row.pen !== 0 && row.raw}
          <dt>{app.t("rawTime")}</dt>
          <dd class="num">{row.raw}</dd>
        {/if}
        {#if row.case}
          <dt>{app.t("caseLabel")}</dt>
          <dd>{row.case}</dd>
        {/if}
        <dt>{app.t("scramble")}</dt>
        <dd class="mono selectable">{row.scramble || "-"}</dd>
      </dl>
      <label class="comment">
        <span class="muted">{app.t("comment")}</span>
        <textarea rows="3" placeholder={app.t("commentHint")} bind:value={commentDraft} onblur={() => row && app.comment(row, commentDraft)}></textarea>
      </label>
      {#if app.recon?.available}
        {@const info = app.recon}
        <label class="comment">
          <span class="recon-head">
            <span class="muted">{app.t("recon")}</span>
            <button class="replay" disabled={!info.moves.length || Boolean(info.error)} onclick={() => app.openReplay(row)}>{app.t("replayOpen")}</button>
          </span>
          <textarea class="mono-area" rows="4" placeholder={app.t("reconHint")} bind:value={reconDraft} onblur={() => row && app.saveRecon(row, reconDraft)}></textarea>
        </label>
        {#if info.error}
          <span class="recon-info bad">{info.error}</span>
        {:else if info.stm}
          <span class="recon-info num">
            {app.t("reconMoves", info.stm)}{info.tps ? " · " + app.t("reconTps", info.tps) : ""} ·
            <b class:good={info.solved} class:bad={!info.solved}>{app.t(info.solved ? "reconSolves" : "reconNot")}</b>
            {#each info.lines.filter(([name]) => name) as [name, count], i (i)}<span class="muted"> · {name} {count}</span>{/each}
          </span>
        {/if}
      {/if}
    </div>
  {:else}
    <div class="empty"><span class="muted">{app.t("noSolveSelected")}</span></div>
  {/if}
</aside>

<style>
  .tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 8px;
    border-bottom: 1px solid var(--line);
  }

  .grow {
    flex: 1;
  }

  .tabs > button:not(.arrow) {
    padding: 6px 9px;
    white-space: nowrap;
  }

  .tabs .arrow {
    padding: 4px 6px;
  }

  .arrow {
    padding: 4px 10px;
    font-size: 18px;
  }

  .stats {
    width: 100%;
    border-collapse: collapse;
  }

  .stats th,
  .stats td {
    padding: 7px 14px;
    text-align: right;
    font-weight: 400;
  }

  .stats thead th {
    color: var(--faint);
    font-size: 12px;
  }

  .stats tbody th {
    text-align: left;
    color: var(--muted);
  }

  .stats tbody tr + tr {
    border-top: 1px solid var(--line);
  }

  .stats .best {
    color: var(--pb);
  }

  .cell {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font-variant-numeric: tabular-nums;
  }

  .cell:hover {
    text-decoration: underline;
  }

  .add {
    color: var(--muted);
    font-size: 15px;
  }

  /* la × compare passando sulla riga */
  .remove {
    margin-left: 4px;
    color: var(--faint);
    opacity: 0;
  }

  tr:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }

  .remove:hover {
    color: var(--danger);
    text-decoration: none;
  }

  .space {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }

  .space section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    border-bottom: 1px solid var(--line);
  }

  .space header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .space h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .space select {
    padding: 2px 6px;
    font-size: 12px;
  }

  .space p {
    margin: 0;
    font-size: 13px;
  }

  .space .streak {
    flex-direction: row;
    align-items: center;
    gap: 12px;
  }

  .streak div {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: 13px;
  }

  .streak strong {
    font-size: 16px;
  }

  /* la fiamma: una goccia del colore della serie */
  .flame {
    width: 22px;
    height: 22px;
    flex: none;
    border-radius: 50% 50% 50% 50% / 62% 62% 38% 38%;
    rotate: 0deg;
    clip-path: polygon(50% 0, 82% 38%, 100% 68%, 82% 100%, 18% 100%, 0 68%, 18% 38%);
  }

  .longest {
    font-size: 12px;
    white-space: nowrap;
  }

  .usual {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: 10px;
    align-items: end;
  }

  .usual div {
    display: flex;
    flex-direction: column;
    font-size: 12px;
  }

  .usual strong {
    font-size: 18px;
  }

  .delta {
    align-items: flex-end;
    color: var(--muted);
  }

  .delta.fast {
    color: var(--ok);
  }

  .delta.slow {
    color: var(--danger);
  }

  /* una colonna per settimana, da lunedì (in alto) a domenica */
  .activity {
    display: grid;
    grid-template-rows: repeat(7, 1fr);
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 3px;
  }

  .activity i {
    aspect-ratio: 1;
    border-radius: 3px;
    background: color-mix(in srgb, var(--accent) calc(var(--level) * 100%), var(--surface-2));
  }

  .activity i.future {
    background: transparent;
  }

  .manage {
    padding: 2px 8px;
    font-size: 12px;
  }

  .goal {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
  }

  .goal.missed strong {
    color: var(--danger);
  }

  .goal-line {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }

  .goal-line strong {
    overflow-wrap: anywhere;
  }

  .goal-line span {
    font-size: 12px;
    white-space: nowrap;
  }

  .goal-bar {
    height: 5px;
    border-radius: 3px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .goal-bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width var(--normal) var(--ease-out);
  }

  .goal-text {
    font-size: 12px;
  }

  .chart-tab {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    padding: 10px;
  }

  .chart-tab .plot {
    flex: 1;
    min-height: 140px;
    max-height: 340px;
  }

  .chart-tab button {
    align-self: flex-end;
    font-size: 12px;
  }

  .cases {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }

  .set {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 12px 14px 6px;
  }

  .set strong {
    font-size: 18px;
  }

  .set span:last-child {
    margin-left: auto;
    font-size: 12px;
  }

  .extremes {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    gap: 2px 10px;
    padding: 0 14px 10px;
    font-size: 13px;
    border-bottom: 1px solid var(--line);
  }

  .extremes span:nth-child(4n + 2) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .fast {
    color: var(--ok);
  }

  .slow {
    color: var(--danger);
  }

  .case-table th,
  .case-table td {
    padding: 5px 8px;
  }

  .case-table th:first-child {
    padding-left: 14px;
    text-align: left;
  }

  .case-table td:last-child,
  .case-table th:last-child {
    padding-right: 14px;
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    overflow-y: auto;
  }

  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }

  .big {
    font-family: var(--font-display);
    font-size: 40px;
    font-weight: 600;
    line-height: 1.1;
  }

  .big.pb {
    color: var(--pb);
  }

  .big.dnf {
    color: var(--danger);
  }

  .actions {
    display: flex;
    gap: 6px;
  }

  .actions button {
    flex: 1;
    padding: 6px 4px;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    text-align: right;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--font-mono);
    font-size: 13px;
    text-align: left;
    grid-column: 1 / -1;
    white-space: pre-wrap;
  }

  .selectable {
    user-select: text;
  }

  .comment {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  textarea {
    resize: vertical;
  }

  .recon-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .replay {
    padding: 2px 8px;
    font-size: 12px;
  }

  .mono-area {
    font-family: var(--font-mono);
    font-size: 13px;
  }

  .recon-info {
    font-size: 12px;
  }

  .good {
    color: var(--ok);
  }

  .bad {
    color: var(--danger);
  }
</style>
