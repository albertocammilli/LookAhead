//! Gli obiettivi (`ui/obiettivi.slint`): la finestra con quelli in corso, la frase di uno nuovo
//! e l'archivio, e le righe di "Il tuo spazio". Le regole stanno nel core (`la_core::goals`,
//! `Core::goal_preview`); qui solo quale pezzo della frase si vede e cosa resta coerente quando
//! si cambia una parte già scelta.
//!
//! La frase: "Voglio [che cosa]" → quante volte, singolo o media, il tempo → "in [evento]" (set
//! e caso dell'Algorithm trainer, se l'evento ne ha) → "[entro / ogni …]". Ogni riga compare
//! quando quella di sopra è scelta e non sparisce più finché la frase non ricomincia (apertura
//! della finestra, obiettivo creato).

use std::rc::Rc;

use la_app::core::GoalView;
use la_core::model::Lang;
use la_puzzles::cases::{self, CaseSet};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::{App, Attesa, modello, voce};
use crate::testi::t;
use crate::{Domanda, Obiettivi, Obiettivo, Segmento, Voce};

/// Le medie che si possono scegliere (singolo compreso).
const STAT: [&str; 7] = ["single", "mo3", "ao5", "ao12", "ao25", "ao50", "ao100"];
/// Oltre questi periodi la barra di un obiettivo periodico è una barra sola.
const MAX_SEGMENTI: usize = 31;
/// La voce "Tutti gli eventi" (solo per "fare solve").
const TUTTI: &str = "*";

/// La frase che si sta componendo, e la finestra.
pub struct StatoObiettivi {
    aperta: bool,
    pagina: &'static str,
    /// Fin dove si vede la frase: 0 solo "Voglio", 1 il che cosa, 2 dove, 3 quando, 4 tutta.
    passo: i32,
    /// `solves`, `under`, `pb`; vuoto: non ancora scelto.
    scopo: String,
    stat: Option<String>,
    quante: String,
    bersaglio: String,
    senza_dnf: bool,
    di_fila: bool,
    /// `None`: non ancora scelto; `Some("")`: tutti gli eventi.
    evento: Option<String>,
    set: String,
    caso: String,
    /// `ever`, `within`, `every`; vuoto: non ancora scelto.
    quando: String,
    unita: String,
    durata: String,
    /// Le schede della finestra (le righe cambiano una a una con il conto alla rovescia).
    attivi: Rc<VecModel<Obiettivo>>,
}

impl Default for StatoObiettivi {
    fn default() -> Self {
        StatoObiettivi {
            aperta: false,
            pagina: "attivi",
            passo: 0,
            scopo: String::new(),
            stat: None,
            quante: String::new(),
            bersaglio: String::new(),
            senza_dnf: false,
            di_fila: false,
            evento: None,
            set: String::new(),
            caso: String::new(),
            quando: String::new(),
            unita: String::new(),
            durata: String::new(),
            attivi: Rc::new(VecModel::default()),
        }
    }
}

impl StatoObiettivi {
    /// Una frase nuova, da "Voglio".
    fn ricomincia(&mut self) {
        let attivi = self.attivi.clone();
        *self = StatoObiettivi { aperta: self.aperta, pagina: self.pagina, attivi, ..Default::default() };
    }

    fn conto(&self) -> i64 {
        self.quante.trim().parse().unwrap_or(0)
    }

    /// "Di fila" ha senso: almeno due volte, con le solve o con i singoli sotto un tempo.
    fn di_fila_possibile(&self) -> bool {
        self.conto() >= 2
            && match self.scopo.as_str() {
                "solves" => true,
                "under" => self.stat.as_deref() == Some("single"),
                _ => false,
            }
    }

    /// Le parti scelte, per il core.
    fn modulo(&self) -> la_app::core::GoalForm {
        let aim = if self.scopo == "solves" && self.senza_dnf { "clean" } else { self.scopo.as_str() };
        la_app::core::GoalForm {
            aim: aim.to_owned(),
            target: self.bersaglio.clone(),
            stat: self.stat.clone().unwrap_or_else(|| "single".to_owned()),
            count: self.conto(),
            in_a_row: self.di_fila && self.di_fila_possibile(),
            event: self.evento.clone().unwrap_or_default(),
            set: self.set.clone(),
            case: self.caso.clone(),
            when: self.quando.clone(),
            unit: self.unita.clone(),
            span: self.durata.trim().parse().unwrap_or(0),
        }
    }
}

fn quante_di(scopo: &str) -> &'static str {
    if scopo == "solves" { "100" } else { "1" }
}

/// Quanto tempo ci si dà, di solito: 2 settimane; 7 giorni, 4 settimane, 3 mesi di fila.
fn durata_di(quando: &str, unita: &str) -> &'static str {
    match (quando, unita) {
        ("every", "day") => "7",
        ("every", "week") => "4",
        ("every", "month") => "3",
        _ => "2",
    }
}

fn parola_unita(lang: Lang, unita: &str, n: i64) -> String {
    let uno = n == 1;
    match unita {
        "day" => t(lang, if uno { "giorno" } else { "giorni" }, if uno { "day" } else { "days" }),
        "week" => t(lang, if uno { "settimana" } else { "settimane" }, if uno { "week" } else { "weeks" }),
        _ => t(lang, if uno { "mese" } else { "mesi" }, if uno { "month" } else { "months" }),
    }
}

fn nome_stat(lang: Lang, stat: &str, n: i64) -> String {
    if stat == "single" {
        let molti = n >= 2;
        t(lang, if molti { "singoli" } else { "singolo" }, if molti { "singles" } else { "single" })
    } else {
        stat.to_owned()
    }
}

fn nome_set(set: &str) -> String {
    CaseSet::from_name(set).map_or_else(|| set.to_uppercase(), |s| s.name().to_owned())
}

/// Un obiettivo come riga di "Il tuo spazio" o scheda della finestra.
pub(super) fn riga_obiettivo(g: &GoalView, lang: Lang) -> Obiettivo {
    let stato = match g.place {
        "done" => 1,
        "missed" => 2,
        "archive" => 3,
        _ => 0,
    };
    let resto = match stato {
        0 => g.countdown.clone(),
        2 => t(lang, "Non raggiunto", "Missed"),
        _ => String::new(),
    };
    // raggiunto: quando e in quanto; non raggiunto nell'archivio: anche a che punto era
    let progresso = match stato {
        1 => g.archive.clone(),
        3 if g.reached => g.archive.clone(),
        3 => format!("{}  ·  {}", g.archive, g.progress),
        _ => g.progress.clone(),
    };
    let segmenti: Vec<Segmento> = if (2..=MAX_SEGMENTI).contains(&g.windows.len()) {
        g.windows
            .iter()
            .map(|w| match *w {
                "passed" => Segmento { stato: 2, meglio: 1.0, adesso: 1.0 },
                "failed" => Segmento { stato: 3, ..Default::default() },
                "open" => Segmento { stato: 1, meglio: g.current_best as f32, adesso: g.current_now as f32 },
                _ => Segmento::default(),
            })
            .collect()
    } else {
        Vec::new()
    };
    let meglio = g.best.clamp(0.0, 1.0);
    let pct = (meglio * 100.0).floor() as i32;
    let percento = match g.count {
        Some((fatti, obiettivo)) => format!("{fatti}/{obiettivo} · {pct}%"),
        None => format!("{pct}%"),
    };
    Obiettivo {
        id: g.id.as_str().into(),
        titolo: g.title.as_str().into(),
        sotto: format!("{}  ·  {}", g.scope, g.when).into(),
        resto: resto.into(),
        progresso: progresso.into(),
        stato,
        raggiunto: g.reached,
        meglio: meglio as f32,
        adesso: g.now.clamp(0.0, 1.0) as f32,
        percento: percento.into(),
        segmenti: modello(segmenti),
    }
}

impl App {
    /// La matita di "Il tuo spazio": la finestra, sugli obiettivi in corso (sulla frase nuova se
    /// non ce ne sono).
    pub fn obiettivi_apri(&self) {
        let vuoto = self.core.borrow().goals().iter().all(|g| g.place == "archive");
        self.obiettivi_vai(if vuoto { "nuovo" } else { "attivi" });
    }

    /// Una scheda della finestra (e la finestra, se è chiusa).
    pub fn obiettivi_vai(&self, pagina: &str) {
        if self.occupato() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        {
            let mut stato = self.obiettivi.borrow_mut();
            if !stato.aperta {
                stato.aperta = true;
                stato.ricomincia();
            }
            stato.pagina = match pagina {
                "nuovo" => "nuovo",
                "archivio" => "archivio",
                _ => "attivi",
            };
        }
        self.obiettivi_testi();
        self.obiettivi_elenchi();
        self.obiettivi_frase();
        let o = ui.global::<Obiettivi>();
        o.set_aperta(true);
        ui.invoke_apri_obiettivi();
    }

    pub fn obiettivi_chiudi(&self) {
        self.obiettivi.borrow_mut().aperta = false;
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Obiettivi>().set_aperta(false);
            ui.invoke_riprendi_tasti();
        }
    }

    /// I testi fissi della finestra.
    pub(super) fn obiettivi_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let o = ui.global::<Obiettivi>();
        let l = self.lang.get();
        o.set_t_titolo(t(l, "Obiettivi", "Goals").into());
        o.set_t_chiudi(t(l, "Chiudi", "Close").into());
        o.set_t_voglio(t(l, "Voglio", "I want to").into());
        o.set_t_di(t(l, "di", "of").into());
        o.set_t_sotto(t(l, "sotto", "under").into());
        o.set_t_in(t(l, "in", "in").into());
        o.set_t_per(t(l, "per", "for").into());
        o.set_t_senza_dnf(t(l, "senza DNF", "without DNF").into());
        o.set_t_di_fila(t(l, "di fila", "in a row").into());
        o.set_t_crea(t(l, "Crea obiettivo", "Create goal").into());
        o.set_t_nuovo(t(l, "Nuovo obiettivo", "New goal").into());
        o.set_t_nessuno(t(l, "Nessun obiettivo in corso.", "No goals in progress.").into());
        o.set_t_archivio_vuoto(
            t(l, "L'archivio è vuoto: qui finiscono gli obiettivi raggiunti e quelli non raggiunti.", "The archive is empty: reached and missed goals end up here.")
                .into(),
        );
        o.set_t_archivia(t(l, "Archivia", "Archive").into());
        o.set_t_riprova(t(l, "Riprova", "Try again").into());
        o.set_t_elimina(t(l, "Elimina", "Delete").into());
    }

    /// Le schede della finestra: in corso (con raggiunti e non raggiunti) e archivio.
    pub(super) fn obiettivi_elenchi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let stato = self.obiettivi.borrow();
        if !stato.aperta {
            return;
        }
        let o = ui.global::<Obiettivi>();
        let l = self.lang.get();
        let tutti = self.core.borrow().goals();
        // in corso dal più nuovo; nell'archivio dal più nuovo
        let attivi: Vec<Obiettivo> = tutti.iter().rev().filter(|g| g.place != "archive").map(|g| riga_obiettivo(g, l)).collect();
        let archivio: Vec<Obiettivo> = tutti.iter().rev().filter(|g| g.place == "archive").map(|g| riga_obiettivo(g, l)).collect();
        let pagine = [
            ("attivi", if attivi.is_empty() { t(l, "In corso", "In progress") } else { format!("{} {}", t(l, "In corso", "In progress"), attivi.len()) }),
            ("nuovo", t(l, "Nuovo", "New")),
            ("archivio", t(l, "Archivio", "Archive")),
        ];
        o.set_voci_pagine(modello(pagine.iter().map(|(id, testo)| Voce { scelta: *id == stato.pagina, ..voce(id, testo) }).collect()));
        o.set_pagina(stato.pagina.into());
        stato.attivi.set_vec(attivi);
        o.set_attivi(ModelRc::from(stato.attivi.clone()));
        o.set_archivio(modello(archivio));
    }

    /// La frase come è adesso: testi delle scelte, menu, anteprima o il perché non si può.
    fn obiettivi_frase(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let o = ui.global::<Obiettivi>();
        let l = self.lang.get();
        let it = l == Lang::It;
        let s = self.obiettivi.borrow();
        let n = s.conto();
        o.set_passo(s.passo);

        // che cosa
        let scopi = [
            ("solves", t(l, "fare solve", "do solves")),
            ("under", t(l, "scendere sotto un tempo", "get under a time")),
            ("pb", t(l, "battere il mio PB", "beat my PB")),
        ];
        o.set_scopo(s.scopo.as_str().into());
        o.set_scopo_testo(scopi.iter().find(|(id, _)| *id == s.scopo).map_or_else(|| t(l, "che cosa?", "what?"), |(_, testo)| testo.clone()).into());
        o.set_voci_scopo(modello(scopi.iter().map(|(id, testo)| Voce { scelta: *id == s.scopo, ..voce(id, testo) }).collect()));

        // quante volte, singolo o media, il tempo
        let voci_stat = STAT.iter().map(|id| Voce { scelta: s.stat.as_deref() == Some(*id), ..voce(id, &nome_stat(l, id, n)) }).collect();
        o.set_voci_stat(modello(voci_stat));
        o.set_stat_vuota(s.stat.is_none());
        o.set_stat_testo(s.stat.as_deref().map_or_else(|| t(l, "singolo o media?", "single or average?"), |id| nome_stat(l, id, n)).into());
        o.set_quante(s.quante.as_str().into());
        let parola = match s.scopo.as_str() {
            "solves" => t(l, "solve", if n == 1 { "solve" } else { "solves" }),
            _ => t(l, if n == 1 { "volta" } else { "volte" }, if n == 1 { "time" } else { "times" }),
        };
        o.set_parola_quante(parola.into());
        o.set_bersaglio(s.bersaglio.as_str().into());
        o.set_senza_dnf(s.senza_dnf);
        o.set_di_fila(s.di_fila);
        o.set_mostra_di_fila(s.di_fila_possibile());

        // dove: l'evento, il set e il caso
        let mut voci_evento = Vec::new();
        if s.scopo == "solves" {
            voci_evento.push(Voce { scelta: s.evento.as_deref() == Some(""), ..voce(TUTTI, &t(l, "tutti gli eventi", "all events")) });
        }
        let mut gruppo_dato = false;
        for e in &self.eventi {
            let gruppo = if !e.wca && !gruppo_dato {
                gruppo_dato = true;
                crate::testi::non_wca(l)
            } else {
                String::new()
            };
            voci_evento.push(Voce { gruppo: gruppo.into(), evento: e.id.as_str().into(), scelta: s.evento.as_deref() == Some(e.id.as_str()), ..voce(&e.id, &e.nome) });
        }
        o.set_voci_evento(modello(voci_evento));
        o.set_evento_vuoto(s.evento.is_none());
        let evento_testo = match s.evento.as_deref() {
            None => t(l, "quale evento?", "which event?"),
            Some("") => t(l, "tutti gli eventi", "all events"),
            Some(id) => self.eventi.iter().find(|e| e.id == id).map_or_else(|| id.to_owned(), |e| e.nome.clone()),
        };
        o.set_evento_testo(evento_testo.into());
        let sets = s.evento.as_deref().filter(|e| !e.is_empty()).and_then(la_core::events::find_event).map(|e| e.training).unwrap_or_default();
        o.set_ha_set(!sets.is_empty());
        let normali = t(l, "sessioni normali", "normal sessions");
        let mut voci_set = vec![Voce { scelta: s.set.is_empty(), ..voce("", &normali) }];
        voci_set.extend(sets.iter().map(|id| Voce { scelta: s.set == *id, ..voce(id, &nome_set(id)) }));
        o.set_voci_set(modello(voci_set));
        o.set_set_testo(if s.set.is_empty() { normali.clone() } else { nome_set(&s.set) }.into());
        let set = CaseSet::from_name(&s.set).filter(|_| !sets.is_empty());
        o.set_ha_caso(set.is_some());
        let tutti_casi = t(l, "tutti i casi", "all cases");
        let mut voci_caso = vec![Voce { scelta: s.caso.is_empty(), ..voce("", &tutti_casi) }];
        if let Some(set) = set {
            let mut ultimo = "";
            for c in cases::cases_of(set) {
                let gruppo = c.group_text(it);
                let nuovo = gruppo != ultimo;
                ultimo = gruppo;
                voci_caso.push(Voce { gruppo: if nuovo { gruppo.into() } else { Default::default() }, scelta: s.caso == c.id, ..voce(&c.id, c.label(it)) });
            }
        }
        o.set_voci_caso(modello(voci_caso));
        let caso_testo = cases::find_case(&s.caso).map_or(tutti_casi, |c| c.label(it).to_owned());
        o.set_caso_testo(caso_testo.into());

        // quando
        let quando_id = if s.quando == "every" { s.unita.as_str() } else { s.quando.as_str() };
        let tempi = [
            ("ever", t(l, "senza scadenza", "no deadline")),
            ("within", t(l, "entro", "within")),
            ("day", t(l, "ogni giorno", "every day")),
            ("week", t(l, "ogni settimana", "every week")),
            ("month", t(l, "ogni mese", "every month")),
        ];
        o.set_quando(s.quando.as_str().into());
        o.set_quando_testo(tempi.iter().find(|(id, _)| *id == quando_id).map_or_else(|| t(l, "entro quando?", "by when?"), |(_, testo)| testo.clone()).into());
        o.set_voci_quando(modello(tempi.iter().map(|(id, testo)| Voce { scelta: *id == quando_id, ..voce(id, testo) }).collect()));
        let durata: i64 = s.durata.trim().parse().unwrap_or(0);
        o.set_durata(s.durata.as_str().into());
        o.set_unita_testo(parola_unita(l, &s.unita, durata).into());
        let unita = ["day", "week", "month"];
        o.set_voci_unita(modello(unita.iter().map(|id| Voce { scelta: *id == s.unita, ..voce(id, &parola_unita(l, id, durata)) }).collect()));

        // la frase intera, o il perché non si può
        let (anteprima, errore) = if s.passo < 4 {
            (String::new(), String::new())
        } else if s.scopo != "solves" && s.stat.is_none() {
            (String::new(), t(l, "Scegli il singolo o una media.", "Choose single or an average."))
        } else {
            match self.core.borrow().goal_preview(&s.modulo()) {
                Ok(frase) => (frase, String::new()),
                Err(e) => (String::new(), e),
            }
        };
        o.set_anteprima(anteprima.into());
        o.set_errore(errore.into());
    }

    /// Una scelta dentro la frase. Le parti già scelte restano finché hanno senso.
    pub fn obiettivi_scegli(&self, parte: &str, id: &str) {
        {
            let evento_aperto = self.info.borrow().as_ref().map(|i| i.event.clone());
            let mut s = self.obiettivi.borrow_mut();
            match parte {
                "scopo" if s.scopo != id => {
                    s.scopo = id.to_owned();
                    s.quante = quante_di(id).to_owned();
                    s.di_fila = false;
                    // un tempo o un PB valgono per un evento solo
                    if id != "solves" && s.evento.as_deref() == Some("") {
                        s.evento = evento_aperto;
                        s.set.clear();
                        s.caso.clear();
                    }
                    // la frase era già oltre: la scelta che manca si riempie da sé
                    if id != "solves" && s.stat.is_none() && s.passo >= 2 {
                        s.stat = Some("single".to_owned());
                    }
                    s.passo = s.passo.max(if id == "solves" || s.stat.is_some() { 2 } else { 1 });
                }
                "stat" => {
                    s.stat = Some(id.to_owned());
                    s.passo = s.passo.max(2);
                }
                "evento" => {
                    let evento = if id == TUTTI { String::new() } else { id.to_owned() };
                    if s.evento.as_deref() != Some(evento.as_str()) {
                        s.set.clear();
                        s.caso.clear();
                    }
                    s.evento = Some(evento);
                    s.passo = s.passo.max(3);
                }
                "set" => {
                    if s.set != id {
                        s.caso.clear();
                    }
                    s.set = id.to_owned();
                }
                "caso" => s.caso = id.to_owned(),
                "quando" => {
                    let (quando, unita) = match id {
                        "ever" => ("ever", ""),
                        "within" => ("within", if s.quando == "within" { s.unita.as_str() } else { "week" }),
                        unita => ("every", unita),
                    };
                    let unita = unita.to_owned();
                    if s.quando != quando || (quando == "every" && s.unita != unita) {
                        s.durata = durata_di(quando, &unita).to_owned();
                    }
                    s.quando = quando.to_owned();
                    s.unita = unita;
                    s.passo = s.passo.max(4);
                }
                "unita" => s.unita = id.to_owned(),
                _ => {}
            }
        }
        self.obiettivi_frase();
    }

    /// Un numero o un tempo scritto nella frase.
    pub fn obiettivi_scrivi(&self, parte: &str, testo: &str) {
        {
            let mut s = self.obiettivi.borrow_mut();
            match parte {
                "quante" => s.quante = testo.to_owned(),
                "bersaglio" => s.bersaglio = testo.to_owned(),
                "durata" => s.durata = testo.to_owned(),
                _ => return,
            }
        }
        self.obiettivi_frase();
    }

    /// "Senza DNF" e "di fila": di fila con le solve vuol dire anche senza DNF.
    pub fn obiettivi_spunta(&self, parte: &str) {
        {
            let mut s = self.obiettivi.borrow_mut();
            match parte {
                "dnf" => {
                    s.senza_dnf = !s.senza_dnf;
                    if !s.senza_dnf {
                        s.di_fila = false;
                    }
                }
                "fila" => {
                    s.di_fila = !s.di_fila;
                    if s.di_fila && s.scopo == "solves" {
                        s.senza_dnf = true;
                    }
                }
                _ => return,
            }
        }
        self.obiettivi_frase();
    }

    pub fn obiettivi_crea(&self) {
        let modulo = {
            let s = self.obiettivi.borrow();
            if s.passo < 4 || (s.scopo != "solves" && s.stat.is_none()) {
                return;
            }
            s.modulo()
        };
        let esito = self.core.borrow_mut().add_goal(&modulo);
        match esito {
            Ok(_) => {
                {
                    let mut s = self.obiettivi.borrow_mut();
                    s.ricomincia();
                    s.pagina = "attivi";
                }
                self.obiettivi_dopo();
            }
            Err(e) => {
                if let Some(ui) = self.ui.upgrade() {
                    ui.global::<Obiettivi>().set_errore(e.into());
                }
            }
        }
    }

    /// Dopo un obiettivo creato, archiviato, ripreso o eliminato: la finestra e "Il tuo spazio".
    fn obiettivi_dopo(&self) {
        self.obiettivi_elenchi();
        self.obiettivi_frase();
        self.spazio_obiettivi();
        self.profilo_rinfresca();
    }

    pub fn obiettivi_archivia(&self, id: &str) {
        if self.occupato() {
            return;
        }
        let esito = self.core.borrow_mut().archive_goal(id);
        self.prova(esito, |_| self.obiettivi_dopo());
    }

    /// "Riprova": di nuovo da adesso, con lo stesso tempo; si vede tra quelli in corso.
    pub fn obiettivi_riprova(&self, id: &str) {
        let esito = self.core.borrow_mut().restart_goal(id);
        self.prova(esito, |_| {
            self.obiettivi.borrow_mut().pagina = "attivi";
            self.obiettivi_dopo();
        });
    }

    pub fn obiettivi_elimina(&self, id: &str) {
        let l = self.lang.get();
        let Some(g) = self.core.borrow().goals().into_iter().find(|g| g.id == id) else { return };
        let domanda = Domanda {
            titolo: t(l, "Eliminare l'obiettivo?", "Delete the goal?").into(),
            testo: format!("{}  ·  {}. {}", g.title, g.scope, t(l, "Non si può annullare.", "This cannot be undone.")).into(),
            conferma: t(l, "Elimina", "Delete").into(),
            pericolo: true,
            ..Default::default()
        };
        self.chiedi(domanda, Attesa::EliminaObiettivo(id.to_owned()));
    }

    pub(super) fn obiettivi_elimina_ok(&self, id: &str) {
        let esito = self.core.borrow_mut().delete_goal(id);
        self.prova(esito, |_| self.obiettivi_dopo());
    }

    /// Ogni secondo, con la finestra aperta: il tempo che resta degli obiettivi in corso. Vero se
    /// uno è appena finito (allora si rifà tutto).
    pub(super) fn obiettivi_tick(&self) -> bool {
        let stato = self.obiettivi.borrow();
        if !stato.aperta || stato.pagina != "attivi" {
            return false;
        }
        let righe = &stato.attivi;
        for i in 0..righe.row_count() {
            let Some(mut r) = righe.row_data(i) else { continue };
            if r.stato != 0 {
                continue;
            }
            let Some(resto) = self.core.borrow().goal_countdown(&r.id) else { continue };
            if resto.is_empty() && !r.resto.is_empty() {
                return true;
            }
            if r.resto != resto.as_str() {
                r.resto = resto.into();
                righe.set_row_data(i, r);
            }
        }
        false
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn di_fila_solo_dove_ha_senso() {
        let mut s = StatoObiettivi { scopo: "solves".into(), quante: "1".into(), ..Default::default() };
        assert!(!s.di_fila_possibile(), "una volta sola");
        s.quante = "20".into();
        assert!(s.di_fila_possibile());
        s.scopo = "under".into();
        s.stat = Some("ao5".into());
        assert!(!s.di_fila_possibile(), "di fila solo i singoli");
        s.stat = Some("single".into());
        assert!(s.di_fila_possibile());
        s.scopo = "pb".into();
        assert!(!s.di_fila_possibile());
        // spento nel modulo anche se era acceso
        s.di_fila = true;
        assert!(!s.modulo().in_a_row);
    }

    #[test]
    fn modulo_della_frase() {
        let s = StatoObiettivi {
            scopo: "solves".into(),
            senza_dnf: true,
            quante: " 50 ".into(),
            evento: Some(String::new()),
            quando: "every".into(),
            unita: "day".into(),
            durata: "7".into(),
            ..Default::default()
        };
        let m = s.modulo();
        assert_eq!((m.aim.as_str(), m.count, m.event.as_str(), m.when.as_str(), m.unit.as_str(), m.span), ("clean", 50, "", "every", "day", 7));
        assert_eq!(StatoObiettivi { quante: "boh".into(), ..Default::default() }.modulo().count, 0);
        assert_eq!((durata_di("within", "week"), durata_di("every", "day"), durata_di("every", "month")), ("2", "7", "3"));
    }
}
