# dsd-dsp

The DSP core of [dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs): the filter
design tables, the polyphase FIR interpolators, the decimator and resampler, the filter
presets, and the sigma-delta modulators with their noise transfer function coefficients.
No I/O and no file formats. Scalar `f64` arithmetic in a fixed order without fused
multiply-add, so the output bytes are the same on every platform and build profile.

This is the first step of splitting the crate out of dsd-upsample (issue 374): the module
layout is still that of dsd-upsample and the items marked `#[doc(hidden)]` are not yet a
stable interface. Licence: MIT OR Apache-2.0.
