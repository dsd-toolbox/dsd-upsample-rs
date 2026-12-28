<img src="https://raw.githubusercontent.com/dsd-toolbox/dsd-upsample-rs/main/docs/assets/icon-256.png" alt="" width="96">

# dsd-upsample-rs

[![CI](https://github.com/dsd-toolbox/dsd-upsample-rs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dsd-toolbox/dsd-upsample-rs/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSE-MIT)
[![MSRV 1.83](https://img.shields.io/badge/MSRV-1.83-orange)](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/Cargo.toml)
[![crates.io](https://img.shields.io/crates/v/dsd-upsample.svg)](https://crates.io/crates/dsd-upsample)
[![docs.rs](https://img.shields.io/docsrs/dsd-upsample)](https://docs.rs/dsd-upsample)

dsd-upsample converts DSF, DFF, WAV and FLAC files to DSD128, DSD256, DSD512 or DSD1024 (and
PCM to DSD64), for listeners who like upsampled DSD as files rather than real-time processing.
The library also converts block by block for players (`Stream` in Rust, `dsdup_stream_*` in C),
with the same bytes as a file conversion; whether that keeps up with playback depends on the
output rate and the processor ([speed](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/measurements.md#speed)).
At DSD512 and DSD1024 the default (order 6) and orders 7 and 8 meet the fixed limits of audioproof's check for these
rates; order 5 misses one at DSD512 at the default gain, the dynamic range up to 100 kHz (109 dB, limit 114). At the level of the
input, the default order has −180 dBFS of noise in the audio band at both rates, and 1 kHz THD+N of −177 dB at DSD512 and
−173 dB at DSD1024 ([measured figures](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/quality/dsd512-1024.md)).
At DSD1024 two figures are worse than at DSD256, both inside the limits: the largest tone with a very quiet
input, and the dynamic range after a full-scale burst (2.6 dB lower). Few devices play these rates
([user guide](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md#dsd512-and-dsd1024)).
It also supports filter presets (`--filter`), saved settings presets (`--preset`), room
correction (`--room`), selectable modulators (`--modulator`: `crfb`, `second-order` and `crfb-dsd64-h144`), and
salvage mode for damaged input (`--salvage`).
The output is
designed to be byte-identical across platforms and thread counts within a release, and its
noise, distortion and overload behaviour are measured and published with the commands to
reproduce them.

## Platforms

| System | How | Guide |
|---|---|---|
| Linux, x86_64 and aarch64 | Release archives (`.tar.gz`, glibc 2.17 or later from 0.3.1 on, 2.34 for 0.3.0; the aarch64 archive is added to the release by a separate workflow) with the CLI and the C library; `cargo install dsd-upsample-cli` | [Linux](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install/linux.md) |
| macOS 11 or later on Apple Silicon, 10.12 or later on Intel (Intel: built, not run in our tests) | Universal release archive (`.zip`, signed and notarised) with the CLI and the C library; `cargo install dsd-upsample-cli` | [macOS](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install/macos.md) |
| Windows 11, x64 | Release `.zip` (not code-signed yet, named `-unsigned`) with the CLI and the C library; `cargo install dsd-upsample-cli` | [Windows](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install/windows.md) |
| Any of these, as a library | Rust crates `dsd-upsample` and `dsd-dsp` (its DSP core); C library `libdsd_upsample` (pkg-config file on Linux x86_64 and aarch64) | [Packages](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install/packages.md) · [C interface](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/c-api.md) |

CI checks the output against golden hashes on Linux x86_64 on every change, and on Linux aarch64,
macOS 15 (arm64) and Windows x64 (Windows Server 2025) every night, and every release build
runs the full test suite on its runner before it is packaged.
Which of those checks run before a merge, and which run after, is [written up here](docs/ci.md). The
Intel half of the macOS archive is built but not run in our tests, and Windows 10 is not
tested. Windows on ARM is not supported; it comes in a later release, once tested on
ARM64 Windows. The crates are source and may build elsewhere, but this release makes no claims
for other systems.

## Quick start

With Rust 1.85 or later. With Rust from rustup, `cargo install` puts the command on your `PATH`.
With a distribution's Rust (for example Fedora's `cargo` package), first run this line once and
open a new terminal. Paste it as it is: `$HOME` and `$PATH` are read by the shell, not
placeholders to fill in. It is for bash; for zsh, write `~/.zshrc` in place of `~/.bashrc`.

```sh
echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.bashrc
```

```sh
cargo install dsd-upsample-cli
dsd-upsample gen tone.dsf --rate 64 --freq 1000 --level -6 --seconds 5
dsd-upsample tone.dsf tone256.dsf --rate 256
```

The second line writes a DSD64 test tone and the third converts it to DSD256; the converter
prints its speed and the overload counters. Prebuilt archives are on the
[releases page](https://github.com/dsd-toolbox/dsd-upsample-rs/releases); every way to install is
in the [install guides](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install/README.md).

PCM input can be at 44.1, 88.2, 176.4 or 352.8 kHz, or at 48, 96, 192 or 384 kHz, which the
converter resamples by 147/160 first, below the measurable noise of its output
([how](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md#48-khz-family-input)).

## Documentation

- [Documentation index](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/README.md)
- [Install](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/install/README.md): Linux, macOS, Windows, packages
- [User guide](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md): converting files, batch mode, JSON progress, filter presets, modulators, room correction, salvage mode, troubleshooting
- [Options](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/options.md): every command-line option
- [C interface](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/c-api.md)
- [Design](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/design.md): the processing chain and determinism
- [Measurements](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/measurements.md): noise floor, distortion, IMD, idle tones, overload, speed
- [Releases](https://github.com/dsd-toolbox/dsd-upsample-rs/releases) and [release process](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/release.md)
- [Contributing](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/AGENTS.md)

## Licence and credits

**Code** is dual-licensed under either of the Apache License, Version 2.0
([LICENSE-APACHE](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSE-APACHE)) or the MIT licence ([LICENSE-MIT](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSE-MIT)), at your
option. [NOTICE](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/NOTICE) holds the attributions to keep with it. Unless you state otherwise, any
code contribution you intentionally submit for inclusion in this work, as defined in the
Apache-2.0 licence, is dual-licensed as above, without any additional terms or conditions.

**Documentation, measurement data and creative assets** are licensed under [CC BY
4.0](https://creativecommons.org/licenses/by/4.0/)
([LICENSES/CC-BY-4.0.txt](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/LICENSES/CC-BY-4.0.txt)): every README (this one included), the pages
under `docs/` (the measurement pages included), the icons and the measurement charts under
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
- The [DSD measurements](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/measurements-dsd.md) follow the method of
  [Archimago](https://archimago.blogspot.com/)'s DSD articles
  ([2021-10](https://archimago.blogspot.com/2021/10/measurements-look-at-dsd-and-using-sox.html),
  [2022-06](https://archimago.blogspot.com/2022/06/notes-on-dac-dsd-1-bit-pdm-measurements.html)),
  with SINAD and the 32-tone multitone as used by
  [Audio Science Review](https://www.audiosciencereview.com/) and the J-Test as used by
  [Stereophile](https://www.stereophile.com/content/measurements-maps-precision).
- Every source is listed in [PROVENANCE.md](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/PROVENANCE.md).

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
