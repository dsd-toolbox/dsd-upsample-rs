# SPDX-License-Identifier: MIT OR Apache-2.0
"""Compare the out-of-band noise predicted by design.py with the simulated measurement.

For each (DSD rate, order) of the audio family the NTF prediction (`design.predicted`,
linear model, white quantiser noise) is compared with the decoded output of the modulator
alone (`sim.measure_noise`, -60 dB SACD tone, reference decoder of tools/measure), in the
bands 22-96 kHz and 100-192 kHz. Used for F2 of docs/research/dsd512-dsd1024-spike.md at tag v0.3.0:
is the prediction good to 3 dB at DSD64..256, so that it may serve as a pass limit?

    python tools/modulator/oob_check.py [--rates 64,128,256] [--orders 5,6,7,8]
                                        [--jobs 4] [--json OUT.json]

Prints one row per case: prediction, measurement, error (measured - predicted, dB), and
the verdict against the 3 dB limit. Exit 0 always (it is a study, not a gate).
"""
import argparse
import json
import os
import sys
from multiprocessing import Pool

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import design as D  # noqa: E402
import sim  # noqa: E402

LIMIT_DB = 3.0
BANDS = (("u22_96", "u22_96_dbfs"), ("u100_192", "u100_192_dbfs"))


def one(case):
    rate, order = case
    d = D.audio_design(rate, order)
    m = sim.measure_noise(d, rate)
    out = dict(rate=rate, order=order, hinf=D.AUDIO_HINF[(rate, order)])
    for name, key in BANDS:
        out[name] = dict(pred=d["pred"][name], meas=m[key],
                         err=None if m[key] is None else m[key] - d["pred"][name])
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rates", default="64,128,256")
    ap.add_argument("--orders", default="5,6,7,8")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--json")
    a = ap.parse_args()
    cases = [(int(r), int(o)) for r in a.rates.split(",") for o in a.orders.split(",")]
    with Pool(a.jobs) as pool:
        res = pool.map(one, cases)
    print("rate order  band        pred   meas    err  verdict(<=%.0f dB)" % LIMIT_DB)
    worst = {}
    for r in res:
        for name, _ in BANDS:
            b = r[name]
            if b["err"] is None:
                continue
            ok = abs(b["err"]) <= LIMIT_DB
            worst[name] = max(worst.get(name, 0.0), abs(b["err"]))
            print("DSD%-4d %d  %-9s %6.1f %6.1f %+6.1f  %s" % (
                r["rate"], r["order"], name, b["pred"], b["meas"], b["err"],
                "ok" if ok else "OUT"))
    for k, v in worst.items():
        print("worst |error| %s: %.1f dB" % (k, v))
    if a.json:
        with open(a.json, "w") as fh:
            json.dump(res, fh, indent=1)


if __name__ == "__main__":
    main()
