//! Il profilo (nome, bio, profilo WCA, evento principale, record in vetrina, set di algoritmi
//! e immagine) e l'immagine di sfondo.
//!
//! Tutto tranne le immagini sta in un documento `profile` del database ([`ProfileDoc`]): è uno
//! solo, con un identificativo fisso, e si sincronizzerà come gli obiettivi. Le due immagini sono
//! dati del dispositivo e stanno in un file ciascuna accanto al database ([`super::images`]). L'impostazione
//! `bg_image` (anch'essa del dispositivo) dice sempre il nome del file dello sfondo, o è vuota
//! quando lo sfondo non c'è: la tiene allineata [`Core::sync_background_setting`].

use std::path::PathBuf;

use la_core::analysis::PB_KINDS;
use la_core::events;
use la_core::model::Lang;
use la_puzzles::cases::{self, CaseSet};
use la_store::db::Record;
use la_store::legacy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::images::{self, ImageError, Slot};
use super::{Core, CoreResult, db_err, now_ms};

const PROFILE_KIND: &str = "profile";
/// Il profilo è un documento solo: il suo identificativo è sempre questo ("LookAheadProfilo").
const PROFILE_ID: Uuid = Uuid::from_u128(0x4c6f_6f6b_4168_6561_6450_726f_6669_6c6f);
/// Lunghezze massime, come nei campi dell'app Python.
const NAME_MAX: usize = 80;
const BIO_MAX: usize = 180;
/// Il nome del cubo usato per un record.
const CUBE_MAX: usize = 40;
/// I record in vetrina nel profilo.
pub const SHOWCASE_MAX: usize = 4;

/// Un record in vetrina nel profilo: evento, statistica (`single`, `ao5`... di
/// [`PB_KINDS`]) e il cubo usato (testo libero, anche vuoto).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShowcaseItem {
    pub event: String,
    pub stat: String,
    pub cube: String,
}

/// Un set di algoritmi nel profilo (`oll`, `pll`... di [`CaseSet`]) e quanti casi si conoscono.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AlgItem {
    pub set: String,
    pub known: usize,
}

/// Il documento `profile`. Ogni campo si legge da sé: un campo rovinato non fa perdere gli altri.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ProfileDoc {
    pub name: String,
    pub bio: String,
    /// L'identificativo WCA (`2019ROSS01`); vuoto se non c'è.
    pub wca: String,
    /// L'evento principale; vuoto = quello con più solve.
    pub main_event: String,
    /// Il cubo dell'evento principale (testo libero); vuoto se non si dice.
    pub main_cube: String,
    /// I record in vetrina, al massimo [`SHOWCASE_MAX`]; `None` = li sceglie l'app (gli eventi
    /// con più solve, singolo), finché non si cambia qualcosa.
    pub showcase: Option<Vec<ShowcaseItem>>,
    /// La vetrina mostra le icone WCA degli eventi invece dei puzzle 3D che girano.
    pub showcase_icons: bool,
    pub algs: Vec<AlgItem>,
}

impl ProfileDoc {
    /// Legge il documento come viene (database, backup), poi lo ripulisce.
    pub fn from_value(data: &Value) -> ProfileDoc {
        let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        let list = |key: &str| data.get(key).and_then(Value::as_array);
        ProfileDoc {
            name: text("name"),
            bio: text("bio"),
            wca: text("wca"),
            main_event: text("main_event"),
            main_cube: text("main_cube"),
            showcase: list("showcase").map(|items| items.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect()),
            showcase_icons: data.get("showcase_icons").and_then(Value::as_bool).unwrap_or(false),
            algs: list("algs").map(|items| items.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect()).unwrap_or_default(),
        }
        .cleaned()
    }

    /// Testi in una riga e nelle loro lunghezze, solo eventi, statistiche e set che esistono,
    /// niente doppioni tra i set, casi conosciuti entro quelli del set.
    pub fn cleaned(mut self) -> ProfileDoc {
        self.name = clean(&self.name, NAME_MAX);
        self.bio = clean(&self.bio, BIO_MAX);
        self.wca = wca_id(&self.wca).unwrap_or_default();
        if events::find_event(&self.main_event).is_none() {
            self.main_event.clear();
        }
        self.main_cube = clean(&self.main_cube, CUBE_MAX);
        if let Some(items) = &mut self.showcase {
            items.retain(|i| events::find_event(&i.event).is_some() && PB_KINDS.iter().any(|k| k.to_string() == i.stat));
            items.truncate(SHOWCASE_MAX);
            for item in items.iter_mut() {
                item.cube = clean(&item.cube, CUBE_MAX);
            }
        }
        let mut seen: Vec<CaseSet> = Vec::new();
        self.algs.retain_mut(|a| match CaseSet::from_name(&a.set) {
            Some(set) if !seen.contains(&set) => {
                seen.push(set);
                a.known = a.known.min(cases::cases_of(set).len());
                true
            }
            _ => false,
        });
        self
    }
}

/// L'identificativo WCA scritto o incollato (anche l'indirizzo della pagina): quattro cifre,
/// quattro lettere e due cifre, in maiuscolo. Vuoto se il testo è vuoto; `None` se non lo è.
pub fn wca_id(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('/');
    let last = text.rsplit('/').next().unwrap_or_default().to_ascii_uppercase();
    let b = last.as_bytes();
    let ok = b.len() == 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4..8].iter().all(u8::is_ascii_uppercase)
        && b[8..].iter().all(u8::is_ascii_digit);
    if text.is_empty() { Some(String::new()) } else { ok.then_some(last) }
}

/// L'indirizzo della pagina WCA di una persona.
pub fn wca_url(id: &str) -> String {
    if id.is_empty() { String::new() } else { format!("https://www.worldcubeassociation.org/persons/{id}") }
}

/// Il profilo come si mostra.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ProfileCard {
    pub name: String,
    pub bio: String,
    /// L'immagine come data URL; vuoto se non c'è.
    pub image: String,
}

/// Quello che l'import dei dati dell'app Python ha portato oltre a sessioni e gare.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PersonalImport {
    pub goals: usize,
    pub profile: bool,
    /// Immagini che non si sono potute portare, con il motivo.
    pub left_out: Vec<String>,
}

/// Una riga sola, senza spazi attorno, lunga al massimo `max` caratteri.
fn clean(text: &str, max: usize) -> String {
    let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.trim().chars().take(max).collect::<String>().trim_end().to_owned()
}

impl Core {
    /// Il documento del profilo (vuoto se non è mai stato scritto).
    pub fn profile_doc(&self) -> CoreResult<ProfileDoc> {
        let records = self.db.records(PROFILE_KIND).map_err(db_err)?;
        Ok(records.iter().find(|r| r.id == PROFILE_ID).map(|r| ProfileDoc::from_value(&r.data)).unwrap_or_default())
    }

    /// Scrive il documento del profilo, ripulito.
    pub(super) fn save_profile_doc(&self, doc: ProfileDoc) -> CoreResult<()> {
        let data = serde_json::to_value(doc.cleaned()).map_err(|e| e.to_string())?;
        self.db.save_record(PROFILE_KIND, &Record { id: PROFILE_ID, data }, now_ms()).map_err(db_err)
    }

    /// Nome e bio salvati (vuoti se il profilo non è mai stato scritto).
    pub(super) fn profile_texts(&self) -> CoreResult<(String, String)> {
        let doc = self.profile_doc()?;
        Ok((doc.name, doc.bio))
    }

    /// Cambia nome e bio; il resto del profilo resta com'è.
    pub(super) fn save_profile_texts(&self, name: &str, bio: &str) -> CoreResult<()> {
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { name: name.to_owned(), bio: bio.to_owned(), ..doc })
    }

    /// Il profilo WCA: l'identificativo o l'indirizzo della pagina; vuoto lo toglie.
    pub fn set_profile_wca(&mut self, text: &str) -> CoreResult<()> {
        let Some(wca) = wca_id(text) else {
            return Err(match self.settings.lang() {
                Lang::It => "Un ID WCA è fatto così: 2019ROSS01".to_owned(),
                Lang::En => "A WCA ID looks like this: 2019ROSS01".to_owned(),
            });
        };
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { wca, ..doc })
    }

    /// L'evento principale; vuoto = quello con più solve.
    pub fn set_profile_main_event(&mut self, event: &str) -> CoreResult<()> {
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { main_event: event.to_owned(), ..doc })
    }

    /// Il cubo dell'evento principale; vuoto lo toglie.
    pub fn set_profile_main_cube(&mut self, cube: &str) -> CoreResult<()> {
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { main_cube: cube.to_owned(), ..doc })
    }

    /// I record in vetrina (al massimo quattro); `None` torna a quelli scelti dall'app.
    pub fn set_profile_showcase(&mut self, items: Option<Vec<ShowcaseItem>>) -> CoreResult<()> {
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { showcase: items, ..doc })
    }

    /// Icone WCA degli eventi (`true`) o puzzle 3D (`false`) nella vetrina.
    pub fn set_profile_showcase_icons(&mut self, icons: bool) -> CoreResult<()> {
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { showcase_icons: icons, ..doc })
    }

    /// I set di algoritmi, nell'ordine dato.
    pub fn set_profile_algs(&mut self, algs: Vec<AlgItem>) -> CoreResult<()> {
        let doc = self.profile_doc()?;
        self.save_profile_doc(ProfileDoc { algs, ..doc })
    }

    /// Il profilo: nome, bio e immagine.
    pub fn profile_card(&self) -> CoreResult<ProfileCard> {
        let (name, bio) = self.profile_texts()?;
        Ok(ProfileCard { name, bio, image: self.images.data_url(Slot::Profile) })
    }

    /// I byte dell'immagine del profilo, se c'è (l'interfaccia nativa li decodifica da sé,
    /// senza passare dal data URL).
    pub fn profile_image_bytes(&self) -> Option<Vec<u8>> {
        self.images.read(Slot::Profile).map(|(_, bytes)| bytes)
    }

    /// Scrive nome e bio (una riga ciascuno, al massimo 80 e 180 caratteri).
    pub fn set_profile_card(&mut self, name: &str, bio: &str) -> CoreResult<ProfileCard> {
        self.save_profile_texts(name, bio)?;
        self.profile_card()
    }

    /// Salva un'immagine arrivata come data URL; vuoto = toglila.
    fn store_image(&mut self, slot: Slot, data_url: &str) -> CoreResult<()> {
        let lang = self.settings.lang();
        let done = if data_url.trim().is_empty() {
            self.images.remove(slot)
        } else {
            images::from_data_url(data_url, slot.max_bytes()).and_then(|bytes| self.images.put(slot, &bytes).map(|_| ()))
        };
        done.map_err(|e| e.message(lang))
    }

    /// Segna l'immagine del profilo come modificata per la sincronizzazione cloud, garantendo
    /// un timestamp monotonicamente crescente rispetto al precedente (LWW).
    pub(super) fn mark_avatar_dirty(&self, now: i64) {
        let prev = self.db.meta("avatar_updated_at").ok().flatten().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let ts = now.max(prev.saturating_add(1));
        let _ = self.db.set_meta("avatar_dirty", "1");
        let _ = self.db.set_meta("avatar_updated_at", &ts.to_string());
    }

    /// Cambia l'immagine del profilo (data URL, al massimo 2 MB); vuoto = toglila.
    pub fn set_profile_image(&mut self, data_url: &str) -> CoreResult<ProfileCard> {
        self.store_image(Slot::Profile, data_url)?;
        self.mark_avatar_dirty(now_ms());
        self.profile_card()
    }

    /// Cambia l'immagine del profilo da byte grezzi (`None` o vuoti = toglila), senza data URL.
    pub fn set_profile_image_bytes(&mut self, bytes: Option<&[u8]>) -> CoreResult<()> {
        let lang = self.settings.lang();
        let done = match bytes {
            None | Some([]) => self.images.remove(Slot::Profile),
            Some(b) => self.images.put(Slot::Profile, b).map(|_| ()),
        };
        done.map_err(|e| e.message(lang))?;
        self.mark_avatar_dirty(now_ms());
        Ok(())
    }

    /// L'immagine di sfondo come data URL; vuoto se non c'è.
    pub fn background_image(&self) -> String {
        self.images.data_url(Slot::Background)
    }

    /// Cambia l'immagine di sfondo (data URL, al massimo 25 MB); vuoto = toglila.
    pub fn set_background_image(&mut self, data_url: &str) -> CoreResult<String> {
        self.store_image(Slot::Background, data_url)?;
        self.sync_background_setting()?;
        Ok(self.background_image())
    }

    /// Porta `bg_image` al nome del file dello sfondo (vuoto se non c'è) e lo scrive.
    pub(super) fn sync_background_setting(&mut self) -> CoreResult<()> {
        let name = self.images.name(Slot::Background).unwrap_or_default();
        if self.settings.str("bg_image") != name {
            self.settings.set("bg_image", name.into());
        }
        self.db.set_setting("bg_image", self.settings.get("bg_image"), now_ms()).map_err(db_err)
    }

    /// `bg_image` è stata cambiata come un'impostazione qualsiasi: vuota toglie lo sfondo
    /// (anche "Ripristina tutto"); un altro valore non conta, l'immagine arriva solo da
    /// [`set_background_image`](Self::set_background_image).
    pub(super) fn background_setting_changed(&mut self) -> CoreResult<()> {
        if self.settings.str("bg_image").is_empty() {
            let lang = self.settings.lang();
            self.images.remove(Slot::Background).map_err(|e| e.message(lang))?;
        }
        self.sync_background_setting()
    }

    /// Un file dell'app Python: dove dice il percorso, oppure con lo stesso nome nella sua
    /// cartella dei dati (quando si importa da una copia dei dati).
    fn legacy_file(&self, path: &str) -> Option<PathBuf> {
        if path.trim().is_empty() {
            return None;
        }
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
        let beside = self.legacy_dir.as_ref()?.join(path.file_name()?);
        beside.is_file().then_some(beside)
    }

    /// Copia tra le immagini un file dell'app Python. `Ok(false)` se il file non c'è.
    fn adopt_image(&mut self, slot: Slot, path: &str) -> Result<bool, ImageError> {
        let Some(file) = self.legacy_file(path) else { return Ok(false) };
        let bytes = images::read_file(&file, slot.max_bytes())?;
        self.images.put(slot, &bytes).map(|_| true)
    }

    /// "immagine di sfondo: L'immagine è troppo grande...": perché un'immagine è rimasta fuori.
    pub(super) fn left_out_line(&self, slot: Slot, error: &ImageError) -> String {
        let lang = self.settings.lang();
        format!("{}: {}", slot.label(lang), error.message(lang))
    }

    /// All'apertura: `bg_image` può ancora essere un percorso lasciato da un import fatto prima
    /// che lo sfondo si copiasse. Se il file esiste si copia; poi vale il file salvato.
    pub(super) fn settle_background(&mut self) -> CoreResult<()> {
        let wanted = self.settings.str("bg_image").to_owned();
        if !wanted.is_empty() && self.images.name(Slot::Background).as_deref() != Some(wanted.as_str()) {
            // un file che non si legge non ferma l'avvio: resta lo sfondo che c'era
            let _ = self.adopt_image(Slot::Background, &wanted);
        }
        if self.settings.str("bg_image") == self.images.name(Slot::Background).unwrap_or_default() {
            return Ok(());
        }
        self.sync_background_setting()
    }

    /// Dopo l'import delle impostazioni dell'app Python: se `bg_image` indica un file che
    /// esiste lo copia come sfondo, altrimenti resta lo sfondo di adesso.
    pub(super) fn import_background(&mut self, left_out: &mut Vec<String>) -> CoreResult<()> {
        let wanted = self.settings.str("bg_image").to_owned();
        if let Err(e) = self.adopt_image(Slot::Background, &wanted) {
            left_out.push(self.left_out_line(Slot::Background, &e));
        }
        self.sync_background_setting()
    }

    /// Porta profilo e obiettivi di `personal.json` dell'app Python. Gli obiettivi già
    /// importati (stesso identificativo) si saltano; nome, bio e immagine riempiono solo ciò
    /// che qui è ancora vuoto, così un secondo import non cancella le modifiche fatte dopo.
    pub(super) fn import_personal(&mut self, now: i64) -> CoreResult<PersonalImport> {
        let mut out = PersonalImport::default();
        let read = self.legacy_text("personal.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| legacy::parse_personal(&v, now).ok());
        let Some(personal) = read else { return Ok(out) };
        for goal in personal.goals {
            if self.goals.iter().all(|g| g.id != goal.id) {
                self.save_goal(&goal)?;
                self.goals.push(goal);
                out.goals += 1;
            }
        }
        self.goals.sort_by_key(|g| g.created);
        let (name, bio) = self.profile_texts()?;
        let pick = |mine: String, theirs: &str| if mine.is_empty() { theirs.to_owned() } else { mine };
        let (new_name, new_bio) = (pick(name.clone(), &personal.name), pick(bio.clone(), &personal.bio));
        if (&new_name, &new_bio) != (&name, &bio) {
            self.save_profile_texts(&new_name, &new_bio)?;
            out.profile = true;
        }
        if self.images.name(Slot::Profile).is_none() {
            match self.adopt_image(Slot::Profile, &personal.avatar) {
                Ok(true) => {
                    self.mark_avatar_dirty(now);
                    out.profile = true;
                }
                Ok(false) => {}
                Err(e) => out.left_out.push(self.left_out_line(Slot::Profile, &e)),
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testi_del_profilo_ripuliti() {
        assert_eq!(clean("  Ada  ", NAME_MAX), "Ada");
        assert_eq!(clean("su\ndue\trighe", BIO_MAX), "su due righe");
        assert_eq!(clean(&"è".repeat(100), NAME_MAX).chars().count(), 80);
        assert_eq!(clean("abc   def", 4), "abc");
        assert_eq!(PROFILE_ID.as_bytes(), b"LookAheadProfilo");
    }

    #[test]
    fn id_wca_scritto_o_incollato() {
        assert_eq!(wca_id(" 2019ross01 ").as_deref(), Some("2019ROSS01"));
        assert_eq!(wca_id("https://www.worldcubeassociation.org/persons/2009ZEMD01/").as_deref(), Some("2009ZEMD01"));
        assert_eq!(wca_id("").as_deref(), Some(""));
        assert_eq!(wca_id("2019ROS01"), None);
        assert_eq!(wca_id("20192ROSS1"), None);
        assert_eq!(wca_id("2019RÖSS01"), None);
    }

    #[test]
    fn documento_ripulito() {
        let doc = ProfileDoc::from_value(&serde_json::json!({
            "name": "Ada", "bio": 3, "wca": "nonvalido", "main_event": "333", "showcase_icons": true,
            "main_cube": "  MoYu\nRS3M ",
            "showcase": [
                { "event": "333", "stat": "ao5", "cube": "  GAN\n14  " },
                { "event": "inesistente", "stat": "single" },
                { "event": "222", "stat": "ao7" },
                { "event": "444", "stat": "single" }, { "event": "minx", "stat": "single" },
                { "event": "pyram", "stat": "single" }, { "event": "skewb", "stat": "single" },
            ],
            "algs": [{ "set": "pll", "known": 99 }, { "set": "pll", "known": 3 }, { "set": "zz" }, "rotto", { "set": "oll", "known": 12 }],
        }));
        assert_eq!((doc.name.as_str(), doc.bio.as_str(), doc.wca.as_str(), doc.main_event.as_str()), ("Ada", "", "", "333"));
        let showcase = doc.showcase.expect("scelti a mano");
        assert_eq!(showcase.len(), SHOWCASE_MAX);
        assert_eq!(showcase[0], ShowcaseItem { event: "333".into(), stat: "ao5".into(), cube: "GAN 14".into() });
        assert_eq!(showcase[1].event, "444");
        assert_eq!(doc.algs, vec![AlgItem { set: "pll".into(), known: 21 }, AlgItem { set: "oll".into(), known: 12 }]);
        assert!(doc.showcase_icons);
        assert_eq!(doc.main_cube, "MoYu RS3M");
        // senza vetrina: la sceglie l'app; senza scelta, i puzzle 3D
        let vuoto = ProfileDoc::from_value(&serde_json::json!({ "showcase": null, "showcase_icons": "sì" }));
        assert_eq!(vuoto.showcase, None);
        assert!(!vuoto.showcase_icons);
    }
}
