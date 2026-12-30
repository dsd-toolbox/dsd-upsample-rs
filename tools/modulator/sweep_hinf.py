# SPDX-License-Identifier: MIT OR Apache-2.0
"""F5 of docs/research/dsd512-dsd1024-spike.md at tag v0.3.0: H_inf and input limit at DSD512 and DSD1024.

For each (rate, order, H_inf): the amplitude at which slow ramps first blow up, SINAD at
-3 and 0 dB SACD, in-band and ultrasonic noise (modulator alone, as sweep.py), and the
overload counts of a hot input (1 kHz sine and a random walk at 0.9 of full scale) at each
input limit. One table line per candidate on standard output, one JSON line in OUT.

    python tools/modulator/sweep_hinf.py OUT.jsonl [--rates 512,1024] [--orders 6]
        [--hinf 1.20,1.25,...] [--limits 0.51,0.55,0.6] [--secs 6] [--jobs N]
"""
import argparse
import json
import os
import sys
from multiprocessing import Pool

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import design as D  # noqa: E402
import sim  # noqa: E402

RAMPS = (("dc", 0.0), ("sine", 1000.0), ("sine", 20000.0), ("rand", 64))
HOT = (("sine", 1000.0), ("rand", 64))


def one(job):
    rate, order, hinf, limits, secs, hot_secs = job
    d = D.design(rate, order, hinf, D.AUDIO_BAND)
    out = dict(rate=rate, order=order, hinf=hinf, l1norm=d["l1norm"])
    lim = {f"{k}{f:g}": sim.ramp_limit(d, rate, k, f, secs=secs) for k, f in RAMPS}
    out["ramp"] = lim
    out["stable_to"] = min(lim.values())
    for lv in (-3.0, 0.0):
        t = sim.measure_tone(d, rate, lv)
        out[f"sinad{lv:+.0f}"] = None if t["blowups"] else t["sinad_db"]
    out.update(sim.noise_floor(d, rate))
    hot = {}
    for L in limits:
        row = {}
        for k, f in HOT:
            kind = sim.KINDS[k]
            s = sim.new(d, limit=L)
            n = int(hot_secs * sim.BASE * rate)
            fs = sim.BASE * rate
            sim.gen(s, kind, 0.9, f if kind in (3, 4) else f / fs, 0.0, n)
            row[f"{k}{f:g}"] = dict(blowups=int(s.blowups), resets=int(s.resets),
                                    clipped=int(s.clipped), limited=int(s.limited))
        hot[f"{L:g}"] = row
    out["hot"] = hot
    return out


def fmt(v):
    return "  -- " if v is None else "%5.1f" % v


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--rates", default="512,1024")
    ap.add_argument("--orders", default="6")
    ap.add_argument("--hinf", default="1.20,1.25,1.30,1.36,1.40,1.45")
    ap.add_argument("--limits", default="0.51,0.55,0.6")
    ap.add_argument("--secs", type=float, default=6.0)
    ap.add_argument("--hot-secs", type=float, default=3.0)
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 2)
    a = ap.parse_args()
    limits = [float(x) for x in a.limits.split(",")]
    jobs = [(int(r), int(o), float(h), limits, a.secs, a.hot_secs)
            for r in a.rates.split(",") for o in a.orders.split(",") for h in a.hinf.split(",")]
    jobs.sort(key=lambda j: -j[0])
    print("rate ord hinf stable  S-3   S0  n20k u22-96 u100-192 | hot resets "
          "(sine/rand) per limit " + " ".join(f"{x:g}" for x in limits), flush=True)
    with Pool(a.jobs) as pool, open(a.out, "a") as fh:
        for r in pool.imap_unordered(one, jobs):
            fh.write(json.dumps(r) + "\n")
            fh.flush()
            hot = " ".join("%s/%s" % tuple(v[k]["resets"] + v[k]["blowups"] for k in v)
                           for v in r["hot"].values())
            print("%4d %3d %.2f %.3f %s %s %s %s %s | %s" % (
                r["rate"], r["order"], r["hinf"], r["stable_to"], fmt(r["sinad-3"]),
                fmt(r["sinad+0"]), fmt(r["n20_20k_dbfs"]), fmt(r["u22_96_dbfs"]),
                fmt(r["u100_192_dbfs"]), hot), flush=True)


if __name__ == "__main__":
    main()
