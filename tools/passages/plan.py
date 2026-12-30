# SPDX-License-Identifier: MIT OR Apache-2.0
"""Which passage of a recording to measure, and how the figures are written down.

Standard library only: the choice is made from the level of each 0.1 s block, so it can be tested without
NumPy (test_plan.py). passages.py reads the audio and measures.
"""
import math
import os
import re
import unicodedata

BLOCK_S = 0.1
FLOOR_DB = -140.0  # a block with less than this counts as this, so that digital black does not decide a step
BEFORE_S, AFTER_S = 10.0, 3.0  # what "quiet to loud" compares
MEASURES = ("bass", "treble", "loud", "quiet", "step", "black", "fade")
PCM_ONLY = ("black", "fade")  # made with exact zeros, which DSD does not have


def db(power):
    """dBFS of a mean square; a full-scale sine reads 0."""
    return 10 * math.log10(max(2.0 * power, 1e-30))


def _sums(values):
    out = [0.0]
    for v in values:
        out.append(out[-1] + v)
    return out


def words(text):
    """Lower case, no accents, everything but letters and digits is a space: " the wall 01 flac "."""
    plain = unicodedata.normalize("NFKD", text.casefold().replace("'", "").replace("\u2019", ""))
    return " " + " ".join(re.findall(r"[^\W_]+", "".join(c for c in plain if not unicodedata.combining(c)))) + " "


def matches(path, wish):
    """Does the path hold all of "match" (a list inside it: any one of these) and none of "not"? Whole words."""
    text = words(path)
    return (all(any(words(o) in text for o in ([m] if isinstance(m, str) else m)) for m in wish["match"])
            and not any(words(o) in text for o in wish.get("not", ())))


def why_no_match(wish, paths):
    """For a wish without a recording: how many files of which kind hold each of its words. No file names."""
    out = []
    for m in wish["match"]:
        kinds = {}
        for p in paths:
            if matches(p, {"match": [m]}):
                kind = os.path.splitext(p)[1].lower() or "no extension"
                kinds[kind] = kinds.get(kind, 0) + 1
        name = m if isinstance(m, str) else " or ".join(m)
        out.append(f"{name!r}: " + (", ".join(f"{n} {k}" for k, n in sorted(kinds.items())) or "no file"))
    return "; ".join(out)


def choose_in(measure, blocks, length_s, part=None):
    """choose() inside `part` = [from, to] in s of the recording; below zero counts from the end, null is the end."""
    n = len(blocks["audio"])

    def at(s, default):
        return default if s is None else min(n, max(0, round(s / BLOCK_S) + (n if s < 0 else 0)))
    a, b = (at(part[0], 0), at(part[1], n)) if part else (0, n)
    if a >= b:
        raise ValueError("the recording is too short for this part")
    start, level = choose(measure, {k: v[a:b] for k, v in blocks.items()}, length_s)
    return start + a * BLOCK_S, level


def fade_gain_db(at):
    """The computed fade at `at` (0 to 1 of the passage): the first third as it is, then evenly to -120 dB at eight
    ninths, then None: digital black."""
    if at >= 8 / 9:
        return None
    return -120 * max(0.0, at - 1 / 3) / (8 / 9 - 1 / 3)


def choose(measure, blocks, length_s):
    """(start in s, level in dB) of the passage of `length_s` that has most of what `measure` names.

    `blocks` holds one list per kind, one mean square per 0.1 s: "audio" (up to 20 kHz), "bass" (20 to 80 Hz),
    "treble" (above 10 kHz), and "zero": 1 where every sample of the block is exactly zero.
    bass, treble, loud: the highest mean level. fade: as loud, the fade is computed later. quiet: the lowest mean
    level among passages with at most a tenth of digital black. step: the largest rise from the 10 s before a moment to the 3 s after it; the moment is put at
    two thirds of the passage. black: the recording's first and last seconds are used, so there is nothing to choose.
    """
    audio, n = blocks["audio"], len(blocks["audio"])
    want = min(n, max(1, round(length_s / BLOCK_S)))
    if not n:
        raise ValueError("no audio")
    if measure == "black":
        return 0.0, db(sum(audio) / n)
    if measure in ("bass", "treble", "loud", "fade", "quiet"):
        s = _sums(blocks[measure] if measure in ("bass", "treble") else audio)
        z = _sums(blocks["zero"])
        starts = [i for i in range(n - want + 1) if measure != "quiet" or z[i + want] - z[i] <= want / 10]
        if not starts:
            raise ValueError("digital black everywhere")
        best = (min if measure == "quiet" else max)(starts, key=lambda i: (s[i + want] - s[i], i))
        return best * BLOCK_S, db((s[best + want] - s[best]) / want)
    if measure == "step":
        a, b = round(BEFORE_S / BLOCK_S), round(AFTER_S / BLOCK_S)
        if n < a + b:
            raise ValueError("too short for a step")
        s = _sums(audio)

        def rise(i):
            return max(db((s[i + b] - s[i]) / b), FLOOR_DB) - max(db((s[i] - s[i - a]) / a), FLOOR_DB)
        at = max(range(a, n - b + 1), key=rise)
        return min(max(0, at - want * 2 // 3), n - want) * BLOCK_S, rise(at)
    raise ValueError(f"unknown measure {measure!r}; known: {', '.join(MEASURES)}")


def better(measure, a, b):
    """Is level `a` more of what `measure` looks for than `b`?"""
    return a < b if measure == "quiet" else a > b


def check_list(doc):
    """The passages of a list, or ValueError with the first entry that cannot be used."""
    seen = set()
    for p in doc.get("passages", []):
        name = p.get("id")
        if not isinstance(name, str) or not name.replace("-", "").isalnum() or name in seen:
            raise ValueError(f"id {name!r}: letters, digits and '-', each id once")
        seen.add(name)
        path = p.get("path", "")
        if not path or path.startswith("/") or ".." in path.split("/"):
            raise ValueError(f"{name}: path must be inside the music folder")
        if p.get("measure") not in MEASURES:
            raise ValueError(f"{name}: unknown measure {p.get('measure')!r}")
        if not p.get("start_s", -1) >= 0 or not 5 <= p.get("length_s", 0) <= 120:
            raise ValueError(f"{name}: start_s from 0, length_s from 5 to 120")
    if not seen:
        raise ValueError("no passages")
    return doc["passages"]


# key, heading, more is worse
COLUMNS = (
    ("error_db", "Error, audible band"),
    ("error_worst_db", "Worst 50 ms"),
    ("quiet_audible_db", "Quiet parts, audible"),
    ("quiet_20_50k_db", "Quiet parts, 20-50 kHz"),
    ("quiet_50_100k_db", "Quiet parts, 50-100 kHz"),
    ("black_audible_db", "Digital black, audible"),
    ("black_20_50k_db", "Digital black, 20-50 kHz"),
    ("black_50_100k_db", "Digital black, 50-100 kHz"),
)
SOURCE_COLUMNS = (("source_20_50k_db", "Source there, 20-50 kHz"), ("source_50_100k_db", "Source there, 50-100 kHz"))
COUNTERS = ("limited", "clipped", "resets")


def verdict(results):
    """(exit status, lines): 2 a passage was not measured, 1 the new build clips states or resets more often."""
    status, lines = 0, []
    for r in results:
        if "failed" in r:
            status = 2
            lines.append(f"NOT MEASURED {r['id']}: {r['failed']}")
        elif "skipped" not in r:
            for k in ("clipped", "resets"):
                if r["new"][k] > r["base"][k]:
                    status = max(status, 1)
                    lines.append(f"WORSE {r['id']}: {k} {r['base'][k]} -> {r['new'][k]}")
    if not any("base" in r for r in results):
        status = 2
        lines.append("NOTHING MEASURED")
    return status, lines


def table(results):
    """Markdown: per passage the present figure and the difference (new minus present; below zero is better)."""
    def cell(r, k):
        a, b = r["base"].get(k), r["new"].get(k)
        return "–" if a is None or b is None else f"{a:.1f} ({b - a:+.1f})"
    def source(r, k):
        return f"{r['base'][k]:.1f}" if k in r["base"] else "–"
    out = ["| Passage | " + " | ".join(h for _, h in COLUMNS + SOURCE_COLUMNS)
           + " | Peak (dB SACD) | Limited | Clipped | Resets |",
           "|---|" + "--:|" * (len(COLUMNS) + len(SOURCE_COLUMNS) + 4)]
    for r in results:
        if "base" not in r:
            why = f"not measured: {r['failed']}" if "failed" in r else f"left out: {r['skipped']}"
            out.append(f"| {r['id']} | {why} |" + " |" * (len(COLUMNS) + len(SOURCE_COLUMNS) + 3))
            continue
        out.append(f"| {r['id']} | " + " | ".join(cell(r, k) for k, _ in COLUMNS) + " | "
                   + " | ".join(source(r, k) for k, _ in SOURCE_COLUMNS) + f" | {cell(r, 'peak_dbsacd')} | "
                   + " | ".join(f"{r['base'][k]} → {r['new'][k]}" for k in COUNTERS) + " |")
    return "\n".join(out) + "\n"
