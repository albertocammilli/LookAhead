"""Scadenze reali, giorni consecutivi e record dopo una solve."""
import unittest
from datetime import date, datetime
from cstimerpro.progress import new_goal, countdown, streak_state, record_hits, STREAK_LEVELS
from cstimerpro.model import Session, Solve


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


if __name__ == '__main__':
    unittest.main()
