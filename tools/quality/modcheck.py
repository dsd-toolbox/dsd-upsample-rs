#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge this converter's DSD512 and DSD1024 output with `dsd-measure modcheck`.

    modcheck.py CLI --out DIR                 the gate: every shipped order, both sources, gate form
    modcheck.py CLI --out DIR --full          the release validation: full form, five rates, meter floor
    modcheck.py CLI --out DIR --case NAME     one case (repeatable; --list prints the names)
    modcheck.py --out DIR --tables            the tables of docs/quality/dsd512-1024.md, from a --full run

The limits are dsd-measure's own (its docs/high-rates.md); nothing is judged here with limits of our
own, except one thing modcheck cannot know: a control. The `second-order` modulator is far
noisier than the limits allow, so it must FAIL. A run in which it passes proves nothing and is an
error. Exit status: 0 every case is as expected, 1 at least one is not, 2 the check could not run.

Runs with the Python of the dsd-measure installation, in the version suites/upconverter.toml pins.
"""
import argparse
import json
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BURST = "overload_dr_loss_db"  # dynamic range lost 0.5 s after a full-scale burst
RATES = {2822400: "64", 5644800: "128", 11289600: "256", 22579200: "512", 45158400: "1024"}
HIGH = ["512", "1024"]

# name: (source, converter options, rates of the full form, expected verdict)
# Order 8 is not accepted at DSD128, so only order 6 (the default) is measured at the lower rates too.
CASES = {
    "order6-pcm": ("pcm", ["--order", "6"], ["64", "128", "256", *HIGH], True),
    "order6-dsd64": ("dsd64", ["--order", "6"], ["128", "256", *HIGH], True),
    "order5-pcm": ("pcm", ["--order", "5"], ["256", *HIGH], True),
    "order7-pcm": ("pcm", ["--order", "7"], ["256", *HIGH], True),
    "order8-pcm": ("pcm", ["--order", "8"], ["256", *HIGH], True),
    "control-second-order": ("pcm", ["--modulator", "second-order"], HIGH, False),
}


def device(argv):
    """modcheck's device: CLI IN OUT HZ [OPTION ...]; modcheck gives the rate in Hz, the CLI wants 512."""
    cli, src, out, hz, extra = argv[0], argv[1], argv[2], int(argv[3]), argv[4:]
    if hz not in RATES:
        sys.exit(f"modcheck.py: no --rate for {hz} Hz")
    return subprocess.run([cli, src, out, "--rate", RATES[hz], *extra], stdin=subprocess.DEVNULL).returncode


def not_judged(result):
    """Rows that say nothing about this converter in this run.

    With a DSD64 source, dsd-measure makes the source files with its reference modulator, which has no
    overload protection: after the full-scale burst its own output stays saturated to the end of the
    file (its docs/high-rates.md). The converter is then given a broken input, and the dynamic range
    after the burst reads the source. The row is left out only when the source file itself is over
    the limit; the PCM cases judge the converter's own recovery.
    """
    src = result.get("source_figures") or {}
    limits = [v["limit"] for r in result.get("rates", []) for v in r.get("verdict", []) if v["key"] == BURST]
    if src.get(BURST) is not None and limits and src[BURST] > max(limits):
        return {BURST}
    return set()


def verdict(result, high):
    """(passed, reasons): every high rate is there and judged, and no row is missed.

    modcheck's own `pass` is not enough on its own: a rate that is absent must not count as passed.
    """
    reasons, skip = [], not_judged(result)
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
                    for v in r.get("verdict", []) if v.get("pass") is not True and v["key"] not in skip]
    return not reasons, reasons


def as_expected(name, passed, measured):
    """A case is good when its verdict is the expected one; a control must fail on a measured row."""
    expected = CASES[name][3]
    return passed if expected else (not passed and measured)


def run_case(name, cli, out, full, floor):
    source, options, full_rates, _ = CASES[name]
    rates = full_rates if full else HIGH
    where = out / name
    cmd = ["dsd-measure", "modcheck", "--command",
           " ".join([sys.executable, str(Path(__file__).resolve()), "device", str(cli), "{input}", "{output}", "{rate}", *options]),
           "--rates", *rates, "--form", "full" if full else "gate", "--source", source, "-o", str(where)]
    if floor and source == "pcm":
        cmd += ["--floor", str(floor)]
    where.mkdir(parents=True, exist_ok=True)
    (where / "modcheck.json").unlink(missing_ok=True)  # never judge the result of an earlier run
    with open(where / "log.txt", "w") as log:
        rc = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT).returncode
    if rc not in (0, 1) or not (where / "modcheck.json").exists():
        sys.stderr.write((where / "log.txt").read_text()[-2000:])
        sys.exit(2)
    result = json.loads((where / "modcheck.json").read_text())
    passed, reasons = verdict(result, HIGH)
    measured = all(not r.get("errors") for r in result.get("rates", []))
    good = as_expected(name, passed, measured)
    state = "pass" if passed else f"fail ({len(reasons)} rows)"
    print(f"{'ok ' if good else 'BAD'} {name}: {state}"
          f"{'' if CASES[name][3] else ', and it must fail'}, {result['seconds']:.0f} s", flush=True)
    for key in sorted(not_judged(result)):
        print(f"    not judged: {key} (the source file itself reads {result['source_figures'][key]:.1f})")
    for r in reasons if CASES[name][3] else []:
        print(f"    {r}")
    return good


def cell(row, skip):
    v = row["value"]
    if v is None:
        text = "none" if row.get("note") == "none found" else "not measured"
    elif isinstance(v, bool):
        text = "yes" if v else "no"
    else:
        text = f"{v + 0.0:.3f}" if abs(v) < 1 else f"{v:.1f}"
        text = "0.000" if text == "-0.000" else text
    if row["key"] in skip:
        return text + " (not judged)"
    return text if row.get("pass") else text + " **over**"


def limit_text(row):
    if row["kind"] not in ("max", "min", "abs"):
        return "must hold"
    word = {"max": "at most", "min": "at least", "abs": "within ±"}[row["kind"]]
    lim = row["limit"]
    text = f"{lim:g}" if abs(lim) <= 1 or lim == int(lim) else f"{lim:.1f}"
    return f"{word} {text} {row['unit']}".replace("± ", "±")


def table(columns):
    """columns: [(heading, rate result, keys not judged)]; one row per figure, in modcheck's order."""
    order, first = [], {}
    for _, r, _ in columns:
        for v in r["verdict"]:
            if v["key"] not in first:
                order.append(v["key"])
                first[v["key"]] = v
    lines = ["| Figure | Limit | " + " | ".join(h for h, _, _ in columns) + " |", "|---|---:|" + "---:|" * len(columns)]
    for k in order:
        cells = [next((cell(v, skip) for v in r["verdict"] if v["key"] == k), "") for _, r, skip in columns]
        lines.append(f"| {first[k]['label']} | {limit_text(first[k])} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def tables(out):
    """The report's tables. A lower rate's column has the same figures and no verdict: nothing is marked there."""
    def load(name):
        res = json.loads((out / name / "modcheck.json").read_text())
        cols = []
        for r in res["rates"]:
            rows = r["verdict"] if r["judged"] else [dict(v, **{"pass": True}) for v in r["verdict"]]
            cols.append((r["name"], dict(r, verdict=rows), not_judged(res) if r["judged"] else set()))
        return cols
    print("### Order 6 from PCM, five rates\n\n" + table(load("order6-pcm")) + "\n")
    for rate in ("DSD512", "DSD1024"):
        cols = [(f"Order {o}", *next(c for c in load(f"order{o}-pcm") if c[0] == rate)[1:]) for o in (5, 6, 7, 8)]
        cols += [("`second-order`", *next(c for c in load("control-second-order") if c[0] == rate)[1:]),
                 ("Meter", *next(c for c in load("floor") if c[0] == rate)[1:])]
        print(f"### Every modulator at {rate}, from PCM\n\n" + table(cols) + "\n")
    print("### Order 6 from DSD64\n\n" + table(load("order6-dsd64")))


def pinned():
    with open(ROOT / "suites" / "upconverter.toml", "rb") as f:
        return tomllib.load(f)["quality"]["dsd_measure_version"]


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
    have = subprocess.run(["dsd-measure", "--version"], capture_output=True, text=True).stdout.strip()
    if have != pinned():
        sys.exit(f"dsd-measure {have or 'not found'}; the suite pins {pinned()}")
    floor = None
    if a.full:
        floor = a.out / "floor" / "modcheck.json"
        if not floor.exists():
            subprocess.run(["dsd-measure", "modcheck", "--reference", "--rates", "64", "128", "256", *HIGH, "--form", "full",
                            "-o", str(floor.parent)], check=True, stdout=subprocess.DEVNULL)
    good = [run_case(c, a.cli.resolve(), a.out, a.full, floor) for c in a.case or CASES]
    sys.exit(0 if all(good) else 1)


if __name__ == "__main__":
    main()
