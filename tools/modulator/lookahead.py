# SPDX-License-Identifier: MIT OR Apache-2.0
"""Look-ahead modulator trial (F8, docs/research/dsd512-dsd1024-spike.md at tag v0.3.0 3.5, 3.3.3).

Compares the plain loop (depth 0) with an exhaustive look-ahead of depth 1 and 2 at DSD512
(modulator alone): cost per sample, in-band tone and noise figures, idle tones, hot-input
blow-ups. Depth d costs 2^(d+2) - 2 state updates per sample against 1 for the plain loop
(2 for the library's branch-free form, so a factor of 3 and 7 against it); the stop rule of
the item is a cost of more than 4x the plain loop. One JSON line per figure group.

    python tools/modulator/lookahead.py OUT.jsonl [--rate 512] [--order 6] [--depths 0,1,2]
                                        [--secs 5] [--jobs 4] [--quick]
"""
import argparse
import json
import os
import sys
import time
from multiprocessing import Pool

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hold  # noqa: E402
import idle  # noqa: E402
import sim  # noqa: E402

IDLE_INPUTS = ("silence", "dc+lsb24", "dc-lsb24", "dc+lsb16", "dc+1e-3", "dc+0.1", "alt_lsb24",
               "sq1k_lsb16")


def design(rate, order, depth):
    return sim.balanced(rate, order)


def cost(job):
    """Seconds per million samples on a DC input, best of three (run alone: one job)."""
    rate, order, depth, _ = job
    d = design(rate, order, depth)
    n = 1 << 21
    best = 1e9
    for _ in range(3):
        s = sim.new(d, depth=depth)
        t = time.perf_counter()
        sim.gen(s, 1, 0.3, 1000.0 / (sim.BASE * rate), 0.0, n)
        best = min(best, time.perf_counter() - t)
    return dict(kind="cost", rate=rate, order=order, depth=depth, ns_per_sample=best / n * 1e9)


def figures(job):
    rate, order, depth, _ = job
    d = design(rate, order, depth)
    out = dict(kind="figures", rate=rate, order=order, depth=depth)
    for lv in (-20.0, -3.0, 0.0):
        t = sim.measure_tone(d, rate, lv, depth=depth)
        out[f"sinad{lv:+.0f}"] = None if t["blowups"] else t["sinad_db"]
        out[f"thd{lv:+.0f}"] = None if t["blowups"] else t.get("thd_db")
    out.update(sim.noise_floor(d, rate, depth=depth))
    return out


def holds(job):
    rate, order, depth, secs = job
    d = design(rate, order, depth)
    out = dict(kind="hold", rate=rate, order=order, depth=depth, secs=secs, levels={})
    for lv in (0.51, 0.55, 0.6):
        res = {}
        for name, kind, f in hold.SIGNALS:
            ff = f * (rate // 64) if kind in ("rand", "noise") else f / (sim.BASE * rate)
            s = sim.new(d, depth=depth)
            sim.gen(s, sim.KINDS[kind], lv, ff, 0.0, int(secs * sim.BASE * rate))
            res[name] = dict(blowups=int(s.blowups), clipped=int(s.clipped),
                             resets=int(s.resets), flips=int(s.flips))
        out["levels"][str(lv)] = dict(blowups=sum(v["blowups"] for v in res.values()),
                                      clipped=sum(v["clipped"] for v in res.values()),
                                      resets=sum(v["resets"] for v in res.values()),
                                      signals=res)
    return out


def idles(job):
    rate, order, depth, name = job
    try:
        r = idle.survey(rate, order, name, depth=depth)
    except Exception as e:  # the error is data
        r = dict(rate=rate, order=order, depth=depth, input=name, error=repr(e))
    r["kind"] = "idle"
    return r


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--rate", type=int, default=512)
    ap.add_argument("--order", type=int, default=6)
    ap.add_argument("--depths", default="0,1,2")
    ap.add_argument("--secs", type=float, default=5.0)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--quick", action="store_true", help="depths 0,1; one second holds")
    a = ap.parse_args()
    depths = [0, 1] if a.quick else [int(x) for x in a.depths.split(",")]
    secs = 1.0 if a.quick else a.secs
    r, o = a.rate, a.order
    with open(a.out, "a") as fh:
        def put(x):
            fh.write(json.dumps(x) + "\n")
            fh.flush()
            return x
        costs = [put(cost((r, o, dp, 0))) for dp in depths]  # alone, for the timing
        base = costs[0]["ns_per_sample"]
        for c in costs:
            print("depth %d  %.1f ns/sample  x%.2f of plain" % (c["depth"], c["ns_per_sample"],
                                                              c["ns_per_sample"] / base), flush=True)
        with Pool(a.jobs) as pool:
            for x in pool.imap_unordered(figures, [(r, o, dp, 0) for dp in depths]):
                put(x)
                print({k: (round(v, 1) if isinstance(v, float) else v) for k, v in x.items()}, flush=True)
            for x in pool.imap_unordered(holds, [(r, o, dp, secs) for dp in depths]):
                put(x)
                print("hold depth %d: %s" % (x["depth"], {k: (v["blowups"], v["clipped"], v["resets"])
                                                          for k, v in x["levels"].items()}), flush=True)
            for x in pool.imap_unordered(idles, [(r, o, dp, nm) for dp in depths for nm in IDLE_INPUTS]):
                put(x)
                print("idle depth %s %-12s spur %s dBFS at %s Hz tone %s period %s" % (
                    x.get("depth"), x.get("input"), x.get("spur_dbfs") and round(x["spur_dbfs"], 1),
                    x.get("spur_hz") and round(x["spur_hz"]), x.get("tone"), x.get("period_bits")), flush=True)


if __name__ == "__main__":
    main()
