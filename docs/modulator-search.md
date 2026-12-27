[dsd-upsample-rs](../README.md) › [Documentation](README.md) › Modulator search

# Modulator search (round 1: grid)

Branch `agent/modulator-search`, 27 Dec 2026. A runner (`tools/modulator-search/`) that takes a
parameter grid, runs the modulator and audioproof on a TRAINING signal set, treats instability as a
hard fail, ranks by a stated fitness, and judges the best candidates on a HELD-OUT set that the
ranking never saw. Nothing here changes a default or a release.

**All figures are PROVISIONAL.** The DSD ruler check (`apval/DSD.md`) calls SINAD above about
130 dB inconclusive (float32 and window floor), and reads the DSD256 ultrasonic figure 15 to
25 dB high (an audioproof bug; DSD256 is not used here). So: no candidate is ranked on SINAD
differences above 130 dB (the fitness caps at 130; rows above it are marked `prov`), and noise in
silence, IMD and 20 to 40 kHz noise carry the comparison there.

## Result in six lines

1. The only parameters `dsd-upsample` exposes today are `--order`, `--limit` (input limit, the
   limiter), `--modulator crfb|second-order`, `--filter` and `--dither`. The NTF zeros (Legendre,
   0 to 20 kHz) and H_inf (1.30 to 1.36) are baked into generated tables; look-ahead does not
   exist. They cannot be searched without a code change.
2. At DSD64 the grid finds one real gain among the options we have: order 8 (about +13 dB SINAD, 23 dB
   less noise in silence) and nothing else; filter, dither and the input limit change figures by
   0.1 to 0.3 dB. Order 8 raises the noise from 20 to 50 kHz on real music by 13 dB (held-out
   check below), so it is not a free win. At DSD128 no candidate beats the default in SINAD by more than the
   ruler can resolve; order 7 is 12 dB better in CCIF IMD.
3. H_inf is the lever (grid extension, section "H_inf"): it moves SINAD about 1 dB per 0.01, and
   it also lowers silence noise, IMD and 20 to 40 kHz noise. With the current limiter (hard
   clamp at the input limit, no pull-back) the highest H_inf that survives the nine hot
   signals is **1.48 at DSD64 and 1.44 at DSD128 for order 7** (1.52 and 1.48 fail), step 0.04.
4. Order 7 at H_inf 1.48 (DSD64) against the shipped default: SINAD at 0 dB SACD 129.4 against
   109.0 dB (provisional, at the 130 dB edge), noise in silence -144.7 against -117.1 dBFS,
   CCIF IMD -125.6 against -103.4 dB, 20 to 40 kHz noise -72.3 against -56.4 dBFS, and on three
   music excerpts the 20 to 50 kHz band is 8.8 dB lower. It also holds on the held-out set.
5. This is the NTF of laminar-hull-sdm (see the ablation, draft PR #27, `docs/ablation-laminar.md` on branch `agent/ablation-laminar`) in our engine with
   our clamp. Whether it survives the full gate (10-minute runs, DC idle tones, impulse recovery,
   all rates and input rates) is not tested: the hot check here is one pass over nine signals.
6. Round 2 (CMA-ES over H_inf, hand-off levels, zero placement) needs `H_inf` and the zeros as
   parameters: that is a code change, not a flag, and it comes after the ablation.

## What is searched

| Parameter | Values | Where it comes from |
|---|---|---|
| `--order` | 5, 6, 7, 8 (8 is refused at DSD128: it clipped states in the 60 s stability study) | CLI today |
| `--limit` | 0.45, 0.48, 0.51, 0.54, 0.57 (default 0.51) | CLI today; the limiter is a hard clamp at this value |
| `--filter` | linear, minimum, apodizing, long | CLI today; audio-band filter ahead of the modulator |
| `--dither` | off, on | CLI today |
| `--modulator second-order` | with each filter and dither | CLI today; ignores `--order` |
| H_inf, order 5, 7, 9 | 1.36 to 1.60 in steps of 0.04 | not in the CLI: experimental `--modulator laminar` of branch `agent/ablation-laminar` (one IIR layer, Legendre zeros over 0 to 20 kHz, hard clamp, no dither, no pull-back; `DSDUP_ABL`) |

169 candidates per rate on the CLI grid, 22 per rate on the H_inf grid (laminar loops exist for odd
orders only, so of the orders 6 to 8 asked for, order 7 is the only one in range; 5 and 9 are added).
`--gain` is not a parameter: audioproof is told the converter's gain (`gain_db`) and scales its
signals, so the modulator sees the same level whatever the gain. The H_inf range follows the design
rules in the sources note (the owner's private working note on papers and patents, `upsampler-sources.md`, items 1, 11, 12, 15, 16: Janssen 2010, Callegari and Bizzarri, Schreier and Temes) (Lee: H_inf
below 2; Delta-Sigma Toolbox default 1.5, lower for high orders; optimised zeros; Schreier and
Temes, Callegari and Bizzarri on level-dependent H_inf). 1.36 is our table's value, 1.5 laminar-hull's.

## Method

- **Training signals**: audioproof 0.4.0, class B, profile `quick`, 44.1 kHz input, 32-bit: 1 kHz
  tone at 0 dB SACD and at the +3.1 dB SACD peak, silence, CCIF IMD (19 + 20 kHz), ultrasonic
  noise, a multitone, the dynamic range (-60 dB tone), and the stability test of
  audioproof (three levels). One suite per candidate, `tools/modulator-search/one.sh`; the
  converter is `cand.sh`, which fails the device on any CLI refusal, clipped state or reset.
- **Fitness** (`rank.sh`; higher is better): `F = 0.20 S0 + 0.10 SP + 0.15 (-NZ) + 0.15 (-IM) +
  0.15 (-US) + 0.10 MT + 0.15 DR` with S0, SP the SINAD at 0 dB SACD and at peak, NZ the noise
  in silence (dBFS, floored at -150), IM the CCIF IMD, US the 20 to 40 kHz noise (floored at
  -100), MT the multitone distortion-free range, DR the dynamic range; S0, SP, MT, DR capped at
  130 dB. Floors: an order-5 loop falls into a perfect idle pattern on zero input and reads -488
  dBFS in silence, which is a measuring artefact, not quality; the dynamic-range term is the
  honest noise figure next to a tone. The weights are a choice; the columns are all in the tables
  so they can be re-weighted.
- **Hard fails** (no rank): audioproof error, a clipped state or a reset, any stability level not
  stable, a missing figure; and the **hot-signal check** (`hot.sh`): nine full-scale signals
  (squares, steps, noise, clipped sine; the set of `converter-bench/stress.py`) at `--gain 0`,
  7 s each; a candidate fails when a signal is converted with a clipped state or reset, or its
  20 Hz to 20 kHz level differs from the default's (same filter) by more than 0.5 dB, or its 20 to 50 kHz
  level is more than 20 dB higher: a diverged loop does not come back. This is a whole-file check
  and counts a limiter that cuts the level as a fail (limit 0.45); a divergence that recovers
  within the file passes unless it clipped.
- **Held-out set** (`heldout.sh`, used only on the top 5 distinct rows and the default): the
  same profile at **88.2 kHz** input, read at frequencies and levels the fitness does not use
  (worst THD+N of 20 Hz, 100 Hz, 5, 10, 15, 20 kHz; SMPTE IMD; level linearity), and **three
  public-domain music excerpts** (`fetch-music.sh`, 30 s each, Wikimedia Commons: Schubert piano
  sonatas D664 and D784 by Paul Pitman, and a piano cover of the hymn "Risen"; not the owner's
  library; all piano, a limit of the set), judged by the 20 to 50, 50 to 100 and above 100 kHz
  bands of the DSF and by limited, clipped and reset samples. No in-band music figure: there is
  no reference to null against (a resampled source nulls to the same 80 dB for every candidate,
  tried and dropped).
- Hosts: runs on lennon (labtest), 5 candidates at a time, 4 audioproof jobs each.

## Results at DSD64 (training, top 10 distinct rows)

Rows that tie on every figure (the input limit 0.48, 0.51 and 0.54 do not change a quick-profile figure) are one row with the number of
candidates in the last column; 0.45 and 0.57 fail the hot check (limiter cuts level; clamp too high), so the first
passing limit is shown. The table is `rank.sh` output.

| # | Candidate | F | SINAD 0 dB | SINAD peak | Silence | IMD | 20-40 kHz | Multitone | DR | Hot | Ties |
|---|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| default | shipped: order 6, limit 0.51, linear | 101.9 | 109 | 111.8 | -117.1 | -103.4 | -56.4 | 112.1 | 107.7 | 0/9 |  |
| 1 | `--order 8 --limit 0.48 --filter minimum` | 114.1 | 122.1 | 125.2 | -140 | -111.4 | -55.3 | 128.5 | 122 | 0/9 | 3 |
| 2 | `--order 8 --limit 0.48 --filter apodizing` | 114.1 | 121.9 | 124.9 | -140 | -112.3 | -55.3 | 127.8 | 122.2 | 0/9 | 3 |
| 3 | `--order 8 --limit 0.48 --filter apodizing --dither` | 114 | 121.8 | 125 | -139.8 | -112.7 | -55.2 | 127.3 | 121.9 | 0/9 | 3 |
| 4 | `--order 8 --limit 0.48 --filter long` | 114 | 122 | 125.2 | -140 | -111.9 | -55.4 | 126.4 | 122.1 | 0/9 | 3 |
| 5 | `--order 8 --limit 0.48 --filter linear` | 113.9 | 122.2 | 125.1 | -140 | -110.4 | -55.3 | 127.6 | 122.1 | 0/9 | 3 |
| 6 | `--order 8 --limit 0.48 --filter linear --dither` | 113.9 | 122.1 | 125 | -139.8 | -110.7 | -55.4 | 128 | 122.1 | 0/9 | 3 |
| 7 | `--order 8 --limit 0.48 --filter minimum --dither` | 113.9 | 121.8 | 125 | -139.8 | -111.7 | -55.5 | 126.5 | 122 | 0/9 | 3 |
| 8 | `--order 8 --limit 0.48 --filter long --dither` | 113.8 | 122.1 | 125 | -139.8 | -110.8 | -55.3 | 127.2 | 122.1 | 0/9 | 3 |
| 9 | `--order 7 --limit 0.48 --filter apodizing --dither` | 112.7 | 117 | 119.5 | -135 | -112.3 | -62.3 | 121 | 125.2 | 0/9 | 3 |
| 10 | `--order 7 --limit 0.48 --filter linear --dither` | 112 | 116.7 | 119.4 | -135 | -108.4 | -62.4 | 121.2 | 125.2 | 0/9 | 3 |

Reading: the first eight rows are one design (order 8) with different filters and dither; the
fitness cannot tell them apart (0.3 dB). Rows 9 and 10 (order 7) trade 5 dB of SINAD for 7 dB less 20 to 40 kHz noise.
The default, order 6, is last of the listed. The input limit does nothing below overload; its only
job is the hot-signal behaviour.

### Held-out check, DSD64 (top 5 distinct rows and the default)

The representative of a tie is the lowest limit (0.48), which clamps loud music (27 000 limited samples
in the three excerpts, a loudness cut, not instability); the same designs at the shipped limit 0.51 are in
the second table, since figures tie.

| Candidate | THD+N worst of 20 Hz..20 kHz (not 1 kHz) | SMPTE IMD | Linearity floor | Stable at 88.2 kHz in | Music 20-50 kHz | 50-100 kHz | >100 kHz | Limited / clipped / reset | Hot |
|---|--:|--:|--:|---|--:|--:|--:|--:|--:|
| default (order 6) | -108.3 | -111.6 | -126 | yes | -47.7 | -23.1 | 9.0 | 0 | 0/9 |
| `--order 8 --limit 0.48 --filter linear` | -121.6 | -121.6 | -126 | yes | -34.3 | -19.7 | 9.0 | 27714 | 0/9 |
| `--order 8 --limit 0.48 --filter minimum` | -121.6 | -122.2 | -126 | yes | -34.3 | -19.7 | 9.0 | 27569 | 0/9 |
| `--order 8 --limit 0.48 --filter apodizing` | -121.5 | -122.1 | -126 | yes | -34.3 | -19.7 | 9.0 | 27721 | 0/9 |
| `--order 8 --limit 0.48 --filter apodizing --dither` | -121.5 | -122.6 | -126 | yes | -34.3 | -19.7 | 9.0 | 27721 | 0/9 |
| `--order 8 --limit 0.48 --filter long` | -121.6 | -121.7 | -126 | yes | -34.3 | -19.7 | 9.0 | 27710 | 0/9 |

Music bands only (dB re 0 dB SACD, mean of three excerpts, `music.sh`), same designs at the shipped limit:

| Candidate | 20-50 kHz | 50-100 kHz | >100 kHz | Limited / clipped / reset |
|---|--:|--:|--:|--:|
| order 6 (default) | -47.7 | -23.1 | 9.0 | 0 |
| order 7, linear | -42.7 | -21.2 | 9.0 | 0 |
| order 8, linear | -34.3 | -19.7 | 9.0 | 0 |
| order 8, minimum | -34.3 | -19.7 | 9.0 | 288 (limited) |

Held-out finding: order 8 keeps its in-band advantage at other frequencies (worst THD+N 13 dB
better, SMPTE IMD 10 dB better), but **its noise from 20 to 50 kHz on music is 13.4 dB higher** than the
default's, and 3.4 dB higher in the 50 to 100 kHz band. The training set (silence and tones, 20 to 40 kHz band) shows this as 1.1 dB. Ultrasonic power is the
tweeter-safety item of the plan's gate, so order 8 would have to pass it before it could be a default.

## Results at DSD128 (training, top 10 distinct rows)

SINAD above 130 dB is inconclusive: every row here is provisional, and the ranking among them is
carried by IMD, silence (floored: all read the floor) and multitone only. Order 8 is refused
(40 candidates failed hard, 9/9 on every signal: the CLI exits 2).

| # | Candidate | F | SINAD 0 dB | SINAD peak | Silence | IMD | 20-40 kHz | Multitone | DR | Hot | Ties |
|---|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| default | shipped: order 6, limit 0.51, linear | 129.8 | 147.9 | 150.5 | -150 | -138.7 | -100 | 150.3 | 155.5 | 0/9 |  |
| 1 | `--order 7 --limit 0.51 --filter long --dither` | 131.9 | 146.5 | 149.7 | -150 | -152.5 | -100 | 161.8 | 146.6 | 0/9 | 2 |
| 2 | `--order 7 --limit 0.51 --filter linear` | 131.8 | 160.8 | 163.6 | -150 | -151.8 | -100 | 166.9 | 165.4 | 0/9 | 2 |
| 3 | `--order 7 --limit 0.51 --filter linear --dither` | 131.8 | 146.6 | 149.7 | -150 | -152 | -100 | 161.7 | 146.6 | 0/9 | 2 |
| 4 | `--order 7 --limit 0.51 --filter minimum` | 131.8 | 160.8 | 163.5 | -150 | -152 | -100 | 166.4 | 165.5 | 0/9 | 2 |
| 5 | `--order 7 --limit 0.51 --filter apodizing` | 131.8 | 160.8 | 163.6 | -150 | -152.3 | -100 | 166.2 | 165.5 | 0/9 | 2 |
| 6 | `--order 7 --limit 0.51 --filter minimum --dither` | 131.7 | 146.6 | 149.6 | -150 | -151.4 | -100 | 161.8 | 146.7 | 0/9 | 2 |
| 7 | `--order 7 --limit 0.51 --filter apodizing --dither` | 131.6 | 146.6 | 149.6 | -150 | -150.7 | -100 | 161.9 | 146.6 | 0/9 | 2 |
| 8 | `--order 7 --limit 0.51 --filter long` | 131.6 | 160.9 | 163.5 | -150 | -150.6 | -100 | 166.3 | 165.5 | 0/9 | 2 |
| 9 | `--order 6 --limit 0.51 --filter long` | 130 | 147.7 | 150.6 | -150 | -139.8 | -100 | 151.7 | 155.4 | 0/9 | 2 |
| 10 | `--order 6 --limit 0.51 --filter minimum` | 129.9 | 147.6 | 150.6 | -150 | -139.1 | -100 | 151.6 | 155.5 | 0/9 | 2 |

Order 7 at DSD128 is 12 dB better in CCIF IMD than the default (-152 against -139 dB). The
dither rows read 14 dB lower SINAD (dither noise) for no gain in the other columns.

### Held-out check, DSD128 (top 5 distinct rows and the default)

THD+N and SMPTE IMD below -130 dB are provisional.

| Candidate | THD+N worst other freq | SMPTE IMD | Stable at 88.2 kHz in | Music 20-50 kHz | 50-100 kHz | >100 kHz | Limited / clipped / reset | Hot |
|---|--:|--:|---|--:|--:|--:|--:|--:|
| default (order 6) | -146.4 | -148.0 | yes | -87.0 | -45.8 | 9.0 | 0 | 0/9 |
| `--order 7 --filter linear` | -160.8 | -166.5 | yes | -87.9 | -40.5 | 9.0 | 0 | 0/9 |
| `--order 7 --filter linear --dither` | -146.5 | -151.5 | yes | -87.9 | -40.5 | 9.0 | 0 | 0/9 |
| `--order 7 --filter minimum` | -160.8 | -166.4 | yes | -87.7 | -40.5 | 9.0 | 574 (limited) | 0/9 |
| `--order 7 --filter apodizing` | -160.7 | -167.6 | yes | -88.5 | -40.5 | 9.0 | 0 | 0/9 |
| `--order 7 --filter long --dither` | -146.4 | -151.5 | yes | -87.5 | -40.5 | 9.0 | 0 | 0/9 |

Held-out finding: the order-7 advantage in THD+N and SMPTE IMD holds at 88.2 kHz input and other
frequencies (14 to 19 dB, provisional), the 20 to 50 kHz band on music is unchanged (-87 to -88.5 dB), and the 50 to 100 kHz band is 5.3 dB higher.
Dither costs the whole THD+N gain here, as in training. The `minimum` filter limits 574 samples of
loud music at the shipped limit (loudness, not instability).

## H_inf (grid extension)

Experimental binary (`agent/ablation-laminar`); one IIR layer, hard clamp at the input limit
(0.51), no dither, no pull-back, no look-ahead; "hot" is the number of the nine hot signals on
which the loop diverged. SINAD above 130 dB is provisional (marked ᵖ); the other columns stay valid there.

DSD64:

| Order | H_inf | SINAD 0 dB | Silence dBFS | IMD dB | 20-40 kHz dBFS | Hot |
|--:|--:|--:|--:|--:|--:|--:|
| 5 | 1.36 | 99.6 | -150 | -97.0 | -100 | 0/9 |
| 5 | 1.44 | 105.8 | -150 | -107.1 | -89.3 | 0/9 |
| 5 | **1.52** | 110.2 | -150 | -113.9 | -86.7 | 0/9 |
| 5 | 1.56 | 112.4 | -150 | -117.8 | -94.5 | 7/9 |
| 7 | 1.36 | 116.6 | -134.2 | -109.0 | -61.8 | 0/9 |
| 7 | 1.40 | 121.5 | -138.5 | -117.5 | -66.2 | 0/9 |
| 7 | 1.44 | 125.8 | -142.4 | -121.5 | -69.3 | 0/9 |
| 7 | **1.48** | 129.4 | -144.7 | -125.6 | -72.3 | 0/9 |
| 7 | 1.52 | 132.9ᵖ | -147.0 | -129.7 | -74.7 | 7/9 |
| 7 | 1.56 | 136.2ᵖ | -148.4 | -133.6 | -76.2 | 9/9 |
| 7 | 1.60 | 138.8ᵖ | -149.6 | -138.8 | -77.4 | 9/9 |
| 9 | 1.36 | 128.7 | -142.6 | -117.4 | -46.7 | 0/9 |
| 9 | 1.40 | 135.1ᵖ | -148.5 | -124.3 | -53.8 | 0/9 |
| 9 | **1.44** | 141.1ᵖ | -150 | -131.7 | -59.3 | 0/9 |
| 9 | 1.48 | 146.0ᵖ | -150 | -136.8 | -64.2 | 4/9 |
| 9 | 1.52 | 150.4ᵖ | -150 | -138.9 | -67.6 | 9/9 |

DSD128:

| Order | H_inf | SINAD 0 dB | IMD dB | Hot |
|--:|--:|--:|--:|--:|
| 5 | 1.36 | 132.2ᵖ | -125.7 | 0/9 |
| 5 | 1.44 | 138.7ᵖ | -139.9 | 0/9 |
| 5 | **1.48** | 141.1ᵖ | -143.8 | 0/9 |
| 5 | 1.52 | 143.4ᵖ | -148.5 | 1/9 |
| 5 | 1.56 | 145.4ᵖ | -151.8 | 7/9 |
| 7 | 1.36 | 161.0ᵖ | -151.9 | 0/9 |
| 7 | 1.40 | 164.4ᵖ | -160.4 | 0/9 |
| 7 | **1.44** | 166.5ᵖ | -167.3 | 0/9 |
| 7 | 1.48 | 167.2ᵖ | -171.6 | 4/9 |
| 7 | 1.52 | 167.4ᵖ | -174.7 | 8/9 |
| 9 | 1.36 | 169.4ᵖ | -176.7 | 0/9 |
| 9 | **1.40** | 168.9ᵖ | -180.9 | 0/9 |
| 9 | 1.44 | 168.4ᵖ | -183.9 | 3/9 |
| 9 | 1.48 | 168.1ᵖ | -183.7 | 8/9 |

Highest H_inf that stays stable with the current limiter (step 0.04; bold): DSD64 1.52 (order 5),
**1.48 (order 7)**, 1.44 (order 9); DSD128 1.48 (order 5), **1.44 (order 7)**, 1.40 (order 9). Our shipped
tables use 1.30 to 1.36 and are stable on the same signals with a margin that the step of 0.04 does not
resolve: the true edge lies between the bold row and the next. The margin shrinks with order and
with the rate. Orders 6 and 8 do not exist in the laminar loop (odd orders only). Above SINAD 130 dB
only IMD, silence and 20 to 40 kHz noise rank the rows; at DSD128 order 9 reads *lower* SINAD with
rising H_inf (169.4, 168.9, 168.4): the analyser floor, not the loop.

### Held-out check of the H_inf rows

| Candidate | THD+N worst other freq | SMPTE IMD | Stable at 88.2 kHz | Music 20-50 kHz | 50-100 kHz | >100 kHz | Limited / clipped / reset | Hot |
|---|--:|--:|---|--:|--:|--:|--:|--:|
| DSD64 default | -108.3 | -111.6 | yes | -47.7 | -23.1 | 9.0 | 0 | 0/9 |
| DSD64 order 7, H_inf 1.44 | -125.5 | -136.2 | yes | -52.6 | -19.9 | 9.0 | 0 | 0/9 |
| DSD64 order 7, H_inf 1.48 | -129.2 | -140.8 | yes | -56.5 | -19.4 | 9.0 | 0 | 0/9 |
| DSD64 order 7, H_inf 1.52 (fails hot 7/9) | n/a | n/a | n/a | -59.8 | -19.2 | 9.0 | 0 | 7/9 |
| DSD128 default | -146.4 | -148.0 | yes | -87.0 | -45.8 | 9.0 | 0 | 0/9 |
| DSD128 order 7, H_inf 1.40 | -164.4 | -171.3 | yes | -91.9 | -46.0 | 9.0 | 0 | 0/9 |
| DSD128 order 7, H_inf 1.44 | -166.4 | -172.0 | yes | -94.9 | -50.4 | 9.0 | 0 | 0/9 |

Held-out findings: the order-7 H_inf rows keep every advantage on the held-out set, and, unlike
order 8, their 20 to 50 kHz noise on music is lower than the default's (8.8 dB lower at DSD64, H_inf
1.48; 7.9 dB at DSD128, H_inf 1.44), while the 50 to 100 kHz band is 3.7 dB higher at DSD64 (-19.4
against -23.1 dB) and 4.6 dB lower at DSD128 (-50.4 against -45.8 dB).
The music excerpts show no clipped state, reset or limited sample at the shipped limit.

## Limits of this round

- The hot check is nine signals, 7 s, whole-file: it finds loops that diverge and stay diverged
  (5 of 9 at DSD64 for order 7 at 1.50, as in the ablation). It does not find slow limit cycles, idle
  tones on DC (gate items 4), long runs, or recovery times. Nothing here passes the gate.
- SINAD above 130 dB is inconclusive; DSD128 rows are mostly there. The DSD256 ultrasonic bug does not
  matter here (no DSD256).
- The H_inf step is 0.04; a finer search of the edge belongs to round 2.
- One loop structure per family; CRFF/CRFB and zero placement are not parameters.
- Music: three piano recordings; no loud, dense or electronic material.
- The fitness weights are a choice; the tables carry the columns so another weighting can be computed.
- Provenance of the H_inf family: the code of `--modulator laminar` is the Apache-2.0 port of
  laminar-hull-sdm on the ablation branch, with its NOTICE and the provenance caveat stated there
  (the check that it copied nothing from pcm2dsd or SoX is still open). The code of pcm2dsd,
  SoX-DSD and foo_dsd_trellis was not read; look-ahead is not searched here (patent exposure is
  for the design doc).

## Next rounds

Round 2 (after the ablation PR): make H_inf, zero placement and the limiter's hand-off levels
parameters of the engine, then CMA-ES over them with the same fitness and the same held-out set,
stability as a hard constraint, and the laminar-hull parts (pull-back, envelope, hull) as extra
dimensions; the top rows then go to the gate in the plan.

## Reproducing

```sh
export DSDUP_CLI=target/release/dsd-upsample AUDIOPROOF=audioproof     # audioproof 0.4.0
tools/modulator-search/search.sh work64 64                              # grid.sh: 169 candidates
HOT=hotsignals tools/modulator-search/hotall.sh work64 64 hotsignals    # hot check for all
tools/modulator-search/rank.sh work64 | column -t -s$'\t'               # table
tools/modulator-search/fetch-music.sh music                             # three public-domain excerpts
HOT=hotsignals tools/modulator-search/heldout.sh work64 64 music 5      # held-out check, top 5
GRID=grid-hinf.sh DSDUP_CLI=<ablation binary> tools/modulator-search/search.sh h64 64   # H_inf family
```

`hotsignals` is the folder of nine full-scale WAV files of `converter-bench/stress.py` (squares,
steps, noise, clipped sine, 7 s, 44.1 kHz). The scripts are shell and jq; no Python.
