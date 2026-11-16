<script lang="ts">
  // Impostazioni: a sinistra le pagine raggruppate e la ricerca, a destra una pagina alla volta.
  // Ogni modifica vale subito. Le voci sono descritte da una tabella (chiave, etichetta, tipo),
  // così la ricerca le trova tutte e ogni pagina ha lo stesso ritmo: etichetta a sinistra,
  // controllo a destra, spiegazione piccola sotto l'etichetta.
  import { api, type Settings } from "$lib/api";
  import { app } from "$lib/app.svelte";
  import { isTextKey, text, type TextKey } from "$lib/i18n";
  import { DEFAULTS, THEME_ORDER, THEMES, themeColors } from "$lib/theme";
  import Dialog from "./Dialog.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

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

  type Value = string | number | boolean;
  type Option = [Value, string];
  type Base = { key: string; label: TextKey; hint?: TextKey };
  type Item =
    | (Base & { kind: "bool" })
    | (Base & { kind: "select"; options: Option[] })
    | (Base & { kind: "segment"; options: Option[] })
    | (Base & { kind: "number"; min: number; max: number; step: number; unit?: string })
    | (Base & { kind: "range"; min: number; max: number; step: number; unit?: string })
    | (Base & { kind: "list" })
    | (Base & { kind: "kinds" })
    | (Base & { kind: "font"; fonts: string[] })
    | (Base & { kind: "colors"; group: "colors" | "puzzle_colors"; colors: [string, string][] })
    | (Base & { kind: "custom" });
  type Page = { id: string; icon: IconName; title: TextKey; desc: TextKey; items: Item[] };
  type Group = { title: TextKey; pages: Page[] };

  const UI_FONTS = ["Segoe UI Variable Text", "Segoe UI", "Bahnschrift", "Calibri", "Arial", "Verdana", "Tahoma"];
  const TIMER_FONTS = ["Segoe UI Variable Display", "Segoe UI", "Bahnschrift", "Cascadia Mono", "Consolas", "Arial", "Impact"];
  const MONO_FONTS = ["Cascadia Mono", "Cascadia Code", "Consolas", "Courier New", "Lucida Console", "Segoe UI"];
  const cube = (prefix: string): [string, string][] => ["U", "F", "R", "D", "L", "B"].map((f) => [`${prefix}_${f}`, f]);

  const groups: Group[] = [
    {
      title: "setGroupTimer",
      pages: [
        {
          id: "timer",
          icon: "timer",
          title: "pageTimer",
          desc: "pageTimerDesc",
          items: [
            { key: "input_method", label: "inputMethod", kind: "select", options: [["space", "inputSpace"], ["manual", "inputManual"]] },
            { key: "hold_time", label: "holdTime", kind: "number", min: 0, max: 2, step: 0.05, unit: "seconds" },
            { key: "stop_key", label: "stopKey", kind: "select", options: [["any", "stopAny"], ["space", "stopSpace"]] },
            { key: "inspection", label: "useInspection", kind: "bool", hint: "inspectionHint" },
            { key: "inspection_alert", label: "inspectionAlert", kind: "select", options: [["none", "alertNone"], ["visual", "alertVisual"], ["beep", "alertBeep"], ["voice", "alertVoice"]] },
            { key: "timer_update", label: "timerUpdate", kind: "select", options: [["realtime", "updRealtime"], ["0.1", "updTenths"], ["seconds", "updSeconds"], ["solve", "updSolve"], ["none", "updNone"]] },
            { key: "hide_while_timing", label: "hideWhileTiming", kind: "bool" },
          ],
        },
        {
          id: "format",
          icon: "hash",
          title: "formatSection",
          desc: "pageFormatDesc",
          items: [
            { key: "millis", label: "millis", kind: "bool" },
            { key: "decimal_sep", label: "decimalSep", kind: "segment", options: [[".", "12.34"], [",", "12,34"]] },
            { key: "int_unit", label: "intUnit", kind: "select", options: [["cs", "intUnitCs"], ["s", "intUnitS"], ["ms", "intUnitMs"]], hint: "intUnitHint" },
            { key: "pct_decimals", label: "pctDecimals", kind: "bool" },
          ],
        },
        {
          id: "stackmat",
          icon: "mic",
          title: "stackmat",
          desc: "pageStackmatDesc",
          items: [
            { key: "stackmat_auto", label: "stackmatAuto", kind: "bool", hint: "stackmatAutoHint" },
            { key: "stackmat_device", label: "stackmatDevice", kind: "custom" },
            { key: "stackmat_protocol", label: "stackmatProtocol", kind: "select", options: [["stackmat", "Stackmat (SpeedStacks, QiYi, YJ)"], ["moyu", "MoYu"]] },
            { key: "stackmat_use_header", label: "stackmatHeader", kind: "bool" },
            { key: "stackmat_channel", label: "stackmatChannel", kind: "segment", options: [[0, "1"], [1, "2"]] },
            { key: "stackmat_level", label: "stackmatLevel", kind: "custom" },
          ],
        },
        {
          id: "modes",
          icon: "layers",
          title: "trainer",
          desc: "pageModesDesc",
          items: [{ key: "training_pick", label: "pickOrder", kind: "select", options: [["deck", "pickDeck"], ["random", "pickRandom"], ["real", "pickReal"], ["adaptive", "pickAdaptive"]], hint: "trainerColorsHint" }],
        },
      ],
    },
    {
      title: "setGroupMain",
      pages: [
        {
          id: "scramble",
          icon: "refresh",
          title: "scrambleSection",
          desc: "pageScrambleDesc",
          items: [
            { key: "scramble_click", label: "scrambleClick", kind: "select", options: [["copy", "scrambleClickCopy"], ["next", "scrambleClickNext"], ["none", "scrambleClickNone"]] },
            { key: "scramble_font_family", label: "fontFamily", kind: "font", fonts: MONO_FONTS },
            { key: "scramble_font_max", label: "sizeMax", kind: "range", min: 12, max: 48, step: 1, unit: "px" },
            { key: "scramble_font_min", label: "sizeMin", kind: "range", min: 8, max: 24, step: 1, unit: "px" },
            { key: "scramble_bold", label: "bold", kind: "bool" },
            { key: "scramble_align", label: "alignment", kind: "segment", options: [["left", "alignLeft"], ["center", "alignCenter"], ["right", "alignRight"]] },
          ],
        },
        {
          id: "preview",
          icon: "cube",
          title: "pagePreview",
          desc: "pagePreviewDesc",
          items: [
            { key: "preview_show", label: "previewShow", kind: "bool" },
            { key: "preview_mode", label: "previewMode", kind: "segment", options: [["3d", "3D"], ["2d", "2D"]] },
            { key: "preview_size", label: "sizeLabel", kind: "range", min: 50, max: 200, step: 5, unit: "%" },
            { key: "preview_spin", label: "previewSpin", kind: "bool" },
            { key: "preview_spin_speed", label: "previewSpinSpeed", kind: "range", min: 1, max: 30, step: 1 },
            { key: "preview_arrows", label: "previewArrows", kind: "bool" },
            { key: "preview_arrow_ms", label: "previewArrowMs", kind: "range", min: 0, max: 1000, step: 50, unit: "ms" },
            { key: "preview_arrow_pause", label: "previewArrowPause", kind: "range", min: 0, max: 10, step: 0.5, unit: "seconds" },
            { key: "preview_reset_after_solve", label: "previewReset", kind: "bool" },
            { key: "puzzle_colors.cube", label: "pzCube", kind: "colors", group: "puzzle_colors", colors: cube("cube") },
            { key: "puzzle_colors.skewb", label: "pzSkewb", kind: "colors", group: "puzzle_colors", colors: cube("skewb") },
            { key: "puzzle_colors.pyra", label: "pzPyra", kind: "colors", group: "puzzle_colors", colors: ["F", "L", "R", "D"].map((f) => [`pyra_${f}`, f]) },
            { key: "puzzle_colors.minx", label: "pzMinx", kind: "colors", group: "puzzle_colors", colors: ["U", "F", "R", "L", "BL", "BR", "D", "DR", "DL", "DBR", "DBL", "B"].map((f) => [`minx_${f}`, f]) },
            { key: "puzzle_colors.other", label: "pzOther", kind: "colors", group: "puzzle_colors", colors: [["clock_front", "pzClockFront"], ["clock_back", "pzClockBack"], ["puzzle_body", "pzBody"]] },
          ],
        },
        {
          id: "stats",
          icon: "bars",
          title: "pageStats",
          desc: "pageStatsDesc",
          items: [
            { key: "stats_averages", label: "averages", kind: "list" },
            { key: "show_summary", label: "showSummary", kind: "bool" },
            { key: "list_newest_first", label: "listNewestFirst", kind: "bool" },
            { key: "highlight_pb", label: "highlightPb", kind: "bool" },
            { key: "sessions_filter_event", label: "sessionsFilter", kind: "bool" },
            { key: "chart_show", label: "chartShow", kind: "bool" },
            { key: "chart_metrics", label: "chartMetrics", kind: "kinds" },
            { key: "chart_trend", label: "chartTrendSetting", kind: "bool" },
          ],
        },
        {
          id: "personal",
          icon: "grid",
          title: "space",
          desc: "pageSpaceDesc",
          items: [
            { key: "dashboard_show", label: "dashboardShow", kind: "bool" },
            { key: "dashboard_widgets", label: "dashboardWidgets", kind: "custom" },
            { key: "improvement_ref", label: "improvementRef", kind: "select", options: ["prev_day", "week", "month", "year", "all"].map((r) => [r, `usualRef_${r}`]) },
          ],
        },
        {
          id: "notify",
          icon: "bell",
          title: "pageNotify",
          desc: "pageNotifyDesc",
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
      ],
    },
    {
      title: "setGroupLook",
      pages: [
        {
          id: "theme",
          icon: "palette",
          title: "pageTheme",
          desc: "pageThemeDesc",
          items: [
            { key: "theme", label: "theme", kind: "custom" },
            { key: "look", label: "lookTitle", kind: "custom", hint: "layoutHint" },
            {
              key: "colors.main",
              label: "colorsTitle",
              kind: "colors",
              group: "colors",
              colors: [["accent", "col_accent"], ["text", "col_text"], ["text_muted", "col_text_muted"], ["panel", "col_panel"], ["panel_border", "col_panel_border"], ["selection", "col_selection"], ["pb", "col_pb"]],
            },
          ],
        },
        {
          id: "background",
          icon: "image",
          title: "pageBackground",
          desc: "pageBackgroundDesc",
          items: [
            { key: "colors.bg", label: "col_bg", kind: "colors", group: "colors", colors: [["bg", "col_bg"], ["glow1", "col_glow1"], ["glow2", "col_glow2"]] },
            { key: "bg_gradient", label: "bgGradient", kind: "bool" },
            { key: "bg_glow", label: "bgGlow", kind: "range", min: 0, max: 200, step: 5, unit: "%" },
            { key: "bg_image", label: "bgImage", kind: "custom" },
            { key: "bg_image_opacity", label: "bgImageOpacity", kind: "range", min: 0, max: 100, step: 5, unit: "%" },
            { key: "bg_image_mode", label: "bgImageMode", kind: "select", options: [["cover", "bgCover"], ["contain", "bgContain"], ["stretch", "bgStretch"], ["center", "bgCenter"], ["tile", "bgTile"]] },
            { key: "panel_opacity", label: "panelOpacity", kind: "range", min: 20, max: 100, step: 1, unit: "%" },
            { key: "corner_radius", label: "cornerRadius", kind: "range", min: 0, max: 28, step: 1, unit: "px" },
            { key: "animations", label: "animations", kind: "bool" },
            { key: "animation_speed", label: "animationSpeed", kind: "range", min: 25, max: 300, step: 25, unit: "%" },
          ],
        },
        {
          id: "display",
          icon: "timer",
          title: "pageDisplay",
          desc: "pageDisplayDesc",
          items: [
            { key: "timer_font_family", label: "fontFamily", kind: "font", fonts: TIMER_FONTS },
            { key: "timer_font_weight", label: "fontWeight", kind: "range", min: 300, max: 800, step: 50 },
            { key: "timer_size", label: "sizeLabel", kind: "range", min: 50, max: 150, step: 5, unit: "%" },
            { key: "timer_glow", label: "timerGlow", kind: "bool" },
            {
              key: "colors.timer",
              label: "timerColors",
              kind: "colors",
              group: "colors",
              colors: ["timer_idle", "timer_hold", "timer_ready", "timer_running", "timer_inspect", "timer_inspect_late"].map((k) => [k, `col_${k}`]),
            },
          ],
        },
        {
          id: "scale",
          icon: "zoom",
          title: "pageScale",
          desc: "pageScaleDesc",
          items: [
            { key: "ui_scale", label: "uiScale", kind: "select", options: [50, 60, 75, 90, 100, 110, 125, 150, 175, 200].map((n) => [n, `${n}%`]) },
            { key: "ui_font_family", label: "fontFamily", kind: "font", fonts: UI_FONTS },
            { key: "ui_font_size", label: "uiFontSize", kind: "range", min: 8, max: 14, step: 1, unit: "pt" },
          ],
        },
      ],
    },
    {
      title: "setGroupOther",
      pages: [
        {
          id: "language",
          icon: "globe",
          title: "language",
          desc: "restartForLanguage",
          items: [{ key: "language", label: "language", kind: "segment", options: [["it", "Italiano"], ["en", "English"]] }],
        },
        {
          id: "data",
          icon: "database",
          title: "pageData",
          desc: "pageDataDesc",
          items: [
            { key: "data.backup", label: "backupTitle", kind: "custom", hint: "backupHint" },
            { key: "data.cstimer", label: "cstimerTitle", kind: "custom", hint: "cstimerHint" },
          ],
        },
        {
          id: "about",
          icon: "info",
          title: "pageAbout",
          desc: "pageAboutDesc",
          items: [{ key: "about", label: "pageAbout", kind: "custom" }],
        },
      ],
    },
  ];
  const pages = groups.flatMap((group) => group.pages);

  let current = $state("timer");
  let query = $state("");
  const words = $derived(query.trim().toLowerCase());
  const has = (s: string) => s.toLowerCase().includes(words);
  const matches = (page: Page, item: Item) => has(t(page.title)) || has(t(item.label)) || has(item.key) || (item.hint ? has(t(item.hint)) : false);
  // senza ricerca: la pagina scelta; con la ricerca: tutte le voci trovate, pagina per pagina
  const shown = $derived(words ? pages.map((page) => ({ ...page, items: page.items.filter((item) => matches(page, item)) })).filter((page) => page.items.length) : pages.filter((page) => page.id === current));

  // -- valori ------------------------------------------------------------------------------------

  const kindChoices = $derived(["single", "mo3", ...((settings.stats_averages as number[]) ?? []).map((n) => `ao${n}`)]);
  function toggleIn(key: string, value: string, order: string[] | null = null) {
    const now = ((settings[key] as string[]) ?? []).map(String);
    const next = now.includes(value) ? now.filter((k) => k !== value) : [...now, value];
    onchange(key, order ? order.filter((k) => next.includes(k)) : next);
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

  const optionValue = (options: Option[], chosen: string): Value => options.find(([value]) => String(value) === chosen)?.[0] ?? chosen;
  const colorsOf = (group: string) => (settings[group] as Record<string, string>) ?? {};
  const setColor = (group: string, key: string, value: string) => onchange(group, { ...colorsOf(group), [key]: value });

  /** Sceglie un tema: i suoi colori sostituiscono quelli attuali, come nell'app per PC. */
  function pickTheme(name: string) {
    const theme = THEMES[name];
    app.setSettings([
      ["theme", name],
      ["colors", themeColors(name)],
      ["panel_opacity", theme.panel_opacity],
      ["bg_gradient", theme.gradient],
    ]);
  }

  /** Riporta ai valori predefiniti le voci della pagina (i colori tornano quelli del tema). */
  function resetPage() {
    const page = pages.find((p) => p.id === current);
    if (!page) return;
    const changes: [string, unknown][] = [];
    const defaults = DEFAULTS as Record<string, unknown>;
    for (const item of page.items) {
      if (item.kind === "colors") {
        const base = item.group === "colors" ? themeColors(String(settings.theme)) : (defaults.puzzle_colors as Record<string, string>);
        const now = { ...(changes.find(([key]) => key === item.group)?.[1] as Record<string, string> | undefined ?? colorsOf(item.group)) };
        for (const [key] of item.colors) now[key] = base[key];
        const at = changes.findIndex(([key]) => key === item.group);
        if (at >= 0) changes[at] = [item.group, now];
        else changes.push([item.group, now]);
      } else if (item.key === "theme") {
        changes.push(["theme", defaults.theme], ["colors", themeColors(String(defaults.theme))]);
      } else if (item.key === "bg_image") {
        setBackground("");
      } else if (item.key in defaults && item.key !== "language") {
        changes.push([item.key, defaults[item.key]]);
      }
    }
    app.setSettings(changes);
  }

  // -- Stackmat ----------------------------------------------------------------------------------

  let devices = $state<string[]>([]);
  $effect(() => {
    api.audioDevices().then((list) => (devices = list));
  });
  const deviceOptions = $derived([
    { value: "", label: t("stackmatDefaultDevice") },
    ...devices.map((device) => ({ value: device, label: device })),
    ...(settings.stackmat_device && !devices.includes(String(settings.stackmat_device)) ? [{ value: String(settings.stackmat_device), label: String(settings.stackmat_device) }] : []),
  ]);

  // -- file --------------------------------------------------------------------------------------

  let shell = $state<Dialog>();
  let picker = $state<HTMLInputElement>();
  function importFile() {
    const file = picker?.files?.[0];
    if (!file) return;
    file.text().then((content) => {
      shell?.close();
      app.importCstimer(content);
    });
    picker!.value = "";
  }

  let backupPicker = $state<HTMLInputElement>();
  function restoreFile() {
    const file = backupPicker?.files?.[0];
    if (!file) return;
    file.text().then((content) => {
      shell?.close();
      app.restoreBackup(content);
    });
    backupPicker!.value = "";
  }

  let imagePicker = $state<HTMLInputElement>();
  function setBackground(dataUrl: string) {
    app.setBackground(dataUrl);
  }
  function pickImage() {
    const file = imagePicker?.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => setBackground(String(reader.result));
    reader.readAsDataURL(file);
    imagePicker!.value = "";
  }

  // le due disposizioni in prova (vedi look-b.css): la scelta sta nella memoria locale
  let look = $state(document.documentElement.dataset.look === "b" ? "b" : "a");
  function setLook(value: string) {
    look = value === "b" ? "b" : "a";
    document.documentElement.dataset.look = look;
    try {
      localStorage.setItem("la.look", look);
    } catch {
      // senza memoria locale vale fino alla chiusura
    }
  }

  const WIDGETS: [string, TextKey][] = [
    ["streak", "streakTitle"],
    ["improvement", "usual"],
    ["activity", "activity"],
    ["goal", "goals"],
  ];
</script>

{#snippet control(item: Item)}
  {#if item.kind === "bool"}
    <input class="switch" type="checkbox" aria-label={t(item.label)} checked={Boolean(settings[item.key])} onchange={(e) => onchange(item.key, e.currentTarget.checked)} />
  {:else if item.kind === "select"}
    <Select value={String(settings[item.key])} label={t(item.label)} options={item.options.map(([value, name]) => ({ value: String(value), label: label(name) }))} onchange={(value) => onchange(item.key, optionValue(item.options, value))} />
  {:else if item.kind === "segment"}
    <div class="segment" style:--options={item.options.length}>
      <Segmented small value={String(settings[item.key])} label={t(item.label)} options={item.options.map(([value, name]) => ({ value: String(value), label: label(name) }))} onchange={(value) => onchange(item.key, optionValue(item.options, value))} />
    </div>
  {:else if item.kind === "number"}
    <span class="inline">
      <input type="number" aria-label={t(item.label)} min={item.min} max={item.max} step={item.step} value={settings[item.key]} onchange={(e) => onchange(item.key, Number(e.currentTarget.value))} />
      {#if item.unit}<span class="unit">{label(item.unit)}</span>{/if}
    </span>
  {:else if item.kind === "range"}
    <span class="inline">
      <input type="range" aria-label={t(item.label)} min={item.min} max={item.max} step={item.step} value={Number(settings[item.key])} onchange={(e) => onchange(item.key, Number(e.currentTarget.value))} />
      <span class="value num">{settings[item.key]}{#if item.unit}&thinsp;{label(item.unit)}{/if}</span>
    </span>
  {:else if item.kind === "list"}
    <input type="text" aria-label={t(item.label)} value={((settings[item.key] as number[]) ?? []).join(", ")} onchange={(e) => setList(item.key, e.currentTarget.value)} />
  {:else if item.kind === "kinds"}
    <span class="chips">
      {#each kindChoices as kind (kind)}
        <button class="chip" class:on={((settings[item.key] as string[]) ?? []).includes(kind)} aria-pressed={((settings[item.key] as string[]) ?? []).includes(kind)} onclick={() => toggleIn(item.key, kind, kindChoices)}>{kind === "single" ? t("single") : kind}</button>
      {/each}
    </span>
  {:else if item.kind === "font"}
    {@const now = String(settings[item.key] ?? "")}
    <Select value={now} label={t(item.label)} options={[...new Set([now, ...item.fonts])].filter(Boolean).map((font) => ({ value: font, label: font }))} onchange={(value) => onchange(item.key, value)} />
  {:else if item.kind === "colors"}
    <span class="swatches">
      {#each item.colors as [key, name] (key)}
        <label class="swatch" title={label(name)}>
          <input type="color" aria-label={label(name)} value={colorsOf(item.group)[key] ?? "#888888"} onchange={(e) => setColor(item.group, key, e.currentTarget.value)} />
          <span>{label(name)}</span>
        </label>
      {/each}
    </span>
  {:else if item.key === "look"}
    <div class="segment" style:--options={2}>
      <Segmented small value={look} label={t("lookTitle")} options={[{ value: "a", label: t("lookA") }, { value: "b", label: t("lookB") }]} onchange={setLook} />
    </div>
  {:else if item.key === "stackmat_device"}
    <Select value={String(settings.stackmat_device ?? "")} label={t("stackmatDevice")} options={deviceOptions} onchange={(value) => onchange("stackmat_device", value)} />
  {:else if item.key === "stackmat_level"}
    <span class="level">
      <span class="meter"><i style:transform="scaleX({Math.min(1, app.stackmatLevel)})" class:live={app.stackmatStatus.code === "ok"}></i></span>
      <span class="muted status">{app.t(`audio_${app.stackmatStatus.code}` as TextKey, app.stackmatStatus.detail)}</span>
    </span>
  {:else if item.key === "dashboard_widgets"}
    <span class="chips">
      {#each WIDGETS as [id, name] (id)}
        <button class="chip" class:on={((settings.dashboard_widgets as string[]) ?? []).includes(id)} aria-pressed={((settings.dashboard_widgets as string[]) ?? []).includes(id)} onclick={() => toggleIn("dashboard_widgets", id, WIDGETS.map(([w]) => w))}>{t(name)}</button>
      {/each}
    </span>
  {:else if item.key === "bg_image"}
    <span class="inline">
      {#if app.bgImage}<span class="thumb" style:background-image="url({JSON.stringify(app.bgImage)})"></span>{/if}
      <button onclick={() => imagePicker?.click()}><Icon name="image" size={15} />{t("bgImagePick")}</button>
      {#if app.bgImage}<button class="ghost" onclick={() => setBackground("")}>{t("bgImageRemove")}</button>{/if}
      <input bind:this={imagePicker} type="file" accept="image/png,image/jpeg,image/webp" hidden onchange={pickImage} />
    </span>
  {:else if item.key === "data.backup"}
    <span class="inline">
      <button onclick={() => app.exportBackup()}><Icon name="download" size={15} />{t("backupExport")}</button>
      <button onclick={() => backupPicker?.click()}><Icon name="upload" size={15} />{t("backupRestoreButton")}</button>
      <input bind:this={backupPicker} type="file" accept=".json,application/json" hidden onchange={restoreFile} />
    </span>
  {:else if item.key === "data.cstimer"}
    <span class="inline">
      <button onclick={() => picker?.click()}><Icon name="upload" size={15} />{t("cstimerImport")}</button>
      <input bind:this={picker} type="file" accept=".txt,.json,text/plain,application/json" hidden onchange={importFile} />
    </span>
  {/if}
{/snippet}

<Dialog bind:this={shell} title={t("settings")} icon="settings" width={940} tall flush {onclose}>
  <div class="layout">
    <nav>
      <label class="search">
        <Icon name="search" size={15} />
        <input type="search" placeholder={t("settingsSearch")} aria-label={t("settingsSearch")} bind:value={query} />
      </label>
      <div class="pages">
        {#each groups as group (group.title)}
          <div class="group">{t(group.title)}</div>
          {#each group.pages as page (page.id)}
            <button class="page" class:on={!words && current === page.id} class:dim={words && !shown.some((p) => p.id === page.id)} onclick={() => ((current = page.id), (query = ""))}>
              <Icon name={page.icon} size={16} /><span>{t(page.title)}</span>
            </button>
          {/each}
        {/each}
      </div>
    </nav>

    <div class="content">
      {#each shown as page (page.id)}
        <section>
          <header>
            <h3>{t(page.title)}</h3>
            {#if !words}<p>{t(page.desc)}</p>{/if}
          </header>
          {#each page.items as item (item.key)}
            {#if item.key === "theme"}
              <div class="themes">
                {#each THEME_ORDER as name (name)}
                  {@const colors = themeColors(name)}
                  <button class="theme" class:on={settings.theme === name} aria-pressed={settings.theme === name} onclick={() => pickTheme(name)}>
                    <span class="sample" style:background={colors.bg}>
                      <i style:background={colors.panel} style:border-color={colors.panel_border}></i>
                      <b style:color={colors.text}>12.34</b>
                      <u style:background={colors.accent}></u>
                    </span>
                    <span>{t(`theme_${name}` as TextKey)}</span>
                  </button>
                {/each}
              </div>
            {:else if item.key === "about"}
              <div class="about">
                <img src="/logo.svg" alt="" width="40" height="40" />
                <div>
                  <strong>{app.boot?.name} <span class="muted num">{app.boot?.version}</span></strong>
                  <p>{t("aboutText")}</p>
                  <p>{t("aboutSources")}</p>
                </div>
              </div>
            {:else}
              <div class="row" class:wide={item.kind === "colors" || item.kind === "kinds"}>
                <div class="text">
                  <span>{t(item.label)}</span>
                  {#if item.hint}<small>{t(item.hint)}</small>{/if}
                </div>
                <div class="control">{@render control(item)}</div>
              </div>
            {/if}
          {/each}
        </section>
      {:else}
        <div class="empty"><strong>{t("settingsNoMatch")}</strong><button class="small" onclick={() => (query = "")}>{t("clearSearch")}</button></div>
      {/each}
    </div>
  </div>

  {#snippet footer()}
    {#if !words && !["language", "data", "about"].includes(current)}
      <button class="ghost" onclick={resetPage}>{t("resetPage")}</button>
    {/if}
    <button class="ghost danger" onclick={() => app.resetSettings()}>{t("resetAll")}</button>
    <span class="grow"></span>
    <button onclick={() => shell?.close()}>{t("close")}</button>
  {/snippet}
</Dialog>

<style>
  .layout {
    display: grid;
    grid-template-columns: 232px minmax(0, 1fr);
    flex: 1;
    min-height: 0;
  }

  /* -- navigazione -- */

  nav {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: var(--s-3);
    border-right: 1px solid var(--line);
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    padding: 0 10px;
    border: 1px solid var(--input-line);
    border-radius: var(--radius-control);
    background: var(--input);
    color: var(--faint);
    cursor: text;
  }

  .search:focus-within {
    border-color: color-mix(in srgb, var(--accent) 70%, transparent);
  }

  .search input {
    flex: 1;
    min-width: 0;
    padding: 7px 0;
    border: 0;
    background: transparent;
    outline: none;
  }

  .pages {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-height: 0;
    margin: var(--s-2) calc(var(--s-3) * -1) 0;
    padding: 0 var(--s-3);
    overflow-y: auto;
  }

  .group {
    padding: var(--s-3) 10px var(--s-1);
    color: var(--faint);
    font-size: var(--fs-xs);
    font-weight: 600;
  }

  .page {
    justify-content: flex-start;
    gap: 10px;
    padding: 7px 10px;
    border-color: transparent;
    background: transparent;
    color: var(--muted);
    transition: none;
  }

  .page span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .page:hover:not(:disabled) {
    background: var(--hover);
    color: var(--text);
  }

  .page.on,
  .page.on:hover:not(:disabled) {
    background: var(--selection);
    color: var(--text);
    font-weight: 600;
  }

  .page.dim {
    opacity: 0.4;
  }

  .page:active:not(:disabled) {
    transform: none;
  }

  /* -- pagina -- */

  .content {
    min-height: 0;
    padding: var(--s-5) var(--s-6) var(--s-6);
    overflow-y: auto;
  }

  section + section {
    margin-top: var(--s-6);
    padding-top: var(--s-5);
    border-top: 1px solid var(--line);
  }

  section header {
    margin-bottom: var(--s-3);
  }

  h3 {
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  header p {
    margin-top: 2px;
    color: var(--muted);
    font-size: var(--fs-md);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-5);
    min-height: 46px;
    padding: 6px 0;
  }

  .row + .row {
    border-top: 1px solid color-mix(in srgb, var(--line) 55%, transparent);
  }

  .row.wide {
    align-items: flex-start;
    padding-top: 12px;
  }

  .row.wide .text {
    flex: 0 1 150px;
    padding-top: 6px;
  }

  .row.wide .control {
    flex: 1 1 auto;
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1 1 240px;
  }

  .text small {
    max-width: 46ch;
    color: var(--muted);
    font-size: var(--fs-sm);
    line-height: 1.35;
  }

  .control {
    display: flex;
    justify-content: flex-end;
    min-width: 0;
    flex: 0 1 auto;
  }

  .control :global(.select) {
    max-width: 280px;
  }

  .segment {
    width: calc(var(--options) * 92px);
    max-width: 280px;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: var(--s-2);
  }

  .unit,
  .value {
    color: var(--muted);
    font-size: var(--fs-md);
  }

  .value {
    min-width: 52px;
    text-align: right;
  }

  input[type="number"] {
    width: 84px;
  }

  input[type="text"] {
    width: 240px;
  }

  input[type="range"] {
    width: 180px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    max-width: 400px;
  }

  .chip {
    padding: 4px 11px;
    border-radius: 999px;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .chip.on {
    color: var(--accent-ink);
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--s-3) var(--s-2);
    max-width: 460px;
  }

  .swatch {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 58px;
    color: var(--muted);
    font-size: var(--fs-xs);
    text-align: center;
    line-height: 1.2;
    cursor: pointer;
  }

  input[type="color"] {
    appearance: none;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: none;
    cursor: pointer;
    overflow: hidden;
  }

  input[type="color"]::-webkit-color-swatch-wrapper {
    padding: 0;
  }

  input[type="color"]::-webkit-color-swatch {
    border: 0;
  }

  .level {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
  }

  .meter {
    width: 240px;
    height: 6px;
    border-radius: 3px;
    background: var(--hover);
    overflow: hidden;
  }

  .meter i {
    display: block;
    height: 100%;
    background: var(--muted);
    transform-origin: left;
  }

  .meter i.live {
    background: var(--ok);
  }

  .status {
    max-width: 320px;
    font-size: var(--fs-sm);
    text-align: right;
  }

  .thumb {
    width: 54px;
    height: 34px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-small);
    background: center / cover no-repeat;
  }

  /* -- temi -- */

  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(118px, 1fr));
    gap: var(--s-3);
    margin-bottom: var(--s-3);
  }

  .theme {
    flex-direction: column;
    align-items: stretch;
    gap: var(--s-2);
    padding: 6px 6px 8px;
    border-color: transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  .themes .theme.on,
  .themes .theme.on:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--hover);
    color: var(--text);
    font-weight: 600;
  }

  .sample {
    position: relative;
    display: block;
    height: 66px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-small);
    overflow: hidden;
  }

  .sample i {
    position: absolute;
    inset: 8px auto 8px 8px;
    width: 26%;
    border: 1px solid;
    border-radius: 4px;
  }

  .sample b {
    position: absolute;
    left: 44%;
    top: 20px;
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 600;
  }

  .sample u {
    position: absolute;
    left: 44%;
    bottom: 10px;
    width: 30px;
    height: 6px;
    border-radius: 3px;
  }

  /* -- informazioni -- */

  .about {
    display: flex;
    gap: var(--s-4);
    padding-top: var(--s-2);
  }

  .about div {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .about strong {
    font-size: var(--fs-lg);
  }

  .about p {
    max-width: 60ch;
    color: var(--muted);
    font-size: var(--fs-md);
  }

  .grow {
    flex: 1;
  }
</style>
