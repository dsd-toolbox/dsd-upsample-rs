#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Unit tests of instructions.py (`python3 -I test_instructions.py`); no valgrind needed."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import instructions as ins  # noqa: E402


class Count(unittest.TestCase):
    def test_parse(self):
        self.assertEqual(ins.parse("==1== I refs:        1,234,567\n"), 1234567)
        self.assertEqual(ins.parse("==1== I   refs:      42\n"), 42)
        with self.assertRaises(SystemExit):
            ins.parse("valgrind: not found")

    def test_warning_above_one_percent_only(self):
        stored = {"a": 1000, "b": 1000, "c": 1000}
        a, b, c = ins.compare({"a": 1011, "b": 1010, "c": 900}, stored)
        self.assertTrue(a.startswith("WARNING"))
        self.assertFalse(b.startswith("WARNING"))
        self.assertFalse(c.startswith("WARNING"))

    def test_a_case_without_a_count_is_said(self):
        self.assertIn("no stored count", ins.compare({"a": 5}, {})[0])


if __name__ == "__main__":
    unittest.main()
