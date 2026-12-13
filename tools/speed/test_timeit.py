# SPDX-License-Identifier: MIT OR Apache-2.0
"""Unit tests for tools/speed/timeit.py (the wall/RSS/CPU wrapper used by baseline.sh).

    python3 -I tools/speed/test_timeit.py
"""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "timeit.py"


def run(out, *cmd):
    return subprocess.run([sys.executable, "-I", str(SCRIPT), str(out), *cmd], capture_output=True)


class TimeitTests(unittest.TestCase):
    def test_writes_four_fields(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "t.txt"
            r = run(out, sys.executable, "-c", "pass")
            self.assertEqual(r.returncode, 0)
            text = out.read_text()
            self.assertTrue(text.endswith("\n"))
            f = text.split()
            self.assertEqual(len(f), 4)
            wall, rss, user, sys_t = float(f[0]), int(f[1]), float(f[2]), float(f[3])
            self.assertGreaterEqual(wall, 0.0)
            self.assertGreater(rss, 0)
            self.assertGreaterEqual(user, 0.0)
            self.assertGreaterEqual(sys_t, 0.0)

    def test_passes_exit_code_through(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "t.txt"
            r = run(out, sys.executable, "-c", "raise SystemExit(7)")
            self.assertEqual(r.returncode, 7)
            self.assertEqual(len(out.read_text().split()), 4)

    def test_child_stdout_is_discarded(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "t.txt"
            r = run(out, sys.executable, "-c", "print('noise')")
            self.assertEqual(r.stdout, b"")

    def test_wall_covers_child_sleep(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "t.txt"
            run(out, sys.executable, "-c", "import time; time.sleep(0.3)")
            self.assertGreaterEqual(float(out.read_text().split()[0]), 0.25)


if __name__ == "__main__":
    unittest.main()
