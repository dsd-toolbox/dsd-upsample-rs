# Research: how the converter can get better

Status: research. Three results are in the converter: the defaults at DSD128 (experiment 4) and DSD256 (experiment 7), and the option `search4-n9` at DSD64 and DSD128 (experiments 5 and 6). Measured on 30 December 2026 on Linux x86_64 with the
modulator alone, unless a line says otherwise. This is a first part; [what is left](#what-is-left) is at the end.

In short:

- **Look-ahead gives 3 to 5 dB at DSD64, but it is no safety net.** No variant met all five limits that were set
  before the first measurement. The one that every variant failed is stability under the harshest signals.
- **Look-ahead that keeps the 8 cheapest paths gives 5 dB and stands overload much better,** but a file that starts with
  silence gets 2.7 dB more noise from 20 to 100 kHz. The limit was 1 dB, so it is not an option of the converter.
- **A second trial, in the converter itself, came to the same end.** Silence after music is quieter with look-ahead on
  average, but in about one case of three it is up to 2.7 dB louder.
- **At DSD128 a better noise filter costs almost nothing.** Order 7 with H_inf 1.44 has less noise than order 6 in every band
  up to 100 kHz and is stable behind the soft bound. It is the new default there.
- **A noise filter made for the search changes that at DSD64.** Order 9 with 4 paths has 7 dB more SINAD and 9 to 15 dB less
  noise from 20 to 100 kHz with a tone, and holds behind the soft bound. It takes 2.9 times the modulator time and is an option.
- **At DSD128 the same construction takes 16 to 18 dB off the noise from 50 to 100 kHz** with a tone, for 2.8 times the modulator time. The
  audio band hardly changes. It is an option there too.
- **At DSD256 one pair of zeros at 90 kHz takes 21 to 26 dB off the noise from 22 to 96 kHz.** With order 7 it costs up to 4.6 dB in
  the audio band on quiet music, which misses a limit set beforehand. With order 8 it costs nothing there and about 11 % more time. That is
  the new default there (experiment 7).
- **At DSD64 the modulator is the weak point. At DSD256 the source file is.** More decibels are worth work at
  DSD64 first.
- **64-bit arithmetic is needed in the modulator from DSD128 up,** and nothing longer helps.
- **One conversion has three published SINAD figures, 6 dB apart,** because the test tones have three levels.

Levels: 0 dB SACD is 50 % modulation, −6.02 dBFS. "Noise" is 20 Hz to 20 kHz if no band is named.

## Our own figures first

The noise of the default (order 6) at DSD64 is about −127 dBFS whatever the tone. SINAD is the distance from the
tone to it, so it follows the level of the tone in the output:

| Tone in the output | Where this level is used | DSD64 | DSD128 |
|---|---|--:|--:|
| −6 dBFS | tables with `--gain 0`, tone at 0 dB SACD | 121 dB | 160 dB |
| −12 dBFS | the same tone at the default gain of −6 dB | 115 dB | 153 to 154 dB |
| −18 dBFS | audioproof `modcheck`: PCM tone at −6 dBFS, default gain | 109 dB | |

Two converters can be compared only with the tone at the same level **in the output**. A figure without that level
cannot be compared with anything.

**What the analysis can read.** The table of 24 November in [Measured quality](../quality.md) stops at about 168 dB,
so its DSD256 rows are lower bounds. The analysis used here takes one FFT of the raw bits, with a Kaiser window
and no decimation filter. It reads 268 dB for a tone that was never modulated, also with noise as strong as that of
a one-bit stream above 100 kHz. It gives 121.2, 159.8 and 198.5 dB for order 6 at DSD64, DSD128 and DSD256.

**Are we ahead of others?** Not shown at any rate. In the only comparison with one tool, SoX-DSD `sdm-8` has more
SINAD at DSD64 (140.7 against 121.1 dB), at DSD128 (190.9 against 159.8 dB) and at DSD256 (197.7 against 191.0 dB, where
both read the noise of their source) ([Next to SoX-DSD](../quality.md#next-to-sox-dsd)).

## 32 or 64 bits

The same modulator loop in three word lengths, 1 kHz at 0 dB SACD, SINAD in dB:

| Output, order | 32-bit float | 64-bit float (ours) | 80-bit float |
|---|--:|--:|--:|
| DSD64, 6 | 121.1 | 121.2 | 121.2 |
| DSD64, 7 | 128.8 | 128.6 | 128.6 |
| DSD128, 6 | 158.1 | 159.8 | 159.8 |
| DSD128, 7 | 161.8 | 173.3 | 173.3 |
| DSD256, 6 | 165.9 | 198.5 | 198.5 |
| DSD256, 7 | 165.9 | 217.7 | 217.6 |
| DSD512, 6 | 169.1 | 236.8 | 236.7 |
| DSD512, 7 | 169.1 | 260.4 | 260.3 |

A 32-bit loop would do at DSD64. It stops near 166 to 169 dB from DSD256 up. The last DSD512 row is within 8 dB of
what the analysis itself reads.

Rounding a full-scale 1 kHz tone to a file format, without dither, leaves this much noise:

| Format | 44.1 kHz | 352.8 kHz |
|---|--:|--:|
| 16-bit integer | −98.5 dBFS | −107.4 dBFS |
| 24-bit integer | −146.7 dBFS | −155.6 dBFS |
| 32-bit integer | −194.9 dBFS | −203.9 dBFS |
| 32-bit float | −154.2 dBFS | −163.3 dBFS |

In the output at default gain this noise is 12 dB lower. A 24-bit file at 44.1 kHz then has −159 dBFS. The
modulator (order 6) adds −127 dBFS at DSD64, −166 at DSD128 and −205 at DSD256. So a better modulator can show with a
24-bit file at DSD64, hardly at DSD128 and not at DSD256.

The resampler, the gain, the dither and the output were not measured in both word lengths.

## Experiment 1: look-ahead inside the bounded loop

The idea is Yohaku Craft's, published with a prototype in
[issue 24](https://github.com/dsd-toolbox/dsd-upsample-rs/issues/24): follow several possible bit sequences, add up the
squared quantiser error of each, and output the oldest bit of the cheapest one. Our [earlier trellis
note](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.3.0/docs/research/trellis.md) used the size of the states as
the cost and lost 6 to 9 dB.

**Control.** For the published design (order 5, H_inf 1.50) our own code reads 120.5 dB plain and 122.2, 123.7, 124.5
and 124.6 dB with delays of 8, 16, 32 and 48. The published figures without dither are 120.3, 122.1, 123.7, 124.8 and
124.8 dB.

**Limits**, committed before the first measurement. The reference is the plain loop of `crfb-dsd64-h144` (order 7,
H_inf 1.44):

1. SINAD, 1 kHz at 0 dB SACD: at least 3 dB more.
2. Noise from 20 to 50 kHz, 20 to 100 kHz and 100 kHz to 1 MHz: each at most 1 dB more.
3. The 16 signals of `tools/modulator/hold.py` at the input limit (0.51), 5 s, five seeds for the random ones: no
   clipped state and no reset.
4. Strongest line in the audio band for silence and DC at −40, −60 and −80 dB SACD: at most −140 dBFS.
5. Time per output bit in the prototype: at most 5 times the plain loop.

**Quality at DSD64.** All look-ahead rows have a delay of 32 samples. "Paths" is the number of sequences followed;
1 is the plain loop. SINAD in dB, everything else in dBFS.

| Order, H_inf | Paths | SINAD at 0 / −6 dB SACD | 20 to 50 kHz | 20 to 100 kHz | 100 kHz to 1 MHz | Strongest idle line |
|---|--:|--:|--:|--:|--:|--:|
| 6, 1.36 (default) | 1 | 121.2 / 114.9 | −55.1 | −28.6 | −1.4 | −124.2 |
| 6, 1.36 | 4 | 124.0 / 118.6 | −59.1 | −30.1 | +1.0 | −136.5 |
| 6, 1.36 | 8 | 125.6 / 120.4 | −60.5 | −30.1 | +0.9 | −145.8 |
| **7, 1.44 (reference)** | 1 | 137.4 / 131.4 | −60.0 | −27.2 | +0.4 | −154.1 |
| 7, 1.44 | 4 | 140.4 / 136.2 | −63.8 | −29.4 | +0.8 | −163.2 |
| 7, 1.44 | 8 | 142.0 / 137.1 | −64.2 | −29.0 | +0.8 | −161.2 |
| 7, 1.50 | 1 | 142.5 / 136.6 | −65.5 | −26.7 | +0.3 | −163.3 |
| 7, 1.50 | 4 | 145.6 / 141.9 | −69.2 | −29.4 | +0.8 | −168.4 |
| 7, 1.50 | 8 | 146.5 / 142.3 | −69.4 | −29.3 | +0.8 | −166.6 |
| 8, 1.42 | 1 | 143.6 / 137.3 | −52.9 | −25.8 | +0.4 | −157.0 |
| 8, 1.42 | 4 | 146.3 / 142.0 | −56.3 | −28.6 | +0.8 | −162.9 |
| 8, 1.42 | 8 | 148.0 / 143.1 | −57.4 | −28.1 | +0.8 | −167.3 |
| 8, 1.50 | 1 | unstable / 146.0 | −61.3 | −24.3 | +0.2 | −171.4 |
| 8, 1.50 | 4 | 154.6 / 150.8 | −65.1 | −27.9 | +0.8 | −176.3 |
| 8, 1.50 | 8 | 155.8 / 151.0 | −65.2 | −27.7 | +0.8 | −176.0 |

Order 7 with H_inf 1.60 lost stability on the tone at 0 dB SACD in all three forms.

**Overload at DSD64** (limit 3): 40 runs of 5 s at 0.51, without an input bound.

| Order, H_inf | 1 path: signals that clip, resets | 4 paths | 8 paths |
|---|--:|--:|--:|
| 6, 1.36 (default) | 2 of 16, 8,782 | 3 of 16, 1,382 | 1 of 16, 301 |
| 7, 1.44 (reference) | 6 of 16, 59,022 | 6 of 16, 9,035 | 4 of 16, 1,940 |
| 7, 1.50 | 13 of 16, 162,555 | 10 of 16, 19,800 | 7 of 16, 4,521 |
| 8, 1.42 | 5 of 16, 69,128 | 4 of 16, 18,633 | not run |
| 8, 1.50 | 14 of 16, 200,874 | 10 of 16, 63,562 | 7 of 16, 7,234 |

These signals are harsher than what the converter hands to its modulator, because its filters round off such steps.
The default and the reference fail them too, although both pass the stability tests of the whole converter
([Measured quality](../quality.md)). That makes limit 3 stricter than our own release tests. It stays as it was
written; a limit is not moved after the result.

The soft input bound (`--bound soft`) in front of the loop helps much more than look-ahead. With random steps and noise at
twice the input limit, held for 8 samples (10 runs of 5 s), resets fall from 22,181 to 258 in the reference and from 12,571
to 160 with 4 paths. Neither reaches zero on these signals.

**Time** in the prototype, one shared machine, three or four designs: 4 paths take 2.5 to 3.0 times the plain loop, 8 paths 4.9 to
5.5 times.

**Verdict against the limits:**

| Candidate, 4 paths | 1 SINAD | 2 ultrasonic | 3 overload | 4 idle | 5 time |
|---|---|---|---|---|---|
| 7, 1.44 | no (+2.99 dB) | yes | no | yes | yes |
| 7, 1.50 | yes (+8.2 dB) | yes | no | yes | yes |
| 8, 1.42 | yes (+8.9 dB) | no (+3.7 dB, 20 to 50 kHz) | no | yes | yes |
| 8, 1.50 | yes (+17.2 dB) | yes | no | yes | yes |

- Look-ahead alone is worth 3 dB at full level and about 5 dB at −6 dB SACD, at every design tried. A steeper plain
  filter (H_inf 1.50 for 1.44) gives as much and costs no time, but it is less stable.
- What look-ahead does make possible is order 8 with H_inf 1.50. The plain loop fails there on a plain tone.
- It lowers the number of resets by 3 to 8 times with 4 paths. It does not remove them.

**DSD128**, 1 kHz at 0 dB SACD: 159.8 dB for the default. 4 paths add 3 to 4 dB (order 6: 162.9 dB; order 7 with H_inf 1.36:
from 173.3 to 177.0 dB; with 1.44: from 181.8 to 185.5 dB). They also add about 4.5 dB of noise between 100 kHz and 1 MHz. The
overload signals were not run at DSD128.

## Experiment 2: a better cost, and another choice of paths

Experiment 1 read only the idle lines in silence, not the noise above the audio band. There look-ahead raises the noise from 20 to 100 kHz. This part looks for a
remedy, with the modulator of `crfb-dsd64-h144` (order 7, H_inf 1.44) at DSD64, in the same prototype. The converter
itself and audioproof were not used.

**Limits**, set before the first measurement, against the plain loop: at least 3 dB more SINAD or 3 dB less noise from 20 to
50 kHz; at most 1 dB more noise from 20 to 100 kHz, **with a signal and with silence**; no limit of the stability tests changed.

**What was tried**

- *Prediction term.* A second cost: W times the squared error of an eight-step linear predictor of the output bits that
  expects power at a quarter and at half of the sampling rate. It follows the description of the idea in E. Janssen's thesis
  ([doi 10.6100/IR691188](https://doi.org/10.6100/IR691188)). We could not get the text, so the coefficients are our own.
- *Weighted error.* The quantiser error is weighed by 1 + M z^-1 before it is squared.
- *Cheapest paths.* Keep the 8 cheapest paths, whatever their last bits, instead of the cheapest one for each pattern of
  the last 3 bits. The delay is 62 samples, the most the prototype holds.

SINAD in dB, noise in dBFS. "Silence" is exact zeros from the start.

| Paths, delay, cost | SINAD at 0 / −6 dB SACD | 20 to 50 kHz | 20 to 100 kHz | Silence, 20 to 100 kHz |
|---|--:|--:|--:|--:|
| **Plain loop (reference)** | 137.4 / 131.4 | −60.0 | −27.2 | −38.2 |
| 8 by pattern, 32 | 142.0 / 137.1 | −64.2 | −29.0 | −27.6 |
| 8 by pattern, 62 | 142.3 / 137.6 | −64.5 | −29.2 | −27.9 |
| 8 by pattern, 32, prediction W = 0.01 | 141.4 / 136.4 | −63.5 | −28.3 | −27.0 |
| 8 by pattern, 32, prediction W = 0.1 | 136.6 / 130.6 | −57.1 | −23.6 | −23.0 |
| 4 cheapest, 62 | 139.3 / 135.2 | −63.4 | −28.4 | −36.4 |
| **8 cheapest, 62** | 142.5 / 137.4 | −65.1 | −29.4 | −35.5 |
| 16 cheapest, 62 | 144.3 / 139.3 | −66.5 | −30.3 | −34.7 |
| 32 cheapest, 62 | 145.3 / 140.4 | −67.3 | −30.8 | −33.9 |
| 8 cheapest, 62, prediction W = 0.001 | 142.7 / 137.3 | −64.8 | −29.6 | −35.0 |
| 8 cheapest, 62, prediction W = 0.1 | 135.4 / 129.5 | −55.6 | −22.7 | −22.5 |
| 8 cheapest, 62, weight M = +0.1 | 140.0 / 132.6 | −58.8 | −24.0 | −23.2 |
| 8 cheapest, 62, weight M = −0.02 | 141.5 / 136.2 | −63.3 | −27.8 | −34.8 |
| 8 cheapest, 62, weight M = −0.1 | 136.7 / 131.5 | −58.3 | −24.8 | −25.5 |

- **No change of the cost helped in silence.** The prediction term at any weight from 0.001 to 1, for either frequency or both,
  and the weighted error in both directions all left more noise from 20 to 100 kHz in silence than the plain
  squared error with the same paths.
- **Keeping the cheapest paths does help.** It takes 7.6 dB off the noise in silence (8 paths, same delay), and it is far steadier under overload.
  It still misses the limit by 1.7 dB with 8 paths and by 0.8 dB with 4.

**What "silence" is decides the result.** A loop without dither runs into a pattern that depends on where it starts. Noise from
20 to 100 kHz in dBFS, mean of four windows of 0.37 s; the windows differ by at most 0.3 dB:

| Input | Plain loop | 4 cheapest | 8 cheapest | 16 cheapest |
|---|--:|--:|--:|--:|
| Zeros from the start | −38.2 | −36.5 | −35.5 | −34.5 |
| 24-bit dither from the start | −37.6 | −35.8 | −35.3 | −34.7 |
| Zeros after a tone at −14 dB SACD | −23.8 | −25.4 | −26.6 | −27.8 |
| Zeros after a tone at −4.4 dB SACD | −24.8 | −26.4 | −27.4 | −28.4 |
| Zeros after a tone at 0 dB SACD | −30.2 | −30.6 | −31.3 | −31.8 |

The plain loop is quieter only when it starts at rest. After a tone it is up to 14 dB noisier than that,
and there 8 paths have 1.1 to 2.8 dB less noise than it.

**Overload and distortion**, delay 62 except by pattern. Overload: random steps and noise at twice the input limit, held for 8 samples, 10 runs
of 2 s. Treble: 19 and 20 kHz, each at −6 dB SACD.

| | Plain loop | 8 by pattern, 32 | 4 cheapest | 8 cheapest | 16 cheapest |
|---|--:|--:|--:|--:|--:|
| Clipped samples / resets, `clip` bound | 1,610,117 / 8,840 | 456,060 / 1,475 | 9,016 / 32 | 636 / 5 | not in these runs |
| Clipped samples / resets, `soft` bound | 12,581 / 96 | 6,188 / 26 | 0 / 0 | 0 / 0 | not in these runs |
| Line at 18 kHz, dBFS | −156.2 | not run | −160.7 | −166.0 | −171.1 |
| Strongest idle line, dBFS | −154.1 | −161.2 | −161.3 | −162.4 | −165.7 |

**Time** per output bit: 30 ns for the plain loop, 157 ns for 8 by pattern in the form made for speed, 289 ns for the 4 and 667 ns
for the 8 cheapest. The last two run in the general form of the prototype, which was not made for speed.

**Verdict: not an option of the converter.** 8 cheapest paths meet the limit for SINAD (+5.1 dB) and for 20 to 50 kHz (−5.1 dB), but not
the one for silence (+2.7 dB, 1 dB allowed). The converter adds no dither by default, so digital silence reaches its modulator as exact
zeros, as here. The limit stays as it was written. A new trial should say beforehand which silence counts: at
the start of a file or after music.

## Experiment 3: the 8 cheapest paths in the converter itself

Experiment 2 ended with the question which silence counts. The limits were set anew before this trial, and the search went into
the converter's own code: the modulator of `crfb-dsd64-h144`, 8 cheapest paths, delay 62, 64-bit, always behind the soft input
bound. Measured on 30 December 2026 through the whole converter from 64-bit float files. The reference is `crfb-dsd64-h144`
with the soft bound. This code is not in a release.

**Limits**

1. At least 3 dB better in the audio band or from 20 to 50 kHz.
2. With a signal, and in silence after a signal: noise from 20 to 100 kHz at most 1 dB above the reference.
3. Silence from the start: never louder than the reference in silence after a signal.
4. The stability tests pass with no limit changed, and the switch between silence and signal is free of steps.

**With a signal it is better.** From the bit stream; audioproof is at the default gain, from 44.1 kHz, with its own input files
written as 64-bit float.

| Figure | `crfb-dsd64-h144` | 8 cheapest paths |
|---|--:|--:|
| SINAD, 1 kHz at 0 / −6 dB SACD | 137.3 / 131.5 dB | 142.7 / 137.6 dB |
| Noise 20 to 50 kHz, 1 kHz at 0 dB SACD | −58.3 dBFS | −63.5 dBFS |
| Noise 20 to 100 kHz, 1 kHz at 0 dB SACD | −25.4 dBFS | −28.2 dBFS |
| Noise 100 kHz to 1 MHz, 1 kHz at 0 dB SACD | −0.6 dBFS | −0.1 dBFS |
| Noise 20 to 100 kHz, two pieces of music | −25.9 to −26.4 dBFS | −29.1 to −29.3 dBFS |
| 19 and 20 kHz at −6 dB SACD, line at 18 kHz | −156.4 dBFS | −165.6 dBFS |
| Strongest idle line, silence and small DC | −154.2 dBFS | −163.6 dBFS |
| audioproof: THD+N, 1 kHz at 0 dB SACD | −125.7 dB | −132.1 dB |
| audioproof: dynamic range to 20 kHz | 132.4 dB | 133.9 dB |
| **audioproof: dynamic range to 100 kHz (tone at −60 dB SACD)** | 19.2 dB | **16.7 dB** |
| Time of the whole converter for 1 s of one channel | 0.043 s | 0.743 s |

The analysis itself reads 267.8 dB SINAD for a tone that was never modulated.

**In silence it depends on how the signal ended.** Zeros after 48 tones (100 Hz to 12 kHz, −30 to 0 dB SACD, cut at different
points of the cycle) and after 24 cuts of two pieces of music; noise from 20 to 100 kHz in dBFS:

| | `crfb-dsd64-h144` | 8 cheapest paths |
|---|--:|--:|
| Zeros from the start | −38.2 | −35.5 |
| After a tone: loudest / median | −23.8 / −27.8 | −26.4 / −30.2 |
| After music: loudest / median | −23.8 / −28.0 | −26.4 / −30.2 |
| Endings where look-ahead is more than 1 dB louder | | 17 of 48 tones, 9 of 24 cuts of music |

The plain loop falls into a quiet pattern (near −38) after some endings and stays in a loud one (near −24) after others.
Look-ahead does the same between −35 and −26. Where the plain loop finds its quiet pattern, look-ahead is 1.4 to 2.7 dB louder;
elsewhere it is up to 2.9 dB quieter. Experiment 2 had tried one way to end a tone, and only the loud kind showed.

**The other limits**

- No clipped state and no reset with the signals of `crates/dsd-upsample/tests/stability.rs`, 1.5 s each, at the default gain, 3 dB and 9 dB
  louder, and with tones at 0 dB SACD. The 60 s set was not run, because limit 2 had already failed.
- No step at a switch: with music between silences and digital black in the middle, the error in the audio band within 50 ms of each
  hard cut was at most −137.4 dBFS (reference: −131.4), less than elsewhere in the music (−122.4).

**Verdict: not an option of the converter.** Limit 1 is met by a wide margin. Limit 2 is missed by up to 2.7 dB in silence after
about one signal in three, and by 2.5 dB in audioproof with a tone at −60 dB SACD. On the average of all endings look-ahead would meet it (2.1 dB
less noise), but the limit did not say average, and it is not changed after the result.

## Experiment 4: a better noise filter at DSD128

The default at DSD128 is order 6 with H_inf 1.36. `--order 7` has less noise in the audio band and more from 50 to 100 kHz, so it
is a trade. This part looks for a filter without that trade.

**Limits**, written on 30 December 2026 before the first measurement. The reference is the default at DSD128, `crfb` order 6, with
the same input, gain and input bound. "Noise" is read from the bit stream.

1. **Audio band** (20 Hz to 20 kHz): at least 6 dB more SINAD with 1 kHz at 0 and at −6 dB SACD. On the passages of real music at
   least 3 dB less error on average, and on no passage more than 0.5 dB more. The strongest idle line (silence, and DC at −40,
   −60 and −80 dB SACD) is at most 1 dB above that of the reference.
2. **20 to 50 kHz:** at most 1 dB more noise with a tone at 0, −6 and −60 dB SACD, in silence from the start, and in the quiet
   parts of every passage.
3. **50 to 100 kHz:** the same, at most 1 dB more.
4. **100 kHz to 1 MHz:** at most 3 dB more, about what the change of the DSD64 default cost.
5. **Silence after a signal:** 48 endings of a tone (level, frequency and point of the cycle differ). The loudest and the median
   of the 48 are each at most 1 dB above those of the reference, for 20 to 50 kHz and for 50 to 100 kHz. Single endings are not
   compared, because a loop without dither falls into one of several patterns by chance (experiment 3).
6. **Stability:** the tests in `crates/dsd-upsample/tests/stability.rs` with no limit changed; and no clipped state and no reset
   with the signals at twice full scale of `tools/modulator/dsd64_default.py` at gains of −6, 0, +6 and +24 dB, with the bound that
   the command would use.
7. **Time** of a whole conversion: at most 1.15 times the reference.
8. **audioproof** with `--stop-band 220`: dynamic range to 20 kHz and to 100 kHz each at most 1 dB lower than the reference, THD+N of
   1 kHz at 0 dB SACD at least 6 dB lower.

A candidate becomes the default only if it meets all of them.

**Candidates.** Orders 6 to 8, zeros over 0 to 20 kHz, some with one zero pair moved above the audio band (last rows). From the
modulator alone, dBFS; "tone" is 1 kHz at 0 dB SACD, "endings" the loudest of the 48:

| Order, H_inf | SINAD (dB) | 20 to 50 kHz, tone | 50 to 100 kHz, tone | 100 kHz to 1 MHz, tone | 50 to 100 kHz, silence | 50 to 100 kHz, endings |
|---|--:|--:|--:|--:|--:|--:|
| 6, 1.36 (reference) | 159.8 | −94.0 | −52.7 | −10.3 | −60.1 | −49.9 |
| 7, 1.36 (`--order 7`) | 173.3 | −95.1 | −47.3 | −10.3 | −59.7 | −45.4 |
| 6, 1.44 | 167.1 | −101.0 | −59.9 | −9.2 | −66.2 | −58.5 |
| 6, 1.48 | 169.8 | −103.8 | −62.7 | −8.7 | −68.5 | −61.7 |
| 7, 1.40 | 177.6 | −99.4 | −52.0 | −9.7 | −58.5 | −51.0 |
| 7, 1.42 | 179.8 | −101.3 | −53.9 | −9.4 | −60.2 | −53.4 |
| **7, 1.44** | 181.8 | −103.3 | −56.0 | −9.1 | −62.1 | −55.5 |
| 7, 1.46 | 183.5 | −105.3 | −57.9 | −8.9 | −63.4 | −57.8 |
| 7, 1.48 | 185.2 | −106.9 | −59.7 | −8.6 | −65.2 | −59.5 |
| 7, 1.44, a pair at 30 kHz | 164.8 | −107.0 | −56.8 | −9.2 | −63.1 | −56.3 |
| 7, 1.48, a pair at 30 kHz | 168.4 | −110.6 | −60.4 | −8.6 | −66.1 | −60.3 |
| 8, 1.44, a pair at 50 kHz | 169.6 | −118.5 | −53.8 | −9.2 | −59.0 | −53.5 |
| 8, 1.48, a pair at 50 kHz | 173.7 | −122.8 | −58.1 | −8.6 | −63.2 | −58.1 |
| 8, 1.48, a pair at 60 kHz | 170.2 | −111.7 | −59.5 | −8.7 | −65.1 | −59.6 |

`--order 7` has up to 6.5 dB more noise from 50 to 100 kHz (tone at −60 dB SACD), where 1 dB is allowed. With H_inf 1.40 order 7 still has 1.5 dB more
(limit 3) and 1.7 dB more in the median of the endings (limit 5). H_inf 1.48 overloads once on steps at twice full scale behind the
soft bound, and limit 6 allows none. H_inf 1.46 was not tried on that input. So the choice fell on order 7 with H_inf 1.44, the design of
the DSD64 default, and it went into the converter as `crfb-dsd128-h144` with the soft bound.

**Result, against each limit**

| Limit | `crfb-dsd128-h144` against order 6 | Met |
|---|---|---|
| 1. SINAD at 0 / −6 dB SACD | +22.0 / +22.6 dB, modulator alone; +13.6 dB at 0 dB SACD through the whole converter | yes |
| 1. Strongest idle line | −193.5 against −160.9 dBFS | yes |
| 1. Music, audible band | 11 free passages: 3.5 to 27.6 dB less error, 15.0 dB on average; 32 passages of our own list: 2.9 to 28.1 dB less, 16.2 dB on average | yes |
| 2. 20 to 50 kHz | tone at 0 / −6 / −60 dB SACD: 9.3 / 9.4 / 8.8 dB less; silence: 8.2 dB less; quiet parts of music: 0.0 to 9.4 dB less (free), 0.0 to 13.2 dB less (own list) | yes |
| 3. 50 to 100 kHz | tone: 3.3 / 3.7 / 2.9 dB less; silence: 2.0 dB less; quiet parts of music: 2.8 to 5.4 dB less (free), 2.9 to 8.0 dB less (own list) | yes |
| 4. 100 kHz to 1 MHz | at most 1.2 dB more | yes |
| 5. 48 endings, loudest / median | 20 to 50 kHz: 10.6 / 8.0 dB less; 50 to 100 kHz: 5.5 / 2.4 dB less | yes |
| 6. Stability | no clipped state, no reset | yes |
| 7. Time | 1.06 to 1.08 times (medians of 9 runs; 44.1 and 96 kHz PCM, DSD64) | yes |
| 8. audioproof | dynamic range to 20 kHz +18.0 dB, to 100 kHz +1.3 dB; THD+N 22.9 dB lower | yes |

**Our own list** has 33 passages (`tools/passages/wanted-own.json`). 32 were measured by 1 January 2027,
one build for both sides in each run. None has more error than with order 6, over the whole passage or in the worst 50 ms, and none has a
clipped state or a reset. `long-fade-sacd` does not apply, because its source already has the rate of DSD128 or more.

The smallest gains are 2.9 dB (`guitar-entry-cd`), 3.1 dB (`jazz-cymbals`) and 4.2 dB (`choir-cd`). Five passages from SACD (`choir-sacd`,
`guitar-entry-sacd`, `ballad-end-sacd`, `piano-decay`, `violin-decay`) gain 8.9 to 16.1 dB. Their first run read only 0.6 to 7.0 dB, because the
comparison fitted the delay wrongly for DSD sources ([experiment 7](#experiment-7-less-noise-above-the-audio-band-at-dsd256)); the figures here
are from the corrected one. `rock-bass-sacd` (8.0 dB) was measured with the old fit only.

**On music the gain is smaller where the measurement ends.** The comparison of a passage with its source has an error of its own of about
−150 dBFS ([tools/passages](../../tools/passages/README.md#what-is-measured)). On the loud free passages order 6 is already within 2 to 13 dB
of that, and the new modulator reaches it. In the quiet ones order 6 is at −122 to −125 dBFS, and there the gain is 26 to 28 dB. The same explains the passages where
`--order 7` seemed to give nothing.

## Experiment 5: a filter made for a search, at DSD64

Experiments 1 to 3 put the search in front of a filter that the plain loop can hold as well. Here the filter is designed for the
search: order 9, seven zeros over 0 to 20 kHz and one zero pair at 85 kHz, H_inf 1.70, which no plain loop holds. The 4 cheapest
paths are kept, with a delay of 60 samples and the plain squared quantiser error as the cost. A desk study outside this repository
found the design and gave the reason for this trial: about 6 dB more SINAD, 10 to 13 dB less noise from 20 to 100 kHz, and one
quiet state after music instead of a quiet and a loud one. None of its figures counts here; all are measured again.

**Limits**, written on 31 December 2026 before the first measurement in this repository, but with the figures of the desk study
known. The reference is the default at DSD64, `crfb-dsd64-h144`, with the soft bound, the same input and the same gain. "Noise" is
read from the bit stream.

1. **Audio band** (20 Hz to 20 kHz): at least 5 dB more SINAD with 1 kHz at 0 and at −6 dB SACD. On the passages of real music at
   least 3 dB less error on average, and on no passage more than 0.5 dB more. The strongest idle line (silence, and DC at −40,
   −60 and −80 dB SACD) is at most 1 dB above that of the reference.
2. **20 to 50 kHz and 50 to 100 kHz:** each at most 1 dB more noise with a tone at 0, −6 and −60 dB SACD and in the quiet parts of
   every passage.
3. **100 kHz to 1 MHz:** at most 3 dB more.
4. **Silence after a signal:** the 48 endings of experiment 4. The loudest and the median are each at most 1 dB above those of the
   reference, for 20 to 50 kHz and for 50 to 100 kHz. Silence from the start of a file is never louder than the reference's
   loudest ending.
5. **Stability:** the tests in `crates/dsd-upsample/tests/stability.rs` with no limit changed, 60 s signals included; and no
   clipped state and no reset with the signals at twice full scale of `tools/modulator/dsd64_default.py` at gains of −6, 0, +6
   and +24 dB, behind the soft bound.
6. **Time:** the modulator takes at most 3 times that of the reference. The time of a whole conversion is reported.
7. **audioproof** with `--stop-band 220`: dynamic range to 20 kHz and to 100 kHz each at most 1 dB lower than the reference, THD+N
   of 1 kHz at 0 dB SACD at least 3 dB lower.

It becomes an option, never the default, and only if it meets all of them.

**Result: it meets every limit**, on the material named here. The converter has it as `--modulator search4-n9`. The reference is
`crfb-dsd64-h144`. Rows marked "alone" are the modulator alone in `tools/trellis-proto`, with the reference as a plain loop without a
bound; the others are whole conversions, both with the soft bound.

| Limit | Figure | `search4-n9` | Reference |
|---|---|--:|--:|
| 1 | SINAD, 1 kHz at 0 / −6 dB SACD, alone | 144.2 / 139.5 dB | 137.4 / 131.4 dB |
| 1 | SINAD, 1 kHz at 0 dB SACD, six input rates from 44.1 to 352.8 kHz | 144.1 to 144.3 dB | 137.2 to 137.3 dB |
| 1 | Error on 11 free passages, against the reference | 7.1 to 10.5 dB less, 8.1 on average | |
| 1 | Strongest idle line, alone | −165.9 dBFS | −154.1 dBFS |
| 2 | 20 to 50 kHz, tone at 0 / −6 / −60 dB SACD, alone | −67.6 / −68.9 / −69.4 dBFS | −58.1 / −57.8 / −60.0 dBFS |
| 2 | 50 to 100 kHz, the same tones, alone | −39.0 / −40.0 / −40.5 dBFS | −25.4 / −25.2 / −27.2 dBFS |
| 2 | Quiet parts of the passages, 20 to 50 / 50 to 100 kHz, against the reference | 1.9 to 10.4 / 13.5 to 14.6 dB less | |
| 3 | 100 kHz to 1 MHz, the same tones, alone | −0.1 / +0.1 / +0.3 dBFS | −0.6 / −1.3 / +0.4 dBFS |
| 4 | 48 endings, 20 to 50 kHz, loudest / median, alone | −68.5 / −69.3 dBFS | −57.3 / −59.7 dBFS |
| 4 | 48 endings, 50 to 100 kHz, loudest / median, alone | −39.3 / −40.3 dBFS | −23.7 / −26.0 dBFS |
| 4 | Silence from the start, 20 to 50 / 50 to 100 kHz, alone | −70.1 / −41.5 dBFS | −65.1 / −38.2 dBFS |
| 5 | Stability tests, 60 s per signal, clipped states and resets | none | |
| 5 | Twice full scale at four gains, six input rates from 44.1 to 352.8 kHz, clipped states and resets | none | none |
| 6 | Time of the modulator | 30.8 ns per bit, 2.94 times | 10.5 ns per bit |
| 6 | Time of a conversion from 44.1 / 96 kHz (30 s, stereo, one thread) | 7.5 / 6.8 s, 2.4 / 2.1 times | 3.1 / 3.2 s |
| 7 | Dynamic range to 20 kHz / to 100 kHz | 134.6 / 23.2 dB | 132.1 / 19.1 dB |
| 7 | THD+N, 1 kHz at 0 dB SACD | −133.7 dB | −125.6 dB |

- **The time is close to its limit.** 2.94 of 3 times, on a shared machine, so another processor may give more than 3.
- **It needs the soft bound.** With a hard clip and the harshest signals the modulator alone still clipped 1,381 states and was reset 20
  times (the reference 1,610,117 and 8,840). With the soft bound neither happened.
- **The two states of silence after music are gone.** The 48 endings lie within 2 dB from 20 to 50 kHz, where the reference spreads over 7 dB.
- **One code path.** The code uses no CPU-specific instructions, so the time and the bytes do not depend on AVX2 being there.
- **The project's own list** (24 passages measured, 2 from DSD sources left out): 7.4 to 9.4 dB less error in the audible band; in the quiet
  parts 1.1 to 11.3 dB less noise from 20 to 50 kHz and 13.0 to 16.6 dB less from 50 to 100 kHz; no clipped state, no reset.
- **Not measured:** listening.

## Experiment 6: the same construction at DSD128

Experiment 5 with the DSD128 modulator as the reference: a filter of order 9 made for the search with 4 paths, zeros over 0 to
20 kHz and one or two zero pairs above them. At DSD128 the audio band is already below what a 24-bit file holds, so the aim here is less
noise from 20 to 100 kHz.

**Limits**, written on 31 December 2026 before the first measurement at DSD128. The reference is the default at DSD128,
`crfb-dsd128-h144`, with the soft bound, the same input and the same gain. "Noise" is read from the bit stream.

1. **Audio band** (20 Hz to 20 kHz): SINAD with 1 kHz at 0 and at −6 dB SACD at most 1 dB lower. On no passage of real music more than
   0.5 dB more error. The strongest idle line (silence, and DC at −40, −60 and −80 dB SACD) at most −180 dBFS.
2. **20 to 50 kHz:** at most 1 dB more noise with a tone at 0, −6 and −60 dB SACD and in the quiet parts of every passage.
3. **50 to 100 kHz:** with the same tones at least 10 dB less noise; in the quiet parts of every passage at most 1 dB more.
4. **100 kHz to 1 MHz:** at most 3 dB more.
5. **Silence after a signal:** the 48 endings of experiment 4. The loudest and the median are each at most 1 dB above those of the
   reference, for 20 to 50 kHz and for 50 to 100 kHz.
6. **Stability:** the tests in `crates/dsd-upsample/tests/stability.rs` with no limit changed, 60 s signals included; and no
   clipped state and no reset with the signals at twice full scale of `tools/modulator/dsd64_default.py` at gains of −6, 0, +6
   and +24 dB, behind the soft bound.
7. **Time:** the modulator takes at most 3 times that of the reference.
8. **audioproof** with `--stop-band 220`: dynamic range to 20 kHz at most 1 dB lower, to 100 kHz at least 6 dB higher, THD+N of 1 kHz at
   0 dB SACD at most 1 dB higher.

It becomes an option, never the default, and only if it meets all of them.

**Candidates**, order 9, 4 cheapest paths, delay 60. From the modulator alone; noise in dBFS with 1 kHz at 0 dB SACD, "endings" the
loudest of the 48. "Hard clip" is clipped states and resets on 6 runs of 1 s of steps and noise at twice the input limit; with the soft bound
no design here had any.

| Order, H_inf, zero pairs above the audio band | SINAD (dB) | 20 to 50 kHz | 50 to 100 kHz | 100 kHz to 1 MHz | 50 to 100 kHz, endings | Hard clip |
|---|--:|--:|--:|--:|--:|--:|
| 7, 1.44, plain loop (reference) | 181.8 | −103.3 | −56.0 | −9.1 | −55.5 | 73,830 / 1,086 |
| 9, 1.50, 85 kHz | 182.7 | −106.3 | −67.9 | −7.5 | −69.2 | 0 / 0 |
| **9, 1.55, 85 kHz** | 188.3 | −111.8 | −73.0 | −6.9 | −74.3 | 267 / 4 |
| 9, 1.55, 75 kHz | 190.6 | −115.4 | −68.2 | −6.8 | not run | not run |
| 9, 1.60, 85 kHz | 193.0 | −116.7 | −77.8 | −6.3 | −78.7 | 3,421 / 52 |
| 9, 1.60, 50 and 90 kHz | 165.1 | −127.1 | −84.4 | −6.5 | not run | not run |

With H_inf 1.65 and above the prototype could not scale the states, because the loop it uses for that (8 paths by pattern) lost a tone at
0 dB SACD; so 1.70, the value of DSD64, was not measured here. H_inf 1.60 has 2.8 dB more noise from 100 kHz to 1 MHz, where 3 are
allowed. The choice fell on 1.55, which leaves more room there and under overload.

**Result: it meets every limit** on the material named here, so `--modulator search4-n9` takes `--rate 128` too. "Alone" is the
modulator alone; the others are whole conversions, both with the soft bound.

| Limit | `search4-n9` against `crfb-dsd128-h144` | Met |
|---|---|---|
| 1. SINAD at 0 / −6 dB SACD | +6.5 / +7.0 dB alone; +0.5 dB at 0 dB SACD through the whole converter | yes |
| 1. Strongest idle line, alone | −209.9 dBFS (reference −193.5) | yes |
| 1. Music, audible band | 0.1 to 7.6 dB less error on the 11 free passages, 2.7 dB on average | on the free passages |
| 2. 20 to 50 kHz | tone at 0 / −6 / −60 dB SACD, alone: 8.5 / 9.6 / 8.0 dB less; quiet parts of music: 0.0 to 9.2 dB less | on the free passages |
| 3. 50 to 100 kHz | the same tones, alone: 17.0 / 18.1 / 16.4 dB less; quiet parts of music: 17.0 to 18.3 dB less | on the free passages |
| 4. 100 kHz to 1 MHz | the same tones, alone: 2.2 / 1.8 / 0.8 dB more | yes |
| 5. 48 endings, loudest / median, alone | 20 to 50 kHz: 10.4 / 9.9 dB less; 50 to 100 kHz: 18.8 / 17.8 dB less | yes |
| 6. Stability | no clipped state, no reset: 60 s per signal within full scale and up to 9 dB louder; twice full scale at four gains, 2 s and 3 seeds up to 88.2 kHz, 1 s and 2 seeds from 96 kHz | yes |
| 7. Time of the modulator | 32.9 against 11.7 ns per bit, 2.80 times (medians of 25 runs) | yes |
| 8. audioproof, 220 dB decoder | dynamic range to 20 kHz +4.9 dB, to 100 kHz +14.9 dB; THD+N 6.8 dB lower | yes |

- **What it is good for:** less noise from 20 to 100 kHz. In the audio band the whole converter gains 0.5 dB with a full tone, and on loud
  music nothing that this measurement can show, because it ends near −150 dBFS (experiment 4).
- **A conversion takes** 2.5 times as long from 44.1 kHz and 2.3 times from 96 kHz (20 s of one channel, one thread, medians of 7 runs).
- **Not measured:** the project's own list of passages at DSD128; listening.

## Experiment 7: less noise above the audio band at DSD256

At DSD256 the default (order 6, H_inf 1.36) has about 198 dB SINAD, far below the noise of any source file. The noise from 22 to
96 kHz is about 11 dB higher than that of the reference converter on [Measured quality](../quality.md). This part looks for a filter that gives up some of
the first to lower the second: order 7 with one pair of zeros moved to 75, 90 or 110 kHz, and others if these do not do.

**Limits**, written on 30 December 2026 before the first measurement. The reference is the default at DSD256, `crfb` order 6, with
the same input, gain and input bound. Input files are 64-bit float. "Noise" is read from the bit stream, and "tone" is 1 kHz at 0, −6
and −60 dB SACD.

1. **Audio band** (20 Hz to 20 kHz), modulator alone: SINAD at least 175 dB with the tone at 0 dB SACD and at least 169 dB at −6 dB
   SACD. The strongest idle line (silence, and DC at −40, −60 and −80 dB SACD) at most −175 dBFS. This is allowed to be worse than the
   reference; a 24-bit file has a SINAD of about 141 dB. On no passage of real music more than 0.5 dB more error.
2. **22 to 96 kHz, the purpose:** at least 6 dB less noise with every tone, and in silence from the start.
3. **20 to 50 kHz and 50 to 100 kHz:** each at most 1 dB more noise with every tone, in silence from the start, and in the quiet
   parts of every passage.
4. **100 kHz to 1 MHz:** at most 3 dB more, as in experiment 4.
5. **Silence after a signal:** 48 endings of a tone, as in experiment 4. The loudest and the median are each at most 1 dB above those
   of the reference, for 20 to 50 kHz and for 50 to 100 kHz.
6. **Stability:** the tests in `crates/dsd-upsample/tests/stability.rs` with no limit changed; and no clipped state and no reset with
   the signals at twice full scale of `tools/modulator/dsd64_default.py` at gains of −6, 0, +6 and +24 dB, with the bound that the
   command would use.
7. **Time** of a whole conversion: at most 1.15 times the reference.
8. **audioproof** with `--stop-band 220`: dynamic range to 100 kHz at least 3 dB higher than the reference; dynamic range to 20 kHz at
   least 160 dB; THD+N of 1 kHz at 0 dB SACD at most −165 dB.

A candidate becomes the default only if it meets all of them.

**Candidates.** Orders 7 and 8, zeros over 0 to 20 kHz and one pair above. From the modulator alone, dBFS; "tone" is 1 kHz at
0 dB SACD, "endings" the median of the 48. The analysis itself reads 267.8 dB SINAD, so its own error plays no part here.

| Order, H_inf, pair at | SINAD (dB) | 22 to 96 kHz, tone | 20 to 50 kHz, tone | 50 to 100 kHz, tone | 100 kHz to 1 MHz, tone | Strongest idle line | 20 to 50 kHz, endings | 50 to 100 kHz, endings |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| 6, 1.36, none (reference) | 198.5 | −94.3 | −133.4 | −91.9 | −18.3 | −197.3 | −138.6 | −98.1 |
| 7, 1.38, 75 kHz | 185.4 | −107.7 | −137.5 | −103.8 | −17.8 | −187.8 | −138.4 | −105.9 |
| 7, 1.38, 110 kHz | 178.7 | −103.0 | −128.5 | −102.3 | −18.0 | −180.1 | −130.5 | −105.3 |
| 7, 1.36, 90 kHz | 179.6 | −111.6 | −130.6 | −108.9 | −18.3 | −180.7 | −134.0 | −113.1 |
| 7, 1.38, 90 kHz | 182.1 | −114.0 | −132.8 | −111.1 | −17.9 | −184.2 | −134.0 | −113.4 |
| 7, 1.40, 90 kHz | 184.6 | −116.1 | −135.0 | −113.3 | −17.5 | −187.8 | −135.2 | −115.0 |
| **7, 1.44, 90 kHz** | 188.8 | −120.1 | −139.0 | −117.3 | −16.8 | −195.3 | −139.0 | −117.9 |
| 8, 1.36, 90 kHz | 199.3 | −112.8 | −136.4 | −108.8 | −18.1 | −203.0 | −136.7 | −109.4 |
| 8, 1.38, 90 kHz | 202.2 | −115.5 | −139.2 | −111.4 | −17.7 | −207.4 | −139.4 | −111.8 |
| 8, 1.40, 90 kHz | 204.8 | −118.0 | −141.7 | −114.0 | −17.3 | −211.6 | −141.9 | −114.4 |

With H_inf 1.36 to 1.40, order 7 and a pair at 90 or 110 kHz have 3 to 8 dB more noise from 20 to 50 kHz in the median of the endings
(limit 5), and two of them also 3 to 5 dB more with a tone (limit 3). The pair at 75 kHz met every noise limit, but takes only 13 dB off 22 to
96 kHz. Order 7 with H_inf 1.44 met limits 2 to 8, so it was
built into the converter for a trial and measured on music.

**Order 7, H_inf 1.44, pair at 90 kHz, soft bound, against each limit**

| Limit | Against the reference | Met |
|---|---|---|
| 1. SINAD at 0 / −6 dB SACD, modulator alone | 188.8 / 183.5 dB (order 6: 198.5 / 192.3) | yes |
| 1. Strongest idle line | −195.3 against −197.3 dBFS | yes |
| 1. Music, audible band | 8 of the 11 free passages measured: 3.6 to 4.6 dB **more** error on the 4 quiet ones (−183 to −184 instead of −186 to −188 dBFS), 0.1 to 0.2 dB more on the 4 loud ones | **no**, 0.5 dB allowed |
| 2. 22 to 96 kHz | tone at 0 / −6 / −60 dB SACD: 25.8 / 25.7 / 25.0 dB less; silence: 23.6 dB less | yes |
| 3. 20 to 50 kHz | tone: 5.6 / 6.1 / 5.1 dB less; silence: 3.8 dB less; quiet parts of music: 0.0 to 0.2 dB less | yes |
| 3. 50 to 100 kHz | tone: 25.4 / 25.3 / 24.5 dB less; silence: 23.1 dB less; quiet parts of music: 24.6 to 26.6 dB less | yes |
| 4. 100 kHz to 1 MHz | at most 1.8 dB more | yes |
| 5. 48 endings, loudest / median | 20 to 50 kHz: 11.1 / 0.4 dB less; 50 to 100 kHz: 26.6 / 19.8 dB less | yes |
| 6. Stability | no clipped state, no reset: 60 s for each signal of the tests; twice full scale up to +24 dB, 2 s and 3 seeds at five input rates | yes |
| 7. Time | 1.04 to 1.12 times (medians of 25 runs; 44.1 and 96 kHz PCM, DSD64) | yes |
| 8. audioproof | dynamic range to 100 kHz +24.9 dB, to 20 kHz 177.9 dB (order 6: 183.7); THD+N −178.0 dB (order 6: −187.0) | yes |

**Order 7 is not a new default.** The error that it adds is far below any source (a 24-bit file has −147 dBFS), but the limit did not make
that exception, and a limit is not moved after the result.

**Order 8 is the choice.** With H_inf 1.38 or 1.40 and the pair at 90 kHz it has 4 to 6 dB less noise than order 6 in the audio band, and
nearly the gain of order 7 above it. H_inf 1.40 has the lower noise of the two up to 100 kHz.

| audioproof, `--stop-band 220`, 44.1 kHz | Order 6 | Order 8, 1.38 | Order 8, 1.40 | Order 7, 1.44 |
|---|--:|--:|--:|--:|
| Dynamic range to 20 kHz | 183.7 dB | 189.4 dB | 192.7 dB | 177.9 dB |
| Dynamic range to 100 kHz | 76.3 dB | 95.6 dB | 97.9 dB | 101.2 dB |
| THD+N, 1 kHz at 0 dB SACD | −187.0 dB | −190.7 dB | −193.4 dB | −178.0 dB |

Its time (limit 7, 1.15 times) was hard to read. On shared machines, H_inf 1.38: 1.17, 1.02 and 1.13 times (medians of 9 runs; 44.1 and
96 kHz PCM, DSD64), then 0.88, 1.08 and 1.04 times (medians of 25 runs). H_inf 1.40: 1.18, 1.04 and 1.17 times (medians of 9 runs).
Order 8 computes one state more than order 7, so figures below the 1.04 to 1.12 times of order 7 are noise. The rule for the next measurement, set before it: the
ratio of the medians of at least 25 runs, in turn with the reference, is at most 1.15 for each of the three inputs. **Result for H_inf 1.40: 1.11, 1.11 and 1.10 times, so limit 7 is met.**

It went into the converter as `crfb-dsd256-h140` with the soft bound.

**Result: order 8, H_inf 1.40, pair at 90 kHz, soft bound, against each limit**

| Limit | `crfb-dsd256-h140` against order 6 | Met |
|---|---|---|
| 1. SINAD at 0 / −6 dB SACD, modulator alone | 204.8 / 199.0 dB (order 6: 198.5 / 192.3) | yes |
| 1. Strongest idle line | −211.6 against −197.3 dBFS | yes |
| 1. Music, audible band | 3.6 to 7.2 dB less error on the 4 quiet free passages, at most 0.1 dB more on the 7 loud ones; 32 passages of our own list: at most 0.19 dB more on any | yes, on all 43 passages (one of them with the old fit, see below) |
| 2. 22 to 96 kHz | tone at 0 / −6 / −60 dB SACD: 23.7 / 23.5 / 22.8 dB less; silence: 21.2 dB less | yes |
| 3. 20 to 50 kHz | tone: 8.3 / 8.7 / 7.9 dB less; silence: 6.1 dB less; quiet parts of music: 0.0 to 8.2 dB less (free), never more (own list) | yes |
| 3. 50 to 100 kHz | tone: 22.1 / 21.8 / 21.3 dB less; silence: 19.5 dB less; quiet parts of music: 21.3 to 22.8 dB less (free), never more (own list) | yes |
| 4. 100 kHz to 1 MHz | at most 1.8 dB more | yes |
| 5. 48 endings, loudest / median | 20 to 50 kHz: 14.0 / 3.3 dB less; 50 to 100 kHz: 24.0 / 16.3 dB less | yes |
| 6. Stability | no clipped state, no reset: 60 s for each signal of the tests; twice full scale up to +24 dB, 5 s and 5 seeds at six input rates | yes |
| 7. Time | 1.10 to 1.11 times (medians of 25 runs; 44.1 and 96 kHz PCM, DSD64) | yes |
| 8. audioproof | dynamic range to 100 kHz +21.6 dB, to 20 kHz 192.7 dB (order 6: 183.7); THD+N −193.4 dB (order 6: −187.0) | yes |

**Our own list** has 33 passages. 32 were measured by 1 January 2027, one build for both sides in each run, with no clipped state and no reset.
`long-fade-sacd` is left out by the tool. 26 are from PCM and 6 from SACD.

**Five passages from SACD were measured twice,** because the first comparison was wrong for DSD sources. It read 10.5 dB more error in the audible
band for `piano-decay`, a miss of limit 1, and 0.0 to 2.4 dB less for the other four. The clicks at the start and the stop of a DSD stream pulled
the delay that it fits between source and output, and a few nanoseconds read as an error far above that of the modulator. With the
corrected fit and the same limits all five pass:

| Passage | Error, audible band, first run | Error, audible band, corrected fit | 20 to 50 kHz, quiet parts | 50 to 100 kHz, quiet parts |
|---|--:|--:|--:|--:|
| `choir-sacd` | −157.2 (−2.4) | −159.5 (−0.1) | 0.0 | 0.0 |
| `guitar-entry-sacd` | −151.8 (−0.3) | −158.2 (−0.1) | 0.0 | 0.0 |
| `ballad-end-sacd` | −129.2 (0.0) | −167.4 (0.0) | 0.0 | 0.0 |
| `piano-decay` | −157.6 (+10.5) | −167.3 (0.0) | 0.0 | 0.0 |
| `violin-decay` | −144.2 (0.0) | −167.1 (0.0) | 0.0 | 0.0 |

Levels are in dBFS with the new modulator; in brackets, and in the last two columns, the difference from order 6 in dB. From 20 to 100 kHz
what is left of the source's own noise, −54 to −59 dBFS, covers that of both modulators, so no gain can show there.

**`rock-bass-sacd` was measured with the old fit only.** It met every limit, but that reading of the audible band is less certain. A miss is unlikely:
with the corrected fit the two modulators are within 0.1 dB of each other on the five passages above and on the synthetic source below.

On a synthetic DSD64 source (struck strings, pieces of 15 s), DSD256 output:

| Piece from | Delay, old fit: order 6 / new | Error, old fit: order 6 / new | Error, corrected fit: order 6 / new | The two outputs against each other |
|---|--:|--:|--:|--:|
| 14.7 s | 2.0 / −2.6 ns | −143.9 / −141.5 dBFS | −167.5 / −167.6 dBFS | −188.4 dBFS |
| 41.9 s | −1.0 / 6.2 ns | −147.6 / −132.1 dBFS | −167.4 / −167.5 dBFS | −188.2 dBFS |
| 70.6 s | 3.2 / −0.4 ns | −139.6 / −157.7 dBFS | −167.6 / −167.6 dBFS | −188.6 dBFS |

The corrected fit is within 0.0002 ns of the true delay, which is zero. With PCM sources both fits give the same figures, so
the passages from PCM stand.

Two figures without a limit are worse than those of order 6. The loudest 50 ms of error is 0.7 dB higher on two quiet passages (at −181 dBFS), and
0.5 s after a full-scale burst 1.2 dB of the dynamic range is still missing, against 0.4 dB.

## Ruled out, so that nobody repeats it

| Idea | Result | Where |
|---|---|---|
| Look-ahead with the size of the states as cost | 6 to 9 dB less SINAD | [trellis note, v0.3.0](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.3.0/docs/research/trellis.md) |
| Exhaustive look-ahead by one sample at DSD512 | 4.1 times the time, unstable | [DSD512 note, v0.3.0](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.3.0/docs/research/dsd512-dsd1024-spike.md) |
| Order 7 with H_inf 1.60 at DSD64 | not stable on a tone at 0 dB SACD, with or without look-ahead | this page |
| Look-ahead as the only protection against overload | fewer resets, never none | this page |
| A prediction term in the cost of look-ahead, for power at a quarter and at half of the rate | more noise from 20 to 100 kHz in silence at every weight | this page |
| Look-ahead with a weighted quantiser error | more noise from 20 to 100 kHz, in both directions | this page |
| The 8 cheapest paths behind the soft bound, in the converter itself | 5 dB better in the audio band; up to 2.7 dB more noise from 20 to 100 kHz in silence after about one signal in three; 17 times the time | this page |
| Order 7 with H_inf 1.48 at DSD128 | one overload at twice full scale even behind the soft bound | this page |
| Orders 7 and 8 at DSD128 with a zero pair above the audio band (30 to 60 kHz) | 12 to 17 dB less SINAD than order 7 without it; 4 to 16 dB less noise from 20 to 50 kHz, but at most 1 dB less from 50 to 100 kHz | this page |
| Order 7 at DSD256 with H_inf 1.44 and a zero pair at 90 kHz | 26 dB less noise from 22 to 96 kHz, but up to 4.6 dB more error in the audio band on quiet music | this page |
| Order 7 at DSD256 with H_inf 1.36 to 1.40 and a zero pair at 90 or 110 kHz | 3 to 8 dB more noise from 20 to 50 kHz in silence after a signal | this page |
| 80-bit arithmetic in the modulator | no gain up to DSD512 | this page |

## Next steps, by gain for the effort

Each needs its own issue and the full stability tests of the whole converter. No default changes from this page.

1. **DSD64: propose order 7 with H_inf 1.44 and the soft bound as the default.** Both exist as options. About 16 dB more
   SINAD here for at most 1.13 times the time.
   *Limit:* no clipped state and no reset in the tests that the default passes today.
2. **One way to state a level.** Every SINAD figure names the level of the tone in the output, and
   [Measured quality](../quality.md) and the release checks use the same one. *Limit:* one conversion, one figure.
3. **A search with 4 paths as a slow option for DSD64.** Done with a filter of order 9 instead of order 8 and H_inf 1.50, see
   experiment 5. It gives 7 dB over step 1, not the 10 dB once hoped for here. At DSD128 the same construction
   is done as well, see experiment 6.
4. **Recovery after an overload.** In the runs above order 7 with H_inf 1.44 shows millions of clipped samples with few resets. The
   reset waits for 64 clipped samples in a row, so a loop that clips often but not in a row may never be reset. That
   reading is not proven. *Limit:* noise back to normal within 1 ms after the overload ends.
5. **DSD128: order 7 as the default.** Done with H_inf 1.44, see experiment 4.
6. **DSD256: order 8 with a zero pair at 90 kHz as the default.** Done with H_inf 1.40, see experiment 7.

## A like-for-like test plan

For every converter and rate:

- **Source:** 64-bit float where the converter reads it, else 32-bit integer; the same file for all.
- **Level:** 1 kHz at 0, −6 and −60 dB SACD measured in the output. Gain is set until the output is within 0.1 dB.
- **Figures:** SINAD, noise in the audio band, 20 to 50 kHz, 20 to 100 kHz and 100 kHz to 1 MHz, the strongest idle line.
- **Stability:** squares, random steps and noise at full scale and 6 dB above, 60 s, five seeds, at every input rate.
- **Floor beside each figure:** what the analysis reads for the source itself. A figure within 10 dB of it is printed
  as "at least".
- **Two analyses:** audioproof and the raw-bit FFT of this page must agree within 0.5 dB, or the figure is not used.
- **Time:** one thread, one machine, nothing else running, best of 5.

Figures of other projects are published after their authors have seen them.

## Published work behind this

Only abstracts and catalogue entries were read, not the full papers.

| Work | What it claims | Tried here |
|---|---|---|
| Harpe, Reefman, Janssen, "Efficient Trellis-type Sigma Delta Modulator", AES 114, 2003, paper 5845 | far less computing for nearly the same quality | no |
| Janssen, Reefman, "Advances in Trellis based SDM structures", AES 115, 2003, paper 5993 | better stability, noise and linearity than a plain loop | in part: noise yes, fewer resets |
| Janssen, van Roermund, [*Look-Ahead Based Sigma-Delta Modulation*](https://doi.org/10.1007/978-94-007-1387-1), Springer 2011 | book on the pruned searches | no |
| Lipshitz, Vanderkooy, "Why 1-bit sigma-delta conversion is unsuitable for high-quality applications", AES 110, 2001, paper 5395 | one-bit loops cannot be dithered fully, so limit cycles and distortion never vanish completely | no |
| Blech, Yang, AES 116, 2004 | hardly any listener told DSD from 176.4 kHz, 24-bit PCM in a blind test | no listening here |

There are United States patents on look-ahead modulators. On 31 December 2026 Google Patents listed 7,084,798, 7,138,934, 7,148,830,
7,170,434 and 7,218,263 as expired, and the application 2007/0290906 as abandoned. That listing is not a legal opinion, and other patents and
other countries were not searched.

## What is left

- The table of every open converter through audioproof, and the wider search of papers and patents.
- Filters before the modulator, rate change and volume from DSD, real devices, listening.
- Word length of the resampler, gain, dither and output.
- The bounded loop of other designs (here "bounded" is our own soft input bound), dither with look-ahead, music.
- Two independent reviews of these conclusions, one of them told to disprove them.

## Repeat it

Needs Rust, a C compiler, NumPy and SciPy.

```sh
cargo build --release --manifest-path tools/trellis-proto/Cargo.toml
python3 tools/modulator/research.py control --cfgs plain,p8d8,p8d16,p8d32,p8d48
python3 tools/modulator/research.py lookahead --designs 6:1.36,7:1.44,7:1.5,7:1.6,8:1.42,8:1.5 --cfgs plain,p4d32,p8d32
python3 tools/modulator/research.py lookahead --rate 128 --designs 6:1.36,7:1.36,7:1.44 --cfgs plain,p4d32
python3 tools/modulator/research.py lookahead --rate 128 --designs 6:1.36,7:1.36,6:1.44,6:1.48,7:1.4,7:1.42,7:1.44,7:1.46,7:1.48 --cfgs plain
python3 tools/modulator/research.py lookahead --rate 128 --designs 7:1.44:20000+30000,7:1.48:20000+30000,8:1.44:20000+50000,8:1.48:20000+50000,8:1.48:20000+60000 --cfgs plain
python3 tools/modulator/research.py endings --rate 128 --designs 6:1.36,7:1.36,7:1.44 --cfgs plain
python3 tools/modulator/dsd64_default.py target/release/dsd-upsample --rate 128
python3 tools/modulator/research.py lookahead --rate 256 --cfgs plain --designs 6:1.36,7:1.36:20000+90000,7:1.38:20000+90000,7:1.40:20000+90000,7:1.44:20000+90000
python3 tools/modulator/research.py lookahead --rate 256 --cfgs plain --designs 7:1.38:20000+75000,7:1.38:20000+110000,8:1.36:20000+90000,8:1.38:20000+90000,8:1.40:20000+90000
python3 tools/modulator/research.py endings --rate 256 --cfgs plain --designs 6:1.36,7:1.44:20000+90000,8:1.40:20000+90000
python3 tools/modulator/dsd64_default.py target/release/dsd-upsample --rate 256
python3 tools/modulator/research.py holds --designs 6:1.36,7:1.44,7:1.5,8:1.42,8:1.5 --cfgs plain,p4d32,p8d32
python3 tools/modulator/research.py hot --designs 7:1.44 --cfgs plain,p4d32
python3 tools/modulator/research.py speed --designs 7:1.44,7:1.5,8:1.5 --cfgs plain,p4d32,p8d32
python3 tools/modulator/research.py lookahead --cfgs plain,p8d32,p8d62,p8d32b0.01,p8d32b0.1,m4d62,m8d62,m16d62,m32d62
python3 tools/modulator/research.py lookahead --cfgs m8d62b0.001,m8d62b0.1,m8d62s0.1,m8d62s-0.02,m8d62s-0.1
for w in lookahead endings silence ccif; do python3 tools/modulator/research.py $w --designs 9:1.7:20000+85000 --cfgs m4d60; done
python3 tools/modulator/research.py hot --secs 2 --seeds 5 --designs 9:1.7:20000+85000 --cfgs m4d60
python3 tools/modulator/dsd64_default.py target/release/dsd-upsample --only idle,hot,tone,loud,over
for w in lookahead endings hot; do python3 tools/modulator/research.py $w --rate 128 --designs 9:1.5:20000+85000,9:1.55:20000+85000,9:1.6:20000+85000 --cfgs m4d60; done
python3 tools/modulator/research.py lookahead --rate 128 --designs 9:1.55:20000+75000,9:1.6:20000+50000+90000 --cfgs m4d60
python3 tools/modulator/dsd64_default.py target/release/dsd-upsample --rate 128 --only idle,hot,tone,loud,over
python3 tools/modulator/research.py silence --cfgs plain,m4d62,m8d62,m16d62
python3 tools/modulator/research.py ccif --cfgs plain,m4d62,m8d62,m16d62
python3 tools/modulator/research.py hot --secs 2 --cfgs plain,p8d32,m4d62,m8d62
python3 tools/modulator/research.py floor --rate 64,128,256
python3 tools/modulator/research.py words --rate 64,128,256,512 --designs 6:1.36,7:1.36
```

`p4d32` means 4 paths, one per pattern, and a delay of 32; `m8d62` the 8 cheapest. `b0.1`, `h0.1` and `q0.1` after it add the
prediction term, `s0.1` the weighted error. One JSON line per result.
