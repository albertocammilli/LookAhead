//! Le scorciatoie da tastiera: le azioni, i nomi delle combinazioni e la lettura di un tasto.
//!
//! Le combinazioni predefinite stanno in `la_core::settings::SHORTCUTS` (impostazione
//! `shortcuts`: azione → fino a due combinazioni). Una combinazione si scrive
//! "Ctrl+Alt+Shift+Tasto" con i modificatori sempre in quest'ordine; il tasto è una lettera
//! maiuscola, una cifra, un nome (`F1`…`F24`, `Left`, `Enter`, `Delete`…) o il carattere scritto
//! (`,`, `?`, `+`). Shift si scrive solo con lettere e tasti con un nome: con gli altri tasti è già
//! nel carattere (`?` è Shift+' sulla tastiera italiana).
//!
//! Slint dà soltanto il testo del tasto (il carattere logico): le combinazioni seguono la
//! disposizione della tastiera, non la posizione dei tasti.

use la_core::model::Lang;
use serde_json::Value;
use slint::platform::Key;

use crate::testi::t;

/// I tasti con un nome: carattere di Slint e nome nella combinazione.
const NOMI: &[(Key, &str)] = &[
    (Key::Backspace, "Backspace"),
    (Key::Tab, "Tab"),
    (Key::Return, "Enter"),
    (Key::Delete, "Delete"),
    (Key::UpArrow, "Up"),
    (Key::DownArrow, "Down"),
    (Key::LeftArrow, "Left"),
    (Key::RightArrow, "Right"),
    (Key::F1, "F1"),
    (Key::F2, "F2"),
    (Key::F3, "F3"),
    (Key::F4, "F4"),
    (Key::F5, "F5"),
    (Key::F6, "F6"),
    (Key::F7, "F7"),
    (Key::F8, "F8"),
    (Key::F9, "F9"),
    (Key::F10, "F10"),
    (Key::F11, "F11"),
    (Key::F12, "F12"),
    (Key::Insert, "Insert"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "PageUp"),
    (Key::PageDown, "PageDown"),
];

fn carattere(k: Key) -> char {
    char::from(k)
}

/// Il tasto premuto come combinazione ("Ctrl+2", "Alt+Left", "?"), oppure `None` per i tasti che
/// non fanno da scorciatoia: i modificatori da soli, la barra e Esc (sono del timer), AltGr
/// (Ctrl+Alt su Windows: scrive `[`, `@`, `#` sulla tastiera italiana) e i tasti senza testo.
pub fn da_tasto(testo: &str, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    let mut caratteri = testo.chars();
    let c = caratteri.next()?;
    if caratteri.next().is_some() || (ctrl && alt) {
        return None;
    }
    let (tasto, con_nome) = if let Some((_, nome)) = NOMI.iter().find(|(k, _)| carattere(*k) == c) {
        ((*nome).to_owned(), true)
    } else if c.is_ascii_alphabetic() {
        (c.to_ascii_uppercase().to_string(), true)
    } else if matches!(c as u32, 0x01..=0x07 | 0x0b..=0x0f | 0x1a) && ctrl {
        // Ctrl+lettera come carattere di controllo (Ctrl+A = 1): la lettera
        (char::from(b'A' + c as u8 - 1).to_string(), true)
    } else if c.is_control() || c == ' ' || ('\u{F700}'..='\u{F8FF}').contains(&c) {
        // barra, Esc, modificatori da soli e gli altri tasti speciali
        return None;
    } else {
        // una cifra o un simbolo: Shift è già nel carattere
        (c.to_uppercase().collect(), false)
    };
    let mut out = String::new();
    if ctrl {
        out.push_str("Ctrl+");
    }
    if alt {
        out.push_str("Alt+");
    }
    if shift && con_nome {
        out.push_str("Shift+");
    }
    out.push_str(&tasto);
    Some(out)
}

/// La combinazione scritta per chi legge: "Ctrl + 2", "Alt + ←", "Maiusc + D", "Canc".
pub fn mostra(lang: Lang, combinazione: &str) -> String {
    let mut parti: Vec<String> = Vec::new();
    let mut resto = combinazione;
    // il tasto può essere "+" ("Ctrl++"): si tolgono i modificatori uno alla volta
    loop {
        let trovato = ["Ctrl+", "Alt+", "Shift+"].iter().find(|m| resto.starts_with(**m) && resto.len() > m.len());
        match trovato {
            Some(m) => {
                parti.push(match *m {
                    "Shift+" => t(lang, "Maiusc", "Shift"),
                    altro => altro.trim_end_matches('+').to_owned(),
                });
                resto = &resto[m.len()..];
            }
            None => break,
        }
    }
    parti.push(match resto {
        "Left" => "←".to_owned(),
        "Right" => "→".to_owned(),
        "Up" => "↑".to_owned(),
        "Down" => "↓".to_owned(),
        "Enter" => t(lang, "Invio", "Enter"),
        "Delete" => t(lang, "Canc", "Delete"),
        "Insert" => t(lang, "Ins", "Insert"),
        "Home" => t(lang, "Inizio", "Home"),
        "End" => t(lang, "Fine", "End"),
        "PageUp" => t(lang, "Pag ↑", "Page Up"),
        "PageDown" => t(lang, "Pag ↓", "Page Down"),
        altro => altro.to_owned(),
    });
    parti.join(" + ")
}

/// Le combinazioni di un'azione nelle impostazioni (`shortcuts`).
pub fn di(scorciatoie: &Value, azione: &str) -> Vec<String> {
    scorciatoie.get(azione).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// L'azione che usa una combinazione, se c'è.
pub fn azione_di<'a>(scorciatoie: &'a Value, combinazione: &str) -> Option<&'a str> {
    scorciatoie.as_object()?.iter().find(|(_, v)| v.as_array().is_some_and(|l| l.iter().any(|k| k.as_str() == Some(combinazione)))).map(|(k, _)| k.as_str())
}

/// Le azioni che si possono ripetere tenendo premuto il tasto.
pub fn ripetibile(azione: &str) -> bool {
    matches!(azione, "undo" | "redo" | "scramble_prev" | "scramble_next" | "session_prev" | "session_next")
}

/// Una combinazione senza Ctrl né Alt (lettere, cifre, Invio, Canc): in FMC servono alla
/// soluzione scritta e non fanno da scorciatoia.
pub fn semplice(combinazione: &str) -> bool {
    !(combinazione.starts_with("Ctrl+") || combinazione.starts_with("Alt+") || is_funzione(combinazione))
}

fn is_funzione(combinazione: &str) -> bool {
    let tasto = combinazione.rsplit('+').next().unwrap_or("");
    tasto.len() >= 2 && tasto.starts_with('F') && tasto[1..].bytes().all(|b| b.is_ascii_digit())
}

/// Il gruppo di un'azione nella pagina delle impostazioni (le righe sono in
/// `app/impostazioni.rs`; un test controlla che i sottogruppi siano questi).
#[cfg(test)]
pub fn gruppo(azione: &str) -> &'static str {
    match azione {
        "pen_ok" | "pen_plus2" | "pen_dnf" | "delete" | "show_solve" | "comment" | "dnf_no_time" => "last",
        "scramble_prev" | "scramble_next" | "scramble_copy" | "scramble_type" => "scramble",
        "session_prev" | "session_next" | "session_new" | "event_menu" => "sessions",
        a if a.starts_with("event.") => "events",
        a if a.starts_with("avg_") => "averages",
        _ => "views",
    }
}

/// Il nome di un gruppo della pagina.
pub fn nome_gruppo(lang: Lang, gruppo: &str) -> String {
    match gruppo {
        "last" => t(lang, "Ultima solve (o quella scelta)", "Last solve (or the selected one)"),
        "scramble" => "Scramble".to_owned(),
        "sessions" => t(lang, "Sessioni", "Sessions"),
        "events" => t(lang, "Eventi", "Events"),
        "averages" => t(lang, "Medie attuali", "Current averages"),
        _ => t(lang, "Finestre e viste", "Windows and views"),
    }
}

/// Il nome di un'azione.
pub fn nome(lang: Lang, azione: &str) -> String {
    if let Some(evento) = azione.strip_prefix("event.") {
        return la_core::events::get_event(evento).name.to_owned();
    }
    let (it, en) = match azione {
        "pen_ok" => ("Nessuna penalità", "No penalty"),
        "pen_plus2" => ("+2", "+2"),
        "pen_dnf" => ("DNF", "DNF"),
        "delete" => ("Elimina", "Delete"),
        "show_solve" => ("Mostra i dettagli", "Show the details"),
        "comment" => ("Scrivi un commento", "Write a comment"),
        "dnf_no_time" => ("DNF senza tempo", "DNF without a time"),
        "scramble_prev" => ("Scramble precedente", "Previous scramble"),
        "scramble_next" => ("Scramble successivo", "Next scramble"),
        "scramble_copy" => ("Copia lo scramble", "Copy the scramble"),
        "scramble_type" => ("Scrivi uno scramble", "Enter a scramble"),
        "session_prev" => ("Sessione precedente", "Previous session"),
        "session_next" => ("Sessione successiva", "Next session"),
        "session_new" => ("Nuova sessione", "New session"),
        "event_menu" => ("Scegli l'evento", "Choose the event"),
        "avg_ao5" => ("ao5", "ao5"),
        "avg_ao12" => ("ao12", "ao12"),
        "avg_ao100" => ("ao100", "ao100"),
        "avg_mo3" => ("mo3", "mo3"),
        "chart" => ("Grafico grande", "Large chart"),
        "profile" => ("Profilo", "Profile"),
        "stats" => ("Statistiche", "Statistics"),
        "settings" => ("Impostazioni", "Settings"),
        "trainer" => ("Algorithm trainer", "Algorithm trainer"),
        "search" => ("Cerca nei tempi", "Search the times"),
        "input_method" => ("Timer / inserimento manuale", "Timer / manual input"),
        "fullscreen" => ("Schermo intero", "Full screen"),
        "focus" => ("Modalità concentrazione", "Focus mode"),
        "undo" => ("Annulla", "Undo"),
        "redo" => ("Ripeti", "Redo"),
        "help" => ("Questa pagina", "This page"),
        _ => (azione, azione),
    };
    t(lang, it, en)
}

/// Tutte le azioni, nell'ordine della pagina.
#[cfg(test)]
pub fn azioni() -> impl Iterator<Item = &'static str> {
    la_core::settings::SHORTCUTS.iter().map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use la_core::settings::Settings;

    fn k(key: Key) -> String {
        char::from(key).to_string()
    }

    #[test]
    fn i_tasti_diventano_combinazioni() {
        assert_eq!(da_tasto("2", true, false, false).as_deref(), Some("Ctrl+2"));
        assert_eq!(da_tasto("z", false, true, false).as_deref(), Some("Alt+Z"));
        assert_eq!(da_tasto("D", true, false, true).as_deref(), Some("Ctrl+Shift+D"));
        assert_eq!(da_tasto("\u{4}", true, false, true).as_deref(), Some("Ctrl+Shift+D"));
        assert_eq!(da_tasto("f", false, false, false).as_deref(), Some("F"));
        assert_eq!(da_tasto("?", false, false, true).as_deref(), Some("?"), "Shift è già nel carattere");
        assert_eq!(da_tasto(",", true, false, false).as_deref(), Some("Ctrl+,"));
        assert_eq!(da_tasto(&k(Key::LeftArrow), false, true, false).as_deref(), Some("Alt+Left"));
        assert_eq!(da_tasto(&k(Key::F11), false, false, false).as_deref(), Some("F11"));
        assert_eq!(da_tasto(&k(Key::Delete), false, false, false).as_deref(), Some("Delete"));
        assert_eq!(da_tasto(&k(Key::Return), false, false, false).as_deref(), Some("Enter"));
        assert_eq!(da_tasto("è", false, false, false).as_deref(), Some("È"));
        // niente scorciatoia: barra, Esc, modificatori da soli, AltGr
        assert_eq!(da_tasto(" ", false, false, false), None);
        assert_eq!(da_tasto(" ", true, false, false), None);
        assert_eq!(da_tasto(&k(Key::Escape), false, false, false), None);
        for m in [Key::Shift, Key::Control, Key::Alt, Key::AltGr, Key::CapsLock, Key::Meta] {
            assert_eq!(da_tasto(&k(m), true, false, true), None, "{m:?}");
        }
        assert_eq!(da_tasto("[", true, true, false), None);
        assert_eq!(da_tasto("", false, false, false), None);
    }

    #[test]
    fn le_combinazioni_si_leggono() {
        assert_eq!(mostra(Lang::It, "Ctrl+Shift+D"), "Ctrl + Maiusc + D");
        assert_eq!(mostra(Lang::En, "Ctrl+Shift+D"), "Ctrl + Shift + D");
        assert_eq!(mostra(Lang::It, "Alt+Left"), "Alt + ←");
        assert_eq!(mostra(Lang::It, "Delete"), "Canc");
        assert_eq!(mostra(Lang::En, "Ctrl++"), "Ctrl + +");
        assert_eq!(mostra(Lang::It, "+"), "+");
    }

    #[test]
    fn ogni_azione_ha_nome_e_gruppo() {
        for a in azioni() {
            for lang in [Lang::It, Lang::En] {
                assert!(!nome(lang, a).is_empty() && nome(lang, a) != a || a.starts_with("avg_"), "{a}");
            }
            if let Some(e) = a.strip_prefix("event.") {
                assert_eq!(la_core::events::get_event(e).id, e, "evento che non c'è: {a}");
            }
        }
        assert_eq!(la_core::events::EVENTS.len(), azioni().filter(|a| a.starts_with("event.")).count(), "un'azione per evento");
    }

    #[test]
    fn i_predefiniti_sono_validi_e_diversi() {
        let s = Settings::default();
        let tutte = s.get("shortcuts");
        let mut viste: Vec<String> = Vec::new();
        for a in azioni() {
            for c in di(tutte, a) {
                assert!(!viste.contains(&c), "{c} usata due volte");
                // ogni predefinita si può anche registrare premendo i tasti
                let tasto = c.rsplit('+').next().filter(|t| !t.is_empty()).unwrap_or("+");
                let testo = NOMI.iter().find(|(_, n)| *n == tasto).map(|(k, _)| char::from(*k).to_string()).unwrap_or_else(|| tasto.to_lowercase());
                let rifatta = da_tasto(&testo, c.starts_with("Ctrl+"), c.contains("Alt+"), c.contains("Shift+"));
                assert_eq!(rifatta.as_deref(), Some(c.as_str()));
                viste.push(c);
            }
        }
        assert_eq!(azione_di(tutte, "Ctrl+2"), Some("pen_plus2"));
        assert_eq!(azione_di(tutte, "Ctrl+Q"), None);
        assert!(semplice("5") && semplice("Enter") && !semplice("Ctrl+5") && !semplice("F11") && !semplice("Alt+E"));
    }
}
