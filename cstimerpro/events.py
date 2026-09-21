"""Eventi supportati."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Event:
    id: str
    name: str
    puzzle: str          # modello geometrico: cube2 / cube3 / pyraminx / skewb
    scrambler: str       # generatore: 333 / 333ni / 222 / pyram / skewb
    blind: bool = False
    short: str = ""      # nome breve (nei nomi delle sessioni)

    @property
    def short_name(self) -> str:
        return self.short or self.name


EVENTS: dict[str, Event] = {
    "333": Event("333", "3x3", "cube3", "333"),
    "222": Event("222", "2x2", "cube2", "222"),
    "pyram": Event("pyram", "Pyraminx", "pyraminx", "pyram"),
    "skewb": Event("skewb", "Skewb", "skewb", "skewb"),
    "333bf": Event("333bf", "3x3 Blindfolded", "cube3", "333ni", blind=True, short="3BLD"),
    "333oh": Event("333oh", "3x3 One-Handed", "cube3", "333", short="3x3 OH"),
}
EVENT_ORDER = ["333", "222", "pyram", "skewb", "333bf", "333oh"]
DEFAULT_EVENT = "333"

# tipi di scramble di csTimer -> evento (per l'importazione)
CSTIMER_SCRTYPE = {
    "333": "333", "333o": "333", "3336": "333", "333noob": "333",
    "222so": "222", "222o": "222", "2226": "222", "222": "222",
    "pyrso": "pyram", "pyro": "pyram", "pyrm": "pyram",
    "skbso": "skewb", "skbo": "skewb", "skb": "skewb",
    "333ni": "333bf", "333bf": "333bf",
    "333oh": "333oh",
}


def get_event(event_id: str) -> Event:
    return EVENTS.get(event_id, EVENTS[DEFAULT_EVENT])
