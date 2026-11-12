"""Parti del backup oltre alle sessioni: profilo e obiettivi (personal.json), immagine del
profilo e immagine di sfondo, salvate dentro al JSON in base64, e gare (competitions.json).
Ognuna è facoltativa: i backup delle versioni precedenti hanno solo le sessioni (e le
impostazioni), poi profilo e immagini, e dal 2026-10 le gare. Senza Qt."""

from __future__ import annotations

import base64
import copy
import math
import os

from .progress import migrate_goals

# immagini più grandi di così non entrano nel backup (il JSON diventerebbe enorme)
MAX_IMAGE_BYTES = 25 * 1024 * 1024


def _read_file(path: str) -> dict | None:
    if not path or not os.path.isfile(path):
        return None
    try:
        if os.path.getsize(path) > MAX_IMAGE_BYTES:
            return None
        with open(path, "rb") as f:
            raw = f.read()
    except OSError:
        return None
    return {"name": os.path.basename(path), "data": base64.b64encode(raw).decode("ascii")}


def oversized_images(personal: dict, settings: dict | None) -> list[tuple[str, int]]:
    """Immagini che restano fuori dal backup perché oltre `MAX_IMAGE_BYTES`:
    [("avatar" o "background", MB arrotondati per eccesso)]."""
    out = []
    for key, path in (("avatar", personal.get("avatar", "")), ("background", (settings or {}).get("bg_image", ""))):
        try:
            size = os.path.getsize(path) if path and os.path.isfile(path) else 0
        except OSError:
            continue
        if size > MAX_IMAGE_BYTES:
            out.append((key, math.ceil(size / 2 ** 20)))
    return out


def pack_extras(personal: dict, settings: dict | None, competitions: dict | None = None) -> dict:
    """Profilo, obiettivi, immagini e gare (`CompetitionStore.to_data`) da aggiungere al backup."""
    files = {}
    avatar = _read_file(personal.get("avatar", ""))
    if avatar:
        files["avatar"] = avatar
    background = _read_file((settings or {}).get("bg_image", ""))
    if background:
        files["background"] = background
    out = {"personal": copy.deepcopy(personal), "files": files}
    if competitions is not None:
        out["competitions"] = copy.deepcopy(competitions)
    return out


def backup_counts(data: dict) -> tuple[int, int]:
    """(sessioni, tempi) del backup per la domanda di conferma, senza fidarsi della forma."""
    sessions = data.get("sessions") if isinstance(data.get("sessions"), list) else []
    solves = sum(len(x["solves"]) for x in sessions if isinstance(x, dict) and isinstance(x.get("solves"), list))
    return len(sessions), solves


def competition_count(data: dict) -> int | None:
    """Gare nel backup; None se il backup non le contiene (versioni precedenti): allora
    quelle attuali restano."""
    comps = data.get("competitions")
    if not isinstance(comps, dict):
        return None
    rounds = comps.get("rounds", [])
    return len(rounds) if isinstance(rounds, list) else 0


def restore_files(data: dict, folder: str) -> dict[str, str]:
    """Scrive in `folder` le immagini del backup: {"avatar": percorso, "background": percorso}."""
    out = {}
    files = data.get("files") if isinstance(data.get("files"), dict) else {}
    for key, prefix in (("avatar", "avatar"), ("background", "sfondo")):
        item = files.get(key)
        if not isinstance(item, dict) or not isinstance(item.get("data"), str):
            continue
        try:
            raw = base64.b64decode(item["data"], validate=True)
        except (ValueError, TypeError):
            continue
        ext = os.path.splitext(str(item.get("name", "")))[1].lower() or ".png"
        if ext not in (".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"):
            ext = ".png"
        path = os.path.join(folder, f"{prefix}_ripristinato{ext}")
        try:
            os.makedirs(folder, exist_ok=True)
            with open(path, "wb") as f:
                f.write(raw)
        except OSError:
            continue
        out[key] = path
    return out


def restored_personal(data: dict, avatar_path: str | None) -> dict | None:
    """Profilo e obiettivi del backup, con l'immagine appena scritta (None se non ci sono)."""
    personal = data.get("personal")
    if not isinstance(personal, dict):
        return None
    # le chiavi che mancano (o del tipo sbagliato) tornano ai valori di un profilo nuovo
    out = {"name": "", "bio": "", "goals": []}
    out.update(copy.deepcopy(personal))
    for key, kind in (("name", str), ("bio", str), ("goals", list)):
        if not isinstance(out[key], kind):
            out[key] = kind()
    out["avatar"] = avatar_path or ""
    return migrate_goals(out)
