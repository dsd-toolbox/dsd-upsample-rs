#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge this converter's DSD512 and DSD1024 output with `audioproof modcheck`.

    modcheck.py CLI --out DIR                 the gate: every shipped order from PCM, order 6 from DSD64, gate form
    modcheck.py CLI --out DIR --full          the release validation: full form, five rates, meter floor
    modcheck.py CLI --out DIR --case NAME     one case (repeatable; --list prints the names)
    modcheck.py --out DIR --tables            the tables from PCM of a --full run (docs/quality.md has a part)

The limits are audioproof's own (its docs/high-rates.md); nothing is judged here with limits of our
own, except one thing modcheck cannot know: a control. The `second-order` modulator is far
noisier than the limits allow, so it must FAIL. A run in which it passes proves nothing and is an
error. Exit status: 0 every case is as expected, 1 at least one is not, 2 the check could not run.

Needs audioproof at the commit suites/upconverter.toml pins, as `audioproof` on PATH or named by
AUDIOPROOF. The converter lowers the level on purpose; modcheck is told by how much and then judges the level too.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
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
}

# Limits a shipped order is known to miss, with the figure it may not fall below: (case, rate, figure): floor.
# Order 5 at DSD512 has more noise between 50 and 100 kHz than audioproof's limit of 114 dB allows: measured
# 109.0 dB on 24 December 2026, at the default gain and read at the level of the input (114.7 dB with --gain 0). It is documented where users choose an order
# (docs/quality/dsd512-1024.md, docs/options.md, --help). Nothing else may miss.
KNOWN_MISSES = {("order5-pcm", "DSD512", "dr_100k_db"): 108.9}


def device(argv):
    """modcheck's device: CLI IN OUT HZ [OPTION ...]; modcheck gives the rate in Hz, the CLI wants 512."""
    cli, src, out, hz, extra = argv[0], argv[1], argv[2], int(argv[3]), argv[4:]
    if hz not in RATES:
        sys.exit(f"modcheck.py: no --rate for {hz} Hz")
    return dut.convert(cli, src, out, RATES[hz], extra)


def known_miss(case, rate, row):
    """The floor of a documented miss when this row is one and still reaches it, else None."""
    floor = KNOWN_MISSES.get((case, rate, row["key"]))
    value = row.get("value")
    ok = floor is not None and row.get("kind") == "min" and isinstance(value, float) and value >= floor
    return floor if ok else None


def verdict(result, high, case=None):
    """(passed, reasons): every high rate is there and judged, and no row is missed.

    modcheck's own `pass` is not enough on its own: a rate that is absent must not count as passed.
    """
    reasons = []
    rates = {r["name"]: r for r in result.get("rates", [])}
    for name in high:
        r = rates.get(f"DSD{name}")
        if r is None:
            reasons.append(f"DSD{name}: not measured")
            continue
        if not r.get("verdict"):
            reasons.append(f"DSD{name}: no judged row")
        reasons += [f"DSD{name}: {e}" for e in r.get("errors", [])]
        reasons += [f"DSD{name}: {v['key']} = {v.get('value')} (limit {v.get('limit')})"
                    for v in r.get("verdict", []) if v.get("pass") is not True and known_miss(case, f"DSD{name}", v) is None]
    return not reasons, reasons


def as_expected(name, passed, measured):
    """A case is good when its verdict is the expected one; a control must fail on a measured row."""
    expected = CASES[name][2]
    return passed if expected else (not passed and measured)


def run_case(name, cli, out, full):
    options, full_rates, _ = CASES[name]
    source = "dsd64" if name.endswith("-dsd64") else "pcm"
    rates = full_rates if full else HIGH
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
    passed, reasons = verdict(result, HIGH, name)
    measured = all(not r.get("errors") for r in result.get("rates", []))
    good = as_expected(name, passed, measured)
    state = "pass" if passed else f"fail ({len(reasons)} rows)"
    print(f"{'ok ' if good else 'BAD'} {name}: {state}"
          f"{'' if CASES[name][2] else ', and it must fail'}, {result['seconds']:.0f} s", flush=True)
    for r in reasons if CASES[name][2] else []:
        print(f"    {r}")
    for r in result.get("rates", []):
        for v in r.get("verdict", []):
            if v.get("pass") is not True and known_miss(name, r["name"], v) is not None:
                print(f"    known miss: {r['name']} {v['key']} = {v['value']:.1f}, limit {v['limit']}, "
                      f"floor {known_miss(name, r['name'], v)}")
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
    p.add_argument("--case", action="append", choices=list(CASES))
    p.add_argument("--tables", action="store_true")
    p.add_argument("--list", action="store_true")
    a = p.parse_args()
    if a.list:
        print("\n".join(CASES))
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
    good = [run_case(c, a.cli.resolve(), a.out, a.full) for c in a.case or CASES]
    sys.exit(0 if all(good) else 1)


if __name__ == "__main__":
    main()
