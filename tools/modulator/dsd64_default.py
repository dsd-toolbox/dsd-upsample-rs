#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""DSD64: order 6 against `crfb-dsd64-h144` with the soft bound, beside SoX-DSD (issue #26 on GitHub),
and the option `crfb-dsd64-o8` with either bound.
With --rate 128 or 256 the same there, order 6 against `crfb-dsd128-h144` or `crfb-dsd256-h140` with either bound.

    dsd64_default.py CLI [--rate 64|128|256] [--sox SOX] [--seconds S] [--seeds N] [--only idle,hot,tone,loud] [--fs HZ,...] [--jobs N]
                         [--gains DB,...]

Everything is read from the bit stream itself (Welch, 7-term Blackman-Harris, +-1 = 0 dBFS), no decoder. Sections:

- idle: silence, noise in the audio band and above it (the zero-input part of the ultrasonic rule);
- hot:  white noise and random signs at twice full scale, at the default gain: noise above the audio band
        (the hot part of the rule), and clipped states and resets;
- tone: 1 kHz at 0 dB SACD with --gain 0, the level at which the interpolator's ripple reaches the input limit;
- over: clipped states and resets only, of signals at twice full scale with the gains of --gains;
- loud: a 1 kHz sine at four times full scale, clipped at full scale, with --gain 0: the level the soft bound takes away.

SoX-DSD gets the same signal at the level our gain gives (it reads no more than full scale), so both modulators
see the same input. Its rate step says itself when it clipped; the row then has a `!`.
Build SoX-DSD with tools/measure/build-sox-dsd.sh. Needs NumPy.
"""
import argparse
import contextlib
import io
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "measure"))
import analyse  # noqa: E402
import dsdio  # noqa: E402

OURS = {64: {
    "order 6, clip": ["--modulator", "crfb", "--order", "6", "--bound", "clip"],
    "h144, clip": ["--modulator", "crfb-dsd64-h144", "--bound", "clip"],
    "h144, soft": ["--modulator", "crfb-dsd64-h144", "--bound", "soft"],
    "o8, clip": ["--modulator", "crfb-dsd64-o8", "--bound", "clip"],
    "o8, soft": ["--modulator", "crfb-dsd64-o8", "--bound", "soft"],
    "search4-n9, soft": ["--modulator", "search4-n9", "--bound", "soft"],
}, 128: {
    "order 6, clip": ["--order", "6", "--bound", "clip"],
    "h144, clip": ["--modulator", "crfb-dsd128-h144", "--bound", "clip"],
    "h144, soft": ["--modulator", "crfb-dsd128-h144", "--bound", "soft"],
    "search4-n9, soft": ["--modulator", "search4-n9", "--bound", "soft"],
}, 256: {
    "order 6, clip": ["--order", "6", "--bound", "clip"],
    "h140, clip": ["--modulator", "crfb-dsd256-h140", "--bound", "clip"],
    "h140, soft": ["--modulator", "crfb-dsd256-h140", "--bound", "soft"],
}}
SOX = ("sdm-6", "sdm-7", "sdm-8")
BANDS = ((20, 20000), (20000, 50000), (50000, 100000), (20000, 100000), (100000, 1000000))


class Bench:
    def __init__(self, cli, sox, work, mult):
        self.cli, self.sox, self.work = cli, sox, work
        self.mult, self.rate, self.modulators = mult, 44100 * mult, OURS[mult]

    def ours(self, x, fs, gain, options):
        """(bits, limited, clipped, resets)"""
        src, dst = os.path.join(self.work, "in.wav"), os.path.join(self.work, "out.dsf")
        dsdio.write_wav(src, x, fs, "f64")
        r = subprocess.run([self.cli, src, dst, "--rate", str(self.mult), "--gain", str(gain), "--overwrite", *options],
                           capture_output=True, text=True, check=True)
        m = re.search(r"channel 0: limited (\d+) clipped (\d+) resets (\d+)", r.stdout + r.stderr)
        return (dsdio.read_dsd(dst)[0], *map(int, m.groups()))

    def reference(self, x, fs, gain, name):
        """(bits, whether SoX said that it clipped); SoX's full scale is 0 dB SACD too, before the gain."""
        src, dst = os.path.join(self.work, "sox.wav"), os.path.join(self.work, "sox.dsf")
        dsdio.write_wav(src, x * 10 ** (gain / 20), fs, "f64")
        r = subprocess.run([self.sox, "-D", src, "-t", "dsf", dst, "rate", "-v", str(self.rate), "sdm", "-f", name],
                           capture_output=True, text=True, check=True, env={**os.environ, "OMP_NUM_THREADS": "1"})
        return dsdio.read_dsd(dst)[0], "clip" in r.stderr


def bands(bits, rate):
    n = (1 << 20) * (rate // 2822400)
    y = bits[rate // 2:].astype(np.float64) * 2 - 1
    p, f, _ = analyse.spectrum(y, rate, n, max(1, (len(y) - n) // (n // 2)))
    return [analyse.db(np.sum(p[analyse.band(f, lo, hi)]) / analyse.FS_POWER) for lo, hi in BANDS]


def row(name, values, tail=""):
    print(f"| {name} | " + " | ".join(f"{v:.2f}" for v in values) + f" | {tail} |", flush=True)


def head(title, last="Limited, clipped, resets"):
    print(f"\n### {title}\n\n| Modulator | " + " | ".join(f"{lo / 1000:g}-{hi / 1000:g} kHz" for lo, hi in BANDS)
          + f" | {last} |\n|---|" + "--:|" * len(BANDS) + "--:|", flush=True)


def hot(kind, n, seed):
    rng = np.random.default_rng(0xD5D64 + seed)
    return rng.uniform(-2, 2, n) if kind == "white" else rng.choice([-2.0, 2.0], n)


def section_bands(b, title, signals, fs, gain):
    head(title)
    for name, options in b.modulators.items():
        rows, counts = [], np.zeros(3, np.int64)
        for x in signals:
            bits, *c = b.ours(x, fs, gain, options)
            rows.append(bands(bits, b.rate))
            counts += c
        row(name, np.max(rows, axis=0), "{}, {}, {}".format(*counts))
    for name in SOX if b.sox else ():
        got = [b.reference(x, fs, gain, name) for x in signals]
        row(name, np.max([bands(bits, b.rate) for bits, _ in got], axis=0), "!" if any(c for _, c in got) else "")


def section_level(b, title, x, fs):
    """Level of 1 kHz and SINAD to 20 kHz at --gain 0."""
    print(f"\n### {title}\n\n| Modulator | 1 kHz (dB SACD) | SINAD 20 kHz (dB) | Limited, clipped, resets |\n|---|--:|--:|--:|")

    def figures(bits):
        n = (1 << 22) * (b.mult // 64)
        y = bits[b.rate:].astype(np.float64) * 2 - 1
        p, f, _ = analyse.spectrum(y, b.rate, n, 2)
        line = analyse.line_mask(f, 1000.0, f[1] - f[0])
        s = np.sum(p[line])
        return analyse.db(s / analyse.FS_POWER) + 6.0206, analyse.db(s / np.sum(p[analyse.band(f, 20, 20000) & ~line]))

    for name, options in b.modulators.items():
        bits, *c = b.ours(x, fs, 0, options)
        row(name, figures(bits), "{}, {}, {}".format(*c))
    if b.sox:
        bits, clipped = b.reference(x, fs, 0, "sdm-8")
        row("sdm-8", figures(bits), "!" if clipped else "")


def section_over(b, fs, n, seeds, gains):
    t = np.arange(n) / fs
    signals = {f"{k} {s}": hot(k, n, s) for k in ("white", "randsign") for s in range(seeds)}
    for f in (1000, 5000, 10000, 20000):
        signals[f"sine {f}"] = 2 * np.sin(2 * np.pi * f * t)
        signals[f"square {f}"] = 2 * np.sign(np.sin(2 * np.pi * f * t + 0.1))
    signals["steps"] = 2 * np.sign(np.sin(2 * np.pi * 7 * t + 0.1))
    signals["dc"] = np.full(n, 2.0)
    print(f"\n### Twice full scale, {fs} Hz: clipped states / resets\n\n| Modulator | Gain (dB) | Sum | Signals that overloaded |\n|---|--:|--:|---|")
    for name, options in b.modulators.items():
        for gain in gains:
            got = {k: b.ours(x, fs, gain, options)[2:] for k, x in signals.items()}
            total = np.sum(list(got.values()), axis=0)
            bad = ", ".join(f"{k} {c}/{r}" for k, (c, r) in got.items() if c or r)
            print(f"| {name} | {gain:g} | {total[0]}/{total[1]} | {bad or 'none'} |")


def run(job, a):
    """One section at one input rate, as text."""
    name, fs = job
    n = int(a.seconds * fs)
    sine = np.sin(2 * np.pi * 1000 * np.arange(n) / fs)
    text = io.StringIO()
    with tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(text):
        b = Bench(os.path.abspath(a.cli), a.sox, work, a.rate)
        if name == "idle":
            section_bands(b, f"Silence, {fs} Hz", [np.zeros(n)], fs, -6)
        elif name == "hot":
            for kind in ("white", "randsign"):
                section_bands(b, f"{kind}, twice full scale, {fs} Hz, {a.seeds} seeds (the largest)",
                              [hot(kind, n, s) for s in range(a.seeds)], fs, -6)
        elif name == "over":
            section_over(b, fs, n, a.seeds, [float(g) for g in a.gains.split(",")])
        elif name == "tone":
            section_level(b, f"1 kHz at 0 dB SACD, --gain 0, {fs} Hz", sine, fs)
        elif name == "loud":
            section_level(b, f"1 kHz, four times full scale, clipped at full scale, --gain 0, {fs} Hz",
                          np.clip(4 * sine, -1, 1), fs)
        else:
            raise ValueError(f"no section {name}")
    return text.getvalue()


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("cli")
    p.add_argument("--rate", type=int, choices=sorted(OURS), default=64)
    p.add_argument("--sox")
    p.add_argument("--seconds", type=float, default=5)
    p.add_argument("--seeds", type=int, default=2)
    p.add_argument("--only", default="idle,hot,tone,loud")
    p.add_argument("--fs", default="44100,48000,88200,96000,176400")
    p.add_argument("--gains", default="-6,0,6,24")
    p.add_argument("--jobs", type=int, default=4)
    a = p.parse_args()
    rates = [int(v) for v in a.fs.split(",")]
    jobs = [(name, fs) for fs in rates for name in a.only.split(",") if name != "idle" or fs == rates[0]]
    with ProcessPoolExecutor(a.jobs) as pool:
        for text in pool.map(run, jobs, [a] * len(jobs)):
            print(text, end="", flush=True)


if __name__ == "__main__":
    main()
