<script lang="ts">
  // Impostazioni: ogni modifica vale subito. Le voci sono descritte da una tabella (chiave,
  // etichetta, tipo), così la ricerca le trova tutte; Stackmat e Dati hanno controlli propri.
  import { api, type Settings } from "$lib/api";
  import { app } from "$lib/app.svelte";
  import { isTextKey, text, type TextKey } from "$lib/i18n";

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
  // un nome è una chiave dei testi, oppure un testo che vale in ogni lingua (12.34, 3D, English)
  const label = (name: string) => (isTextKey(name) ? t(name) : name);

  type Option = [string, string];
  type Item =
    | { key: string; label: TextKey; kind: "bool"; hint?: TextKey }
    | { key: string; label: TextKey; kind: "select"; options: Option[]; hint?: TextKey }
    | { key: string; label: TextKey; kind: "number"; min: number; max: number; step: number; unit?: TextKey; hint?: TextKey }
    | { key: string; label: TextKey; kind: "list"; hint?: TextKey }
    | { key: string; label: TextKey; kind: "kinds"; hint?: TextKey };
  type Section = { id: string; title: TextKey; items: Item[] };

  const sections: Section[] = [
    {
      id: "language",
      title: "language",
      items: [
        {
          key: "language",
          label: "language",
          kind: "select",
          options: [
            ["it", "Italiano"],
            ["en", "English"],
          ],
          hint: "restartForLanguage",
        },
      ],
    },
    {
      id: "timer",
      title: "timerSection",
      items: [
        {
          key: "input_method",
          label: "inputMethod",
          kind: "select",
          options: [
            ["space", "inputSpace"],
            ["manual", "inputManual"],
          ],
        },
        { key: "hold_time", label: "holdTime", kind: "number", min: 0, max: 2, step: 0.05, unit: "seconds" },
        {
          key: "stop_key",
          label: "stopKey",
          kind: "select",
          options: [
            ["any", "stopAny"],
            ["space", "stopSpace"],
          ],
        },
        {
          key: "timer_update",
          label: "timerUpdate",
          kind: "select",
          options: [
            ["realtime", "updRealtime"],
            ["0.1", "updTenths"],
            ["seconds", "updSeconds"],
            ["solve", "updSolve"],
            ["none", "updNone"],
          ],
        },
        { key: "inspection", label: "useInspection", kind: "bool", hint: "inspectionHint" },
        {
          key: "inspection_alert",
          label: "inspectionAlert",
          kind: "select",
          options: [
            ["none", "alertNone"],
            ["visual", "alertVisual"],
            ["beep", "alertBeep"],
            ["voice", "alertVoice"],
          ],
        },
      ],
    },
    {
      id: "format",
      title: "formatSection",
      items: [
        { key: "millis", label: "millis", kind: "bool" },
        {
          key: "decimal_sep",
          label: "decimalSep",
          kind: "select",
          options: [
            [".", "12.34"],
            [",", "12,34"],
          ],
        },
        {
          key: "int_unit",
          label: "intUnit",
          kind: "select",
          options: [
            ["cs", "intUnitCs"],
            ["s", "intUnitS"],
            ["ms", "intUnitMs"],
          ],
          hint: "intUnitHint",
        },
        { key: "pct_decimals", label: "pctDecimals", kind: "bool" },
      ],
    },
    {
      id: "scramble",
      title: "scrambleSection",
      items: [
        {
          key: "scramble_click",
          label: "scrambleClick",
          kind: "select",
          options: [
            ["copy", "scrambleClickCopy"],
            ["next", "scrambleClickNext"],
            ["none", "scrambleClickNone"],
          ],
        },
        { key: "preview_show", label: "previewShow", kind: "bool" },
        {
          key: "preview_mode",
          label: "previewMode",
          kind: "select",
          options: [
            ["3d", "3D"],
            ["2d", "previewFlat"],
          ],
        },
        { key: "preview_spin", label: "previewSpin", kind: "bool" },
        { key: "preview_spin_speed", label: "previewSpinSpeed", kind: "number", min: 1, max: 30, step: 1 },
      ],
    },
    {
      id: "stats",
      title: "statistics",
      items: [
        { key: "stats_averages", label: "averages", kind: "list" },
        { key: "list_newest_first", label: "listNewestFirst", kind: "bool" },
        { key: "highlight_pb", label: "highlightPb", kind: "bool" },
        { key: "sessions_filter_event", label: "sessionsFilter", kind: "bool" },
        { key: "chart_trend", label: "chartTrendSetting", kind: "bool" },
      ],
    },
    {
      id: "notify",
      title: "notifySection",
      items: [
        { key: "notify_records", label: "notifyRecords", kind: "bool" },
        { key: "notify_kinds", label: "notifyKinds", kind: "kinds" },
        { key: "notify_ever", label: "notifyEver", kind: "bool" },
        { key: "notify_day", label: "notifyDay", kind: "bool" },
        { key: "notify_week", label: "notifyWeek", kind: "bool" },
        { key: "notify_month", label: "notifyMonth", kind: "bool" },
        { key: "notify_session_only", label: "notifySessionOnly", kind: "bool", hint: "notifySessionOnlyHint" },
        { key: "pb_rank_max", label: "pbRankMax", kind: "number", min: 1, max: 10, step: 1, hint: "pbRankMaxHint" },
        { key: "notify_rank_kinds", label: "notifyRankKinds", kind: "kinds" },
        { key: "notify_goals", label: "notifyGoals", kind: "bool" },
        { key: "notification_seconds", label: "notificationSeconds", kind: "number", min: 1, max: 60, step: 1, unit: "seconds" },
      ],
    },
    {
      id: "trainer",
      title: "trainer",
      items: [
        {
          key: "training_pick",
          label: "pickOrder",
          kind: "select",
          options: [
            ["deck", "pickDeck"],
            ["random", "pickRandom"],
            ["real", "pickReal"],
            ["adaptive", "pickAdaptive"],
          ],
          hint: "trainerColorsHint",
        },
      ],
    },
    {
      id: "look",
      title: "lookSection",
      items: [
        {
          key: "theme",
          label: "theme",
          kind: "select",
          options: [
            ["dark", "themeDark"],
            ["light", "themeLight"],
          ],
          hint: "lookHint",
        },
      ],
    },
  ];

  let query = $state("");
  const words = $derived(query.trim().toLowerCase());
  const has = (s: string) => s.toLowerCase().includes(words);
  const visible = $derived(
    sections
      .map((section) => ({ ...section, items: section.items.filter((item) => !words || has(t(section.title)) || has(t(item.label)) || has(item.key) || (item.hint ? has(t(item.hint)) : false)) }))
      .filter((section) => section.items.length),
  );
  const custom = (title: TextKey, extra: string) => !words || has(t(title) + " " + extra);

  const kindChoices = $derived(["single", "mo3", ...((settings.stats_averages as number[]) ?? []).map((n) => `ao${n}`)]);
  function toggleKind(key: string, kind: string, on: boolean) {
    const now = ((settings[key] as string[]) ?? []).filter((k) => k !== kind);
    onchange(key, on ? [...now, kind] : now);
  }

  function setList(key: string, value: string) {
    onchange(
      key,
      value
        .split(/[\s,;]+/)
        .map(Number)
        .filter((n) => Number.isInteger(n)),
    );
  }

  let devices = $state<string[]>([]);
  $effect(() => {
    api.audioDevices().then((list) => (devices = list));
  });

  let picker = $state<HTMLInputElement>();
  function importFile() {
    const file = picker?.files?.[0];
    if (!file) return;
    file.text().then((content) => {
      dialog?.close();
      app.importCstimer(content);
    });
    picker!.value = "";
  }

  let backupPicker = $state<HTMLInputElement>();
  function restoreFile() {
    const file = backupPicker?.files?.[0];
    if (!file) return;
    file.text().then((content) => {
      dialog?.close();
      app.restoreBackup(content);
    });
    backupPicker!.value = "";
  }

  let dialog = $state<HTMLDialogElement>();
  $effect(() => {
    dialog?.showModal();
  });
</script>

<dialog bind:this={dialog} onclose={onclose}>
  <header>
    <h2>{t("settings")}</h2>
    <input type="search" placeholder={t("settingsSearch")} aria-label={t("settingsSearch")} bind:value={query} />
    <button class="ghost" onclick={() => dialog?.close()}>{t("close")}</button>
  </header>

  <div class="body">
    {#each visible as section (section.id)}
      <section>
        <h3>{t(section.title)}</h3>
        {#each section.items as item (item.key)}
          {#if item.kind === "bool"}
            <label class="check">
              <input type="checkbox" checked={Boolean(settings[item.key])} onchange={(e) => onchange(item.key, e.currentTarget.checked)} />
              <span>{t(item.label)}</span>
            </label>
          {:else if item.kind === "select"}
            <label>
              <span>{t(item.label)}</span>
              <select value={String(settings[item.key])} onchange={(e) => onchange(item.key, e.currentTarget.value)}>
                {#each item.options as [value, name] (value)}<option {value}>{label(name)}</option>{/each}
              </select>
            </label>
          {:else if item.kind === "number"}
            <label>
              <span>{t(item.label)}</span>
              <span class="inline">
                <input type="number" min={item.min} max={item.max} step={item.step} value={settings[item.key]} onchange={(e) => onchange(item.key, Number(e.currentTarget.value))} />
                {#if item.unit}{t(item.unit)}{/if}
              </span>
            </label>
          {:else if item.kind === "list"}
            <label>
              <span>{t(item.label)}</span>
              <input type="text" value={((settings[item.key] as number[]) ?? []).join(", ")} onchange={(e) => setList(item.key, e.currentTarget.value)} />
            </label>
          {:else}
            <div class="row">
              <span>{t(item.label)}</span>
              <span class="kinds">
                {#each kindChoices as kind (kind)}
                  <label class="chip">
                    <input type="checkbox" checked={((settings[item.key] as string[]) ?? []).includes(kind)} onchange={(e) => toggleKind(item.key, kind, e.currentTarget.checked)} />
                    {kind === "single" ? t("single") : kind}
                  </label>
                {/each}
              </span>
            </div>
          {/if}
          {#if item.hint}<p class="muted note">{t(item.hint)}</p>{/if}
        {/each}
      </section>
    {/each}

    {#if custom("stackmat", t("stackmatAuto") + " " + t("stackmatDevice"))}
      <section>
        <h3>{t("stackmat")}</h3>
        <label class="check">
          <input type="checkbox" checked={Boolean(settings.stackmat_auto)} onchange={(e) => onchange("stackmat_auto", e.currentTarget.checked)} />
          <span>{t("stackmatAuto")}</span>
        </label>
        <p class="muted note">{t("stackmatAutoHint")}</p>
        <label>
          <span>{t("stackmatDevice")}</span>
          <select class="wide" value={settings.stackmat_device} onchange={(e) => onchange("stackmat_device", e.currentTarget.value)}>
            <option value="">{t("stackmatDefaultDevice")}</option>
            {#each devices as device (device)}<option value={device}>{device}</option>{/each}
            {#if settings.stackmat_device && !devices.includes(String(settings.stackmat_device))}
              <option value={settings.stackmat_device}>{settings.stackmat_device}</option>
            {/if}
          </select>
        </label>
        <label>
          <span>{t("stackmatProtocol")}</span>
          <select value={settings.stackmat_protocol} onchange={(e) => onchange("stackmat_protocol", e.currentTarget.value)}>
            <option value="stackmat">Stackmat (SpeedStacks, QiYi, YJ)</option>
            <option value="moyu">MoYu</option>
          </select>
        </label>
        <label class="check">
          <input type="checkbox" checked={Boolean(settings.stackmat_use_header)} onchange={(e) => onchange("stackmat_use_header", e.currentTarget.checked)} />
          <span>{t("stackmatHeader")}</span>
        </label>
        <label>
          <span>{t("stackmatChannel")}</span>
          <select value={String(settings.stackmat_channel)} onchange={(e) => onchange("stackmat_channel", Number(e.currentTarget.value))}>
            <option value="0">1</option>
            <option value="1">2</option>
          </select>
        </label>
        <div class="row">
          <span>{t("stackmatLevel")}</span>
          <span class="meter"><i style:width="{Math.round(app.stackmatLevel * 100)}%" class:live={app.stackmatStatus.code === "ok"}></i></span>
        </div>
        <p class="muted note">{app.t(`audio_${app.stackmatStatus.code}` as TextKey, app.stackmatStatus.detail)}</p>
      </section>
    {/if}

    {#if custom("data", t("backupExport") + " " + t("cstimerImport") + " backup csTimer")}
      <section>
        <h3>{t("data")}</h3>
        <p class="muted note">{t("backupHint")}</p>
        <div class="row buttons">
          <button onclick={() => app.exportBackup()}>{t("backupExport")}</button>
          <button onclick={() => backupPicker?.click()}>{t("backupRestoreButton")}</button>
          <input bind:this={backupPicker} type="file" accept=".json,application/json" hidden onchange={restoreFile} />
        </div>
        <p class="muted note">{t("cstimerHint")}</p>
        <div class="row buttons">
          <button onclick={() => picker?.click()}>{t("cstimerImport")}</button>
          <input bind:this={picker} type="file" accept=".txt,.json,text/plain,application/json" hidden onchange={importFile} />
        </div>
      </section>
    {/if}

    {#if !words}
      <section>
        <div class="row buttons">
          <span class="muted note grow">{t("resetHint")}</span>
          <button class="danger" onclick={() => app.resetSettings()}>{t("resetAll")}</button>
        </div>
        <p class="muted note">{app.boot?.name} {app.boot?.version}</p>
      </section>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    width: min(620px, calc(100vw - 48px));
    height: calc(100vh - 48px);
    padding: 0;
  }

  dialog[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 16px 12px 20px;
    border-bottom: 1px solid var(--line);
  }

  header input {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 18px;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 20px 20px;
  }

  h3 {
    margin: 20px 0 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  label,
  .row {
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
    margin: 0 0 4px;
    font-size: 12px;
  }

  .kinds {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 2px 10px;
    max-width: 380px;
  }

  .chip {
    min-height: 26px;
    justify-content: flex-start;
    gap: 5px;
    font-size: 13px;
  }

  .buttons {
    justify-content: flex-end;
    gap: 8px;
  }

  .grow {
    flex: 1;
  }

  .wide {
    max-width: 280px;
  }

  .meter {
    width: 220px;
    height: 8px;
    border-radius: 4px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .meter i {
    display: block;
    height: 100%;
    background: var(--muted);
  }

  .meter i.live {
    background: var(--ok);
  }
</style>
