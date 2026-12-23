# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added
- DSD512 and DSD1024 are measured: every order of the default modulator meets all limits of dsd-measure's check for these
  rates ([figures](docs/quality/dsd512-1024.md)). `tools/quality/modcheck.py` repeats the check for a
  release candidate, with a control that must fail. No change to output (#71, #383).
- C interface: a test fails when an exported function is called from no test, and `dsdup_room_free`
  catches a panic like every other entry point. No change to output.
- `docs/dsd-dsp-for-consumers.md`: module map, version policy and real-time rule of `dsd-dsp` for other
  programs (issue 391).
- C interface: `dsdup_settings.modulator_name` (appended, 32 bytes; `dsdup_settings` grows from 56
  to 88 bytes, older structs still read) selects a modulator by registry name, for example
  `second-order`; an unknown name is refused. Empty keeps the `modulator` index. New example
  `crates/dsd-upsample-capi/examples/modulators.c` lists the registry and picks one.

### Changed
- CLI: the command line is split by clap 4.6 instead of hand-written code. Every option, short
  flag (`-h`, `-V`) and exit status is kept (usage errors stay 2, with the same help text);
  `--opt=value` is now also accepted. The CLI crate's MSRV is 1.85 (libraries stay 1.83). The
  `cli_args` fuzz target is removed with the hand-written splitting it covered.
- Documentation: README and docs reviewed against the last 48 hours of changes (new capabilities,
  modulators, C API room and emit-poisoning notes, `dsd-dsp` crate paths and publishing, Linux
  aarch64 release status and advisory ARM gate, exit code 3 and signal behaviour in options and
  user guide, DSD512/DSD1024 measured baseline speed link, JSON `damaged`/`gaps` fields, and
  `lab-ci.md` push trigger).
- Internal: the deterministic TPDF dither (SplitMix64) moved into the `dsd-dsp` crate (issue 374,
  step 4); output bytes and golden hashes are unchanged. There are no PCM noise shapers outside the
  modulators, which moved earlier.
- Public API, before 1.0 (issue 355): `Options`, `Report`, `FileOutput`, `modulator::Counters`,
  `Gap` and the enums `Output`, `Container`, `InputFormat`, `FilterPreset` and `GapReason` are
  `#[non_exhaustive]`, so a later field or variant is not a breaking change. Build `Options` and
  `FileOutput` with `new` or `default` and set fields; build a `Gap` with `Gap::new`; keep a
  wildcard arm when matching the enums. `modulator::Modulator` and `testsignal` are
  `#[doc(hidden)]` (internals, not covered by semver). The crate documentation states that the
  `dsd2pcm` types in the API (`Output::Pcm`, `Options::cutoff`) follow `dsd2pcm`'s versions.
  Output is unchanged.

### Added
- `dsd-dsp` step 7 (issue 390): the crate is published to crates.io with the next release, before
  `dsd-upsample` (which now depends on it at the exact version); crate README, licence files and
  NOTICE are in the package. Pre-1.0: items marked `#[doc(hidden)]` are not covered by semver.
- New crate `dsd-dsp` (issue 374, step 1): the filter tables, polyphase FIR, decimator, resampler,
  filter presets and sigma-delta modulators moved out of `dsd-upsample` so that other products can
  reuse them. `dsd_upsample::{modulator, preset, registry}` re-export it, so those paths are
  unchanged; the table generators write to `crates/dsd-dsp`. Output is byte-identical (golden
  hashes unchanged). `FilterPreset` and `ModulatorKind` now parse with `dsd_upsample::DspError`
  (re-exported from `dsd-dsp`) instead of `dsd_upsample::Error`; the message is the same.
  The rest of the API tidy-up follows in later steps.
- `dsd-dsp` step 5 (issue 388): the FFT convolution of the room filter (`dsd_dsp::convolve`: the
  partitioned overlap-save convolver, its FFT and `peak_gain_db`) moved into the crate. File
  reading and validation of the filter stay in `dsd_upsample::Room`. Output is byte-identical.
- `Stream` real-time profile (issue 328): `push_pcm_into` and `push_dsd_into` borrow the input and
  append to caller-owned output vectors, with no allocation once warmed up; `Stream::new_channel`
  builds channel `c` of `n` so that one mono stream per thread gives the bytes of one multi-channel
  stream, dither and room correction included; `Stream::reset` flushes for a seek;
  `last_push_time` and `worst_push_time` report push durations. Output is unchanged
  (byte-identical to `push_*` and to file conversion); tests `stream_realtime` and `stream_alloc`.
- C interface: `dsdup_settings.modulator` (`DSDUP_MODULATOR_CRFB`, `DSDUP_MODULATOR_SECOND_ORDER`) selects
  the modulator by registry index; the field was `reserved`, so 0 is unchanged and the layout is the same.
- The seam for selectable filters and modulators: the `RateFilter` and `BitModulator` traits and
  a registry (`dsd_upsample::registry`) with a stable name, description, source and figures
  document per entry. The conversion chain runs through the traits; the output is byte-identical.
  `--list-filters` and `--list-modulators` (CLI) and `dsdup_registry_count` and
  `dsdup_registry_entry` (C) list the entries (issue 296, first part).
- `--modulator crfb|second-order` and `Options::modulator` (`ModulatorKind`) select the modulator
  by registry name. The default `crfb` leaves the output byte-identical; `second-order` is a new
  registered modulator (two integrators, noise transfer function (1 − z⁻¹)², Candy 1985) that
  ignores the order option. Its in-repository stability checks are unit tests (C selection was
  later added via `dsdup_settings.modulator` and `dsdup_settings.modulator_name`, above; issue 296).
- The registry measurement gate (`tests/registry_gate.rs`) now also walks every filter (stability,
  1 kHz and 16 kHz flatness within 0.1 dB, in-band SINAD), and an entry may carry a reasoned
  `gate_exception` that the gate prints (issue 379). How to add an entry: `docs/design.md`.

### Changed
- Fuzzing (issue 353): the shared settings now cover DSD1024, the second-order modulator, a
  short room filter and salvage; the `stream` target checks that the output does not depend on
  how the input is split into pushes; a new `capi` target drives the C interface under
  AddressSanitizer; the salvage seeds include DSF and DFF files. No library change.
- CLI: `signal-hook` replaces `ctrlc` (SIGINT and SIGTERM, and SIGHUP on Unix, cancel cleanly; a
  second signal quits with status 130; the "stopping" line on the first Ctrl-C is no longer
  printed, as a signal handler may not print), and `serde_json` writes the `--json` lines. The
  lines are the same except that U+2028 and U+2029 in a path or message are now written raw
  instead of as `\u2028` and `\u2029` (both are valid JSON).
- Dependencies: one `[workspace.dependencies]` table holds every version; `deny.toml` now denies two
  versions of one crate (`multiple-versions = "deny"`). The library error type derives `std::error::Error`
  with `thiserror` 2 (new runtime dependency; the messages and `source()` are unchanged). Test
  scratch directories use `tempfile` (dev-dependency, later bumped to 3.27 in `Cargo.toml`, using
  `getrandom` 0.3.4 in `Cargo.lock`). The library MSRV stays 1.83: the msrv job compiles every target on 1.83.
- **Breaking (Rust API; next minor release, 0.3.0):** the crate moves from dsd2pcm 0.1.2 to
  dsd2pcm 0.2, and no longer exposes dsd2pcm's sealed or non-constructible types in its own
  API. `dsd_upsample::Error` and `Result` are now the crate's own (`dsd_upsample::error`; the
  variants and messages are those of dsd2pcm 0.1: `Io`, `Format(String)`, `Unsupported(String)`,
  `InvalidArgument(String)`, `Cancelled`); errors of dsd2pcm are mapped into them. The stream
  traits `DsdRead`, `DsdWrite` and `PcmRead`, and `Input` and `open_input`, are the crate's own
  (`dsd_upsample::io`, also at the crate root): implement them for your own sources and sinks, as
  before. The dsd2pcm readers and writers (`DsfReader`, `DsfWriter`, `WavReader`, ...) implement
  them, so code that passes those to `convert` and `convert_with` is unchanged. To migrate: take
  `Input`, `open_input`, `DsdRead`, `DsdWrite` and `PcmRead` from `dsd_upsample` (or
  `dsd_upsample::io`) instead of `dsd_upsample::dsd2pcm`, and build `DsdInfo` and `PcmInfo`
  with `DsdInfo::new` and `PcmInfo::new` (dsd2pcm 0.2 marks them non-exhaustive). The C
  interface and the command line are unchanged, and so is every output byte: the golden hashes,
  the command line's output on DSD64 to PCM, DSD to DSD, PCM to DSD and `--salvage` conversions
  compare equal before and after. DSD64 to PCM output keeps dsd2pcm's `Filter::Fast`, which is
  what dsd2pcm 0.1 used by default. One copy of dsd2pcm 0.2 now serves this crate and the
  programs that build on it; its readers take DSD128 and DSD256 files and carry its salvage fixes.

### Added

### Added
- Test `mem_length`: the peak heap of a conversion must not grow with track length (a short and a
  ten times longer signal, within 10 % and 1 MiB) for PCM 44.1/48/192 kHz and DSD64 in, stereo and 5.1,
  DSD128 to DSD1024 out; runs in the test suites (`make check`, release suite and candidate gate) (#242). No change to output.
- Room correction: `--room FILE` (repeatable; Rust `Options::room`, C `dsdup_room`) applies a
  user's impulse response (REW, Acourate, rePhase) before the modulator, at the filter's own rate
  (44.1, 88.2, 176.4 or 352.8 kHz), with its delay removed. The convolution is the library's own,
  identical on every platform. Output without `--room` is unchanged. User guide: how to export a
  filter from REW (#201).

### Fixed
- `Stream`: an error from the `emit` callback now poisons the stream. The output of that call was
  dropped, so later pushes and `finish` used to carry on with a gap and a wrong length; they now return
  an error. In the C interface a non-zero output callback return makes the stream unusable after
  `DSDUP_ERR_CANCELLED` (free it).

## 0.2.0 - 2026-12-13

DSD512 and DSD1024 output, filter presets and saved settings, salvage mode for damaged input and several
channel-layout fixes. Output at DSD64, DSD128 and DSD256 is unchanged.

**DSD512 and DSD1024 are not yet quality-checked: the dsd-measure validation (#71) follows in 0.2.1.**
The rates work and have golden hashes and a stability gate, but no measured figures are published for them.

### Added
- Filter presets: `--filter linear|minimum|apodizing|long` (Rust `Options::filter` with
  `FilterPreset`, C `dsdup_settings.filter`) chooses the audio-band filter. `linear`, the default,
  is the filter of every earlier release, and the default output is byte-identical to it. The other
  three are fixed tables from `tools/gen_filters.py`, with golden hashes (`tests/presets.rs`). They
  act on the first x2 stage of 44.1-family PCM input and on the DSD decimator; see the user guide.
- Saved settings: `--preset FILE|NAME` reads rate, filter, order, gain and limit from a small text
  file or a built-in preset (`compact`, `reference`, `minimum-phase`, `apodizing`, `long-sinc`);
  `--rate` is then optional, and command-line options override the file.
- C API: `dsdup_settings` grows to 56 bytes (`filter` and a reserved field at the end). A caller
  built against the 48-byte struct of the first release still works: the library reads and writes
  only the size the caller gives, and the new fields read as their defaults.
- DSD512 and DSD1024: the clipped-state reset is a time rule (#107). The run that triggers a reset
  stays 64 samples at DSD64, DSD128 and DSD256 (so their output is unchanged) and is 128 at DSD512 and
  256 at DSD1024, the same 5.67 microseconds as at DSD256. The golden hashes of the new rates are
  expected not to change (no reset occurs in them); the stability study at the new rates is rerun by the
  `stability` job and its figures are in the pull request.
- DSD512 and DSD1024, step 4: the command-line help, the README, the user guide (a section on
  file size, speed and device support), the options page and the C header name the two rates.
  The command-line tool prints a warning when the audio of a DSD output is larger than 4 GiB
  (some players and FAT32 media cannot take such a file). No output changes.
- DSD512 and DSD1024, step 1 of [the design](docs/dsd512-1024-design.md): the rates are
  recognised by `Output::Dsd`, `--rate 512|1024` and `DSDUP_OUT_DSD512`/`DSDUP_OUT_DSD1024`, and
  refused with "not available yet" until the interpolation and modulator steps land. No output changes.
- DSD512 and DSD1024, step 2: the two extra ×2 half-band interpolator stages (to 22.5792 and
  45.1584 MHz) and their tables, generated by `tools/gen_tables.py`; a test checks level, delay and block-size
  independence through the chain. The rates stay refused until the modulator step. No output changes.
- DSD512 and DSD1024, step 3: modulator tables (audio band, orders 5 to 8, H_inf as at DSD256) for the
  two rates, with the state scaling measured by `tools/modulator/scale.py` (20 s per signal
  instead of 60 s, a stated shortcut: rerun at 60 s before a release), and the rates are no
  longer refused. The acceptance gate (`tests/stability.rs`) now covers them; new golden hashes at both
  rates. Output at DSD64, DSD128 and DSD256 is unchanged. The new tables were generated with numpy 2.5 and differ in the last bits from what the pinned numpy 1.21 gives for the existing ones, so `gen_tables.py --check` must be run in the pinned environment (tracked in the pull request). Quality figures follow in step 6; until then the
  README promises none.
- Salvage mode (`--salvage`, `Options::salvage`, [`dsd_upsample::salvage`]): an input that ends
  before its declared length is converted up to its last good data instead of being refused.
  `Report::gaps` lists what is missing; the command line prints it, adds it to the `--json`
  done event (`damaged`, `gaps`) and exits with status 3 ("converted, with damage"). Truncated
  DSF and DFF files (whose headers declare more than the file holds) are read with a repaired
  header. File conversions only; silence-filled gaps for damage in the middle of a stream are
  not part of this change. Output for undamaged input is unchanged.
- Salvage mode resynchronises FLAC input after a damaged frame: the next frame that passes its
  header and frame checksums is found, the lost stretch is converted as silence of the same
  length and reported as a `corrupt` gap (`GapReason::Corrupt`, `DSDUP_GAP_CORRUPT`, 2).
- Salvage mode converts a DSDIFF file whose sizes were never patched (a writer interrupted
  before it finished leaves the sizes at 0): the audio is taken to run to the end of the file.
  No gap is reported for it, since the declared length is unknown.
- C ABI: `dsdup_convert_file_salvage` (salvage mode; fills an array of `dsdup_gap` and returns
  `DSDUP_DAMAGED`, 10, when the output has gaps). It is a new function and a new struct; the
  layouts of `dsdup_settings` and `dsdup_report` do not change.
- Linux aarch64 release archives are not part of 0.2.0: the ARM build is suspended for now. Linux
  x86_64, macOS and Windows files are unchanged; on aarch64 use `cargo install dsd-upsample-cli`.

### Fixed
- DFF output from a 3.1 input (DSF type 5, or a 3.1 WAV or FLAC mask) names the channels
  MLFT, MRGT, C, LFE in the `CHNL` chunk instead of the four-channel IDs.
- DSF output from a WAV input reads the `WAVE_FORMAT_EXTENSIBLE` channel mask: a 4-channel
  3.1 WAV (FL, FR, C, LFE) is now written as DSF channel type 5 (3.1), not type 4 (quad).
  Masks for 3, 4, 5 and 5.1 channels map to types 3 to 7; any other mask keeps the type
  chosen from the channel count. The audio is unchanged. FLAC input is read the same way from its
  `WAVEFORMATEXTENSIBLE_CHANNEL_MASK` Vorbis comment. DFF channel IDs are not covered yet
  (the DFF writer takes no channel IDs).
- WAV output from a type-5 (3.1) DSF input carries the 3.1 channel mask, not the quad mask
  of four channels.
- `tests/heap_flat.rs`: the peak rule no longer fails on thread timing. With 10 rounds it
  compared 2 rounds with 2 rounds, and a kind whose peak sits near one of two levels (queues
  nearly empty or full) failed it without any growth (seen once in CI: 10.7 MB in the first two
  rounds, 18.4 MB in the last two). The windows are now at least 5 rounds (unchanged at 100
  rounds), and a new exact rule covers what timing hides: without threads the peak of each whole
  conversion must be the same number in every run, to the byte. The rules have their own controls.

## 0.1.1 - 2026-11-26

Release archives for macOS and Windows, and the fixes found after 0.1.0. The output is
byte-identical to 0.1.0's: the golden hashes are unchanged, and
[docs/quality/0.1.1.md](docs/quality/0.1.1.md) has the comparison.

### Added
- Release archives for macOS (universal, arm64 and x86_64; signed and notarised) and Windows
  (x64; not code-signed yet, named `-unsigned`), with the CLI and the C library, SHA-256 sums
  and build provenance attestations. Each build runs the full test suite in release, golden
  hashes included, on its runner before it is packaged. Windows on ARM is not supported; it
  comes in a later release, once tested on ARM64 Windows.
- CI runs the tests and golden hashes on macOS 15 (arm64) and Windows x64 as well as Linux
  x86_64.
- Install guides for [macOS](docs/install/macos.md) and [Windows](docs/install/windows.md).
- `dsd_upsample::VERSION` and `dsd_upsample::engine_id()` (`dsd-upsample/X.Y.Z`): the
  engine's identity at run time for a host's cache keys; `dsdup_version()` in C gives the
  same version.
- `examples/golden.rs`: SHA-256 hashes of conversions at the default settings (built-in
  stereo and 5.1 tones, or given files), for programs that pin the engine's bytes in their
  own tests. Its stereo cases are the crate's golden hashes.
- `tools/musl-check.sh` and a CI job: the test suite, golden hashes included, on
  `x86_64-unknown-linux-musl`. The C library built as a shared object on musl's libc is
  not covered yet and is tracked for 0.1.2.
- `tests/channels.rs`: a 1-channel stream gives the bytes of that channel in a
  multichannel stream without dither (DSD and PCM input); with dither only channel 0
  does, because each channel's dither is seeded with its index.
- `tests/heap_flat.rs`, in CI: after every conversion in one process, the live heap,
  counted exactly by a counting allocator, is back to its baseline to the byte, and the
  threads are back, over whole conversions of each input class, cancelled and failed
  conversions, and damaged files. Three positive controls (a leak per conversion, a leak on
  one error path, a thread left running) must be caught.

### Fixed
- A conversion joins its front-end threads, and batch mode its worker threads, before it
  returns, so every worker thread has ended when the call returns. No memory was lost before.
  In `tests/heap_flat.rs` with `HEAP_FLAT_N=100` (1,400 conversions in one process), the
  kernel still listed a worker thread at the moment of return 57 times before and 0 and 3
  times in two runs after (a joined thread can stay listed for a few milliseconds while the
  kernel reaps it).
- A DSF header whose fmt chunk size puts the data chunk past the end of the file (the file
  changed after it was opened) is reported as a damaged header (a format error), not as an
  I/O error.
- The `dsd-upsample` and `dsd-upsample-cli` crates include `LICENSE-MIT`, `LICENSE-APACHE`
  and `NOTICE`; CI checks the package lists.
- Install guides: a line to paste that puts `~/.cargo/bin` on the `PATH`, and the platform
  lines say what is tested (macOS 15 on arm64; Windows 11 and Windows Server 2025 on x64).

## 0.1.0 - 2026-11-25

First public release.

### Added
- Conversion of DSF, DFF, WAV and FLAC files to DSD128 or DSD256, and of PCM to DSD64.
  PCM input at 44.1, 88.2, 176.4 and 352.8 kHz, and at 48, 96, 192 and 384 kHz, which is
  resampled by 147/160 to the 44.1 kHz family with a synchronous linear-phase polyphase
  filter (stopband −244.6 dB at the new rate's Nyquist frequency, passband ripple within
  ±5e-12 dB). See [resampler design](docs/resampler-design.md).
- A one-bit CRFB sigma-delta modulator with an input limiter and optional TPDF dither. Its
  noise-shaping zeros lie over 0 to 20 kHz (library `Options::band`, C
  `dsdup_settings.band`: this release has that one band; the C value 1 is reserved and
  refused). Orders 5 to 8 at DSD64 and DSD256 and 5 to 7 at DSD128 (`accepted_orders`);
  each accepted combination clipped no modulator state and never reset on the legal
  signals of the 60 s stability study, and `tests/stability.rs` runs those signals on each
  of them for a shorter time. Defaults: order 6, an input limit of 0.51 and a gain of −6 dB
  at every rate. The gain leaves 6 dB of headroom so that legal input is not limited at
  the defaults (PCM with true peaks up to +6 dBTP, DSD tones held at +3.1 dB SACD;
  `tests/stability.rs` checks it); a higher `--gain` is louder, and what it limits is
  counted ([design, Decisions](docs/design.md#decisions)).
  SINAD of a 1 kHz tone at −3 dB SACD from 64-bit float input at 88.2 kHz 118.2, 157.1 and 195.8 dB at
  DSD64, DSD128 and DSD256 (188.0 dB at DSD256 from a 32-bit integer source). See
  [modulator design](docs/modulator-design.md).
- Output designed to be byte-identical within a release across platforms and with any
  number of threads (golden hashes checked in CI on Linux x86_64). Later
  releases may change the output where a measured improvement is found, and list each such
  change with its measured effect here.
- DSF and DFF output with ID3v2.4 tags, PCM output at 88.2, 176.4 and 352.8 kHz, and an
  option never to overwrite existing files. DSF input with an odd sample count: the padding
  bits after the last sample of a block are ignored (dsd2pcm 0.1.2).
- Outputs are written to a temporary file and renamed on success: an error, a cancel or
  Ctrl-C never leaves a partial output, and an existing output is replaced only by a
  complete one.
- The `dsd-upsample` command line tool, with a batch mode (`--jobs`, `--json`), a test
  signal generator (`gen`; DSD tones up to +3.1 dB SACD, made by modulators that do not
  overload), `--help`, `--version`, `--` to end the options, and distinct
  exit statuses (1 conversion or I/O error, 2 usage error, 130 interrupted). Each
  conversion reports per channel the limited samples, clipped modulator states and resets,
  and, whenever any sample was limited, their count and share (batch mode adds a total);
  `--json` done events carry the output length and the `limited`, `clipped`, `resets` and
  `clamped` totals. A warning (stderr, and `warning` in `--json`) when 1 % or more of a
  channel's samples were limited, naming a DC offset in the source when there is one.
- The Rust library `dsd-upsample`, with whole-file conversion, progress and cancellation,
  a streaming interface, and `Report::input_mean`, the input's mean per channel.
- Input checks: a DSF file whose header declares 0 samples while its data chunk holds audio
  is refused with both numbers; a custom `convert` source that ends before the length it
  declared, or gives its channels different lengths in one read, is refused with an error.
- A C library (`libdsd_upsample`) with a header, and a pkg-config file on Linux. Its
  structs have no implicit padding (`dsdup_report` has an explicit `reserved` field, and
  `band` completes `dsdup_settings`), so every byte is written.
- Release archives for Linux x86_64 (glibc), with SHA-256 sums and build provenance
  attestations. Linux x86_64 at 0.1.0; aarch64 follows when our ARM test machine arrives.
  Windows and macOS follow in a later release.
- Published measurements of noise, distortion, idle tones, overload and long-running memory
  use ([measurements](docs/measurements.md)), of the output through a reference software
  decoder next to SoX-DSD and 24-bit PCM ([DSD measurements](docs/measurements-dsd.md)),
  and controlled [speed](docs/measurements.md#speed) timings on an Intel Core i9-13900H,
  with the tools that produce them: `tools/measure/`, `tools/stability/` (the stability
  study and the acceptance gate) and `tools/speed/`.
