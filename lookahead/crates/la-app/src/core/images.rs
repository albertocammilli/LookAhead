//! Le immagini dell'utente: quella del profilo e quella di sfondo. Sono dati del dispositivo:
//! stanno in un file ciascuna nella cartella dei dati, accanto al database (`profilo.png`,
//! `sfondo.jpg`...), non nel database che si sincronizza. L'interfaccia le manda e le riceve
//! come data URL.
//!
//! Il tipo dell'immagine si riconosce dai primi byte, non dal nome: un file che non è
//! un'immagine si rifiuta. Con il database in memoria (prove) anche le immagini restano in
//! memoria.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use la_core::model::Lang;

/// L'immagine del profilo arriva già rimpicciolita dall'interfaccia.
pub const PROFILE_MAX: usize = 2 * 1024 * 1024;
/// Come `MAX_IMAGE_BYTES` dell'app Python: oltre, un'immagine non entra nemmeno nel backup.
pub const BACKGROUND_MAX: usize = 25 * 1024 * 1024;

/// Estensioni dei file salvati, con il loro tipo.
const KINDS: [(&str, &str); 5] = [("png", "image/png"), ("jpg", "image/jpeg"), ("webp", "image/webp"), ("gif", "image/gif"), ("bmp", "image/bmp")];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Profile,
    Background,
}

impl Slot {
    /// Il nome del file, senza estensione.
    fn stem(self) -> &'static str {
        match self {
            Slot::Profile => "profilo",
            Slot::Background => "sfondo",
        }
    }

    pub fn max_bytes(self) -> usize {
        match self {
            Slot::Profile => PROFILE_MAX,
            Slot::Background => BACKGROUND_MAX,
        }
    }

    /// Come si chiama nei messaggi.
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Slot::Profile, Lang::It) => "immagine del profilo",
            (Slot::Profile, Lang::En) => "profile picture",
            (Slot::Background, Lang::It) => "immagine di sfondo",
            (Slot::Background, Lang::En) => "background image",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageError {
    /// Non è un data URL in base64, o non è un'immagine tra quelle accettate.
    NotImage,
    TooBig { bytes: usize, max: usize },
    Io(String),
}

/// "2,4 MB": i megabyte con un decimale.
pub fn megabytes(bytes: usize, lang: Lang) -> String {
    let text = format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
    if lang == Lang::It { text.replace('.', ",") } else { text }
}

impl ImageError {
    pub fn message(&self, lang: Lang) -> String {
        match (self, lang) {
            (ImageError::NotImage, Lang::It) => "Il file non è un'immagine (PNG, JPEG, WebP, GIF o BMP).".to_owned(),
            (ImageError::NotImage, Lang::En) => "The file is not an image (PNG, JPEG, WebP, GIF or BMP).".to_owned(),
            (ImageError::TooBig { bytes, max }, Lang::It) => {
                format!("L'immagine è troppo grande: {}, il massimo è {}.", megabytes(*bytes, lang), megabytes(*max, lang))
            }
            (ImageError::TooBig { bytes, max }, Lang::En) => {
                format!("The image is too large: {}, the limit is {}.", megabytes(*bytes, lang), megabytes(*max, lang))
            }
            (ImageError::Io(e), Lang::It) => format!("Impossibile salvare l'immagine: {e}"),
            (ImageError::Io(e), Lang::En) => format!("Could not save the image: {e}"),
        }
    }
}

/// Estensione e tipo di un'immagine, dai suoi primi byte.
fn kind_of(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let found = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else if bytes.len() >= 14 && bytes.starts_with(b"BM") {
        "bmp"
    } else {
        return None;
    };
    KINDS.iter().copied().find(|(ext, _)| *ext == found)
}

/// I byte di un'immagine come data URL (vuoto se non è un'immagine).
pub fn to_data_url(bytes: &[u8]) -> String {
    kind_of(bytes).map(|(_, mime)| format!("data:{mime};base64,{}", STANDARD.encode(bytes))).unwrap_or_default()
}

/// I byte in base64, per il backup.
pub fn to_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// I byte di un testo in base64 (rigoroso, come `b64decode(validate=True)` di Python), se
/// stanno in `max` byte.
pub fn from_base64(text: &str, max: usize) -> Result<Vec<u8>, ImageError> {
    // si controlla prima di decodificare: quattro caratteri sono tre byte
    let estimate = text.len() / 4 * 3;
    if estimate > max + 3 {
        return Err(ImageError::TooBig { bytes: estimate, max });
    }
    let bytes = STANDARD.decode(text).map_err(|_| ImageError::NotImage)?;
    if bytes.len() > max { Err(ImageError::TooBig { bytes: bytes.len(), max }) } else { Ok(bytes) }
}

/// I byte dell'immagine di un data URL (`data:image/png;base64,...`).
pub fn from_data_url(text: &str, max: usize) -> Result<Vec<u8>, ImageError> {
    let (head, data) = text.trim().split_once(";base64,").ok_or(ImageError::NotImage)?;
    if !head.starts_with("data:image/") {
        return Err(ImageError::NotImage);
    }
    from_base64(data, max)
}

/// Legge un file di immagine se sta in `max` byte.
pub fn read_file(path: &Path, max: usize) -> Result<Vec<u8>, ImageError> {
    let size = std::fs::metadata(path).map_err(|e| ImageError::Io(e.to_string()))?.len();
    if size > max as u64 {
        return Err(ImageError::TooBig { bytes: usize::try_from(size).unwrap_or(usize::MAX), max });
    }
    std::fs::read(path).map_err(|e| ImageError::Io(e.to_string()))
}

/// Dove stanno le immagini: la cartella dei dati, o la memoria.
pub struct Images {
    dir: Option<PathBuf>,
    memory: HashMap<Slot, (String, Vec<u8>)>,
}

impl Images {
    pub fn in_memory() -> Images {
        Images { dir: None, memory: HashMap::new() }
    }

    pub fn in_dir(dir: &Path) -> Images {
        Images { dir: Some(dir.to_path_buf()), memory: HashMap::new() }
    }

    /// Il nome del file salvato (`sfondo.jpg`), se c'è.
    pub fn name(&self, slot: Slot) -> Option<String> {
        match &self.dir {
            Some(dir) => KINDS.iter().map(|(ext, _)| format!("{}.{ext}", slot.stem())).find(|name| dir.join(name).is_file()),
            None => self.memory.get(&slot).map(|(name, _)| name.clone()),
        }
    }

    /// Quanto è grande l'immagine salvata, in byte.
    pub fn size(&self, slot: Slot) -> Option<usize> {
        match &self.dir {
            Some(dir) => std::fs::metadata(dir.join(self.name(slot)?)).ok().map(|m| usize::try_from(m.len()).unwrap_or(usize::MAX)),
            None => self.memory.get(&slot).map(|(_, bytes)| bytes.len()),
        }
    }

    /// Nome e byte dell'immagine salvata.
    pub fn read(&self, slot: Slot) -> Option<(String, Vec<u8>)> {
        match &self.dir {
            Some(dir) => {
                let name = self.name(slot)?;
                let bytes = std::fs::read(dir.join(&name)).ok()?;
                Some((name, bytes))
            }
            None => self.memory.get(&slot).cloned(),
        }
    }

    /// L'immagine salvata come data URL; vuoto se non c'è.
    pub fn data_url(&self, slot: Slot) -> String {
        self.read(slot).map(|(_, bytes)| to_data_url(&bytes)).unwrap_or_default()
    }

    /// Salva l'immagine al posto di quella di prima e ne restituisce il nome.
    pub fn put(&mut self, slot: Slot, bytes: &[u8]) -> Result<String, ImageError> {
        if bytes.len() > slot.max_bytes() {
            return Err(ImageError::TooBig { bytes: bytes.len(), max: slot.max_bytes() });
        }
        let (ext, _) = kind_of(bytes).ok_or(ImageError::NotImage)?;
        let name = format!("{}.{ext}", slot.stem());
        let Some(dir) = &self.dir else {
            self.memory.insert(slot, (name.clone(), bytes.to_vec()));
            return Ok(name);
        };
        let io = |e: std::io::Error| ImageError::Io(e.to_string());
        std::fs::create_dir_all(dir).map_err(io)?;
        // prima un file a parte, poi il nome vero: un'immagine scritta a metà non resta mai
        let partial = dir.join(format!("{}.tmp", slot.stem()));
        std::fs::write(&partial, bytes).map_err(io)?;
        std::fs::rename(&partial, dir.join(&name)).map_err(io)?;
        for (other, _) in KINDS.iter().filter(|(other, _)| *other != ext) {
            let _ = std::fs::remove_file(dir.join(format!("{}.{other}", slot.stem())));
        }
        Ok(name)
    }

    /// Toglie l'immagine salvata (se c'è).
    pub fn remove(&mut self, slot: Slot) -> Result<(), ImageError> {
        self.memory.remove(&slot);
        if let Some(dir) = &self.dir {
            for (ext, _) in KINDS {
                let path = dir.join(format!("{}.{ext}", slot.stem()));
                if path.is_file() {
                    std::fs::remove_file(path).map_err(|e| ImageError::Io(e.to_string()))?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un PNG di un pixel.
    const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0,
        0x0D, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 5, 0, 1, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE,
        0x42, 0x60, 0x82,
    ];

    #[test]
    fn tipi_riconosciuti_dai_primi_byte() {
        assert_eq!(kind_of(PNG), Some(("png", "image/png")));
        assert_eq!(kind_of(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some(("jpg", "image/jpeg")));
        assert_eq!(kind_of(b"RIFF\x10\0\0\0WEBPVP8 "), Some(("webp", "image/webp")));
        assert_eq!(kind_of(b"GIF89a\x01\0\x01\0"), Some(("gif", "image/gif")));
        assert_eq!(kind_of(b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0\x28"), Some(("bmp", "image/bmp")));
        assert_eq!(kind_of(b"<svg xmlns"), None);
        assert_eq!(kind_of(b""), None);
    }

    #[test]
    fn data_url_avanti_e_indietro() {
        let url = to_data_url(PNG);
        assert!(url.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_eq!(from_data_url(&url, PROFILE_MAX).unwrap(), PNG);
        assert_eq!(to_data_url(b"non un'immagine"), "");
        for bad in ["", "ciao", "data:text/plain;base64,Y2lhbw==", "data:image/png;base64,non base64!", "data:image/png,abc"] {
            assert_eq!(from_data_url(bad, PROFILE_MAX), Err(ImageError::NotImage), "{bad}");
        }
        // il limite vale sui byte dell'immagine, e si vede prima di decodificare
        assert!(matches!(from_data_url(&url, PNG.len() - 1), Err(ImageError::TooBig { .. })));
        assert!(from_data_url(&url, PNG.len()).is_ok());
        let huge = format!("data:image/png;base64,{}", "A".repeat(4 * 1024 * 1024));
        assert_eq!(from_data_url(&huge, PROFILE_MAX), Err(ImageError::TooBig { bytes: 3 * 1024 * 1024, max: PROFILE_MAX }));
        assert_eq!(megabytes(3 * 1024 * 1024 + 512 * 1024, Lang::It), "3,5 MB");
    }

    #[test]
    fn immagini_in_una_cartella() {
        let dir = std::env::temp_dir().join(format!("lookahead-immagini-{}", uuid::Uuid::now_v7()));
        let mut images = Images::in_dir(&dir);
        assert_eq!((images.name(Slot::Profile), images.data_url(Slot::Profile)), (None, String::new()));
        assert_eq!(images.put(Slot::Profile, PNG).unwrap(), "profilo.png");
        assert_eq!(images.put(Slot::Background, PNG).unwrap(), "sfondo.png");
        assert_eq!(images.read(Slot::Profile), Some(("profilo.png".to_owned(), PNG.to_vec())));
        assert_eq!(images.size(Slot::Background), Some(PNG.len()));
        // un'immagine di un altro tipo prende il posto di quella di prima
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpeg.extend_from_slice(&[0; 32]);
        assert_eq!(images.put(Slot::Profile, &jpeg).unwrap(), "profilo.jpg");
        assert_eq!(images.name(Slot::Profile).as_deref(), Some("profilo.jpg"));
        assert!(!dir.join("profilo.png").exists() && !dir.join("profilo.tmp").exists());
        assert_eq!(images.put(Slot::Profile, b"testo"), Err(ImageError::NotImage));
        assert_eq!(images.name(Slot::Profile).as_deref(), Some("profilo.jpg"), "un file rifiutato non tocca l'immagine");
        // chi riapre la cartella ritrova le immagini
        assert_eq!(Images::in_dir(&dir).name(Slot::Background).as_deref(), Some("sfondo.png"));
        images.remove(Slot::Profile).unwrap();
        images.remove(Slot::Profile).unwrap();
        assert_eq!(images.name(Slot::Profile), None);
        assert!(dir.join("sfondo.png").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn immagini_in_memoria() {
        let mut images = Images::in_memory();
        assert_eq!(images.put(Slot::Background, PNG).unwrap(), "sfondo.png");
        assert_eq!(images.data_url(Slot::Background), to_data_url(PNG));
        let big = [PNG, &vec![0; PROFILE_MAX][..]].concat();
        assert!(matches!(images.put(Slot::Profile, &big), Err(ImageError::TooBig { .. })));
        assert!(images.put(Slot::Background, &big).is_ok(), "lo sfondo può essere più grande");
        images.remove(Slot::Background).unwrap();
        assert_eq!(images.data_url(Slot::Background), "");
    }
}
