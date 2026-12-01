//! Documenti legali (Informativa sulla privacy, Termini d'uso, Licenze open source) mostrati
//! dentro la finestra modale `FinestraLegali` dell'app nativa.

use std::rc::Rc;

use la_core::model::Lang;
use slint::{ComponentHandle, ModelRc, VecModel};

use super::App;
use crate::{Legali, SezioneLegale, sistema, testi};

const PRIVACY_IT: &str = include_str!("../../../../docs/legali/privacy.it.md");
const PRIVACY_EN: &str = include_str!("../../../../docs/legali/privacy.en.md");
const TERMINI_IT: &str = include_str!("../../../../docs/legali/termini.it.md");
const TERMS_EN: &str = include_str!("../../../../docs/legali/terms.en.md");
const LICENZE_IT: &str = include_str!("../../../../docs/legali/licenze.it.md");
const LICENSES_EN: &str = include_str!("../../../../docs/legali/licenses.en.md");

const GITHUB_LEGALI_URL: &str = "https://github.com/albertocammilli/LookAhead";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DocLegale {
    Privacy,
    Termini,
    Licenze,
}

impl DocLegale {
    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "termini" | "terms" => DocLegale::Termini,
            "licenze" | "licenses" => DocLegale::Licenze,
            _ => DocLegale::Privacy,
        }
    }

    fn id(self) -> &'static str {
        match self {
            DocLegale::Privacy => "privacy",
            DocLegale::Termini => "termini",
            DocLegale::Licenze => "licenze",
        }
    }

    fn markdown(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (DocLegale::Privacy, Lang::It) => PRIVACY_IT,
            (DocLegale::Privacy, _) => PRIVACY_EN,
            (DocLegale::Termini, Lang::It) => TERMINI_IT,
            (DocLegale::Termini, _) => TERMS_EN,
            (DocLegale::Licenze, Lang::It) => LICENZE_IT,
            (DocLegale::Licenze, _) => LICENSES_EN,
        }
    }
}

struct SezioneTesto {
    intestazione: String,
    corpo: String,
}

struct DocumentoTesto {
    titolo: String,
    sottotitolo: String,
    sezioni: Vec<SezioneTesto>,
}

/// Pulisce la sintassi Markdown in linea (`**grassetto**`, `` `codice` ``, `[testo](url)`).
fn pulisci_inline(testo: &str) -> String {
    let mut out = String::with_capacity(testo.len());
    let chars: Vec<char> = testo.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']').map(|p| i + 1 + p) {
                if chars.get(close_br + 1) == Some(&'(') {
                    if let Some(close_par) = chars[close_br + 2..].iter().position(|&c| c == ')').map(|p| close_br + 2 + p) {
                        let label: String = chars[i + 1..close_br].iter().collect();
                        let url: String = chars[close_br + 2..close_par].iter().collect();
                        out.push_str(&pulisci_inline(&label));
                        if url.starts_with("http://") || url.starts_with("https://") {
                            let clean_label = label.trim().trim_end_matches('/');
                            let clean_url = url.trim().trim_end_matches('/');
                            if !clean_label.eq_ignore_ascii_case(clean_url) {
                                out.push_str(" (");
                                out.push_str(url.trim());
                                out.push(')');
                            }
                        }
                        i = close_par + 1;
                        continue;
                    }
                }
            }
        }
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn riga_separatore_tabella(riga: &str) -> bool {
    let inner = riga.trim().trim_matches('|');
    !inner.is_empty() && inner.split('|').all(|cell| {
        let c = cell.trim();
        !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')
    })
}

fn formatta_tabella(righe: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for riga in righe {
        if riga_separatore_tabella(riga) {
            continue;
        }
        let celle: Vec<String> = riga
            .trim()
            .trim_matches('|')
            .split('|')
            .map(|c| pulisci_inline(c.trim()))
            .collect();
        // Salta la riga di intestazione della tabella (precede subito `|---|---`)
        if out.is_empty() && righe.get(1).is_some_and(|next| riga_separatore_tabella(next)) {
            continue;
        }
        match celle.len() {
            0 => {}
            1 => out.push(format!("• {}", celle[0])),
            2 => out.push(format!("• {}: {}", celle[0], celle[1])),
            _ => out.push(format!("• {}: {}", celle[0], celle[1..].join(" — "))),
        }
    }
    out
}

/// Converte un file Markdown legale in titolo, sottotitolo e sezioni leggibili senza sintassi grezza.
fn analizza_markdown(md: &str) -> DocumentoTesto {
    let mut titolo = String::new();
    let mut sottotitolo = String::new();
    let mut sezioni: Vec<SezioneTesto> = Vec::new();

    let mut intestazione_corrente = String::new();
    let mut blocchi: Vec<String> = Vec::new();
    let mut paragrafo = String::new();

    let svuota_paragrafo = |paragrafo: &mut String, blocchi: &mut Vec<String>| {
        let t = paragrafo.trim();
        if !t.is_empty() {
            blocchi.push(pulisci_inline(t));
        }
        paragrafo.clear();
    };

    let chiudi_sezione = |intestazione: &mut String, blocchi: &mut Vec<String>, sezioni: &mut Vec<SezioneTesto>| {
        if !intestazione.is_empty() || !blocchi.is_empty() {
            sezioni.push(SezioneTesto {
                intestazione: std::mem::take(intestazione),
                corpo: blocchi.join("\n\n"),
            });
            blocchi.clear();
        }
    };

    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();

        if trimmed.is_empty() {
            svuota_paragrafo(&mut paragrafo, &mut blocchi);
            i += 1;
            continue;
        }

        if let Some(h1) = trimmed.strip_prefix("# ") {
            svuota_paragrafo(&mut paragrafo, &mut blocchi);
            if titolo.is_empty() {
                titolo = pulisci_inline(h1.trim());
            }
            i += 1;
            continue;
        }

        if let Some(h2) = trimmed.strip_prefix("## ") {
            svuota_paragrafo(&mut paragrafo, &mut blocchi);
            chiudi_sezione(&mut intestazione_corrente, &mut blocchi, &mut sezioni);
            intestazione_corrente = pulisci_inline(h2.trim());
            i += 1;
            continue;
        }

        if let Some(h3) = trimmed.strip_prefix("### ") {
            svuota_paragrafo(&mut paragrafo, &mut blocchi);
            blocchi.push(pulisci_inline(h3.trim()));
            i += 1;
            continue;
        }

        // Riga "Ultimo aggiornamento: ..." / "Last updated: ..." prima del primo paragrafo
        if sottotitolo.is_empty()
            && sezioni.is_empty()
            && intestazione_corrente.is_empty()
            && blocchi.is_empty()
            && (trimmed.starts_with("Ultimo aggiornamento:") || trimmed.starts_with("Last updated:"))
        {
            sottotitolo = pulisci_inline(trimmed);
            i += 1;
            continue;
        }

        // Tabella Markdown
        if trimmed.starts_with('|') {
            svuota_paragrafo(&mut paragrafo, &mut blocchi);
            let start = i;
            while i < lines.len() && lines[i].trim().starts_with('|') {
                i += 1;
            }
            let righe_tab = formatta_tabella(&lines[start..i]);
            if !righe_tab.is_empty() {
                blocchi.push(righe_tab.join("\n"));
            }
            continue;
        }

        // Elenco puntato (con eventuali righe di continuazione indentate)
        if trimmed.starts_with("- ") {
            svuota_paragrafo(&mut paragrafo, &mut blocchi);
            let mut voci = Vec::new();
            while i < lines.len() {
                let cur = lines[i].trim();
                if let Some(item) = cur.strip_prefix("- ") {
                    voci.push(item.trim().to_owned());
                    i += 1;
                    while i < lines.len() {
                        let next_raw = lines[i];
                        let next_trim = next_raw.trim();
                        if next_trim.is_empty()
                            || next_trim.starts_with("- ")
                            || next_trim.starts_with('#')
                            || next_trim.starts_with('|')
                        {
                            break;
                        }
                        if next_raw.starts_with("  ") || next_raw.starts_with('\t') {
                            if let Some(last) = voci.last_mut() {
                                last.push(' ');
                                last.push_str(next_trim);
                            }
                            i += 1;
                        } else {
                            break;
                        }
                    }
                } else {
                    break;
                }
            }
            let formatted: Vec<String> = voci.into_iter().map(|v| format!("• {}", pulisci_inline(&v))).collect();
            if !formatted.is_empty() {
                blocchi.push(formatted.join("\n"));
            }
            continue;
        }

        // Testo normale: unisce le righe dello stesso paragrafo
        if !paragrafo.is_empty() {
            paragrafo.push(' ');
        }
        paragrafo.push_str(trimmed);
        i += 1;
    }

    svuota_paragrafo(&mut paragrafo, &mut blocchi);
    chiudi_sezione(&mut intestazione_corrente, &mut blocchi, &mut sezioni);

    DocumentoTesto {
        titolo,
        sottotitolo,
        sezioni,
    }
}

impl App {
    /// Aggiorna i testi localizzati del globale `Legali` (e aggiorna il documento se la finestra è aperta).
    pub fn legali_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let g = ui.global::<Legali>();
        g.set_t_privacy(testi::t(lang, "Privacy", "Privacy").into());
        g.set_t_termini(testi::t(lang, "Termini d'uso", "Terms of Use").into());
        g.set_t_licenze(testi::t(lang, "Licenze", "Licenses").into());
        g.set_t_chiudi(testi::t(lang, "Chiudi", "Close").into());
        g.set_t_apri_github(testi::t(lang, "Apri su GitHub", "Open on GitHub").into());
        if g.get_aperta() {
            let doc = g.get_documento().to_string();
            self.legali_carica(&doc);
        }
    }

    /// Apre la finestra dei documenti legali sul documento richiesto (`"privacy"`, `"termini"`, `"licenze"`).
    pub fn legali_apri(&self, doc: &str) {
        self.legali_testi();
        self.legali_carica(doc);
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Legali>().set_aperta(true);
            ui.invoke_apri_legali();
        }
    }

    /// Chiude la finestra dei documenti legali.
    pub fn legali_chiudi(&self) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Legali>().set_aperta(false);
            ui.invoke_riprendi_tasti();
        }
    }

    /// Apre la pagina GitHub del progetto nel browser predefinito.
    pub fn legali_apri_github(&self) {
        let _ = std::thread::Builder::new().name("legali-github".into()).spawn(|| {
            sistema::apri_link(GITHUB_LEGALI_URL);
        });
    }

    fn legali_carica(&self, doc: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let lang = self.lang.get();
        let parsed_doc = DocLegale::parse(doc);
        let parsed = analizza_markdown(parsed_doc.markdown(lang));
        let rows: Vec<SezioneLegale> = parsed
            .sezioni
            .into_iter()
            .map(|s| SezioneLegale {
                intestazione: s.intestazione.into(),
                corpo: s.corpo.into(),
            })
            .collect();
        let g = ui.global::<Legali>();
        g.set_documento(parsed_doc.id().into());
        g.set_titolo(parsed.titolo.into());
        g.set_sottotitolo(parsed.sottotitolo.into());
        g.set_sezioni(ModelRc::from(Rc::new(VecModel::from(rows))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analizza_tutti_i_documenti_senza_markdown_grezzo() {
        for doc in [DocLegale::Privacy, DocLegale::Termini, DocLegale::Licenze] {
            for lang in [Lang::It, Lang::En] {
                let parsed = analizza_markdown(doc.markdown(lang));
                assert!(!parsed.titolo.is_empty(), "titolo vuoto per {doc:?} {lang:?}");
                assert!(!parsed.sezioni.is_empty(), "nessuna sezione per {doc:?} {lang:?}");
                for s in &parsed.sezioni {
                    assert!(!s.intestazione.contains("**"), "asterischi in intestazione: {}", s.intestazione);
                    assert!(!s.corpo.contains("**"), "asterischi in corpo: {}", s.corpo);
                    assert!(!s.corpo.contains("|---|"), "tabella non formattata: {}", s.corpo);
                }
            }
        }
    }

    #[test]
    fn pulisci_inline_mantiene_url_esterni_e_toglie_relativi() {
        assert_eq!(
            pulisci_inline("Vedi [Termini d'uso](termini.it.md) e [Google](https://policies.google.com/privacy)."),
            "Vedi Termini d'uso e Google (https://policies.google.com/privacy)."
        );
        assert_eq!(
            pulisci_inline("([https://github.com/albertocammilli/LookAhead](https://github.com/albertocammilli/LookAhead))"),
            "(https://github.com/albertocammilli/LookAhead)"
        );
    }
}
