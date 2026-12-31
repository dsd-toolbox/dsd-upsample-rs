#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Counts the processor instructions of two short one-thread conversions and compares them with the
committed counts (instructions.json). The number does not depend on what else the machine does, so a
step in speed shows on a busy runner, in the change that makes it.

    instructions.py CLI             compare; more than 1 % above prints a WARNING, exit status 0 all the same
    instructions.py CLI --write     store the counts (after a change that is meant to cost something)

Needs valgrind. The counts belong to the toolchain and image that made them (named in the file).
"""
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
STORE = HERE / "instructions.json"
LIMIT = 1.0  # percent
CASES = {
    "DSD64 to DSD256": (["gen", "in.dsf", "--rate", "64"], ["in.dsf", "out.dsf", "--rate", "256", "--order", "6"]),
    "44.1 kHz PCM to DSD128": (["gen", "in.wav", "--fs", "44100", "--bits", "24"], ["in.wav", "out.dsf", "--rate", "128", "--order", "6"]),
}


def parse(text):
    """The instruction count of valgrind's `I refs: 1,234` or `Collected : 1234` line."""
    m = re.search(r"(?:I\s+refs:|Collected :)\s*([\d,]+)", text)
    if not m:
        raise SystemExit("no instruction count in valgrind's output:\n" + text[-800:])
    return int(m[1].replace(",", ""))


def compare(now, stored, limit=LIMIT):
    """Lines to print, a WARNING for each case above the limit and for a case without a stored count."""
    out = []
    for case, n in now.items():
        old = stored.get(case)
        if not old:
            out.append(f"WARNING: {case}: {n:,} instructions, no stored count")
            continue
        pct = (n - old) * 100 / old
        word = "WARNING: " if pct > limit else ""
        out.append(f"{word}{case}: {n:,} instructions, {pct:+.2f} % against the stored {old:,}")
    return out


def count(cli):
    now = {}
    with tempfile.TemporaryDirectory(prefix="instructions-") as d:
        for case, (gen, conv) in CASES.items():
            subprocess.run([cli, *gen, "--seconds", "0.2", "--channels", "1", "--level", "-12"], cwd=d, check=True,
                           stdout=subprocess.DEVNULL)
            r = subprocess.run(["valgrind", "--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null", cli, *conv,
                                "--single-thread"], cwd=d, capture_output=True, text=True)
            if r.returncode:
                raise SystemExit(f"{case}: valgrind or the conversion failed ({r.returncode}):\n{r.stderr[-800:]}")
            now[case] = parse(r.stderr)
            os.remove(os.path.join(d, "out.dsf"))  # the next case writes it again; an existing output is refused since 0.4.2
    return now


def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    now = count(os.path.abspath(sys.argv[1]))
    if "--write" in sys.argv:
        rustc = subprocess.run(["rustc", "--version"], capture_output=True, text=True).stdout.strip()
        STORE.write_text(json.dumps({"toolchain": rustc, "instructions": now}, indent=1) + "\n")
        print("\n".join(f"{c}: {n:,}" for c, n in now.items()))
        return
    print("\n".join(compare(now, json.loads(STORE.read_text())["instructions"])))


if __name__ == "__main__":
    main()
