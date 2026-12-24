#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""The converter under test, as a dsd-measure class B device, with a check of every file it writes.

    dut.py IN OUT.dsf --rate N [OPTION ...]        runs the CLI named by DSDUP_CLI

dsd-measure takes a file's rate as it was told, so a DSD512 file would pass as DSD1024. `convert` therefore
reads the DSF header of the output and refuses it (exit 1, the device failed) unless the rate is the asked
one, the channels are the input's, the length is the input's and the file holds all of it. Used by
suites/upconverter.toml, dsd-input.py, compare.py and modcheck.py; compare.py sets DSDUP_CLI for each build
and gives dsd-measure the level correction for the gain that build applies.
"""
import os
import struct
import subprocess
import sys


def dsf(path):
    """(rate, channels, samples per channel) of a DSF file, after checking that the audio is all there."""
    size = os.path.getsize(path)
    with open(path, "rb") as f:
        h = f.read(92)
    if len(h) < 92 or h[:4] != b"DSD " or h[28:32] != b"fmt " or h[80:84] != b"data":
        raise ValueError(f"{path} is not a DSF file")
    ch, rate, bits, n, block = struct.unpack("<IIIQI", h[52:76])
    data = struct.unpack("<Q", h[84:92])[0] - 12
    blocks = -(-n // (8 * block))
    if bits != 1 or data != blocks * block * ch or size < 92 + data:
        raise ValueError(f"{path}: {n} samples in {ch} channels do not fit {data} bytes of audio in a file of {size}")
    return rate, ch, n


def wav(path):
    """(rate, channels, frames) of a WAV file."""
    with open(path, "rb") as f:
        head = f.read(12)
        fmt = None
        while head[:4] == b"RIFF":
            c = f.read(8)
            if len(c) < 8:
                break
            size = struct.unpack("<I", c[4:])[0]
            if c[:4] == b"data" and fmt:
                return fmt[1], fmt[0], size // fmt[3]
            at = f.tell()
            if c[:4] == b"fmt ":
                fmt = struct.unpack("<HIIH", f.read(16)[2:14])
            f.seek(at + size + (size & 1))
    raise ValueError(f"{path} is not a WAV file with audio")


def check(src, out, mult):
    """Raises ValueError unless `out` is `src` converted to DSD`mult`: rate, channels, length."""
    with open(src, "rb") as f:
        rate, ch, n = (dsf if f.read(4) == b"DSD " else wav)(src)
    want = (44_100 * mult, ch, n * 44_100 * mult // rate)
    if dsf(out) != want:
        got_rate, got_ch, got_n = dsf(out)
        raise ValueError(f"wrong output format: {got_ch} channels, {got_n} samples at {got_rate} Hz from {ch} channels, "
                         f"{n} samples at {rate} Hz; asked for DSD{mult}: {want[2]} samples at {want[0]} Hz")


def convert(cli, src, out, mult, extra=(), **kw):
    """Runs the converter; its exit status, or 1 when the file it wrote is not what was asked for."""
    rc = subprocess.run([cli, src, out, "--rate", str(mult), *extra], stdin=subprocess.DEVNULL, **kw).returncode
    if rc:
        return rc
    try:
        check(src, out, int(mult))
    except (ValueError, OSError) as e:
        print(f"dut.py: {e}", file=sys.stderr)
        return 1
    return 0


def main():
    cli, a = os.environ.get("DSDUP_CLI"), sys.argv[1:]
    if not cli or len(a) < 4 or a[2] != "--rate":
        sys.exit("usage: DSDUP_CLI=CLI dut.py IN OUT.dsf --rate N [OPTION ...]")
    sys.exit(convert(cli, a[0], a[1], a[3], a[4:]))


if __name__ == "__main__":
    main()
