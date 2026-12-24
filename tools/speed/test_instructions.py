#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Unit tests of instructions.py (`python3 -I test_instructions.py`); no valgrind needed."""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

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

    def test_cases_do_not_meet_each_others_output(self):
        """The command line refuses an output that exists; the stand-ins here do the same."""
        with tempfile.TemporaryDirectory() as d:
            for name, text in (("cli", '[ ! -e "$2" ] || exit 2\n: > "$2"\n'),
                               ("valgrind", 'while [ "${1#--}" != "$1" ]; do shift; done\n"$@" || exit\necho "I refs: 7" >&2\n')):
                p = Path(d, name)
                p.write_text("#!/bin/sh\n" + text)
                p.chmod(0o755)
            with mock.patch.dict(os.environ, PATH=d + os.pathsep + os.environ["PATH"]):
                self.assertEqual(ins.count(str(Path(d, "cli"))), dict.fromkeys(ins.CASES, 7))


if __name__ == "__main__":
    unittest.main()
