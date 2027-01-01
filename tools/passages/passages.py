#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge a change of the modulator on real music: choose passages by measurement, then measure two builds on them.

    passages.py fetch  WANTED.json --music DIR                   download the free recordings a list names
    passages.py choose WANTED.json --music DIR --out LIST.json   pick each passage by its level
    passages.py run    LIST.json --music DIR --base CMD --new CMD [--rate 64] --out DIR
    passages.py selftest                                         check the measurement on signals with a known error

The music folder is only read. A passage is cut into a temporary folder, converted, measured and removed; what
stays is figures (results.json, results.md) and the list of passages. Method and columns: README.md.
Needs NumPy, SciPy and soundfile.
"""
import argparse
import contextlib
import hashlib
import json
import os
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor

import numpy as np
from scipy import fft, signal

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "measure")]
import analyse  # noqa: E402
import decode  # noqa: E402
import dsdio  # noqa: E402
import plan  # noqa: E402

FS = 352800  # rate of the reference decode
LOW = 88200  # rate of the audible-band comparison
SACD_REF = 0.5  # 0 dB SACD is half of full modulation; a PCM file's full scale is converted to it
EDGE_S = 0.5  # not judged at each end: the filters start and stop there
AFTER_BLACK_S = 0.2  # digital black counts from this long after the last sound
MEASURE_S = 0.05
FADE_S = 0.01
HIGH = ((20000, 50000), (50000, 100000))


# --- reading -------------------------------------------------------------------------------------------------

def dsf_info(path):
    with open(path, "rb") as f:
        head = f.read(92)
    if head[:4] != b"DSD " or head[28:32] != b"fmt ":
        raise ValueError("not a DSF file")
    ch, rate, bits, samples, block = struct.unpack_from("<IIIQI", head, 52)
    return {"channels": ch, "rate": rate, "bits": bits, "samples": samples, "block": block}


def dsf_bytes(path, info, start_s, length_s):
    """The bytes of whole blocks that hold the asked time, shape (blocks, channels, block size)."""
    per_s = info["rate"] / 8 / info["block"]
    a = int(start_s * per_s)
    n = min(int(np.ceil(length_s * per_s)), info["samples"] // 8 // info["block"] - a)
    if n <= 0:
        raise ValueError("starts after the end of the recording")
    raw = np.memmap(path, np.uint8, "r", 92 + a * info["channels"] * info["block"], (n, info["channels"], info["block"]))
    return np.array(raw)


def write_dsf(path, raw, info):
    n, ch, block = raw.shape
    size = raw.size
    with open(path, "wb") as f:
        f.write(b"DSD " + struct.pack("<QQQ", 28, 92 + size, 0) + b"fmt "
                + struct.pack("<QIIIIIIQII", 52, 1, 0, {1: 1, 2: 2}.get(ch, 7), ch, info["rate"], info["bits"],
                              n * block * 8, block, 0) + b"data" + struct.pack("<Q", 12 + size))
        f.write(raw.tobytes())


def is_dsd(path):
    return path.lower().endswith(".dsf")


@contextlib.contextmanager
def pcm(path):
    """A FLAC or WAV file. Opened here and not by libsndfile, which says only "System error" when that fails."""
    import soundfile
    with open(path, "rb") as raw, soundfile.SoundFile(raw) as f:
        yield f


def sample_rate(path):
    if is_dsd(path):
        return dsf_info(path)["rate"]
    with pcm(path) as f:
        return f.samplerate


def chunks(path, seconds=60):
    """(samples x channels, rate) pieces of a recording, full scale 1.0 (DSD: 0 dB SACD = 1.0, read at 88.2 kHz)."""
    if not is_dsd(path):
        with pcm(path) as f:
            for x in f.blocks(seconds * f.samplerate, dtype="float64", always_2d=True):
                yield x, f.samplerate
        return
    info = dsf_info(path)
    total, at = info["samples"] / info["rate"], 0
    order = "little" if info["bits"] == 1 else "big"
    while at < total - 1:
        lead = 1 if at else 0  # the decoder starts from rest: decode a second more and drop it
        raw = dsf_bytes(path, info, at - lead, seconds + lead)
        y = [decode.decode_fast(np.unpackbits(raw[:, c].reshape(-1), bitorder=order), info["rate"], LOW)
             for c in range(info["channels"])]
        yield np.stack(y, 1)[lead * LOW:(lead + seconds) * LOW] / SACD_REF, LOW
        at += seconds


def levels(path):
    """The blocks plan.choose reads: one mean square (mean of the channels) per 0.1 s."""
    out = {"audio": [], "bass": [], "treble": [], "zero": []}
    sos = state = None
    for x, fs in chunks(path):
        if sos is None:
            sos = {"audio": signal.butter(4, min(20000, 0.45 * fs), fs=fs, output="sos"),
                   "bass": signal.butter(4, (20, 80), "bandpass", fs=fs, output="sos"),
                   "treble": signal.butter(6, (10000, min(20000, 0.45 * fs)), "bandpass", fs=fs, output="sos")}
            state = {k: np.zeros((len(s), 2, x.shape[1])) for k, s in sos.items()}
        size = round(plan.BLOCK_S * fs)
        n = len(x) // size
        out["zero"] += (~np.any(x[:n * size].reshape(n, -1), axis=1)).astype(float).tolist()
        for k, s in sos.items():
            y, state[k] = signal.sosfilt(s, x, axis=0, zi=state[k])
            out[k] += np.mean(y[:n * size].reshape(n, -1) ** 2, axis=1).tolist()
    return out


def cut(src, p, dst):
    """Write the passage to `dst` (.wav as 32-bit integers, .dsf as it is) and return its path."""
    if is_dsd(src):
        info = dsf_info(src)
        dst += ".dsf"
        write_dsf(dst, dsf_bytes(src, info, p["start_s"], p["length_s"]), info)
        return dst
    with pcm(src) as f:
        fs, total = f.samplerate, f.frames

        def part(start, seconds):
            f.seek(max(0, min(start, total)))
            x = f.read(round(seconds * fs), dtype="float64", always_2d=True)
            n = min(len(x) // 2, round(FADE_S * fs))  # no step at a cut in the middle of the music
            ramp = 0.5 - 0.5 * np.cos(np.pi * np.arange(n) / max(n, 1))
            x[:n] *= ramp[:, None]
            x[len(x) - n:] *= ramp[::-1, None]
            return x
        if p["measure"] == "black":
            # the gap between two songs, with a known length: black, the start, black, the end, black
            half = p["length_s"] / 3
            gap = np.zeros((round(p["length_s"] / 9 * fs), f.channels))
            x = np.concatenate([gap, part(0, half), gap, part(total - round(half * fs), half), gap])
        else:
            x = part(round(p["start_s"] * fs), p["length_s"])
        if p["measure"] == "fade":
            points = [plan.fade_gain_db(i / 9000) for i in range(9001)]
            last = points.index(None)
            at = np.arange(len(x)) * 9000 / len(x)
            x *= np.where(at < last, 10 ** (np.interp(at, np.arange(last), points[:last]) / 20), 0)[:, None]
    if len(x) < 5 * fs:
        raise ValueError("starts after the end of the recording, or less than 5 s are left")
    dst += ".wav"
    dsdio.write_wav(dst, x, fs, "i32")
    return dst


# --- measuring -----------------------------------------------------------------------------------------------

def to_ref_rate(x, fs):
    """PCM at any rate to FS, flat to 20 kHz, images below -160 dB."""
    if fs == FS:
        return x
    g = np.gcd(FS, fs)
    up, down = FS // g, fs // g
    numtaps, beta = signal.kaiserord(165, (fs - 40000) / (fs * up / 2) if fs < 88200 else 24000 / (fs * up / 2))
    h = signal.firwin(numtaps | 1, fs / 2 if fs < 88200 else 32000, fs=fs * up, window=("kaiser", beta))
    return signal.resample_poly(x, up, down, window=h)


def audible(y):
    """FS to LOW, flat to 19.5 kHz and nothing from 20 kHz on: above that the converter's own filter falls off,
    and bright music there would read as an error of the modulator."""
    r = FS // LOW
    n = fft.next_fast_len(len(y) // r + 4096, real=True)
    f = np.arange(n // 2 + 1) * (LOW / n)
    keep = 0.5 + 0.5 * np.cos(np.pi * np.clip((f - 19500) / 500, 0, 1))
    return fft.irfft(fft.rfft(y, n * r)[:n // 2 + 1] * keep, n)[:len(y) // r] / r


def align(y, ref):
    """(ref delayed and scaled to fit y best, gain, delay in s). The delay may be a fraction of a sample.

    The start and the stop of a DSD stream are clicks that the source does not have. They are not judged, so
    they must not pull the delay either: a few ns read as an error of -130 to -150 dBFS. Both ends are faded for the fit."""
    nfft = 2 ** int(np.ceil(np.log2(len(y) + 4096)))
    f = np.fft.rfftfreq(nfft, 1 / LOW)
    use = (f > 20) & (f < 18000)
    k = round(EDGE_S * LOW)
    fade = np.ones(len(y))
    fade[:k] = 0.5 - 0.5 * np.cos(np.pi * np.arange(k) / k)
    fade[-k:] = fade[:k][::-1]
    R, Y = np.fft.rfft(ref * fade, nfft), np.fft.rfft(y * fade, nfft)
    c = np.fft.irfft(Y * np.conj(R), nfft)
    lag = int(np.argmax(np.abs(c)))
    delay = (lag - nfft if lag > nfft // 2 else lag) / LOW
    for _ in range(3):  # the slope of the phase that is left, weighted by the power
        z = Y[use] * np.conj(R[use]) * np.exp(2j * np.pi * f[use] * delay)
        w = f[use]
        delay -= np.sum(w * z.imag) / (2 * np.pi * np.sum(w ** 2 * np.abs(z)))
    fit = np.fft.irfft(np.fft.rfft(ref, nfft) * np.exp(-2j * np.pi * f * delay), nfft)[:len(y)]
    gain = float(np.dot(y[k:-k], fit[k:-k]) / np.dot(fit[k:-k], fit[k:-k]))
    return gain * fit, gain, delay


def per_block(x, fs):
    n = round(MEASURE_S * fs)
    m = len(x) // n
    return np.mean(x[:m * n].reshape(m, n) ** 2, axis=1)


def band_blocks(y, bands, fs=FS):
    """Mean square of each band in each 50 ms block of `y`."""
    n = round(MEASURE_S * fs)
    m = len(y) // n
    w = analyse.window("bh7", n)
    f = np.fft.rfftfreq(n, 1 / fs)
    out = np.empty((len(bands), m))
    for a in range(0, m, 256):
        p = np.abs(np.fft.rfft(y[a * n:min(m, a + 256) * n].reshape(-1, n) * w, axis=1)) ** 2 * 2 / (n * np.sum(w ** 2))
        for i, (lo, hi) in enumerate(bands):
            out[i, a:a + len(p)] = p[:, (f >= lo) & (f < hi)].sum(axis=1)
    return out


def judge(source, zero, y, source_high=None):
    """Figures of one channel. `source` and `y` at FS, `zero`: 1 per 50 ms block that is digital black.
    `source_high`: the HIGH bands of the source, one mean square per 50 ms; NaN where its rate has no such band.

    Every level is at the input: divided by the gain the converter applied, and dBFS of the source."""
    ref, got = audible(source), audible(y)
    n = min(len(ref), len(got))
    if not np.any(source):
        raise ValueError("a channel of the passage has no sound")
    fit, gain, delay = align(got[:n], ref[:n])
    err = per_block(got[:n] - fit, LOW) / gain ** 2
    level = per_block(ref[:n], LOW)
    high = band_blocks(y, HIGH) / gain ** 2
    m = min(len(err), len(level), high.shape[1])
    edge = round(EDGE_S / MEASURE_S)
    inside = np.zeros(m, bool)
    inside[edge:m - edge] = True
    z = np.zeros(m, bool)
    z[:min(m, len(zero))] = zero[:m]
    settle = round(AFTER_BLACK_S / MEASURE_S)
    black = inside & np.array([z[max(0, i - settle):i + 2].all() for i in range(m)])
    sound = inside & ~z
    limit = np.quantile(level[sound], 0.1)
    out = {"gain_db": 20 * np.log10(abs(gain)), "delay_ns": delay * 1e9,
           "error_db": plan.db(err[inside].mean()), "error_worst_db": plan.db(err[inside].max()),
           "error_worst_at_s": round(float(np.argmax(np.where(inside, err, 0)) * MEASURE_S), 2),
           "quiet_level_db": plan.db(level[sound & (level <= limit)].mean())}
    for name, mask in (("quiet", sound & (level <= limit)), ("black", black)):
        if mask.sum() >= 10:
            out[f"{name}_audible_db"] = plan.db(err[mask].mean())
            out[f"{name}_20_50k_db"], out[f"{name}_50_100k_db"] = (plan.db(h[mask].mean()) for h in high[:, :m])
    if source_high is not None:
        quiet = np.flatnonzero(sound & (level <= limit))
        for name, h in zip(("20_50k", "50_100k"), source_high[:, quiet[quiet < source_high.shape[1]]]):
            if len(h) and not np.isnan(h).any():
                out[f"source_{name}_db"] = plan.db(h.mean())
    k = round(EDGE_S * LOW)
    out["peak_dbsacd"] = analyse.true_peak(got[k:n - k], LOW)["true_peak_dbfs"] - 20 * np.log10(SACD_REF)
    return out


def worst(channels):
    """The figures of a passage: for each the channel that reads highest."""
    return {k: max(c[k] for c in channels) for k in channels[0] if all(k in c for c in channels)}


def convert(cmd, src, dst, rate):
    r = subprocess.run([cmd[0], src, dst, "--rate", str(rate), *cmd[1:]], check=False, capture_output=True,
                       text=True)
    if r.returncode:
        raise RuntimeError(f"{os.path.basename(cmd[0])} ended with status {r.returncode}: {r.stderr.strip()[-300:]}")
    found = re.findall(r"limited (\d+) clipped (\d+) resets (\d+)", r.stderr)
    if not found:
        raise RuntimeError("the converter printed no counters")
    return {k: sum(int(m[i]) for m in found) for i, k in enumerate(plan.COUNTERS)}


def measure(p, music, base, new, rate, tmp):
    """Both builds on one passage. Never raises: what could not be measured is a result too."""
    out = {k: p[k] for k in ("id", "tests", "path", "start_s", "length_s") if k in p}
    src = os.path.join(music, p["path"])
    try:
        if is_dsd(src) and rate * 44100 <= dsf_info(src)["rate"]:
            return {**out, "skipped": f"a DSD source is not converted to DSD{rate}"}
        with tempfile.TemporaryDirectory(dir=tmp, prefix="passage-") as d:
            piece = cut(src, p, os.path.join(d, "in"))
            if is_dsd(piece):
                info = dsf_info(piece)
                source = [decode.decode_bits(dsdio.read_dsd(piece, c)[0], info["rate"], FS) / SACD_REF
                          for c in range(info["channels"])]
                high = [band_blocks(s, HIGH) for s in source]
                zero = np.zeros(0)
            else:
                x, fs = dsdio.read_wav(piece)
                source = [to_ref_rate(x[:, c], fs) for c in range(x.shape[1])]
                high = [band_blocks(x[:, c], HIGH, fs) for c in range(x.shape[1])]
                for h in high:
                    h[[lo >= fs / 2 for lo, _ in HIGH]] = np.nan
                size = round(MEASURE_S * fs)
                zero = ~np.any(x[:len(x) // size * size].reshape(len(x) // size, -1), axis=1)
            for name, cmd in (("base", base), ("new", new)):
                dsf = os.path.join(d, name + ".dsf")
                counters = convert(cmd, piece, dsf, rate)
                chans = []
                for c, s in enumerate(source):
                    bits, r = dsdio.read_dsd(dsf, c)
                    chans.append(judge(s, zero, decode.decode_bits(bits, r, FS), high[c]))
                os.remove(dsf)
                out[name] = {**worst(chans), **counters}
        return out
    except Exception as e:  # noqa: BLE001 - reported, and it makes the run fail
        return {k: v for k, v in out.items() if k not in ("base", "new")} | {"failed": f"{type(e).__name__}: {e}"}


# --- commands ------------------------------------------------------------------------------------------------

def outside(path, music):
    """Refuse to write into the music folder."""
    a, b = os.path.realpath(path), os.path.realpath(music)
    if os.path.commonpath([a, b]) == b:
        sys.exit("passages.py: the music folder is only read; choose an output outside it")


def sha1(path):
    h = hashlib.sha1()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def fetch_one(f, music, tries=5):
    """Download one file unless it is there already; a server that says "too many requests" is given time."""
    dst = os.path.join(music, f["file"])
    if os.path.exists(dst) and sha1(dst) == f["sha1"]:
        return
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    req = urllib.request.Request(f["url"], headers={"User-Agent": "passage-fetch/1.0"})
    for left in reversed(range(tries)):
        try:
            with urllib.request.urlopen(req, timeout=60) as r, open(dst + ".part", "wb") as w:
                shutil.copyfileobj(r, w)
            break
        except urllib.error.HTTPError as e:
            if e.code not in (429, 503) or not left:
                raise
            wait = e.headers.get("Retry-After", "")
            time.sleep(min(int(wait), 120) if wait.isdigit() else 30)
    if sha1(dst + ".part") != f["sha1"]:
        os.remove(dst + ".part")
        raise ValueError("the download is not the file the list names")
    os.replace(dst + ".part", dst)


def fetch_host(files, music):
    """The files of one server, one after the other. Returns how many are missing."""
    missing = 0
    for f in files:
        try:
            fetch_one(f, music)
            print("have", f["file"], flush=True)
        except (OSError, ValueError) as e:
            missing += 1
            print(f"MISSING {f['file']}: {e}", file=sys.stderr, flush=True)
    return missing


def cmd_fetch(a):
    with open(a.list) as f:
        files = json.load(f)["files"]
    hosts = {}
    for f in files:
        hosts.setdefault(urllib.parse.urlsplit(f["url"]).netloc, []).append(f)
    with ThreadPoolExecutor(len(hosts)) as ex:
        return 2 if sum(ex.map(fetch_host, hosts.values(), [a.music] * len(hosts))) else 0


def try_levels(path):
    try:
        return levels(path)
    except Exception as e:  # noqa: BLE001
        return f"{type(e).__name__}: {e}"


def right_rate(wish, path):
    """True without a "rate" in the wish, and for a file that cannot be read: try_levels then says why."""
    try:
        return "rate" not in wish or sample_rate(path) == wish["rate"]
    except Exception:  # noqa: BLE001
        return True


def cmd_choose(a):
    outside(a.out, a.music)
    with open(a.list) as f:
        wanted = json.load(f)["wanted"]
    every = sorted(os.path.relpath(os.path.join(d, n), a.music) for d, _, names in os.walk(a.music) for n in names)
    files = [p for p in every if p.lower().endswith((".flac", ".wav", ".dsf"))]
    match = {w["id"]: [p for p in files if plan.matches(p, w) and right_rate(w, os.path.join(a.music, p))]
             for w in wanted}
    needed = sorted({p for ps in match.values() for p in ps})
    with ProcessPoolExecutor(a.jobs) as ex:
        known = dict(zip(needed, ex.map(try_levels, [os.path.join(a.music, p) for p in needed])))
    chosen, status = [], 0
    for w in wanted:
        best = None
        for p in match[w["id"]]:
            try:
                if isinstance(known[p], str):
                    raise ValueError(known[p])
                if w["measure"] in plan.PCM_ONLY and is_dsd(p):
                    raise ValueError("DSD has no digital black")
                start, level = plan.choose_in(w["measure"], known[p], w["length_s"], w.get("part"))
            except ValueError as e:
                print(f"{w['id']}: {p}: {e}", file=sys.stderr)
                continue
            if best is None or plan.better(w["measure"], level, best[2]):
                best = (p, start, level)
        if best is None:
            print(f"{w['id']}: no usable recording; {plan.why_no_match(w, every)}"
                  + (f"; wanted: {w['rate']} Hz" if "rate" in w else ""), file=sys.stderr)
            status = 2
            continue
        p, start, level = best
        chosen.append({"id": w["id"], "tests": w["tests"], "album": os.path.basename(os.path.dirname(p)),
                       "song": os.path.splitext(os.path.basename(p))[0], "path": p, "measure": w["measure"],
                       "start_s": round(start, 1), "length_s": w["length_s"], "level_db": round(level, 1)})
        print(f"{w['id']}: from {start:.1f} s, {w['measure']} {level:.1f} dB")
    with open(a.out, "w") as f:
        json.dump({"passages": chosen}, f, indent=1, ensure_ascii=False)
        f.write("\n")
    return status


def cmd_run(a):
    outside(a.out, a.music)
    with open(a.list) as f:
        todo = plan.check_list(json.load(f))
    if a.only:
        ids = a.only.split(",")
        if missing := set(ids) - {p["id"] for p in todo}:
            sys.exit(f"passages.py: not in the list: {', '.join(sorted(missing))}")
        todo = [p for p in todo if p["id"] in ids]
    base, new = shlex.split(a.base), shlex.split(a.new)
    with ProcessPoolExecutor(a.jobs) as ex:
        jobs = [ex.submit(measure, p, a.music, base, new, a.rate, a.tmp) for p in todo]
        results = []
        for p, j in zip(todo, jobs):
            try:
                results.append(j.result())
            except Exception as e:  # noqa: BLE001 - a killed worker
                results.append({"id": p["id"], "failed": f"{type(e).__name__}: {e}"})
    os.makedirs(a.out, exist_ok=True)
    status, lines = plan.verdict(results)
    # the options are kept, not where the program was
    how = {n: [os.path.basename(c[0]), *c[1:]] for n, c in (("base", base), ("new", new))}
    with open(os.path.join(a.out, "results.json"), "w") as f:
        json.dump({"rate": a.rate, **how, "results": results}, f, indent=1, ensure_ascii=False)
    text = (f"DSD{a.rate}, present `{shlex.join(how['base'])}`, new `{shlex.join(how['new'])}`. "
            "Levels in dBFS at the input; in brackets new minus present, below zero is better.\n\n" + plan.table(results))
    with open(os.path.join(a.out, "results.md"), "w") as f:
        f.write(text)
    print(text)
    done = sum("base" in r for r in results)
    print("\n".join(lines) or f"{done} passages measured, {len(results) - done} left out, no new clipped states or resets")
    return status


def cmd_selftest(_):
    """Known errors must be read back: a delay, a gain, noise in the audible band, noise at 30 kHz, digital black."""
    rng = np.random.default_rng(1)
    bad = 0

    def check(what, got, want, tol):
        nonlocal bad
        ok = abs(got - want) <= tol
        bad += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {what}: {got:.2f}, expected {want:.2f} +- {tol}")
    for fs in (44100, 48000, 96000, 192000):
        t = np.arange(8 * fs) / fs
        x = sum(0.1 * np.sin(2 * np.pi * f0 * t + f0) for f0 in (55, 997, 7013, 17011)) * (0.6 + 0.4 * np.sin(2 * np.pi * 0.3 * t))
        tf = np.arange(8 * FS) / FS
        for shift, name in ((0.0, "no delay"), (3.3e-6, "3.3 us late")):
            u = tf - shift
            y = 0.25 * sum(0.1 * np.sin(2 * np.pi * f0 * u + f0) for f0 in (55, 997, 7013, 17011)) * (0.6 + 0.4 * np.sin(2 * np.pi * 0.3 * u))
            r = judge(to_ref_rate(x, fs), np.zeros(160, bool), y)
            check(f"{fs} Hz, {name}: delay in ns", r["delay_ns"], shift * 1e9, 0.5)
            check(f"{fs} Hz, {name}: gain", r["gain_db"], 20 * np.log10(0.25), 1e-4)
            print(f"     {fs} Hz, {name}: floor of the comparison {r['error_db']:.1f} dB")
            bad += r["error_db"] > -140
        clicks = y.copy()
        clicks[40:44] += 0.1
        clicks[-44:-40] -= 0.05
        late = judge(to_ref_rate(x, fs), np.zeros(160, bool), clicks)["delay_ns"] - r["delay_ns"]
        check(f"{fs} Hz, a click at each end: change of the delay in ns", late, 0, 0.01)
        noise = rng.standard_normal(len(tf))
        noise = signal.sosfiltfilt(signal.butter(8, 15000, fs=FS, output="sos"), noise)
        noise *= 1e-5 * np.sqrt(0.5) / np.std(noise)
        high = 1e-3 * np.sin(2 * np.pi * 30000 * tf)
        z = np.zeros(160, bool)
        z[100:140] = True
        x2, y2 = x.copy(), y.copy()
        x2[(t >= 5) & (t < 7)] = 0
        y2[(tf - shift >= 5) & (tf - shift < 7)] = 0
        r = judge(to_ref_rate(x2, fs), z, y2 + 0.25 * (noise + high))
        check(f"{fs} Hz: noise of -100 dB in digital black", r["black_audible_db"], -100, 0.5)
        check(f"{fs} Hz: 30 kHz tone of -60 dB in digital black", r["black_20_50k_db"], -60, 0.1)
        check(f"{fs} Hz: 30 kHz tone of -60 dB in quiet parts", r["quiet_20_50k_db"], -60, 0.1)
        if fs > 60000:
            x3 = x2 + 1e-3 * np.sin(2 * np.pi * 30000 * t)
            r = judge(to_ref_rate(x2, fs), z, y2, band_blocks(x3, HIGH, fs))
            check(f"{fs} Hz: 30 kHz tone of -60 dB in the source", r["source_20_50k_db"], -60, 0.1)
    # bright music through a filter like the converter's, flat to 20 kHz and not beyond: no error of the modulator
    x = 0.1 * rng.standard_normal(8 * 44100)
    numtaps, beta = signal.kaiserord(165, 2050 / (FS / 2))
    y = 0.25 * signal.resample_poly(x, 8, 1, window=signal.firwin(numtaps | 1, 21025, fs=FS, window=("kaiser", beta)))
    r = judge(to_ref_rate(x, 44100), np.zeros(160, bool), y)
    print(f"     white noise through a filter that ends at 20 kHz: floor of the comparison {r['error_worst_db']:.1f} dB")
    bad += r["error_worst_db"] > -140
    print("selftest:", "FAILED" if bad else "passed")
    return 1 if bad else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name, fn in (("fetch", cmd_fetch), ("choose", cmd_choose), ("run", cmd_run), ("selftest", cmd_selftest)):
        s = sub.add_parser(name)
        s.set_defaults(fn=fn)
        if name == "selftest":
            continue
        s.add_argument("list")
        s.add_argument("--music", required=True, help="folder of the recordings")
        s.add_argument("--jobs", type=int, default=3, help="passages or files at a time; about 2 GB each at DSD64")
        if name != "fetch":
            s.add_argument("--out", required=True)
        if name == "run":
            s.add_argument("--base", required=True, help="the present converter with its options, as one string")
            s.add_argument("--new", required=True, help="the changed converter with its options, as one string")
            s.add_argument("--rate", type=int, default=64, choices=(64, 128, 256))
            s.add_argument("--only", help="ids of the list, separated by commas")
            s.add_argument("--tmp", help="where the pieces are cut (default: the system's temporary folder)")
    a = ap.parse_args()
    sys.exit(a.fn(a))


if __name__ == "__main__":
    main()
