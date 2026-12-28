[dsd-upsample-rs](../../README.md) › [Documentation](../README.md) › [Quality](README.md) › Modulators

# Registered modulators

The modulators behind `--modulator` and `dsd_upsample::registry::modulators()`. Each entry
names its source in [PROVENANCE.md](../../PROVENANCE.md). Every entry is held to the same
registration rule: it must not clip a state or reset on the stability signals below, or it is
not registered.

| Name | Design | Order option |
|---|---|---|
| `crfb` (default) | Cascade of resonators with distributed feedback, order 5 to 8; figures in [measurements-dsd.md](../measurements-dsd.md) and [modulator-design.md](../modulator-design.md) | 5 to 8 |
| `second-order` | Two integrators, noise transfer function (1 − z⁻¹)² | ignored |
| `crfb-dsd64-h144` | DSD64 only: CRFB order 7, audio-band zeros 0 to 20 kHz, H_inf 1.44 | ignored |

## `second-order`

- **Stability (unit test `second_order_is_stable_on_hot_and_ultrasonic_input`).** At the default
  input limit (0.51) a 51 % sine, square waves with periods of 8 and 64 samples and 20 000-sample
  steps between ±51 % ran 400 000 samples each with no clipped state and no reset; a constant
  input far above the limit is limited and counted, and also never clips a state. The largest
  scaled integrator value in a check of the same signals was 0.64 (the clip is at 1.5).
- **Same loop as the test-tone generator.** The bits equal those of the unscaled loop used by
  `dsd-upsample gen` above 0 dB SACD (test `second_order_matches_the_unscaled_loop`).
- **In-band noise.** Measured with the generator's tone: 72, 87 and 102 dB below a 1 kHz tone
  at +3.1 dB SACD at DSD64, DSD128 and DSD256 ([modulator design](../modulator-design.md)).
  This is far more noise in the 20 Hz to 20 kHz band than the `crfb` modulator has; the order
  option does not apply.
- **Registration gate figures (test `tests/registry_gate.rs`, run by the CI).** Stable on
  full-scale squares, steps, a 20 kHz sine and full-scale sines at 100 kHz and 150 kHz: no
  clipped state, no reset. In-band SINAD of a 1 kHz, -6 dBFS sine over 20 Hz to 20 kHz at DSD64
  (Hann window, 2^19 bits): `crfb` 55.8 dB, `second-order` 54.9 dB. The gate holds every entry
  to a floor of 45 dB and fails the `test` check below it. The gate's SINAD is a coarse
  registration check with a short window; the full audioproof figures for `crfb` stay in
  [measurements-dsd.md](../measurements-dsd.md).

## `crfb-dsd64-h144`

An optional DSD64 modulator backed by a precomputed bit-exact IEEE-754 `f64` table
(`crates/dsd-dsp/src/dsd64_h144_table.rs`, generated offline by `tools/modulator/design.py`,
`pole_err = 8.4967e-12`, no runtime `libm`). It supports DSD64 output only (PCM output and
DSD128–DSD1024 are refused with `Error::InvalidArgument`) and ignores `--order`.

- **Measured figures (DSD64, 8 input rates 44.1 to 384 kHz, -6 dB gain, audioproof `modcheck`).**
  - Dynamic range (20 Hz to 20 kHz): 132.1 to 132.2 dB (default order 6: 107.8 to 108.2 dB).
  - THD+N at 0 dB: -125.6 to -125.9 dB.
  - Idle tone (20 Hz to 20 kHz): -171.8 to -172.2 dBFS (limit -140 dBFS).
  - Noise 20 to 50 kHz: -59.0 dBFS.
  - Noise 20 to 100 kHz: -32.2 dBFS.
  - Noise 100 kHz to 1 MHz: +1.46 to +1.48 dBFS.
  - 600 s slow DC ramp (`cycle`) peaky line: 12.7 to 13.1 dB (default: 17.9 to 18.0 dB).
  - CPU: 1.04x to 1.13x default.
- **Within-full-scale stability (test `tests/stability.rs`, default `clip` bound, 1.5 s per signal in release / 0.2 s in debug).**
  - Legal set at the default gain (`-6 dB`, 66 signals across 48, 88.2, 96, 352.8 and 384 kHz,
    including clipped sines, DC, white/pink noise, random ±full scale, squares, steps and
    impulses): nothing limited on legal signals, no clipped states and no resets.
  - Sines at 0 dB SACD (1, 10 and 20 kHz at 88.2 kHz, `gain_db = 0`): no clipped states and no resets.
  - Louder setting (`-3 dB`, the same 66 signals): no clipped states and no resets.
- **Hot overload stability and input bound (60 s x 5 seeds, peak 2.0, all 8 input rates).**
  - With `--bound soft` (`0.408`, 1 ms hold, 10 ms release time constant, `Options::input_bound`):
    no clipped states and no resets at all 8 rates, at both `-6 dB` and `-3 dB` (+3 dB) gain.
  - With `--bound hard` (`0.408`, 1 ms hold): at `-6 dB`, `73` clipped / `1` reset at 176.4 kHz
    and `64` / `1` at 352.8 kHz; at `-3 dB`, `1246` / `12` at 176.4 kHz and `587` / `6` at
    192 kHz; no clipped states and no resets elsewhere.
  - With default `clip`: no clipped states and no resets on all 6 `registry_gate.rs` signals
    (88.2 kHz squares/step/20 kHz sine, 352.8 kHz 100 kHz and 150 kHz sines) and at 44.1 to
    96 kHz, but overloads on peak 2.0 `randsign`/`white` from 176.4 to 384 kHz (up to
    `503966` clipped / `6111` resets at `-6 dB` and `1915101` / `23453` at `-3 dB` at 176.4 kHz).
  Full 8-rate stability without clipped states or resets on over-full-scale wideband input
  therefore requires pairing this modulator with `--bound soft` (`Options::input_bound`). The C
  interface has no input bound setting yet and always uses `clip`; check `dsdup_counters.clipped`
  and `resets` when feeding over-full-scale input at 176.4 kHz and above.
- **Resonator zeros and state scaling.** Legendre zeros over 0 to 20 kHz (~8116.9, 14830.6,
  18982.2 Hz plus DC), state-scaling powers of two `[-16, -12, -8, -5, -2, 0, 1]`.
