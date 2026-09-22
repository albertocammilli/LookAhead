import unittest
import numpy as np
from cstimerpro.stats import rolling_average, average_of


class RollingPartitionTests(unittest.TestCase):
    def test_matches_sorted_reference_with_dnf_and_rounding(self):
        rng = np.random.default_rng(919)
        vals = rng.integers(8001, 65000, size=1205).astype(float)
        vals[rng.choice(vals.size, 65, replace=False)] = np.inf
        for millis in (False, True):
            for n in (5, 12, 50, 100, 1000):
                expected = np.full(vals.size, np.nan)
                for i in range(n-1, vals.size):
                    expected[i] = average_of(vals[i-n+1:i+1], millis)
                np.testing.assert_array_equal(rolling_average(vals, n, millis), expected)
