<script lang="ts">
  // Impostazioni: per ora quelle che servono al timer e alla lista. Ogni modifica vale subito.
  import type { Settings } from "$lib/api";
  import { text, type TextKey } from "$lib/i18n";

  let {
    settings,
    onchange,
    onclose,
  }: {
    settings: Settings;
    onchange: (key: string, value: unknown) => void;
    onclose: () => void;
  } = $props();

  const lang = $derived(String(settings.language));
  const t = (key: TextKey, ...values: (string | number)[]) => text(lang, key, ...values);

  const averages = $derived((settings.stats_averages as number[]).join(", "));

  function setAverages(value: string) {
    const list = value
      .split(/[\s,;]+/)
      .map(Number)
      .filter((n) => Number.isInteger(n));
    onchange("stats_averages", list);
  }

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });
</script>

<dialog bind:this={dialog} onclose={onclose}>
  <header>
    <h2>{t("settings")}</h2>
    <button class="ghost" onclick={() => dialog?.close()}>{t("close")}</button>
  </header>

  <section>
    <h3>{t("language")}</h3>
    <label>
      <span>{t("language")}</span>
      <select value={settings.language} onchange={(e) => onchange("language", e.currentTarget.value)}>
        <option value="it">Italiano</option>
        <option value="en">English</option>
      </select>
    </label>
    <p class="muted note">{t("restartForLanguage")}</p>
  </section>

  <section>
    <h3>{t("timerSection")}</h3>
    <label>
      <span>{t("inputMethod")}</span>
      <select value={settings.input_method} onchange={(e) => onchange("input_method", e.currentTarget.value)}>
        <option value="space">{t("inputSpace")}</option>
        <option value="manual">{t("inputManual")}</option>
      </select>
    </label>
    <label>
      <span>{t("holdTime")}</span>
      <span class="inline">
        <input
          type="number"
          min="0"
          max="2"
          step="0.05"
          value={settings.hold_time}
          onchange={(e) => onchange("hold_time", Number(e.currentTarget.value))}
        />
        {t("seconds")}
      </span>
    </label>
    <label>
      <span>{t("stopKey")}</span>
      <select value={settings.stop_key} onchange={(e) => onchange("stop_key", e.currentTarget.value)}>
        <option value="any">{t("stopAny")}</option>
        <option value="space">{t("stopSpace")}</option>
      </select>
    </label>
    <label>
      <span>{t("timerUpdate")}</span>
      <select value={settings.timer_update} onchange={(e) => onchange("timer_update", e.currentTarget.value)}>
        <option value="realtime">{t("updRealtime")}</option>
        <option value="0.1">{t("updTenths")}</option>
        <option value="seconds">{t("updSeconds")}</option>
        <option value="solve">{t("updSolve")}</option>
        <option value="none">{t("updNone")}</option>
      </select>
    </label>
    <label class="check">
      <input type="checkbox" checked={Boolean(settings.inspection)} onchange={(e) => onchange("inspection", e.currentTarget.checked)} />
      <span>{t("useInspection")}</span>
    </label>
    <label class="check">
      <input type="checkbox" checked={Boolean(settings.millis)} onchange={(e) => onchange("millis", e.currentTarget.checked)} />
      <span>{t("millis")}</span>
    </label>
    <label>
      <span>{t("decimalSep")}</span>
      <select value={settings.decimal_sep} onchange={(e) => onchange("decimal_sep", e.currentTarget.value)}>
        <option value=".">12.34</option>
        <option value=",">12,34</option>
      </select>
    </label>
  </section>

  <section>
    <h3>{t("statistics")}</h3>
    <label>
      <span>{t("averages")}</span>
      <input type="text" value={averages} onchange={(e) => setAverages(e.currentTarget.value)} />
    </label>
  </section>
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    padding: 0 20px 20px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    /* una finestra modale resta al centro e non nasce dal nulla: parte appena più piccola */
    opacity: 1;
    transform: scale(1);
    transition:
      opacity var(--normal) var(--ease-out),
      transform var(--normal) var(--ease-out),
      overlay var(--normal) allow-discrete,
      display var(--normal) allow-discrete;
  }

  @starting-style {
    dialog[open] {
      opacity: 0;
      transform: scale(0.96);
    }
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }

  header {
    position: sticky;
    top: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 0 8px;
    background: var(--surface);
  }

  h2 {
    margin: 0;
    font-size: 18px;
  }

  h3 {
    margin: 20px 0 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 40px;
  }

  label.check {
    justify-content: flex-start;
    gap: 10px;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  input[type="number"] {
    width: 84px;
  }

  input[type="text"] {
    width: 220px;
  }

  .note {
    margin: 0;
    font-size: 12px;
  }
</style>
