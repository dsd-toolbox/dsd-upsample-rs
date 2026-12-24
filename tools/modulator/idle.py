# SPDX-License-Identifier: MIT OR Apache-2.0
"""Idle-tone survey of the modulator alone (F4, docs/research/dsd512-dsd1024-spike.md at tag v0.3.0 3.5, 4.2).

Silence, DC offsets and a +-1 LSB signal go into the audio-band design of every order
(5 to 8) at every rate; the output is decoded and the 20 Hz-20 kHz spectrum searched for
lines (idle tones). One JSON line per (rate, order, input).

    python tools/modulator/idle.py OUT.jsonl [--rates 256,512,1024] [--orders 5,6,7,8]
                                   [--inputs all] [--jobs 4] [--quick]

Input levels are in modulator units (full scale 1, 0 dB SACD = 0.5). "lsb16" and "lsb24" are
one least significant bit of 16 and 24 bit PCM at full scale 1 (2^-15, 2^-23); "alt" inputs
alternate the sign of that LSB every sample at 352.8 kHz (a +-1 LSB signal at 176.4 kHz);
"sq" inputs flip it at 1 kHz.

Per run: the strongest line in 20 Hz-20 kHz (sum over +-10 bins of the BH7 window, dBFS),
its frequency, the in-band noise without the lobe, the line's height above the median bin
(prominence), the number of bins 10 dB over the median, and the exact bit period of the last
second if the stream repeats (limit cycle) with period at most MAXP bits.
"""
import argparse
import json
import os
import sys
from multiprocessing import Pool

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "measure"))
sys.path.insert(0, HERE)
import analyse  # noqa: E402
import decode  # noqa: E402
import design as D  # noqa: E402
import sim  # noqa: E402

MAXP = 1 << 16
CH = 1 << 22
LSB16, LSB24 = 2.0 ** -15, 2.0 ** -23
OUT_FS = 352800
FS_POWER = analyse.FS_POWER

INPUTS = {"silence": ("dc", 0.0)}
for nm, v in (("lsb24", LSB24), ("lsb16", LSB16), ("1e-4", 1e-4), ("1e-3", 1e-3), ("1e-2", 1e-2),
              ("0.1", 0.1), ("0.25", 0.25)):
    INPUTS[f"dc+{nm}"] = ("dc", v)
    INPUTS[f"dc-{nm}"] = ("dc", -v)
for nm, v in (("lsb24", LSB24), ("lsb16", LSB16)):
    INPUTS[f"alt_{nm}"] = ("alt", v)
    INPUTS[f"sq1k_{nm}"] = ("sq", v)


def chunk(kind, v, start, n, fs):
    if kind == "dc":
        return np.full(n, v)
    t = np.arange(start, start + n)
    r = fs // OUT_FS
    if kind == "alt":
        return v * (1 - 2 * ((t // r) & 1))
    return v * (1 - 2 * ((t * 2000 // fs) & 1))  # 1 kHz square


def period(bits, maxp=MAXP):
    """Smallest p <= maxp with bits[i] == bits[i+p] over the whole array, else 0."""
    n = len(bits)
    for p in range(1, maxp + 1):
        if bits[0] == bits[p] and np.array_equal(bits[:n - p], bits[p:]):
            return p
    return 0


def survey(rate, order, name, secs_tail=1.0, depth=0):
    fs = sim.BASE * rate
    r = fs // OUT_FS
    kind, v = INPUTS[name]
    d = sim.balanced(rate, order) if depth else D.audio_design(rate, order)
    s = sim.new(d, seed=1, depth=depth)
    npts = analyse.points(OUT_FS, 1 << 18)
    settle = int(0.3 * fs) // r * r
    n = settle + (npts + 600) * r
    out = []
    for a in range(0, n, CH):
        m = min(CH, n - a)
        out.append(sim.run(s, chunk(kind, v, a, m, fs)))
    bits = np.concatenate(out)
    res = dict(rate=rate, order=order, depth=depth, input=name, kind=kind, level=v, blowups=int(s.blowups),
               clipped=int(s.clipped), resets=int(s.resets), mean_bit=float(bits[settle:].mean()))
    tail = bits[-int(secs_tail * fs):][-(1 << 22):]
    res["period_bits"] = period(tail) if kind == "dc" else 0
    y = decode.decode_bits(bits, fs, OUT_FS)[settle // r:]
    y = y[:npts]
    p, f, enbw = analyse.spectrum(y, OUT_FS, npts)
    band = analyse.band(f, 20, 20000)
    idx = np.flatnonzero(band)
    cs = np.convolve(p, np.ones(21), mode="same")
    k = idx[np.argmax(cs[idx])]
    med = float(np.median(p[idx]))
    lobe = np.zeros(len(p), bool)
    lobe[max(k - 10, 0):k + 11] = True
    rest = band & ~lobe
    db = analyse.db
    res.update(spur_dbfs=db(cs[k] / FS_POWER), spur_hz=float(f[k]),
               noise_ex_dbfs=db(np.sum(p[rest]) / FS_POWER),
               noise_dbfs=db(np.sum(p[band]) / FS_POWER),
               prominence_db=db(p[k]) - db(med),
               bins_10db=int(np.sum(p[idx] > 10 * med)), fft_points=npts)
    res["tone"] = bool(res["spur_dbfs"] > res["noise_ex_dbfs"] + 6)
    return res


def job(j):
    try:
        return survey(*j)
    except Exception as e:  # keep the sweep going; the error is data
        return dict(rate=j[0], order=j[1], input=j[2], error=repr(e))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--rates", default="256,512,1024")
    ap.add_argument("--orders", default="5,6,7,8")
    ap.add_argument("--inputs", default="all", help="comma list of names, or all")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--quick", action="store_true", help="silence and lsb24 only")
    a = ap.parse_args()
    names = list(INPUTS) if a.inputs == "all" else a.inputs.split(",")
    if a.quick:
        names = ["silence", "dc+lsb24", "dc-lsb24", "alt_lsb24"]
    jobs = [(int(r), int(o), nm) for r in a.rates.split(",") for o in a.orders.split(",")
            for nm in names]
    with Pool(a.jobs) as pool, open(a.out, "a") as fh:
        for r in pool.imap_unordered(job, jobs):
            fh.write(json.dumps(r) + "\n")
            fh.flush()


if __name__ == "__main__":
    main()
