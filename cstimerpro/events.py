"""Eventi supportati."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Event:
    id: str
    name: str
    puzzle: str          # modello: cube2 / cube3 / cube4 / megaminx / pyraminx / skewb / sq1 / clock
    scrambler: str       # generatore: 333 / 333ni / 222 / 444 / minx / pyram / skewb / sq1 / clock
    blind: bool = False
    short: str = ""      # nome breve (nei nomi delle sessioni)
    training: tuple[str, ...] = ()   # gruppi di casi allenabili (vedi cases.py)

    @property
    def short_name(self) -> str:
        return self.short or self.name

    @property
    def comp_format(self) -> str:
        """Formato di gara WCA: media di 5 o, per i blindfolded, migliore di 3."""
        return "bo3" if self.blind else "ao5"


EVENTS: dict[str, Event] = {
    "333": Event("333", "3x3", "cube3", "333", training=("oll", "pll")),
    "222": Event("222", "2x2", "cube2", "222", training=("cll",)),
    "444": Event("444", "4x4", "cube4", "444"),
    "333bf": Event("333bf", "3x3 Blindfolded", "cube3", "333ni", blind=True, short="3BLD"),
    "333oh": Event("333oh", "3x3 One-Handed", "cube3", "333", short="3x3 OH", training=("oll", "pll")),
    "clock": Event("clock", "Clock", "clock", "clock"),
    "minx": Event("minx", "Megaminx", "megaminx", "minx"),
    "pyram": Event("pyram", "Pyraminx", "pyraminx", "pyram"),
    "skewb": Event("skewb", "Skewb", "skewb", "skewb"),
    "sq1": Event("sq1", "Square-1", "sq1", "sq1"),
}
# ordine della WCA
EVENT_ORDER = ["333", "222", "444", "333bf", "333oh", "clock", "minx", "pyram", "skewb", "sq1"]
DEFAULT_EVENT = "333"

# tipi di scramble di csTimer -> evento (per l'importazione)
CSTIMER_SCRTYPE = {
    "333": "333", "333o": "333", "3336": "333", "333noob": "333",
    "222so": "222", "222o": "222", "2226": "222", "222": "222",
    "444wca": "444", "444m": "444", "444": "444", "444o": "444",
    "pyrso": "pyram", "pyro": "pyram", "pyrm": "pyram",
    "skbso": "skewb", "skbo": "skewb", "skb": "skewb",
    "mgmp": "minx", "mgmc": "minx", "mgmo": "minx", "minx": "minx",
    "sqrs": "sq1", "sq1h": "sq1", "sq1t": "sq1", "sqrcsp": "sq1",
    "clkwca": "clock", "clk": "clock", "clko": "clock", "clkc": "clock", "clke": "clock",
    "333ni": "333bf", "333bf": "333bf",
    "333oh": "333oh",
}


def get_event(event_id: str) -> Event:
    return EVENTS.get(event_id, EVENTS[DEFAULT_EVENT])
