[dsd-upsample-rs](../../README.md) › [Documentation](../README.md) › [Quality](README.md) › Filter presets

# Filter presets: measured figures

The figures of the three filter presets against the default (`linear`), from
`python tools/gen_filters.py --report`: the committed tables are measured on a dense FFT (at least
2^20 points, 16 times the table length) before the generator writes them, and the generator stops
if a table is outside its limits (pass band ripple above 0.002 dB, stop band above -135 dB).

The how-to-choose text is in the [user guide](../user-guide.md#filter-presets).

## Tables

| Table | Taps | Pass band edge | Stop band edge | Pass ripple (dB) | Stop band (dB) |
|---|---|---|---|---|---|
| steep x2, minimum | 440 | 0.4535 x input rate | 0.5000 x input rate | 0.00000 | -141.4 |
| steep x2, apodizing | 187 | 0.4000 x input rate | 0.5000 x input rate | 0.00000 | -139.3 |
| steep x2, long | 3247 | 0.4943 x input rate | 0.5000 x input rate | 0.00000 | -137.3 |
| DSD64 decimator, minimum | 728 | 30000 Hz | 70000 Hz | 0.00000 | -139.6 |
| DSD128 decimator, minimum | 1440 | 30000 Hz | 70000 Hz | 0.00000 | -138.0 |
| DSD256 decimator, minimum | 2872 | 30000 Hz | 70000 Hz | 0.00000 | -137.6 |
| DSD64 decimator, apodizing | 536 | 20000 Hz | 70000 Hz | 0.00000 | -139.3 |
| DSD128 decimator, apodizing | 1048 | 20000 Hz | 70000 Hz | 0.00000 | -138.4 |
| DSD256 decimator, apodizing | 2088 | 20000 Hz | 70000 Hz | 0.00000 | -138.4 |
| DSD64 decimator, long | 2616 | 30000 Hz | 40000 Hz | 0.00000 | -139.8 |
| DSD128 decimator, long | 5208 | 30000 Hz | 40000 Hz | 0.00000 | -139.8 |
| DSD256 decimator, long | 10392 | 30000 Hz | 40000 Hz | 0.00000 | -139.3 |

Pass ripple is the largest deviation from 0 dB up to the pass band edge (below 0.00001 dB for
every table). The minimum-phase tables are designed with a linear-phase prototype of 300 dB and the
cepstral method; their length is the length of the linear table.

## The x2 stage at 44.1 kHz input

The first x2 stage is the input's own reconstruction filter (the same shape at 88.2 and 176.4 kHz,
with every frequency doubled and quadrupled). Delay is the stage's whole delay: the library removes it
at the output (the minimum-phase stage's to the nearest sample at 88.2 kHz). The step response is of
the stage's impulse response summed, relative to its final level.

| Filter | Taps | -3 dB (kHz) | -6 dB (kHz) | Delay at 1 kHz (us) | Delay at 20 kHz (us) | Step: before the rise (%) | Step: overshoot (%) |
|---|---|---|---|---|---|---|---|
| linear | 399 | 20.88 | 21.02 | 2256.2 | 2256.2 | 7.893 | 7.893 |
| minimum | 440 | 21.02 | 21.15 | 65.2 | 519.1 | -0.013 | 23.476 |
| apodizing | 187 | 19.53 | 19.84 | 1054.4 | 1054.4 | 8.816 | 8.816 |
| long | 3247 | 21.91 | 21.92 | 18401.4 | 18401.4 | 6.971 | 6.971 |

What the step response shows: `linear` and `long` ring equally before and after the edge, `apodizing` rings
as much but at a lower frequency and for a shorter time (187 taps against 399), and `minimum` has no
ringing before the rise (the undershoot is -0.013 %, ie none) and a larger overshoot after it: its
ringing is all on one side. The delay of `minimum` grows from 65 us at 1 kHz to 519 us at 20 kHz.

## Not measured here

End-to-end figures of a whole conversion (THD+N, SINAD, noise floor, in-band flatness) with
[dsd-measure](https://github.com/dsd-toolbox/dsd-measure) are not in this page yet: the figures
above are those of the filter tables, not of a conversion through the modulator.
