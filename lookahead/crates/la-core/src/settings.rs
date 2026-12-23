//! Impostazioni: valori predefiniti, lettura tollerante e pulizia dei valori.
//!
//! I valori predefiniti, le scelte ammesse e le sezioni stanno in `assets/settings.json`,
//! generato dall'app Python (`tools/dati_oro/impostazioni.py`): le chiavi sono le stesse, così
//! le impostazioni dell'app vecchia si importano senza traduzione. Un valore del tipo sbagliato
//! non ferma nulla: si ignora e resta quello predefinito.
//!
//! Diverso dall'app Python, apposta: l'Algorithm trainer parte con il giallo sopra e il verde
//! davanti (`docs/STATO.md`, bug dell'app Python), anche per chi arriva da un file vecchio che non aveva ancora
//! scelto l'orientamento.

use std::collections::BTreeMap;
use std::sync::{LazyLock, OnceLock};

use la_puzzles::orientation::fronts;
use serde_json::{Map, Value};

use crate::model::Lang;
use crate::timer::{Method, TimerConfig, UpdateMode};

struct Schema {
    defaults: Map<String, Value>,
    choices: BTreeMap<String, Vec<String>>,
    sections: BTreeMap<String, Vec<String>>,
    migration_reset: Vec<String>,
    window_state_keys: Vec<String>,
    restart_keys: Vec<String>,
    average_min: i64,
    average_max: i64,
    pb_rank_limit: f64,
    settings_version: i64,
    defaults_version: i64,
    themes: Map<String, Value>,
}

/// Impostazioni della nuova app che l'app Python non ha, con il valore predefinito:
/// `large_view_fullscreen` = grafico grande e Profilo si aprono a schermo intero;
/// `left_column_width` / `right_column_width` = larghezze delle colonne laterali scelte
/// trascinando lo spazio tra le colonne (0 = automatiche). Le larghezze sono stato della
/// finestra (`NATIVE_WINDOW_STATE`): nessuna pagina delle impostazioni, "Ripristina tutto" non le
/// tocca. `sidebar_width` / `detail_width` dell'app Python restano solo per lei.
/// `dashboard_position` = dove sta "Il tuo spazio" nella colonna destra: subito sotto la solve
/// (`solve`) o in fondo alla finestra (`bottom`).
pub static NATIVE_DEFAULTS: LazyLock<Vec<(&str, Value)>> = LazyLock::new(|| {
    vec![
        ("large_view_fullscreen", Value::Bool(false)),
        ("left_column_width", Value::from(0)),
        ("right_column_width", Value::from(0)),
        ("dashboard_position", Value::from("solve")),
        // le medie sotto il tempo (pillole in basso): ao5 e ao12, se ne aggiungono o tolgono
        ("timer_averages", serde_json::json!(["ao5", "ao12"])),
        // la media di oggi e quella del periodo dentro "rispetto al solito" (Il tuo spazio)
        ("dashboard_day_mean", Value::Bool(false)),
        ("dashboard_period_mean", Value::Bool(false)),
        // impedisce di fare solve sul telefono in una sessione del PC e viceversa (sincronizzata)
        ("separate_mobile_sessions", Value::Bool(false)),
        // mostra il tempo senza penalità più piccolo a destra del tempo (come csTimer)
        ("timer_show_raw", Value::Bool(false)),
        // BPA e WPA sopra le pillole in basso: "off" (spento), "pb" (solo zona PB), "always" (sempre)
        ("timer_bpa_wpa", Value::from("always")),
        // di quali medie mostrare il tempo necessario per il record sopra le pillole (quando
        // raggiungibile); il singolo no: si toglie anche dai valori già salvati
        ("timer_bpa_records", serde_json::json!(["mo3", "ao5", "ao12", "ao25", "ao50", "ao100"])),
        // le scorciatoie da tastiera della nativa: azione → fino a due combinazioni
        ("shortcuts", shortcut_defaults()),
    ]
});

/// Le scorciatoie da tastiera della nativa con le combinazioni predefinite (come csTimer dove
/// csTimer ne ha una). Ogni azione ha qui la sua chiave anche senza combinazioni: le chiavi che
/// non sono qui si perdono alla lettura. Le combinazioni si scrivono "Ctrl+Alt+Shift+Tasto" (i
/// nomi dei tasti in `native/src/scorciatoie.rs`).
pub const SHORTCUTS: &[(&str, &[&str])] = &[
    // l'ultima solve, o quella scelta nella lista
    ("pen_ok", &["Ctrl+1"]),
    ("pen_plus2", &["Ctrl+2"]),
    ("pen_dnf", &["Ctrl+3"]),
    ("delete", &["Alt+Z", "Delete"]),
    ("show_solve", &["Enter"]),
    ("comment", &["Ctrl+K"]),
    ("dnf_no_time", &["Ctrl+Shift+D"]),
    // scramble
    ("scramble_prev", &["Alt+Left"]),
    ("scramble_next", &["Alt+Right"]),
    ("scramble_copy", &["Ctrl+C"]),
    ("scramble_type", &["Ctrl+E"]),
    // sessioni ed eventi
    ("session_prev", &["Alt+Up"]),
    ("session_next", &["Alt+Down"]),
    ("session_new", &["Ctrl+N"]),
    ("event_menu", &["Alt+E"]),
    ("event.333", &["Alt+3"]),
    ("event.222", &["Alt+2"]),
    ("event.444", &["Alt+4"]),
    ("event.555", &["Alt+5"]),
    ("event.666", &["Alt+6"]),
    ("event.777", &["Alt+7"]),
    ("event.333bf", &[]),
    ("event.333fm", &[]),
    ("event.333oh", &["Alt+O"]),
    ("event.clock", &["Alt+C"]),
    ("event.minx", &["Alt+M"]),
    ("event.pyram", &["Alt+P"]),
    ("event.skewb", &["Alt+S"]),
    ("event.sq1", &["Alt+I"]),
    ("event.444bf", &[]),
    ("event.555bf", &[]),
    ("event.fto", &[]),
    ("event.333corners", &[]),
    ("event.333edges", &[]),
    ("event.333lsls", &[]),
    ("event.222nobar", &[]),
    // medie attuali (la finestra della media)
    ("avg_ao5", &["5"]),
    ("avg_ao12", &["2"]),
    ("avg_ao100", &["0"]),
    ("avg_mo3", &["3"]),
    // finestre e viste
    ("chart", &["Ctrl+G"]),
    ("profile", &["Ctrl+P"]),
    ("stats", &["Ctrl+S"]),
    ("settings", &["Ctrl+,"]),
    ("trainer", &["Ctrl+T"]),
    ("search", &["Ctrl+F"]),
    ("input_method", &["Ctrl+I"]),
    ("fullscreen", &["F11"]),
    ("focus", &["F"]),
    ("undo", &["Ctrl+Z"]),
    ("redo", &["Ctrl+Y"]),
    ("help", &["?", "F1"]),
];

/// Quante combinazioni può avere un'azione.
pub const SHORTCUT_MAX: usize = 2;

fn shortcut_defaults() -> Value {
    Value::Object(SHORTCUTS.iter().map(|(id, keys)| ((*id).to_owned(), Value::from(keys.iter().map(|k| Value::from(*k)).collect::<Vec<_>>()))).collect())
}

/// Le scorciatoie valide: solo le azioni conosciute (le altre restano predefinite), per ognuna
/// al massimo [`SHORTCUT_MAX`] testi non vuoti e diversi; `None` se non è un oggetto.
fn clean_shortcuts(value: &Value) -> Option<Value> {
    let given = value.as_object()?;
    let mut out = shortcut_defaults();
    let map = out.as_object_mut().expect("oggetto");
    for (id, keys) in given {
        let (Some(slot), Some(list)) = (map.get_mut(id), keys.as_array()) else { continue };
        let mut clean: Vec<Value> = Vec::new();
        for k in list.iter().filter_map(Value::as_str).map(str::trim).filter(|k| !k.is_empty()) {
            if clean.len() < SHORTCUT_MAX && !clean.iter().any(|c| c == k) {
                clean.push(Value::from(k));
            }
        }
        *slot = Value::from(clean);
    }
    Some(out)
}

/// Le chiavi di `NATIVE_DEFAULTS` che sono stato della finestra.
pub const NATIVE_WINDOW_STATE: &[&str] = &["left_column_width", "right_column_width"];

/// Le scelte ammesse delle chiavi di `NATIVE_DEFAULTS` che sono testi a scelta.
const NATIVE_CHOICES: &[(&str, &[&str])] = &[
    ("dashboard_position", &["solve", "bottom"]),
    ("timer_bpa_wpa", &["off", "pb", "always"]),
];

/// La sezione di una chiave di `NATIVE_DEFAULTS`: quella della chiave dell'app Python accanto a
/// cui sta (per "Ripristina questa pagina").
fn native_section_of(key: &str) -> &'static str {
    match key {
        "dashboard_position" | "dashboard_day_mean" | "dashboard_period_mean" => "dashboard_show",
        "timer_show_raw" => "timer_size",
        _ => "large_view_mode",
    }
}

/// Colori predefiniti dei puzzle aggiunti nella nuova app (uniti a `puzzle_colors` nello schema).
pub const NATIVE_PUZZLE_COLORS: &[(&str, &str)] = &[
    ("fto_U", "#ffffff"),
    ("fto_F", "#1ab24b"),
    ("fto_R", "#e3262f"),
    ("fto_L", "#8a1aff"),
    ("fto_D", "#ffd500"),
    ("fto_B", "#1f5fd6"),
    ("fto_BR", "#9a9a9a"),
    ("fto_BL", "#ff8a00"),
    // Square-1 con le facce del suo modello: come TNoodle, i colori del cubo girato con x2 y
    ("sq1_U", "#ffd500"),
    ("sq1_R", "#1ab24b"),
    ("sq1_F", "#e3262f"),
    ("sq1_D", "#ffffff"),
    ("sq1_L", "#1f5fd6"),
    ("sq1_B", "#ff8a00"),
];

fn schema() -> &'static Schema {
    static SCHEMA: OnceLock<Schema> = OnceLock::new();
    SCHEMA.get_or_init(|| {
        let doc: Value = serde_json::from_str(include_str!("../assets/settings.json")).expect("assets/settings.json valido");
        let strings = |v: &Value| -> Vec<String> { v.as_array().expect("lista").iter().map(|x| x.as_str().expect("testo").to_owned()).collect() };
        let lists = |v: &Value| -> BTreeMap<String, Vec<String>> { v.as_object().expect("oggetto").iter().map(|(k, v)| (k.clone(), strings(v))).collect() };
        let mut defaults = doc["defaults"].as_object().expect("defaults").clone();
        if let Some(colors) = defaults.get_mut("puzzle_colors").and_then(Value::as_object_mut) {
            for &(k, v) in NATIVE_PUZZLE_COLORS {
                colors.insert(k.to_owned(), Value::from(v));
            }
        }
        let mut sections = lists(&doc["sections"]);
        let mut window_state_keys = strings(&doc["window_state_keys"]);
        let mut choices = lists(&doc["choices"]);
        // chiavi che l'app Python non ha: si aggiungono qui, dopo lo schema esportato da Python
        for (key, value) in NATIVE_DEFAULTS.iter() {
            defaults.insert((*key).to_owned(), value.clone());
            if NATIVE_WINDOW_STATE.contains(key) {
                window_state_keys.push((*key).to_owned());
            } else if let Some(keys) = sections.values_mut().find(|keys| keys.iter().any(|k| k == native_section_of(key))) {
                keys.push((*key).to_owned());
            }
        }
        for (key, allowed) in NATIVE_CHOICES {
            choices.insert((*key).to_owned(), allowed.iter().map(|a| (*a).to_owned()).collect());
        }
        Schema {
            defaults,
            choices,
            sections,
            migration_reset: strings(&doc["migration_reset"]),
            window_state_keys,
            restart_keys: strings(&doc["restart_keys"]),
            average_min: doc["average_range"][0].as_i64().expect("minimo"),
            average_max: doc["average_range"][1].as_i64().expect("massimo"),
            pb_rank_limit: doc["pb_rank_limit"].as_f64().expect("limite"),
            settings_version: doc["versions"]["settings_version"].as_i64().expect("versione"),
            defaults_version: doc["versions"]["defaults_version"].as_i64().expect("versione"),
            themes: doc["themes"].as_object().expect("temi").clone(),
        }
    })
}

/// "Vero" come lo intende Python per un valore JSON.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Un numero JSON come intero, troncato verso lo zero.
fn int_of(v: &Value) -> Option<i64> {
    let n = v.as_number()?;
    n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64))
}

/// Numero di versione salvato; 1 se manca o non è un numero.
fn version(data: &Map<String, Value>, key: &str) -> i64 {
    data.get(key).and_then(int_of).unwrap_or(1)
}

fn is_float(v: &Value) -> bool {
    v.as_number().is_some_and(|n| n.is_f64())
}

/// `value` ha il tipo del valore predefinito? Le liste anche negli elementi (se la predefinita
/// ne ha), i numeri mai booleani.
fn same_type(value: &Value, default: &Value) -> bool {
    match default {
        Value::Bool(_) => true, // si converte con "vero" di Python
        Value::Number(_) => value.is_number(),
        Value::Array(items) => {
            let Some(list) = value.as_array() else { return false };
            // interi e numeri con la virgola sono tipi diversi, come in Python
            let kind = |v: &Value| match v {
                Value::Number(_) if is_float(v) => 1,
                Value::Number(_) => 2,
                Value::String(_) => 3,
                Value::Bool(_) => 4,
                Value::Null => 5,
                Value::Array(_) => 6,
                Value::Object(_) => 7,
            };
            items.is_empty() || list.iter().all(|x| items.iter().any(|d| kind(d) == kind(x)))
        }
        Value::String(_) => value.is_string(),
        Value::Object(_) => value.is_object(),
        Value::Null => value.is_null(),
    }
}

/// Lista di medie (aoN) valida, senza doppioni e in ordine; `None` se non è una lista.
pub fn clean_averages(value: &Value) -> Option<Vec<i64>> {
    let s = schema();
    let mut out: Vec<i64> = value.as_array()?.iter().filter_map(int_of).filter(|n| (s.average_min..=s.average_max).contains(n)).collect();
    out.sort_unstable();
    out.dedup();
    Some(out)
}

/// Tipi di record validi ("single", "moN", "aoN"), senza doppioni, nell'ordine della tabella;
/// `None` se non è una lista.
pub fn clean_kinds(value: &Value) -> Option<Vec<String>> {
    let s = schema();
    let mut out: Vec<(bool, bool, i64, String)> = Vec::new();
    for k in value.as_array()?.iter().filter_map(Value::as_str) {
        if out.iter().any(|x| x.3 == k) {
            continue;
        }
        if k == "single" {
            out.push((false, false, 0, k.to_owned()));
        } else if let Some((prefix, digits)) = k.split_at_checked(2) {
            let n = digits.parse::<i64>().ok().filter(|_| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
            if matches!(prefix, "ao" | "mo") && n.is_some_and(|n| (s.average_min..=s.average_max).contains(&n)) {
                out.push((true, prefix != "mo", n.unwrap_or(0), k.to_owned()));
            }
        }
    }
    out.sort();
    Some(out.into_iter().map(|x| x.3).collect())
}

/// Le impostazioni: ogni chiave ha sempre un valore del tipo giusto.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    values: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { values: schema().defaults.clone() }
    }
}

impl Settings {
    /// Dalle impostazioni salvate dall'app Python (`settings.json`) o da un backup: migrazioni
    /// delle versioni vecchie comprese. Quello che non si legge resta predefinito.
    pub fn from_legacy(data: &Value) -> Settings {
        let s = schema();
        let mut settings = Settings::default();
        let Some(object) = data.as_object() else { return settings };
        let mut data = object.clone();
        if data.get("input_method").and_then(Value::as_str) == Some("stackmat") {
            // barra e Stackmat sono un solo metodo, "Timer", che rileva lo Stackmat da solo
            data.insert("input_method".to_owned(), "space".into());
            data.insert("stackmat_auto".to_owned(), true.into());
        }
        let python_default_orientation = version(&data, "training_orientation_version") == 3
            && data.get("training_top").and_then(Value::as_str) == Some("white")
            && data.get("training_front").and_then(Value::as_str).is_none_or(|f| f == "green");
        if version(&data, "training_orientation_version") < 3 || python_default_orientation {
            // l'orientamento non era ancora stato scelto, oppure era rimasto al vecchio
            // predefinito dell'app Python (bianco sopra, verde davanti): vale quello di adesso
            // (giallo sopra, verde davanti)
            data.remove("training_top");
            data.remove("training_front");
            data.insert("training_orientation_version".to_owned(), 3.into());
        }
        if !data.contains_key("notify_kinds") && ["single", "ao5", "ao12"].iter().any(|k| data.contains_key(&format!("notify_{k}"))) {
            // prima c'erano solo tre caselle: singolo, ao5, ao12
            let kinds: Vec<Value> =
                ["single", "ao5", "ao12"].iter().filter(|k| data.get(&format!("notify_{k}")).is_none_or(truthy)).map(|k| Value::from(*k)).collect();
            data.insert("notify_kinds".to_owned(), kinds.into());
        }
        if version(&data, "defaults_version") < 2 && data.get("scramble_click").is_none_or(|v| v == "none") {
            data.insert("scramble_click".to_owned(), "copy".into());
        }
        data.insert("defaults_version".to_owned(), s.defaults_version.into());
        if version(&data, "settings_version") < s.settings_version {
            // nuovo aspetto grafico: i vecchi valori estetici si lasciano
            for k in &s.migration_reset {
                data.remove(k);
            }
        }
        settings.update_from(&data);
        settings.values.insert("settings_version".to_owned(), s.settings_version.into());
        settings
    }

    /// Dalle righe del database della nuova app (chiave → valore): nessuna migrazione.
    pub fn from_saved(saved: &BTreeMap<String, Value>) -> Settings {
        let mut settings = Settings::default();
        settings.update_from(&saved.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        settings
    }

    /// Applica i valori validi di `data`; restituisce le chiavi cambiate.
    pub fn update_from(&mut self, data: &Map<String, Value>) -> Vec<String> {
        let s = schema();
        let mut changed = Vec::new();
        for (k, v) in data {
            let Some(default) = s.defaults.get(k) else { continue };
            if default.is_string() && !v.is_string() {
                continue;
            }
            if s.choices.get(k).is_some_and(|allowed| !v.as_str().is_some_and(|text| allowed.iter().any(|a| a == text))) {
                continue;
            }
            let new = match k.as_str() {
                "pb_rank_max" => match v.as_f64().filter(|_| v.is_number()) {
                    Some(n) => Value::from(n.clamp(1.0, s.pb_rank_limit).trunc() as i64),
                    None => continue,
                },
                "timer_update" if v == "inspection" => Value::from("solve"), // prima mostrava "In corso"
                "stats_averages" => match clean_averages(v) {
                    Some(list) => Value::from(list),
                    None => continue,
                },
                "notify_kinds" | "notify_rank_kinds" | "timer_averages" => match clean_kinds(v) {
                    Some(list) => Value::from(list),
                    None => continue,
                },
                // il singolo si poteva scegliere: chi l'ha salvato non lo vede più
                "timer_bpa_records" => match clean_kinds(v) {
                    Some(list) => list.into_iter().filter(|k| k != "single").collect(),
                    None => continue,
                },
                "shortcuts" => match clean_shortcuts(v) {
                    Some(map) => map,
                    None => continue,
                },
                _ => match default {
                    Value::Object(base) => {
                        let mut merged = base.clone();
                        if let Some(given) = v.as_object() {
                            for (kk, vv) in given {
                                if merged.get(kk).is_some_and(|d| same_type(vv, d)) {
                                    merged.insert(kk.clone(), vv.clone());
                                }
                            }
                        }
                        Value::Object(merged)
                    }
                    Value::Bool(_) => Value::Bool(truthy(v)),
                    _ if !same_type(v, default) => continue,
                    _ => v.clone(),
                },
            };
            if self.values.get(k) != Some(&new) {
                self.values.insert(k.clone(), new);
                changed.push(k.clone());
            }
        }
        let allowed = fronts(self.str("training_top"));
        if !allowed.contains(&self.str("training_front")) {
            self.values.insert("training_front".to_owned(), allowed[0].into());
            changed.push("training_front".to_owned());
        }
        changed
    }

    /// Cambia un'impostazione; `true` se il valore era valido ed è cambiato qualcosa.
    pub fn set(&mut self, key: &str, value: Value) -> bool {
        !self.update_from(&Map::from_iter([(key.to_owned(), value)])).is_empty()
    }

    /// Riporta ai valori predefiniti una sezione, o tutto (`None`) tranne lingua, scala e stato
    /// della finestra. Restituisce le chiavi cambiate.
    pub fn reset(&mut self, section: Option<&str>) -> Vec<String> {
        let s = schema();
        let keys: Vec<&String> = match section {
            Some(name) => s.sections.get(name).map(|keys| keys.iter().collect()).unwrap_or_default(),
            None => s.defaults.keys().filter(|k| !s.window_state_keys.contains(k) && !s.restart_keys.contains(k)).collect(),
        };
        let mut changed = Vec::new();
        for k in keys {
            if let Some(color) = k.strip_prefix("colors.") {
                // un solo colore: torna quello del tema attuale
                let theme = s.themes.get(self.str("theme")).and_then(|t| t.get(color)).cloned();
                if let (Some(value), Some(Value::Object(colors))) = (theme, self.values.get_mut("colors")) {
                    if colors.get(color) != Some(&value) {
                        colors.insert(color.to_owned(), value);
                        changed.push("colors".to_owned());
                    }
                }
            } else if let Some(default) = s.defaults.get(k) {
                if self.values.get(k) != Some(default) {
                    self.values.insert(k.clone(), default.clone());
                    changed.push(k.clone());
                }
            }
        }
        changed.sort();
        changed.dedup();
        changed
    }

    /// Tutti i valori, per l'interfaccia e per salvarli.
    pub fn values(&self) -> &Map<String, Value> {
        &self.values
    }

    pub fn get(&self, key: &str) -> &Value {
        self.values.get(key).unwrap_or(&Value::Null)
    }

    /// Il valore predefinito di una chiave.
    pub fn default_of(key: &str) -> Option<&'static Value> {
        schema().defaults.get(key)
    }

    /// Le chiavi che valgono solo per questo dispositivo: non si sincronizzano.
    pub fn is_device_key(key: &str) -> bool {
        matches!(
            key,
            "ui_scale"
                | "stackmat_device"
                | "stackmat_channel"
                | "bg_image"
                | "window_geometry"
                | "sidebar_width"
                | "detail_width"
                | "left_column_width"
                | "right_column_width"
                | "focus_mode"
                | "onboarding_done"
                | "settings_version"
                | "defaults_version"
                | "training_orientation_version"
        )
    }

    pub fn bool(&self, key: &str) -> bool {
        self.get(key).as_bool().unwrap_or(false)
    }

    pub fn str(&self, key: &str) -> &str {
        self.get(key).as_str().unwrap_or("")
    }

    pub fn f64(&self, key: &str) -> f64 {
        self.get(key).as_f64().unwrap_or(0.0)
    }

    pub fn int(&self, key: &str) -> i64 {
        int_of(self.get(key)).unwrap_or(0)
    }

    /// Le medie aoN della tabella delle statistiche.
    pub fn averages(&self) -> Vec<usize> {
        clean_averages(self.get("stats_averages")).unwrap_or_default().into_iter().map(|n| n as usize).collect()
    }

    pub fn lang(&self) -> Lang {
        if self.str("language") == "it" { Lang::It } else { Lang::En }
    }

    /// Le impostazioni del timer; `stackmat` dice se in questo momento arriva il segnale di uno
    /// Stackmat (il metodo "Timer" passa allo Stackmat da solo).
    pub fn timer_config(&self, stackmat: bool) -> TimerConfig {
        let method = match self.str("input_method") {
            "manual" => Method::Manual,
            _ if stackmat && self.bool("stackmat_auto") => Method::Stackmat,
            _ => Method::Space,
        };
        TimerConfig {
            method,
            hold_time: self.f64("hold_time"),
            stop_any_key: self.str("stop_key") == "any",
            update_mode: UpdateMode::from_name(self.str("timer_update")),
            millis: self.bool("millis"),
            inspection: self.bool("inspection"),
            sep: self.str("decimal_sep").to_owned(),
        }
    }

    /// I colori di un tema dell'app Python (per l'import e come base dei temi nuovi).
    pub fn theme(name: &str) -> Option<&'static Map<String, Value>> {
        schema().themes.get(name).and_then(Value::as_object)
    }

    /// I nomi delle sezioni e le loro chiavi.
    pub fn sections() -> &'static BTreeMap<String, Vec<String>> {
        &schema().sections
    }
}
