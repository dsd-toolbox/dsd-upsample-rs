# Ablation: what in laminar-hull-sdm gives its extra SINAD

Branch `agent/ablation-laminar`, 27 Dec 2026. **All SINAD figures are PROVISIONAL**: the DSD ruler
check (`apval/DSD.md`) calls SINAD above about 130 dB inconclusive (float32 and window floor,
audioproof and endolith differ by up to 5.5 dB there). Rows above 130 dB are marked ᵖ. The
columns that stay valid there are noise in silence, IMD 19+20 kHz and ultrasonic noise from
20 to 40 kHz (confirmed to 0.2 dB up to DSD128). Measured with audioproof 0.4.0, class B, quick
profile, 44.1 kHz 32-bit input, `--gain 0` (internal tone level 0.25, the same for every row),
our decimator. The 26 Dec bake-off: `converter-bench/results-2026-12-26`.

## The two designs

| | dsd-upsample (order 8, DSD64) | laminar-hull-sdm v0.1.0 (README example) |
|---|---|---|
| Structure | CRFB, `crates/dsd-dsp/src/modulator.rs` | CRFF, one integrator + three resonators (odd orders 3 to 9) |
| NTF order | 5 to 8 (default 6) | 7, two IIR layers, plus bounded FIR error-feedback filters |
| Zeros | Legendre roots over 0 to 20 kHz | Legendre roots stretched over 0 to 20 kHz (same family) |
| Poles | maximally flat (Delta-Sigma Toolbox `synthesizeNTF` family), bisected to H_inf | Butterworth pole pairs, cutoff bisected to H_inf |
| H_inf | about 1.30 to 1.36 (chosen so that legal input never clips a state) | layer 1: 1.5 (input level up to 0.4), layer 2: 1.3 (up to 0.65); FIR filters from 0.75; single tap h1 = 1 at 1.0 |
| Quantizer | sign(y), no dither | sign(v + d), triangular dither, peak 0.05 |
| Input limit | hard clamp at 0.51 | none: bounded by construction; look-ahead gain riding to ceiling 0.8 (their gain 0.5 = our 0 dB) |
| Overload | states clipped at 1.5; after 64 consecutive clipped samples reset to 0 | never reset. If \|v\| > 2 + D the bounded filter is mixed in, just enough, and decays over two tiles ("pull") |
| Look-ahead | none | level envelope, tile 0.25 ms (about 1.3 ms ahead), guard tile 0.5 ms (about 3.5 ms ahead) |
| Filter design | offline tables | FIR filters by a convex active-set solver at start-up (4 to 26 taps, delays up to 256) |

## Method

`--modulator laminar` (experimental, branch only) runs the files of `crates/dsd-dsp/src/laminar/`
ported from laminar-hull-sdm (Apache-2.0 OR MIT, NOTICE) in our engine, one channel per loop, parts
chosen by `DSDUP_ABL`. Everything else (interpolators, decimator, test chain) is ours and identical
in every row. Rows are cumulative unless named `n-`. "Hot signals" are the nine full-scale signals
of `converter-bench/stress.py` (squares, noise, clipped sine, steps), 7 s each, judged by the noise
from 20 Hz to 20 kHz during and after them (2.0 dB means the loop diverged and did not come back).
Limitation: one tone level (-6 dBFS) in the quick profile; the level dependence of the layers is
not measured here.

## Results, DSD64

| Step | SINAD dB | silence dB | IMD 19+20 dB | 20-40 kHz dB | stable (audioproof) | hot signals: worst noise during / after |
|---|--:|--:|--:|--:|---|---|
| 0 ours, order 8 | 127.8 | -146.0 | -111.4 | -61.2 | yes | -125.1 / -127.9 |
| 1 + laminar NTF: order 7, H_inf 1.5, no dither, no pull, hard clamp | 136.7ᵖ | -152.1 | -132.3 | -79.6 | yes | **diverges** (5 of 9 signals never recover) |
| 2 + triangular dither 0.05 | 136.9ᵖ | -151.0 | -134.2 | -78.8 | yes | not run |
| 3 + pull-back to the bounded filter (single tap) | 136.9ᵖ | -151.0 | -134.2 | -78.8 | yes | -81.3 / -127.7 |
| 4 + level envelope + FIR hull (5 filters) + hand-off at 0.75 | 136.9ᵖ | -151.0 | -134.2 | -78.8 | yes | -122.1 / -127.7 |
| 5 + layer 2 (H_inf 1.3 up to 0.65) | 136.9ᵖ | -151.0 | -134.2 | -78.8 | yes | -123.9 / -127.7 |
| 6 + guard (ceiling 0.8, replaces the 0.51 clamp) | 136.9ᵖ | -151.0 | -134.2 | -78.8 | yes | -84.0 / -127.7 |
| laminar-hull itself (bake-off, 26 Dec) | 136.8ᵖ | -151 | -133.5 | -78.7 | yes | -127.8 / -55.5 (random sign) |

Share of the 9.1 dB (127.8 to 136.9): the NTF 8.9 dB (98 %), dither 0.2 dB, every other part 0.0 dB.
In silence the NTF gives 6.1 dB, IMD 20.9 dB, 20-40 kHz noise 18.4 dB, and dither adds another 1.9 dB
of IMD. These three columns are valid above the 130 dB line, so the gain is real and not only the
measurement floor. Our engine with laminar's NTF reproduces laminar-hull's whole row (136.9 against
136.8, IMD -134.2 against -133.5, 20-40 kHz -78.8 against -78.7): interpolation filters, spline and
decimation play no part in the gap.

The other parts do not add SINAD; they keep the loop alive. Without them (step 1) the NTF diverges
on hot signals and never recovers; with pull only (step 3) it recovers but is far noisier during
them; envelope plus hull (steps 4, 5) bring it back to our level (-124 against -125). The guard row
(-84) is worse than step 5 and I did not find out why (clipped signals reach the guard's ceiling and
duck; to be checked next; it does not change the quiet figures).

### Inside the NTF: H_inf and order (no dither, no pull, DSD64)

| Order | H_inf | SINAD dB | silence dB | IMD dB | 20-40 kHz dB |
|--:|--:|--:|--:|--:|--:|
| 7 | 1.30 | 113.5 | -132.7 | -97.6 | -56.5 |
| 7 | 1.36 | 122.3 | -140.2 | -109.6 | -68.5 |
| 7 | 1.40 | 127.2 | -144.5 | -118.6 | -72.7 |
| 7 | 1.45 | 132.2ᵖ | -148.8 | -128.5 | -76.1 |
| 7 | 1.50 | 136.7ᵖ | -152.1 | -132.3 | -79.6 |
| 9 | 1.50 | 153.9ᵖ | -165.9 | -141.7 | -71.8 |
| 5 | 1.50 | 114.7 | -185.2 | -119.4 | (floor) |

About 1 dB of SINAD for every 0.01 of H_inf. Order 7 at 1.36 gives 122.3 dB, close to our own
order-7 and order-8 rows, so zeros, pole family and structure act the same: the whole gap is the
choice of H_inf, that is, how much stability margin is traded for noise. Order 9 at 1.5 is better
still (stability not tested; 20-40 kHz noise 8 dB higher). This agrees with the design rules: Lee's
rule bounds H_inf below 2, the Delta-Sigma Toolbox default is 1.5 with lower values advised for high
orders (Schreier and Temes; `upsampler-sources.md` items 15, 16), and Callegari and Bizzarri
(arXiv 1302.3020, item 11) show that a 1.5 design fails above about 0.7 input, which is why
laminar-hull hands over to other filters between 0.4 and 0.75.

## Results, DSD128 (order 8 is refused there; the baseline is order 7)

| Step | SINAD dB | silence dB | IMD dB | 20-40 kHz dB | stable | hot signals during / after |
|---|--:|--:|--:|--:|---|---|
| 0 ours, order 7 | 166.3ᵖ | -176.9 | -153.0 | -113.8 | yes | -149.4 / -149.4 |
| 0 ours, order 6 (default) | 153.1ᵖ | -171.7 | -141.9 | -110.4 | yes | not run |
| 1 + laminar NTF 7 / 1.5 | 173.2ᵖ | -178.4 | -180.5 | -124.7 | yes | diverges |
| 2 + dither 0.05 | 173.0ᵖ | -178.9 | -180.3 | -123.4 | yes | not run |
| 3 + pull | 173.0ᵖ | -178.9 | -180.3 | -123.4 | yes | -77.6 / -149.4 |
| 4+5 + envelope, hull, layer 2 | 173.0ᵖ | -178.9 | -180.3 | -123.4 | yes | -149.4 / -149.4 |
| 6 + guard | 173.0ᵖ | -178.9 | -180.3 | -123.4 | yes | -91.6 / -149.4 |
| NTF only, order 7 H_inf 1.36 | 166.3ᵖ | -175.5 | -154.6 | -114.1 | yes | not run |
| NTF only, order 7 H_inf 1.40 | 170.2ᵖ | -176.6 | -161.3 | -117.3 | yes | not run |
| NTF only, order 9 H_inf 1.5 | 173.7ᵖ | -180.3 | -191.2 | -128.0 | yes | not run |

The NTF is again the whole gain: +6.9 dB SINAD, 1.5 dB in silence, 27 dB IMD, 11 dB ultrasonic.
All DSD128 SINAD values are above the ruler's line; trust silence, IMD and ultrasonic. The DSD128
stress decode uses the dsd2pcm binary (our binary does not decode DSD128 with the linear filter).
laminar-hull has no DSD128 output, so there is no outside row to compare.

## Conclusion and next step

The 9 dB is H_inf 1.5 against our 1.36 or lower. No other part of laminar-hull adds SINAD in the
quiet test. Its other parts (pull-back, level-driven layers and FIR hull, ceiling guard) let a loop
with H_inf 1.5 survive loud input; their price is a higher noise floor at high level (laminar-hull
itself reads -55 dB after a random-sign burst in the bake-off; the layered port reads -124 dB
during hot signals here, but its guard row is unexplained). The design-space search of the plan
should therefore treat H_inf as a function of signal level, as laminar-hull does, and search the
hand-off levels and the pull-back, not one global H_inf. Still missing: noise against input level
(-60 to 0 dB), 10-minute limit-cycle runs, DC idle tones, the full gate of the plan, DSD256
(ultrasonic reading with a tone is 15-25 dB high there, audioproof bug).

## Caveats

- Provisional: every SINAD above 130 dB (ᵖ). Silence, IMD and ultrasonic columns are the robust ones.
- One channel runs in a two-channel loop whose second slot carries silence; the envelope is not
  linked between channels; both channels use the same dither sequence. Latency (envelope, guard) is
  not compensated: the bit stream is late by a few milliseconds (no effect on these figures).
- This is a branch: `DSDUP_ABL` is read from the environment, wrong values panic, the modulator is
  registered with a gate exception. Nothing here is a product change.
- Provenance: laminar-hull-sdm states that AI tools were used for research, implementation and tests;
  the check that it copied nothing from others (pcm2dsd, SoX) required before any default change is
  not done. Patent exposure of look-ahead is unreviewed here (see the sources note). Code of pcm2dsd,
  SoX-DSD and foo_dsd_trellis was not read.

Reproduce: set `DSDUP_ABL` and run audioproof quick, class B, with a command that calls
`dsd-upsample IN OUT --rate 64 --gain 0 --modulator laminar`; keys are listed at the top of
`crates/dsd-dsp/src/laminar/ablation.rs`. Step 5 spec:
`l1=7:1.5:0.4;l2=7:1.3:0.65;end=0.75;dither=0.05;hull=0.2/0.4/0.6/0.8/0.9;taps=256;env=1`.
