# Measured quality

What the converter's output measures: noise, distortion, overload, idle tones, speed and memory. Each figure
names its level, its rate and the version and date of its measurement. The last sections say how the converter
works and which limits are known.

Levels: **0 dB SACD** is 50 % modulation, the reference level of Super Audio CD. Figures in **dBFS** count from
100 % modulation, so 0 dB SACD is −6.02 dBFS. The converter maps full scale of a PCM file to 0 dB SACD and then
applies its default gain of −6 dB.

## What is measured again for every release

These checks run on each release candidate, on our own test machines, with
[audioproof](https://github.com/dsd-toolbox/audioproof) at the commit that
[`suites/upconverter.toml`](../suites/upconverter.toml) pins. audioproof is a measuring tool of the same
organisation as this converter, so these checks are not an outside test. A failure blocks the release.

- **Against the previous release** (`tools/quality-compare.sh`). The previous release and the candidate convert
  the same signals: PCM at 44.1 and 48 kHz to DSD64, DSD128 and DSD256, and DSD64 to DSD128 and DSD256. For each
  conversion audioproof measures SINAD and THD of a 1 kHz tone at 0 dB SACD input, and the A-weighted noise floor
  and dynamic range from 20 Hz to 20 kHz. Both builds are measured once with the same explicit settings
  (`--gain -3 --order 6`) and once at their own defaults. A figure that moves by more than 0.1 dB, in either
  direction, fails the check unless the suite records the decision that explains it. The check also converts a
  32-tone signal with both builds and says whether the output bytes are equal.
- **DSD512 and DSD1024 against fixed limits** (`tools/quality/modcheck.py`). Orders 5 to 8 from PCM, and order 6
  from DSD64, are judged by audioproof's `modcheck` at both rates, in its gate form. Every figure is judged at
  the level of the input. The limits are audioproof's own
  ([where they come from](https://github.com/dsd-toolbox/audioproof/blob/main/docs/high-rates.md#where-the-limits-come-from)).
  Every row of every order must pass, with one exception that the script names: order 5 at DSD512 misses the
  limit for the dynamic range up to 100 kHz ([below](#dsd512-and-dsd1024)), and the check fails if that figure
  falls below 108.9 dB. The `second-order` modulator is the control: it must fail, which shows that the check
  can fail.
- **How the defaults at DSD64, DSD128 and DSD256 behave** (the same script). The noise limits above are not meant for
  these rates, so `modcheck` judges only what does not depend on the rate: idle tones, DC, and the state after an
  overload. The DSD64 default misses one of these limits, which the script names
  ([below](#the-dsd64-modulator-crfb-dsd64-h144)). The control is order 6 at DSD64, whose idle tone is over the limit. A DC ramp of ten minutes then looks for
  tones that only some DC values have, against order 6 on the same ramp.
- **Stability** (`tools/stability/gate.py`). 52 PCM signals of 60 s, and DSD tones at the rates that take them, go through every order of
  `crfb` up to DSD256 and through the defaults at those rates, at the default gain and 3 dB louder, and ten of them 9 dB louder
  through the defaults. No modulator state may clip or reset.

A patch release that changes no arithmetic is compared byte for byte instead
(`tools/quality/identity.sh`: 111 conversions with both builds).

Every other figure on this page was measured once, on the date and version its section names. The converted
bytes at the default settings have not changed since: each release from 0.1.1 to 0.4.2 states in its
[changelog](../CHANGELOG.md) that its output equals the release before it, and tests compare the output with
stored hashes. The first exceptions are in 0.5.0: DSD64, DSD128 and DSD256 output at the defaults ([Decisions](#decisions)).

## Noise and distortion at DSD64, DSD128 and DSD256

Measured on 24 November 2026 with the conversion code of 0.1.0, by `tools/measure_suite.py` (it needs Python
with NumPy and SciPy). The output is decimated to 352.8 kHz and analysed with one FFT of 2^20 points. Levels are
dB re 0 dB SACD. This analysis reads no more than about 168 dB below the tone, so the DSD256 rows near that
value are lower bounds.

The summary, 1 kHz tone, order 6 (the default up to 0.4.2; at [DSD64](#the-dsd64-modulator-crfb-dsd64-h144),
[DSD128](#the-dsd128-modulator-crfb-dsd128-h144) and [DSD256](#the-dsd256-modulator-crfb-dsd256-h140) the default is now another
modulator with less noise):

| Output | Noise 20 Hz to 20 kHz, tone at −6 dB SACD | Noise 20 to 50 kHz | THD+N, tone at −6 dB SACD |
|---|--:|--:|--:|
| DSD64 | −121.0 dB SACD | −47.9 dB SACD | −114.7 dB |
| DSD128 | −159.9 dB SACD | −87.5 dB SACD | −153.5 dB |
| DSD256 | below −174 dB SACD (analysis floor) | −126.6 dB SACD | −168.2 dB (analysis floor) |

These rows are for a 64-bit float PCM source at 352.8 kHz converted with `--gain 0`, so the level is the level
at the modulator. At the default gain of −6 dB the tone is 6 dB lower and the noise is the same.

With a DSD64 source, the source's own noise sets the result: a DSD64 tone at −6 dB SACD with −129.0 dB SACD of
noise in the audio band comes out at DSD128 and DSD256 with −135.0 dB SACD, which is the same noise after the
default gain of −6 dB.

![In-band noise against modulator order](assets/measurements/noise-vs-order.svg)

![Noise above the audio band by output rate, order 6](assets/measurements/ultrasonic-dsdup-o6.svg)

The two charts are from the same date and version, measured through a separate reference decoder.

### Level sweep, 1 kHz, 64-bit float PCM source, `--gain 0`

<!-- suite:levels -->
| Level (dB SACD) | Output rate | Order | Level out (dB SACD) | SNR 20k (dB) | THD+N (dB) | Noise 20-20k (dB SACD) | 20-50k (dB SACD) | 50-100k (dB SACD) |
|---|---|---|---|---|---|---|---|---|
| 0 | DSD64 | 6 | 0.0 | 121.4 | -121.0 | -121.3 | -48.5 | -22.5 |
| -6 | DSD64 | 6 | -6.0 | 115.0 | -114.7 | -121.0 | -47.9 | -22.1 |
| -20 | DSD64 | 6 | -20.0 | 101.6 | -101.3 | -121.6 | -47.6 | -23.8 |
| -60 | DSD64 | 6 | -60.0 | 60.9 | -60.6 | -120.9 | -48.9 | -22.7 |
| -120 | DSD64 | 6 | -119.9 | 0.1 | -0.1 | -120.0 | -47.3 | -20.5 |
| -6 | DSD64 | 5 | -6.0 | 107.2 | -106.8 | -113.2 | -53.2 | -24.6 |
| -6 | DSD64 | 7 | -6.0 | 123.0 | -122.4 | -129.0 | -42.9 | -20.6 |
| -6 | DSD64 | 8 | -6.0 | 128.2 | -128.0 | -134.2 | -35.1 | -19.9 |
| 0 | DSD128 | 6 | 0.0 | 159.8 | -159.3 | -159.8 | -87.9 | -46.9 |
| -6 | DSD128 | 6 | -6.0 | 153.9 | -153.5 | -159.9 | -87.5 | -46.4 |
| -20 | DSD128 | 6 | -20.0 | 140.5 | -140.2 | -160.5 | -87.9 | -46.0 |
| -60 | DSD128 | 6 | -60.0 | 102.2 | -99.1 | -162.2 | -91.0 | -49.8 |
| -120 | DSD128 | 6 | -120.0 | 48.7 | -48.7 | -168.7 | -96.8 | -55.1 |
| -6 | DSD128 | 5 | -6.0 | 140.1 | -139.4 | -146.1 | -86.5 | -51.9 |
| -6 | DSD128 | 7 | -6.0 | 165.1 | -164.5 | -171.1 | -88.5 | -41.0 |
| 0 | DSD256 | 6 | -0.0 | 168.2 | -168.2 | -168.2 | -127.0 | -86.4 |
| -6 | DSD256 | 6 | -6.0 | 168.2 | -168.2 | -174.2 | -126.6 | -86.0 |
| -20 | DSD256 | 6 | -20.0 | 167.9 | -167.9 | -187.9 | -127.0 | -86.1 |
| -60 | DSD256 | 6 | -60.0 | 139.5 | -135.7 | -199.5 | -128.9 | -88.9 |
| -120 | DSD256 | 6 | -120.0 | 87.4 | -87.4 | -207.4 | -135.9 | -95.3 |
| -6 | DSD256 | 5 | -6.0 | 167.0 | -166.7 | -173.0 | -119.6 | -85.1 |
| -6 | DSD256 | 7 | -6.0 | 168.2 | -168.2 | -174.2 | -133.6 | -86.6 |
| -6 | DSD256 | 8 | -6.0 | 168.2 | -168.2 | -174.2 | -137.7 | -84.5 |

Produced by `python tools/measure_suite.py --only levels`.
<!-- /suite -->

### Intermodulation, 19 + 20 kHz, each tone at −6.02 dB SACD

<!-- suite:ccif -->
| Output rate | Order | d2, 1 kHz (dB re one tone) | d3, 18 + 21 kHz (dB re one tone) |
|---|---|---|---|
| DSD64 | 6 | -139.5 dB | -111.1 dB |
| DSD64 | 7 | -154.8 dB | -116.7 dB |
| DSD128 | 6 | -185.9 dB | -146.9 dB |
| DSD128 | 7 | -206.9 dB | -158.1 dB |
| DSD256 | 6 | -229.0 dB | -183.1 dB |
| DSD256 | 7 | -242.4 dB | -200.7 dB |

Produced by `python tools/measure_suite.py --only ccif`.
<!-- /suite -->

### Idle tones: silence and DC

<!-- suite:idle -->
| Input (dB SACD) | Output rate | Order | Dither | Strongest line 20-20k | at | Noise 20-20k |
|---|---|---|---|---|---|---|
| silence | DSD128 | 6 | no | -187.1 dB SACD | 213 Hz | -168.5 dB SACD |
| silence | DSD256 | 6 | no | -219.2 dB SACD | 24 Hz | -208.2 dB SACD |
| DC -40 dB | DSD128 | 6 | no | -182.3 dB SACD | 19927 Hz | -161.6 dB SACD |
| DC -40 dB | DSD256 | 6 | no | -220.8 dB SACD | 19998 Hz | -200.9 dB SACD |
| DC -60 dB | DSD128 | 6 | no | -159.4 dB SACD | 2821 Hz | -156.7 dB SACD |
| DC -60 dB | DSD128 | 6 | yes | -159.4 dB SACD | 2825 Hz | -154.6 dB SACD |
| DC -60 dB | DSD256 | 6 | no | -201.6 dB SACD | 16933 Hz | -195.7 dB SACD |
| DC -60 dB | DSD256 | 6 | yes | -190.9 dB SACD | 15230 Hz | -161.7 dB SACD |
| DC -80 dB | DSD128 | 6 | no | -154.9 dB SACD | 284 Hz | -153.6 dB SACD |
| DC -80 dB | DSD256 | 6 | no | -191.3 dB SACD | 563 Hz | -190.3 dB SACD |

Produced by `python tools/measure_suite.py --only idle`.
<!-- /suite -->

A DC offset gives a line at the output rate times the DC level (2.8 kHz at DSD128 for DC at −60 dB). `--dither`
does not remove it at DSD128, and its own noise is above the noise without dither.

### Overload, 1 kHz, DSD256

<!-- suite:overload -->
| Level (dB SACD), DSD256 output | Order, limit | Limited | Clipped-state samples | Resets | THD+N (dB) |
|---|---|---|---|---|---|
| +0 dB | 6, 0.51 | 0 | 0 | 0 | -168.2 |
| +1 dB | 6, 0.51 | 10500560 | 0 | 0 | -28.4 |
| +2 dB | 6, 0.51 | 15304080 | 0 | 0 | -21.4 |
| +3 dB | 6, 0.51 | 18668720 | 0 | 0 | -17.9 |
| +4 dB | 6, 0.51 | 21298960 | 0 | 0 | -15.7 |
| +6 dB | 6, 0.51 | 25272880 | 0 | 0 | -12.9 |

Produced by `python tools/measure_suite.py --only overload`.
<!-- /suite -->

The input is limited above +0.17 dB SACD (the default limit, 0.51). The modulator clipped no state up to
+6 dB SACD; the THD+N above 0 dB SACD is that of the limiting.

With `--limit 0.6` a tone at +1 dB SACD still reads −168.2 dB, and one at +2 dB SACD reads −35.0 dB. A higher
limit lets more through to the modulator, and the stability results on this page hold at the default only.

### DSD64 input filter

The default first stage for DSD64 input is a 140 dB filter. The `--cutoff` filters have a 105 dB stop band and
let some of the DSD64 source's ultrasonic noise fold into the audio band: with a source at −6 dB SACD and
DSD256 output, the noise from 20 Hz to 20 kHz reads −135.0 dB SACD with the default, −126.7 with `--cutoff 30`
or `40` and −121.1 with `--cutoff wide`.

## DSD512 and DSD1024

Order 6, the default, and orders 7 and 8 meet every limit of audioproof's check at DSD512 and DSD1024. **Order 5
misses one limit at DSD512: at the default gain its dynamic range from 20 Hz to 100 kHz is 109.0 dB, and the
limit is 114 dB.** With `--gain 0` it is 114.7 dB and meets the limit. The noise that costs the margin lies
between 50 and 100 kHz; in the audio band order 5 is far inside the limits, and at DSD1024 it meets all of them.
At DSD512, use order 6 or higher.

Measured on 23 December 2026 on Linux x86_64 with dsd-measure 0.1.4 (the earlier name of audioproof), command
`modcheck` in its full form, at the default settings from PCM. The converter was commit `dcb01ec`, whose output
at these settings equals 0.2.0. Every figure is read at the level of the input. At the default settings the output is 6 dB quieter than the source: full scale of a PCM file becomes −6 dB SACD, and DSD input comes out 6 dB lower than it went in.
Counted in dBFS, from 100 % modulation, full scale of a PCM file is therefore at −12.02 dBFS: 6.02 dB because
0 dB SACD is 50 % modulation, and 6 dB of default gain. DSD input is lowered by the 6 dB of gain only. Noise, quiet tones and dynamic range are given as if that were added back; in the output itself the
noise is lower by that amount, and so is the music.

Until 24 December 2026 the pages of this project gave noise, quiet tones and dynamic range at the level of the
output, 12.02 dB better, and said that every order meets every limit. The correction was measured on that day
with audioproof (commit `9a7e011`) for orders 5 to 8. Distortion and intermodulation figures are ratios and did
not change, nor did a converted file.

The limits in the next table apply at DSD512 and DSD1024 only. The DSD256 column is there to compare, and
two of its rows are outside the limits.

| Figure, order 6 | Limit | DSD256 | DSD512 | DSD1024 |
|---|--:|--:|--:|--:|
| Noise 20 Hz to 20 kHz, silence | at most −140 dBFS | −170.8 | −179.8 | −180.5 |
| Noise 20 Hz to 100 kHz, silence | at most −120 dBFS | −89.8 | −128.8 | −167.2 |
| Dynamic range 20 Hz to 20 kHz | at least 134 dB | 165.2 | 173.6 | 165.2 |
| Dynamic range 20 Hz to 100 kHz | at least 114 dB | 76.7 | 115.9 | 153.2 |
| THD+N, 1 kHz at 0 dB SACD input | at most −130 dB | −167.2 | −177.1 | −173.1 |
| THD+N, 1 kHz at +3.1 dB SACD input | at most −125 dB | −170.7 | −180.4 | −176.6 |
| IMD, 19 + 20 kHz | at most −125 dB | −176.6 | −190.9 | −189.6 |
| Largest tone, input at −100 dB SACD with DC | at most −140 dBFS | −173.9 | −177.7 | −168.7 |
| Dynamic range lost 0.5 s after a full-scale burst | at most 3 dB | −0.4 | −1.2 | 2.6 |

The dynamic range up to 100 kHz, by order:

| Dynamic range 20 Hz to 100 kHz, dB (limit: at least 114) | Order 5 | Order 6 | Order 7 | Order 8 |
|---|--:|--:|--:|--:|
| DSD512, audioproof | 109.0 | 115.9 | 122.7 | 125.6 |
| DSD512, by hand | 109.0 | 115.8 | 122.5 | 125.7 |
| DSD1024, audioproof | 141.5 | 153.2 | 161.6 | 164.2 |
| DSD1024, by hand | 141.5 | 153.4 | 166.1 | 175.6 |

The rows "by hand" were calculated without audioproof on 24 December 2026, because the level of the input is a
matter of definition: a 1 kHz tone at −60 dB SACD in a 64-bit file, converted at the defaults, one windowed FFT
of 2^25 raw output bits (2^26 at DSD1024), and a sum over the band without the tone. Up to about 155 dB the two
ways agree within 0.3 dB. Above that, audioproof reads less than the bits hold with these test files: it stops
at about 175 dB at DSD512 and at 165 to 169 dB at DSD1024.

What the figures show:

- The gain of DSD512 and DSD1024 over DSD256 is mostly above the audio band. Inside the band all three are far
  below the noise of any source.
- Two rows are worse at DSD1024 than at DSD256, both inside the limits: the largest tone with a very quiet input,
  and the dynamic range after a full-scale burst (order 7 has the least room there: 2.9 dB, limit 3 dB).
- From DSD64 input, order 6 adds nothing that the check can see to the noise of the source at any rate.
- The `second-order` modulator does not meet the limits (for example THD+N −107.6 dB at DSD512).

Not covered: music (the signals are generated), and ARM (the figures are from x86_64; the stored hashes of both
rates are also checked on Linux and macOS arm64).

**Stability.** On 23 December 2026 the 60 s signal set ran on every order at both rates, at the default gain and
3 dB louder: 976 conversions, no clipped modulator state and no reset. The 1.5 s version of the set runs with the
tests of every change (`crates/dsd-upsample/tests/stability.rs`).

## The DSD64 modulator `crfb-dsd64-h144`

This modulator is for DSD64 output only, and since 0.5.0 it is the command's default there. It has
the structure of the `crfb` modulator, a fixed order of 7, noise-shaping zeros from 0 to 20 kHz, and a noise transfer
function whose largest gain (H_inf) is 1.44, where order 6 has 1.36. Its table is
`crates/dsd-dsp/src/dsd64_h144_table.rs`, calculated by `tools/modulator/design.py`. Any other output rate is refused.

Measured with audioproof's `modcheck` from PCM at the eight input rates from 44.1 to 384 kHz, at the default gain
of −6 dB, on 27 and 28 December 2026 (0.4.2 plus this modulator). SoX-DSD's `sdm-8` went through the same check at 44.1 kHz:

| Figure | `crfb-dsd64-h144` | `crfb`, order 6 (default up to 0.4.2) | SoX-DSD `sdm-8` |
|---|--:|--:|--:|
| Dynamic range 20 Hz to 20 kHz | 132.1 to 132.2 dB | 107.8 to 108.2 dB | 133 dB |
| THD+N, 1 kHz at 0 dB | −125.6 to −125.9 dB | −108.8 to −109.1 dB | −129 dB |
| Largest idle tone, 20 Hz to 20 kHz (limit −140 dBFS) | −171.8 to −172.2 dBFS | −118.2 dBFS | −150 dBFS |
| Noise 20 to 50 kHz | −59.0 dBFS | −47.2 dBFS | −55 dBFS |
| Noise 20 to 100 kHz | −32.2 dBFS | −20.5 dBFS | −28.4 dBFS |
| Noise 100 kHz to 1 MHz | +1.46 to +1.48 dBFS | −1.16 to −1.22 dBFS | +1.4 dBFS |
| Peak of a line during a slow DC ramp of 600 s | 12.7 to 13.1 dB | 17.9 to 18.0 dB | not measured |

What it costs against order 6: about 2.7 dB more noise above 100 kHz, and 1.04 to 1.13 times the processor time. The
median speed of five conversions of 60 s was 3 % lower from 44.1 kHz and 10 % lower from 96 kHz (on a shared machine).

**After an overload it takes longer to settle.** Half a second after a full-scale burst its dynamic range is 6.5 dB lower than without one,
where order 6 loses 0.4 dB. That leaves about 126 dB against 108 dB. audioproof's limit, made for DSD512 and above, is 3 dB. Measured on
1 January 2027 from 44.1 kHz.

**Stable within full scale.** With `--bound clip`, 66 legal signals at 48, 88.2, 96, 352.8 and 384 kHz
clipped no modulator state and caused no reset, at the default gain and 3 dB louder. Nor did tones of 1, 10 and
20 kHz at 0 dB SACD with `--gain 0`. `crates/dsd-upsample/tests/stability.rs` repeats this with every change,
with 1.5 s per signal in a release build and 0.2 s in a debug build.

**Over full scale the bound decides.** White noise and random signs at twice full scale, 60 s with each of 5 seeds,
at all eight input rates:

| `--bound` | Gain −6 dB | Gain −3 dB |
|---|---|---|
| `soft` | no clipped state, no reset | no clipped state, no reset |
| `hard` | 73 clipped samples and 1 reset at 176.4 kHz, 64 and 1 at 352.8 kHz, none at the other rates | 1246 and 12 at 176.4 kHz, 587 and 6 at 192 kHz, none at the other rates |
| `clip` | none up to 96 kHz; overloads from 176.4 to 384 kHz, up to 503,966 and 6111 (at 176.4 kHz) | none up to 96 kHz; overloads from 176.4 to 384 kHz, up to 1,915,101 and 23,453 (at 176.4 kHz) |

A second run on 30 December 2026 raised the gain further: −6, 0, +6 and +24 dB, at 44.1, 48, 88.2, 96, 176.4 and
352.8 kHz, 5 s each of the same noise (5 seeds), of sines and squares from 1 to 20 kHz, of steps and of DC, all at twice
full scale (`tools/modulator/dsd64_default.py CLI --only over`):

| Modulator and bound | 44.1 and 48 kHz | 88.2 and 96 kHz | 176.4 and 352.8 kHz |
|---|---|---|---|
| `crfb-dsd64-h144`, `soft` | no overload | no overload | no overload |
| `crfb-dsd64-h144`, `clip` | no overload | only at +24 dB | at every gain |
| `crfb`, order 6, `clip` | no overload | no overload | at 176.4 kHz only at +24 dB, at 352.8 kHz from +6 dB |

**So the default bound is `clip` from input at 44.1 and 48 kHz, and `soft` above.** `soft` everywhere would be
simpler, but it costs level. A 1 kHz sine clipped hard at full scale and converted with `--gain 0` came out
2.1 dB lower with `soft` than with `clip` from 44.1 and 48 kHz and 1.9 dB lower from 88.2 kHz. From 96 kHz up at most
two samples were above the limit, and the level was the same. Without a sample above the limit the two give the same bytes:
at the default gain that takes a true peak above +6 dBTP.

One case is known in which it overloads below the limit: random signs at 0.505 of full modulation, given to the
modulator directly at the DSD rate, past the converter's filters. No bound acts there. No PCM input tested did this.

The library and the C interface keep order 6 as their default at DSD64. The C interface has no setting for the bound yet
and always uses `clip`.

## The DSD128 modulator `crfb-dsd128-h144`

The same design for DSD128 output only, and since 0.5.0 the command's default there: order 7, zeros from
0 to 20 kHz, H_inf 1.44. Its table is `crates/dsd-dsp/src/dsd128_h144_table.rs`, calculated by
`tools/modulator/design.py`. Any other output rate is refused.

Measured on 30 December 2026 (0.4.2 plus this modulator), at the command's defaults, by audioproof's `modcheck` with
`--stop-band 220` from 44.1 kHz, 64-bit float PCM:

| Figure | `crfb-dsd128-h144` | `crfb`, order 6 (default up to 0.4.2) |
|---|--:|--:|
| Dynamic range 20 Hz to 20 kHz | 173.4 dB | 155.4 dB |
| Dynamic range 20 Hz to 50 kHz | 90.1 dB | 83.1 dB |
| Dynamic range 20 Hz to 100 kHz | 42.5 dB | 41.2 dB |
| THD+N, 1 kHz at 0 dB SACD | −170.6 dB | −147.7 dB |
| Intermodulation, 19 + 20 kHz | −164.9 dB | −139.5 dB |
| Noise 20 Hz to 20 kHz, silence | −183.9 dBFS | −162.5 dBFS |
| Noise 20 Hz to 50 kHz, silence | −98.5 dBFS | −91.2 dBFS |
| Noise 20 Hz to 100 kHz, silence | −50.0 dBFS | −49.1 dBFS |
| Noise 100 kHz to 1 MHz, silence | −7.8 dBFS | −7.5 dBFS |
| Dynamic range lost 0.5 s after a full-scale burst | 3.0 dB | 9.3 dB |

What it costs against order 6: with a tone, up to 1.2 dB more noise from 100 kHz to 1 MHz, and 1.06 to 1.08 times the
processor time (medians of 9 runs, one thread, from 44.1 and 96 kHz PCM and from DSD64). In the
speed test of 0.5.0 against 0.4.2 (2 January 2027, all threads, a quiet machine, from 44.1 kHz PCM and from DSD64) the median speed of
five conversions of 60 s was 8 to 9 % lower, so a conversion took 9 to 10 % longer.

**Stable, with the soft bound.** At twice full scale (white noise and random signs with 5 seeds, sines and squares from 1 to
20 kHz, steps, DC; 5 s each; gain −6, 0, +6 and +24 dB; 44.1, 48, 88.2, 96, 176.4 and 352.8 kHz) it clipped no
state and was never reset. With `--bound clip` it overloads on that input: from 352.8 kHz at every gain, from 176.4 kHz
from 0 dB, from 48 and 88.2 kHz from +6 dB, from 44.1 and 96 kHz at +24 dB. On input within full scale at the default gain
`clip` holds too. `crates/dsd-upsample/tests/stability.rs` repeats the tests within full scale and up to 9 dB louder with
every change.

**So the default bound is `soft` from every input rate.** What that costs in level is described for
[DSD64](#the-dsd64-modulator-crfb-dsd64-h144): a 1 kHz sine clipped hard at full scale and converted with `--gain 0` comes out 2.1 dB
lower from 44.1 kHz. A channel that never goes above the limit gives the same bytes with both.

The library and the C interface keep order 6 as their default at DSD128.

## The DSD256 modulator `crfb-dsd256-h140`

For DSD256 output only, and since 0.5.0 the command's default there: order 8, H_inf 1.40, three pairs of
noise-shaping zeros from 0 to 20 kHz and one at 90 kHz. That last pair is there for the noise above the audio band. The table is
`crates/dsd-dsp/src/dsd256_h140_table.rs`, calculated by `tools/modulator/design.py`. Any other output rate is refused.

Measured on 31 December 2026 (0.4.2 plus this modulator), at the command's defaults, by audioproof's `modcheck` with
`--stop-band 220` from 44.1 kHz, 64-bit float PCM:

| Figure | `crfb-dsd256-h140` | `crfb`, order 6 (default up to 0.4.2) |
|---|--:|--:|
| Dynamic range 20 Hz to 20 kHz | 192.7 dB | 183.7 dB |
| Dynamic range 20 Hz to 50 kHz | 125.5 dB | 116.9 dB |
| Dynamic range 20 Hz to 100 kHz | 97.9 dB | 76.3 dB |
| THD+N, 1 kHz at 0 dB SACD | −193.4 dB | −187.0 dB |
| Intermodulation, 19 + 20 kHz | −189.8 dB | −177.2 dB |
| Noise 20 Hz to 20 kHz, silence | −206.8 dBFS | −202.3 dBFS |
| Noise 20 Hz to 50 kHz, silence | −136.8 dBFS | −130.8 dBFS |
| Noise 20 Hz to 100 kHz, silence | −109.1 dBFS | −89.8 dBFS |
| Noise 100 kHz to 1 MHz, silence | −21.8 dBFS | −21.7 dBFS |
| Dynamic range lost 0.5 s after a full-scale burst | 1.2 dB | 0.4 dB |

**The gain is above the audio band.** In the band both modulators are far below any source file. The release comparison, with
audioproof's usual decoder, cannot tell them apart there: it reads a SINAD of 167 dB for both, and an A-weighted
noise floor of −171.4 instead of −172.7 dBFS, both near the floor of that measurement.

What it costs against order 6: with a tone, up to 1.8 dB more noise from 100 kHz to 1 MHz, and 1.10 to 1.11 times the
processor time (medians of 25 runs, one thread, from 44.1 and 96 kHz PCM and from DSD64). In the
speed test of 0.5.0 against 0.4.2 (2 January 2027, all threads, a quiet machine, from 44.1 kHz PCM and from DSD64) the median speed of
five conversions of 60 s was 14 to 16 % lower, so a conversion took 16 to 19 % longer.

**Stable, with the soft bound.** At twice full scale (white noise and random signs with 5 seeds, sines and squares from 1 to
20 kHz, steps, DC; 5 s each; gain −6, 0, +6 and +24 dB; 44.1, 48, 88.2, 96, 176.4 and 352.8 kHz) it clipped no
state and was never reset. With `--bound clip` it can overload on that input: from 352.8 kHz at 0 and +24 dB, from
176.4 kHz at +24 dB. On input within full scale at the default gain `clip` holds too.
`crates/dsd-upsample/tests/stability.rs` repeats the tests within full scale and up to 9 dB louder with every change.

**So the default bound is `soft` from every input rate**, as at [DSD128](#the-dsd128-modulator-crfb-dsd128-h144). A channel that never
goes above the limit gives the same bytes with both.

The library and the C interface keep order 6 as their default at DSD256.

## The DSD64 option `crfb-dsd64-o8`

An option for DSD64 output, never a default: less noise in the audio band, for more noise just above it. Order 8, zeros from
0 to 20 kHz, H_inf 1.42. Its table is `crates/dsd-dsp/src/dsd64_o8_table.rs`, calculated by `tools/modulator/design.py`. Any other
output rate is refused.

Measured on 31 December 2026 by audioproof's `modcheck` with `--stop-band 220` from 44.1 kHz, 64-bit float PCM, both with the
soft bound:

| Figure | `crfb-dsd64-o8` | `crfb-dsd64-h144` (default) |
|---|--:|--:|
| Dynamic range 20 Hz to 20 kHz | 137.5 dB | 132.1 dB |
| Dynamic range 20 Hz to 50 kHz | 37.5 dB | 45.8 dB |
| Dynamic range 20 Hz to 100 kHz | 16.0 dB | 19.1 dB |
| THD+N, 1 kHz at 0 dB SACD | −131.4 dB | −125.6 dB |
| Intermodulation, 19 + 20 kHz | −123.9 dB | −123.3 dB |
| Intermodulation, 60 Hz + 7 kHz | −134.2 dB | −138.2 dB |
| Noise 20 Hz to 20 kHz, silence | −144.6 dBFS | −139.5 dBFS |
| Noise 20 Hz to 50 kHz, silence | −43.7 dBFS | −53.0 dBFS |
| Noise 20 Hz to 100 kHz, silence | −23.9 dBFS | −26.2 dBFS |
| Noise 100 kHz to 1 MHz, silence | +1.5 dBFS | +1.5 dBFS |
| Largest spurious tone to 20 kHz, tone at −100 dB SACD with DC | −144.3 dBFS | −166.2 dBFS |
| Dynamic range lost 0.5 s after a full-scale burst | 6.4 dB | 6.5 dB |

With `--gain 0` a 1 kHz tone at 0 dB SACD reads 143.5 dB SINAD from 44.1 kHz, against 137.3 dB.

What it costs:

- **Noise from 20 to 50 kHz.** 7 dB more with a tone, 9 dB more in silence, up to 10 dB more in digital black between passages. In silence after 48 endings of a tone (the modulator alone) it is
  7 dB louder both at its loudest and in the median. From 50 to 100 kHz it is 1 to 2 dB louder as a rule, up to
  6 dB in digital black.
- **Time.** 3 to 4 % more for the whole conversion (medians of 9 runs, one thread, from 44.1 and 96 kHz, on a shared machine).

On 11 freely available passages of music the error in the audible band is 4.6 to 5.8 dB lower than with the default, 5.2 dB on
average. In their quiet parts there is 4.2 to 7.6 dB more from 20 to 50 kHz and 1.2 to 2.0 dB more from 50 to 100 kHz.

**Stable, with the soft bound.** At twice full scale (white noise and random signs with 5 seeds, sines and squares from 1 to
20 kHz, steps, DC; 5 s each; gain −6, 0, +6 and +24 dB; 44.1, 48, 88.2, 96, 176.4 and 352.8 kHz) it clipped no state and was never
reset. Nor did it on the signals within full scale and up to 9 dB louder of `crates/dsd-upsample/tests/stability.rs`, 60 s each.
With `--bound clip` it overloads sooner than the default: from 176.4 and 352.8 kHz at every gain, from 88.2 kHz from 0 dB and from
44.1, 48 and 96 kHz from +6 dB. On input within full scale at the default gain `clip` holds too. So the command uses `soft` with
it from every input rate. The C interface has no setting for the bound yet and always uses `clip`.

## The search modulator `search4-n9`

An option for DSD64 and DSD128 output, never a default: less noise up to 100 kHz for more than twice the time. A usual modulator decides
each bit at once. This one follows the 4 bit sequences with the smallest error so far and fixes a bit 60 samples later. That lets it hold a
stronger noise filter: order 9, seven zeros from 0 to 20 kHz and a zero pair at 85 kHz, H_inf 1.70 at DSD64 and 1.55 at DSD128. The
converter removes the delay. Any other output rate is refused.

### At DSD64

Measured on 31 December 2026 by audioproof's `modcheck` with `--stop-band 220` from 44.1 kHz, 64-bit float PCM, both with the
soft bound:

| Figure | `search4-n9` | `crfb-dsd64-h144` (default) |
|---|--:|--:|
| Dynamic range 20 Hz to 20 kHz | 134.6 dB | 132.1 dB |
| Dynamic range 20 Hz to 50 kHz | 52.2 dB | 45.8 dB |
| Dynamic range 20 Hz to 100 kHz | 23.2 dB | 19.1 dB |
| THD+N, 1 kHz at 0 dB SACD | −133.7 dB | −125.6 dB |
| Intermodulation, 19 + 20 kHz | −130.5 dB | −123.3 dB |
| Noise 20 Hz to 20 kHz, silence | −140.9 dBFS | −139.5 dBFS |
| Noise 20 Hz to 50 kHz, silence | −58.3 dBFS | −53.0 dBFS |
| Noise 20 Hz to 100 kHz, silence | −29.3 dBFS | −26.2 dBFS |
| Noise 100 kHz to 1 MHz, silence | +0.8 dBFS | +1.5 dBFS |
| Dynamic range lost 0.5 s after a full-scale burst | 0.9 dB | 6.5 dB |

On 11 freely available passages of music the error in the audible band is 7.1 to 10.5 dB lower, 8.1 dB on average. On 24 passages of the project's own list it is 7.4 to 9.4 dB lower.

What it costs:

- **Time.** 2.4 times that of the default from 44.1 kHz and 2.1 times from 96 kHz (whole conversion, medians of 7 runs, one
  thread, on a shared machine). The modulator alone takes 2.9 times as long.
- **Noise above 100 kHz.** Up to 1.4 dB more than the default with a tone, less in silence.

**Stable, with the soft bound.** At twice full scale (the signals, gains and rates of the second run
[above](#the-dsd64-modulator-crfb-dsd64-h144), with 5 seeds up to 88.2 kHz and 2 from 96 kHz) it clipped no state and was never reset. Nor
did it on the signals within full scale and up to 9 dB louder of `crates/dsd-upsample/tests/stability.rs`, 60 s each. With `--bound clip`,
input over full scale can overload it, so the command uses `soft` with it from every input rate. The C interface has no setting for the bound
yet and always uses `clip`.

The limits, written before the measurement, and every result are in the
[research notes](research/quality-directions.md#experiment-5-a-filter-made-for-a-search-at-dsd64).

### At DSD128

Here the gain is above the audio band. Measured in the same way on the same day:

| Figure | `search4-n9` | `crfb-dsd128-h144` (default) |
|---|--:|--:|
| Dynamic range 20 Hz to 20 kHz | 178.3 dB | 173.4 dB |
| Dynamic range 20 Hz to 50 kHz | 96.4 dB | 90.0 dB |
| Dynamic range 20 Hz to 100 kHz | 57.3 dB | 42.4 dB |
| THD+N, 1 kHz at 0 dB SACD | −177.6 dB | −170.8 dB |
| Intermodulation, 19 + 20 kHz | −174.6 dB | −170.0 dB |
| Noise 20 Hz to 20 kHz, silence | −185.4 dBFS | −183.9 dBFS |
| Noise 20 Hz to 50 kHz, silence | −103.0 dBFS | −98.5 dBFS |
| Noise 20 Hz to 100 kHz, silence | −63.8 dBFS | −50.0 dBFS |
| Noise 100 kHz to 1 MHz, silence | −8.0 dBFS | −7.8 dBFS |
| Dynamic range lost 0.5 s after a full-scale burst | 0.5 dB | 2.9 dB |

On the 11 free passages the noise from 50 to 100 kHz in quiet parts is 17.0 to 18.3 dB lower. The error in the audible band is 0.1 to 7.6 dB lower;
on loud music that is hardly anything. The default is already below what a 24-bit file holds there.

What it costs: 2.5 times the time of the default from 44.1 kHz and 2.3 times from 96 kHz (whole conversion, medians of 7 runs, one
thread), and with a tone up to 2.2 dB more noise from 100 kHz to 1 MHz.

With the soft bound it clipped no state and was never reset, within full scale, up to 9 dB louder and at twice full scale. What is said above about
`--bound clip` and the C interface holds here too. Limits and results:
[research notes](research/quality-directions.md#experiment-6-the-same-construction-at-dsd128).

## Next to SoX-DSD

One comparison, measured on 24 November 2026. Both converters got the same 32-bit integer WAV sources at
88.2 kHz, and both outputs went through the same reference decoder and analysis (`tools/measure/`). The tone is
1 kHz at 0 dB SACD in the output of both. dsd-upsample: the code of 0.1.0, order 6, `--gain 6.0206
--single-thread`. SoX-DSD: [mansr/sox](https://github.com/mansr/sox) at commit `0be259ea`, run as
`rate -v` and then `sdm -f sdm-8`, with its input raised by 6.02 dB to reach the same output level.

| | DSD64: dsd-upsample / SoX `sdm-8` | DSD128 | DSD256 |
|---|--:|--:|--:|
| SINAD, 1 kHz at 0 dB SACD (dB) | 121.1 / 140.7 | 159.8 / 190.9 | 191.0 / 197.7 (both read their source's noise) |
| Dynamic range, A-weighted (dB) | 123.0 / 145.3 | 159.0 / 193.9 | 192.4 / 200.0 |
| IMD, 19 + 20 kHz (dB) | −113.3 / −150.0 | −150.3 / −202.0 | −186.3 / −216.2 |
| 32-tone signal, distortion-free range (dB) | 126.3 / 151.0 | 163.1 / 158.8 | 196.8 / 158.8 |

SoX `sdm-8` reads less noise and distortion on the first three rows at every rate. dsd-upsample reads more
distortion-free range on the 32-tone signal at DSD128 and DSD256. In 60 s tones at 0 dB SACD (1, 10 and 20 kHz)
dsd-upsample clipped no modulator state at any rate, while `sdm-8` lost stability at DSD256 within 60 s. Only
one SoX-DSD build and one of its modulators is shown, and all figures come from this project's own analysis.

## Filter presets

The first ×2 stage at 44.1 kHz input, from `tools/gen_filters.py --report` (the committed tables, measured on a
dense FFT). Every table has a stop band of at least 137 dB and a pass-band ripple below 0.00001 dB.

| `--filter` | Taps | −3 dB (kHz) | Delay at 1 kHz (µs) | Delay at 20 kHz (µs) | Step: before the rise (%) | Step: overshoot (%) |
|---|--:|--:|--:|--:|--:|--:|
| `linear` | 399 | 20.88 | 2256.2 | 2256.2 | 7.893 | 7.893 |
| `minimum` | 440 | 21.02 | 65.2 | 519.1 | −0.013 | 23.476 |
| `apodizing` | 187 | 19.53 | 1054.4 | 1054.4 | 8.816 | 8.816 |
| `long` | 3247 | 21.91 | 18401.4 | 18401.4 | 6.971 | 6.971 |

The library removes each stage's delay at the output. These are figures of the filter tables. A whole
conversion with a preset other than `linear` has not been measured with audioproof yet.

## 48 kHz-family input

Measured on 24 November 2026 with the code of 0.1.0 (`tools/measure_resample.py`). A 1 kHz tone from 48, 96, 192
and 384 kHz reads the same SINAD as from 44.1, 88.2, 176.4 and 352.8 kHz within ±0.4 dB at DSD64, DSD128 and
DSD256 (for example 157.1 against 156.9 dB at DSD128 from 48 and 44.1 kHz, tone at −3 dB SACD). The four
44.1 kHz-family rates differ from each other by up to 0.5 dB, so this is the scatter of the measurement. Tones
in the stop band of the rate change (from 22.05 kHz at 48 kHz input) and their aliases are not visible above the
noise of a DSD256 output.

## Speed

Each figure is seconds of audio divided by the wall-clock time of the whole command, files included.

Measured on 24 November 2026 with the code of 0.1.0 on an Intel Core i9-13900H (20 logical CPUs), Fedora 44,
release build for generic x86-64, 60 s of 24-bit music-like signal, best of 5 runs:

| Input | Output | Stereo, default threads | Stereo, `--single-thread` | 5.1, default threads |
|---|---|--:|--:|--:|
| DSD64 DSF | DSD128 | 17.2 | 6.1 | 12.2 |
| DSD64 DSF | DSD256 | 8.6 | 3.3 | 6.8 |
| 44.1 kHz PCM | DSD64 | 34.1 | 12.7 | 26.9 |
| 44.1 kHz PCM | DSD128 | 17.2 | 6.5 | 14.0 |
| 44.1 kHz PCM | DSD256 | 8.6 | 3.3 | 6.8 |

Measured on 13 December 2026 with a build of that day on an AMD Ryzen 9 5950X (8 threads available), 30 s of
stereo, best of 3 runs (`tools/speed/baseline.sh`):

| Input | Output | Default threads | `--single-thread` | Peak memory, default threads |
|---|---|--:|--:|--:|
| DSD64 DSF | DSD512 | 5.31 | 2.11 | 74 MB |
| DSD64 DSF | DSD1024 | 2.72 | 1.09 | 142 MB |
| 176.4 kHz PCM | DSD512 | 5.13 | 2.14 | 95 MB |
| 176.4 kHz PCM | DSD1024 | 2.66 | 1.09 | 178 MB |

One channel on one thread, without reading and writing files, ran at 3.08 times real time at DSD512 and 1.58
at DSD1024 on the same machine and day; the modulator takes about 70 % of that time.

The output rate sets the speed: each step up halves it, because the modulator runs at the output rate and one
channel cannot be split over threads. The input format hardly matters. Batch mode uses a large machine: eight
stereo files from DSD64 to DSD256 ran at 26.1 times real time with the default `--jobs` on the i9-13900H.

On a small ARM board (aarch64, 6 cores, 7 GiB of memory), in the test of the candidate v0.3.1-rc2, 30 s of
stereo DSD64 took 19.8 s to DSD256 (1.5 times real time) and 36.3 s to DSD512 (0.8 times real time, too slow to
convert while playing). DSD1024 is not measured on ARM.

With `--room` (Ryzen 9 5950X, 10 threads, 176.4 kHz stereo to DSD256, a 65536-tap filter; the date was not
recorded): 6.6 times real time without the filter, 5.6 with a filter at 176.4 kHz and 2.8 with one at 352.8 kHz
(`tools/speed/room_speed.sh`).

## Memory and long runs

Peak resident memory of one conversion, measured on 24 December 2026 with 0.3.0-rc6 on Linux x86_64:

| Input | Channels | Output | 1 minute | 10 minutes |
|---|--:|---|--:|--:|
| 192 kHz PCM | 2 | DSD256 | 55 MiB | 56 MiB |
| 192 kHz PCM | 2 | DSD512 | 103 MiB | 104 MiB |
| DSD64 | 2 | DSD256 | 43 MiB | 43 MiB |
| DSD64 | 2 | DSD512 | 76 MiB | 76 MiB |
| 192 kHz PCM | 6 | DSD512 | 298 MiB | 300 MiB |

Memory depends on the input format, the channel count and the output rate, not on the length. A test
(`mem_length`) compares the peak heap of a short and a longer signal with every change.

For a program that keeps the library loaded: 1,200 conversions in one process left the thread count at its
start value. The memory that is allocated and not freed, counted by the test, was the same to the byte in
the second and the last quarter of the run (candidate v0.4.0-rc1; `SOAK_N=1200 cargo test --release --test soak`). The C interface
showed no leak under AddressSanitizer (`tools/c-leak.sh 300`). Short versions of both run with every change.

## The same bytes on every system

Within one release, the same input and settings give the same output bytes on every system, with any number of
threads and in debug and release builds. Tests compare fixed conversions with stored SHA-256 hashes. Where they
run:

- with every change: on Linux x86_64, on our own test machines;
- every night: on GitHub's machines with Linux x86_64 and arm64, macOS 15 (arm64) and Windows Server 2025 (x64);
- for every release: on the machine that builds each archive (Linux x86_64 and arm64, macOS 26 arm64, Windows
  Server 2025), before the archive is packed.

The Intel half of the macOS archive is built but not run. Between releases the output may change; the changelog
lists each such change with its measured effect.

## How it works

1. **To PCM at 352.8 kHz.** DSD input is filtered and decimated (DSD64 by a 140 dB Kaiser filter, flat to
   30 kHz). PCM at 44.1, 88.2 or 176.4 kHz passes a steep ×2 stage, which is the reconstruction filter of the
   source and the stage that `--filter` changes, and then half-band ×2 stages. PCM at 48, 96, 192 or 384 kHz is
   first changed in rate by exactly 147/160 to the 44.1 kHz family, with one fixed filter of 58,241 taps (stop
   band −244.6 dB).
2. **Gain and limit.** The gain is applied (−6 dB by default). More half-band ×2 stages bring the signal to the
   output rate. Then come the optional dither and a hard limit at 0.51 of full modulation (`--bound` chooses
   another way to hold loud input; the defaults at [DSD128](#the-dsd128-modulator-crfb-dsd128-h144) and [DSD256](#the-dsd256-modulator-crfb-dsd256-h140) use one of them, and so does
   the [DSD64 default](#the-dsd64-modulator-crfb-dsd64-h144) above 48 kHz input). A room-correction filter, if given, is applied to the PCM signal before this, at the filter's own rate.
3. **Modulator.** A one-bit sigma-delta modulator of order 5 to 8 turns the signal into DSD. Its noise-shaping
   zeros lie from 0 to 20 kHz. If its states overload, they are clipped, and after a run of clipped samples
   it is reset; the report counts both. With this modulator no accepted setting did either on the test signals.

Each stage has a whole-sample delay at the output rate, and the converter removes it, so the output starts at
the same instant as the input and has exactly `input samples × output rate / input rate` samples.

**Why the bytes are the same everywhere.** Every filter and modulator coefficient is a table in the source
code, stored as exact bit patterns. The arithmetic is 64-bit floating point in a fixed order, without fused
multiply-add and without CPU-specific code. Nothing is computed with the system's maths library at run time.
Each channel is converted on its own, so threads do not change the result.

File reading and writing, and the DSD64 filters behind `--cutoff` and PCM output, come from
[dsd2pcm](https://github.com/dsd-toolbox/dsd2pcm-rs).

### Decisions

- **Default gain −6 dB for DSD output.** The limit cannot go above 0.51, where the modulators stay stable, so
  the gain is the headroom. At −6 dB, PCM with true peaks up to +6 dBTP and DSD up to 100 % modulation are not
  limited. The cost against −3 dB is 3.0 to 3.6 dB of SINAD with a PCM source (192.2 instead of 195.8 dB at
  DSD256, 1 kHz at 0 dBFS, 64-bit float source), and an output 6 dB below the source.
- **Default order 6, limit 0.51, noise-shaping zeros in the audio band.** Order 6 with these tables was the
  highest setting at which no modulator state clipped on 29 legal and 10 too-loud signals in 60 s runs at every
  rate. Orders 7 and 8 have less noise in the band and can overload on input above full scale.
- **At DSD64 the command's default is `crfb-dsd64-h144`** (since 0.5.0). Order 6 was more careful there than it had to
  be: it has about 24 dB less dynamic range, more noise up to 100 kHz, and an idle tone at −118 dBFS where
  the check allows −140 dBFS. The new default stays clean on every test signal because loud input from above 48 kHz goes
  through the soft bound. An `--order` or `--limit` keeps `crfb`, and `--order 6` gives the earlier bytes.
- **At DSD128 the command's default is `crfb-dsd128-h144`** (since 0.5.0). It has less noise than order 6 in the audio band
  and also from 20 to 100 kHz, and it met every limit that was written down before the first measurement
  ([limits and results](research/quality-directions.md#experiment-4-a-better-noise-filter-at-dsd128)). `--order 7` was no
  such gain: its table has H_inf 1.36 and 5 dB more noise from 50 to 100 kHz than order 6. The noise of order 6 in the
  audio band was already below that of any 24-bit source. The new default always uses the soft bound. An `--order` or
  `--limit` keeps `crfb`, and `--order 6` gives the earlier bytes.
- **At DSD256 the command's default is `crfb-dsd256-h140`** (since 0.5.0). Order 6 was already below any source file in the
  audio band, so what was left to gain is the noise above it: about 23 dB less from 22 to 96 kHz with a tone. It met every limit that was
  written down before the first measurement
  ([limits and results](research/quality-directions.md#experiment-7-less-noise-above-the-audio-band-at-dsd256)). Order 7 with the same
  zero pair did not: it added up to 4.6 dB of error in the audio band on quiet music. The new default always uses the soft bound. An
  `--order` or `--limit` keeps `crfb`, and `--order 6` gives the earlier bytes.
- **How much noise above the audio band a DSD64 default may have.** In each of the bands 20 to 50 kHz, 50 to 100 kHz
  and 100 kHz to 1 MHz, at most 1 dB more than SoX-DSD's `sdm-8` on the same input at the same level, both on
  silence and on white noise and random signs at twice full scale. The earlier rule allowed 1 dB more than our own
  order 6. It refused SoX-DSD itself, which has about 2.6 dB more above 100 kHz, and let a modulator pass that is 8 dB
  louder than SoX-DSD from 20 to 50 kHz. From 176.4 kHz, `sdm-8` does not stay stable on that loud noise and cannot be
  the reference: there the loud part compares with our order 6. The rule is for DSD64 only.

  | Input, largest of two seeds (dBFS) | Modulator | 20 to 50 kHz | 50 to 100 kHz | 100 kHz to 1 MHz |
  |---|---|--:|--:|--:|
  | Silence, 44.1 kHz | `crfb-dsd64-h144` | −65.0 | −38.2 | +1.5 |
  | | SoX-DSD `sdm-8` | −60.8 | −34.5 | +1.4 |
  | | order 6 (fails) | −53.2 | −26.6 | −1.6 |
  | White noise, 44.1 kHz | `crfb-dsd64-h144`, `clip` | −21.6 | −25.2 | −0.9 |
  | | SoX-DSD `sdm-8` | −21.3 | −23.6 | −0.8 |
  | | order 6 | −21.6 | −28.2 | −1.1 |
  | White noise, 96 kHz | `crfb-dsd64-h144`, `soft` | −17.4 | −25.2 | −1.0 |
  | | SoX-DSD `sdm-8` | −10.8 | −23.2 | −0.8 |
  | | order 6 | −11.4 | −27.8 | −1.2 |
  | White noise, 176.4 kHz | `crfb-dsd64-h144`, `soft` | −19.9 | −17.3 | −1.0 |
  | | order 6 | −12.5 | −12.1 | −1.1 |

  Random signs, and noise at 48, 88.2 and 352.8 kHz, meet the rule too; 192 and 384 kHz were not measured for it.
  Measured on 30 December 2026 from the bit stream itself, 3 s per signal, by `tools/modulator/dsd64_default.py CLI --sox SOX --only idle,hot --seconds 3`
  (`tools/measure/build-sox-dsd.sh` builds the pinned SoX-DSD). audioproof reads the first two bands on silence about
  6 dB higher, at the level of the input.
- **A setting that overloads on legal input is refused, not offered with a warning.** Order 8 at DSD128 clipped
  states on one legal signal, so DSD128 accepts orders 5 to 7.
- **48 kHz-family input goes through an exact 147/160 rate change.** It is exact in time and gives the same
  bytes everywhere, which an asynchronous rate change does not.

## Known limits

- **Dynamic range at DSD128 with order 6 depends on what came before.** Under a tone at −60 to −80 dB SACD the noise sits at
  one of two levels about 10 dB apart (A-weighted dynamic range about 162 dB, or 148 to 153 dB), and it can move
  from one to the other within seconds. DSD64 and DSD256 vary by less than 1 dB.
- **Not measured:** complete albums at DSD512 and DSD1024; a whole conversion with the `minimum`, `apodizing`
  and `long` filters; listening tests. The figures are from x86_64; other systems give the same bytes.
- **Not checked by an outside tool.** The figures of 24 November 2026 come from this repository's own analysis
  code. The release checks use audioproof, a sister project.

## Measure it yourself

On Linux, with Rust and Python 3.11 or later, from the repository:

```sh
cargo build --release --locked -p dsd-upsample-cli
tools/quality/build-audioproof.sh target/audioproof
```

The second command builds the pinned audioproof and prints the path of the program. Put its folder on your
`PATH`. Then the check of DSD512 and DSD1024:

```sh
tools/quality/modcheck.py target/release/dsd-upsample --out target/quality/modcheck
```

It ends with status 0 when every case is as expected. `tools/quality-compare.sh OLD-CLI NEW-CLI VERSION`
compares two builds and writes `docs/quality/VERSION.md`; its status is 0 without a regression, 1 with one and
2 when the run failed.
The tables with a "Produced by" line come from `tools/measure_suite.py`, which needs the Python packages in
`tools/requirements.txt`.

To judge a change of the modulator on real music, two builds are measured on the same passages, chosen by
measurement: [`tools/passages`](../tools/passages/README.md). A set of free recordings comes with it, so that anybody
can repeat the test.

## See also

- [User guide](user-guide.md): what the report after each conversion means
- [Options](options.md): `--order`, `--modulator`, `--gain`, `--limit`, `--bound`, `--filter`, `--cutoff`, `--dither`
- [Research: how the converter can get better](research/quality-directions.md): look-ahead, word length, next steps
- [CONTRIBUTING](../CONTRIBUTING.md): which tests run when
