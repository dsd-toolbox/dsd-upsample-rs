#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Unit tests of the arithmetic and the warning in perf.py (`python3 -I test_perf.py`)."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import perf  # noqa: E402


class Fastest(unittest.TestCase):
    def test_change_is_of_the_medians(self):
        t = {"new": [9.0, 9.5, 1.0], "old": [10.0, 10.0, 99.0]}
        self.assertAlmostEqual(perf.change_pct(t, "old"), -10.0)

    def test_warns_only_beyond_the_limit(self):
        got = perf.warnings([("a", -3.1), ("b", -3.0), ("c", -2.9), ("d", 5.0)], "v0.2.0", 3.0)
        self.assertEqual(len(got), 1)
        self.assertIn("a: -3.10 % against v0.2.0", got[0])

    def test_the_named_release_is_pinned(self):
        here = Path(__file__).resolve().parent
        lines = lambda f: [x.split() for x in (here / f).read_text().splitlines() if x and not x.startswith("#")]  # noqa: E731
        (name,), = lines("fastest-release.txt")
        self.assertIn(name, [x[0] for x in lines("previous-releases.txt")])


if __name__ == "__main__":
    unittest.main()
