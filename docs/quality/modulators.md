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
- **Registration gate figures (test `tests/registry_gate.rs`, run on a lab runner).** Stable on
  full-scale squares, steps, a 20 kHz sine and full-scale sines at 100 kHz and 150 kHz: no
  clipped state, no reset. In-band SINAD of a 1 kHz, -6 dBFS sine over 20 Hz to 20 kHz at DSD64
  (Hann window, 2^19 bits): `crfb` 55.8 dB, `second-order` 54.9 dB. The gate holds every entry
  to a floor of 45 dB and fails the `test` check below it. The gate's SINAD is a coarse
  registration check with a short window; the full dsd-measure figures for `crfb` stay in
  [measurements-dsd.md](../measurements-dsd.md).
