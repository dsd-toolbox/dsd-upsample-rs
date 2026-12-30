# SPDX-License-Identifier: MIT OR Apache-2.0
"""Trellis modulator trial (issue 380, docs/research/trellis.md at tag v0.3.0): the plain loop of the
library against a small-lookahead M-algorithm trellis (tools/trellis-proto), modulator alone,
at DSD64, DSD128 and DSD256, on two source types and the stress holds of the acceptance gate.

    cargo build --release --manifest-path tools/trellis-proto/Cargo.toml
    python tools/modulator/trellis.py OUT.jsonl [--rates 64,128,256] [--orders 6]
        [--cfgs plain,k4d8,k8d16] [--secs 5] [--jobs 4] [--what tone,twotone,hold,speed]

A config is `plain` (the loop of modulator.rs, in the prototype binary) or `k<K>d<D>[r<RHO>]`
(K survivors, decision delay D samples, cost decay RHO, default 1). Design: the audio-band
table of the library (orders and H_inf of docs/modulator-design.md at tag v0.3.0, states scaled by
state_scale.json), so `plain` reproduces the shipped loop. One JSON line per figure.
Source types: a 1 kHz tone (SINAD at -3 and 0 dB SACD, noise with the tone at -60 dB SACD)
and a 19 + 20 kHz two-tone (CCIF IMD, 0 dB SACD peak); stress: the hold signals of
hold.py at 0.51 and 0.55 for --secs seconds; speed: ns per sample on DC at 0.3.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from multiprocessing import Pool

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "measure"))
sys.path.insert(0, HERE)
import analyse  # noqa: E402
import decode  # noqa: E402
import hold  # noqa: E402
import sim  # noqa: E402

BIN = os.environ.get("TRELLIS_BIN", os.path.join(HERE, "..", "trellis-proto", "target", "release",
                                                  "trellis-proto"))
BASE = sim.BASE


def parse_cfg(c):
    if c == "plain":
        return dict(mode="plain")
    m = re.fullmatch(r"k(\d+)d(\d+)(?:r([0-9.]+))?", c)
    if not m:
        raise SystemExit(f"bad config {c}")
    return dict(mode="trellis", k=int(m[1]), delay=int(m[2]), rho=float(m[3] or 1.0))


def coef_file(rate, order, tmp):
    d = sim.balanced(rate, order)
    p = os.path.join(tmp, f"coef-{rate}-{order}.txt")
    with open(p, "w") as fh:
        fh.write(f"{order}\n")
        for k in ("a", "g", "b", "c"):
            fh.write(" ".join(repr(float(v)) for v in d[k]) + "\n")
    return p


def run_bin(coef, cfg, gen, amp, fn, n, fn2=0.0, seed=1, bits=None, limit=0.51):
    cmd = [BIN, "--coef", coef, "--mode", cfg["mode"], "--gen", gen, "--amp", repr(amp),
           "--fn", repr(fn), "--fn2", repr(fn2), "--n", str(int(n)), "--seed", str(seed),
           "--limit", repr(limit)]
    if cfg["mode"] == "trellis":
        cmd += ["--k", str(cfg["k"]), "--delay", str(cfg["delay"]), "--rho", repr(cfg["rho"])]
    if bits:
        cmd += ["--bits", bits]
    r = subprocess.run(cmd, capture_output=True, text=True, check=True)
    return json.loads(r.stdout)


def coherent(f0, fs_ref=352800, n=1 << 18):
    return round(f0 * n / fs_ref) * fs_ref / n


def bits_tone(coef, cfg, rate, gen, amp, freqs, secs_settle=0.3, out_fs=352800, npts=1 << 18):
    fs = BASE * rate
    r = fs // out_fs
    skip = int(secs_settle * fs) // r * r
    n = skip + (npts + 600) * r
    with tempfile.NamedTemporaryFile(suffix=".bits", delete=False) as tf:
        path = tf.name
    try:
        st = run_bin(coef, cfg, gen, amp, freqs[0] / fs, n, fn2=(freqs[1] / fs if len(freqs) > 1 else 0.0),
                     bits=path, limit=1e9)
        bits = np.fromfile(path, dtype=np.uint8)
    finally:
        os.remove(path)
    y = decode.decode_bits(bits, fs, out_fs)[skip // r:]
    return y, st


def noise_bits(coef, cfg, rate, amp=0.5e-3):
    fs = BASE * rate
    out_fs = 705600 if rate <= 128 else 1411200
    r = fs // out_fs
    npts = analyse.points(out_fs, 1 << 20)
    skip = int(0.3 * fs) // r * r
    n = skip + (npts * 2 + 600) * r
    with tempfile.NamedTemporaryFile(suffix=".bits", delete=False) as tf:
        path = tf.name
    try:
        run_bin(coef, cfg, "sine", amp, coherent(1000.0) / fs, n, bits=path, limit=1e9)
        bits = np.fromfile(path, dtype=np.uint8)
    finally:
        os.remove(path)
    return decode.decode_bits(bits, fs, out_fs)[skip // r:], out_fs


def figures(job):
    rate, order, cname, what, secs = job
    cfg = parse_cfg(cname)
    out = dict(rate=rate, order=order, cfg=cname, what=what)
    with tempfile.TemporaryDirectory() as tmp:
        coef = coef_file(rate, order, tmp)
        fs = BASE * rate
        if what == "tone":
            for lv in (-3.0, 0.0):
                y, st = bits_tone(coef, cfg, rate, "sine", 0.5 * 10 ** (lv / 20), [coherent(1000.0)])
                t = analyse.tone(y, 352800, coherent(1000.0))
                out[f"sinad{lv:+.0f}"] = t["sinad_db"]
                out[f"clipped{lv:+.0f}"] = st["clipped"]
                out[f"resets{lv:+.0f}"] = st["resets"]
            y, out_fs = noise_bits(coef, cfg, rate)
            u = analyse.ultrasonic(y, out_fs)
            out.update(u22_96=u["u22_96_dbfs"], u100_192=u["u100_192_dbfs"])
            y, st = bits_tone(coef, cfg, rate, "sine", 0.5e-3 * 1.0, [coherent(1000.0)])
            out["n20_20k"] = analyse.tone(y, 352800, coherent(1000.0))["noise_dbfs"]
        elif what == "twotone":
            y, st = bits_tone(coef, cfg, rate, "twotone", 0.5, [coherent(19000.0), coherent(20000.0)])
            c = analyse.ccif(y, 352800)
            out.update(imd_db=c["imd_db"], imdn_db=c["imdn_db"], clipped=st["clipped"],
                       resets=st["resets"])
        elif what == "speed":
            n = 1 << 22
            best = min(run_bin(coef, cfg, "dc", 0.3, 0.0, n)["ns_per_sample"] for _ in range(3))
            out["ns_per_sample"] = best
        elif what == "hold":
            res = {}
            for lv in (0.51, 0.55):
                tot = dict(clipped=0, resets=0, limited=0)
                bad = {}
                for name, kind, f in hold.SIGNALS:
                    ff = f * (rate // 64) if kind in ("rand", "noise") else f / fs
                    gen = {"dc": "dc", "sine": "sine", "square": "square", "rand": "rand",
                           "noise": "white"}[kind]
                    st = run_bin(coef, cfg, gen, lv, ff, int(secs * fs), limit=1e9)
                    for k in tot:
                        tot[k] += st[k]
                    if st["clipped"]:
                        bad[name] = st["clipped"]
                tot["signals"] = bad
                res[str(lv)] = tot
            out["levels"] = res
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--rates", default="64,128,256")
    ap.add_argument("--orders", default="6")
    ap.add_argument("--cfgs", default="plain,k4d8,k8d16")
    ap.add_argument("--what", default="tone,twotone,hold,speed")
    ap.add_argument("--secs", type=float, default=5.0)
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    speed = [w for w in a.what.split(",") if w == "speed"]
    rest = [w for w in a.what.split(",") if w != "speed"]
    mk = lambda ws: [(int(r), int(o), c, w, a.secs) for w in ws for r in a.rates.split(",")  # noqa: E731
                     for o in a.orders.split(",") for c in a.cfgs.split(",")]
    with open(a.out, "a") as fh:
        def put(x):
            fh.write(json.dumps(x) + "\n")
            fh.flush()
            print(json.dumps({k: (round(v, 1) if isinstance(v, float) else v) for k, v in x.items()}),
                  flush=True)
        for j in mk(speed):  # alone, for the timing
            put(figures(j))
        with Pool(a.jobs) as pool:
            for x in pool.imap_unordered(figures, mk(rest)):
                put(x)


if __name__ == "__main__":
    main()
