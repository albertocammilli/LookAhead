"""Generatore casuale che registra ogni estrazione.

Shuffle, choice, randrange e sample di Python passano tutti da `_randbelow(n)`; choices usa
`random()`. Registrando queste due chiamate il core in Rust può ripetere le stesse estrazioni
(`la_puzzles::rng::ReplayRng`) e deve arrivare agli stessi stati: se chiede un numero in un
intervallo diverso, o in un altro ordine, il test si ferma.
"""
import random


class Recorder(random.Random):
    def __init__(self, seed):
        super().__init__(seed)
        self.log = []

    def _randbelow(self, n):
        v = self._randbelow_with_getrandbits(n)
        self.log.append([n, v])
        return v

    def random(self):
        v = super().random()
        self.log.append([0, v])
        return v

    def take(self):
        """Le estrazioni fatte dall'ultima chiamata: [ampiezza, valore], ampiezza 0 = random()."""
        log, self.log = self.log, []
        return log
