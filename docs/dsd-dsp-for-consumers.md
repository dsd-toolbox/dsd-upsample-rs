[dsd-upsample-rs](../README.md) › [Documentation](README.md) › dsd-dsp for consumers

# dsd-dsp for other programs

`dsd-dsp` is the DSP core of dsd-upsample as a crate of its own (MIT OR Apache-2.0), for
programs that need the same filters, modulators and convolution and should not keep a second
copy. It does no I/O and knows no file format. Its output is byte-identical on every platform
and build profile (scalar `f64`, fixed order, no fused multiply-add), and the golden-hash tests
of this workspace cover it.

## Module map

| Module | What it does | Use it for |
|---|---|---|
| `modulator` | The one-bit sigma-delta loops (`Modulator`, `SecondOrder`) and their overload `Counters`. The noise transfer function coefficients are committed tables. | Turning a high-rate `f64` stream into DSD bits; replacing a private modulator or NTF table. |
| `registry` | Named lists of filters and modulators (`filters()`, `modulators()`, `find_*`), the `RateFilter` and `BitModulator` traits and `ModulatorKind`. Each entry records its source and where its figures are measured. | Choosing a stage by its stable name; listing choices in a front end. |
| `preset` | `FilterPreset` and the tables of each preset: interpolators by output rate and decimators by multiple. | Picking the filter for a rate pair. |
| `convolve` | FFT convolution with a user filter (`ConvolverPlan`, `Convolver`) and `peak_gain_db`. | Room correction and EQ filters of any length on a PCM path. |
| `dither` | `SplitMix` (seeded, portable generator) and `TpdfDither`. | Dither before a word-length reduction, with output that repeats from the seed. |
| `error` | `Error` and `Result`. | |
| `filters`, `tables`, `preset_tables`, `resample_table` | The polyphase FIR code and the generated coefficient tables. Marked `#[doc(hidden)]`. | Not an interface: reach them through `preset` and `registry`. |

Noise shaping on a PCM path is the `modulator` and `dither` pair run at the PCM word length;
a consumer that needs a shaper the crate does not have asks for it in an issue here rather
than keeping its own, so the table and its measurement live in one place.

## Version policy

- The crate follows Semantic Versioning. Before 1.0 a minor version may change the public
  interface; a patch version never does.
- Most public types are `#[non_exhaustive]`: match with a wildcard arm and build values through
  their constructors.
- Not stable yet; the next 0.x version can change them: `registry::Entry` (with its
  field `gate_exception`) and `registry::Kind`, which are not `#[non_exhaustive]`; the traits
  `RateFilter` and `BitModulator`, which can get further methods; and `modulator::SecondOrder`.
  Read the registry and call the traits, but do not build an `Entry` or implement a trait outside the crate.
- Items marked `#[doc(hidden)]` are used by dsd-upsample and are not covered by semver.
- dsd-upsample depends on `dsd-dsp` at the exact version, and the two are published together.
  Take the same version of both when a program uses both.
- Within a release the output bytes do not change. A change of a coefficient table or of an
  arithmetic order changes the golden hashes on purpose, in a release whose
  [changelog](../CHANGELOG.md) says why and gives the measured effect. A consumer that stores
  or compares output (a cache key, a measurement baseline) should pin the version and read the
  changelog before it moves.

## Real-time rule

After construction, a process call of a stage (interpolator, decimator, resampler,
`Convolver`, the modulators, `dither`) does not allocate once its history and the caller's
output buffer have reached their working size. Build everything in `new` (or the plan) off the
audio thread, reserve the output `Vec` once, and call `process` or `run` on the real-time
path. A call that outgrows the caller's buffer reallocates that buffer, not the stage, so
reserve enough. `tests/no_alloc.rs` counts allocations with a global allocator and fails when a
process call allocates. The calls take no locks and do no I/O.

## Where to look

- Crate documentation: [docs.rs/dsd-dsp](https://docs.rs/dsd-dsp)
- [Design](design.md), [modulator design](modulator-design.md), [resampler design](resampler-design.md)
- [Changelog](../CHANGELOG.md); the split is issue 374.
