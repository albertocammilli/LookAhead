"""Physical cube colours for each of the 24 possible viewing orientations."""

from cstimerpro.i18n import tr

COLORS = {"white": tr('Bianco'), "yellow": tr('Giallo'), "green": tr('Verde'), "blue": tr('Blu'),
          "red": tr('Rosso'), "orange": tr('Arancione')}
VECTORS = {"white": (0, 1, 0), "yellow": (0, -1, 0), "green": (0, 0, 1),
           "blue": (0, 0, -1), "red": (1, 0, 0), "orange": (-1, 0, 0)}
FACES = dict(zip(VECTORS, "UDFBRL"))


def fronts(top: str) -> list[str]:
    up = VECTORS.get(top, VECTORS["yellow"])
    return [name for name, v in VECTORS.items() if sum(a * b for a, b in zip(up, v)) == 0]


def face_order(top: str = "yellow", front: str = "green") -> str:
    """Source faces in the model's URFDLB order; right = up cross front."""
    up, forward = VECTORS[top], VECTORS[front]
    if front not in fronts(top):
        raise ValueError("Top and front must be adjacent colours")
    right = (up[1] * forward[2] - up[2] * forward[1],
             up[2] * forward[0] - up[0] * forward[2],
             up[0] * forward[1] - up[1] * forward[0])
    reverse = {v: FACES[c] for c, v in VECTORS.items()}
    axes = (up, right, forward)
    return "".join(reverse[v] for v in (*axes, *(tuple(-x for x in v) for v in axes)))
