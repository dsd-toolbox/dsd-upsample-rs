[dsd-upsample-rs](../../README.md) › [Documentation](../README.md) › Research › A second noise-shaping band

# Research note: a second noise-shaping band with lower ultrasonic noise

Status: **research note, no change to any published setting** (issue #381). Written 2026-12-20.
Method and figures follow [modulator design](../modulator-design.md); the decision this note
revisits is in [design](../design.md#decisions) ("one noise-shaping band").

## Contents

- [Summary](#summary)
- [1. Question and target](#1-question-and-target)
- [2. What was measured](#2-what-was-measured)
- [3. Results](#3-results)
- [4. Design of the band](#4-design-of-the-band)
- [5. Go or no-go](#5-go-or-no-go)
- [6. Reproducing](#6-reproducing)

## Summary

1. **DSD256: go, as a later opt-in band.** One zero pair of an order 7 loop moved from the
   audio band to 90 kHz (H_inf 1.35) measures −112.8 dBFS from 22 to 96 kHz against −96.9
   for the default (15.9 dB lower), with a SINAD of 175.1 / 178.3 dB at −3 / 0 dB SACD
   against 195.8 / 198.5 dB. It holds every adversarial input of the stress set except one
   (below) at limits 0.51 and 0.55 for 60 s.
2. **DSD128 and DSD64: no-go.** At DSD128 the only candidate that lowers the 22 to 96 kHz
   noise by 10 dB or more (order 6, pair at 90 kHz, −71.8 against −58.0 dBFS) costs 38 dB of
   SINAD, the old wide-table trade; the others gain at most 3.5 dB for 21 to 31 dB of SINAD.
   The existing order 5 (−62.2 dBFS, [modulator design](../modulator-design.md#dsd128)) is
   already the better choice there. DSD64 was not tried: the earlier tables gave no gain there
   ([design](../design.md#decisions)).
3. **What is missing before it could ship**: the acceptance gate and the stability study
   through the command-line tool (all numbers here are the modulator alone, as in the
   candidate tables of the modulator design), a scaled table and a state-scale entry, and a
   decision on the 1.4 µs random-step input ([section 3.2](#32-stability)). Nothing here
   changes the output of any published setting.

## 1. Question and target

`Band` is non-exhaustive and the C value 1 is reserved, so a second band can be added without
changing any existing setting. The question is whether a design exists that:

- lowers the noise from 22 to 96 kHz clearly (target: at least 10 dB at its rate);
- keeps the in-band SINAD above what a 16-bit consumer chain can use and, ideally, above the
  limit of a 32-bit source (191.8 dB);
- clips no modulator state on the legal signal set, under the rule of
  [the tables that ship](../modulator-design.md#the-tables-that-ship).

Order and stability limit: orders 6 to 8, H_inf 1.30 to 1.38, one zero pair moved out of the
audio band to a frequency between 45 and 110 kHz, the other zeros Legendre-spaced over 0 to
20 kHz (`tools/modulator/design.py`, same method as the shipped tables).

## 2. What was measured

Everything was run on a lab runner with `tools/modulator/metrics.py` (1 kHz tone through the
modulator alone, the analysers of `tools/measure`) and `tools/modulator/hold.py` (16 held
adversarial signals, 60 s each, a state beyond 1000 in unscaled units counts as a blow-up).
The default row was re-measured in the same runs and reproduces the
[modulator design](../modulator-design.md#dsd256) table to 0.1 dB. Not measured: anything
through the interpolators and the command-line tool, dither, real music, speed.

## 3. Results

### 3.1 Noise and SINAD

Candidate is `rate:order:H_inf:band+zero pair`. SINAD at −3 / 0 dB SACD; noise in dBFS.

| Candidate | SINAD (dB) | 22–96 kHz | 100–192 kHz |
|---|--:|--:|--:|
| 256 order 6, H 1.36 (default) | 195.8 / 198.5 | −96.9 | −57.0 |
| 256 order 6, H 1.36, pair at 90 kHz | 157.4 / 160.2 | −111.0 | −59.8 |
| 256 order 6, H 1.36, pair at 110 kHz | 153.8 / 156.8 | −101.0 | −61.5 |
| **256 order 7, H 1.35, pair at 90 kHz** | **175.1 / 178.3** | **−112.8** | −52.7 |
| 256 order 7, H 1.38, pair at 90 kHz | 179.7 / 182.2 | −116.1 | −56.7 |
| 256 order 7, H 1.35, pair at 80 kHz | 177.3 / 180.4 | −109.1 | −52.0 |
| 256 order 7, H 1.38, pair at 80 kHz | 181.6 / 184.2 | −112.5 | −56.0 |
| 256 order 7, H 1.35, pair at 100 kHz | 173.4 / 176.5 | −106.7 | −53.5 |
| 256 order 7, H 1.38, pair at 100 kHz | 177.8 / 180.2 | −110.0 | −57.5 |
| 256 order 8, H 1.35, pair at 90 kHz | 194.9 / 197.8 | −113.2 | −43.1 |
| 128 order 6, H 1.36 (default) | 157.1 / 160.0 | −58.0 | −31.6 |
| 128 order 6, H 1.36, pair at 60 kHz | 126.3 / 129.3 | −61.5 | −30.2 |
| 128 order 6, H 1.36, pair at 90 kHz | 119.1 / 122.2 | −71.8 | −31.9 |
| 128 order 7, H 1.35, pair at 50 kHz | 141.8 / 144.9 | −54.3 | −30.5 |
| 128 order 7, H 1.35, pair at 60 kHz | 138.4 / 141.4 | −56.6 | −31.1 |
| 128 order 7, H 1.35, pair at 70 kHz | 135.6 / 138.7 | −59.9 | −31.7 |
| 128 order 7, H 1.30, pair at 45 kHz | 135.6 / 139.5 | −43.1 | −32.7 |
| 128 order 8, H 1.30, pair at 50 kHz | 146.9 / 149.1 | −32.4 | −33.5 |

(The order 6 pair at 90 kHz at DSD128 is the old wide-table trade in another form: −13.8 dB
noise for 38 dB of SINAD.) The in-band cost at DSD256 is 20 dB of SINAD at order 7 and none
at order 8, which pays instead in noise from 100 to 192 kHz (−43.1 against −57.0 dBFS).

### 3.2 Stability

`hold.py`, 60 s per signal, seed 1, modulator alone, blow-ups summed over the 16 signals:

| Candidate | Limit 0.51 | Limit 0.55 | Signals involved |
|---|--:|--:|---|
| order 6, H 1.36 (default) | 65 | 3,488 | only `rand4` |
| order 7, H 1.35, pair at 90 kHz | 468 | 13,738 | only `rand4` |
| order 7, H 1.38, pair at 90 kHz | 3,104 | 41,208 | `rand4`; at 0.55 also `rand16`, `sq176k` |

`rand4` is a random ±level hold of 1.4 µs at DSD256. The modulator design
[excludes it from the stress column](../modulator-design.md#candidates-per-rate) ("all signals
but the 1.4 µs steps") because the interpolators of the real chain cannot produce it, and
the default blows up on it as well, so it does not separate the candidates from the default
except in degree. Without it, order 7 at H 1.35 with the pair at 90 kHz is clean on all 15
other signals at both limits; at H 1.38 it fails `sq176k` at 0.55. A 10 s run with two seeds
at limits 0.51, 0.53 and 0.55 agrees (order 8 at H 1.35 also fails `sq176k` at 0.53, so
order 8 is not a candidate).

This is the stress set of the modulator alone. The rule of the shipped tables is the
[acceptance gate](../modulator-design.md#acceptance-gate) through the real chain and the
stability study; it was **not run** for the candidate.

## 4. Design of the band

The candidate that survives is:

| Item | Value |
|---|---|
| Rate | DSD256 only (and DSD512, DSD1024 would need their own study) |
| Order | 7 only |
| Zeros | DC and two pairs Legendre-spaced over 0 to 20 kHz, one pair at 90 kHz |
| H_inf | 1.35 (1.38 buys 3.3 dB of noise and 4.6 dB of SINAD but fails `sq176k` at 0.55) |
| Input limit | the default, 0.51 |
| Stability limit | no state clipped at 0.55 on the stress set but `rand4` |

Registry form (not built here): a new `Band` variant (the C value 1 is reserved for it) with a
single accepted order at DSD256; the other rates and orders refuse it through
`accepted_orders`, as the design note already does for combinations that fail the rule. One
table is needed, made with `tools/gen_tables.py` from `design.py` and scaled with
`tools/modulator/scale.py`. No prototype table was committed: it needs the pinned Python 3.9
environment (`tools/requirements.txt`), a Rust build and the gate runs, which this note did not
have; the candidate is fully described by `256:7:1.35:20000+90000`.

## 5. Go or no-go

- **DSD256, order 7, pair at 90 kHz, H_inf 1.35: go for a follow-up**, as an opt-in band,
  never as the default. It lowers the 22 to 96 kHz noise by 15.9 dB and keeps 178 dB of
  SINAD. Reasons not to make it the default: 20 dB less SINAD, 4.3 dB more noise from 100 to
  192 kHz, and a smaller stability margin than the default (468 against 65 events on `rand4`
  at 0.51, none on the other signals).
- **DSD128, DSD64: no-go.** Section 3.1.
- **Before shipping**: acceptance gate and stability study of the candidate through the
  command-line tool; a decision whether `rand4` (or the real-chain equivalent) is a
  legal input; `PROVENANCE.md` needs no new entry (same method as the shipped tables).
  These are a separate issue; none is filed here.

## 6. Reproducing

On a machine with a C compiler, NumPy and SciPy (the figures above ran on a lab runner):

```sh
python tools/modulator/metrics.py m.jsonl --jobs 8 --cands \
  128:6:1.36:20000,128:6:1.36:20000+60000,128:6:1.36:20000+90000,128:7:1.35:20000+50000,\
128:7:1.35:20000+60000,128:7:1.35:20000+70000,128:7:1.30:20000+45000,128:8:1.30:20000+50000,\
256:6:1.36:20000,256:6:1.36:20000+90000,256:6:1.36:20000+110000,256:7:1.35:20000+90000,\
256:7:1.38:20000+90000,256:7:1.35:20000+80000,256:7:1.38:20000+80000,\
256:7:1.35:20000+100000,256:7:1.38:20000+100000,256:8:1.35:20000+90000
python tools/modulator/hold.py h.jsonl --jobs 16 --secs 60 --levels 0.51,0.55 --seeds 1 \
  --cands 256:6:1.36:20000,256:7:1.35:20000+90000,256:7:1.38:20000+90000
```

`hold.py` writes the per-signal counts (`signals.<name>.blowups`) to `h.jsonl`. The modulator
design page has the same candidate syntax ([reproducing](../modulator-design.md#reproducing)).

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
