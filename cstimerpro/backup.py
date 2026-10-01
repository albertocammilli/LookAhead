"""Parti del backup oltre alle sessioni: profilo e obiettivi (personal.json), immagine del
profilo e immagine di sfondo, salvate dentro al JSON in base64. Senza Qt."""

from __future__ import annotations

import base64
import copy
import os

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


def pack_extras(personal: dict, settings: dict | None) -> dict:
    """Profilo, obiettivi e immagini da aggiungere al backup."""
    files = {}
    avatar = _read_file(personal.get("avatar", ""))
    if avatar:
        files["avatar"] = avatar
    background = _read_file((settings or {}).get("bg_image", ""))
    if background:
        files["background"] = background
    return {"personal": copy.deepcopy(personal), "files": files}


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
    personal = copy.deepcopy(personal)
    personal["avatar"] = avatar_path or ""
    return personal
