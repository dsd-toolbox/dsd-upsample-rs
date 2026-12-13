#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Generate the filter-preset tables: crates/dsd-upsample/src/preset_tables.rs.

Needs numpy only (no scipy, no deltasigma): the three non-default filter presets are designed
here, so `tools/gen_tables.py` and the default tables stay as they are.

    python tools/gen_filters.py            # rewrite preset_tables.rs, print the design figures
    python tools/gen_filters.py --check    # fail if the committed file differs
    python tools/gen_filters.py --report   # print the measured figures as a Markdown table

Presets (the default, linear phase, is the table set of gen_tables.py):

  minimum    the default's magnitude response (same band edges, 140 dB), minimum phase: no
             pre-ringing, the group delay rises towards the band edge.
  apodizing  linear phase, pass band 0 to 0.4 x the source rate and stop from its Nyquist
             frequency (17.64 kHz to 22.05 kHz at 44.1 kHz): it removes the source's own
             steep filter ringing, at the price of a drooping top octave.
  long       linear phase, a transition band about 8 times narrower (21.8 kHz to
             22.05 kHz at 44.1 kHz): about eight times the taps and a steeper edge.

Where a preset acts: for PCM input, the first x2 stage (the 44.1 kHz family's own
reconstruction filter); for DSD input, the decimator to 352.8 kHz. The half-band stages above
stay the default's (they sit far above the audio band). Frequencies are fractions of the
stage's own rates, so one design serves 44.1, 88.2 and 176.4 kHz input.

Design: Kaiser-window method (J. F. Kaiser 1974; Oppenheim & Schafer) for the linear-phase
filters. Minimum phase by the homomorphic (cepstral) method (Oppenheim & Schafer, "Discrete-Time
Signal Processing", cepstrum chapter), written here from the textbook: a linear-phase prototype
designed for twice the attenuation has the squared magnitude of the wanted filter; folding its
cepstrum gives the minimum-phase filter with the wanted magnitude. No code or table from a GPL
or LGPL project is used.

Coefficients are stored as IEEE-754 f64 bit patterns. The generator checks every design
against the limits below on a dense FFT before it writes anything.
"""
import argparse
import os
import struct
import sys

import numpy as np

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_RS = os.path.join(ROOT, "crates", "dsd-upsample", "src", "preset_tables.rs")

BASE = 44100
PCM_RATE = 8 * BASE
ATTEN_DB = 140.0
# Minimum phase: the linear-phase prototype is designed for this attenuation (twice the
# wanted, plus 20 dB for the loss when the long tail of the cepstral result is cut).
PROTO_DB = 2 * ATTEN_DB + 20.0

PRESETS = ("minimum", "apodizing", "long")

# Steep x2 stage: band edges as fractions of the stage's INPUT rate fs_in (output 2 fs_in).
STEEP_EDGES = {
    "linear": (20000.0 / 44100.0, 0.5),  # the default (gen_tables.py), for the report only
    "minimum": (20000.0 / 44100.0, 0.5),
    "apodizing": (0.4, 0.5),
    "long": (21800.0 / 44100.0, 0.5),
}
# Decimator: band edges in Hz.
DECIM_EDGES = {
    "minimum": (30000.0, 70000.0),
    "apodizing": (20000.0, 70000.0),
    "long": (30000.0, 40000.0),
}
# Acceptance limits, dB: stop band (worst), pass band ripple (peak, either way).
MAX_STOP_DB = -135.0
MAX_RIPPLE_DB = 0.002


def kaiser_beta(a):
    if a > 50:
        return 0.1102 * (a - 8.7)
    if a >= 21:
        return 0.5842 * (a - 21) ** 0.4 + 0.07886 * (a - 21)
    return 0.0


def kaiser_min_len(a, dw):
    return int(np.ceil((a - 8.0) / (2.285 * dw))) + 1


def bits(x):
    return struct.unpack("<Q", struct.pack("<d", float(x)))[0]


def windowed_lowpass(n_taps, fc_norm, beta):
    """Odd-length linear-phase lowpass, unity DC gain; fc_norm = cutoff / sample rate."""
    c = (n_taps - 1) // 2
    n = np.arange(n_taps) - c
    h = 2.0 * fc_norm * np.sinc(2.0 * fc_norm * n) * np.kaiser(n_taps, beta)
    return h / h.sum()


def min_phase(h):
    """Minimum-phase filter whose magnitude is the square root of |H| of the odd-length
    linear-phase `h`; length (len(h) + 1) // 2 (homomorphic method)."""
    n_fft = 1 << int(np.ceil(np.log2(len(h) * 16)))
    mag = np.abs(np.fft.fft(h, n_fft))
    mag = mag + 1e-7 * mag[mag > 0].min()
    cep = np.fft.ifft(0.5 * np.log(mag)).real
    n_half = (len(h) + 1) // 2
    win = np.zeros(n_fft)
    win[0] = 1.0
    win[1:n_half] = 2.0
    hm = np.fft.ifft(np.exp(np.fft.fft(cep * win))).real
    return hm[:n_half]


def check_response(name, h, rate, fp, fs, gain):
    """Verify pass band flatness (0 to fp) and stop band depth (fs up); frequencies are in
    the units of `rate`. Returns (ripple_db, stop_db)."""
    n_fft = max(1 << int(np.ceil(np.log2(len(h) * 16))), 1 << 20)
    mag = np.abs(np.fft.rfft(h / gain, n_fft))
    f = np.arange(len(mag)) * rate / n_fft
    ripple = float(np.max(np.abs(20 * np.log10(mag[f <= fp]))))
    stop = float(20 * np.log10(mag[f >= fs].max()))
    if ripple > MAX_RIPPLE_DB or stop > MAX_STOP_DB:
        raise SystemExit(f"{name}: ripple {ripple:.5f} dB, stop {stop:.1f} dB: outside limits")
    return ripple, stop


def polyphase2(h):
    """Two phases of a x2 filter (gain 2), zeros trimmed, each normalised to unity DC."""
    phases = []
    for p in (0, 1):
        t = np.array(h[p::2], dtype=np.float64)
        t[np.abs(t) < 1e-300] = 0.0
        nz = np.nonzero(t)[0]
        first, last = int(nz[0]), int(nz[-1])
        t = t[first:last + 1]
        t = t / t.sum()
        phases.append((first, t))
    return phases


def dc_delay(h):
    """Group delay at DC of a causal filter, in samples."""
    n = np.arange(len(h))
    return float((n * h).sum() / h.sum())


def design_steep(preset):
    """x2 stage, one design for every input rate (edges are fractions of fs_in)."""
    pf, sf = STEEP_EDGES[preset]
    # at the output rate (2 fs_in) the edges are pf/2 and sf/2
    fp, fs = pf / 2.0, sf / 2.0
    dw = 2 * np.pi * (fs - fp)
    if preset == "minimum":
        # prototype for twice the attenuation: its magnitude is the square of the wanted one
        c = (kaiser_min_len(PROTO_DB, dw) + 1) // 2
        h = windowed_lowpass(2 * c + 1, (fp + fs) / 2, kaiser_beta(PROTO_DB))
        h = min_phase(h)
        delay = int(round(dc_delay(h)))
    else:
        c = (kaiser_min_len(ATTEN_DB, dw) + 1) // 2
        h = windowed_lowpass(2 * c + 1, (fp + fs) / 2, kaiser_beta(ATTEN_DB))
        delay = c
    h = 2.0 * h / h.sum()
    ripple, stop = check_response(f"STEEP_{preset}", h, 1.0, fp, fs, 2.0)
    return dict(preset=preset, delay=delay, phases=polyphase2(h), taps=len(h),
                ripple=ripple, stop=stop, fp=pf, fs=sf, h=h)


def design_decimator(preset, k):
    """DSD(64 k) to 352.8 kHz. Taps are in the order the library reads them (oldest input
    first); `center` (a multiple of 8) aligns output m with input m * ratio."""
    fs_in = 64 * BASE * k
    ratio = fs_in // PCM_RATE
    fp, fs = DECIM_EDGES[preset]
    dw = 2 * np.pi * (fs - fp) / fs_in
    if preset == "minimum":
        c = (kaiser_min_len(PROTO_DB, dw) + 1) // 2
        hc = min_phase(windowed_lowpass(2 * c + 1, (fp + fs) / 2 / fs_in, kaiser_beta(PROTO_DB)))
        hc = hc / hc.sum()
        # Zeros in front so that round(DC delay) = 7 (mod 8), zeros behind up to a multiple
        # of 8. The reader's window of `total` samples then ends round(delay) samples after
        # the output instant, which makes `center` a multiple of 8.
        d = dc_delay(hc)
        pad = (7 - int(round(d))) % 8
        hc = np.concatenate([np.zeros(pad), hc])
        d += pad
        total = int(np.ceil(len(hc) / 8.0)) * 8
        hc = np.concatenate([hc, np.zeros(total - len(hc))])
        taps = hc[::-1].copy()
        center = total - 1 - int(round(d))
        assert center % 8 == 0
        h_check = hc
    else:
        c = int(np.ceil((kaiser_min_len(ATTEN_DB, dw) - 1) / 2 / 8.0)) * 8
        h = windowed_lowpass(2 * c + 1, (fp + fs) / 2 / fs_in, kaiser_beta(ATTEN_DB))
        padded = int(np.ceil(len(h) / 8.0)) * 8
        taps = np.concatenate([h, np.zeros(padded - len(h))])
        center = c
        h_check = h
    ripple, stop = check_response(f"DECIM_{preset}_DSD{64 * k}", h_check, fs_in, fp, fs, 1.0)
    return dict(preset=preset, k=k, in_rate=fs_in, ratio=ratio, center=center, taps=taps,
                ripple=ripple, stop=stop, fp=fp, fs=fs)


def fmt_u64s(vals, indent):
    items = [f"0x{bits(v):016x}" for v in vals]
    return "\n".join(indent + ", ".join(items[i:i + 4]) + "," for i in range(0, len(items), 4))


def const(preset):
    return {"minimum": "MIN", "apodizing": "APO", "long": "LONG"}[preset]


def emit(steeps, decims):
    o = []
    o.append("// SPDX-License-Identifier: MIT OR Apache-2.0")
    o.append("// @generated by tools/gen_filters.py. Do not edit by hand; rerun the script.")
    o.append("//! Filter-preset coefficients (minimum phase, apodizing, long) as IEEE-754 f64 bit")
    o.append("//! patterns. Design methods are listed in PROVENANCE.md.")
    o.append("")
    o.append("#![allow(clippy::unreadable_literal)]")
    o.append("")
    o.append("use crate::filters::{DecimTable, InterpTable, PhaseTable};")
    o.append("")
    for s in steeps:
        c = const(s["preset"])
        o.append(f"// x2 steep stage, preset {s['preset']}: pass to {s['fp']:.4f} x the input rate, "
                 f"stop from {s['fs']:.4f}; {s['taps']} taps, delay {s['delay']} output samples.")
        for p, (off, taps) in enumerate(s["phases"]):
            o.append(f"static STEEP_{c}_PH{p}: [u64; {len(taps)}] = [")
            o.append(fmt_u64s(taps, "    "))
            o.append("];")
            o.append("")
        for fs_in in (44100, 88200, 176400):
            o.append(f"/// x2 steep stage to {2 * fs_in} Hz, preset {s['preset']}.")
            o.append(f"pub(crate) static STEEP_{c}_{fs_in}: InterpTable = InterpTable {{")
            o.append(f"    out_rate: {2 * fs_in},")
            o.append(f"    delay: {s['delay']},")
            o.append("    phases: [")
            for p, (off, taps) in enumerate(s["phases"]):
                o.append(f"        PhaseTable {{ offset: {off}, taps: &STEEP_{c}_PH{p} }},")
            o.append("    ],")
            o.append("};")
            o.append("")
    for d in decims:
        c = const(d["preset"])
        o.append(f"/// DSD{d['k'] * 64} to 352.8 kHz, preset {d['preset']}: {len(d['taps'])} taps "
                 f"(centre {d['center']}), pass {d['fp']:.0f} Hz, stop {d['fs']:.0f} Hz.")
        o.append(f"pub(crate) static DECIM_{c}_DSD{d['k'] * 64}: DecimTable = DecimTable {{")
        o.append(f"    in_rate: {d['in_rate']},")
        o.append(f"    ratio: {d['ratio']},")
        o.append(f"    center: {d['center']},")
        o.append("    taps: &[")
        o.append(fmt_u64s(d["taps"], "        "))
        o.append("    ],")
        o.append("};")
        o.append("")
    return "\n".join(o)


def report(steeps, decims):
    print("| Table | Taps | Pass band edge | Stop band edge | Pass ripple (dB) | Stop band (dB) |")
    print("|---|---|---|---|---|---|")
    for s in steeps:
        print(f"| steep x2, {s['preset']} | {s['taps']} | {s['fp']:.4f} x input rate | "
              f"{s['fs']:.4f} x input rate | {s['ripple']:.5f} | {s['stop']:.1f} |")
    for d in decims:
        print(f"| DSD{d['k'] * 64} decimator, {d['preset']} | {len(d['taps'])} | {d['fp']:.0f} Hz | "
              f"{d['fs']:.0f} Hz | {d['ripple']:.5f} | {d['stop']:.1f} |")


def stage_figures(s):
    """Figures of a x2 stage at 44.1 kHz input (88.2 kHz output): -3 dB and -6 dB points (kHz),
    group delay at 1 and 20 kHz (microseconds, absolute: the stage's whole delay, which
    the library removes at the output; the minimum-phase stage shows its dispersion),
    and the step response: undershoot before the rise and overshoot after it."""
    h = s["h"] / 2.0
    rate = 88200.0
    n_fft = 1 << 21
    H = np.fft.rfft(h, n_fft)
    f = np.arange(len(H)) * rate / n_fft
    db = 20 * np.log10(np.abs(H))
    pts = {}
    for level in (-3.0, -6.0):
        pts[level] = float(f[np.argmax(db < level)] / 1000.0)
    nh = np.arange(len(h))
    gd = np.real(np.fft.rfft(nh * h, n_fft) / H)  # samples
    def at(hz):
        return float(gd[int(round(hz * n_fft / rate))] / rate * 1e6)
    gd1, gd20 = at(1000.0), at(20000.0)
    step = np.cumsum(h) / h.sum()
    rise = int(np.argmax(step >= 0.5))
    under = float(-step[:rise].min()) * 100.0
    over = float(step.max() - 1.0) * 100.0
    return dict(f3=pts[-3.0], f6=pts[-6.0], gd1=gd1, gd20=gd20, under=under, over=over)


def report_stages():
    print("| Filter (x2 stage, 44.1 kHz input) | Taps | -3 dB (kHz) | -6 dB (kHz) | Delay at 1 kHz (us) | "
          "Delay at 20 kHz (us) | Step: before the rise (%) | Step: overshoot (%) |")
    print("|---|---|---|---|---|---|---|---|")
    for p in ("linear",) + PRESETS:
        s = design_steep(p)
        g = stage_figures(s)
        print(f"| {p} | {s['taps']} | {g['f3']:.2f} | {g['f6']:.2f} | {g['gd1']:.1f} | {g['gd20']:.1f} | "
              f"{g['under']:.3f} | {g['over']:.3f} |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--report", action="store_true")
    args = ap.parse_args()
    steeps = [design_steep(p) for p in PRESETS]
    decims = [design_decimator(p, k) for p in PRESETS for k in (1, 2, 4)]
    if args.report:
        report(steeps, decims)
        print()
        report_stages()
        return
    for s in steeps:
        print(f"steep {s['preset']}: {s['taps']} taps, delay {s['delay']}, ripple {s['ripple']:.5f} dB, "
              f"stop {s['stop']:.1f} dB", file=sys.stderr)
    for d in decims:
        print(f"decim {d['preset']} DSD{64 * d['k']}: {len(d['taps'])} taps, centre {d['center']}, "
              f"ripple {d['ripple']:.5f} dB, stop {d['stop']:.1f} dB", file=sys.stderr)
    rs = emit(steeps, decims)
    if args.check:
        ok = open(OUT_RS).read() == rs
        print("preset tables up to date" if ok else "preset tables differ", file=sys.stderr)
        sys.exit(0 if ok else 1)
    with open(OUT_RS, "w") as fh:
        fh.write(rs)


if __name__ == "__main__":
    main()
