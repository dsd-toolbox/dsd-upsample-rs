#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""usage: timeit.py OUTFILE CMD...  Runs CMD; writes 'wall maxrss_kb user sys' to OUTFILE (no /usr/bin/time needed)."""
import os
import resource
import subprocess
import sys
import time

t = time.monotonic()
rc = subprocess.run(sys.argv[2:], stdout=subprocess.DEVNULL).returncode
wall = time.monotonic() - t
u = resource.getrusage(resource.RUSAGE_CHILDREN)
with open(sys.argv[1], "w") as fh:
    fh.write(f"{wall:.2f} {u.ru_maxrss} {u.ru_utime:.2f} {u.ru_stime:.2f}\n")
sys.exit(rc)
