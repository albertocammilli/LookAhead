"""Genera `lookahead/native/ui/simboli.slint`: le icone dell'app Tauri (`Icon.svelte`, disegni
nello stile di Lucide, licenza ISC) come `Path` di Slint, sulla stessa griglia 24 x 24 e con lo
stesso tratto (1,75 su 24). La schermata principale e le impostazioni dell'interfaccia nativa
copiano l'app Tauri, quindi usano queste icone; Profilo e grafico grande restano con quelle
dell'app Python (`icone.slint`, da `tools/icone_slint.py`).

Cerchi, rettangoli ed ellissi diventano percorsi; i cerchi pieni (`fill="currentColor"`) un
percorso riempito. Rilanciare dopo aver cambiato `Icon.svelte`:

    py tools/icone_tauri_slint.py
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SORGENTE = ROOT / "lookahead/app/src/lib/components/Icon.svelte"
DESTINAZIONE = ROOT / "lookahead/native/ui/simboli.slint"


def numero(v: float) -> str:
    testo = f"{v:.3f}".rstrip("0").rstrip(".")
    return testo if testo not in ("", "-0") else "0"


def attributi(tag: str) -> dict[str, str]:
    return dict(re.findall(r'([a-z-]+)="([^"]*)"', tag))


def ellisse(cx: float, cy: float, rx: float, ry: float) -> str:
    a, b = numero(cx - rx), numero(cx + rx)
    y = numero(cy)
    return f"M{a} {y}A{numero(rx)} {numero(ry)} 0 1 0 {b} {y}A{numero(rx)} {numero(ry)} 0 1 0 {a} {y}Z"


def rettangolo(x: float, y: float, w: float, h: float, r: float) -> str:
    r = min(r, w / 2, h / 2)
    if r <= 0:
        return f"M{numero(x)} {numero(y)}H{numero(x + w)}V{numero(y + h)}H{numero(x)}Z"
    n = numero
    return (
        f"M{n(x + r)} {n(y)}H{n(x + w - r)}A{n(r)} {n(r)} 0 0 1 {n(x + w)} {n(y + r)}"
        f"V{n(y + h - r)}A{n(r)} {n(r)} 0 0 1 {n(x + w - r)} {n(y + h)}"
        f"H{n(x + r)}A{n(r)} {n(r)} 0 0 1 {n(x)} {n(y + h - r)}"
        f"V{n(y + r)}A{n(r)} {n(r)} 0 0 1 {n(x + r)} {n(y)}Z"
    )


def assoluto(d: str) -> str:
    """Il primo `m` di un percorso è assoluto (ogni `<path>` parte da 0, 0); messi insieme in
    un solo `commands` non lo sarebbe più: diventa `M`, e le coppie che lo seguono `l`."""
    m = re.match(r"\s*m\s*(-?[\d.]+)[\s,]*(-?[\d.]+)(.*)", d, re.S)
    if not m:
        return d
    resto = m.group(3).lstrip(" ,")
    if resto and not resto[0].isalpha():
        resto = "l" + resto
    return f"M{m.group(1)} {m.group(2)}{resto}"


def percorsi(svg: str) -> tuple[list[str], list[str]]:
    """I tratti e i riempimenti di un'icona."""
    tratti: list[str] = []
    pieni: list[str] = []
    for tag in re.findall(r"<[a-z]+[^>]*/>", svg):
        nome = re.match(r"<([a-z]+)", tag).group(1)
        a = attributi(tag)
        f = lambda k, d=0.0: float(a.get(k, d))  # noqa: E731
        if nome == "path":
            d = assoluto(a["d"])
        elif nome == "circle":
            d = ellisse(f("cx"), f("cy"), f("r"), f("r"))
        elif nome == "ellipse":
            d = ellisse(f("cx"), f("cy"), f("rx"), f("ry"))
        elif nome == "rect":
            d = rettangolo(f("x"), f("y"), f("width"), f("height"), f("rx"))
        else:
            raise ValueError(f"forma sconosciuta: {tag}")
        # un cerchio pieno ha anche il tratto (lo `stroke` dell'svg vale per tutte le forme)
        tratti.append(d)
        if a.get("fill") == "currentColor":
            pieni.append(d)
    return tratti, pieni


# Icone che servono solo all'interfaccia nativa (ridisegno della schermata principale del 18
# novembre 2026), disegnate come quelle di Lucide: stessa griglia e stesso tratto.
SOLO_NATIVA = {
    # modalità concentrazione: quadrato arrotondato con il punto in mezzo (non sembra lo
    # schermo intero)
    "focus-dot": '<rect x="4" y="4" width="16" height="16" rx="4"/><circle cx="12" cy="12" r="2" fill="currentColor"/>',
    "arrow-left": '<path d="M19 12H5"/><path d="M11 6l-6 6 6 6"/>',
    "maximize": '<path d="M4 9V4h5"/><path d="M20 9V4h-5"/><path d="M4 15v5h5"/><path d="M20 15v5h-5"/>',
    "help-circle": '<circle cx="12" cy="12" r="9"/><path d="M9.6 9.4a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1.1.9-1.1 1.7"/><path d="M12 17h.01"/>',
}


def main() -> None:
    testo = SORGENTE.read_text(encoding="utf-8")
    blocco = testo[testo.index("const ICONS = {") : testo.index("} as const;")]
    voci = re.findall(r'^\s*"?([a-z-]+)"?:\s*\n?\s*\'([^\']*)\'', blocco, flags=re.M)
    voci += list(SOLO_NATIVA.items())
    righe = [
        "// GENERATO da tools/icone_tauri_slint.py dalle icone dell'app Tauri (`Icon.svelte`, stile",
        "// Lucide, licenza ISC): non modificare a mano. Griglia 24 x 24, tratto di 1,75 su 24 (come",
        "// `stroke-width` dell'app Tauri), che cresce con l'icona.",
        "",
        "export component Simbolo inherits Rectangle {",
        "    in property <string> nome;",
        "    in property <color> colore: #eef1f7;",
        "    in property <length> misura: 16px;",
        "    in property <float> tratto: 1.75;",
        "    width: self.misura;",
        "    height: self.misura;",
    ]
    for nome, svg in voci:
        tratti, pieni = percorsi(svg)
        if tratti:
            righe += [
                f'    if root.nome == "{nome}": Path {{',
                "        width: 100%; height: 100%; viewbox-width: 24; viewbox-height: 24;",
                "        stroke: root.colore; stroke-width: root.misura * root.tratto / 24; fill: transparent;",
                "        stroke-line-cap: round; stroke-line-join: round;",
                f'        commands: "{" ".join(tratti)}";',
                "    }",
            ]
        if pieni:
            righe += [
                f'    if root.nome == "{nome}": Path {{',
                "        width: 100%; height: 100%; viewbox-width: 24; viewbox-height: 24;",
                "        fill: root.colore; stroke: transparent;",
                f'        commands: "{" ".join(pieni)}";',
                "    }",
            ]
    righe.append("}")
    DESTINAZIONE.write_text("\n".join(righe) + "\n", encoding="utf-8")
    print(f"{len(voci)} icone in {DESTINAZIONE.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
