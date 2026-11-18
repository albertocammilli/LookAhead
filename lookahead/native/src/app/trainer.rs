//! L'Algorithm trainer nella schermata principale (`ui/trainer.slint`): il set e i suoi casi
//! nell'intestazione dei risultati, la tabella delle medie per caso al posto dei record, il caso
//! da fare in basso al centro e la finestra per scegliere i casi (`CasePicker.svelte`).
//! I dati vengono da `Core::training_info`; le regole sono quelle dell'app Tauri.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use la_app::core::{ScrambleInfo, TrainingInfo};
use la_core::model::Lang;
use la_puzzles::cases::CaseSet;
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::{App, modello, voce};
use crate::casi::{self, Forma};
use crate::i18n;
use crate::{RigaCaso, Sezione, Tessera, Trainer, Voce};

/// Oltre questi casi i gruppi della finestra partono chiusi (`BIG_SET` dell'app Python).
const SET_GRANDE: usize = 60;
const COLORI: [&str; 6] = ["white", "yellow", "green", "blue", "red", "orange"];
const ORDINI: [(&str, &str); 4] = [("deck", "pickDeck"), ("random", "pickRandom"), ("real", "pickReal"), ("adaptive", "pickAdaptive")];
/// La voce del menu dei set che torna al timer.
const AL_TIMER: &str = "__timer";
/// Lato dei disegni nella finestra e nella pillola del centro (pixel logici).
const LATO_TESSERA: f64 = 72.0;
const LATO_PILLOLA: f64 = 30.0;

/// Una parte della finestra: la chiave e i casi che contiene (per le caselle).
struct Parte {
    chiave: String,
    casi: Vec<String>,
    tessere: Option<Rc<VecModel<Tessera>>>,
}

#[derive(Default)]
pub struct StatoTrainer {
    info: Option<TrainingInfo>,
    /// La finestra è aperta: la scelta sta qui finché non si conferma.
    aperta: bool,
    scelti: HashSet<String>,
    /// I gruppi aperti nei set grandi.
    aperti: HashSet<String>,
    parti: Vec<Parte>,
    sezioni: Option<Rc<VecModel<Sezione>>>,
    /// Disegni dei casi già fatti, validi finché non cambiano colori e scala.
    disegni: HashMap<String, slint::Image>,
    chiave_disegni: String,
}

/// "−12%" è più veloce, "+8%" più lento; "-" = nessuno scarto.
fn segno(delta: &str) -> (bool, bool) {
    let veloce = delta.starts_with('−') || (delta.starts_with('-') && delta.len() > 1);
    (veloce, delta.starts_with('+'))
}

/// Quanti casi della parte: "3/8" se scelti solo in parte, altrimenti il totale.
fn conto(casi: &[String], scelti: &HashSet<String>) -> (String, i32) {
    let n = casi.iter().filter(|c| scelti.contains(*c)).count();
    let testo = if n > 0 && n < casi.len() { format!("{n}/{}", casi.len()) } else { casi.len().to_string() };
    let stato = if n == 0 { 0 } else if n < casi.len() { 1 } else { 2 };
    (testo, stato)
}

impl App {
    fn t(&self, chiave: &str) -> String {
        i18n::tr(self.lang.get(), chiave)
    }

    /// I testi fissi del trainer, nella lingua dell'interfaccia.
    pub(super) fn trainer_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let tr = ui.global::<Trainer>();
        tr.set_t_trainer(self.t("trainer").into());
        tr.set_t_casi(self.t("cases").into());
        tr.set_t_caso(self.t("caseLabel").into());
        tr.set_t_media_set(self.t("setMean").into());
        tr.set_t_veloce(self.t("fastest").into());
        tr.set_t_lento(self.t("slowest").into());
        tr.set_t_media(self.t("mean").into());
        tr.set_t_niente(self.t("noCaseTimes").into());
        tr.set_t_tutti(self.t("allCases").into());
        tr.set_t_nessuno(self.t("noCases").into());
        tr.set_t_ordine(self.t("pickOrder").into());
        tr.set_t_sopra(self.t("colorTop").into());
        tr.set_t_davanti(self.t("colorFront").into());
        tr.set_t_annulla(self.t("cancel").into());
        tr.set_t_allena(self.t("trainThese").into());
        tr.set_t_mostra(self.t("showCases").into());
        tr.set_t_chiudi(self.t("close").into());
        tr.set_t_nessun_set(self.t("trainerNone").into());
    }

    /// Facce e plastica dei disegni dei casi, con i colori scelti per l'allenamento.
    fn colori_casi(&self, facce: &str) -> (Vec<crate::puzzle::Rgb>, crate::puzzle::Rgb) {
        let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_default();
        self.colori_puzzle("cube3", &evento, facce)
    }

    fn scala(&self) -> f64 {
        self.ui.upgrade().map_or(1.0, |ui| ui.window().scale_factor() as f64)
    }

    /// Rilegge il trainer dal core: menu dei set, tabella dei casi e, se aperta, la finestra.
    pub(super) fn trainer(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let tr = ui.global::<Trainer>();
        let info = self.core.borrow_mut().training_info();
        tr.set_attivo(info.is_some());
        self.trainer_menu(info.as_ref());
        match &info {
            Some(i) => {
                tr.set_set(i.set_name.into());
                tr.set_conto(format!("{}/{}", i.selected, i.total).into());
                tr.set_media(i.baseline.as_str().into());
                tr.set_misurati(i18n::trf(self.lang.get(), "casesMeasured", &[&i.measured.to_string(), &i.total.to_string()]).into());
                let estremi = i.fastest.as_ref().zip(i.slowest.as_ref());
                tr.set_estremi(estremi.is_some());
                if let Some((v, l)) = estremi {
                    tr.set_veloce_nome(v.name.as_str().into());
                    tr.set_veloce_media(v.mean.as_str().into());
                    tr.set_veloce_delta(v.delta.as_str().into());
                    tr.set_lento_nome(l.name.as_str().into());
                    tr.set_lento_media(l.mean.as_str().into());
                    tr.set_lento_delta(l.delta.as_str().into());
                }
                let righe: Vec<RigaCaso> = i
                    .groups
                    .iter()
                    .flat_map(|g| &g.subs)
                    .flat_map(|s| &s.cases)
                    .filter(|c| c.count > 0)
                    .map(|c| {
                        let (veloce, lento) = segno(&c.delta);
                        RigaCaso {
                            etichetta: c.label.as_str().into(),
                            nome: c.name.as_str().into(),
                            media: c.mean.as_str().into(),
                            delta: c.delta.as_str().into(),
                            n: c.count.to_string().into(),
                            dnf: if c.dnf > 0 { c.dnf.to_string().into() } else { Default::default() },
                            veloce,
                            lento,
                        }
                    })
                    .collect();
                tr.set_righe(modello(righe));
            }
            None => {
                tr.set_righe(modello(Vec::new()));
                tr.set_caso(Default::default());
            }
        }
        let aperta = {
            let mut stato = self.trainer.borrow_mut();
            stato.info = info;
            // la finestra si chiude se la sessione non è più di allenamento
            if stato.info.is_none() {
                stato.aperta = false;
            }
            stato.aperta
        };
        if aperta {
            self.casi_costruisci();
        } else {
            tr.set_aperta(false);
        }
    }

    /// Il menu dei set dell'evento (nell'allenamento con la spunta e "Torna al timer").
    fn trainer_menu(&self, info: Option<&TrainingInfo>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let tr = ui.global::<Trainer>();
        let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_default();
        let sets = la_core::events::find_event(&evento).map(|e| e.training).unwrap_or_default();
        tr.set_ha_set(!sets.is_empty());
        let nome = |s: &str| CaseSet::from_name(s).map_or_else(|| s.to_uppercase(), |c| c.name().to_owned());
        let mut voci: Vec<Voce> =
            sets.iter().map(|s| Voce { scelta: info.is_some_and(|i| i.set == *s), ..voce(s, &nome(s)) }).collect();
        if info.is_some() {
            voci.push(Voce { separatore: true, ..voce("", "") });
            voci.push(Voce { icona: "timer".into(), ..voce(AL_TIMER, &self.t("backToTimer")) });
        }
        tr.set_voci_set(modello(voci));
    }

    /// Il caso da fare, sotto il tempo: nome e disegno (dallo scramble mostrato).
    pub(super) fn trainer_caso(&self, s: &ScrambleInfo) {
        let Some(ui) = self.ui.upgrade() else { return };
        let tr = ui.global::<Trainer>();
        if s.case_name.is_empty() || s.faces.is_empty() {
            tr.set_caso(Default::default());
            tr.set_disegno(Default::default());
            return;
        }
        tr.set_caso(s.case_name.as_str().into());
        let (facce, corpo) = self.colori_casi(&s.faces);
        let px = (LATO_PILLOLA * self.scala()).round() as u32;
        let forma = Forma { vista: s.case_view, lato: s.case_size, giri: s.case_rings };
        let immagine = casi::disegna(&s.case_cells, forma, &facce, corpo, px).map(|pm| casi::immagine(&pm)).unwrap_or_default();
        tr.set_disegno(immagine);
    }

    /// Un set scelto dal menu (o "Torna al timer").
    pub fn scegli_set(&self, id: &str) {
        if self.occupato() {
            return;
        }
        let esito = if id == AL_TIMER {
            let evento = self.info.borrow().as_ref().map(|i| i.event.clone()).unwrap_or_default();
            self.core.borrow_mut().select_event(&evento)
        } else {
            self.core.borrow_mut().open_training(id)
        };
        self.prova(esito, |s| self.sessione(s));
    }

    // -- finestra dei casi ------------------------------------------------------------------------

    pub fn casi_apri(&self) {
        if self.occupato() {
            return;
        }
        {
            let mut stato = self.trainer.borrow_mut();
            let Some(info) = &stato.info else { return };
            let scelti: HashSet<String> =
                info.groups.iter().flat_map(|g| &g.subs).flat_map(|s| &s.cases).filter(|c| c.selected).map(|c| c.id.clone()).collect();
            stato.scelti = scelti;
            stato.aperti.clear();
            stato.aperta = true;
        }
        self.casi_costruisci();
    }

    pub fn casi_chiudi(&self) {
        self.trainer.borrow_mut().aperta = false;
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Trainer>().set_aperta(false);
            ui.invoke_riprendi_tasti();
        }
    }

    pub fn casi_conferma(&self) {
        let ids: Vec<String> = {
            let stato = self.trainer.borrow();
            let Some(info) = &stato.info else { return };
            info.groups.iter().flat_map(|g| &g.subs).flat_map(|s| &s.cases).filter(|c| stato.scelti.contains(&c.id)).map(|c| c.id.clone()).collect()
        };
        if ids.is_empty() {
            return;
        }
        let esito = self.core.borrow_mut().set_training_cases(&ids);
        self.prova(esito, |s| {
            self.trainer.borrow_mut().aperta = false;
            self.sessione(s);
            self.casi_chiudi();
        });
    }

    /// Tutti i casi del set, o nessuno.
    pub fn casi_tutti(&self, tutti: bool) {
        {
            let mut stato = self.trainer.borrow_mut();
            let tutti_i_casi: Vec<String> = stato.parti.iter().flat_map(|p| p.casi.iter().cloned()).collect();
            if tutti {
                stato.scelti.extend(tutti_i_casi);
            } else {
                stato.scelti.clear();
            }
        }
        self.casi_aggiorna();
    }

    /// Un clic sulla casella di un gruppo: tutti i suoi casi, a meno che ci siano già tutti.
    pub fn casi_sezione(&self, chiave: &str) {
        {
            let mut stato = self.trainer.borrow_mut();
            let Some(casi) = stato.parti.iter().find(|p| p.chiave == chiave).map(|p| p.casi.clone()) else { return };
            let tutti = casi.iter().all(|c| stato.scelti.contains(c));
            for c in casi {
                if tutti {
                    stato.scelti.remove(&c);
                } else {
                    stato.scelti.insert(c);
                }
            }
        }
        self.casi_aggiorna();
    }

    pub fn casi_tessera(&self, id: &str) {
        {
            let mut stato = self.trainer.borrow_mut();
            if !stato.scelti.remove(id) {
                stato.scelti.insert(id.to_owned());
            }
        }
        self.casi_aggiorna();
    }

    /// Apre o chiude un gruppo di un set grande.
    pub fn casi_apri_sezione(&self, chiave: &str) {
        {
            let mut stato = self.trainer.borrow_mut();
            if !stato.aperti.remove(chiave) {
                stato.aperti.insert(chiave.to_owned());
            }
        }
        self.casi_costruisci();
    }

    /// Ordine dei casi o colori con cui si tiene il cubo: si salvano subito, poi si rileggono
    /// disegni e scramble (`setTrainingSetting`).
    pub fn casi_opzione(&self, chiave: &str, valore: &str) {
        self.imposta(chiave, Value::from(valore));
        // `imposta` rilegge la sessione solo se lo scramble cambia: qui servono comunque i colori
        self.trainer();
    }

    /// Ricostruisce le parti della finestra (gruppi aperti, disegni) dalla scelta di adesso.
    fn casi_costruisci(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let tr = ui.global::<Trainer>();
        let lang = self.lang.get();
        let Some(info) = self.trainer.borrow().info.clone() else {
            tr.set_aperta(false);
            return;
        };
        // i disegni restano validi finché non cambiano colori, facce e scala
        let (facce, corpo) = self.colori_casi(&info.faces);
        let scala = self.scala();
        let chiave = format!("{}|{:?}|{:?}|{scala}", info.faces, facce, corpo);
        let px = (LATO_TESSERA * scala).round() as u32;
        let forma = Forma { vista: info.view, lato: info.size, giri: info.rings };
        let mut stato = self.trainer.borrow_mut();
        if stato.chiave_disegni != chiave {
            stato.disegni.clear();
            stato.chiave_disegni = chiave;
        }
        let grande = info.total > SET_GRANDE;
        let misurato = info.groups.iter().flat_map(|g| &g.subs).flat_map(|s| &s.cases).any(|c| c.count > 0);
        let mut parti = Vec::new();
        let mut sezioni = Vec::new();
        let StatoTrainer { scelti, aperti, disegni, .. } = &mut *stato;
        let mut tessere = |casi: &[la_app::core::CaseItem]| -> Rc<VecModel<Tessera>> {
            let v: Vec<Tessera> = casi
                .iter()
                .map(|c| {
                    let disegno = disegni
                        .entry(c.id.clone())
                        .or_insert_with(|| casi::disegna(&c.cells, forma, &facce, corpo, px).map(|pm| casi::immagine(&pm)).unwrap_or_default())
                        .clone();
                    Tessera {
                        id: c.id.as_str().into(),
                        nome: c.name.as_str().into(),
                        alg: c.alg.as_str().into(),
                        stat: if !misurato { Default::default() } else if c.count > 0 { format!("{} · {}", c.count, c.mean).into() } else { " ".into() },
                        disegno,
                        scelto: scelti.contains(&c.id),
                    }
                })
                .collect();
            Rc::new(VecModel::from(v))
        };
        for (gi, g) in info.groups.iter().enumerate() {
            let chiave_g = format!("g{gi}");
            let casi_g: Vec<String> = g.subs.iter().flat_map(|s| &s.cases).map(|c| c.id.clone()).collect();
            let aperta = !grande || aperti.contains(&chiave_g);
            let (conto_g, stato_g) = conto(&casi_g, scelti);
            // un gruppo senza sottogruppi tiene i suoi casi; altrimenti ogni sottogruppo ha i suoi
            let da_solo = g.subs.len() == 1;
            let t = (aperta && da_solo).then(|| tessere(&g.subs[0].cases));
            sezioni.push(Sezione {
                chiave: chiave_g.as_str().into(),
                nome: g.name.as_str().into(),
                conto: conto_g.into(),
                stato: stato_g,
                testa: true,
                sotto: false,
                apribile: grande,
                aperta,
                linea: gi > 0,
                tessere: t.clone().map(ModelRc::from).unwrap_or_default(),
            });
            parti.push(Parte { chiave: chiave_g, casi: casi_g, tessere: t });
            if aperta && !da_solo {
                for (si, s) in g.subs.iter().enumerate() {
                    let chiave_s = format!("g{gi}s{si}");
                    let casi_s: Vec<String> = s.cases.iter().map(|c| c.id.clone()).collect();
                    let (conto_s, stato_s) = conto(&casi_s, scelti);
                    let t = tessere(&s.cases);
                    sezioni.push(Sezione {
                        chiave: chiave_s.as_str().into(),
                        nome: s.name.as_str().into(),
                        conto: conto_s.into(),
                        stato: stato_s,
                        testa: !s.name.is_empty(),
                        sotto: true,
                        apribile: false,
                        aperta: true,
                        linea: false,
                        tessere: ModelRc::from(t.clone()),
                    });
                    parti.push(Parte { chiave: chiave_s, casi: casi_s, tessere: Some(t) });
                }
            }
        }
        let modello_sezioni = Rc::new(VecModel::from(sezioni));
        stato.parti = parti;
        stato.sezioni = Some(modello_sezioni.clone());
        drop(stato);
        tr.set_sezioni(ModelRc::from(modello_sezioni));
        tr.set_titolo(i18n::trf(lang, "casesTitle", &[info.set_name]).into());
        let colore = |c: &str| self.t(&format!("color_{c}"));
        let ordine = ORDINI.iter().find(|(id, _)| *id == info.pick).map_or(info.pick.clone(), |(_, k)| self.t(k));
        tr.set_ordine(ordine.into());
        tr.set_voci_ordine(modello(ORDINI.iter().map(|(id, k)| Voce { scelta: *id == info.pick, ..voce(id, &self.t(k)) }).collect()));
        tr.set_sopra(colore(&info.top).into());
        tr.set_voci_sopra(modello(COLORI.iter().map(|c| Voce { scelta: *c == info.top, ..voce(c, &colore(c)) }).collect()));
        tr.set_davanti(colore(&info.front).into());
        tr.set_voci_davanti(modello(info.fronts.iter().map(|c| Voce { scelta: *c == info.front, ..voce(c, &colore(c)) }).collect()));
        self.casi_conto(lang);
        tr.set_aperta(true);
    }

    /// Dopo un clic: caselle, tessere e conto, senza rifare i disegni.
    fn casi_aggiorna(&self) {
        let stato = self.trainer.borrow();
        if let Some(sezioni) = &stato.sezioni {
            for (i, parte) in stato.parti.iter().enumerate() {
                let Some(mut s) = sezioni.row_data(i) else { continue };
                let (testo, n) = conto(&parte.casi, &stato.scelti);
                if s.stato != n || s.conto.as_str() != testo {
                    s.stato = n;
                    s.conto = testo.into();
                    sezioni.set_row_data(i, s);
                }
                if let Some(tessere) = &parte.tessere {
                    for k in 0..tessere.row_count() {
                        let Some(mut t) = tessere.row_data(k) else { continue };
                        let scelto = stato.scelti.contains(t.id.as_str());
                        if t.scelto != scelto {
                            t.scelto = scelto;
                            tessere.set_row_data(k, t);
                        }
                    }
                }
            }
        }
        drop(stato);
        self.casi_conto(self.lang.get());
    }

    fn casi_conto(&self, lang: Lang) {
        let Some(ui) = self.ui.upgrade() else { return };
        let n = self.trainer.borrow().scelti.len();
        let tr = ui.global::<Trainer>();
        tr.set_scelti(i18n::trf(lang, if n == 1 { "caseChosen" } else { "casesChosen" }, &[&n.to_string()]).into());
        tr.set_nessuno_scelto(n == 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segni_e_conti() {
        assert_eq!(segno("−12%"), (true, false));
        assert_eq!(segno("+8%"), (false, true));
        assert_eq!(segno("-"), (false, false));
        let casi: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        let mut scelti = HashSet::new();
        assert_eq!(conto(&casi, &scelti), ("3".to_owned(), 0));
        scelti.insert("b".to_owned());
        assert_eq!(conto(&casi, &scelti), ("1/3".to_owned(), 1));
        scelti.extend(["a", "c"].map(String::from));
        assert_eq!(conto(&casi, &scelti), ("3".to_owned(), 2));
    }
}
