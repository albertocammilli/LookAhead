"""Dati d'oro di profilo e obiettivi salvati: `personal.json` come lo scrive l'app Python, lo
stesso file com'era prima di `goals_version`, e un backup con profilo, obiettivi, gare e
immagini (`backup.pack_extras`), con quello che l'app Python ne ricava.

Le date sono numeri fissi (niente ora locale): si può esportare con qualsiasi fuso.
"""
import base64
import copy
import os
import struct
import tempfile
import zlib

from .base import ms, write

from cstimerpro import backup, timefmt  # noqa: E402
from cstimerpro import progress as pr  # noqa: E402
from cstimerpro.model import FORMAT, FORMAT_VERSION, Session, Solve  # noqa: E402
from cstimerpro.timefmt import PEN_DNF, PEN_OK, PEN_PLUS2  # noqa: E402

NOW = 1_795_000_000.0
DAY = 86400.0
# dove stavano le immagini sul PC dell'app Python: nel backup resta il percorso, non il file
AVATAR_PATH = "C:\\Users\\utente\\AppData\\Roaming\\LookAhead\\avatar.png"
BACKGROUND_PATH = "C:\\Users\\utente\\Pictures\\sfondo.png"


def fmt(v):
    return timefmt.format_ms(int(v), False, ".")


def png(width, height, rgb):
    """Un PNG a tinta unita, scritto a mano: sempre gli stessi byte."""
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
    rows = b"".join(b"\x00" + bytes(rgb) * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def make_sessions():
    first = Session(name="Sessione 1 (3x3)", event="333", id="aaaa1111bbbb", created=NOW - 40 * DAY, used=NOW - DAY)
    for i, (raw, pen) in enumerate(((12340, PEN_OK), (15010, PEN_PLUS2), (9870, PEN_OK), (20000, PEN_DNF))):
        first.solves.append(Solve(raw, pen, "R U R' U'", NOW - 30 * DAY + 60.0 * i, "bella" if i == 2 else ""))
    second = Session(name="Blind di sera", event="333bf", id="cccc2222dddd", created=NOW - 20 * DAY, used=NOW - 2 * DAY)
    second.solves.append(Solve(95000, PEN_OK, "F2 D", NOW - 19 * DAY))
    return [first, second]


def make_goals():
    """Un obiettivo per tipo, come li crea l'app, più quelli finiti e scaduti."""
    measurable = pr.new_measurable_goal
    goals = [
        pr.new_goal("  Imparare tutta la ZBLL  ", 60 * DAY, NOW - 5 * DAY),
        pr.new_goal("Ripassare le OLL", 7 * DAY, NOW - 6 * DAY, "333", "aaaa1111bbbb"),
        measurable("record", "333", None, NOW - 3 * DAY, "duration", 30 * DAY, "ao12", 15000.0, 1, 16200.5, fmt),
        measurable("count", "333", "aaaa1111bbbb", NOW - 2 * DAY, "duration", 14 * DAY, "ao5", 12000.0, 10, None, fmt),
        measurable("count", None, None, NOW - 2 * DAY, "duration", 14 * DAY, "single", None, 100, None, fmt),
        measurable("streak", "333", None, NOW - DAY, "duration", 10 * DAY, "single", None, 20, None, fmt),
        measurable("daily", "333", None, NOW - DAY, "duration", 10 * DAY, "single", 20000.0, 30, None, fmt, 7, True),
        measurable("pb", "333", None, NOW - 4 * DAY, "duration", 20 * DAY, "single", 9870.0, 1, 11200.0, fmt),
        measurable("daymean", "333", None, NOW - DAY, "duration", 10 * DAY, "single", 14000.0, 12, None, fmt, 3, False),
        measurable("success", "333bf", "cccc2222dddd", NOW - DAY, "duration", 10 * DAY, "single", None, 50, None, fmt,
                   pct=90),
        # scaduto e ancora al suo posto, scaduto e chiuso con la ×
        measurable("record", "333", None, NOW - 10 * DAY, "duration", 2 * DAY, "single", 8000.0, 1, None, fmt),
        measurable("count", "222", None, NOW - 12 * DAY, "duration", 3 * DAY, "mo3", 4000.0, 5, None, fmt),
    ]
    # completato, con l'istante
    goals[1].update(done=True, completed=NOW - 4 * DAY)
    goals[11]["archived"] = True
    # un periodo di calendario: la scadenza è già nel file, il periodo cambia solo la frase
    month = measurable("count", "333", None, NOW - DAY, "duration", 12 * DAY, "single", 15000.0, 200, None, fmt)
    month["period"] = "month"
    month["text"] = pr.goal_text(month, fmt)
    goals.append(month)
    # gli identificativi dell'app sono casuali: qui fissi
    for i, goal in enumerate(goals):
        goal["id"] = f"{i + 1:032x}"
    return goals


# file rovinati a mano: questi obiettivi non si possono leggere
BROKEN = ["non un obiettivo", {"id": "senza-date", "text": "x"},
          {"id": "tipo-sconosciuto", "text": "x", "created": NOW, "deadline": NOW + DAY, "done": False, "kind": "boh",
           "count": 1}]


def expected(personal):
    """Quello che l'app Python tiene degli obiettivi del file a `NOW`, dopo la migrazione."""
    data = pr.migrate_goals(copy.deepcopy(personal), NOW)
    rows = []
    for goal in data["goals"]:
        if not isinstance(goal, dict) or "created" not in goal or goal.get("kind") not in (None, *pr.GOAL_KINDS):
            continue
        rows.append({
            "id": goal["id"], "text": pr.goal_text(goal, fmt) if goal.get("kind") else goal["text"],
            "created": ms(goal["created"]), "deadline": ms(goal["deadline"]),
            "completed": ms(goal["completed"]) if goal.get("completed") is not None else None,
            "event": goal.get("event"), "session": goal.get("session"), "kind": goal.get("kind"),
            "done": bool(goal.get("done")), "archived": bool(goal.get("archived")),
            "status": pr.goal_status(goal, NOW), "place": pr.goal_place(goal, NOW),
        })
    return rows


def export():
    sessions = make_sessions()
    goals = make_goals()
    personal = dict(name="Ada Rossi", bio="CFOP, 3x3 e blind · sub-12 entro l'anno", avatar=AVATAR_PATH,
                    goals=goals + BROKEN, goals_version=pr.GOALS_VERSION)
    # com'era prima che gli obiettivi scaduti restassero al loro posto: senza versione
    old = {k: copy.deepcopy(v) for k, v in personal.items() if k != "goals_version"}
    settings = {"language": "it", "millis": False, "bg_image": BACKGROUND_PATH, "bg_image_opacity": 40}
    competitions = {"rounds": [], "limits": {}}
    avatar, background = png(4, 4, (220, 60, 40)), png(16, 9, (30, 60, 120))
    with tempfile.TemporaryDirectory() as folder:
        paths = {}
        for name, data in (("avatar.png", avatar), ("sfondo.png", background)):
            paths[name] = os.path.join(folder, name)
            with open(paths[name], "wb") as f:
                f.write(data)
        # il backup come lo scrive `Store.export_file` con le parti di `pack_extras`
        document = {"format": FORMAT, "version": FORMAT_VERSION, "current": sessions[1].id,
                    "sessions": [s.to_json() for s in sessions], "exported": NOW, "settings": dict(settings)}
        document.update(backup.pack_extras(dict(personal, avatar=paths["avatar.png"]),
                                           dict(settings, bg_image=paths["sfondo.png"]), competitions))
        document["personal"]["avatar"] = AVATAR_PATH
        # e come lo rilegge: le immagini scritte in una cartella, il profilo con gli obiettivi
        files = backup.restore_files(document, os.path.join(folder, "ripristino"))
        restored = backup.restored_personal(document, files.get("avatar"))
        with open(files["avatar"], "rb") as f:
            assert f.read() == avatar
        with open(files["background"], "rb") as f:
            assert f.read() == background
    assert restored["goals_version"] == pr.GOALS_VERSION and len(restored["goals"]) == len(goals) + len(BROKEN)
    # un backup di prima del profilo: solo le sessioni
    plain = {k: document[k] for k in ("format", "version", "current", "sessions")}
    assert backup.restored_personal(plain, None) is None and backup.competition_count(plain) is None
    write("personal.json", {
        "now": ms(NOW),
        "sessions": {"sessions": [s.to_json() for s in sessions], "current": sessions[0].id},
        "settings": settings,
        "personal": personal,
        "goals": expected(personal),
        "personal_old": old,
        "goals_old": expected(old),
        "skipped": len(BROKEN),
        "avatar": base64.b64encode(avatar).decode("ascii"),
        "background": base64.b64encode(background).decode("ascii"),
        "backup": document,
        "backup_plain": plain,
        "restored": {"name": restored["name"], "bio": restored["bio"], "goals": len(goals)},
    })
