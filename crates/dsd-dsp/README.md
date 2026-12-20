# dsd-dsp

The DSP core of [dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs): the filter
design tables, the polyphase FIR interpolators, the decimator and resampler, the filter
presets, and the sigma-delta modulators with their noise transfer function coefficients.
No I/O and no file formats. Scalar `f64` arithmetic in a fixed order without fused
multiply-add, so the output bytes are the same on every platform and build profile.

After construction a process call does not allocate (see the crate documentation, "Real-time
rule"). The crate was split out of dsd-upsample (issue 374). Before 1.0 the items marked
`#[doc(hidden)]` are used by dsd-upsample and are not a stable interface; public types are
`#[non_exhaustive]`. Changes are listed in the
[changelog](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/CHANGELOG.md).

Licence: MIT OR Apache-2.0.
