<script lang="ts">
  // "Il tuo spazio": streak, rispetto al solito, attività e obiettivi. Sta a destra sotto il
  // dettaglio della solve; i numeri li legge `app.refreshSpace` quando il riquadro si vede.
  import { app } from "$lib/app.svelte";
  import { countdownText, type TextKey } from "$lib/i18n";
  import Icon from "./Icon.svelte";
  import Select from "./Select.svelte";

  // i riquadri scelti nelle impostazioni, nel loro ordine
  const widgets = $derived.by(() => {
    const saved = app.settings.dashboard_widgets;
    const list = Array.isArray(saved) ? saved.map(String).filter((w) => ["streak", "improvement", "activity", "goal"].includes(w)) : [];
    return list.length ? list : ["streak", "improvement", "activity", "goal"];
  });
  const goals = $derived(app.goals.filter((g) => g.place !== "archive"));

  // il conto alla rovescia scorre solo mentre si vede
  $effect(() => {
    if (!goals.some((g) => g.place === "active" && !g.done)) return;
    app.clock = Date.now();
    const timer = window.setInterval(() => {
      app.clock = Date.now();
      // un obiettivo appena scaduto cambia posto: lo decide il core
      if (goals.some((g) => g.place === "active" && !g.done && g.deadline <= app.clock)) app.refreshSpace();
    }, 1000);
    return () => clearInterval(timer);
  });
</script>

<section class="panel space-panel" aria-label={app.t("space")}>
  {#if app.space}
    {@const space = app.space}
    {@const usual = space.improvement}
    <div class="space">
      {#each widgets as widget (widget)}
        {#if widget === "streak"}
          <section class="streak">
            <span class="flame" class:cold={!space.streak.length} style:color={space.streak.length ? space.streak.color : undefined}><Icon name="flame" size={22} /></span>
            <div>
              <strong>{space.streak.length === 0 ? app.t("streakNone") : space.streak.length === 1 ? app.t("streakDay") : app.t("streakDays", space.streak.length)}</strong>
              <span class="muted">{app.t(space.streak.active ? "streakToday" : space.streak.length ? "streakKeep" : "streakStart")}</span>
            </div>
            {#if space.streak.longest > 1}<span class="muted longest num">{app.t("streakLongest", space.streak.longest)}</span>{/if}
          </section>
        {:else if widget === "improvement"}
          <section>
            <header>
              <h3 class="label">{app.t("usual")}</h3>
              <Select
                quiet
                value={usual.reference}
                label={app.t("usual")}
                options={["prev_day", "week", "month", "year", "all"].map((ref) => ({ value: ref, label: app.t(`usualRef_${ref}` as TextKey) }))}
                onchange={(value) => app.setSetting("improvement_ref", value)}
              />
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
                  <span>{app.t(usual.faster ? "usualFaster" : "usualSlower")}</span>
                  <strong>{usual.delta}</strong>
                </div>
              </div>
            {/if}
          </section>
        {:else if widget === "activity"}
          <section>
            <header>
              <h3 class="label">{app.t("activity")}</h3>
              <span class="muted num small-text">{app.t("activityToday", space.today_count)}</span>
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
        {:else}
          <section>
            <header>
              <h3 class="label">{app.t("goals")}</h3>
              <button class="small ghost" onclick={() => app.openGoals()}>{app.t("goalsOpen")}</button>
            </header>
            {#each goals as goal (goal.id)}
              <div class="goal" class:missed={goal.place === "missed"}>
                <div class="goal-line">
                  <strong>{goal.title}</strong>
                  <span class="muted num">{goal.place === "missed" ? app.t("goalMissed") : countdownText(app.lang, goal, app.clock)}</span>
                </div>
                {#if goal.fraction !== null}
                  <div class="goal-bar"><i style:transform="scaleX({Math.max(0, Math.min(1, goal.fraction))})"></i></div>
                {/if}
                {#if goal.progress}<span class="muted small-text">{goal.progress}</span>{/if}
              </div>
            {:else}
              <p class="muted">{app.t("goalsNone")}</p>
            {/each}
          </section>
        {/if}
      {/each}
    </div>
  {:else}
    <div class="empty"></div>
  {/if}
</section>

<style>
  .space-panel {
    flex: 1;
    overflow: hidden;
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
    gap: var(--s-2);
    padding: var(--s-3) var(--pad);
  }

  .space section + section {
    border-top: 1px solid var(--line);
  }

  .space header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    min-height: 24px;
  }

  .space header :global(button) {
    margin-right: -6px;
  }

  .space p,
  .small-text {
    font-size: var(--fs-sm);
  }

  .space .streak {
    flex-direction: row;
    align-items: center;
    gap: var(--s-3);
  }

  .streak div {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    font-size: var(--fs-sm);
  }

  .streak strong {
    font-size: var(--fs-lg);
    font-weight: 600;
  }

  .flame {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    flex: none;
    border-radius: 12px;
    background: color-mix(in srgb, currentColor 14%, transparent);
  }

  .flame.cold {
    color: var(--faint);
  }

  .longest {
    font-size: var(--fs-sm);
    white-space: nowrap;
  }

  .usual {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: var(--s-3);
    align-items: end;
  }

  .usual div {
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: var(--fs-sm);
  }

  .usual strong {
    font-size: var(--fs-xl);
    font-weight: 600;
    line-height: 1.2;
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
    background: color-mix(in srgb, var(--accent) calc(var(--level) * 100%), var(--hover));
  }

  .activity i.future {
    background: transparent;
  }

  .goal {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: var(--fs-md);
  }

  .goal + .goal {
    margin-top: var(--s-2);
  }

  .goal strong {
    font-weight: 600;
  }

  .goal.missed strong {
    color: var(--danger);
  }

  .goal-line {
    display: flex;
    justify-content: space-between;
    gap: var(--s-2);
  }

  .goal-line strong {
    overflow-wrap: anywhere;
  }

  .goal-line span {
    font-size: var(--fs-sm);
    white-space: nowrap;
  }

  .goal-bar {
    height: 5px;
    border-radius: 3px;
    background: var(--hover);
    overflow: hidden;
  }

  .goal-bar i {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: linear-gradient(90deg, var(--accent), var(--timer-ready));
    transform-origin: left;
    transition: transform var(--slow) var(--ease-out);
  }
</style>
