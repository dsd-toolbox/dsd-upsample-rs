#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""DSD64 input as a dsd-measure class B device.

    dsd-input.py IN.wav OUT.dsf RATE [OPTION ...]

dsd-measure feeds class B devices PCM only. This device turns the PCM test signal into DSD64 with
dsd-measure's own reference modulator (`dsd-measure modulate`; the one that feeds its class A devices),
then runs the converter named by DSDUP_CLI on that file: `IN.dsf OUT.dsf --rate RATE [OPTION ...]`. The
figures therefore include the reference modulator's DSD64 stage; they are for comparing two builds on
the same input, not for absolute DSD64-to-DSD128 figures.
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

DSD64 = "2822400"


def main():
    if len(sys.argv) < 4:
        sys.exit("usage: dsd-input.py IN.wav OUT.dsf RATE [OPTION ...]")
    cli = os.environ.get("DSDUP_CLI")
    if not cli:
        sys.exit("set DSDUP_CLI to the dsd-upsample binary under test")
    src, out, rate, extra = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    with tempfile.TemporaryDirectory(prefix="dsd-input-") as d:
        mid = str(Path(d) / "dsd64.dsf")
        for cmd in ([os.environ.get("DSD_MEASURE", "dsd-measure"), "modulate", src, mid, DSD64],
                    [cli, mid, out, "--rate", rate, *extra]):
            r = subprocess.run(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL if cmd[1] == "modulate" else None)
            if r.returncode:
                sys.exit(r.returncode)


if __name__ == "__main__":
    main()
