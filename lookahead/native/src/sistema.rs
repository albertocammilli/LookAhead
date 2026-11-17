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
