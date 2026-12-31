#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Performance figures of the candidate gate: the candidate CLI against the previous release on the
same machine, same inputs, runs interleaved (old, new, old, new ...), real-time factor (audio
seconds per wall second), best and median of REPS (default 5).

    perf.py OLD-CLI NEW-CLI OUT.json [--max-slower PERCENT] [--fastest NAME=CLI]

Cases are the single-conversion cases of docs/quality.md (all threads and one thread, 60 s of stereo
audio). Fails when a case's median is more than --max-slower percent (default 3) below the previous
release's. Valid only on a quiet host: the CPU time other processes used during the whole run, read from
/proc/stat minus our own children's, must stay under FOREIGN_MAX_CPUS (default 1.0) averaged over the run
and over a 10 s idle sample before and after; otherwise the result is INVALID (exit 2), whatever the speeds.
The load average and the sampled figures are written to OUT.json.

--fastest gives the fastest earlier release (tools/gate/fastest-release.txt) as a third build. Small steps,
each within the limit against the last release, add up; this shows them. A case more than --max-slower
percent below it prints a WARNING and does not change the exit status.
"""
import json
import os
import resource
import statistics
import subprocess
import sys
import tempfile
import time

CASES = [  # name, source, extra args
    # the same modulator in both builds: 0.4.2 and earlier have order 6 as the default at DSD64, DSD128 and DSD256, later ones do not
    ("DSD64 to DSD256 order 6, all threads", "d64", ["--rate", "256", "--order", "6"]),
    ("DSD64 to DSD128 order 6, all threads", "d64", ["--rate", "128", "--order", "6"]),
    ("44.1 kHz PCM to DSD64 order 6, all threads", "p44", ["--rate", "64", "--order", "6"]),
    ("44.1 kHz PCM to DSD128 order 6, all threads", "p44", ["--rate", "128", "--order", "6"]),
    ("44.1 kHz PCM to DSD256 order 6, all threads", "p44", ["--rate", "256", "--order", "6"]),
    ("176.4 kHz PCM to DSD256 order 6, all threads", "p176", ["--rate", "256", "--order", "6"]),
    ("DSD64 to DSD256 order 6, one thread", "d64", ["--rate", "256", "--order", "6", "--single-thread"]),
    ("44.1 kHz PCM to DSD128 order 6, one thread", "p44", ["--rate", "128", "--order", "6", "--single-thread"]),
]
# Measured and printed, not judged: the builds' defaults differ, so the change is the price of a decision
# (docs/quality.md, Decisions). Move it to CASES once the previous release has the same default.
NOT_JUDGED = [
    ("44.1 kHz PCM to DSD64 at the defaults", "p44", ["--rate", "64"]),
    ("44.1 kHz PCM to DSD128 at the defaults", "p44", ["--rate", "128"]),
    ("DSD64 to DSD128 at the defaults", "d64", ["--rate", "128"]),
    ("44.1 kHz PCM to DSD256 at the defaults", "p44", ["--rate", "256"]),
    ("DSD64 to DSD256 at the defaults", "d64", ["--rate", "256"]),
]
SECONDS = 60


def cpu_jiffies():
    f = open("/proc/stat").readline().split()[1:]
    v = list(map(int, f))
    return sum(v[:3]) + sum(v[5:8])  # user nice system irq softirq steal


def own_children():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return (r.ru_utime + r.ru_stime) * os.sysconf("SC_CLK_TCK")


def idle_sample(sec=10):
    a = cpu_jiffies(); t = time.time(); time.sleep(sec)
    return (cpu_jiffies() - a) / os.sysconf("SC_CLK_TCK") / (time.time() - t)  # CPUs busy


def change_pct(times, base):
    """Median speed of the candidate against the build `base`, in percent (negative: slower)."""
    return (statistics.median(times["new"]) / statistics.median(times[base]) - 1) * 100


def warnings(changes, name, slower):
    """One line for each (case, percent) that is more than `slower` percent below the fastest release."""
    return [f"WARNING: {case}: {c:+.2f} % against {name}, the fastest earlier release" for case, c in changes if c < -slower]


def main():
    old, new, out = sys.argv[1:4]
    fastest, fast_cli = sys.argv[sys.argv.index("--fastest") + 1].split("=", 1) if "--fastest" in sys.argv else (None, None)
    slower = float(sys.argv[sys.argv.index("--max-slower") + 1]) if "--max-slower" in sys.argv else 3.0
    reps = int(os.environ.get("REPS", "5")); fmax = float(os.environ.get("FOREIGN_MAX_CPUS", "1.0"))
    w = tempfile.mkdtemp()
    for n, args in (("d64.dsf", ["gen", "{}", "--rate", "64"]), ("p44.wav", ["gen", "{}", "--fs", "44100", "--bits", "24"]),
                    ("p176.wav", ["gen", "{}", "--fs", "176400", "--bits", "24"])):
        p = os.path.join(w, n)
        subprocess.run([new] + [p if a == "{}" else a for a in args] + ["--seconds", str(SECONDS), "--channels", "2", "--level", "-12"],
                       check=True, stdout=subprocess.DEVNULL)
    src = {"d64": "d64.dsf", "p44": "p44.wav", "p176": "p176.wav"}
    res = {"loadavg_start": open("/proc/loadavg").read().split()[:3], "idle_cpus_start": idle_sample(), "cases": []}
    j0, c0, t0 = cpu_jiffies(), own_children(), time.time()
    bad, against_fastest = [], []
    builds = [("old", old), ("new", new)] + ([("fastest", fast_cli)] if fastest else [])
    for name, s, extra in CASES + NOT_JUDGED:
        judged = (name, s, extra) in CASES
        times = {which: [] for which, _ in builds}
        for i in range(reps):
            for which, exe in builds:
                o = os.path.join(w, "o.dsf")
                if os.path.exists(o):
                    os.remove(o)  # an existing output is refused since 0.4.2; older builds know no --overwrite
                a = time.time()
                subprocess.run([exe, os.path.join(w, src[s]), o] + extra, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                times[which].append(SECONDS / (time.time() - a))
                os.remove(o)
        r = {"case": name, **{f"{k}_best": max(v) for k, v in times.items()}, **{f"{k}_median": statistics.median(v) for k, v in times.items()}}
        r["change_median_pct"] = change_pct(times, "old")
        if fastest and judged:
            r["change_to_fastest_pct"] = change_pct(times, "fastest")
            against_fastest.append((name, r["change_to_fastest_pct"]))
        r["pass"] = r["change_median_pct"] >= -slower if judged else None
        res["cases"].append(r)
        print(f"{name:44s} old {r['old_best']:6.2f}/{r['old_median']:6.2f}  new {r['new_best']:6.2f}/{r['new_median']:6.2f}  {r['change_median_pct']:+.2f} %  {'not judged' if not judged else 'ok' if r['pass'] else 'SLOWER'}", flush=True)
        if r["pass"] is False:
            bad.append(name)
    wall = time.time() - t0
    foreign = ((cpu_jiffies() - j0) - (own_children() - c0)) / os.sysconf("SC_CLK_TCK") / wall
    res.update(foreign_cpus_during=foreign, idle_cpus_end=idle_sample(), loadavg_end=open("/proc/loadavg").read().split()[:3], wall_seconds=wall)
    invalid = [k for k, v in (("start", res["idle_cpus_start"]), ("during", foreign), ("end", res["idle_cpus_end"])) if v > fmax]
    res["valid"] = not invalid
    res["fastest"] = fastest
    res["warnings"] = warnings(against_fastest, fastest, slower)
    json.dump(res, open(out, "w"), indent=1)
    print(f"foreign CPU use: start {res['idle_cpus_start']:.2f}, during {foreign:.2f}, end {res['idle_cpus_end']:.2f} CPUs (limit {fmax})")
    for line in res["warnings"]:
        print(line)
    if fastest and not res["warnings"]:
        print(f"perf: no case slower than {fastest}, the fastest earlier release, by more than {slower:.1f} %")
    if invalid:
        print("PERF RESULT INVALID: the host was busy at: " + ", ".join(invalid), file=sys.stderr); return 2
    if bad:
        print("PERF REGRESSION in: " + "; ".join(bad), file=sys.stderr); return 1
    print("perf: no case slower than the previous release by more than %.1f %%" % slower)
    return 0


if __name__ == "__main__":
    sys.exit(main())
