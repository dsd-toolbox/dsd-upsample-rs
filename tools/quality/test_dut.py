#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""dut.py refuses a file with the wrong rate, channels or length: python3 -I tools/quality/test_dut.py"""
import importlib.util
import struct
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("dut", Path(__file__).resolve().parent / "dut.py")
dut = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dut)


def dsf(rate, ch, n, cut=0):
    data = -(-n // 32768) * 4096 * ch
    return (b"DSD " + struct.pack("<QQQ", 28, 92 + data, 0) + b"fmt " + struct.pack("<QIIIIIIQII", 52, 1, 0, 2, ch, rate, 1, n, 4096, 0)
            + b"data" + struct.pack("<Q", 12 + data) + bytes(data))[:92 + data - cut]


def wav(rate, ch, n):
    d = bytes(4 * ch * n)
    return (b"RIFF" + struct.pack("<I", 36 + len(d)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, ch, rate, 4 * ch * rate, 4 * ch, 32)
            + b"data" + struct.pack("<I", len(d)) + d)


class Check(unittest.TestCase):
    def bad(self, src, out, mult):
        with tempfile.TemporaryDirectory() as d:
            a, b = Path(d) / "in", Path(d) / "out"
            a.write_bytes(src)
            b.write_bytes(out)
            try:
                dut.check(a, b, mult)
            except ValueError as e:
                return str(e)

    def test_right(self):
        self.assertIsNone(self.bad(wav(88200, 2, 882), dsf(44100 * 1024, 2, 882 * 512), 1024))
        self.assertIsNone(self.bad(wav(48000, 1, 1001), dsf(44100 * 64, 1, 1001 * 44100 * 64 // 48000), 64))
        self.assertIsNone(self.bad(dsf(2822400, 2, 65536), dsf(5644800, 2, 131072), 128))

    def test_wrong(self):
        src = wav(88200, 2, 882)
        for what, out in {"DSD512 under the name DSD1024": dsf(44100 * 512, 2, 882 * 256), "half the length": dsf(44100 * 1024, 2, 882 * 256),
                          "one channel": dsf(44100 * 1024, 1, 882 * 512), "cut short": dsf(44100 * 1024, 2, 882 * 512, 4096),
                          "header rate only": dsf(44100 * 512, 2, 882 * 512), "a WAV": src}.items():
            self.assertIsNotNone(self.bad(src, out, 1024), what)


if __name__ == "__main__":
    unittest.main()
