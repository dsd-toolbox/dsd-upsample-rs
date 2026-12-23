#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Unit tests of modcheck.py: what counts as a pass. No dsd-measure needed (`python3 -I test_modcheck.py`)."""
import sys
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
