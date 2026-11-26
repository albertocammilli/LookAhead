//! Le poche cose che chiedono il sistema: appunti e suono dell'avviso dell'ispezione.

/// Copia `testo` negli appunti; `false` se non è riuscito.
#[cfg(windows)]
pub fn copia(testo: &str) -> bool {
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;

    let utf16: Vec<u16> = testo.encode_utf16().chain(std::iter::once(0)).collect();
    let byte = utf16.len() * 2;
    // SAFETY: chiamate dell'API degli appunti nell'ordine documentato; la memoria passa al
    // sistema solo se SetClipboardData riesce, altrimenti si libera qui
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let mut riuscito = false;
        if EmptyClipboard() != 0 {
            let memoria = GlobalAlloc(GMEM_MOVEABLE, byte);
            if !memoria.is_null() {
                let dove = GlobalLock(memoria) as *mut u16;
                if !dove.is_null() {
                    std::ptr::copy_nonoverlapping(utf16.as_ptr(), dove, utf16.len());
                    GlobalUnlock(memoria);
                    riuscito = !SetClipboardData(CF_UNICODETEXT, memoria as HANDLE).is_null();
                }
                if !riuscito {
                    GlobalFree(memoria);
                }
            }
        }
        CloseClipboard();
        riuscito
    }
}

#[cfg(not(windows))]
pub fn copia(_testo: &str) -> bool {
    false
}

/// Un beep breve (avviso degli 8 e dei 12 secondi), senza fermare l'interfaccia.
pub fn beep(alto: bool) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        // SAFETY: nessun puntatore; la chiamata blocca solo questo thread
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::Beep(if alto { 1320 } else { 880 }, 160);
        }
    });
    #[cfg(not(windows))]
    let _ = alto;
}

/// Apre un indirizzo web nel browser predefinito. Blocca un poco: va chiamata fuori dal thread
/// dell'interfaccia.
#[cfg(windows)]
pub fn apri_link(url: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let largo = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (verbo, url) = (largo("open"), largo(url));
    // SAFETY: le stringhe sono vive fino alla fine della chiamata; 1 = SW_SHOWNORMAL
    let esito = unsafe { ShellExecuteW(std::ptr::null_mut(), verbo.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    esito as isize > 32
}

#[cfg(not(windows))]
pub fn apri_link(_url: &str) -> bool {
    false
}

/// La finestra di Windows per scegliere un file da aprire (`salva` = None) o dove salvarne uno
/// (`salva` = nome proposto). `filtri`: coppie (descrizione, modelli come "*.png;*.jpg").
/// Blocca finché l'utente non sceglie: va chiamata fuori dal thread dell'interfaccia.
#[cfg(windows)]
pub fn scegli_file(titolo: &str, filtri: &[(&str, &str)], salva: Option<&str>) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let largo = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    // "descrizione\0modelli\0...\0\0"
    let mut filtro: Vec<u16> = Vec::new();
    for (nome, modelli) in filtri {
        filtro.extend(nome.encode_utf16().chain(std::iter::once(0)));
        filtro.extend(modelli.encode_utf16().chain(std::iter::once(0)));
    }
    filtro.push(0);
    let mut file = vec![0u16; 4096];
    if let Some(nome) = salva {
        for (i, c) in nome.encode_utf16().take(file.len() - 1).enumerate() {
            file[i] = c;
        }
    }
    let titolo = largo(titolo);
    // l'estensione aggiunta se non si scrive: quella del nome proposto (".png", ".pdf"...)
    let estensione = largo(salva.and_then(|n| std::path::Path::new(n).extension()).and_then(|e| e.to_str()).unwrap_or("json"));
    let mut dati = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filtro.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrTitle: titolo.as_ptr(),
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | if salva.is_some() { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
        lpstrDefExt: if salva.is_some() { estensione.as_ptr() } else { std::ptr::null() },
        ..Default::default()
    };
    // SAFETY: tutti i puntatori di `dati` puntano a vettori vivi fino alla fine della chiamata
    let ok = unsafe { if salva.is_some() { GetSaveFileNameW(&mut dati) } else { GetOpenFileNameW(&mut dati) } };
    if ok == 0 {
        return None;
    }
    let fine = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(std::ffi::OsString::from_wide(&file[..fine]).into())
}

#[cfg(not(windows))]
pub fn scegli_file(_titolo: &str, _filtri: &[(&str, &str)], _salva: Option<&str>) -> Option<std::path::PathBuf> {
    None
}

/// Lingua del sistema (es. `"it-IT"`, `"en-US"`), usata al primo avvio per [`Core::first_run`].
#[cfg(windows)]
pub fn lingua_sistema() -> String {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    // SAFETY: `buf` è un buffer valido di 85 u16 (LOCALE_NAME_MAX_LENGTH).
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 1 {
        return String::new();
    }
    std::ffi::OsString::from_wide(&buf[..(n as usize - 1)]).to_string_lossy().into_owned()
}

#[cfg(not(windows))]
pub fn lingua_sistema() -> String {
    std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default()
}
