"""Eventi supportati."""

from __future__ import annotations

from cstimerpro.i18n import tr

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
    wca: bool = True
    hint: str = ""

    @property
    def short_name(self) -> str:
        return self.short or self.name

    @property
    def comp_format(self) -> str:
        """Formato di gara WCA: media di 5 o, per i blindfolded, migliore di 3."""
        return "bo3" if self.blind else "ao5"


THREE_SETS = ("oll", "pll", "coll", "zbls", "zbll")

EVENTS: dict[str, Event] = {
    "333": Event("333", "3x3", "cube3", "333", training=THREE_SETS),
    "222": Event("222", "2x2", "cube2", "222", training=("cll", "eg")),
    "444": Event("444", "4x4", "cube4", "444"),
    "333bf": Event("333bf", "3x3 Blindfolded", "cube3", "333ni", blind=True, short="3BLD"),
    "333oh": Event("333oh", "3x3 One-Handed", "cube3", "333", short="3x3 OH", training=THREE_SETS),
    "clock": Event("clock", "Clock", "clock", "clock"),
    "minx": Event("minx", "Megaminx", "megaminx", "minx"),
    "pyram": Event("pyram", "Pyraminx", "pyraminx", "pyram"),
    "skewb": Event("skewb", "Skewb", "skewb", "skewb"),
    "sq1": Event("sq1", "Square-1", "sq1", "sq1"),
}
# ordine della WCA
EVENT_ORDER = ["333", "222", "444", "333bf", "333oh", "clock", "minx", "pyram", "skewb", "sq1"]
WCA_EVENT_ORDER = tuple(EVENT_ORDER)
EVENTS.update({
    "333corners": Event("333corners", "Corners blind 3x3", "cube3", "333corners", blind=True, short="Corners BLD",
                        wca=False, hint=tr('Solo gli angoli sono mescolati: gli spigoli sono già risolti.')),
    "333edges": Event("333edges", "Edges blind 3x3", "cube3", "333edges", blind=True, short="Edges BLD",
                      wca=False, hint=tr('Solo gli spigoli sono mescolati: gli angoli sono già risolti.')),
    # l'identificativo resta "333lsls" (il vecchio nome): è nei dati salvati
    "333lsls": Event("333lsls", "Last slot last layer (LSLL) 3x3", "cube3", "333lsls", short="LSLL 3x3", wca=False,
                     hint=tr("Bianco sotto, verde davanti · risolvi lo slot verde-rosso (davanti a sinistra) e l'ultimo strato.")),
    "222nobar": Event("222nobar", "No bars 2x2", "cube2", "222nobar", wca=False,
                      hint=tr('Nessuna coppia di adesivi adiacenti dello stesso colore sulle sei facce.')),
})
NON_WCA_EVENT_ORDER = ("333corners", "333edges", "333lsls", "222nobar")
# eventi tolti: le loro sessioni si eliminano al caricamento (model.purge_removed_sessions)
REMOVED_EVENTS = ("333cross", "333f2l")
EVENT_ORDER += list(NON_WCA_EVENT_ORDER)
DEFAULT_EVENT = "333"

# tipi di scramble di csTimer -> evento (per l'importazione)
CSTIMER_SCRTYPE = {
    "333lsls": "333lsls", "222nb": "222nobar",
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
