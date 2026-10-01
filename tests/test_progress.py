"""Scadenze reali, giorni consecutivi, record dopo una solve, obiettivi giornalieri."""
import math
import time
import unittest
from collections import Counter
from datetime import date, datetime

import numpy as np

from cstimerpro.progress import (new_goal, countdown, streak_state, record_hits, STREAK_LEVELS, goal_progress,
                                 new_measurable_goal)
from cstimerpro.model import Session, Solve
from cstimerpro.timefmt import PEN_DNF, round_avg


def record_messages(*args, **kwargs):
    return [m for _, m in record_hits(*args, **kwargs)]


class ProgressTests(unittest.TestCase):
    def test_deadline_survives_restart(self):
        g = new_goal('  Allenare F2L  ', 90061, now=100)
        self.assertEqual(g['text'], 'Allenare F2L')
        self.assertEqual(countdown(g, 100), '1 g 01:01:01')
        self.assertEqual(countdown(dict(g), 90161), 'Scaduto')
        g['done'] = True
        self.assertEqual(countdown(g, 200000), 'Completato')
        for text, duration in [('', 5), ('ok', 0), ('ok', float('inf'))]:
            with self.assertRaises(ValueError):
                new_goal(text, duration)

    def test_streak_thresholds_and_yesterday(self):
        today = date(2026, 9, 22)
        o = today.toordinal()
        for n, color in STREAK_LEVELS:
            days = set(range(o-n+1, o+1))
            self.assertEqual(streak_state(days, today), (n, True, color))
        self.assertEqual(streak_state({o-1, o-2}, today), (2, False, '#858991'))
        self.assertEqual(streak_state({o-2}, today)[0], 0)
        self.assertEqual(streak_state({o, o-2}, today)[0], 1)

    def test_records_separate_events_and_sessions(self):
        now = datetime(2026, 9, 22, 12).timestamp()
        a = Session('A', '333', solves=[Solve(20000, date=now-100), Solve(19000, date=now)])
        b = Session('B', '222', solves=[Solve(1000, date=now-200)])
        for s in (a, b):
            s.stats.recompute(s.solves, False)
        self.assertEqual(len(record_messages([a, b], a, ['single'], ['day', 'week', 'month'])), 1)
        a.solves.append(Solve(19000, date=now+1))
        a.stats.recompute(a.solves, False)
        self.assertEqual(record_messages([a, b], a, ['single'], ['day']), [])
        self.assertEqual(record_messages([a, b], a, ['ao5'], ['day']), [])

    def test_first_record_and_dnf_are_silent(self):
        a = Session('A', '333', solves=[Solve(1000)])
        a.stats.recompute(a.solves, False)
        self.assertEqual(record_messages([a], a, ['single'], ['day']), [])

    def test_unopened_session_counts_for_records(self):
        now = datetime(2026, 9, 22, 12).timestamp()
        a = Session('A', '333', solves=[Solve(18000, date=now-10), Solve(15000, date=now)])
        b = Session('Non aperta', '333', solves=[Solve(14000, date=now-20)])
        a.stats.recompute(a.solves, False)
        self.assertEqual(record_messages([a, b], a, ['single'], ['day']), [])
        self.assertEqual(record_messages([a], a, ['single'], ['day']), ['Miglior singolo del giorno!'])
        a.solves.append(Solve(100, penalty=-1))
        a.stats.recompute(a.solves, False)
        self.assertEqual(record_messages([a], a, ['single'], ['day']), [])


def _slow_day_goals(vals, dates, need_daily, need_mean, target, millis):
    """Come erano calcolati prima, una data e un giorno alla volta."""
    days = np.array([date.fromtimestamp(d).toordinal() for d in dates])
    per_day = Counter(days[vals < target].tolist())
    good = sorted(d for d, c in per_day.items() if c >= need_daily)
    means, counts = {}, {}
    for d in np.unique(days):
        v = vals[days == d]
        ok = v[np.isfinite(v)]
        counts[int(d)] = int(v.size)
        means[int(d)] = float(round_avg(float(ok.mean()), millis)) if ok.size else math.inf
    full = [d for d in means if counts[d] >= need_mean]
    return good, sorted(d for d in full if means[d] < target), min((means[d] for d in full), default=math.inf)


class DayGoalTests(unittest.TestCase):
    def test_vectorized_days_match_the_slow_version(self):
        """Giorni locali calcolati in blocco: stessi risultati di prima, anche con l'ora legale."""
        rng = np.random.default_rng(11)
        start, end = datetime(2025, 3, 1).timestamp(), datetime(2026, 11, 30).timestamp()
        dates = np.sort(np.round(rng.uniform(start, end, 4000), 3))
        # attorno alle mezzanotti dei cambi d'ora (30/03/2025, 26/10/2025, 29/03/2026, 25/10/2026)
        for d in (datetime(2025, 3, 30), datetime(2025, 10, 26), datetime(2026, 3, 29), datetime(2026, 10, 25)):
            dates = np.concatenate([dates, d.timestamp() + np.arange(-7200, 14400, 900.5)])
        dates = np.sort(dates)
        raws = rng.integers(9000, 16000, dates.size)
        pens = np.where(rng.random(dates.size) < 0.05, PEN_DNF, 0)
        s = Session("S", "333", solves=[Solve(int(r), int(p), date=float(t)) for r, p, t in zip(raws, pens, dates)])
        for millis in (False, True):
            vals = s.ensure_stats(millis).vals
            good, good_mean, best = _slow_day_goals(vals, dates, 3, 4, 12500, millis)
            for days in (1, 5):
                daily = new_measurable_goal("daily", "333", None, start - 1, "duration", end - start + 2, count=3,
                                            target=12500, days=days)
                p = goal_progress(daily, [s], millis, today=date(2026, 11, 30))
                self.assertEqual(p["value"], len(good))
                mean = new_measurable_goal("daymean", "333", None, start - 1, "duration", end - start + 2,
                                           count=4, target=12500, days=days)
                p = goal_progress(mean, [s], millis, today=date(2026, 11, 30))
                self.assertEqual((p["value"], p["best"]), (len(good_mean), best))

    def test_day_goals_are_fast(self):
        rng = np.random.default_rng(3)
        t0 = datetime(2024, 1, 1).timestamp()
        dates = np.sort(t0 + rng.uniform(0, 700 * 86400, 20000))
        s = Session("S", "333", solves=[Solve(int(v), date=float(t))
                                        for v, t in zip(rng.integers(9000, 16000, dates.size), dates)])
        s.ensure_stats(False)
        goals = [new_measurable_goal(kind, "333", None, t0, "duration", 800 * 86400, count=3, target=12000, days=5)
                 for kind in ("daily", "daymean")]
        goal_progress(goals[0], [s], False)
        began = time.perf_counter()
        for goal in goals * 5:
            goal_progress(goal, [s], False)
        self.assertLess((time.perf_counter() - began) / 10, 0.02)          # prima 50-60 ms ciascuno


if __name__ == '__main__':
    unittest.main()
