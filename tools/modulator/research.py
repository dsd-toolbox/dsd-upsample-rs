# SPDX-License-Identifier: MIT OR Apache-2.0
"""Measurements of docs/research/quality-directions.md (issue 25 on GitHub); not part of the product.

    cargo build --release --manifest-path tools/trellis-proto/Cargo.toml
    python3 tools/modulator/research.py control|lookahead|silence|endings|ccif|holds|hot|same|speed|floor|words [--rate 64]
        [--designs 7:1.44,7:1.6] [--cfgs plain,p8d32] [--secs 5] [--seeds 5] [--jobs 4]

A design is ORDER:H_INF (zeros over 0 to 20 kHz) or ORDER:H_INF:BAND[+F...]: zeros over 0 to BAND Hz, and for each +F one pair
at F Hz in place of one of these. A configuration is `plain` (the loop of
modulator.rs) or `p<K>d<D>` / `m<K>d<D>`: K survivors, decision delay D, squared quantiser error as the
cost, one survivor per pattern of the last bits (p) or the K cheapest (m). A suffix `b<W>`, `h<W>` or
`q<W>` adds W times the squared error of a predictor of the next bit that expects power at a quarter
and at half (b), at half (h) or at a quarter (q) of the sampling rate. A suffix `s<M>` weighs the error by
1 + M z^-1 before it is squared: M above 0 makes error at low frequencies cost more, below 0 less.

  control    the figures Yohaku Craft published for the same design (order 5, H_inf 1.50, DSD64)
  lookahead  SINAD, noise by band, strongest idle line, clipped states
  holds      the 16 signals of hold.py at --level, no input bound, --seeds seeds for the random ones
  hot        random steps and white noise at twice full scale behind the clip or the soft bound
  silence    noise by band for exact zeros from the start, zeros after a tone of three levels, and 24-bit
             dither, each in four windows of 2^20 (lowest, mean and highest); limit cycles depend on the start
  endings    noise by band in exact zeros after 48 tones (six levels, eight frequencies): loudest and median
  ccif       19 and 20 kHz, each at -6 dB SACD: the lines at 1, 18 and 21 kHz
  same       whether the fast form of the search (used for p4 and p8) gives the bits of the general one
  speed      ns per output bit, one process at a time, best of 3
  floor      what the analysis reads for a tone that was never modulated, and for the default order 6
  words      the plain loop in 32, 64 and 80-bit arithmetic, and the rounding of the input formats

The spectrum is one windowed FFT of the raw bits (Kaiser, beta 32), so no decimation filter takes
part. Bands are power sums in dBFS (a full-scale sine is 0). One JSON line per result.
"""
import argparse
import ctypes
import json
import math
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import design as D  # noqa: E402
import hold  # noqa: E402

BIN = os.environ.get("TRELLIS_BIN", os.path.join(HERE, "..", "trellis-proto", "target", "release", "trellis-proto"))
BASE = 44100
FREE = 1e300  # no clipping of states
SETTLE = 1 << 17
LOBE = 14
#: exponents of the tables that ship with a file of their own, so that `plain` is the product's loop
SHIPPED = {
    (64, 7, 1.44): [-16, -12, -8, -5, -2, 0, 1],
    (64, 8, 1.42): [-20, -15, -11, -7, -4, -2, 0, 1],
    (128, 7, 1.44): [-16, -11, -7, -4, -2, 0, 2],
}


class Unstable(Exception):
    """The design does not hold even the reference tone."""


def db(p):
    return 10 * math.log10(max(float(p), 1e-300))


def predictor(kind, floor=0.1):
    """Eight prediction coefficients for equal lines at a quarter and at half of the rate over a floor."""
    k = np.arange(9)
    r = floor * (k == 0) + (kind in "bh") * (-1.0) ** k + (kind in "bq") * np.round(np.cos(np.pi * k / 2))
    return np.linalg.solve(r[np.abs(np.subtract.outer(k[:8], k[:8]))], r[1:])


def parse_cfg(c):
    if c == "plain":
        return ["--mode", "plain"]
    m = re.fullmatch(r"([pm])(\d+)d(\d+)(?:([bhqs])(-?[\d.]+))?", c)
    if not m:
        raise SystemExit(f"bad configuration {c}")
    extra = []
    if m[4] == "s":
        extra = ["--mu", m[5]]
    elif m[4]:
        extra = ["--pred", ",".join(repr(float(a)) for a in predictor(m[4])), "--alpha", m[5]]
    return ["--mode", "trellis", "--cost", "qerr", "--surv", "pattern" if m[1] == "p" else "best",
            "--k", m[2], "--delay", m[3], *extra]


def run(coef, cfg, gen, amp, fn, n, seed=1, limit=1e9, clip=1.5, bits=None, bound="clip", fast=None, fn2=0.0):
    cmd = [BIN, "--coef", coef, *parse_cfg(cfg), "--gen", gen, "--amp", repr(amp), "--fn", repr(fn), "--fn2", repr(fn2),
           "--n", str(int(n)), "--seed", str(seed), "--limit", repr(limit), "--clip", repr(clip), "--bound", bound]
    if fast or (fast is None and re.match(r"p[48]d", cfg)):
        cmd.append("--fast")
    if bits:
        cmd += ["--bits", bits]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(r.stderr[-500:])
    return json.loads(re.sub(r"\binf\b|NaN", "1e999", r.stdout))


def write_coef(path, d):
    with open(path, "w") as fh:
        fh.write(f"{len(d['a'])}\n")
        for k in ("a", "g", "b", "c"):
            fh.write(" ".join(repr(float(v)) for v in d[k]) + "\n")


def make(rate, spec, tmp):
    """Coefficient file of a design, states scaled by powers of two to at most 0.75: the shipped
    exponents where there are any, else from the look-ahead loop on four signals at 0.51."""
    part = spec.split(":")
    order, hinf = int(part[0]), float(part[1])
    band, *extra = (float(f) for f in (part[2] if len(part) > 2 else str(D.AUDIO_BAND)).split("+"))
    own = band == D.AUDIO_BAND and not extra
    d = D.design(rate, order, hinf, freqs=D.legendre_zero_freqs(order - 2 * len(extra), band) + extra)
    path = os.path.join(tmp, f"c{rate}-{spec.replace(':', '-')}.txt")
    with open(os.path.join(HERE, "state_scale.json")) as fh:
        lib = json.load(fh)
    exp = SHIPPED.get((rate, order, hinf)) if own else None
    if exp is None and own and D.AUDIO_HINF.get((rate, order)) == hinf:
        exp = lib[f"{rate}:{order}"]["exp"]
    if exp is None:
        # Unscaled states of a stable loop: the last one stays near the quantiser's step (1). A run
        # that leaves it (over 8) says nothing about the scale and is left out; the tone must hold.
        write_coef(path, d)
        peak = np.zeros(order)
        for gen, amp, fn in (("sine", 0.5, 1000.0 / (BASE * rate)), ("dc", 0.51, 0.0),
                             ("rand", 0.51, 16 * rate // 64), ("white", 0.51, 8 * rate // 64)):
            x = np.array(run(path, "p8d32", gen, amp, fn, 1 << 20, clip=FREE)["xmax"])
            if x[-1] < 8:
                peak = np.maximum(peak, x)
            elif gen == "sine":
                raise Unstable(f"{spec} at DSD{rate}: the look-ahead loop does not hold a tone at 0.5")
        exp = [int(math.ceil(math.log2(v / 0.75))) for v in peak]
    write_coef(path, D.scaled(d, exp))
    return path, exp


def kaiser_fft(v, fs):
    n = len(v)
    w = np.kaiser(n, 32.0)
    p = np.abs(np.fft.rfft(v * w)) ** 2 * (2.0 / (n * np.sum(w ** 2))) / 0.5
    return p, fs / n


def cut(p, df, lo, hi):
    return p[int(math.ceil(lo / df)):int(math.ceil(hi / df))]


def lines(p, c, drop=False):
    a, b = max(0, c - LOBE), c + LOBE + 1
    s = float(np.sum(p[a:b]))
    if drop:
        p[a:b] = 0.0
    return s


def tone_figures(v, fs, k):
    p, df = kaiser_fft(v, fs)
    s = lines(p, k, drop=True)
    out = dict(level=db(s), sinad=db(s / np.sum(cut(p, df, 20, 20000))))
    for name, lo, hi in (("n20k", 20, 2e4), ("n50k", 2e4, 5e4), ("n50_100k", 5e4, 1e5),
                         ("n100k", 2e4, 1e5), ("n22_96k", 2.2e4, 9.6e4), ("n1m", 1e5, 1e6)):
        out[name] = db(np.sum(cut(p, df, lo, hi)))
    return out


def strongest_line(v, fs):
    p, df = kaiser_fft(v, fs)
    q = np.convolve(p[:int(20100 / df)], np.ones(2 * LOBE + 1), "same")
    i0 = int(max(20 / df, 2 * LOBE + 1))
    i = i0 + int(np.argmax(q[i0:int(20000 / df)]))
    return db(q[i]), i * df


def bits_of(coef, cfg, gen, amp, fn, n, tmp, fn2=0.0):
    with tempfile.NamedTemporaryFile(dir=tmp, suffix=".bits") as tf:
        st = run(coef, cfg, gen, amp, fn, n, bits=tf.name, fn2=fn2)
        b = np.fromfile(tf.name, dtype=np.uint8)
    if len(b) != n:
        raise RuntimeError(f"{len(b)} bits for {n} samples")
    return b.astype(np.float64) * 2 - 1, st


def points(rate):
    return (1 << 21) * (rate // 64)


def bin_of(rate, f):
    return round(f * points(rate) / (BASE * rate))


def lookahead(job):
    rate, spec, cfg = job
    fs, n, k = BASE * rate, points(rate), bin_of(rate, 1000.0)
    out = dict(what="lookahead", rate=rate, design=spec, cfg=cfg)
    with tempfile.TemporaryDirectory() as tmp:
        coef, out["exp"] = make(rate, spec, tmp)
        bad = 0
        for name, lv in (("0", 0.0), ("-6", -6.0), ("-60", -60.0)):
            v, st = bits_of(coef, cfg, "sine", 0.5 * 10 ** (lv / 20), k / n, n + SETTLE, tmp)
            t = tone_figures(v[SETTLE:], fs, k)
            bad += st["clipped"]
            if name == "-60":
                out.update({q: t[q] for q in ("n20k", "n50k", "n50_100k", "n100k", "n22_96k", "n1m")})
            else:
                out["sinad" + name] = t["sinad"]
                out.update({q + "@" + name: t[q] for q in ("n50k", "n50_100k", "n22_96k", "n1m")})
        worst = (-999.0, 0.0, "")
        for lab, dc in (("silence", 0.0), ("dc-40", 5e-3), ("dc-60", 5e-4), ("dc-80", 5e-5)):
            v, st = bits_of(coef, cfg, "dc", dc, 0.0, n + SETTLE, tmp)
            if lab == "silence":
                s = tone_figures(v[SETTLE:], fs, bin_of(rate, 1000.0))
                out.update({"silence_" + q: s[q] for q in ("n20k", "n50k", "n50_100k", "n100k", "n22_96k", "n1m")})
            worst = max(worst, (*strongest_line(v[SETTLE:], fs), lab))
            bad += st["clipped"]
        out.update(idle_dbfs=worst[0], idle_hz=worst[1], idle_input=worst[2], clipped=bad)
    return out


def silence(job):
    rate, spec, cfg = job
    fs, n = BASE * rate, (1 << 20) * (rate // 64)
    out = dict(what="silence", rate=rate, design=spec, cfg=cfg, clipped=0)
    bands = dict(n20k=(20, 2e4), n50k=(2e4, 5e4), n50_100k=(5e4, 1e5), n100k=(2e4, 1e5), n1m=(1e5, 1e6))
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(rate, spec, tmp)
        # 24-bit dither held at 44.1 kHz, at the level it has after the default gain
        kinds = [("zeros", "dc", 0.0, 0.0), ("dither24", "white", 0.25 * 2.0 ** -23, float(rate))]
        kinds += [(f"after{a}", "burst", a, 1000.0 / fs) for a in (0.1, 0.3, 0.5)]
        for name, gen, amp, fn in kinds:
            v, st = bits_of(coef, cfg, gen, amp, fn, 4 * n + SETTLE, tmp)
            out["clipped"] += st["clipped"]
            res = {b: [] for b in bands}
            for i in range(4):
                p, df = kaiser_fft(v[SETTLE + i * n:SETTLE + (i + 1) * n], fs)
                for b, (lo, hi) in bands.items():
                    res[b].append(float(np.sum(cut(p, df, lo, hi))))
            out[name] = {b: [round(db(x), 1) for x in (min(q), np.mean(q), max(q))] for b, q in res.items()}
    return out


def endings(job):
    rate, spec, cfg = job
    fs, n = BASE * rate, points(rate) // 2
    bands = dict(n50k=(2e4, 5e4), n50_100k=(5e4, 1e5))
    out = dict(what="endings", rate=rate, design=spec, cfg=cfg, clipped=0)
    res = {b: [] for b in bands}
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(rate, spec, tmp)
        for db_sacd in (-30, -24, -18, -12, -6, 0):
            for f in (100, 300, 700, 1000, 2300, 5000, 9100, 12000):
                v, st = bits_of(coef, cfg, "burst", 0.5 * 10 ** (db_sacd / 20), f / fs, n + SETTLE, tmp)
                p, df = kaiser_fft(v[SETTLE:], fs)
                out["clipped"] += st["clipped"]
                for b, (lo, hi) in bands.items():
                    res[b].append(db(np.sum(cut(p, df, lo, hi))))
    for b, q in res.items():
        out[b + "_loudest"], out[b + "_median"], out[b + "_quietest"] = max(q), float(np.median(q)), min(q)
    return out


def ccif(job):
    rate, spec, cfg = job
    fs, n = BASE * rate, points(rate)
    k1, k2 = bin_of(rate, 19000.0), bin_of(rate, 20000.0)
    out = dict(what="ccif", rate=rate, design=spec, cfg=cfg)
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(rate, spec, tmp)
        v, st = bits_of(coef, cfg, "twotone", 0.5, k1 / n, n + SETTLE, tmp, fn2=k2 / n)
    p, df = kaiser_fft(v[SETTLE:], fs)
    out.update(tone=db(lines(p, k1)), at1k=db(lines(p, k2 - k1)), at18k=db(lines(p, 2 * k1 - k2)),
               at21k=db(lines(p, 2 * k2 - k1)), clipped=st["clipped"])
    return out


def holds(job):
    rate, spec, cfg, secs, seeds, level = job
    fs = BASE * rate
    out = dict(what="holds", rate=rate, design=spec, cfg=cfg, level=level, secs=secs, runs=0, clipped=0, resets=0, bad={})
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(rate, spec, tmp)
        for name, kind, f in hold.SIGNALS:
            rnd = kind in ("rand", "noise")
            gen = {"noise": "white"}.get(kind, kind)
            for seed in range(1, (seeds if rnd else 1) + 1):
                st = run(coef, cfg, gen, level, f * (rate // 64) if rnd else f / fs, secs * fs, seed=seed)
                out["runs"] += 1
                out["clipped"] += st["clipped"]
                out["resets"] += st["resets"]
                if st["clipped"]:
                    out["bad"][name] = out["bad"].get(name, 0) + 1
    return out


def hot(job):
    """The level after the default gain is 0.25 for full scale, so twice full scale is 0.5 and its
    inter-sample peaks go above it: 1.0 here, held for 8 samples, stands for the worst of them."""
    rate, spec, cfg, secs, seeds, bound = job
    out = dict(what="hot", rate=rate, design=spec, cfg=cfg, bound=bound, runs=0, clipped=0, resets=0)
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(rate, spec, tmp)
        for gen in ("rand", "white"):
            for seed in range(1, seeds + 1):
                st = run(coef, cfg, gen, 1.0, 8 * rate // 64, secs * BASE * rate, seed=seed, limit=0.51, bound=bound)
                out["runs"] += 1
                out["clipped"] += st["clipped"]
                out["resets"] += st["resets"]
    return out


def control(cfg):
    n, fs = 1 << 20, BASE * 64
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(64, "5:1.5", tmp)
        v, _ = bits_of(coef, cfg, "sine", 0.5, 371 / n, n + 16384, tmp)
    return dict(what="control", cfg=cfg, sinad=tone_figures(v[16384:], fs, 371)["sinad"])


def speed(rate, spec, cfg):
    with tempfile.TemporaryDirectory() as tmp:
        coef, _ = make(rate, spec, tmp)
        ns = min(run(coef, cfg, "sine", 0.3, 1000.0 / (BASE * rate), 1 << 22, fast=not cfg.startswith("m"))["ns_per_sample"] for _ in range(3))
    return dict(what="speed", rate=rate, design=spec, cfg=cfg, ns=ns)


def same(rate, spec, cfg):
    """The fast form of the search gives the bits of the general one, on a tone and on held noise."""
    out = dict(what="same", rate=rate, design=spec, cfg=cfg)
    with tempfile.TemporaryDirectory() as tmp:
        coef, out["exp"] = make(rate, spec, tmp)
        for gen, amp, fn in (("sine", 0.5, bin_of(rate, 1000.0) / points(rate)), ("white", 0.5, 8)):
            got, clipped = [], []
            for fast in (False, True):
                with tempfile.NamedTemporaryFile(dir=tmp) as tf:
                    clipped.append(run(coef, cfg, gen, amp, fn, 1 << 20, bits=tf.name, fast=fast)["clipped"])
                    got.append(np.fromfile(tf.name, np.uint8))
            diff = np.flatnonzero(got[0] != got[1])
            out[gen] = dict(differ=len(diff), first=int(diff[0]) if len(diff) else None, clipped=clipped)
    return out


def words_lib(tmp, real):
    so = os.path.join(tmp, "prec-" + real.replace(" ", "") + ".so")
    subprocess.check_call(["gcc", "-O2", "-ffp-contract=off", "-shared", "-fPIC", f"-DREAL={real}",
                           "-o", so, os.path.join(HERE, "prec.c")])
    return ctypes.CDLL(so)


def words(rate, spec, tmp):
    coef, _ = make(rate, spec, tmp)
    with open(coef) as fh:
        order = int(fh.readline())
        arr = [np.array([float(t) for t in ln.split()]) for ln in fh]
    n, k = points(rate), bin_of(rate, 1000.0)
    u = 0.5 * np.sin(2 * np.pi * ((np.arange(n + SETTLE) * k) % n) / n)
    out = dict(what="words", rate=rate, design=spec)
    for real, name in (("float", "f32"), ("double", "f64"), ("long double", "f80")):
        bits = np.empty(len(u), np.uint8)
        P = ctypes.c_void_p
        words_lib(tmp, real).prec_run(ctypes.c_int(order), *[P(a.ctypes.data) for a in arr], P(u.ctypes.data),
                                      P(bits.ctypes.data), ctypes.c_size_t(len(u)))
        t = tone_figures(bits[SETTLE:].astype(np.float64) * 2 - 1, BASE * rate, k)
        out[name] = t["sinad"]
        out[name + "_n20k"] = t["n20k"]
    return out


def formats():
    """In-band error of a 1 kHz tone at full scale rounded to a file format, at 44.1 and 352.8 kHz."""
    out = dict(what="formats")
    for fs in (44100, 352800):
        n = 1 << 20
        k = round(1000 * n / fs) | 1
        x = 0.999 * np.sin(2 * np.pi * ((np.arange(n) * k) % n) / n)
        for name, y in (("i16", np.round(x * 2 ** 15) / 2 ** 15), ("i24", np.round(x * 2 ** 23) / 2 ** 23),
                        ("i32", np.round(x * 2 ** 31) / 2 ** 31), ("f32", x.astype(np.float32).astype(np.float64))):
            p, df = kaiser_fft(y - x, fs)
            out[f"{name}@{fs}"] = db(np.sum(cut(p, df, 20, 20000)))
    return out


def floor(rate):
    n, fs, k = points(rate), BASE * rate, bin_of(rate, 1000.0)
    u = 0.5 * np.sin(2 * np.pi * ((np.arange(n) * k) % n) / n)
    out = dict(what="floor", rate=rate, tone_only=tone_figures(u, fs, k)["sinad"])
    # the same tone with shaped noise above 100 kHz at the total power of a one-bit stream: what
    # the window lets through from there into the audio band
    rng = np.random.default_rng(1)
    s = np.zeros(n // 2 + 1, complex)
    i = int(1e5 * n / fs)
    s[i:] = np.exp(2j * np.pi * rng.random(len(s) - i))
    z = np.fft.irfft(s, n)
    z *= math.sqrt((1 - 0.125) / np.mean(z ** 2))
    out["tone_and_ultrasonic"] = tone_figures(u + z, fs, k)["sinad"]
    # that noise repeats with the window's length; shifted by a fraction of a bin it does not
    z *= np.cos(np.pi * 0.37 * np.arange(n) / n)
    out["tone_and_ultrasonic_shifted"] = tone_figures(u + z, fs, k)["sinad"]
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("what", choices=["control", "lookahead", "silence", "endings", "ccif", "holds", "hot", "same", "speed", "floor", "words"])
    ap.add_argument("--rate", default="64")
    ap.add_argument("--designs", default="7:1.44")
    ap.add_argument("--cfgs", default="plain,p8d32")
    ap.add_argument("--secs", type=float, default=5.0)
    ap.add_argument("--seeds", type=int, default=5)
    ap.add_argument("--level", type=float, default=0.51)
    ap.add_argument("--jobs", type=int, default=os.cpu_count())
    a = ap.parse_args()
    rates, designs, cfgs = [int(r) for r in a.rate.split(",")], a.designs.split(","), a.cfgs.split(",")
    grid = [(r, d, c) for r in rates for d in designs for c in cfgs]

    def put(x):
        print(json.dumps({k: (round(v, 2) if isinstance(v, float) else v) for k, v in x.items()}), flush=True)

    if a.what in ("speed", "same"):
        for j in grid:
            put((speed if a.what == "speed" else same)(*j))
    elif a.what == "floor":
        for r in rates:
            put(floor(r))
    elif a.what == "words":
        put(formats())
        with tempfile.TemporaryDirectory() as tmp:
            for r in rates:
                for d in designs:
                    put(words(r, d, tmp))
    else:
        fn, jobs = {"control": (control, cfgs), "lookahead": (lookahead, grid),
                    "silence": (silence, grid), "endings": (endings, grid), "ccif": (ccif, grid),
                    "holds": (holds, [(*g, a.secs, a.seeds, a.level) for g in grid]),
                    "hot": (hot, [(*g, a.secs, a.seeds, b) for g in grid for b in ("clip", "soft")])}[a.what]
        with ProcessPoolExecutor(a.jobs) as ex:
            for j, f in [(j, ex.submit(fn, j)) for j in jobs]:
                try:
                    put(f.result())
                except Unstable as e:
                    put(dict(what=a.what, job=str(j), unstable=str(e)))


if __name__ == "__main__":
    main()
