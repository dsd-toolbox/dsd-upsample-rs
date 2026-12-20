[dsd-upsample-rs](../../README.md) › [Documentation](../README.md) › Research › Trellis modulator

# Research note: a trellis modulator on the acceptance gate's measures

Status: **research note, no release change** (issue #380). The prototype is a scratch crate
that is not in the workspace and not published. Written 2026-12-20.

## Contents

- [Summary](#summary)
- [What was built](#what-was-built)
- [Results](#results)
- [Why it does not pay](#why-it-does-not-pay)
- [Recommendation](#recommendation)
- [Limits of this study](#limits-of-this-study)
- [Reproducing](#reproducing)

## Summary

[Design](../design.md) lists a trellis modulator under "Not supported yet". A small
look-ahead trellis (M-algorithm, K surviving paths, decision delay D samples) was built
beside the shipped loop and run on the measures of the [acceptance
gate](../modulator-design.md#acceptance-gate), modulator alone, at DSD64, DSD128 and DSD256
with the default order 6.

- **Quality: worse, not better.** At the best setting (K = 8, D = 16) the 1 kHz SINAD is
  8.5 to 8.7 dB lower at DSD64, 5.8 to 6.2 dB lower at DSD128 and 7.3 to 7.9 dB lower at
  DSD256 than the shipped loop, and the ultrasonic noise is up to 14 dB higher (one cell,
  DSD64 22-96 kHz, is 2 dB lower). The two-tone IMD is
  equal within the spread of the measure (-119 against -113 dB at DSD64, -156 against
  -150 dB at DSD128, -197 against -186 dB at DSD256 for the K = 8 trellis).
- **Stability: better.** With K ≥ 4 and D ≥ 8 the trellis clips no state on the 16 hold
  signals at DSD64 and DSD128, where the shipped loop clips on the random-step holds at
  the input limit; at DSD256 only K = 8, D = 16 is clean. Depth 2 (K = 2, D = 4) does not
  hold the loop at all.
- **Speed: 9 to 14 times the cost of the shipped loop** at K = 4, D = 8 and 20 to 33 times
  at K = 8, D = 16 (see [Speed](#speed)).
- **Recommendation: no registry entry** (see [Recommendation](#recommendation)).

## What was built

`tools/trellis-proto` (Rust, its own workspace root, `publish = false`) runs the same CRFB
recurrence as `modulator.rs` in the same operation order. Per sample every survivor path is
extended with both bits; the cost of a path is the sum, over time, of the squared scaled
states (decay 1, that is, no decay); the K cheapest extensions survive; the bit D samples
back of the cheapest path is output and survivors that disagree with it are dropped. Cost
per sample is therefore 2K state updates plus the selection. The design is the shipped
audio-band table of the order (`tools/modulator/sim.py`), so the `plain` mode of the
prototype reproduces the gate's figures: SINAD 118.3 / 121.2 dB (DSD64), 157.1 / 159.6 dB
(DSD128), 195.8 / 198.6 dB (DSD256) against 118.2 / 121.1, 157.1 / 159.9 and 195.8 / 198.6
in the [gate table](../modulator-design.md#acceptance-gate).

The cost is a plain state-energy cost. A cost shaped to the noise transfer function (the
weighting of Kato 2002 and Harpe et al. 2003, see the
[DSD512 and DSD1024 spike](dsd512-dsd1024-spike.md), sources 8 and 9) was not tried; see
[limits](#limits-of-this-study).

`tools/modulator/trellis.py` is the driver. Configuration names: `plain`, and `k<K>d<D>`.

Source types (two, as the issue asks):

1. a 1 kHz tone, at -3 and 0 dB SACD for SINAD, and at -60 dB SACD for noise;
2. a 19 + 20 kHz two-tone at 0 dB SACD peak (CCIF intermodulation).

Stability: the 16 hold signals of `tools/modulator/hold.py` at levels 0.51 (the default input
limit) and 0.55, 1 s each, with the input limit switched off in the modulator so that the
level reaches it.

## Results

All figures are the modulator alone, order 6, 64-bit float input (see
[method](../modulator-design.md#method)).

### Tone: SINAD and noise

| Output | Config | SINAD at -3 / 0 dB SACD (dB) | Noise 22-96 kHz (dBFS) | Noise 100-192 kHz (dBFS) | Noise in band, tone at -60 dB (dBFS) |
|---|---|--:|--:|--:|--:|
| DSD64 | plain (shipped) | 118.3 / 121.2 | -28.9 | -24.9 | -126.9 |
| DSD64 | K=2, D=4 | 27.2 / 25.3 (unstable) | -3.9 | -5.8 | -76.4 |
| DSD64 | K=4, D=8 | 108.7 / 111.7 | -33.4 | -24.3 | -129.9 |
| DSD64 | K=8, D=16 | 109.6 / 112.7 | -31.1 | -20.2 | -128.3 |
| DSD128 | plain (shipped) | 157.1 / 159.6 | -58.0 | -31.6 | -168.5 |
| DSD128 | K=2, D=4 | 27.2 / 30.7 (unstable) | -22.4 | -16.4 | -39.6 |
| DSD128 | K=4, D=8 | 150.5 / 153.6 | -51.4 | -29.8 | -165.7 |
| DSD128 | K=8, D=16 | 150.9 / 153.8 | -47.6 | -28.2 | -163.4 |
| DSD256 | plain (shipped) | 195.8 / 198.6 | -96.9 | -57.0 | -203.9 |
| DSD256 | K=2, D=4 | 120.5 / 122.4 (clips) | -54.6 | -15.7 | -129.7 |
| DSD256 | K=4, D=8 | 132.7 / 133.5 (clips) | -60.4 | -15.1 | -143.4 |
| DSD256 | K=8, D=16 | 188.5 / 190.7 | -89.0 | -43.3 | -199.1 |

### Two tones (19 + 20 kHz, 0 dB SACD peak): CCIF

| Output | Config | IMD (dB) | IMD plus noise (dB) | Clipped states / resets |
|---|---|--:|--:|---|
| DSD64 | plain (shipped) | -113.2 | -117.8 | 0 / 0 |
| DSD64 | K=4, D=8 | -114.8 | -108.4 | 0 / 0 |
| DSD64 | K=8, D=16 | -118.7 | -109.5 | 0 / 0 |
| DSD128 | plain (shipped) | -150.2 | -156.7 | 0 / 0 |
| DSD128 | K=4, D=8 | -157.8 | -150.6 | 0 / 0 |
| DSD128 | K=8, D=16 | -155.7 | -150.7 | 0 / 0 |
| DSD256 | plain (shipped) | -186.3 | -195.4 | 0 / 0 |
| DSD256 | K=4, D=8 | -136.1 | -132.5 | 6,881,999 / 0 |
| DSD256 | K=8, D=16 | -197.1 | -188.0 | 0 / 0 |

K = 2, D = 4 is unstable at DSD64 and DSD128 on this measure (1.2 million clipped states,
392 and 4,115 resets); its rows are left out.

### Stability: 16 holds, 1 s each, input limit off

Cell: clipped states / resets, summed over the 16 signals (signals that clip in brackets).

| Output | Config | Level 0.51 | Level 0.55 |
|---|---|---|---|
| DSD64 | plain (shipped) | 28,333 / 407 (sq176k, rand4) | 97,844 / 1,395 (sq176k, rand4, rand16) |
| DSD64 | K=2, D=4 | 9,493,059 / 23,448 (all 16) | 8,839,183 / 24,961 (all 16) |
| DSD64 | K=4, D=8 | 0 / 0 | 0 / 0 |
| DSD64 | K=8, D=16 | 0 / 0 | 0 / 0 |
| DSD128 | plain (shipped) | 33,415 / 469 (rand4) | 142,294 / 1,909 (rand4) |
| DSD128 | K=2, D=4 | 10,437,355 / 52,712 (all 16) | 9,345,397 / 56,222 (all 16) |
| DSD128 | K=4, D=8 | 0 / 0 | 0 / 0 |
| DSD128 | K=8, D=16 | 0 / 0 | 0 / 0 |
| DSD256 | plain (shipped) | 72 / 1 (rand4) | 8,405 / 48 (rand4) |
| DSD256 | K=2, D=4 | 119,302,821 / 0 (all 16) | 120,159,986 / 0 (all 16) |
| DSD256 | K=4, D=8 | 84,814,940 / 0 (16) | 72,168,797 / 0 (13) |
| DSD256 | K=8, D=16 | 0 / 0 | 0 / 0 |

The "plain" rows clip with the input limit off. The shipped chain keeps the limit at 0.51
and the gate shows no clipped state there; these rows show only where the loop's margin
is thin, not a defect of the release. The `rand4` signal is random ±level steps held for 4 samples
at DSD64 (4 times rate/64 at the others), which is harsher than any input the chain accepts.

### Speed

Nanoseconds per output bit, best of 3, DC input at 0.3, order 6, modulator alone, one run
on a shared CI machine (the plain figure moved from 16.6 to 27.2 ns between rates, so the
ratios carry about ±30 %; an earlier run gave 17.6 ns plain and 244.7 ns for K=4, D=8):

| Output | plain | K=2, D=4 | K=4, D=8 | K=8, D=16 |
|---|--:|--:|--:|--:|
| DSD64 | 27.2 | 117.8 | 252.0 | 541.2 |
| DSD128 | 16.6 | 105.2 | 228.3 | 495.9 |
| DSD256 | 19.2 | 116.0 | 238.1 | 625.3 |

Against plain that is 4 to 6 times for K=2, 9 to 14 times for K=4 and 20 to 33 times for K=8.
The cost per bit does not depend on the rate; the bits per second do. At DSD256 the K=8
trellis costs 625 ns x 11.3 M bits/s, about 7 core-seconds per second of audio, so it could
not run in real time on one core.

## Why it does not pay

- The cost function is the state energy. It buys stability (bounded states) but it does
  not minimise the in-band noise, which is what the shipped tables are designed for
  ([what sets the in-band noise](../modulator-design.md#what-sets-the-in-band-noise)): the
  trellis picks bits that keep the states small, not bits that keep the audio-band error
  small, and SINAD falls 6 to 9 dB.
- Stability is already won at the table level: the gate refuses any combination that clips
  or resets, and the shipped orders pass it with margin at the default input limit. The
  trellis' stability gain would matter only for a higher order or a higher limit, which the
  gate does not need today, and which would again cost the in-band noise.
- The cost grows with K and D. The setting that is stable at every rate (K = 8, D = 16) costs
  20 to 33 times the shipped loop per bit: about 7 core-seconds per second of audio at
  DSD256, so it could not run in real time on one core.
- A noise-shaped cost is the published route to a SINAD gain; it is the one change that
  could alter this result, and it is outside what this note measured.

## Recommendation

**No registry entry for a trellis modulator now.** On the gate's measures a K = 8, D = 16
trellis is 6 to 9 dB worse in SINAD, up to 14 dB worse in ultrasonic noise, and slower than the shipped loop (9 to 14 times already at K = 4); the one gain, margin on the hold signals, is not something the
gate lacks. Keep it under "Not supported yet" in [Design](../design.md).

Reopen only with a cost function weighted by the noise transfer function (so that the
search minimises audio-band error, as in the cited papers) and a cost per bit that stays
inside a few times the shipped loop; the prototype and driver here are the starting point.

## Limits of this study

- Modulator alone, order 6 only, DSD64, DSD128 and DSD256; no run through the
  command-line tool and no 60 s gate set (holds are 1 s each).
- One cost function (state energy, no decay, equal weights). The decay parameter (`--rho`)
  and per-state weights (`--w`) exist in the prototype and were not swept.
- The prototype is scalar and unoptimised; a vectorised version could be faster by a
  constant factor, not by the order of magnitude that K = 8 needs.
- The "plain" mode of the prototype is a re-implementation; its SINAD matches the gate
  table to 0.3 dB, not bit for bit.
- Timings come from a shared CI machine, other jobs may have run alongside.

## Reproducing

Needs NumPy and a C compiler (the driver builds `tools/modulator/dsm.so`), and the Rust
toolchain.

```sh
cargo build --release --manifest-path tools/trellis-proto/Cargo.toml
# quality, two-tone and stability, one rate and config per call (use --jobs for parallelism)
python3 tools/modulator/trellis.py out.jsonl --rates 64,128,256 --cfgs plain,k2d4,k4d8,k8d16 \
    --what tone,twotone,hold --secs 1
# speed, alone on the machine (best of 3, DC input at 0.3, 4M samples)
python3 tools/modulator/trellis.py speed.jsonl --rates 64,128,256 --cfgs plain,k2d4,k4d8,k8d16 \
    --what speed
```

Each line of the output is one JSON figure; the tables above are those lines, grouped.

[Documentation](../README.md) › [Research](dsd512-dsd1024-spike.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
