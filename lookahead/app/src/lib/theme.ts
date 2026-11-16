// L'aspetto scelto nelle impostazioni diventa variabili CSS sulla radice del documento:
// colori del tema (gli stessi nomi dell'app Python), raggio degli angoli, opacità dei pannelli,
// caratteri, velocità delle animazioni. Le regole di come si usano stanno in app.css e in
// lookahead/DESIGN.md; qui non c'è nessuna scelta grafica, solo la traduzione dei valori.
import schema from "../../../crates/la-core/assets/settings.json";
import type { Settings } from "./api";

type Colors = Record<string, string>;

/** I temi dell'app (stessa fonte del core): colori più `gradient` e `panel_opacity`. */
export const THEMES = schema.themes as unknown as Record<string, Record<string, string | number | boolean>>;
/** I valori predefiniti di ogni impostazione (per "Ripristina questa pagina"). */
export const DEFAULTS = schema.defaults as unknown as Settings;
export const THEME_ORDER = ["dark", "graphite", "midnight", "light", "cstimer"].filter((name) => name in THEMES);

/** I soli colori di un tema (senza etichetta e opzioni). */
export function themeColors(name: string): Colors {
  const theme = THEMES[name] ?? THEMES.dark;
  return Object.fromEntries(Object.entries(theme).filter(([, value]) => typeof value === "string" && String(value).startsWith("#"))) as Colors;
}

function rgb(hex: string): [number, number, number] {
  const text = hex.replace("#", "");
  const full = text.length === 3 ? [...text].map((c) => c + c).join("") : text.padEnd(6, "0");
  return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16) || 0) as [number, number, number];
}

/** Luminanza percepita, da 0 (nero) a 1 (bianco). */
export function luminance(hex: string): number {
  const [r, g, b] = rgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

const num = (value: unknown, fallback: number) => (typeof value === "number" && Number.isFinite(value) ? value : fallback);
const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** Scrive le variabili dell'aspetto. `image` è l'immagine di sfondo (data URL) o vuota. */
export function applyLook(settings: Settings, image = "") {
  const root = document.documentElement;
  const set = (name: string, value: string) => root.style.setProperty(name, value);
  const colors = { ...themeColors(String(settings.theme ?? "dark")), ...((settings.colors as Colors) ?? {}) };
  const light = luminance(colors.bg) > 0.4;

  root.dataset.scheme = light ? "light" : "dark";
  // lo sfondo si ricorda: al prossimo avvio la pagina nasce già di questo colore (app.html).
  // Quello provvisorio messo lì si toglie: uno sfondo su <html> coprirebbe fotografia e aloni.
  root.style.background = "";
  try {
    localStorage.setItem("la.bg", colors.bg);
  } catch {
    // senza memoria locale si parte dal colore predefinito
  }
  for (const [key, value] of Object.entries(colors)) set(`--c-${key.replaceAll("_", "-")}`, value);
  // il testo sopra l'accento: scuro se l'accento è chiaro (tema Grafite), chiaro altrimenti
  const lightAccent = luminance(colors.accent) > 0.45;
  root.dataset.accent = lightAccent ? "light" : "dark";
  set("--accent-ink", lightAccent ? "#0c0d10" : "#ffffff");
  set("--danger", light ? "#d9364a" : "#ff5d6c");
  set("--ok", light ? "#12a150" : "#3ddc97");

  // pannelli: pieni senza sfondo, traslucidi (e sfocati) sopra bagliori o fotografie
  const rich = Boolean(image) || settings.bg_gradient !== false;
  const opacity = clamp(num(settings.panel_opacity, 62), 20, 100);
  set("--panel-alpha", rich ? `${opacity}%` : "100%");
  set("--panel-blur", image ? "18px" : "0px");
  set("--glow", settings.bg_gradient === false ? "0" : String(clamp(num(settings.bg_glow, 100), 0, 200) / 100));
  set("--bg-image", image ? `url("${image}")` : "none");
  set("--bg-image-opacity", String(clamp(num(settings.bg_image_opacity, 35), 0, 100) / 100));
  root.dataset.bgMode = String(settings.bg_image_mode ?? "cover");

  const radius = clamp(num(settings.corner_radius, 16), 0, 28);
  set("--radius", `${radius}px`);
  set("--radius-control", `${clamp(Math.round(radius * 0.6), 0, 10)}px`);
  set("--radius-small", `${clamp(Math.round(radius * 0.4), 0, 6)}px`);

  // caratteri: i punti dell'app Python (10 pt = 14 px a schermo)
  const family = (name: unknown, rest: string) => (name ? `"${String(name).replaceAll('"', "")}", ${rest}` : rest);
  set("--font", family(settings.ui_font_family, '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif'));
  set("--font-size", `${(clamp(num(settings.ui_font_size, 10), 7, 16) * 1.4).toFixed(1)}px`);
  set("--font-timer", family(settings.timer_font_family, '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif'));
  set("--timer-weight", String(clamp(num(settings.timer_font_weight, 600), 100, 900)));
  set("--timer-scale", String(clamp(num(settings.timer_size, 100), 40, 200) / 100));
  root.dataset.timerGlow = settings.timer_glow === false ? "off" : "on";
  set("--font-scramble", family(settings.scramble_font_family, '"Cascadia Mono", Consolas, ui-monospace, monospace'));
  set("--scramble-max", `${clamp(num(settings.scramble_font_max, 26), 10, 60)}px`);
  set("--scramble-min", `${clamp(num(settings.scramble_font_min, 12), 8, 40)}px`);
  set("--scramble-weight", settings.scramble_bold ? "700" : "500");
  set("--scramble-align", ["left", "center", "right"].includes(String(settings.scramble_align)) ? String(settings.scramble_align) : "center");
  set("--preview-scale", String(clamp(num(settings.preview_size, 100), 40, 200) / 100));

  // animazioni: spente del tutto, oppure più lente o più veloci (100 = normale)
  const speed = clamp(num(settings.animation_speed, 100), 25, 400);
  root.dataset.motion = settings.animations === false ? "off" : "on";
  set("--motion", String(100 / speed));
}

/** Ingrandimento dell'interfaccia (`ui_scale`, in percento): lo zoom della WebView. */
export async function applyScale(settings: Settings) {
  const factor = clamp(num(settings.ui_scale, 100), 50, 200) / 100;
  try {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    await getCurrentWebview().setZoom(factor);
  } catch {
    // fuori da Tauri (anteprime nel browser) lo zoom resta quello della pagina
  }
}

/** Una durata in millisecondi con la velocità scelta; zero se le animazioni sono spente. */
export function motionMs(base: number): number {
  const root = document.documentElement;
  if (root.dataset.motion === "off" || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return 0;
  return base * (Number(root.style.getPropertyValue("--motion")) || 1);
}
