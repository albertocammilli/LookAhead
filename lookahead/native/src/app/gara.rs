//! La gara (`ui/gara.slint`): preparazione del turno, tentativi da confermare come con il
//! giudice, scramble di riserva, abbandono, foglio del risultato (immagine, PNG, PDF) e storico.
//! Le regole sono quelle di `RoundDialogs.svelte` e della parte del turno di `app.svelte.ts`
//! dell'app Tauri; i dati vengono da `Core` (`round_*`).
//!
//! Durante il turno lo scramble, il puzzle e il tempo a riposo della schermata principale sono
//! quelli del turno; finito o abbandonato il turno tornano quelli della sessione.

use la_app::core::{RoundDefaults, RoundSetup, RoundSummary, RoundView};
use slint::ComponentHandle;

use super::{App, Attesa, adatta_scramble, modello, sull_app, voce};
use crate::foglio::{self, Caratteri, Etichette};
use crate::i18n::{tr, trf};
use crate::{Dati, Domanda, Gara, RigaGara, TentativoG, Voce, sistema, testi};

/// Larghezza massima del foglio nella finestra (pixel logici): l'immagine si disegna a questa
/// misura per la scala dello schermo.
const FOGLIO_LARGO: f32 = 460.0;

/// I campi della preparazione, come li ha scritti l'utente.
#[derive(Default)]
struct Modulo {
    event: String,
    cutoff: String,
    limit: String,
    name: String,
    round_name: String,
    competitor: String,
    group: String,
    competitor_id: String,
    target: String,
}

impl Modulo {
    fn setup(&self) -> RoundSetup {
        RoundSetup {
            event: self.event.clone(),
            cutoff: self.cutoff.clone(),
            limit: self.limit.clone(),
            name: self.name.clone(),
            round_name: self.round_name.clone(),
            competitor: self.competitor.clone(),
            group: self.group.clone(),
            competitor_id: self.competitor_id.clone(),
            target: self.target.clone(),
        }
    }

    /// "Gara di casa · Primo turno · Alberto": accanto a "Gara e concorrente" chiuso.
    fn riassunto(&self) -> String {
        [&self.name, &self.round_name, &self.competitor].into_iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

#[derive(Default)]
pub struct StatoGara {
    modulo: Modulo,
    predefiniti: Option<RoundDefaults>,
    dettagli: bool,
    errore: String,
    /// Il turno in corso (l'ultima vista avuta dal core).
    turno: Option<RoundView>,
    /// Il foglio mostrato e se è stato aperto dallo storico ("Indietro" ci torna).
    foglio: Option<RoundSummary>,
    dal_storico: bool,
    storico: Vec<RoundSummary>,
    /// I caratteri del foglio, cercati una volta sola (`None` dentro: non trovati).
    caratteri: Option<Option<Caratteri>>,
    /// La finestra dei file di Windows è aperta.
    salvataggio: bool,
}

/// La riga quieta dei tentativi: i risultati fatti, quello da fare acceso (con la riserva:
/// "E1"), poi i numeri di quelli che mancano.
fn tentativi(v: &RoundView) -> Vec<TentativoG> {
    let fatti = v.results.len();
    (0..v.total)
        .map(|i| match i.cmp(&fatti) {
            std::cmp::Ordering::Less => TentativoG { testo: v.results[i].as_str().into(), fatto: true, attuale: false },
            std::cmp::Ordering::Equal => TentativoG { testo: v.label.as_str().into(), fatto: false, attuale: true },
            std::cmp::Ordering::Greater => TentativoG { testo: (i + 1).to_string().into(), fatto: false, attuale: false },
        })
        .collect()
}

impl App {
    /// C'è un turno in corso.
    pub fn gara_attiva(&self) -> bool {
        self.gara.borrow().turno.is_some()
    }

    /// L'evento del turno in corso (il puzzle accanto al tempo è il suo).
    pub(super) fn gara_evento(&self) -> Option<String> {
        self.gara.borrow().turno.as_ref().map(|v| v.event.clone())
    }

    /// I testi fissi della gara, nella lingua dell'interfaccia.
    pub(super) fn gara_testi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = ui.global::<Gara>();
        let l = self.lang.get();
        let t = |k: &str| -> slint::SharedString { tr(l, k).into() };
        g.set_t_nuova(t("roundNew"));
        g.set_t_evento(t("event"));
        g.set_t_cutoff("Cutoff".into());
        g.set_t_limite(t("roundLimit"));
        g.set_t_limite_nota(t("roundLimitHint"));
        g.set_t_obiettivo(t("roundTarget"));
        g.set_t_obiettivo_nota(t("roundTargetHint"));
        g.set_t_chi(t("roundWho"));
        g.set_t_gara(t("competition"));
        g.set_t_turno(t("roundRound"));
        g.set_t_concorrente(t("roundCompetitor"));
        g.set_t_gruppo(t("roundGroup"));
        g.set_t_id(t("roundId"));
        g.set_t_facoltativo(t("optional"));
        g.set_t_nessuno(t("roundNone"));
        g.set_t_come(t("roundHow"));
        g.set_t_storico(t("roundHistory"));
        g.set_t_storico_vuoto(t("roundHistoryEmpty"));
        g.set_t_annulla(t("cancel"));
        g.set_t_inizia(t("roundStart"));
        g.set_t_giudice(t("roundJudge"));
        g.set_t_nessuna_pen(t("roundNoPenalty"));
        g.set_t_conferma(t("confirm"));
        g.set_t_copia(t("copyText"));
        g.set_t_salva(t("roundSaveSheet"));
        g.set_t_indietro(t("back"));
        g.set_t_chiudi(t("close"));
        g.set_t_apri_foglio(t("roundOpenSheet"));
        g.set_t_elimina(t("delete"));
        g.set_t_data(t("date"));
        g.set_t_migliore(t("best"));
        g.set_t_media(t("average"));
        g.set_t_abbandona(t("roundQuitDo"));
        g.set_t_abbandona_gara(t("roundQuit"));
    }

    // -- la finestra ------------------------------------------------------------------------------

    fn gara_mostra(&self, finestra: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = ui.global::<Gara>();
        g.set_finestra(finestra.into());
        g.set_aperta(true);
        ui.invoke_apri_gara();
    }

    /// Chiude la finestra (la conferma del tentativo non si chiude: va confermata).
    pub fn gara_chiudi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = ui.global::<Gara>();
        if g.get_finestra() == "tentativo" && g.get_aperta() {
            return;
        }
        self.gara_nascondi();
    }

    fn gara_nascondi(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.global::<Gara>().set_aperta(false);
        {
            let mut g = self.gara.borrow_mut();
            g.foglio = None;
            g.dal_storico = false;
            g.errore.clear();
        }
        ui.invoke_riprendi_tasti();
    }

    // -- preparazione -----------------------------------------------------------------------------

    /// Il pulsante Gara: la preparazione del turno per l'evento della sessione aperta.
    pub fn gara_apri(&self) {
        if self.occupato() || self.gara_attiva() {
            return;
        }
        let Some(evento) = self.info.borrow().as_ref().map(|i| i.event.clone()) else { return };
        // La gara a tempo non copre ancora l'FMC (a mosse): propone il 3x3.
        let evento = if la_core::events::get_event(&evento).scoring == la_core::events::EventScoring::Moves {
            "333".to_owned()
        } else {
            evento
        };
        {
            // nome della gara e del turno ripartono da quelli proposti, il resto resta
            let l = self.lang.get();
            let mut g = self.gara.borrow_mut();
            g.modulo.name = tr(l, "roundNameDefault");
            g.modulo.round_name = tr(l, "roundRoundDefault");
            g.dettagli = false;
            g.errore.clear();
            g.foglio = None;
            g.dal_storico = false;
        }
        if self.gara_evento_carica(&evento) {
            self.gara_mostra("prepara");
        }
    }

    /// Un altro evento nella preparazione: cutoff e limite proposti per quello.
    pub fn gara_scegli_evento(&self, id: &str) {
        self.gara_evento_carica(id);
    }

    fn gara_evento_carica(&self, evento: &str) -> bool {
        let esito = self.core.borrow().round_defaults(evento);
        match esito {
            Ok(d) => {
                {
                    let mut g = self.gara.borrow_mut();
                    g.modulo.event = d.event.clone();
                    g.modulo.cutoff = d.cutoff.clone();
                    g.modulo.limit = d.limit.clone();
                    // il nome del profilo è la proposta per il concorrente, finché non se ne
                    // scrive un altro
                    if g.modulo.competitor.trim().is_empty() {
                        g.modulo.competitor = d.competitor.clone();
                    }
                    g.predefiniti = Some(d);
                }
                self.gara_modulo();
                true
            }
            Err(e) => {
                self.errore(e);
                false
            }
        }
    }

    /// Scrive la preparazione nell'interfaccia; le caselle ripartono dai valori (`giro`).
    pub fn gara_modulo(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let gr = ui.global::<Gara>();
        let l = self.lang.get();
        let g = self.gara.borrow();
        let Some(d) = g.predefiniti.as_ref() else { return };
        let m = &g.modulo;
        let ao5 = d.format == "ao5";
        let mo3 = d.format == "mo3";
        gr.set_p_sotto(
            if mo3 {
                testi::t(l, "Media di 3 (WCA)", "Mean of 3 (WCA)")
            } else {
                tr(l, if ao5 { "roundFormatAo5" } else { "roundFormatBo3" })
            }
            .into(),
        );
        let nome = self.eventi.iter().find(|e| e.id == m.event).map_or_else(|| m.event.clone(), |e| e.nome.clone());
        gr.set_p_evento(m.event.as_str().into());
        gr.set_p_evento_nome(nome.into());
        let mut gruppo_dato = false;
        let eventi: Vec<Voce> = self
            .eventi
            .iter()
            .filter(|e| la_core::events::get_event(&e.id).scoring == la_core::events::EventScoring::Time)
            .map(|e| {
                let gruppo = if !e.wca && !gruppo_dato {
                    gruppo_dato = true;
                    testi::non_wca(l)
                } else {
                    String::new()
                };
                Voce { gruppo: gruppo.into(), evento: e.id.as_str().into(), scelta: e.id == m.event, ..voce(&e.id, &e.nome) }
            })
            .collect();
        gr.set_p_eventi(modello(eventi));
        gr.set_p_cutoff(m.cutoff.as_str().into());
        gr.set_p_cutoff_nota(
            if d.cutoff_attempts > 1 { trf(l, "roundCutoffHintMany", &[&d.cutoff_attempts.to_string()]) } else { tr(l, "roundCutoffHintOne") }.into(),
        );
        gr.set_p_limite(m.limit.as_str().into());
        gr.set_p_media(ao5);
        gr.set_p_obiettivo(m.target.as_str().into());
        gr.set_p_obiettivo_segnaposto(if d.target_hint.is_empty() { "12.00" } else { d.target_hint.as_str() }.into());
        gr.set_p_dettagli(g.dettagli);
        gr.set_p_riassunto(m.riassunto().into());
        gr.set_p_nome(m.name.as_str().into());
        gr.set_p_turno(m.round_name.as_str().into());
        gr.set_p_concorrente(m.competitor.as_str().into());
        gr.set_p_gruppo(m.group.as_str().into());
        gr.set_p_id(m.competitor_id.as_str().into());
        gr.set_p_errore(g.errore.as_str().into());
        gr.set_giro(gr.get_giro().wrapping_add(1));
    }

    /// Una casella della preparazione cambiata: il valore resta qui fino a "Inizia".
    pub fn gara_campo(&self, chiave: &str, testo: &str) {
        let mut g = self.gara.borrow_mut();
        let m = &mut g.modulo;
        let campo = match chiave {
            "cutoff" => &mut m.cutoff,
            "limit" => &mut m.limit,
            "target" => &mut m.target,
            "name" => &mut m.name,
            "round_name" => &mut m.round_name,
            "competitor" => &mut m.competitor,
            "group" => &mut m.group,
            "competitor_id" => &mut m.competitor_id,
            _ => return,
        };
        *campo = testo.to_owned();
    }

    /// Apre o chiude "Gara e concorrente".
    pub fn gara_dettagli(&self) {
        {
            let mut g = self.gara.borrow_mut();
            g.dettagli = !g.dettagli;
        }
        // le caselle che ricompaiono riprendono quello che c'era scritto
        self.gara_modulo();
    }

    /// "Inizia": il turno parte con l'ispezione obbligatoria (tranne i blindfolded).
    pub fn gara_inizia(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.global::<Gara>().get_finestra() != "prepara" || self.occupato() {
            return;
        }
        let setup = self.gara.borrow().modulo.setup();
        let esito = self.core.borrow_mut().start_round(&setup);
        match esito {
            Ok(v) => {
                self.gara_nascondi();
                self.gara_turno(Some(v));
            }
            Err(e) => {
                self.gara.borrow_mut().errore = e.clone();
                ui.global::<Gara>().set_p_errore(e.into());
            }
        }
    }

    // -- il turno in corso ------------------------------------------------------------------------

    /// Il turno com'è adesso (`None`: finito o abbandonato, torna la sessione).
    fn gara_turno(&self, v: Option<RoundView>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let gr = ui.global::<Gara>();
        let d = ui.global::<Dati>();
        let l = self.lang.get();
        let Some(v) = v else {
            let c_era = self.gara.borrow_mut().turno.take().is_some();
            gr.set_attiva(false);
            if c_era {
                // scramble, puzzle e tempo della sessione
                let s = self.core.borrow_mut().session_state();
                self.sessione(s);
            }
            return;
        };
        gr.set_attiva(true);
        gr.set_tentativi(modello(tentativi(&v)));
        gr.set_stima(if v.bpa.is_empty() { String::new() } else { format!("BPA {} · WPA {}", v.bpa, v.wpa) }.into());
        let serve = v.needed.as_ref().map_or_else(String::new, |n| match n.kind {
            "below" => trf(l, "roundNeedBelow", &[&n.target, &n.time]),
            "anything" => trf(l, "roundNeedAnything", &[&n.target]),
            _ => trf(l, "roundNeedImpossible", &[&n.target]),
        });
        gr.set_serve(serve.into());
        let mut regole = vec![v.event_name.to_owned()];
        if !v.cutoff.is_empty() {
            regole.push(trf(l, "roundCutoff", &[&v.cutoff]));
        }
        if !v.limit.is_empty() {
            regole.push(trf(l, "roundLimitShort", &[&v.limit]));
        }
        gr.set_regole(regole.join(" · ").into());
        gr.set_riserve(v.extras_left as i32);
        gr.set_t_riserva(format!("{} · {}", tr(l, "roundExtraTitle"), v.extras_left).into());
        // lo scramble del tentativo e il puzzle dell'evento del turno
        let cambia_scramble = self.gara.borrow().turno.as_ref().is_none_or(|t| t.scramble != v.scramble || t.event != v.event);
        d.set_scramble(v.scramble.as_str().into());
        d.set_scramble_righe(adatta_scramble(&v.scramble));
        d.set_scramble_precedente(false);
        let pendente = v.pending.is_some();
        let ultimo = v.results.last().cloned();
        let scramble = v.scramble.clone();
        self.gara.borrow_mut().turno = Some(v);
        if cambia_scramble {
            self.cubo_scramble(&scramble, "");
        }
        // a riposo l'ultimo risultato o lo zero (il core lo sa ma non lo manda); con un tentativo
        // da confermare resta il tempo appena fatto
        if !pendente {
            let zero = if self.core.borrow().settings().bool("millis") { "0.000" } else { "0.00" };
            d.set_tempo(ultimo.unwrap_or_else(|| zero.to_owned()).into());
            self.colora_tempo("timer_idle");
            d.set_alone(slint::Color::default());
            self.tempo();
        }
    }

    /// Il timer è tornato a riposo: se c'è un tempo appena fatto, va confermato.
    pub(super) fn gara_dopo_timer(&self) {
        if !self.gara_attiva() {
            return;
        }
        let v = self.core.borrow().round_view();
        if let Some(v) = v.filter(|v| v.pending.is_some()) {
            self.gara_tentativo(v);
        }
    }

    /// La conferma del tentativo, come con il giudice: tempo, penalità, nota.
    pub(super) fn gara_tentativo(&self, v: RoundView) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some(p) = v.pending.clone() else { return };
        let gr = ui.global::<Gara>();
        let l = self.lang.get();
        gr.set_c_titolo(trf(l, "roundAttemptOf", &[&v.label, &v.total.to_string()]).into());
        gr.set_c_tempo(p.time.as_str().into());
        gr.set_c_dnf(p.time == "DNF");
        let mut nota = Vec::new();
        if p.over_limit {
            nota.push(tr(l, "roundOverLimit"));
        }
        if p.raw.is_empty() {
            nota.push(tr(l, "roundNoTime"));
        } else if p.pen != -1 {
            nota.push(format!("{} {}", tr(l, "rawTime"), p.raw));
        }
        gr.set_c_nota(nota.join(" ").into());
        gr.set_c_grezzo(!p.raw.is_empty());
        gr.set_c_indice(match p.pen {
            2000 => 1,
            -1 => 2,
            _ => 0,
        });
        self.gara_turno(Some(v));
        if !(gr.get_aperta() && gr.get_finestra() == "tentativo") {
            self.gara_mostra("tentativo");
        }
    }

    pub fn gara_penalita(&self, codice: &str) {
        let Ok(codice) = codice.parse::<i64>() else { return };
        let esito = self.core.borrow_mut().round_penalty(codice);
        self.prova(esito, |v| self.gara_tentativo(v));
    }

    /// Conferma il tentativo; a turno finito il risultato va nello storico e si apre il foglio.
    pub fn gara_conferma(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.global::<Gara>().get_finestra() != "tentativo" {
            return;
        }
        let esito = self.core.borrow_mut().round_confirm();
        self.prova(esito, |(vista, risultato)| {
            ui.global::<Gara>().set_aperta(false);
            match risultato {
                Some(r) => {
                    self.gara_turno(None);
                    self.gara_foglio(r, false);
                }
                None => {
                    self.gara_turno(vista);
                    ui.invoke_riprendi_tasti();
                }
            }
        });
    }

    /// "Scramble sbagliato": il tentativo si rifà con uno scramble di riserva.
    pub fn gara_riserva(&self) {
        if self.occupato() {
            return;
        }
        let Some(rimaste) = self.gara.borrow().turno.as_ref().map(|v| v.extras_left) else { return };
        if rimaste == 0 {
            return;
        }
        let l = self.lang.get();
        let domanda = Domanda {
            titolo: tr(l, "roundExtraTitle").into(),
            testo: trf(l, "roundExtraAsk", &[&rimaste.to_string()]).into(),
            conferma: tr(l, "roundExtraDo").into(),
            ..Default::default()
        };
        self.chiedi(domanda, Attesa::GaraRiserva);
    }

    pub(super) fn gara_riserva_ok(&self) {
        let esito = self.core.borrow_mut().round_extra();
        self.prova(esito, |v| self.gara_turno(Some(v)));
    }

    /// Abbandona il turno e torna al timer: se ci sono tentativi fatti, prima chiede.
    pub fn gara_abbandona(&self) {
        if self.occupato() {
            return;
        }
        let fatti = self.gara.borrow().turno.as_ref().map(|v| !v.results.is_empty() || v.pending.is_some());
        match fatti {
            None => {}
            Some(false) => self.gara_abbandona_ok(),
            Some(true) => {
                let l = self.lang.get();
                let domanda = Domanda {
                    titolo: tr(l, "roundQuit").into(),
                    testo: tr(l, "roundQuitAsk").into(),
                    conferma: tr(l, "roundQuitDo").into(),
                    pericolo: true,
                    ..Default::default()
                };
                self.chiedi(domanda, Attesa::GaraAbbandona);
            }
        }
    }

    pub(super) fn gara_abbandona_ok(&self) {
        let esito = self.core.borrow_mut().cancel_round();
        self.prova(esito, |()| self.gara_turno(None));
    }

    // -- foglio -----------------------------------------------------------------------------------

    fn gara_foglio(&self, r: RoundSummary, dal_storico: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        let gr = ui.global::<Gara>();
        let l = self.lang.get();
        let ha_media = r.format == "ao5" || r.format == "mo3";
        gr.set_f_titolo(format!("{} · {}", r.name, r.event_name).into());
        gr.set_f_sotto(format!("{} · {}", r.round_name, testi::data_breve(r.date)).into());
        gr.set_f_nome(if ha_media { r.format.to_owned() } else { tr(l, "roundBestOf3") }.into());
        gr.set_f_valore(if ha_media { r.average.as_str() } else { r.best.as_str() }.into());
        gr.set_f_indietro(dal_storico);
        {
            let mut g = self.gara.borrow_mut();
            g.foglio = Some(r);
            g.dal_storico = dal_storico;
        }
        self.gara_disegna_foglio();
        self.gara_mostra("foglio");
    }

    fn gara_etichette(&self) -> Etichette {
        let l = self.lang.get();
        Etichette {
            evento: tr(l, "event"),
            turno: tr(l, "roundRound"),
            gruppo: tr(l, "roundGroup"),
            id: tr(l, "roundId"),
            concorrente: tr(l, "roundCompetitor"),
            risultato: tr(l, "roundResult"),
            cutoff: "Cutoff".to_owned(),
            limite: tr(l, "roundLimit"),
            migliore: tr(l, "best"),
            media: tr(l, "average"),
            riserva: tr(l, "roundExtra"),
            nessuno: tr(l, "roundNone"),
        }
    }

    /// I segni del foglio aperto.
    fn gara_segni(&self) -> Option<(RoundSummary, Vec<foglio::Segno>)> {
        let r = self.gara.borrow().foglio.clone()?;
        let segni = foglio::segni(&r, &self.gara_etichette(), &testi::data_breve(r.date));
        Some((r, segni))
    }

    /// L'immagine del foglio alla scala dello schermo (anche dopo un cambio di scala).
    pub(super) fn gara_disegna_foglio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some((_, segni)) = self.gara_segni() else { return };
        let largo = (FOGLIO_LARGO * ui.window().scale_factor()).round().max(1.0) as u32;
        let mut g = self.gara.borrow_mut();
        let Some(car) = g.caratteri.get_or_insert_with(Caratteri::trova).as_ref() else { return };
        if let Some(img) = foglio::immagine(&segni, car, largo) {
            ui.global::<Gara>().set_f_immagine(slint::Image::from_rgba8_premultiplied(img));
        }
    }

    /// "Copia testo": la riga del risultato.
    pub fn gara_copia(&self) {
        let riga = self.gara.borrow().foglio.as_ref().map(|r| r.line.clone());
        if let Some(riga) = riga.filter(|r| !r.is_empty())
            && sistema::copia(&riga)
        {
            self.avviso(tr(self.lang.get(), "copied"), None);
        }
    }

    /// "Salva il foglio" come PNG o PDF: il file si sceglie con la finestra di Windows (in un
    /// thread, il ciclo degli eventi non si ferma).
    pub fn gara_salva(&self, formato: &str) {
        if self.gara.borrow().salvataggio {
            return;
        }
        let Some((r, segni)) = self.gara_segni() else { return };
        let byte = if formato == "pdf" {
            Ok(foglio::pdf(&segni, &r))
        } else {
            let mut g = self.gara.borrow_mut();
            match g.caratteri.get_or_insert_with(Caratteri::trova).as_ref() {
                Some(car) => foglio::png(&segni, car),
                None => Err("carattere non trovato".to_owned()),
            }
        };
        let byte = match byte {
            Ok(b) => b,
            Err(e) => return self.errore(e),
        };
        let estensione = if formato == "pdf" { "pdf" } else { "png" };
        let nome = foglio::nome_file(&r, estensione);
        let titolo = tr(self.lang.get(), "roundSaveSheet");
        let filtro = (estensione.to_uppercase(), format!("*.{estensione}"));
        self.gara.borrow_mut().salvataggio = true;
        let _ = std::thread::Builder::new().name("file".into()).spawn(move || {
            let scelto = sistema::scegli_file(&titolo, &[(filtro.0.as_str(), filtro.1.as_str())], Some(&nome));
            let esito = scelto.map(|p| std::fs::write(&p, &byte).map(|()| p).map_err(|e| e.to_string()));
            sull_app(move |app| {
                app.gara.borrow_mut().salvataggio = false;
                match esito {
                    Some(Ok(p)) => app.avviso(trf(app.lang.get(), "savedTo", &[&p.display().to_string()]), None),
                    Some(Err(e)) => app.errore(e),
                    None => {}
                }
            });
        });
    }

    // -- storico ----------------------------------------------------------------------------------

    pub fn gara_storico(&self) {
        let esito = self.core.borrow().round_history();
        self.prova(esito, |lista| {
            self.gara_elenco(lista);
            {
                let mut g = self.gara.borrow_mut();
                g.foglio = None;
                g.dal_storico = false;
                g.errore.clear();
            }
            self.gara_mostra("storico");
        });
    }

    fn gara_elenco(&self, lista: Vec<RoundSummary>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let righe: Vec<RigaGara> = lista
            .iter()
            .map(|r| RigaGara {
                id: r.id.as_str().into(),
                data: testi::data_breve(r.date).into(),
                evento: r.event_name.into(),
                gara: r.name.as_str().into(),
                turno: r.round_name.as_str().into(),
                migliore: r.best.as_str().into(),
                media: if r.format == "ao5" || r.format == "mo3" { r.average.as_str() } else { "" }.into(),
            })
            .collect();
        ui.global::<Gara>().set_storico(modello(righe));
        self.gara.borrow_mut().storico = lista;
    }

    /// "Apri il foglio" di una gara dello storico.
    pub fn gara_apri_foglio(&self, id: &str) {
        let r = self.gara.borrow().storico.iter().find(|r| r.id == id).cloned();
        if let Some(r) = r {
            self.gara_foglio(r, true);
        }
    }

    /// "Indietro" dal foglio aperto dallo storico.
    pub fn gara_indietro(&self) {
        {
            let mut g = self.gara.borrow_mut();
            g.foglio = None;
            g.dal_storico = false;
        }
        self.gara_mostra("storico");
    }

    pub fn gara_elimina(&self, id: &str) {
        let Some((nome, turno)) = self.gara.borrow().storico.iter().find(|r| r.id == id).map(|r| (r.name.clone(), r.round_name.clone())) else {
            return;
        };
        let l = self.lang.get();
        let domanda = Domanda {
            titolo: tr(l, "roundDelete").into(),
            testo: trf(l, "roundDeleteAsk", &[&nome, &turno]).into(),
            conferma: tr(l, "delete").into(),
            pericolo: true,
            ..Default::default()
        };
        self.chiedi(domanda, Attesa::GaraElimina(id.to_owned()));
    }

    pub(super) fn gara_elimina_ok(&self, id: &str) {
        let esito = self.core.borrow_mut().delete_round(id);
        self.prova(esito, |lista| self.gara_elenco(lista));
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn vista(risultati: &[&str], etichetta: &str) -> RoundView {
        RoundView {
            event: "333".into(),
            event_name: "3x3",
            puzzle: "333",
            format: "ao5",
            name: "Gara".into(),
            round_name: "Primo turno".into(),
            label: etichetta.into(),
            total: 5,
            cutoff: String::new(),
            limit: String::new(),
            results: risultati.iter().map(|r| r.to_string()).collect(),
            scramble: String::new(),
            extras_left: 2,
            bpa: String::new(),
            wpa: String::new(),
            needed: None,
            pending: None,
        }
    }

    #[test]
    fn la_riga_dei_tentativi() {
        let t = tentativi(&vista(&["12.50", "DNF"], "3"));
        let testi: Vec<&str> = t.iter().map(|t| t.testo.as_str()).collect();
        assert_eq!(testi, ["12.50", "DNF", "3", "4", "5"]);
        assert!(t[0].fatto && !t[0].attuale);
        assert!(t[2].attuale && !t[2].fatto);
        assert!(!t[3].attuale && !t[3].fatto);
        // con lo scramble di riserva il tentativo da fare si chiama come la riserva
        let t = tentativi(&vista(&["12.50"], "E1"));
        assert_eq!(t[1].testo.as_str(), "E1");
        assert!(t[1].attuale);
    }

    #[test]
    fn riassunto_senza_parti_vuote() {
        let m = Modulo { name: "Gara".into(), round_name: " ".into(), competitor: "Alberto".into(), ..Default::default() };
        assert_eq!(m.riassunto(), "Gara · Alberto");
    }
}
