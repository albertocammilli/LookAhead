//! Le impostazioni contro l'app Python (`golden/settings.json`): file buoni, vecchi e rovinati
//! devono dare gli stessi valori. Differenze volute: l'orientamento predefinito
//! dell'Algorithm trainer (giallo sopra) e le chiavi che l'app Python non ha
//! (`settings::NATIVE_DEFAULTS`), sempre al valore predefinito.

use la_core::model::Lang;
use la_core::settings::{self, Settings};
use la_core::timer::{Method, UpdateMode};
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
struct Golden {
    new_defaults: Map<String, Value>,
    python_defaults: Map<String, Value>,
    cases: Vec<Case>,
    averages: Vec<(Value, Option<Vec<i64>>)>,
    kinds: Vec<(Value, Option<Vec<String>>)>,
}

#[derive(Deserialize)]
struct Case {
    input: String,
    values: Map<String, Value>,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/settings.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Il file aveva scelto l'orientamento dell'allenamento (versione 3 e un colore valido)?
fn chose_top(input: &Value) -> bool {
    let Some(data) = input.as_object() else { return false };
    let version = match data.get("training_orientation_version") {
        Some(Value::Number(n)) => n.as_f64().unwrap().trunc() as i64,
        _ => 1,
    };
    let colors = ["white", "yellow", "green", "blue", "red", "orange"];
    version >= 3 && data.get("training_top").and_then(Value::as_str).is_some_and(|c| colors.contains(&c))
}

/// Aggiunge i colori dei puzzle presenti solo nella nuova app (FTO) a una mappa `puzzle_colors`.
fn with_native_puzzle_colors(value: &Value) -> Value {
    let mut out = value.clone();
    if let Some(obj) = out.as_object_mut() {
        for &(k, v) in settings::NATIVE_PUZZLE_COLORS {
            obj.entry(k.to_owned()).or_insert_with(|| Value::from(v));
        }
    }
    out
}

#[test]
fn valori_predefiniti() {
    let g = golden();
    let defaults = Settings::default();
    assert_eq!(g.new_defaults, Map::from_iter([("training_top".to_owned(), json!("yellow"))]));
    for (key, python) in &g.python_defaults {
        let base = g.new_defaults.get(key).unwrap_or(python);
        let want = if key == "puzzle_colors" { with_native_puzzle_colors(base) } else { base.clone() };
        assert_eq!(defaults.get(key), &want, "{key}");
        assert_eq!(Settings::default_of(key), Some(&want));
    }
    for (key, value) in settings::NATIVE_DEFAULTS.iter() {
        assert!(!g.python_defaults.contains_key(*key), "{key} c'è anche nell'app Python");
        assert_eq!(defaults.get(key), value, "{key}");
    }
    assert_eq!(defaults.values().len(), g.python_defaults.len() + settings::NATIVE_DEFAULTS.len());
    assert_eq!(Settings::default_of("boh"), None);
}

#[test]
fn lettura_dei_file_dell_app_python() {
    let g = golden();
    let mut chosen = 0;
    for (i, case) in g.cases.iter().enumerate() {
        let input: Value = serde_json::from_str(&case.input).unwrap();
        let got = Settings::from_legacy(&input);
        let mut want = case.values.clone();
        if chose_top(&input) {
            chosen += 1;
        } else {
            // senza una scelta l'app Python mette il bianco sopra, la nuova il giallo
            assert_eq!(want["training_top"], "white", "caso {i}: {}", case.input);
            want.insert("training_top".to_owned(), json!("yellow"));
        }
        if let Some(pc) = want.get("puzzle_colors").cloned() {
            want.insert("puzzle_colors".to_owned(), with_native_puzzle_colors(&pc));
        }
        for (key, value) in &want {
            assert_eq!(got.get(key), value, "caso {i}, {key}: {}", case.input);
        }
        for (key, value) in settings::NATIVE_DEFAULTS.iter() {
            assert_eq!(got.get(key), value, "caso {i}, {key}");
        }
        assert_eq!(got.values().len(), want.len() + settings::NATIVE_DEFAULTS.len(), "caso {i}");
    }
    assert!(g.cases.len() >= 110 && chosen >= 4, "{chosen} casi con l'orientamento scelto");
}

#[test]
fn medie_e_tipi_di_record() {
    let g = golden();
    for (value, want) in &g.averages {
        assert_eq!(&settings::clean_averages(value), want, "{value}");
    }
    for (value, want) in &g.kinds {
        assert_eq!(&settings::clean_kinds(value), want, "{value}");
    }
    assert!(g.averages.len() >= 7 && g.kinds.len() >= 6);
}

#[test]
fn cambiare_e_ripristinare() {
    let mut s = Settings::default();
    assert!(s.set("millis", json!(true)));
    assert!(!s.set("millis", json!(true)), "stesso valore: niente da fare");
    assert!(!s.set("language", json!("fr")));
    assert!(!s.set("boh", json!(1)));
    assert!(s.set("stats_averages", json!([100, 5, 5, 2])));
    assert_eq!(s.averages(), [5, 100]);
    assert!(s.set("hold_time", json!(0.55)));
    assert!(s.set("timer_update", json!("inspection")));
    assert_eq!(s.str("timer_update"), "solve");
    // cambiare il colore sopra sistema quello davanti
    assert!(s.set("training_front", json!("red")));
    assert_eq!(s.update_from(&Map::from_iter([("training_top".to_owned(), json!("red"))])), ["training_top", "training_front"]);
    assert_eq!((s.str("training_top"), s.str("training_front")), ("red", "white"));
    // un colore solo torna quello del tema
    assert!(s.set("colors", json!({"bg": "#123456", "accent": "#abcdef"})));
    assert_eq!(s.reset(Some("background")).iter().filter(|k| *k == "colors").count(), 1);
    assert_eq!(s.get("colors")["bg"], Settings::theme("dark").unwrap()["bg"]);
    assert_eq!(s.get("colors")["accent"], "#abcdef");
    // una sezione, poi tutto tranne lingua e scala
    assert_eq!(s.reset(Some("format")), ["millis"]);
    assert!(s.reset(Some("boh")).is_empty());
    s.set("language", json!("it"));
    s.set("ui_scale", json!(125));
    s.set("onboarding_done", json!(true));
    let changed = s.reset(None);
    assert!(changed.contains(&"stats_averages".to_owned()) && changed.contains(&"hold_time".to_owned()));
    assert_eq!((s.str("language"), s.int("ui_scale"), s.bool("onboarding_done")), ("it", 125, true));
    assert_eq!(s.lang(), Lang::It);
    let mut rest = s.clone();
    for key in ["language", "ui_scale", "onboarding_done"] {
        rest.set(key, Settings::default_of(key).unwrap().clone());
    }
    assert_eq!(rest, Settings::default());
    assert!(Settings::is_device_key("ui_scale") && !Settings::is_device_key("millis"));
    assert!(Settings::sections().contains_key("timer"));
}

/// "Il tuo spazio" sotto la solve o in fondo (solo nella nativa): due scelte, nella sezione di
/// "Il tuo spazio".
#[test]
fn posizione_di_il_tuo_spazio() {
    let mut s = Settings::default();
    assert_eq!(s.str("dashboard_position"), "solve");
    assert!(!s.set("dashboard_position", json!("top")), "scelta che non c'è");
    assert!(s.set("dashboard_position", json!("bottom")));
    assert_eq!(s.str("dashboard_position"), "bottom");
    assert!(Settings::sections()["personal"].iter().any(|k| k == "dashboard_position"));
    assert!(!Settings::sections()["stats"].iter().any(|k| k == "dashboard_position"));
    assert_eq!(s.reset(Some("personal")), ["dashboard_position"]);
    assert_eq!(s.str("dashboard_position"), "solve");
}

#[test]
fn impostazioni_del_timer() {
    let mut s = Settings::default();
    let config = s.timer_config(false);
    assert_eq!((config.method, config.hold_time, config.stop_any_key, config.update_mode), (Method::Space, 0.3, true, UpdateMode::Realtime));
    assert_eq!(s.timer_config(true).method, Method::Stackmat);
    s.set("stackmat_auto", json!(false));
    assert_eq!(s.timer_config(true).method, Method::Space);
    s.set("input_method", json!("manual"));
    s.set("stop_key", json!("space"));
    s.set("decimal_sep", json!(","));
    s.set("inspection", json!(1));
    let config = s.timer_config(true);
    assert_eq!((config.method, config.stop_any_key, config.sep.as_str(), config.inspection), (Method::Manual, false, ",", true));
    // dalle righe del database
    let saved = std::collections::BTreeMap::from([("millis".to_owned(), json!(true)), ("theme".to_owned(), json!(5))]);
    let s = Settings::from_saved(&saved);
    assert!(s.bool("millis") && s.str("theme") == "dark");
}

/// Le scorciatoie da tastiera (solo nella nativa): ogni azione ha la sua chiave, i valori
/// sbagliati si puliscono e un oggetto parziale riporta le altre azioni ai predefiniti.
#[test]
fn scorciatoie_da_tastiera() {
    let mut s = Settings::default();
    let tutte = s.get("shortcuts").as_object().unwrap().clone();
    assert_eq!(tutte.len(), settings::SHORTCUTS.len());
    assert_eq!(s.get("shortcuts")["pen_plus2"], json!(["Ctrl+2"]));
    assert_eq!(s.get("shortcuts")["event.fto"], json!([]));
    // doppioni, testi vuoti, non testi e più di due combinazioni
    assert!(s.set("shortcuts", json!({"pen_plus2": ["Ctrl+4", " ", 3, "Ctrl+4", "F2", "F3"], "boh": ["X"]})));
    assert_eq!(s.get("shortcuts")["pen_plus2"], json!(["Ctrl+4", "F2"]));
    assert!(s.get("shortcuts").get("boh").is_none());
    assert_eq!(s.get("shortcuts")["pen_dnf"], json!(["Ctrl+3"]));
    assert!(!s.set("shortcuts", json!(["Ctrl+4"])), "non è un oggetto");
    assert!(s.set("shortcuts", json!({"pen_plus2": []})));
    assert_eq!(s.get("shortcuts")["pen_plus2"], json!([]));
    assert!(!Settings::is_device_key("shortcuts"));
}

#[test]
fn impostazioni_bpa_wpa_e_record() {
    let mut s = Settings::default();
    assert_eq!(s.str("timer_bpa_wpa"), "always");
    assert_eq!(s.get("timer_bpa_records"), &json!(["mo3", "ao5", "ao12", "ao25", "ao50", "ao100"]));
    // accetta moN e aoN in qualsiasi ordine, li pulisce e li ordina; il singolo si toglie
    assert!(s.set("timer_bpa_records", json!(["ao100", "single", "ao5", "ao5", "boh", "mo3"])));
    assert_eq!(s.get("timer_bpa_records"), &json!(["mo3", "ao5", "ao100"]));
    // anche da un valore già salvato, senza tornare al predefinito
    let salvate = std::collections::BTreeMap::from([("timer_bpa_records".to_owned(), json!(["single"]))]);
    assert_eq!(Settings::from_saved(&salvate).get("timer_bpa_records"), &json!([]));
    assert!(s.set("timer_bpa_records", json!([])));
    assert_eq!(s.get("timer_bpa_records"), &json!([]));
    assert!(!s.set("timer_bpa_records", json!("ao5")));
    assert!(!s.set("timer_bpa_wpa", json!("invalid")));
    assert!(s.set("timer_bpa_wpa", json!("off")));
    assert_eq!(s.str("timer_bpa_wpa"), "off");
}
