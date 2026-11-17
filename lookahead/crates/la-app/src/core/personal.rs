//! Il profilo (nome, bio e immagine) e l'immagine di sfondo.
//!
//! Nome e bio stanno in un documento `profile` del database: è uno solo, con un identificativo
//! fisso, e si sincronizzerà come gli obiettivi. Le due immagini sono dati del dispositivo e
//! stanno in un file ciascuna accanto al database ([`super::images`]). L'impostazione
//! `bg_image` (anch'essa del dispositivo) dice sempre il nome del file dello sfondo, o è vuota
//! quando lo sfondo non c'è: la tiene allineata [`Core::sync_background_setting`].

use std::path::PathBuf;

use la_store::db::Record;
use la_store::legacy;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::images::{self, ImageError, Slot};
use super::{Core, CoreResult, db_err, now_ms};

const PROFILE_KIND: &str = "profile";
/// Il profilo è un documento solo: il suo identificativo è sempre questo ("LookAheadProfilo").
const PROFILE_ID: Uuid = Uuid::from_u128(0x4c6f_6f6b_4168_6561_6450_726f_6669_6c6f);
/// Lunghezze massime, come nei campi dell'app Python.
const NAME_MAX: usize = 80;
const BIO_MAX: usize = 180;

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
    /// Nome e bio salvati (vuoti se il profilo non è mai stato scritto).
    pub(super) fn profile_texts(&self) -> CoreResult<(String, String)> {
        let records = self.db.records(PROFILE_KIND).map_err(db_err)?;
        let data = records.iter().find(|r| r.id == PROFILE_ID).map(|r| &r.data);
        let text = |key: &str| data.and_then(|d| d.get(key)).and_then(Value::as_str).unwrap_or_default().to_owned();
        Ok((text("name"), text("bio")))
    }

    pub(super) fn save_profile_texts(&self, name: &str, bio: &str) -> CoreResult<()> {
        let data = json!({ "name": clean(name, NAME_MAX), "bio": clean(bio, BIO_MAX) });
        self.db.save_record(PROFILE_KIND, &Record { id: PROFILE_ID, data }, now_ms()).map_err(db_err)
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

    /// Cambia l'immagine del profilo (data URL, al massimo 2 MB); vuoto = toglila.
    pub fn set_profile_image(&mut self, data_url: &str) -> CoreResult<ProfileCard> {
        self.store_image(Slot::Profile, data_url)?;
        self.profile_card()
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
                Ok(copied) => out.profile |= copied,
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
}
