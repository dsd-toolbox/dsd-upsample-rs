<img src="https://raw.githubusercontent.com/dsd-toolbox/dsd-upsample-rs/main/docs/assets/icon-256.png" alt="" width="96">

# dsd-upsample-rs

[![CI](https://github.com/dsd-toolbox/dsd-upsample-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dsd-toolbox/dsd-upsample-rs/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSE-MIT)
[![MSRV 1.83](https://img.shields.io/badge/MSRV-1.83-orange)](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/Cargo.toml)
[![crates.io](https://img.shields.io/crates/v/dsd-upsample.svg)](https://crates.io/crates/dsd-upsample)
[![docs.rs](https://img.shields.io/docsrs/dsd-upsample)](https://docs.rs/dsd-upsample)

dsd-upsample converts DSF, DFF, WAV and FLAC files to DSD128, DSD256, DSD512 or DSD1024, and PCM files to
DSD64. It is for listeners who want upsampled DSD as files, made once, and not computed while the music plays.
It is a command for Linux, macOS and Windows, a Rust library and a C library.

Within one release, the same input and settings give the same output file on every system. The measured noise,
distortion and overload figures are published, with the commands that repeat them ([Measured quality](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/quality.md)).

## Quick start

With Rust 1.85 or later (the command needs 1.85; the library alone builds with 1.83):

```sh
cargo install dsd-upsample-cli
dsd-upsample gen tone.dsf --rate 64 --freq 1000 --level -6 --seconds 5
dsd-upsample tone.dsf tone256.dsf --rate 256
```

<!-- TODO-RELEASE: 0.4.0. Until the release workflow has published the crates, crates.io holds 0.2.0, which
lacks --room, --modulator, --list-filters and --list-modulators. Remove this comment when crates.io shows
dsd-upsample-cli 0.4.0. -->

The second line writes a DSD64 test tone, and the third converts it to DSD256 and prints a report:

```
2822400 Hz -> 11289600 Hz: 5.00 s of audio in 0.74 s, 6.77x real time
  channel 0: limited 0 clipped 0 resets 0
  channel 1: limited 0 clipped 0 resets 0
```

To convert your own music, a file or a whole folder, follow
[Convert your music](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md#convert-your-music).

At the default settings the output is 6 dB quieter than the source: full scale of a PCM file becomes −6 dB SACD, and DSD input comes out 6 dB lower than it went in.
This is by design: the headroom keeps loud music from being limited. Turn the volume up by 6 dB on your player
or amplifier.

You do not need Rust: take an archive from the
[latest release](https://github.com/dsd-toolbox/dsd-upsample-rs/releases/latest). [Install](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install.md)
has the steps for each system, and what to do when `dsd-upsample` is not found after `cargo install`.

## What it does

- **Input:** DSF and DFF at DSD64, DSD128 and DSD256; WAV and FLAC at 44.1, 88.2, 176.4 and 352.8 kHz, and at
  48, 96, 192 and 384 kHz.
- **Output:** DSF or DFF at DSD128 to DSD1024 (DSD64 from PCM), or 24-bit WAV from DSD64. Few devices play
  DSD512 and DSD1024, and the files are large
  ([user guide](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md#dsd512-and-dsd1024)).
- **Many files at a time** with `--out-dir`, with progress as JSON lines for other programs.
- **A choice of filter** (`--filter`: linear phase, minimum phase, apodizing, long) and of modulator order
  (`--order` 5 to 8; the default is 6). At DSD512, order 5 misses one of the quality limits, the dynamic range
  up to 100 kHz: 109 dB at the default gain, limit 114 dB
  ([measured quality](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/quality.md#dsd512-and-dsd1024)).
- **Room correction** (`--room`): a correction filter from REW, Acourate or rePhase is applied before the
  conversion.
- **Damaged files** (`--salvage`): converts what can be read from a file that ends early.
- **As a library:** the Rust crate `dsd-upsample` and the C library `libdsd_upsample`. Both also convert block
  by block, for players, with the same bytes as a file conversion.

## Systems

| System | Install |
|---|---|
| Linux x86_64 and aarch64 (glibc 2.17 or later) | `cargo install`, or a release archive |
| macOS 11 or later on Apple silicon, 10.12 or later on Intel | `cargo install`, or the release archive (signed and notarised) |
| Windows 11, x64 | `cargo install`, or the release zip (not code-signed yet) |

<!-- TODO-RELEASE: 0.4.0. "glibc 2.17 or later" is true for archives from 0.3.1 on; the archives of 0.3.0,
today's latest release, need glibc 2.34. Remove this comment when the latest release is 0.3.1 or later. -->

The tests run on Linux x86_64 with every change, and every night on Linux x86_64 and arm64, macOS 15 (arm64)
and Windows Server 2025. Each release archive is tested on the machine that builds it. The Intel build for
macOS is built but not run, and Windows 10 is not tested
([details](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install.md#what-is-tested)).

## Documentation

- [Install](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install.md): every system, release archives, the C library
- [User guide](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md): convert one file or many, filters, room correction, DSD512 and
  DSD1024, damaged input, troubleshooting
- [Options](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/options.md): every option of the command
- [Library](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/library.md): the Rust crate, with examples
- [C interface](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/c-api.md)
- [Measured quality](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/quality.md): noise, distortion, speed, memory, how it works, known limits
- [Contributing](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/CONTRIBUTING.md) and [changelog](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/CHANGELOG.md)

## Licence and credits

**Code** is dual-licensed under either of the Apache License, Version 2.0
([LICENSE-APACHE](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSE-APACHE)) or the MIT licence ([LICENSE-MIT](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSE-MIT)), at your
option. [NOTICE](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/NOTICE) holds the attributions to keep with it. Unless you state otherwise, any
code contribution you intentionally submit for inclusion in this work, as defined in the
Apache-2.0 licence, is dual-licensed as above, without any additional terms or conditions.

**Documentation, measurement data and creative assets** are licensed under [CC BY
4.0](https://creativecommons.org/licenses/by/4.0/)
([LICENSES/CC-BY-4.0.txt](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSES/CC-BY-4.0.txt)): every README (this one included), the pages
under `docs/` (the measured-quality page included), the icons and the measurement charts under
`docs/assets/`, the measurement data and signal definitions published with them
(`tools/measure/multitone32.json`, `tools/modulator/state_scale.json`), and the READMEs under
`tools/`. Code examples and commands in these files may also be used under the code licence.
Not covered: facts and figures cited from other sources (for example the SoX-DSD comparison's
method, which follows Archimago's articles), which keep their own terms. Suggested attribution:
"dsd-upsample documentation, the dsd-upsample-rs authors,
https://github.com/dsd-toolbox/dsd-upsample-rs, CC BY 4.0". Contributions to these files are
licensed the same way. [CITATION.cff](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/CITATION.cff) says how to cite the software.

Credits:
- [dsd2pcm](https://github.com/dsd-toolbox/dsd2pcm-rs) (MIT OR Apache-2.0) for reading DSF, DFF,
  WAV and FLAC and writing DSF, DFF and WAV, and the DSD64 to PCM path; it is ported from scarletbook-pcm (MIT OR
  Apache-2.0) and reads FLAC with claxon (Apache-2.0).
- The modulator coefficients were designed offline with
  [python-deltasigma](https://github.com/ggventurini/python-deltasigma) (BSD-2-Clause), a port of R. Schreier's
  [Delta-Sigma Toolbox](https://www.mathworks.com/matlabcentral/fileexchange/19-delta-sigma-toolbox); the structure follows Schreier and Temes,
  [*Understanding Delta-Sigma Data Converters*](https://doi.org/10.1109/9780470546772).
- The measurements of 24 November 2026 in [Measured quality](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/quality.md) follow the method of
  [Archimago](https://archimago.blogspot.com/)'s DSD articles
  ([2021-10](https://archimago.blogspot.com/2021/10/measurements-look-at-dsd-and-using-sox.html),
  [2022-06](https://archimago.blogspot.com/2022/06/notes-on-dac-dsd-1-bit-pdm-measurements.html)),
  with SINAD and the 32-tone multitone as used by
  [Audio Science Review](https://www.audiosciencereview.com/) and the J-Test as used by
  [Stereophile](https://www.stereophile.com/content/measurements-maps-precision).
- Every source is listed in [PROVENANCE.md](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/PROVENANCE.md).

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
