#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge this converter's DSD512 and DSD1024 output with `audioproof modcheck`, and how the defaults at DSD64, DSD128 and DSD256 behave.

    modcheck.py CLI --out DIR                 the gate: every shipped order from PCM, order 6 from DSD64, gate form; the defaults below
    modcheck.py CLI --out DIR --full          the release validation: full form, five rates, meter floor
    modcheck.py CLI --out DIR --case NAME     one case (repeatable; --list prints the names)
    modcheck.py --out DIR --tables            the tables from PCM of a --full run (docs/quality.md has a part)

The limits are audioproof's own (its docs/high-rates.md); nothing is judged here with limits of our
own, except one thing modcheck cannot know: a control. The `second-order` modulator is far
noisier than the limits allow, so it must FAIL. A run in which it passes proves nothing and is an
error.

The noise limits are for DSD512 and above. At DSD64, DSD128 and DSD256 the command's defaults are judged on the rows that do not
depend on the rate (BEHAVIOUR): idle tones, DC, and what is left of an overload. Order 6 at DSD64 is the control there: its idle
tone is over the limit. A slow ramp of DC (600 s) then looks for tones that only some DC values have (RAMPS).

Exit status: 0 every case is as expected, 1 at least one is not, 2 the check could not run.

Needs audioproof at the commit suites/upconverter.toml pins, as `audioproof` on PATH or named by
AUDIOPROOF. The converter lowers the level on purpose; modcheck is told by how much and then judges the level too.
"""
import argparse
import array
import json
import os
import re
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dut  # noqa: E402

TOOL = shutil.which(os.environ.get("AUDIOPROOF", "audioproof"))
RATES = {2822400: "64", 5644800: "128", 11289600: "256", 22579200: "512", 45158400: "1024"}
HIGH = ["512", "1024"]

# what the converter takes away at its default gain of -6 dB: a WAV's full scale goes to 0 dB SACD, 6.0206 dB lower,
# before the gain; DSD keeps its level
GAIN_DB = {"pcm": "12.0206", "dsd64": "6"}

# name: (converter options, rates of the full form, expected verdict)
# Order 8 is not accepted at DSD128, so only order 6 (the default) is measured at the lower rates too.
CASES = {
    "order6-pcm": (["--order", "6"], ["64", "128", "256", *HIGH], True),
    "order6-dsd64": (["--order", "6"], ["256", *HIGH], True),
    "order5-pcm": (["--order", "5"], ["256", *HIGH], True),
    "order7-pcm": (["--order", "7"], ["256", *HIGH], True),
    "order8-pcm": (["--order", "8"], ["256", *HIGH], True),
    "control-second-order": (["--modulator", "second-order"], HIGH, False),
    "dsd64-default": ([], ["64"], True),
    "dsd128-default": ([], ["128"], True),
    "dsd256-default": ([], ["256"], True),
    "control-dsd64-order6": (["--order", "6"], ["64"], False),
}

# The cases judged below DSD512, and the rows judged there, with audioproof's limits.
LOW = ("dsd64-default", "dsd128-default", "dsd256-default", "control-dsd64-order6")
BEHAVIOUR = ("stable_peak", "idle_line_20k_dbfs", "tiny_line_20k_dbfs", "dc_zero_dbfs", "overload_dr_loss_db", "overload_recovered")

# The slow ramp: DC from -0.02 to +0.02 of full scale in 600 s, 44.1 kHz, at the command's defaults. Nothing may be limited, clip or reset.
# (rate, largest line, level): what order 6, the earlier default, gives on the same file (`--ramp-reference` prints it). The line, the
# largest point of the spectrum from 200 Hz to 20 kHz above the median point, may be 6 dB higher, and the level of that band 1 dB.
RAMP_SECONDS = 600
RAMPS = {"dsd64-ramp": ("64", 18.0, -45.12), "dsd128-ramp": ("128", 19.0, -45.12), "dsd256-ramp": ("256", 28.2, -45.09)}
LINE_TOLERANCE_DB, LEVEL_TOLERANCE_DB = 6.0, 1.0

# Limits a shipped setting is known to miss, with the figure it must still reach: (case, rate, figure): floor, or ceiling where the limit is a maximum.
# Order 5 at DSD512 has more noise between 50 and 100 kHz than audioproof's limit of 114 dB allows: measured
# 109.0 dB on 24 December 2026, at the default gain and read at the level of the input (114.7 dB with --gain 0). It is documented where users choose an order
# (docs/quality.md, docs/options.md, --help). Nothing else may miss.
# The DSD64 default: 0.5 s after a full-scale burst its dynamic range is 6.5 dB lower (measured on 1 January 2027), from 132 dB. Order 6 loses 0.4 dB, from
# 108 dB, so the default is still 18 dB better there (docs/quality.md, the DSD64 modulator).
KNOWN_MISSES = {("order5-pcm", "DSD512", "dr_100k_db"): 108.9, ("dsd64-default", "DSD64", "overload_dr_loss_db"): 6.7}


def device(argv):
    """modcheck's device: CLI IN OUT HZ [OPTION ...]; modcheck gives the rate in Hz, the CLI wants 512."""
    cli, src, out, hz, extra = argv[0], argv[1], argv[2], int(argv[3]), argv[4:]
    if hz not in RATES:
        sys.exit(f"modcheck.py: no --rate for {hz} Hz")
    return dut.convert(cli, src, out, RATES[hz], extra)


def known_miss(case, rate, row):
    """The bound of a documented miss when this row is one and still keeps to it, else None."""
    bound = KNOWN_MISSES.get((case, rate, row["key"]))
    value = row.get("value")
    if bound is None or not isinstance(value, float):
        return None
    ok = {"min": value >= bound, "max": value <= bound}.get(row.get("kind"), False)
    return bound if ok else None


def verdict(result, judged, case=None, keys=None):
    """(passed, reasons): every rate of `judged` is there, and no row is missed; with `keys`, only these rows count and each must be there.

    modcheck's own `pass` is not enough on its own: a rate that is absent must not count as passed.
    """
    reasons = []
    rates = {r["name"]: r for r in result.get("rates", [])}
    for name in judged:
        r = rates.get(f"DSD{name}")
        if r is None:
            reasons.append(f"DSD{name}: not measured")
            continue
        rows = [v for v in r.get("verdict", []) if keys is None or v["key"] in keys]
        if not rows:
            reasons.append(f"DSD{name}: no judged row")
        reasons += [f"DSD{name}: {k}: no such row" for k in keys or () if k not in [v["key"] for v in rows]]
        reasons += [f"DSD{name}: {e}" for e in r.get("errors", [])]
        reasons += [f"DSD{name}: {v['key']} = {v.get('value')} (limit {v.get('limit')})"
                    for v in rows if v.get("pass") is not True and known_miss(case, f"DSD{name}", v) is None]
    return not reasons, reasons


def as_expected(name, passed, measured):
    """A case is good when its verdict is the expected one; a control must fail on a measured row."""
    expected = CASES[name][2]
    return passed if expected else (not passed and measured)


def run_case(name, cli, out, full):
    options, full_rates, _ = CASES[name]
    source = "dsd64" if name.endswith("-dsd64") else "pcm"
    low = name in LOW
    rates = full_rates if full or low else HIGH
    where = out / name
    cmd = [TOOL, "modcheck", "--command",
           " ".join([sys.executable, str(Path(__file__).resolve()), "device", str(cli), "{input}", "{output}", "{rate}", *options]),
           "--rates", *rates, "--form", "full" if full else "gate", "--gain-db", GAIN_DB[source], "-o", str(where)]
    if source != "pcm":
        cmd += ["--source", source]
    where.mkdir(parents=True, exist_ok=True)
    (where / "modcheck.json").unlink(missing_ok=True)  # never judge the result of an earlier run
    with open(where / "log.txt", "w") as log:
        rc = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT).returncode
    if rc not in (0, 1) or not (where / "modcheck.json").exists():
        sys.stderr.write((where / "log.txt").read_text()[-2000:])
        sys.exit(2)
    result = json.loads((where / "modcheck.json").read_text())
    passed, reasons = verdict(result, rates if low else HIGH, name, BEHAVIOUR if low else None)
    measured = all(not r.get("errors") for r in result.get("rates", []))
    good = as_expected(name, passed, measured)
    state = "pass" if passed else f"fail ({len(reasons)} rows)"
    print(f"{'ok ' if good else 'BAD'} {name}: {state}"
          f"{'' if CASES[name][2] else ', and it must fail'}, {result['seconds']:.0f} s", flush=True)
    for r in reasons if CASES[name][2] else []:
        print(f"    {r}")
    for r in result.get("rates", []):
        for v in r.get("verdict", []):
            if low and v["key"] in BEHAVIOUR:
                print(f"    {r['name']} {v['key']} = {v.get('value')}, limit {v.get('limit')}")
            if v.get("pass") is not True and known_miss(name, r["name"], v) is not None:
                print(f"    known miss: {r['name']} {v['key']} = {v['value']:.1f}, limit {v['limit']}, "
                      f"bound {known_miss(name, r['name'], v)}")
    return good


def line_over_median(spectrum):
    """How far the largest point from 200 Hz to 20 kHz stands above the median point, dB (`spectrum`: that of `audioproof file`)."""
    points = [db for f, db in zip(spectrum["f"], spectrum["db"][0]) if 200 <= f <= 20000]
    return max(points) - statistics.median(points)


def write_ramp(path, seconds):
    """A mono 32-bit float WAV at 44.1 kHz: DC from -0.02 to +0.02 of full scale."""
    n = 44100 * seconds
    with open(path, "wb") as f:
        f.write(struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", 36 + 4 * n, b"WAVE", b"fmt ", 16, 3, 1, 44100, 4 * 44100, 4, 32, b"data", 4 * n))
        for a in range(0, n, 1 << 20):
            x = array.array("f", (-0.02 + 0.04 * i / n for i in range(a, min(a + (1 << 20), n))))
            if sys.byteorder == "big":
                x.byteswap()
            x.tofile(f)


def measure_ramp(name, cli, out, options=()):
    """(line above the median, level of the band in dB SACD, [limited, clipped, resets]) of the converted ramp."""
    rate = RAMPS[name][0]
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as d:  # the DSD256 file has 850 MB
        src, dst, res = (str(Path(d) / n) for n in ("ramp.wav", "ramp.dsf", "file.json"))
        write_ramp(src, RAMP_SECONDS)
        p = subprocess.run([str(cli), src, dst, "--rate", rate, *options], capture_output=True, text=True, check=False)
        counts = re.findall(r"limited (\d+) clipped (\d+) resets (\d+)", p.stderr)
        if p.returncode or len(counts) != 1:
            sys.exit(f"{name}: the conversion failed ({p.returncode}): {p.stderr[-500:]}")
        dut.check(src, dst, int(rate))
        p = subprocess.run([TOOL, "file", dst, "-o", res], capture_output=True, text=True, check=False)
        if p.returncode:
            sys.exit(f"{name}: audioproof file failed ({p.returncode}): {p.stderr[-500:]}")
        f = json.loads(Path(res).read_text())
    return line_over_median(f["spectrum"]), f["bands"][0]["db"][0], [int(c) for c in counts[0]]


def ramp_good(name, line, level, counts):
    _, line6, level6 = RAMPS[name]
    return counts == [0, 0, 0] and line <= line6 + LINE_TOLERANCE_DB and level <= level6 + LEVEL_TOLERANCE_DB


def run_ramp(name, cli, out):
    line, level, counts = measure_ramp(name, cli, out)
    good = ramp_good(name, line, level, counts)
    print(f"{'ok ' if good else 'BAD'} {name}: line {line:.1f} dB above the median (order 6: {RAMPS[name][1]:g}), level {level:g} dB SACD "
          f"(order 6: {RAMPS[name][2]:g}), limited, clipped, resets: {counts}", flush=True)
    return good


def cell(row):
    v = row["value"]
    if v is None:
        text = "none" if row.get("note") == "none found" else "not measured"
    elif isinstance(v, bool):
        text = "yes" if v else "no"
    else:
        text = f"{v + 0.0:.3f}" if abs(v) < 1 else f"{v:.1f}"
        text = "0.000" if text == "-0.000" else text
    return text if row.get("pass") else text + " **over**"


def limit_text(row):
    if row["kind"] not in ("max", "min", "abs"):
        return "must hold"
    word = {"max": "at most", "min": "at least", "abs": "within ±"}[row["kind"]]
    lim = row["limit"]
    text = f"{lim:g}" if abs(lim) <= 1 or lim == int(lim) else f"{lim:.1f}"
    return f"{word} {text} {row['unit']}".replace("± ", "±")


def table(columns):
    """columns: [(heading, rate result)]; one row per figure, in modcheck's order."""
    order, first = [], {}
    for _, r in columns:
        for v in r["verdict"]:
            if v["key"] not in first:
                order.append(v["key"])
                first[v["key"]] = v
    lines = ["| Figure | Limit | " + " | ".join(h for h, _ in columns) + " |", "|---|---:|" + "---:|" * len(columns)]
    for k in order:
        cells = [next((cell(v) for v in r["verdict"] if v["key"] == k), "") for _, r in columns]
        lines.append(f"| {first[k]['label']} | {limit_text(first[k])} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def tables(out):
    """The report's tables. A lower rate's column has the same figures and no verdict: nothing is marked there."""
    def load(name):
        res = json.loads((out / name / "modcheck.json").read_text())
        cols = []
        for r in res["rates"]:
            rows = r["verdict"] if r["judged"] else [dict(v, **{"pass": True}) for v in r["verdict"]]
            cols.append((r["name"], dict(r, verdict=rows)))
        return cols
    print("### Order 6 from PCM, five rates\n\n" + table(load("order6-pcm")) + "\n")
    for rate in ("DSD512", "DSD1024"):
        cols = [(f"Order {o}", *next(c for c in load(f"order{o}-pcm") if c[0] == rate)[1:]) for o in (5, 6, 7, 8)]
        cols += [("`second-order`", *next(c for c in load("control-second-order") if c[0] == rate)[1:]),
                 ("Meter", *next(c for c in load("floor") if c[0] == rate)[1:])]
        print(f"### Every modulator at {rate}, from PCM\n\n" + table(cols) + "\n")


def main():
    if len(sys.argv) > 5 and sys.argv[1] == "device":
        sys.exit(device(sys.argv[2:]))
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("cli", nargs="?", type=Path)
    p.add_argument("--out", type=Path, default=Path("target/quality/modcheck"))
    p.add_argument("--full", action="store_true")
    p.add_argument("--case", action="append", choices=[*CASES, *RAMPS])
    p.add_argument("--tables", action="store_true")
    p.add_argument("--list", action="store_true")
    p.add_argument("--ramp-reference", action="store_true", help="print the figures of order 6 for RAMPS")
    a = p.parse_args()
    if a.list:
        print("\n".join([*CASES, *RAMPS]))
        return
    if a.tables:
        tables(a.out)
        return
    if not a.cli or not a.cli.is_file():
        p.error("CLI: the dsd-upsample binary to judge")
    if not TOOL:
        sys.exit("audioproof is not on PATH (tools/quality/build-audioproof.sh builds it)")
    if a.full:
        floor = a.out / "floor" / "modcheck.json"
        if not floor.exists():
            subprocess.run([TOOL, "modcheck", "--reference", "--rates", "64", "128", "256", *HIGH, "--form", "full",
                            "-o", str(floor.parent)], stdout=subprocess.DEVNULL)  # exits 1: it leaves the two channel rows out
            if not floor.exists():
                sys.exit("audioproof modcheck --reference wrote no result")
    cli = a.cli.resolve()
    if a.ramp_reference:
        with ThreadPoolExecutor() as pool:
            figures = list(pool.map(lambda c: measure_ramp(c, cli, a.out, ["--order", "6"]), RAMPS))
        for c, (line, level, counts) in zip(RAMPS, figures):
            print(f"{c}, order 6: line {line:.1f}, level {level:g}, limited, clipped, resets: {counts}", flush=True)
        return
    names = a.case or [*CASES, *RAMPS]
    good = [run_case(c, cli, a.out, a.full) for c in names if c in CASES]
    with ThreadPoolExecutor() as pool:  # a ramp is one conversion and one analysis, so the three run together
        good += pool.map(lambda c: run_ramp(c, cli, a.out), [c for c in names if c in RAMPS])
    sys.exit(0 if all(good) else 1)


if __name__ == "__main__":
    main()
