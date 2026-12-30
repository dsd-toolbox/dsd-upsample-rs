# SPDX-License-Identifier: MIT OR Apache-2.0
"""Precision checks for the measurement set: is a result limited by the source or the decoder?

Two checks, JSON out. Levels are dBFS (full-scale sine = 0 dBFS); a floor is the rms of the
error, and the 20 Hz to 20 kHz figure assumes the error is white over the output band
(rms - 10 log10(fs/2 / 20 kHz)), which holds for rounding error and is checked, not assumed,
by the ``flat`` field (the error power in the lower and upper half of the band, in dB apart).

  source   Rounds a coherent sine (``signals.py``, float64, -6.02 dBFS) to each file format
           (i16, i24, i32, f32, f64) and reports the error against the float64 signal; checks
           that an f64 WAV round-trips bit for bit. A format whose in-band floor is above
           ``--target`` (default -235 dBFS, the DSD512 prediction of
           docs/research/dsd512-dsd1024-spike.md at tag v0.3.0) limits the measurement: use f64 sources.
  decoder  Decodes a seeded pseudo-random bit stream at ``--rate`` with ``decode.py``
           (float64) and compares it with the same filter summed in 80-bit extended
           precision (``numpy.longdouble``, 64-bit mantissa where the platform has it), over
           ``--outputs`` output samples; reports the arithmetic floor of the decoder, and the
           floor that rounding the decoded output to 24-bit integer or f32 would add. The
           in-band floor of the decoder is the larger of the arithmetic figure and the
           chosen output format's figure.

    python tools/measure/precision.py source
    python tools/measure/precision.py decoder --rate 22579200 --outputs 2048
"""
import argparse
import json
import os
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import decode  # noqa: E402
import dsdio  # noqa: E402
import signals  # noqa: E402

BAND = 20000.0
FORMATS = ["i16", "i24", "i32", "f32", "f64"]


def db(x):
    return float(20 * np.log10(max(x, 1e-300)))


def rounded(x, fmt):
    """What a file of this format keeps of x (no clipping, no dither)."""
    if fmt == "f64":
        return x.copy()
    if fmt == "f32":
        return x.astype(np.float32).astype(np.float64)
    scale = float(1 << (int(fmt[1:]) - 1))
    return np.round(x * scale) / scale


def error_floor(err, fs):
    """rms in dBFS of err, the white-noise 20 Hz-20 kHz equivalent, and a flatness check."""
    rms = float(np.sqrt(np.mean(err ** 2)))
    n = len(err) // 2 * 2
    p = np.abs(np.fft.rfft(err[:n] * np.hanning(n))) ** 2
    f = np.fft.rfftfreq(n, 1 / fs)
    lo = p[(f > 100) & (f < fs / 4)].mean() if n else 0.0
    hi = p[(f >= fs / 4) & (f < fs / 2)].mean() if n else 0.0
    flat = float(10 * np.log10(max(lo, 1e-300) / max(hi, 1e-300)))
    return {"rms_dbfs": db(rms), "inband_dbfs": db(rms) - 10 * np.log10(fs / 2 / BAND),
            "flat_db": round(flat, 2)}


def check_source(fs=352800, target=-235.0):
    x = signals.make("sine", fs, -6.02, 1000.0, 2.0)[int(signals.SILENCE * fs):]
    out = {"fs": fs, "target_inband_dbfs": target, "formats": {}}
    for fmt in FORMATS:
        r = rounded(x, fmt)
        e = r - x
        if not np.any(e):
            out["formats"][fmt] = {"rms_dbfs": None, "inband_dbfs": None, "exact": True,
                                   "limits_target": False}
            continue
        d = error_floor(e, fs)
        d["exact"] = False
        d["limits_target"] = bool(d["inband_dbfs"] > target)
        out["formats"][fmt] = d
    with tempfile.TemporaryDirectory() as td:
        p = os.path.join(td, "s.wav")
        dsdio.write_wav(p, x, fs, "f64")
        y, rate = dsdio.read_wav(p)
        out["f64_wav_roundtrip_exact"] = bool(rate == fs and np.array_equal(y[:, 0], x))
    return out


def reference_decode(bits, rate, out_fs, n_out):
    """The decode.py filter, summed in longdouble, for the first n_out output samples
    (after the group delay, as decode_bits returns them)."""
    h, r = decode.design(rate, out_fs)
    taps = len(h)
    hist = -(-(taps - 1) // r) * r
    d = (taps - 1) // 2 // r
    hl = h.astype(np.longdouble)
    xl = np.concatenate([np.zeros(hist), bits.astype(np.float64) * 2 - 1]).astype(np.longdouble)
    y = np.empty(n_out, np.longdouble)
    for m in range(n_out):
        top = (hist // r + d + m) * r  # padded index of the newest tap
        y[m] = np.dot(hl, xl[top - taps + 1:top + 1][::-1])
    return y


def check_decoder(rate=22579200, out_fs=352800, n_out=2048, seed=1):
    h, r = decode.design(rate, out_fs)
    need = (n_out + (len(h) - 1) // 2 // r + len(h) // r + 2) * r
    bits = (np.random.default_rng(seed).random(need) < 0.5).astype(np.uint8)
    y = decode.decode_bits(bits, rate, out_fs)[:n_out]
    ref = reference_decode(bits, rate, out_fs, n_out)
    sl = slice(len(h) // r + 2, n_out)  # skip the start, where the history is not full
    err = (y.astype(np.longdouble) - ref)[sl].astype(np.float64)
    out = {"rate": rate, "out_fs": out_fs, "taps": len(h), "outputs": int(n_out),
           "longdouble_mantissa_bits": int(np.finfo(np.longdouble).nmant + 1),
           "arithmetic": error_floor(err, out_fs), "max_abs_error": float(np.max(np.abs(err)))}
    yd = y[sl]
    out["output_rounding"] = {fmt: error_floor(rounded(yd, fmt) - yd, out_fs)
                              for fmt in ("i24", "f32")}
    out["output_rounding"]["i24"]["note"] = "24-bit integer grid; f32 is relative to the sample"
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("check", choices=["source", "decoder"])
    ap.add_argument("--rate", type=int, default=22579200, help="DSD rate (decoder)")
    ap.add_argument("--fs", type=int, default=352800, help="PCM rate")
    ap.add_argument("--outputs", type=int, default=2048)
    ap.add_argument("--target", type=float, default=-235.0)
    a = ap.parse_args()
    res = (check_source(a.fs, a.target) if a.check == "source"
           else check_decoder(a.rate, a.fs, a.outputs))
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
