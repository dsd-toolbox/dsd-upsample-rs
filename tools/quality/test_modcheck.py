#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Unit tests of modcheck.py: what counts as a pass. No audioproof needed (`python3 -I test_modcheck.py`)."""
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import modcheck as mc  # noqa: E402


def result(rates=("DSD512", "DSD1024"), bad=(), errors=()):
    rows = [{"key": k, "value": 9.0, "limit": 3.0 if k == "overload_dr_loss_db" else 0.0, "pass": k not in bad}
            for k in ("noise_20k_dbfs", "overload_dr_loss_db")]
    return {"pass": not bad and not errors,
            "rates": [{"name": n, "verdict": rows, "errors": list(errors)} for n in rates]}


class Verdict(unittest.TestCase):
    def test_all_rows_met(self):
        self.assertEqual(mc.verdict(result(), mc.HIGH), (True, []))

    def test_a_missed_row_fails_at_each_rate(self):
        ok, why = mc.verdict(result(bad=["noise_20k_dbfs"]), mc.HIGH)
        self.assertFalse(ok)
        self.assertEqual(len(why), 2)

    def test_an_absent_rate_is_not_a_pass(self):
        ok, why = mc.verdict(result(rates=["DSD512"]), mc.HIGH)
        self.assertFalse(ok)
        self.assertIn("DSD1024: not measured", why)

    def test_a_rate_without_rows_is_not_a_pass(self):
        r = result()
        r["rates"][1]["verdict"] = []
        self.assertFalse(mc.verdict(r, mc.HIGH)[0])

    def test_a_failed_conversion_is_not_a_pass(self):
        self.assertFalse(mc.verdict(result(errors=["silence: command failed (1)"]), mc.HIGH)[0])

    def test_the_burst_row_counts_for_pcm(self):
        self.assertFalse(mc.verdict(result(bad=["overload_dr_loss_db"]), mc.HIGH)[0])


class KnownMiss(unittest.TestCase):
    KEY = ("order5-pcm", "DSD512", "dr_100k_db")

    def judge(self, case, value, rate="DSD512", key="dr_100k_db"):
        res = result()
        for r in res["rates"]:
            if r["name"] == rate:
                r["verdict"] = [{"key": key, "kind": "min", "value": value, "limit": 114.0, "pass": value >= 114.0}]
        return mc.verdict(res, mc.HIGH, case)[0]

    def test_only_the_documented_ones(self):
        self.assertEqual(list(mc.KNOWN_MISSES), [self.KEY, ("dsd64-default", "DSD64", "overload_dr_loss_db")])
        self.assertTrue(self.judge("order5-pcm", 109.0))

    def test_it_may_not_get_worse(self):
        self.assertFalse(self.judge("order5-pcm", 108.8))

    def test_a_maximum_has_a_ceiling(self):
        row = {"key": "overload_dr_loss_db", "kind": "max", "value": 6.5}
        self.assertEqual(mc.known_miss("dsd64-default", "DSD64", row), 6.7)
        self.assertIsNone(mc.known_miss("dsd64-default", "DSD64", dict(row, value=6.8)))
        self.assertIsNone(mc.known_miss("dsd128-default", "DSD128", row))

    def test_nothing_else_is_excused(self):
        self.assertFalse(self.judge("order6-pcm", 113.9))
        self.assertFalse(self.judge("order5-pcm", 109.0, rate="DSD1024"))
        self.assertFalse(self.judge("order5-pcm", 113.0, key="dr_50k_db"))


class BelowDsd512(unittest.TestCase):
    """The defaults at DSD64 to DSD256: only the rows that do not depend on the rate."""

    def judge(self, bad=(), leave_out=(), case="dsd128-default", rate="DSD128"):
        keys = [k for k in (*mc.BEHAVIOUR, "noise_100k_dbfs") if k not in leave_out]
        rows = [{"key": k, "kind": "max", "value": 9.0, "limit": 0.0, "pass": k not in bad} for k in keys]
        res = {"rates": [{"name": rate, "verdict": rows, "errors": []}]}
        return mc.verdict(res, [rate[3:]], case, mc.BEHAVIOUR)[0]

    def test_noise_above_the_band_is_not_judged(self):
        self.assertTrue(self.judge(bad=["noise_100k_dbfs"]))

    def test_every_behaviour_row_counts_and_must_be_there(self):
        for k in mc.BEHAVIOUR:
            self.assertFalse(self.judge(bad=[k]), k)
            self.assertFalse(self.judge(leave_out=[k]), k)

    def test_they_get_pcm(self):
        """A name that ends in -dsd64 gets a DSD64 source, which DSD64 output refuses."""
        self.assertFalse([c for c in mc.LOW if c.endswith("-dsd64")])

    def test_the_cases_exist_and_one_is_a_control(self):
        self.assertEqual([c for c in mc.LOW if not mc.CASES[c][2]], ["control-dsd64-order6"])


class Ramp(unittest.TestCase):
    def test_a_line_stands_out_and_the_ramp_itself_does_not_count(self):
        f = [100, 200, 1000, 5000, 20000, 30000]
        self.assertEqual(mc.line_over_median({"f": f, "db": [[50, 1, 1, 1, 2, 60]]}), 1)
        self.assertEqual(mc.line_over_median({"f": f, "db": [[50, 1, 31, 1, 1, 60]]}), 30)

    def test_the_limits_are_order_6_and_a_tolerance(self):
        self.assertTrue(mc.ramp_good("dsd64-ramp", 24.0, -44.12, [0, 0, 0]))
        self.assertFalse(mc.ramp_good("dsd64-ramp", 24.1, -45.12, [0, 0, 0]))
        self.assertFalse(mc.ramp_good("dsd64-ramp", 12.0, -44.0, [0, 0, 0]))
        self.assertFalse(mc.ramp_good("dsd64-ramp", 12.0, -45.12, [0, 1, 0]))

    def test_the_file_is_a_ramp(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "r.wav"
            mc.write_ramp(p, 1)
            self.assertEqual(mc.dut.wav(p), (44100, 1, 44100))
            x = struct.unpack("<44100f", p.read_bytes()[44:])
        self.assertAlmostEqual(x[0], -0.02, 6)
        self.assertAlmostEqual(x[22050], 0.0, 6)
        self.assertAlmostEqual(x[-1], 0.02, 5)


class Control(unittest.TestCase):
    def test_the_control_must_fail_on_a_measurement(self):
        self.assertTrue(mc.as_expected("control-second-order", False, True))
        self.assertFalse(mc.as_expected("control-second-order", True, True))
        self.assertFalse(mc.as_expected("control-second-order", False, False))  # it did not run: proves nothing

    def test_a_shipped_order_must_pass(self):
        self.assertTrue(mc.as_expected("order6-pcm", True, True))
        self.assertFalse(mc.as_expected("order6-pcm", False, True))


if __name__ == "__main__":
    unittest.main()
