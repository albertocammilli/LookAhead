"""Scrive `lookahead/native/src/i18n.rs` dai testi dell'app Tauri (`lookahead/app/src/lib/i18n.ts`).

Le finestre portate dall'app Tauri (impostazioni, poi le altre) usano le stesse chiavi e le
stesse frasi: così le due interfacce dicono le stesse cose senza copiarle a mano. Si rilancia
ogni volta che `i18n.ts` cambia:

    py tools\\i18n_nativa.py
"""

from __future__ import annotations

import json
import re
from pathlib import Path

RADICE = Path(__file__).resolve().parent.parent
SORGENTE = RADICE / "lookahead" / "app" / "src" / "lib" / "i18n.ts"
DESTINAZIONE = RADICE / "lookahead" / "native" / "src" / "i18n.rs"

RIGA = re.compile(r'^\s+([A-Za-z_][A-Za-z0-9_]*):\s*("(?:[^"\\]|\\.)*"),?\s*$')


def tabella(testo: str, nome: str) -> dict[str, str]:
    """Le coppie chiave-frase della tabella `const <nome> ... = { ... };`."""
    inizio = re.search(rf"^const {nome}\b[^{{]*{{\s*$", testo, re.M)
    if not inizio:
        raise SystemExit(f"tabella {nome} non trovata in {SORGENTE}")
    fine = testo.index("\n};", inizio.end())
    coppie: dict[str, str] = {}
    for riga in testo[inizio.end():fine].splitlines():
        m = RIGA.match(riga)
        if m:
            coppie[m.group(1)] = json.loads(m.group(2))
    return coppie


def letterale(s: str) -> str:
    """Una stringa Rust con gli stessi caratteri."""
    return json.dumps(s, ensure_ascii=False)


def main() -> None:
    testo = SORGENTE.read_text(encoding="utf-8")
    it, en = tabella(testo, "it"), tabella(testo, "en")
    mancano = sorted(set(it) ^ set(en))
    if mancano:
        raise SystemExit(f"chiavi solo in una lingua: {mancano}")
    righe = [
        "//! I testi dell'app Tauri (`lookahead/app/src/lib/i18n.ts`), per le finestre portate da lì.",
        "//! File generato da `tools/i18n_nativa.py`: non modificarlo a mano, rilancia lo script.",
        "",
        "use la_core::model::Lang;",
        "",
        "/// La frase della chiave `chiave` (la chiave stessa se non c'è).",
        "pub fn tr(lang: Lang, chiave: &str) -> String {",
        "    let testo = if lang == Lang::It { it(chiave) } else { en(chiave) };",
        "    testo.map_or_else(|| chiave.to_owned(), str::to_owned)",
        "}",
        "",
        "/// Come [`tr`], con `{0}`, `{1}`... sostituiti dai valori.",
        "pub fn trf(lang: Lang, chiave: &str, valori: &[&str]) -> String {",
        "    let mut testo = tr(lang, chiave);",
        "    for (i, v) in valori.iter().enumerate() {",
        "        testo = testo.replace(&format!(\"{{{i}}}\"), v);",
        "    }",
        "    testo",
        "}",
        "",
        "/// La chiave esiste (un nome che non lo è vale in ogni lingua: \"12.34\", \"3D\").",
        "pub fn esiste(chiave: &str) -> bool {",
        "    it(chiave).is_some()",
        "}",
        "",
    ]
    for nome, voci in (("it", it), ("en", en)):
        righe.append(f"fn {nome}(chiave: &str) -> Option<&'static str> {{")
        righe.append("    Some(match chiave {")
        for k in sorted(voci):
            righe.append(f"        {letterale(k)} => {letterale(voci[k])},")
        righe.append("        _ => return None,")
        righe.append("    })")
        righe.append("}")
        righe.append("")
    DESTINAZIONE.write_text("\n".join(righe), encoding="utf-8", newline="\n")
    print(f"{len(it)} testi scritti in {DESTINAZIONE.relative_to(RADICE)}")


if __name__ == "__main__":
    main()
