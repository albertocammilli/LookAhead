//! Eventi supportati: i dieci della WCA e quattro di allenamento.

/// Formato di gara WCA di un evento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompFormat {
    /// Media di 5.
    Ao5,
    /// Migliore di 3 (eventi blindfolded).
    Bo3,
}

/// Un evento.
#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    /// Identificativo salvato nei dati (`333`, `333bf`...).
    pub id: &'static str,
    pub name: &'static str,
    /// Modello del puzzle: `cube2`, `cube3`, `cube4`, `megaminx`, `pyraminx`, `skewb`, `sq1`, `clock`.
    pub puzzle: &'static str,
    /// Generatore degli scramble: `333`, `333ni`, `222`, `444`, `minx`, `pyram`, `skewb`, `sq1`, `clock`...
    pub scrambler: &'static str,
    pub blind: bool,
    /// Nome breve, per i nomi delle sessioni; vuoto se basta `name`.
    pub short: &'static str,
    /// Gruppi di casi allenabili nell'Algorithm trainer.
    pub training: &'static [&'static str],
    pub wca: bool,
    /// Spiegazione mostrata con lo scramble (in italiano: è anche la chiave della traduzione).
    pub hint: &'static str,
}

impl Event {
    /// Il nome breve, o quello intero se non ce n'è uno.
    pub fn short_name(&self) -> &'static str {
        if self.short.is_empty() { self.name } else { self.short }
    }

    pub fn comp_format(&self) -> CompFormat {
        if self.blind { CompFormat::Bo3 } else { CompFormat::Ao5 }
    }
}

const THREE_SETS: &[&str] = &["oll", "pll", "coll", "zbls", "zbll"];

const fn wca(id: &'static str, name: &'static str, puzzle: &'static str, scrambler: &'static str) -> Event {
    Event { id, name, puzzle, scrambler, blind: false, short: "", training: &[], wca: true, hint: "" }
}

/// Tutti gli eventi, nell'ordine in cui si mostrano: prima quelli della WCA (nel suo ordine),
/// poi gli altri.
pub static EVENTS: [Event; 14] = [
    Event { training: THREE_SETS, ..wca("333", "3x3", "cube3", "333") },
    Event { training: &["cll", "eg"], ..wca("222", "2x2", "cube2", "222") },
    wca("444", "4x4", "cube4", "444"),
    Event { blind: true, short: "3BLD", ..wca("333bf", "3x3 Blindfolded", "cube3", "333ni") },
    Event { short: "3x3 OH", training: THREE_SETS, ..wca("333oh", "3x3 One-Handed", "cube3", "333") },
    wca("clock", "Clock", "clock", "clock"),
    wca("minx", "Megaminx", "megaminx", "minx"),
    wca("pyram", "Pyraminx", "pyraminx", "pyram"),
    wca("skewb", "Skewb", "skewb", "skewb"),
    wca("sq1", "Square-1", "sq1", "sq1"),
    Event {
        blind: true,
        short: "Corners BLD",
        wca: false,
        hint: "Solo gli angoli sono mescolati: gli spigoli sono già risolti.",
        ..wca("333corners", "Corners blind 3x3", "cube3", "333corners")
    },
    Event {
        blind: true,
        short: "Edges BLD",
        wca: false,
        hint: "Solo gli spigoli sono mescolati: gli angoli sono già risolti.",
        ..wca("333edges", "Edges blind 3x3", "cube3", "333edges")
    },
    // l'identificativo resta "333lsls" (il vecchio nome): è nei dati salvati
    Event {
        short: "LSLL 3x3",
        wca: false,
        hint: "Bianco sotto, verde davanti · risolvi lo slot verde-rosso (davanti a sinistra) e l'ultimo strato.",
        ..wca("333lsls", "Last slot last layer (LSLL) 3x3", "cube3", "333lsls")
    },
    Event {
        wca: false,
        hint: "Nessuna coppia di adesivi adiacenti dello stesso colore sulle sei facce.",
        ..wca("222nobar", "No bars 2x2", "cube2", "222nobar")
    },
];

/// Evento delle sessioni nuove e di quelle con un evento sconosciuto.
pub const DEFAULT_EVENT: &str = "333";

/// Eventi tolti (Cross e F2L): le loro sessioni non si importano.
pub const REMOVED_EVENTS: [&str; 2] = ["333cross", "333f2l"];

/// L'evento con questo identificativo, se esiste.
pub fn find_event(id: &str) -> Option<&'static Event> {
    EVENTS.iter().find(|e| e.id == id)
}

/// L'evento con questo identificativo, o il 3x3 se non esiste.
pub fn get_event(id: &str) -> &'static Event {
    find_event(id).unwrap_or(&EVENTS[0])
}

/// Gli eventi della WCA, nel suo ordine.
pub fn wca_events() -> impl Iterator<Item = &'static Event> {
    EVENTS.iter().filter(|e| e.wca)
}

/// L'evento di un tipo di scramble di csTimer, per l'importazione.
pub fn cstimer_event(scr_type: &str) -> Option<&'static str> {
    Some(match scr_type {
        "333lsls" => "333lsls",
        "222nb" => "222nobar",
        "333" | "333o" | "3336" | "333noob" => "333",
        "222so" | "222o" | "2226" | "222" => "222",
        "444wca" | "444m" | "444" | "444o" => "444",
        "pyrso" | "pyro" | "pyrm" => "pyram",
        "skbso" | "skbo" | "skb" => "skewb",
        "mgmp" | "mgmc" | "mgmo" | "minx" => "minx",
        "sqrs" | "sq1h" | "sq1t" | "sqrcsp" => "sq1",
        "clkwca" | "clk" | "clko" | "clkc" | "clke" => "clock",
        "333ni" | "333bf" => "333bf",
        "333oh" => "333oh",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identificativi_unici_e_predefinito_presente() {
        for (i, e) in EVENTS.iter().enumerate() {
            assert!(EVENTS[..i].iter().all(|other| other.id != e.id), "{} ripetuto", e.id);
            assert!(!REMOVED_EVENTS.contains(&e.id));
        }
        assert_eq!(get_event("non esiste").id, DEFAULT_EVENT);
        assert_eq!(get_event(DEFAULT_EVENT).id, DEFAULT_EVENT);
        assert_eq!(wca_events().count(), 10);
    }

    #[test]
    fn nomi_brevi_e_formati() {
        assert_eq!(get_event("333").short_name(), "3x3");
        assert_eq!(get_event("333bf").short_name(), "3BLD");
        assert_eq!(get_event("333bf").comp_format(), CompFormat::Bo3);
        assert_eq!(get_event("333corners").comp_format(), CompFormat::Bo3);
        assert_eq!(get_event("sq1").comp_format(), CompFormat::Ao5);
    }

    #[test]
    fn ogni_tipo_di_cstimer_porta_a_un_evento_vero() {
        for scr in ["333", "222so", "444wca", "pyrso", "skbso", "mgmp", "sqrs", "clkwca", "333ni", "333oh", "222nb"] {
            let id = cstimer_event(scr).unwrap();
            assert!(find_event(id).is_some(), "{scr} -> {id}");
        }
        assert_eq!(cstimer_event("555wca"), None);
    }
}
