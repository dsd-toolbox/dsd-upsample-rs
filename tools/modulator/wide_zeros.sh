#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# F6 of #71: wider NTF zeros (to 50 or 100 kHz) against the audio-band table (to 20 kHz)
# at DSD512 and DSD1024, modulator alone. Prints the linear-model figures, the tone and
# noise figures, the ramp limits and the hold test. Heavy: run on a runner, not on a laptop.
#   tools/modulator/wide_zeros.sh [OUTDIR] [ORDERS]     (default /tmp/wide-zeros, "6")
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-/tmp/wide-zeros}
orders=${2:-6}
jobs=${JOBS:-4}
mkdir -p "$out"
cands=""
for r in 512 1024; do for o in $orders; do for b in 20000 50000 100000; do
  cands="$cands${cands:+,}$r:$o:1.36:$b"
done; done; done
echo "== linear model (design.py)"
python3 -I - "$here" "$orders" <<'PY'
import sys
sys.path.insert(0, sys.argv[1])
import design as D
for r in (512, 1024):
    for o in sys.argv[2].split():
        for band in (20000, 50000, 100000):
            d = D.design(r, int(o), 1.36, band)
            print("DSD%d order %s band %6d  pole_err %.1e  l1 %.2f  zeros_hz %s  pred %s" % (
                r, o, band, d["pole_err"], d["l1norm"],
                [round(x) for x in d["zero_hz"]], {k: round(v, 1) for k, v in d["pred"].items()}))
PY
echo "== tone and noise (metrics.py)"
python3 "$here/metrics.py" "$out/metrics.jsonl" --cands "$cands" --jobs "$jobs"
echo "== hold test, 0.51 and 0.55, 5 s per signal (hold.py)"
python3 "$here/hold.py" "$out/hold.jsonl" --cands "$cands" --levels 0.51,0.55 --secs 5 --jobs "$jobs"
python3 -I - "$out/hold.jsonl" <<'PY'
import json, sys
for l in sorted((json.loads(x) for x in open(sys.argv[1])), key=lambda r: (r["cand"], r["level"])):
    bad = [k for k, v in l["signals"].items() if v["blowups"]]
    print("%-24s level %.2f blowups %d %s" % (l["cand"], l["level"], l["blowups"], bad))
PY
